//! Only the foreground desktop request handler can construct a worker.
use anyhow::{Context, Result, bail, ensure};
use kinlink_core::ais::{self, Way};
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
    id: String,
    name: String,
    kind: &'static str,
    exe: PathBuf,
    cli: PathBuf,
    /// The words that make it speak a protocol.
    args: &'static [&'static str],
    /// ready, signin or unknown.
    state: &'static str,
    models: Vec<String>,
}
fn agents(home: &Path) -> Vec<Agent> {
    let mut v = vec![];
    for f in ais::usable(home) {
        let Some(cli) = f.path else { continue };
        let (kind, args): (_, &[&str]) = match f.way {
            Way::Claude => ("Claude", &[]),
            Way::Codex => ("Codex", &["app-server"]),
            Way::Acp(words) => ("ACP", words),
            Way::Local(_) => ("Local", &[]),
            _ => ("PTY", &[]),
        };
        let a = Agent { id: f.id, name: f.name, kind, exe: cli.clone(), cli, args, state: f.state, models: f.models };
        // A separate adapter, for those who installed one.
        let adapter = match a.id.as_str() { "codex" => "codex-acp", "claude" => "claude-agent-acp", _ => "" };
        let adapter = (!adapter.is_empty()).then(|| detect(adapter)).flatten();
        let more = adapter.map(|exe| Agent { kind: "ACP", exe, args: &[], ..a.clone() });
        v.push(a);
        v.extend(more);
    }
    v
}
impl Agent {
    fn info(&self) -> V {
        json!({"id":self.id,"name":self.name,"kind":self.kind,"exe":self.exe,"cli":self.cli,"state":self.state,"models":self.models})
    }
    /// The same program, whatever else changed since the page asked.
    fn is(&self, chosen: &V) -> bool {
        chosen["id"] == self.id && chosen["kind"] == self.kind && chosen["exe"] == json!(self.exe) && chosen["cli"] == json!(self.cli)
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
    /// The tool calls it asked about, by its own numbers for them. An empty one: it gave none.
    asked: std::collections::HashSet<String>,
    /// Why it failed, where that is known: signin, unasked, slow or model.
    why: &'static str,
}
impl State {
    fn new() -> Self {
        Self { events: VecDeque::new(), bytes: 0, dropped: false, seq: 0, status: "running".into(), ended: None, pending: None, asked: Default::default(), why: "" }
    }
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
    model: String,
    keyboard: mpsc::Receiver<String>,
}
impl Session {
    /// Ends the run and leaves the reason for the page.
    fn blame(&self, why: &'static str) -> anyhow::Error {
        self.state.lock().unwrap().why = why;
        anyhow::anyhow!(why)
    }
}
trait Driver {
    fn run(self, r: Run) -> Result<()>;
}
fn start(
    a: Agent,
    root: &str,
    prompt: &str,
    image: &str,
    model: &str,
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
    ensure!(image.is_empty() || (matches!(a.kind, "ACP" | "Claude" | "Codex") && protocol::valid(image)));
    let mut all = ALL.lock().unwrap();
    if all.len() >= 8 {
        let i = all.iter().position(|w| w.s.stopped()).context("limit")?;
        all.remove(i);
    }
    let id = nonce()?;
    let (tx, keyboard) = mpsc::sync_channel(8);
    let s = Session {
        state: Arc::new(Mutex::new(State::new())),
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
        model: model.into(),
        keyboard,
    };
    thread::spawn(move || {
        let result = drive(r);
        let status = if s.stopped() {
            "stopped"
        } else if result.is_err() {
            "failed"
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
fn drive(r: Run) -> Result<()> {
    match r.a.kind {
        "PTY" => Terminal.run(r),
        "Claude" => protocol::Claude.run(r),
        "Codex" => protocol::Codex.run(r),
        "Local" => {
            let (s, stop) = (r.s.clone(), r.s.stop.clone());
            let said = ais::answer(&r.a.id, &r.model, &r.prompt, Duration::from_secs(600), &|| !stop.load(Ordering::SeqCst));
            s.emit(json!({"text":said.map_err(|_| s.blame("model"))?}));
            Ok(())
        }
        _ => protocol::Acp.run(r),
    }
}
/// One tiny question, in an empty folder of its own. It gets no tool: every question for one is answered with no.
fn try_it(home: &Path, id: &str, model: &str) -> Result<V> {
    let a = agents(home).into_iter().find(|a| a.id == id && a.kind != "PTY").context("can't be tried")?;
    let model = if a.kind == "Local" { a.models.iter().find(|m| *m == model).or(a.models.first()).context("no model")?.clone() } else { String::new() };
    let dir = tempfile::Builder::new().prefix("kinlink-try-").tempdir()?;
    // Expand a short temporary path, which some of them take for another folder.
    let root = std::fs::canonicalize(dir.path())?;
    let root = PathBuf::from(root.to_string_lossy().trim_start_matches(r"\\?\"));
    let (tx, keyboard) = mpsc::sync_channel(8);
    let s = Session { state: Arc::new(Mutex::new(State::new())), stop: Arc::default(), keyboard: tx };
    let r = Run { a, s: s.clone(), root, prompt: "This is a connection test. Reply with one word: ready. Use no tools.".into(), image: String::new(), model, keyboard };
    let (began, limit) = (std::time::Instant::now(), Duration::from_secs(if cfg!(feature = "ui-test") { 8 } else { 120 }));
    let job = thread::spawn(move || drive(r));
    while !job.is_finished() {
        if began.elapsed() > limit {
            s.state.lock().unwrap().why = "slow";
            s.stop.store(true, Ordering::SeqCst);
        }
        if let Some((_, tx)) = s.state.lock().unwrap().pending.take() {
            let _ = tx.try_send("no".into());
        }
        thread::sleep(Duration::from_millis(30));
    }
    let done = job.join().is_ok_and(|r| r.is_ok());
    let ms = began.elapsed().as_millis() as u64;
    let st = s.state.lock().unwrap();
    let said: String = st.events.iter().filter_map(|e| e["text"].as_str()).collect::<String>().trim().chars().take(200).collect();
    let ok = done && !said.is_empty() && st.why.is_empty();
    let why = if ok { "" } else if st.why.is_empty() { "failed" } else { st.why };
    ais::note_try(home, id, ok, ms, why)?;
    Ok(json!({"ok":ok,"ms":ms,"why":why,"said":said}))
}
pub fn shutdown() {
    for w in ALL.lock().unwrap().iter() {
        w.s.cancel()
    }
}
pub fn request(home: &Path, args: &[String]) -> Result<V> {
    let parts = args.iter().map(String::as_str).collect::<Vec<_>>();
    match parts.as_slice() {
        ["detect"] => Ok(json!(agents(home).iter().map(Agent::info).collect::<Vec<_>>())),
        ["try", id, model] => try_it(home, id, model),
        ["start", info, root, prompt, img, rest @ ..] => {
            let chosen: V = kinlink_core::outside::text(info)?;
            let a = agents(home).into_iter().find(|a| a.is(&chosen)).context("unconfirmed")?;
            let model = match rest { [] => "", [m] => m, _ => bail!("unknown request") };
            ensure!(if a.kind == "Local" { a.models.iter().any(|m| m == model) } else { model.is_empty() });
            // A local model touches no folder. It runs in one that is always there.
            let temp = std::env::temp_dir();
            start(a.clone(), if a.kind == "Local" { temp.to_str().context("folder")? } else { root }, prompt, img, model)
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
                        "started":w.started, "ended":s.ended, "why":s.why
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
        "SystemDrive",
        "HOMEDRIVE",
        "HOMEPATH",
        "ProgramFiles",
        "HERMES_HOME",
        "CODEX_HOME",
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
            .args(self.a.args)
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
        use std::os::windows::io::AsHandle;
        let mut child = c.spawn()?;
        let _job = kinlink_core::usage::own_tree(child.as_handle()).inspect_err(|_| {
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
        let res = handle.join().map_err(|_| anyhow::anyhow!("stream")).and_then(|r| r);
        // What went wrong ends now, not after the time a good one gets to close.
        if res.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return res;
        }
        for _ in 0..20 {
            if let Some(exit) = child.try_wait()? {
                ensure!(exit.success());
                return res;
            }
            thread::sleep(Duration::from_millis(30))
        }
        let _ = child.kill();
        let _ = child.wait();
        res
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
            // SAFETY: the child lives past this call and owns the handle.
            .and_then(|h| kinlink_core::usage::own_tree(unsafe { std::os::windows::io::BorrowedHandle::borrow_raw(h) }))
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
