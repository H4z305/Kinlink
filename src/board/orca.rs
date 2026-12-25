//! The `orca` command line. What it prints is input from outside: read with a limit in time and size, parsed as JSON, and
//! only the fields named here are taken, each checked. Pairing codes are never asked for, passed on or shown.
use super::*;
use std::{io::{Read, Write}, os::windows::{io::AsHandle, process::CommandExt}, process::{Command, Stdio}, time::{Duration, Instant}};

/// Why a command came to nothing. Each word has one sentence on the page.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Fail {
    Missing,
    Closed,
    Old,
    /// No answer in time. What was asked may still have happened.
    Slow,
    /// An answer that isn't what was asked for.
    Odd,
    /// Kinlink's own terminal in Orca is gone.
    NoDesk,
    /// Orca said no, in its own words.
    Refused(String),
}
impl Fail {
    pub(super) fn word(&self) -> &'static str {
        match self {
            Fail::Missing => "orca_missing",
            Fail::Closed => "orca_closed",
            Fail::Old => "orca_old",
            Fail::Slow => "orca_slow",
            Fail::Odd => "orca_odd",
            Fail::NoDesk => "orca_desk",
            Fail::Refused(_) => "orca_refused",
        }
    }
}
type Said<T> = std::result::Result<T, Fail>;
const QUICK: Duration = Duration::from_secs(if cfg!(test) { 6 } else { 20 });
const MODELS: Duration = Duration::from_secs(45);
/// Orca waits for the agent to be ready before it answers.
const START: Duration = Duration::from_secs(240);
const MAX: u64 = 4 << 20;
/// What Orca must know for the board to work. Read from `orca status`.
const NEEDS: [&str; 3] = ["orchestration.contract.v1", "orchestration.worker-launch-preferences.v1", "orchestration.worker-stop-verdict.v1"];
fn text(v: &Value, most: usize) -> String {
    let mut s = review::coded(v.as_str().unwrap_or_default());
    s.retain(|c| !c.is_control() || c == '\n');
    while s.len() > most {
        s.pop();
    }
    s
}
/// One of Orca's IDs, such as `ctx_25bdd397f48e`.
fn id(v: &Value, prefix: &[&str]) -> Option<String> {
    let s = v.as_str()?;
    let (head, rest) = s.split_once('_')?;
    (prefix.contains(&head) && (4..=64).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then(|| s.into())
}
/// A workspace as `worktree ps` names it: `folder:<id>` or `<repo>::<path>`.
pub(super) fn place(p: &Place) -> bool {
    let plain = |s: &str, most| !s.is_empty() && s.len() <= most && !s.contains(review::smuggled) && !s.contains(char::is_control);
    plain(&p.id, 600) && (p.id.starts_with("folder:") || p.id.contains("::")) && !p.id.starts_with('-') && plain(&p.path, 500)
        && Path::new(&p.path).is_absolute() && (p.name.is_empty() || plain(&p.name, 200))
}
fn selector(p: &Place) -> String {
    if p.id.starts_with("folder:") { p.id.clone() } else { format!("id:{}", p.id) }
}
pub(super) struct Row {
    pub dispatch: String,
    /// in_progress, succeeded, failed or stopped.
    pub outcome: &'static str,
    /// Orca says a person has to look.
    pub look: bool,
}
#[derive(Default)]
pub(super) struct Mail {
    pub id: String,
    pub kind: &'static str,
    pub dispatch: String,
    pub text: String,
    pub stop: String,
    pub resets: Option<u64>,
    pub order: u64,
}
/// The command line of Kinlink itself, which lies beside the window's program.
pub(super) fn kl() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(p) = std::env::var_os("KINLINK_TEST_TOOLS").map(|d| Path::new(&d).join("kl.exe")).filter(|p| p.is_file()) {
        return Some(p);
    }
    std::env::current_exe().ok().map(|p| p.with_file_name("kl.exe")).filter(|p| p.is_file())
}
pub(super) struct Started {
    pub dispatch: String,
    pub run: Option<String>,
}
#[derive(Clone)]
pub(super) struct Cli(PathBuf);
/// The program and nothing else: no profile of the shell, and none of Orca's own variables, so that a pairing code or
/// another Orca in the environment never decides where a command goes.
pub(crate) fn plain(exe: &Path) -> Command {
    let mut c = Command::new(exe);
    c.creation_flags(0x0800_0000).env_clear();
    for k in ["PATH", "SystemRoot", "SystemDrive", "TEMP", "TMP", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "HOME", "HOMEDRIVE", "HOMEPATH", "ProgramData", "ProgramFiles", "ComSpec", "PATHEXT"] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    c
}
/// For other programs than Orca. True when it said it worked.
pub(crate) fn run_child(c: Command, limit: Duration) -> Option<bool> {
    run(c, None, limit).ok().map(|(ok, _)| ok)
}
/// The kinds of agents Orca finds installed. The word says why there is no answer.
pub(crate) fn orca_agents() -> Result<Vec<String>, &'static str> {
    Ok(Cli::find().and_then(|c| c.agents()).map_err(|f| f.word())?.into_iter().map(|a| a.0).collect())
}
/// Every folder Orca knows on this PC, by name and path. Nothing else of its answer is kept: not what agents were asked or
/// said, and no pairing code. The word says why there is no answer.
pub(crate) fn orca_folders() -> Result<Vec<(String, String)>, &'static str> {
    let cli = Cli::find().map_err(|f| f.word())?;
    let mut out: Vec<(String, String)> = vec![];
    let v = cli.ask(&["repo", "list", "--environment", "local"], QUICK).map_err(|f| f.word())?;
    for r in v["repos"].as_array().into_iter().flatten().take(500) {
        out.push((text(&r["displayName"], 80), r["path"].as_str().unwrap_or_default().into()));
    }
    out.extend(cli.places().map_err(|f| f.word())?.into_iter().map(|p| (p.name, p.path)));
    let mut seen = std::collections::HashSet::new();
    out.retain(|(_, p)| p.len() <= 500 && !p.starts_with(r"\\") && Path::new(p).is_absolute() && seen.insert(p.replace('/', "\\").to_lowercase()));
    // Orca writes paths with either slash.
    Ok(out.into_iter().map(|(n, p)| (n, p.replace('/', "\\"))).collect())
}
fn same(a: &str, b: &str) -> bool {
    a.replace('/', "\\").trim_end_matches('\\').to_lowercase() == b.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}
