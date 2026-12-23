//! Only the foreground desktop request handler can construct a worker.
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde_json::{Value as V, json};
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
mod mcp;
mod protocol;
pub use mcp::serve;
#[cfg(feature = "ui-test")]
#[allow(unused_imports)]
pub use protocol::claude_args;
const MAX: usize = 1_048_576;
// Display metadata only: event and lifecycle times for the transcript.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
fn nonce() -> Result<String> {
    let mut b = [0; 16];
    getrandom::fill(&mut b).map_err(|_| anyhow::anyhow!("random"))?;
    Ok(hex::encode(b))
}
fn detect(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(format!("{name}.exe")))
        .find(|p| p.is_file())
}
#[derive(Clone)]
struct Agent {
    kind: &'static str,
    exe: PathBuf,
    cli: PathBuf,
}
fn agents() -> Vec<Agent> {
    let mut v = vec![];
    for (name, adapter) in [
        ("codex", "codex-acp"),
        ("claude", "claude-agent-acp"),
        ("gemini", ""),
        ("aider", ""),
        ("opencode", ""),
    ] {
        if let Some(cli) = detect(name) {
            if !adapter.is_empty()
                && let Some(exe) = detect(adapter)
            {
                v.push(Agent {
                    kind: "ACP",
                    exe,
                    cli: cli.clone(),
                })
            }
            v.push(Agent {
                kind: if name == "claude" { "Claude" } else { "PTY" },
                exe: cli.clone(),
                cli,
            });
        }
    }
    v
}
impl Agent {
    fn info(&self) -> V {
        json!({"kind":self.kind,"exe":self.exe,"cli":self.cli})
    }
}
struct State {
    events: VecDeque<V>,
    bytes: usize,
    dropped: bool,
    seq: u64,
    status: String,
    ended: Option<u64>,
    pending: Option<(String, mpsc::SyncSender<String>)>,
    /// The tool calls Claude asked about, by its own numbers for them. An empty one: it gave none.
    asked: std::collections::HashSet<String>,
}
#[derive(Clone)]
struct Session {
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    keyboard: mpsc::SyncSender<String>,
}
struct Worker {
    id: String,
    agent: Agent,
    s: Session,
    root: PathBuf,
    prompt: String,
    image: bool,
    started: u64,
}
static ALL: Mutex<Vec<Worker>> = Mutex::new(Vec::new());
impl Session {
    fn emit(&self, mut e: V) {
        if let Some(o) = e.as_object_mut() {
            o.insert("at".into(), json!(now_ms()));
        }
        let mut s = self.state.lock().unwrap();
        let n = e.to_string().len();
        if n > 2 * MAX {
            return;
        }
        while s.events.len() >= 256 || s.bytes + n > 3 * MAX {
            if let Some(old) = s.events.pop_front() {
                s.dropped = true;
                s.bytes -= old.to_string().len()
            } else {
                break;
            }
        }
        s.bytes += n;
        s.seq += 1;
        s.events.push_back(e);
    }
    fn ask(&self, mut e: V) -> Result<String> {
        let key = nonce()?;
        e["key"] = json!(key);
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let mut s = self.state.lock().unwrap();
            ensure!(s.pending.is_none() && !self.stopped());
            s.pending = Some((key, tx));
        }
        self.emit(e);
        let answer = rx.recv_timeout(Duration::from_secs(120));
        let mut s = self.state.lock().unwrap();
        s.pending = None;
        s.seq += 1;
        Ok(answer.unwrap_or_default())
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
    fn cancel(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.state.lock().unwrap().pending = None
    }
}
struct Run {
    a: Agent,
    s: Session,
    root: PathBuf,
    prompt: String,
    image: String,
    keyboard: mpsc::Receiver<String>,
    route: Option<(String, String, String)>,
}
trait Driver {
    fn run(self, r: Run) -> Result<()>;
}
fn start(
    a: Agent,
    root: &str,
    prompt: &str,
    image: &str,
    route: Option<(String, String, String)>,
) -> Result<V> {
    let root = PathBuf::from(root);
    ensure!(
        root.is_absolute()
            && !root.to_string_lossy().starts_with(r"\\")
            && root.is_dir()
            && prompt.len() <= 16384
            && !prompt.trim().is_empty()
            && !prompt.contains('\0')
    );
    ensure!(image.is_empty() || (matches!(a.kind, "ACP" | "Claude") && protocol::valid(image)));
    let mut all = ALL.lock().unwrap();
    if all.len() >= 8 {
        let i = all.iter().position(|w| w.s.stopped()).context("limit")?;
        all.remove(i);
    }
    let id = nonce()?;
    let (tx, keyboard) = mpsc::sync_channel(8);
    let s = Session {
        state: Arc::new(Mutex::new(State {
            events: VecDeque::new(),
            bytes: 0,
            dropped: false,
            seq: 0,
            status: "running".into(),
            ended: None,
            pending: None,
            asked: Default::default(),
        })),
        stop: Arc::default(),
        keyboard: tx,
    };
    all.push(Worker {
        id: id.clone(),
        agent: a.clone(),
        s: s.clone(),
        root: root.clone(),
        prompt: prompt.into(),
        image: !image.is_empty(),
        started: now_ms(),
    });
    let r = Run {
        a,
        s: s.clone(),
        root,
        prompt: prompt.into(),
        image: image.into(),
        keyboard,
        route,
    };
    thread::spawn(move || {
        let orca = r.a.kind == "Orca";
        let result = match r.a.kind {
            "PTY" => Terminal.run(r),
            "Claude" => protocol::Claude.run(r),
            "ACP" => protocol::Acp.run(r),
            _ => Orca.run(r),
        };
        let status = if s.stopped() {
            "stopped"
        } else if result.is_err() {
            "failed"
        } else if orca {
            "dispatched"
        } else {
            "finished"
        };
        s.cancel();
        let mut st = s.state.lock().unwrap();
        st.status = status.into();
        st.ended = Some(now_ms());
    });
    Ok(json!(id))
}
pub fn shutdown() {
    for w in ALL.lock().unwrap().iter() {
        w.s.cancel()
    }
}
pub fn request(args: &[String]) -> Result<V> {
    let parts = args.iter().map(String::as_str).collect::<Vec<_>>();
    match parts.as_slice() {
        ["orca"] => Ok(json!(detect("orca"))),
        ["detect"] => Ok(json!(agents().iter().map(Agent::info).collect::<Vec<_>>())),
        ["start", info, root, prompt, img] => {
            let chosen: V = kinlink_core::outside::text(info)?;
            let a = agents()
                .into_iter()
                .find(|a| a.info() == chosen)
                .context("unconfirmed")?;
            start(a, root, prompt, img, None)
        }
        ["list"] | ["list", _] => {
            let seen = parts.get(1).copied().unwrap_or("");
            ensure!(seen.len() <= 2048);
            let versions: V = if seen.is_empty() {
                V::Null
            } else {
                kinlink_core::outside::text(seen)?
            };
            Ok(V::Array(
            ALL.lock()
                .unwrap()
                .iter()
                .map(|w| {
                    let s = w.s.state.lock().unwrap();
                    if versions[&w.id]==format!("{}{}",s.status,s.seq){
                        return json!({"id":w.id,"status":s.status,"seq":s.seq});
                    }
                    json!({
                        "id":w.id, "agent":w.agent.info(), "status":s.status,
                        "seq":s.seq, "events":s.events, "pending":s.pending.as_ref().map(|p|&p.0),
                        "dropped":s.dropped, "root":w.root, "prompt":w.prompt, "image":w.image,
                        "started":w.started, "ended":s.ended
                    })
                })
                .collect(),
        ))
        }
        [op, id, rest @ ..] => {
            let all = ALL.lock().unwrap();
            let w = all
                .iter()
                .find(|w| &w.id == id && !w.s.stopped())
                .context("inactive")?;
            match (*op, rest) {
                ("stop", []) => w.s.cancel(),
                ("input", [line]) if w.agent.kind == "PTY" && line.len() < 4096 => {
                    w.s.keyboard.try_send(line.to_string())?;
                }
                ("answer", [key, v]) if v.len() <= 1024 => {
                    let mut s = w.s.state.lock().unwrap();
                    let (k, tx) = s.pending.as_ref().context("expired")?;
                    ensure!(k == key);
                    tx.try_send(v.to_string())?;
                    s.pending = None;
                    s.seq += 1;
                }
                _ => bail!("unknown control"),
            }
            Ok(json!(true))
        }
        _ => bail!("unknown request"),
    }
}
fn env() -> Vec<(String, String)> {
    [
        "PATH",
        "SystemRoot",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "HOME",
        "ProgramData",
        "ComSpec",
        "PATHEXT",
    ]
    .into_iter()
    .filter_map(|k| Some((k.into(), std::env::var(k).ok()?)))
    .collect()
}
impl Run {
    fn command(&self) -> Command {
        let mut c = Command::new(&self.a.exe);
        c.creation_flags(0x08000000)
            .current_dir(&self.root)
            .env_clear()
            .envs(env())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        c
    }
    fn pipe(
        &self,
        mut c: Command,
        f: impl FnOnce(&mut dyn BufRead, &mut dyn Write) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        use std::os::windows::io::AsRawHandle;
        let mut child = c.spawn()?;
        let _job = own_tree(child.as_raw_handle()).inspect_err(|_| {
            let _ = child.kill();
            let _ = child.wait();
        })?;
        let mut input = child.stdin.take().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let handle = thread::spawn(move || f(&mut out, &mut input));
        while !self.s.stopped() && !handle.is_finished() {
            thread::sleep(Duration::from_millis(40))
        }
        if self.s.stopped() {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(());
        }
        let res = handle.join().map_err(|_| anyhow::anyhow!("stream"))?;
        for _ in 0..20 {
            if let Some(exit) = child.try_wait()? {
                ensure!(exit.success());
                return res;
            }
            thread::sleep(Duration::from_millis(30))
        }
        let _ = child.kill();
        let _ = child.wait();
        ensure!(self.a.kind != "Orca", "dispatch exit unknown");
        res
    }
}
// Windows closes the job handle on shutdown, including an unexpected app exit.
// This is lifecycle management for a trusted local program, not a sandbox.
fn own_tree(process: std::os::windows::io::RawHandle) -> Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::*;
    // SAFETY: the child owns the live process handle. We transfer ownership of the
    // new job exactly once and pass the matching Win32 structure and byte count.
    unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(job.as_raw_handle(), process) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(job)
    }
}
struct Terminal;
impl Driver for Terminal {
    fn run(self, r: Run) -> Result<()> {
        use portable_pty::{CommandBuilder, PtySize, native_pty_system};
        let pair = native_pty_system().openpty(PtySize {
            rows: 30,
            cols: 100,
            ..Default::default()
        })?;
        let mut c = CommandBuilder::new(&r.a.exe);
        c.cwd(&r.root);
        c.env_clear();
        for (k, v) in env() {
            c.env(k, v)
        }
        let mut child = pair.slave.spawn_command(c)?;
        let _job = child
            .as_raw_handle()
            .context("no process handle")
            .and_then(own_tree)
            .inspect_err(|_| {
                let _ = child.kill();
                let _ = child.wait();
            })?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader()?;
        let mut writer = pair.master.take_writer()?;
        let s = r.s.clone();
        let (ready, start) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let mut b = [0; 4096];
            let mut initial = true;
            while let Ok(n) = reader.read(&mut b) {
                if n == 0 || s.stopped() {
                    break;
                }
                if initial {
                    initial = false;
                    // ConPTY requests the initial cursor position before reading user input.
                    let query = b[..n].starts_with(b"\x1b[6n");
                    let _ = ready.try_send(query);
                    if query && n == 4 {
                        continue;
                    }
                }
                s.emit(json!({"text":String::from_utf8_lossy(&b[..n])}))
            }
        });
        if start
            .recv_timeout(Duration::from_millis(750))
            .unwrap_or(false)
        {
            writer.write_all(b"\x1b[1;1R")?;
        }
        write!(writer, "{}\r", r.prompt)?;
        while !r.s.stopped() {
            if let Some(status) = child.try_wait()? {
                ensure!(status.success());
                return Ok(());
            }
            if let Ok(line) = r.keyboard.recv_timeout(Duration::from_millis(60)) {
                write!(writer, "{line}\r")?
            }
        }
        child.kill()?;
        child.wait()?;
        Ok(())
    }
}
pub fn dispatch((spec, hash): (String, String), opts: &str) -> Result<V> {
    ensure!(kinlink_core::sandbox::sha256(&spec) == hash);
    let [root, model, effort, path]: [String; 4] = kinlink_core::outside::text(opts)?;
    let exe = detect("orca").context("orca")?;
    ensure!(
        exe == Path::new(&path)
            && !model.is_empty()
            && model.len() < 80
            && model.starts_with("gpt-")
            && model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            && matches!(effort.as_str(), "low" | "medium" | "high" | "xhigh")
    );
    start(
        Agent {
            kind: "Orca",
            cli: exe.clone(),
            exe,
        },
        &root,
        &spec,
        "",
        Some((model, effort, hash)),
    )
}
struct Orca;
impl Driver for Orca {
    fn run(self, r: Run) -> Result<()> {
        let (model, effort, hash) = r.route.as_ref().context("approval")?;
        let mut file = tempfile::Builder::new().suffix(".md").tempfile()?;
        file.write_all(r.prompt.as_bytes())?;
        file.flush()?;
        // Hold read-only sharing through worker-start so the checked bytes cannot be replaced.
        use std::os::windows::fs::OpenOptionsExt;
        let file = file.into_temp_path();
        let mut guard = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&file)?;
        let mut actual = String::new();
        guard.read_to_string(&mut actual)?;
        ensure!(&kinlink_core::sandbox::sha256(&actual) == hash);
        let mut c = r.command();
        c.args([
            "orchestration",
            "worker-start",
            "--environment",
            "local",
            "--worktree",
            "new-child",
            "--agent",
            "codex",
            "--model",
            model,
            "--effort",
            effort,
            "--spec-file",
        ])
        .arg(file.as_os_str())
        .arg("--json");
        let s = r.s.clone();
        r.pipe(c, move |out, _| {
            let mut b = String::new();
            out.take(65537).read_to_string(&mut b)?;
            ensure!(b.len() <= 65536 && kinlink_core::outside::text::<V>(&b)?.is_object());
            s.emit(json!({"text":b}));
            Ok(())
        })
    }
}
