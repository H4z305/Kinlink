//! How much of the owner's own AI allowance is used, read without a script and without touching a login.
//!
//! Codex is asked through its own `app-server`, which answers with percentages and times. Claude Code has no such
//! question. It hands the numbers to the status line command of its own settings, so Kinlink can, if the owner says so,
//! stand in front of that command. Only numbers and times are kept, on this PC, and no friend is ever told.
use super::*;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::mpsc::{RecvTimeoutError, channel},
    time::{Duration, Instant},
};

/// A reading older than this counts as unknown. The page says the same, from this number.
pub(crate) const OLD: u64 = 3600;
/// Starting Codex, and its question to its own service.
const LIMIT: Duration = Duration::from_secs(20);
/// Opening the page again within this time shows the reading there is.
const RECENT: u64 = 60;

fn folder(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}
/// Where a program may lie: the search path, then the places its installers use.
fn places(more: &[(&str, &str)]) -> Vec<PathBuf> {
    // Tests name one folder, so that they never find the owner's own programs.
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("KINLINK_TEST_TOOLS") {
        return vec![dir.into()];
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<_> = std::env::split_paths(&path).filter(|p| p.is_absolute()).collect();
    dirs.extend(more.iter().filter_map(|(var, rest)| Some(folder(var)?.join(rest))));
    dirs
}
/// The program that npm's `codex.cmd` leads to. Starting it directly leaves no other process in between.
fn behind_npm(dir: &Path) -> Option<PathBuf> {
    let package = dir.join("node_modules/@openai/codex");
    let inside = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut vendors = vec![package.join("vendor")];
    vendors.extend(inside(package.join("node_modules/@openai")).into_iter().map(|p| p.join("vendor")));
    vendors.into_iter().flat_map(inside).flat_map(|t| [t.join("bin/codex.exe"), t.join("codex/codex.exe")]).find(|p| p.is_file())
}
pub(super) fn codex_program() -> Option<PathBuf> {
    let dirs = places(&[
        ("APPDATA", "npm"),
        ("LOCALAPPDATA", "Programs/OpenAI/Codex/bin"),
        ("LOCALAPPDATA", "Microsoft/WinGet/Links"),
        ("LOCALAPPDATA", "pnpm"),
        ("USERPROFILE", ".local/bin"),
        ("USERPROFILE", ".codex/bin"),
        ("USERPROFILE", ".bun/bin"),
    ]);
    dirs.iter()
        .find_map(|d| Some(d.join("codex.exe")).filter(|p| p.is_file()).or_else(|| behind_npm(d)))
        .or_else(|| dirs.iter().map(|d| d.join("codex.cmd")).find(|p| p.is_file()))
}
pub(super) fn claude_program() -> Option<PathBuf> {
    let dirs = places(&[("USERPROFILE", ".local/bin"), ("APPDATA", "npm"), ("LOCALAPPDATA", "Microsoft/WinGet/Links")]);
    dirs.iter().flat_map(|d| [d.join("claude.exe"), d.join("claude.cmd")]).find(|p| p.is_file())
}
/// A program on the PATH, never one that lies in the folder Kinlink happens to run in.
#[cfg(windows)]
pub(super) fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).filter(|d| d.is_absolute()).map(|d| d.join(name)).find(|p| p.is_file())
}
#[cfg(windows)]
pub(super) fn orca_program() -> Option<PathBuf> {
    places(&[("LOCALAPPDATA", "Programs/orca/resources/bin")]).iter().map(|d| d.join("orca.exe")).find(|p| p.is_file())
}
#[cfg(windows)]
/// Reads Codex's allowance again when the last look is more than 10 minutes old. For a step that is about to start.
pub(super) fn renew(home: &Path) {
    let last = fs::read(home.join("usage-codex.json")).ok().and_then(|b| outside::json::<Value>(&b).ok());
    if last.and_then(|v| now().checked_sub(v["observed_at"].as_u64()?)).is_none_or(|age| age > 600) {
        ask_codex(home, codex_program(), LIMIT);
    }
}
/// What came of asking Codex. Each word has one sentence on the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Asked {
    Fresh,
    NotInstalled,
    SignedOut,
    /// No answer in time.
    Slow,
    /// It ended, or answered with something else.
    Odd,
    /// Windows couldn't start it.
    Blocked,
}
impl Asked {
    fn word(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::NotInstalled => "not_installed",
            Self::SignedOut => "signed_out",
            Self::Slow => "slow",
            Self::Odd => "odd",
            Self::Blocked => "blocked",
        }
    }
}
fn number(v: &Value, max: f64) -> Option<f64> {
    v.as_f64().filter(|n| (0.0..=max).contains(n))
}
/// One value per window, and nothing else of what a provider said.
fn window(v: &Value, used: &str, reset: &str) -> Option<(f64, Option<u64>)> {
    Some((number(&v[used], 100.)?, v[reset].as_u64()))
}
fn save(home: &Path, name: &str, mut v: Value) -> Result<()> {
    v["observed_at"] = json!(now());
    let tmp = home.join(format!("usage-{name}.{}.tmp", std::process::id()));
    fs::write(&tmp, v.to_string())?;
    fs::rename(&tmp, home.join(format!("usage-{name}.json"))).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    Ok(())
}
fn ask_codex(home: &Path, program: Option<PathBuf>, limit: Duration) -> Asked {
    let Some(program) = program else { return Asked::NotInstalled };
    let mut cmd = Command::new(program);
    cmd.arg("app-server").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).env_remove("ORCA_PAIRING_CODE");
    if let Some(dir) = folder("USERPROFILE") {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x08000000);
    let Ok(mut child) = cmd.spawn() else { return Asked::Blocked };
    // Whatever it started ends with it, when this function returns.
    #[cfg(windows)]
    let job = own_tree(std::os::windows::io::AsHandle::as_handle(&child));
    let end = Instant::now() + limit;
    let said = (|| {
        let mut stdin = child.stdin.take()?;
        let stdout = child.stdout.take()?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut lines = BufReader::new(stdout.take(4 << 20));
            loop {
                let mut line = vec![];
                match lines.read_until(b'\n', &mut line) {
                    Ok(n) if n > 0 && tx.send(line).is_ok() => {}
                    _ => return,
                }
            }
        });
        let mut ask = |id: u64, method: &str, params: Value| -> Result<Value, Asked> {
            // The protocol wants one word, without an answer, between the first question and the others.
            let word = if id == 2 { "{\"method\":\"initialized\"}\n" } else { "" };
            let line = format!("{word}{}\n", json!({"id":id,"method":method,"params":params}));
            stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush()).map_err(|_| Asked::Odd)?;
            loop {
                let line = rx.recv_timeout(end.saturating_duration_since(Instant::now())).map_err(|e| match e {
                    RecvTimeoutError::Timeout => Asked::Slow,
                    RecvTimeoutError::Disconnected => Asked::Odd,
                })?;
                // It also tells about things nobody asked for. Those have no number of ours.
                let v: Value = outside::json(&line).map_err(|_| Asked::Odd)?;
                if v["id"] == id {
                    return Ok(v);
                }
            }
        };
        Some((|| {
            let hello = ask(1, "initialize", json!({"clientInfo":{"name":"kinlink","version":update::VERSION}}))?;
            if !hello["result"].is_object() {
                return Err(Asked::Odd);
            }
            let v = ask(2, "account/rateLimits/read", json!({}))?;
            if v["error"].is_object() {
                // Asked only now, because with a login the answer would name the account.
                let who = ask(3, "account/read", json!({}))?;
                return Err(if who["result"].is_object() && who["result"]["account"].is_null() { Asked::SignedOut } else { Asked::Odd });
            }
            Ok(v)
        })())
    })()
    .unwrap_or(Err(Asked::Odd));
    #[cfg(windows)]
    drop(job);
    let _ = child.kill();
    let _ = child.wait();
    let v = match said {
        Ok(v) => v,
        Err(why) => return why,
    };
    let mut limits = serde_json::Map::new();
    for name in ["primary", "secondary"] {
        let w = &v["result"]["rateLimits"][name];
        if let (Some((used, reset)), Some(mins)) = (window(w, "usedPercent", "resetsAt"), w["windowDurationMins"].as_u64()) {
            limits.insert(name.into(), json!({"usedPercent":used,"windowDurationMins":mins,"resetsAt":reset}));
        }
    }
    if limits.is_empty() || save(home, "codex", json!({"result":{"rateLimits":limits}})).is_err() { Asked::Odd } else { Asked::Fresh }
}
/// Windows ends everything in this job when the handle closes, also when Kinlink itself ends without a word.
#[cfg(windows)]
pub fn own_tree(process: std::os::windows::io::BorrowedHandle<'_>) -> Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::*;
    // SAFETY: the caller lends a live process handle. We transfer ownership of the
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
            || AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(job)
    }
}