/// Brings the workspace of this folder up in Orca. A word says why that didn't work: a folder workspace can only be opened
/// from Orca's own sidebar.
pub(crate) fn open_in_orca(path: &str) -> &'static str {
    let go = || -> Said<&'static str> {
        let cli = Cli::find()?;
        let places = cli.places()?;
        let Some(p) = places.iter().find(|p| same(&p.path, path)) else { return Ok("unknown") };
        if p.id.starts_with("folder:") {
            return Ok("sidebar");
        }
        cli.ask(&["worktree", "activate", "--environment", "local", "--worktree", &selector(p)], QUICK)?;
        Ok("open")
    };
    go().unwrap_or_else(|f| f.word())
}
/// Tells Orca about a folder, on the owner's click.
pub(crate) fn add_to_orca(path: &str) -> &'static str {
    let go = || -> Said<&'static str> {
        let kind = if Path::new(path).join(".git").exists() { "git" } else { "folder" };
        Cli::find()?.ask(&["repo", "add", "--environment", "local", "--path", path, "--kind", kind], QUICK)?;
        Ok("added")
    };
    go().unwrap_or_else(|f| f.word())
}
/// Runs it to its end, or ends it. Gives the exit code and what it printed.
pub(super) fn run(mut c: Command, input: Option<&[u8]>, limit: Duration) -> Said<(bool, Vec<u8>)> {
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = c.spawn().map_err(|_| Fail::Missing)?;
    let job = usage::own_tree(child.as_handle());
    if let (Some(mut pipe), Some(bytes)) = (child.stdin.take(), input) {
        let _ = pipe.write_all(bytes);
    }
    let out = child.stdout.take().ok_or(Fail::Odd)?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut b = vec![];
        let _ = out.take(MAX + 1).read_to_end(&mut b);
        let _ = tx.send(b);
    });
    let end = Instant::now() + limit;
    let bytes = rx.recv_timeout(limit);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if bytes.is_ok() && Instant::now() < end => std::thread::sleep(Duration::from_millis(15)),
            _ => break None,
        }
    };
    drop(job);
    let _ = child.kill();
    let _ = child.wait();
    let (Ok(bytes), Some(status)) = (bytes, status) else { return Err(Fail::Slow) };
    if bytes.len() as u64 > MAX { Err(Fail::Odd) } else { Ok((status.success(), bytes)) }
}
impl Cli {
    pub(super) fn find() -> Said<Self> {
        usage::orca_program().map(Self).ok_or(Fail::Missing)
    }
    fn ask(&self, args: &[&str], limit: Duration) -> Said<Value> {
        let mut c = plain(&self.0);
        c.args(args).arg("--json");
        if let Some(dir) = std::env::var_os("TEMP") {
            // Orca reads a workspace from the folder a command runs in. This one is in none.
            c.current_dir(dir);
        }
        let (_, bytes) = run(c, None, limit)?;
        // Keepalive or notice lines may come first. The answer is the last JSON document.
        let v: Value = outside::json(&bytes).map_err(|_| Fail::Odd)?;
        if v["ok"] == true {
            return Ok(v["result"].clone());
        }
        let code = v["error"]["code"].as_str().unwrap_or_default();
        Err(match code {
            "runtime_unavailable" | "runtime_not_running" | "app_not_running" => Fail::Closed,
            "incompatible_runtime" | "method_not_found" | "unknown_command" | "invalid_argument" => Fail::Old,
            "no_active_sender_terminal" | "terminal_handle_stale" | "terminal_gone" | "terminal_not_found" => Fail::NoDesk,
            // It may still have happened. Only the Run can tell.
            "runtime_timeout" | "start_outcome_unknown" => Fail::Slow,
            "" | "runtime_error" => Fail::Odd,
            _ => Fail::Refused(text(&v["error"]["message"], 300)),
        })
    }
    /// Orca's version, once it runs and knows enough.
    pub(super) fn ready(&self) -> Said<String> {
        let v = self.ask(&["status"], QUICK)?;
        if v["runtime"]["reachable"] != true || v["runtime"]["state"] != "ready" {
            return Err(Fail::Closed);
        }
        let known = v["runtime"]["capabilities"].as_array().cloned().unwrap_or_default();
        if !NEEDS.iter().all(|n| known.iter().any(|k| k == n)) {
            return Err(Fail::Old);
        }
        Ok(text(&v["runtime"]["appVersion"], 20).lines().next().unwrap_or_default().into())
    }
    pub(super) fn agents(&self) -> Said<Vec<(String, String)>> {
        let v = self.ask(&["agent", "installed", "--environment", "local"], QUICK)?;
        Ok(v["agents"].as_array().ok_or(Fail::Odd)?.iter().take(40)
            .filter_map(|a| Some((a["id"].as_str().filter(|s| name(s, 32))?.to_string(), text(&a["name"], 40)))).collect())
    }
    /// Models of one agent, each with the efforts it takes.
    pub(super) fn models(&self, agent: &str) -> Said<Vec<Value>> {
        if !name(agent, 32) {
            return Err(Fail::Odd);
        }
        let v = self.ask(&["agent", "models", "--environment", "local", "--agent", agent], MODELS)?;
        Ok(v["models"].as_array().ok_or(Fail::Odd)?.iter().take(200).filter_map(|m| {
            let id = m["id"].as_str().filter(|s| name(s, 80))?;
            let efforts: Vec<_> = m["efforts"].as_array().into_iter().flatten().filter_map(|e| e["value"].as_str())
                .filter(|e| EFFORTS.contains(e)).collect();
            Some(json!({"id":id,"name":text(&m["label"], 60),"efforts":efforts,"usual":m["isDefault"] == true}))
        }).collect())
    }
    pub(super) fn places(&self) -> Said<Vec<Place>> {
        let v = self.ask(&["worktree", "ps", "--environment", "local"], QUICK)?;
        Ok(v["worktrees"].as_array().ok_or(Fail::Odd)?.iter().take(200)
            .filter(|w| w["hostId"] == "local" && w["isArchived"] != true)
            .map(|w| Place {
                id: w["worktreeId"].as_str().unwrap_or_default().into(),
                path: w["path"].as_str().unwrap_or_default().into(),
                name: [text(&w["repo"], 80), text(&w["displayName"], 80)].join(" · ").trim_matches([' ', '·']).into(),
            })
            .filter(place).collect())
    }
    /// The terminal Kinlink speaks from. Orca answers only callers with one, and it may type into it that mail is there.
    /// So it holds no shell that could take that for a command, only `kl orca-desk`, and closes with it.
    pub(super) fn open_desk(&self, p: &Place, kl: &Path) -> Said<String> {
        let path = kl.to_str().filter(|p| !p.contains(['"', '%', '^', '!', '\r', '\n'])).ok_or(Fail::Odd)?;
        let line = format!("\"{path}\" orca-desk & exit");
        let v = self.ask(&["terminal", "create", "--environment", "local", "--worktree", &selector(p), "--title", "Kinlink", "--shell", "cmd.exe", "--command", &line, "--keep-open"], QUICK)?;
        id(&v["terminal"]["handle"], &["term"]).ok_or(Fail::Odd)
    }
    pub(super) fn close_desk(&self, desk: &str) {
        let _ = self.ask(&["terminal", "close", "--environment", "local", "--terminal", desk], QUICK);
    }
    pub(super) fn open_run(&self, desk: &str, board: &str) -> Said<String> {
        let v = self.ask(&["orchestration", "run-create", "--environment", "local", "--from", desk, "--objective", &format!("Kinlink {board}")], QUICK)?;
        id(&v["runId"], &["run"]).ok_or(Fail::Odd)
    }
    pub(super) fn take_run(&self, desk: &str, run: &str) -> Said<()> {
        self.ask(&["orchestration", "run-use", "--environment", "local", "--from", desk, "--id", run], QUICK).map(|_| ())
    }
    /// One worker for one step. The text goes through a file that nobody can change until Orca has read it.
    pub(super) fn start(&self, b: &Board, s: &Step, n: usize) -> Said<Started> {
        let file = held(&s.text).map_err(|_| Fail::Odd)?;
        let (place, title, path) = (selector(&b.place), format!("Kinlink step {n}"), file.1.to_string_lossy().into_owned());
        let mut a = vec!["orchestration", "worker-start", "--environment", "local", "--from", &b.desk, "--run", &b.run, "--worktree", &place,
            "--agent", &s.agent, "--task-title", &title, "--spec-file", &path];
        if !s.model.is_empty() {
            a.extend(["--model", &s.model]);
            if !s.effort.is_empty() {
                a.extend(["--effort", &s.effort]);
            }
        }
        let v = self.ask(&a, START)?;
        let dispatch = id(&v["dispatchId"], &["ctx"]).ok_or(Fail::Odd)?;
        if v["state"] == "failed" {
            return Err(Fail::Refused(text(&v["lastError"], 300)));
        }
        Ok(Started { dispatch, run: id(&v["runId"], &["run"]) })
    }
    pub(super) fn rows(&self, run: &str) -> Said<Vec<Row>> {
        let v = self.ask(&["orchestration", "worker-list", "--environment", "local", "--run", run, "--limit", "100", "--full"], QUICK)?;
        Ok(v["workers"].as_array().ok_or(Fail::Odd)?.iter().filter(|w| w["runId"] == run).filter_map(|w| {
            let p = &w["projection"];
            let ended = matches!(w["workerState"].as_str(), Some("stopped" | "abandoned"));
            Some(Row {
                dispatch: id(&w["dispatchId"], &["ctx"])?,
                outcome: match p["outcome"].as_str() {
                    Some("succeeded") => "succeeded",
                    Some("stopped") => "stopped",
                    Some("failed") if ended => "stopped",
                    Some("failed") => "failed",
                    _ => "in_progress",
                },
                look: p["attention"]["requiresAction"] == true || w["observation"]["agentWait"].is_object(),
            })
        }).collect())
    }
    /// Mail between this Run and its workers. Reading it this way leaves it unread for Orca.
    pub(super) fn mail(&self, run: &str) -> Said<Vec<Mail>> {
        let v = self.ask(&["orchestration", "inbox", "--environment", "local", "--run", run, "--limit", "100", "--full"], QUICK)?;
        let all = v["messages"].as_array().ok_or(Fail::Odd)?;
        let mut mail: Vec<_> = all.iter().filter(|m| m["run_id"] == run).filter_map(|m| {
            let payload: Value = m["payload"].as_str().and_then(|p| outside::text(p).ok()).unwrap_or_default();
            let kind = match m["type"].as_str()? {
                "question" => "question",
                "worker_done" => "done",
                "escalation" => "escalation",
                "status" => "status",
                _ => return None,
            };
            // An answer goes to the worker, everything else comes from it.
            let to = m["to_handle"].as_str().and_then(|t| t.strip_prefix("dispatch:")).map(|d| json!(d));
            let (kind, dispatch) = match (kind, to) {
                (_, Some(d)) if m["thread_id"].is_string() => ("answer", id(&d, &["ctx"])?),
                ("status", _) => return None,
                (k, None) if m["to_handle"] == format!("run:{run}") => (k, id(&payload["dispatchId"], &["ctx"])?),
                _ => return None,
            };
            Some(Mail {
                id: id(if kind == "answer" { &m["thread_id"] } else { &m["id"] }, &["msg"])?,
                kind, dispatch,
                text: text(if kind == "question" && payload["question"].is_string() { &payload["question"] } else { &m["body"] }, 4000),
                stop: text(if payload["failureKind"].is_string() { &payload["failureKind"] } else { &payload["stopReason"] }, 40),
                resets: payload["resetsAt"].as_u64().map(|t| if t > 100_000_000_000 { t / 1000 } else { t }),
                order: m["sequence"].as_u64().unwrap_or(0),
            })
        }).collect();
        mail.sort_by_key(|m| m.order);
        Ok(mail)
    }
    pub(super) fn answer(&self, desk: &str, run: &str, question: &str, words: &str) -> Said<()> {
        let file = held(words).map_err(|_| Fail::Odd)?;
        self.ask(&["orchestration", "reply", "--environment", "local", "--from", desk, "--run", run, "--id", question, "--body-file", &file.1.to_string_lossy()], QUICK).map(|_| ())
    }
    pub(super) fn stop(&self, dispatch: &str) -> Said<()> {
        self.ask(&["orchestration", "worker-stop", "--environment", "local", "--dispatch", dispatch], Duration::from_secs(60)).map(|_| ())
    }
}
/// Writes a temporary file and keeps it open for reading only, so its bytes stay the approved ones.
fn held(words: &str) -> Result<(std::fs::File, tempfile::TempPath)> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut file = tempfile::Builder::new().prefix("kinlink-").suffix(".md").tempfile()?;
    file.write_all(words.as_bytes())?;
    file.flush()?;
    let path = file.into_temp_path();
    let mut guard = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path)?;
    let mut now = String::new();
    guard.read_to_string(&mut now)?;
    ensure!(now == words, "the text changed on the way");
    Ok((guard, path))
}
/// `kl orca-desk`: shows one line and throws away everything that is typed, until its terminal closes.
pub fn desk() {
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode};
    println!("Kinlink speaks to Orca from this tab while a board runs.\nTyping here does nothing. Close it when no board is running.");
    // Without the usual processing Ctrl+C is a letter like any other.
    // SAFETY: a mode of this process's own console, which stands for as long as it runs.
    unsafe { SetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), 0) };
    let mut b = [0; 1024];
    while std::io::stdin().read(&mut b).is_ok_and(|n| n > 0) {}
}