// ---- Claude Code's status line ----

/// Claude Code's own settings of this Windows user.
fn claude_settings() -> Result<PathBuf> {
    let dir = folder("CLAUDE_CONFIG_DIR").or_else(|| Some(folder("USERPROFILE")?.join(".claude"))).ok_or(anyhow!("no home"))?;
    let file = dir.join("settings.json");
    // A link stays a link: the file it leads to is changed.
    Ok(fs::canonicalize(&file).unwrap_or(file))
}
const PASS: &str = "claude-usage --pass | ";
/// Written so that Git Bash and PowerShell, the two that Claude Code uses on Windows, read it the same way.
fn hook(home: &Path) -> Result<String> {
    let plain = |p: &Path| -> Result<String> {
        let ok = |s: &str| !s.is_empty() && !s.starts_with(['~', '-']) && s.chars().all(|c| c.is_alphanumeric() || "/:._-~".contains(c));
        let form = |p: &Path| p.to_str().map(|s| s.strip_prefix(r"\\?\").unwrap_or(s).replace('\\', "/"));
        [Some(p.to_owned()), short(p)].into_iter().flatten().filter_map(|p| form(&p)).find(|s| ok(s)).ok_or(anyhow!("path"))
    };
    let kl = std::env::current_exe()?.with_file_name("kl.exe");
    ensure!(kl.is_file(), "kl.exe missing");
    Ok(format!("{} --home {} ", plain(&kl)?, plain(&std::path::absolute(home)?)?))
}
/// The old 8.3 form of a path, which has no spaces. Windows makes one on the system drive unless told otherwise.
#[cfg(windows)]
fn short(p: &Path) -> Option<PathBuf> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let mut out = [0u16; 1024];
    // SAFETY: a terminated string, and a buffer with its true length.
    let n = unsafe { windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(wide.as_ptr(), out.as_mut_ptr(), out.len() as u32) } as usize;
    (n > 0 && n < out.len()).then(|| std::ffi::OsString::from_wide(&out[..n]).into())
}
#[cfg(not(windows))]
fn short(_: &Path) -> Option<PathBuf> {
    None
}
/// Where the value of a top-level key stands in JSON that is known to be an object, and where the object begins.
fn span(s: &str, key: &str) -> (usize, Option<std::ops::Range<usize>>) {
    let b = s.as_bytes();
    let text_end = |from: usize| {
        let mut i = from + 1;
        while b[i] != b'"' {
            i += if b[i] == b'\\' { 2 } else { 1 };
        }
        i + 1
    };
    let open = s.find('{').unwrap_or(0);
    let (mut i, mut depth, mut name) = (open + 1, 1, None);
    while i < b.len() && depth > 0 {
        match b[i] {
            b'"' => {
                let end = text_end(i);
                if depth == 1 && name.is_none() {
                    name = Some(outside::text::<String>(&s[i..end]).unwrap_or_default());
                    i = end;
                    continue;
                }
                i = end;
            }
            b':' if depth == 1 && name.as_deref() == Some(key) => {
                let from = i + 1 + s[i + 1..].len() - s[i + 1..].trim_start().len();
                let (mut j, mut d) = (from, 0);
                while j < b.len() {
                    match b[j] {
                        b'"' => {
                            j = text_end(j);
                            continue;
                        }
                        b'{' | b'[' => d += 1,
                        b'}' | b']' | b',' if d == 0 => break,
                        b'}' | b']' => d -= 1,
                        _ => {}
                    }
                    j += 1;
                }
                return (open + 1, Some(from..from + s[from..j].trim_end().len()));
            }
            b',' if depth == 1 => {
                name = None;
                i += 1;
            }
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth -= 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    (open + 1, None)
}
/// The settings with another status line, or none. Every other character stays as it was.
fn with_line(old: &str, line: Option<&Value>) -> Result<String> {
    with_key(old, "statusLine", line.map(serde_json::to_string).transpose()?.as_deref())
}
/// A JSON object with another value under one key, or without the key. Every other character stays as it was.
pub(crate) fn with_key(old: &str, key: &str, raw: Option<&str>) -> Result<String> {
    let text = if old.trim().is_empty() { "{}" } else { old };
    let mut want: serde_json::Map<String, Value> = outside::text(text.trim_start_matches('\u{feff}'))?;
    let name = serde_json::to_string(key)?;
    let (open, at) = span(text, key);
    let out = match (raw, at) {
        (Some(v), Some(r)) => format!("{}{v}{}", &text[..r.start], &text[r.end..]),
        (Some(v), None) => {
            let comma = if want.is_empty() { "\n" } else { "," };
            format!("{}\n  {name}: {v}{comma}{}", &text[..open], &text[open..])
        }
        (None, None) => text.to_owned(),
        (None, Some(r)) => {
            // The key goes with its value and one comma: the one after it, or else the one before.
            let key = text[..r.start].rfind(&name).ok_or(anyhow!("escaped key"))?;
            let after = text[r.end..].trim_start();
            let (mut from, mut to) = (key, r.end);
            if let Some(rest) = after.strip_prefix(',') {
                to = text.len() - rest.len();
                from = text[..key].trim_end().len();
            } else if text[..key].trim_end().ends_with(',') {
                from = text[..key].trim_end().len() - 1;
            } else {
                from = text[..from].trim_end().len();
            }
            format!("{}{}", &text[..from], &text[to..])
        }
    };
    match raw {
        Some(v) => want.insert(key.into(), outside::text(v)?),
        None => want.remove(key),
    };
    // Proof that nothing else moved, before anything is written.
    ensure!(outside::text::<serde_json::Map<String, Value>>(out.trim_start_matches('\u{feff}'))? == want, "settings");
    Ok(out)
}
/// The text of the value under one key.
pub(crate) fn under_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    span(text, key).1.map(|r| &text[r])
}
fn ours(command: &str) -> bool {
    command.contains("kl.exe --home ") && command.contains(" claude-usage")
}
struct Line {
    file: PathBuf,
    text: String,
    now: Option<Value>,
}
impl Line {
    fn read() -> Result<Self> {
        Self::at(claude_settings()?)
    }
    fn at(file: PathBuf) -> Result<Self> {
        let text = match fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.into()),
        };
        let now = if text.trim().is_empty() {
            None
        } else {
            let v: serde_json::Map<String, Value> = outside::text(text.trim_start_matches('\u{feff}'))?;
            v.get("statusLine").cloned()
        };
        Ok(Self { file, text, now })
    }
    fn on(&self) -> bool {
        self.now.as_ref().and_then(|v| v["command"].as_str()).is_some_and(ours)
    }
    /// What the line would become: Kinlink reads along, and a command that was there gets the same input as before.
    fn wanted(&self, home: &Path) -> Result<Value> {
        let Some(old) = &self.now else {
            return Ok(json!({"type":"command","command":format!("{}claude-usage", hook(home)?)}));
        };
        let command = old["command"].as_str().filter(|c| old["type"] == "command" && !c.trim().is_empty()).ok_or(anyhow!("unknown status line"))?;
        ensure!(!ours(command), "already on");
        // One command can stand behind a pipe as it is. Several need a shell's own brackets, which differ.
        ensure!(!command.contains(['\n', ';', '&', '`']) && !command.trim_start().starts_with(['{', '(']), "compound");
        let mut next = old.clone();
        next["command"] = json!(format!("{}{PASS}{command}", hook(home)?));
        Ok(next)
    }
    fn write(&self, line: Option<&Value>) -> Result<()> {
        let next = with_line(&self.text, line)?;
        ensure!(fs::read_to_string(&self.file).unwrap_or_default() == self.text, "changed meanwhile");
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = self.file.with_file_name(format!("settings.json.{}.tmp", std::process::id()));
        fs::write(&tmp, next)?;
        fs::rename(&tmp, &self.file).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })?;
        Ok(())
    }
}
/// The line without Kinlink. None when it was only Kinlink's.
fn without(line: &Value) -> Option<Value> {
    let command = line["command"].as_str()?;
    let (_, rest) = command.split_once(PASS)?;
    let mut old = line.clone();
    old["command"] = json!(rest);
    Some(old)
}
fn claude_state() -> &'static str {
    match Line::read() {
        _ if claude_program().is_none() => "not_installed",
        Ok(l) if l.on() => "on",
        Ok(_) => "off",
        Err(_) => "unreadable",
    }
}
pub(crate) fn states() -> Value {
    json!({"claude":claude_state(),"codex":if codex_program().is_some() { "installed" } else { "not_installed" },"old_after":OLD})
}
/// The window's requests about usage. They read or change this PC only.
pub async fn command(home: &Path, a: &[String]) -> Result<Value> {
    let (home, a) = (home.to_owned(), a.to_vec());
    tokio::task::spawn_blocking(move || {
        let words: Vec<_> = a.iter().map(String::as_str).collect();
        match words.as_slice() {
            ["refresh", how @ ("open" | "now")] => {
                static ONE: Mutex<()> = Mutex::new(());
                let Ok(_one) = ONE.try_lock() else { return Ok(json!({"codex":"reading"})) };
                let last = fs::read(home.join("usage-codex.json")).ok().and_then(|b| outside::json::<Value>(&b).ok());
                let age = last.and_then(|v| now().checked_sub(v["observed_at"].as_u64()?));
                let said = if *how == "open" && age.is_some_and(|a| a < RECENT) { Asked::Fresh } else { ask_codex(&home, codex_program(), LIMIT) };
                Ok(json!({"codex":said.word()}))
            }
            ["manual", short, week] => {
                let read = |s: &str| -> Result<Option<f64>> {
                    if s.is_empty() {
                        return Ok(None);
                    }
                    Ok(Some(s.parse::<f64>().ok().filter(|n| (0.0..=100.).contains(n)).ok_or(Reason::BadText)?))
                };
                let (short, week) = (read(short)?, read(week)?);
                ensure!(short.is_some() || week.is_some(), Reason::BadText);
                save(&home, "manual", json!({"5h":{"used":short},"7d":{"used":week}}))?;
                Ok(json!(true))
            }
            ["manual", "clear"] => {
                let _ = fs::remove_file(home.join("usage-manual.json"));
                Ok(json!(true))
            }
            // The exact change, before anything is changed. Settings may hold secrets, so only this one entry is shown.
            ["claude", "preview"] => {
                let line = Line::read()?;
                match line.wanted(&home) {
                    Ok(next) => Ok(json!({"file":line.file.to_string_lossy().trim_start_matches(r"\\?\"),"before":line.now,"after":next,"token":line.token(&next)})),
                    Err(e) => Ok(json!({"cannot":if e.to_string() == "path" { "path" } else { "line" }})),
                }
            }
            ["claude", "on", token] => {
                let line = Line::read()?;
                let next = line.wanted(&home)?;
                ensure!(line.token(&next) == *token, "changed meanwhile");
                line.write(Some(&next))?;
                Ok(json!(true))
            }
            ["claude", "off"] => {
                claude_off()?;
                let _ = fs::remove_file(home.join("usage-claude.json"));
                Ok(json!(true))
            }
            _ => bail!("invalid command"),
        }
    })
    .await?
}
impl Line {
    fn off(&self) -> Result<()> {
        if self.on() {
            self.write(self.now.as_ref().and_then(without).as_ref())?;
        }
        Ok(())
    }
    fn token(&self, next: &Value) -> String {
        blake3::hash(format!("{}\0{next}", self.text).as_bytes()).to_hex().to_string()
    }
}
/// Also what the uninstaller runs, so no status line is left that calls a program that is gone.
pub fn claude_off() -> Result<()> {
    Line::read()?.off()
}
/// `kl --home DIR claude-usage [--pass]`, run by Claude Code itself with its status on stdin. It must never get in the
/// way: whatever goes wrong here, the command behind it gets its input, and the line shows something.
pub fn status_line(home: &Path, pass: bool) {
    let mut input = vec![];
    let _ = std::io::stdin().lock().take(1 << 20).read_to_end(&mut input);
    if pass {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(&input).and_then(|()| out.flush());
    }
    let limits = outside::json::<Value>(&input).map(|v| v["rate_limits"].clone()).unwrap_or_default();
    let mut kept = serde_json::Map::new();
    let mut line = vec![];
    for (name, short) in [("five_hour", "5h"), ("seven_day", "7d")] {
        if let Some((used, reset)) = window(&limits[name], "used_percentage", "resets_at") {
            kept.insert(name.into(), json!({"used_percentage":used,"resets_at":reset}));
            line.push(format!("{short} {used:.0}%"));
        }
    }
    if !kept.is_empty() && home.join("identity.key").is_file() {
        let _ = save(home, "claude", json!({"rate_limits":kept}));
    }
    if !pass {
        println!("{}", if line.is_empty() { "Kinlink".into() } else { line.join(" · ") });
    }
}
#[cfg(all(test, windows))]
mod tests;
