//! Every AI program Kinlink knows, as one table, and what it can honestly do with each of them on this PC.
//!
//! Looking for them reads file names, whether a sign-in is there, and two local addresses. It starts none of them and never
//! opens a sign-in. Only the owner's click asks one a question, and only their approval of the exact change adds Kinlink to
//! its tools.
use super::*;
use std::{collections::BTreeMap, fs, io::{Read, Write}, net::{SocketAddr, TcpStream}, time::{Duration, Instant}};
mod connect;
#[cfg(test)]
mod tests;

/// How Kinlink works with it in a folder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Claude Code's own stream: a question before every tool.
    Claude,
    /// Codex's own app-server: reads by itself, asks before anything else.
    Codex,
    /// The Agent Client Protocol, with the words that start it.
    Acp(&'static [&'static str]),
    /// A bare terminal. Nothing it does comes past Kinlink.
    Window,
    /// Answers only, from a server on this PC.
    Local(u16),
    /// Only Orca knows how to run it.
    Orca,
    /// No way in, and the word that says why.
    No(&'static str),
}
/// Names that lead to the entries in a settings file. Several, where versions differ; the first is for new ones.
type Paths = &'static [&'static [&'static str]];
/// A settings file, by a variable of Windows and the rest of the path.
type At = (&'static str, &'static str);
/// How to see whether Kinlink is on its list, without starting it where that can be avoided.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Seen {
    /// `mcp get kinlink` answers.
    Asked,
    Json(At, Paths),
    /// The lines below `mcp_servers:`.
    Yaml(&'static [At]),
}
/// How Kinlink gets on its list of tools.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tools {
    /// Its own command, as its help describes it. `{kl}` stands for Kinlink's program, `{args}` for the words after it, and
    /// `{--x=args}` for the same with `--x=` before each. Without `undo` words, Kinlink takes its entry out of the file itself.
    /// `yes`: it asks back whether it is meant.
    Command { add: &'static [&'static str], undo: &'static [&'static str], seen: Seen, yes: bool },
    /// A settings file its makers document, and what an entry has beside the command.
    File(At, &'static [(&'static str, &'static str)]),
    No,
}
const USUAL: Paths = &[&["mcpServers"]];
const REMOVE: &[&str] = &["mcp", "remove", "kinlink"];
const REMOVE_USER: &[&str] = &["mcp", "remove", "--scope", "user", "kinlink"];
pub struct Ai {
    pub id: &'static str,
    pub name: &'static str,
    programs: &'static [&'static str],
    /// Beyond the search path and the folders all installers share.
    places: &'static [(&'static str, &'static str)],
    pub way: Way,
    tools: Tools,
    /// Files that are there once someone signed in. Only whether they exist is looked at.
    signed: &'static [(&'static str, &'static str)],
    /// Without such a file nobody is signed in.
    sure: bool,
    /// Its names in Orca.
    orca: &'static [&'static str],
}
const NONE: Ai = Ai { id: "", name: "", programs: &[], places: &[], way: Way::Window, tools: Tools::No, signed: &[], sure: false, orca: &[] };
const HOME: &str = "USERPROFILE";
const LOCAL: &str = "LOCALAPPDATA";
pub const ALL: [Ai; 18] = [
    Ai { id: "claude", name: "Claude Code", programs: &["claude"], way: Way::Claude, tools: Tools::Command { add: &["mcp", "add", "--transport", "stdio", "--scope", "user", "kinlink", "--", "{kl}", "{args}"], undo: REMOVE_USER, seen: Seen::Asked, yes: false }, sure: true, orca: &["claude"],
        signed: &[("CLAUDE_CONFIG_DIR", ".credentials.json"), (HOME, ".claude/.credentials.json")], ..NONE },
    Ai { id: "codex", name: "Codex", programs: &["codex"], way: Way::Codex, tools: Tools::Command { add: &["mcp", "add", "kinlink", "--", "{kl}", "{args}"], undo: REMOVE, seen: Seen::Asked, yes: false }, orca: &["codex"],
        places: &[(LOCAL, "Programs/OpenAI/Codex/bin"), (HOME, ".codex/bin")],
        signed: &[("CODEX_HOME", "auth.json"), (HOME, ".codex/auth.json")], ..NONE },
    Ai { id: "gemini", name: "Gemini CLI", programs: &["gemini"], way: Way::Acp(&["--acp"]), tools: Tools::Command { add: &["mcp", "add", "--scope", "user", "kinlink", "{kl}", "--", "{args}"], undo: REMOVE_USER, seen: Seen::Json((HOME, ".gemini/settings.json"), USUAL), yes: false }, orca: &["gemini"],
        signed: &[(HOME, ".gemini/oauth_creds.json")], ..NONE },
    Ai { id: "antigravity", name: "Antigravity CLI", programs: &["agy"], places: &[(LOCAL, "agy/bin")], way: Way::Acp(&["acp"]), tools: Tools::Command { add: &["mcp", "add", "kinlink", "--", "{kl}", "{args}"], undo: REMOVE, seen: Seen::Json((HOME, ".gemini/config/mcp_config.json"), USUAL), yes: false },
        orca: &["antigravity"], ..NONE },
    Ai { id: "copilot", name: "GitHub Copilot CLI", programs: &["copilot"], way: Way::Acp(&["--acp"]), orca: &["copilot"],
        tools: Tools::File((HOME, ".copilot/mcp-config.json"), &[("type", "\"local\""), ("tools", "[\"*\"]")]), ..NONE },
    Ai { id: "opencode", name: "OpenCode", programs: &["opencode", "opencode2"], places: &[(HOME, ".opencode/bin")], way: Way::Acp(&["acp"]),
        // Its version 2 keeps them one step deeper than version 1 did.
        tools: Tools::Command { add: &["mcp", "add", "--global", "kinlink", "--", "{kl}", "{args}"], undo: &[], seen: Seen::Json((HOME, ".config/opencode/opencode.json"), &[&["mcp", "servers"], &["mcp"]]), yes: false }, signed: &[(HOME, ".local/share/opencode/auth.json")], orca: &["opencode", "opencode2"], ..NONE },
    Ai { id: "hermes", name: "Hermes", programs: &["hermes"], places: &[(LOCAL, "hermes/hermes-agent/venv/Scripts")], way: Way::Acp(&["acp"]),
        tools: Tools::Command { add: &["mcp", "add", "kinlink", "--command", "{kl}", "--args", "{args}"], undo: REMOVE, seen: Seen::Yaml(&[("HERMES_HOME", "config.yaml"), (LOCAL, "hermes/config.yaml")]), yes: true }, signed: &[("HERMES_HOME", "auth.json"), (LOCAL, "hermes/auth.json")], orca: &["hermes"], ..NONE },
    Ai { id: "dsh", name: "DeepSeek Harness", programs: &["dsh"], places: &[(LOCAL, "Programs/DeepSeek Harness/resources/runtime/cli/bin")],
        way: Way::Acp(&["--profile", "acp"]), orca: &["dsh"], ..NONE },
    Ai { id: "aider", name: "Aider", programs: &["aider"], orca: &["aider"], ..NONE },
    Ai { id: "cursor", name: "Cursor CLI", programs: &["cursor-agent"], places: &[(LOCAL, "cursor-agent")], way: Way::Orca, orca: &["cursor"],
        tools: Tools::File((HOME, ".cursor/mcp.json"), &[]), ..NONE },
    Ai { id: "grok", name: "Grok", programs: &["grok"], places: &[(HOME, ".grok/bin")], way: Way::Orca, orca: &["grok"], ..NONE },
    Ai { id: "pi", name: "Pi", programs: &["pi"], way: Way::Orca, orca: &["pi"], ..NONE },
    Ai { id: "muse", name: "Muse", programs: &["muse"], way: Way::Orca, orca: &["muse"], ..NONE },
    Ai { id: "ollama", name: "Ollama", programs: &["ollama"], places: &[(LOCAL, "Programs/Ollama")], way: Way::Local(11434), ..NONE },
    Ai { id: "lmstudio", name: "LM Studio", programs: &["lms", "LM Studio"], places: &[(HOME, ".lmstudio/bin"), (LOCAL, "Programs/LM Studio")],
        way: Way::Local(1234), tools: Tools::File((HOME, ".lmstudio/mcp.json"), &[]), ..NONE },
    Ai { id: "claude-app", name: "Claude Desktop", places: &[(LOCAL, "AnthropicClaude/claude.exe")], way: Way::No("window_only"),
        tools: Tools::File(("APPDATA", "Claude/claude_desktop_config.json"), &[]), ..NONE },
    Ai { id: "cursor-app", name: "Cursor", places: &[(LOCAL, "Programs/cursor/Cursor.exe")], way: Way::No("window_only"),
        tools: Tools::File((HOME, ".cursor/mcp.json"), &[]), ..NONE },
    Ai { id: "perplexity", name: "Perplexity", places: &[(LOCAL, "Programs/Perplexity/Perplexity.exe")], way: Way::No("window_only"), ..NONE },
];
/// Kinds of agents a friend may hear of, and that Kinlink has a name for: the names Orca uses.
pub(crate) fn kinds() -> impl Iterator<Item = &'static str> {
    ALL.iter().flat_map(|a| a.orca).copied()
}
fn known(id: &str) -> Result<&'static Ai> {
    ALL.iter().find(|a| a.id == id).ok_or(anyhow!("unknown AI"))
}

/// Where to look. Tests hand in a made-up PC.
#[derive(Clone, Default)]
pub(crate) struct Pc {
    dirs: Vec<PathBuf>,
    vars: BTreeMap<&'static str, PathBuf>,
    /// Tests look into `dirs` only, so none of them finds the owner's own programs.
    only: bool,
}
/// Folders that npm, pnpm, bun, WinGet, pipx, Scoop and cargo put their programs in.
const SHARED: [(&str, &str); 9] = [
    ("APPDATA", "npm"), (LOCAL, "pnpm"), (LOCAL, "pnpm/bin"), (HOME, ".bun/bin"), (LOCAL, "Microsoft/WinGet/Links"), (HOME, ".local/bin"),
    (HOME, "scoop/shims"), (HOME, ".cargo/bin"), ("PROGRAMFILES", "nodejs"),
];
impl Pc {
    pub(crate) fn here() -> Self {
        let vars = [HOME, LOCAL, "APPDATA", "PROGRAMFILES", "CLAUDE_CONFIG_DIR", "CODEX_HOME", "HERMES_HOME"].into_iter()
            .filter_map(|v| Some((v, std::env::var_os(v).map(PathBuf::from).filter(|p| p.is_absolute())?))).collect();
        #[cfg(debug_assertions)]
        if let Some(dir) = std::env::var_os("KINLINK_TEST_TOOLS") {
            return Self { dirs: vec![dir.into()], vars, only: true };
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        Self { dirs: std::env::split_paths(&path).filter(|p| p.is_absolute()).collect(), vars, only: false }
    }
    fn at(&self, places: &[(&'static str, &'static str)]) -> impl Iterator<Item = PathBuf> {
        places.iter().filter_map(|(var, rest)| Some(self.vars.get(var)?.join(rest.replace('/', "\\")))).collect::<Vec<_>>().into_iter()
    }
    /// The program, never one that lies in the folder Kinlink happens to run in.
    fn find(&self, ai: &Ai) -> Option<PathBuf> {
        let more = |p| if self.only { vec![] } else { self.at(p).collect::<Vec<_>>() };
        if ai.programs.is_empty() {
            return more(ai.places).into_iter().find(|p| p.is_file());
        }
        let dirs: Vec<_> = self.dirs.iter().cloned().chain(more(ai.places)).chain(more(&SHARED)).collect();
        // A program before a starter of the same name for something that isn't installed.
        let all = || dirs.iter().flat_map(|d| ai.programs.iter().flat_map(move |n| ["exe", "cmd"].map(|e| d.join(format!("{n}.{e}"))))).filter(|p| p.is_file());
        all().find(|p| !starter(p)).or_else(|| all().next())
    }
}
/// VS Code puts a `copilot` on the path that only offers to install the real one.
fn starter(p: &Path) -> bool {
    p.parent().and_then(|d| d.file_name()).is_some_and(|n| n.eq_ignore_ascii_case("copilot-shim"))
}

/// What came of the last question the owner asked it.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Tried {
    at: u64,
    ok: bool,
    ms: u64,
    /// signin, slow, unasked, model or failed.
    why: String,
}
/// One the owner added: a known one in an unusual place, or a program of their own that opens in a terminal.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Hand {
    id: String,
    name: String,
    path: String,
}
/// `ais.json` in the profile. Nothing in it is secret, and a broken one counts as empty.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    hidden: Vec<String>,
    hand: Vec<Hand>,
    tried: BTreeMap<String, Tried>,
}
fn kept(home: &Path) -> Kept {
    fs::read(home.join("ais.json")).ok().and_then(|b| outside::json(&b).ok()).unwrap_or_default()
}
fn keep<T>(home: &Path, f: impl FnOnce(&mut Kept) -> Result<T>) -> Result<T> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap();
    let mut k = kept(home);
    let out = f(&mut k)?;
    let mut file = tempfile::NamedTempFile::new_in(home)?;
    file.write_all(&serde_json::to_vec(&k)?)?;
    file.persist(home.join("ais.json"))?;
    Ok(out)
}

/// One AI on this PC.
#[derive(Clone, Serialize)]
pub struct Found {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    pub way: Way,
    pub path: Option<PathBuf>,
    /// ready, signin, unusable, off or unknown.
    pub state: &'static str,
    pub why: &'static str,
    /// each, own, never or none: what Kinlink can promise about asking the owner first.
    pub asks: &'static str,
    /// folder, local or app.
    pub kind: &'static str,
    /// Orca lists it as installed: under this name.
    pub orca: Option<String>,
    pub models: Vec<String>,
    pub hidden: bool,
    pub hand: bool,
    /// codex or claude, where the allowance can be read. Empty: it can't.
    pub quota: &'static str,
    tried: Option<Tried>,
}
impl Found {
    /// Kinlink itself can start it.
    pub fn runs(&self) -> bool {
        !matches!(self.way, Way::Orca | Way::No(_)) && self.path.is_some() && !matches!(self.state, "unusable" | "off")
    }
}
fn when(p: &Path) -> u64 {
    fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}
fn row(pc: &Pc, k: &Kept, ai: &'static Ai, orca: &[String]) -> Option<Found> {
    let hand = k.hand.iter().find(|h| h.id == ai.id).map(|h| PathBuf::from(&h.path)).filter(|p| p.is_file());
    let by_hand = hand.is_some();
    // Codex behind npm is found as the program itself, the one that is also asked for the allowance.
    let path = hand.or_else(|| if ai.id == "codex" && !pc.only { usage::codex_program() } else { None }).or_else(|| pc.find(ai))
        .map(|p| PathBuf::from(p.to_string_lossy().replace('/', "\\")));
    let in_orca = ai.orca.iter().find(|n| orca.iter().any(|o| o == *n)).map(|n| n.to_string());
    let tried = k.tried.get(ai.id).cloned();
    let models = match ai.way { Way::Local(port) => models(ai.id, port), _ => Err("") };
    if path.is_none() && in_orca.is_none() && models.is_err() {
        return None;
    }
    let signed = pc.at(ai.signed).filter(|p| p.is_file()).map(|p| when(&p)).max();
    let (state, why) = match ai.way {
        _ if path.as_deref().is_some_and(starter) => ("unusable", "starter"),
        Way::No(why) => ("unusable", why),
        Way::Local(_) => match &models {
            Ok(m) if m.is_empty() => ("unusable", "no_models"),
            Ok(_) => ("ready", ""),
            Err("") => ("off", ""),
            Err(why) => ("unusable", *why),
        },
        Way::Orca if in_orca.is_none() => ("unusable", "orca_only"),
        // What a real question showed counts more than a file, until someone signs in again.
        _ => match &tried {
            Some(t) if t.ok => ("ready", "tried"),
            Some(t) if t.why == "signin" && signed.is_none_or(|s| s <= t.at) => ("signin", "tried"),
            Some(t) if !t.ok && signed.is_none_or(|s| s <= t.at) => ("unknown", "last"),
            _ if signed.is_some() => ("ready", "signed"),
            _ if ai.sure => ("signin", ""),
            _ if path.is_none() => ("unknown", "orca"),
            _ => ("unknown", ""),
        },
    };
    let (asks, kind) = match ai.way {
        Way::Claude => ("each", "folder"),
        Way::Codex | Way::Acp(_) => ("own", "folder"),
        Way::Window | Way::Orca => ("never", "folder"),
        Way::Local(_) => ("none", "local"),
        Way::No(_) => ("none", "app"),
    };
    Some(Found { id: ai.id.into(), name: ai.name.into(), way: ai.way, path, state, why, asks, kind, orca: in_orca, models: models.unwrap_or_default(),
        hidden: k.hidden.iter().any(|h| h == ai.id), hand: by_hand, quota: match ai.id { "codex" => "codex", "claude" => "claude", _ => "" }, tried })
}
fn all(pc: &Pc, k: &Kept, orca: &[String]) -> Vec<Found> {
    // Two of them are asked over a local address, so nobody waits for one after the other.
    let mut out: Vec<Found> = std::thread::scope(|s| {
        let jobs: Vec<_> = ALL.iter().map(|ai| s.spawn(move || row(pc, k, ai, orca))).collect();
        jobs.into_iter().filter_map(|j| j.join().ok().flatten()).collect()
    });
    out.extend(k.hand.iter().filter(|h| known(&h.id).is_err()).map(|h| {
        let path = PathBuf::from(&h.path);
        let there = path.is_file();
        Found { id: h.id.clone(), name: h.name.clone(), way: Way::Window, path: Some(path), state: if there { "unknown" } else { "unusable" }, why: if there { "" } else { "gone" },
            asks: "never", kind: "folder", orca: None, models: vec![], hidden: k.hidden.contains(&h.id), hand: true, quota: "", tried: None }
    }));
    out
}
/// What Kinlink itself can start, for the Workers page. Orca isn't asked.
pub fn usable(home: &Path) -> Vec<Found> {
    all(&Pc::here(), &kept(home), &[]).into_iter().filter(|f| f.runs() && !f.hidden).collect()
}
/// What Orca lists, if the owner works with Orca and it answers in time.
fn from_orca(home: &Path) -> (&'static str, Vec<String>) {
    if board::link::choice(home).works != "yes" {
        return ("", vec![]);
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || { let _ = tx.send(board::orca_agents()); });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(ids)) => ("ready", ids),
        Ok(Err(word)) => (word, vec![]),
        Err(_) => ("orca_slow", vec![]),
    }
}
fn list(home: &Path) -> Value {
    let (state, orca) = from_orca(home);
    json!({"orca":state,"items":all(&Pc::here(), &kept(home), &orca),"known":ALL.iter().filter(|a| !a.programs.is_empty()).map(|a| json!([a.id, a.name])).collect::<Vec<_>>()})
}
/// Kept so that the page can say when an AI last answered. `why` is one of our own words.
pub fn note_try(home: &Path, id: &str, ok: bool, ms: u64, why: &str) -> Result<()> {
    keep(home, |k| {
        k.tried.insert(id.into(), Tried { at: now(), ok, ms, why: why.into() });
        k.tried.retain(|id, _| known(id).is_ok());
        Ok(())
    })
}
/// The owner named a program. It is only written down here, not started.
fn add(home: &Path, id: &str, name: &str, path: &str) -> Result<Value> {
    let p = Path::new(path);
    let ends = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("cmd"));
    ensure!(path.len() <= 500 && p.is_absolute() && !path.starts_with(r"\\") && ends && p.is_file() && !path.contains(review::smuggled), Reason::BadText);
    let entry = match known(id) {
        Ok(ai) => Hand { id: ai.id.into(), name: ai.name.into(), path: path.into() },
        Err(_) => {
            let name = names::tidy(name)?;
            Hand { id: format!("own-{}", &blake3::hash(path.to_lowercase().as_bytes()).to_hex()[..12]), name, path: path.into() }
        }
    };
    keep(home, |k| {
        k.hand.retain(|h| h.id != entry.id);
        ensure!(k.hand.len() < 20, "too many");
        k.hidden.retain(|h| *h != entry.id);
        k.hand.push(entry);
        Ok(json!(true))
    })
}

/// One question over plain HTTP to a server on this PC, and to nowhere else. `go` says whether the owner still wants it.
fn http(port: u16, path: &str, body: Option<&Value>, limit: Duration, go: &dyn Fn() -> bool) -> Result<(u16, Vec<u8>)> {
    let end = Instant::now() + limit;
    let mut io = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(700))?;
    io.set_read_timeout(Some(Duration::from_millis(200)))?;
    io.set_write_timeout(Some(Duration::from_secs(5)))?;
    let body = body.map(Value::to_string).unwrap_or_default();
    let method = if body.is_empty() { "GET" } else { "POST" };
    // HTTP 1.0: the answer comes in one piece and ends with the connection.
    let ask = format!("{method} {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    io.write_all(ask.as_bytes())?;
    let (mut all, mut b) = (vec![], [0; 16384]);
    loop {
        ensure!(go(), "stopped");
        ensure!(Instant::now() < end, Reason::Timeout);
        match io.read(&mut b) {
            Ok(0) => break,
            Ok(n) => all.extend_from_slice(&b[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) if !all.is_empty() => break,
            Err(e) => return Err(e.into()),
        }
        ensure!(all.len() <= 4 << 20, "too long");
    }
    let at = all.windows(4).position(|w| w == b"\r\n\r\n").ok_or(anyhow!("no HTTP"))?;
    let head = std::str::from_utf8(&all[..at])?;
    let code = head.strip_prefix("HTTP/1.").and_then(|h| h.get(2..5)).and_then(|c| c.parse().ok()).ok_or(anyhow!("no HTTP"))?;
    Ok((code, all.split_off(at + 4)))
}
fn port(usual: u16) -> u16 {
    // Tests bring their own server, or none.
    #[cfg(debug_assertions)]
    if std::env::var_os("KINLINK_TEST_TOOLS").is_some() {
        return std::env::var(format!("KINLINK_TEST_PORT_{usual}")).ok().and_then(|p| p.parse().ok()).unwrap_or(9);
    }
    usual
}
/// The models a local server offers for answers. The word: something is there and isn't what was expected.
fn models(id: &str, usual: u16) -> Result<Vec<String>, &'static str> {
    let path = if id == "ollama" { "/api/tags" } else { "/v1/models" };
    let (code, body) = match http(port(usual), path, None, Duration::from_secs(3), &|| true) {
        Ok(r) => r,
        Err(e) if e.downcast_ref::<std::io::Error>().is_some() => return Err(""),
        Err(_) => return Err("strange"),
    };
    if matches!(code, 401 | 403) {
        return Err("key");
    }
    let v: Value = outside::json(&body).map_err(|_| "strange")?;
    let items = v[if id == "ollama" { "models" } else { "data" }].as_array().ok_or("strange")?;
    let model = |m: &Value| {
        let name = m[if id == "ollama" { "name" } else { "id" }].as_str()?;
        // Models that only turn text into numbers can't answer. Ollama says so; elsewhere the name does.
        let talks = m["capabilities"].as_array().map_or(!name.to_lowercase().contains("embed"), |c| c.iter().any(|c| c == "completion"));
        (talks && !name.is_empty() && name.len() <= 200 && !name.contains(review::smuggled) && !name.contains(char::is_control)).then(|| name.to_owned())
    };
    Ok(items.iter().take(300).filter_map(model).collect())
}
/// One answer of a local model. No tools, no files, no memory of earlier questions.
pub fn answer(id: &str, model: &str, prompt: &str, limit: Duration, go: &dyn Fn() -> bool) -> Result<String> {
    let Way::Local(usual) = known(id)?.way else { bail!("not local") };
    ensure!(models(id, usual).is_ok_and(|m| m.iter().any(|n| n == model)), "no such model");
    let ask = json!({"model":model,"stream":false,"messages":[{"role":"user","content":prompt}]});
    let (code, body) = http(port(usual), "/v1/chat/completions", Some(&ask), limit, go)?;
    ensure!(code == 200, "refused");
    let v: Value = outside::json(&body)?;
    let said = v["choices"][0]["message"]["content"].as_str().ok_or(anyhow!("no answer"))?;
    // Some models think aloud first.
    let said = said.rsplit_once("</think>").map_or(said, |(_, s)| s).trim();
    ensure!(!said.is_empty(), "no answer");
    Ok(said.into())
}

/// The window's requests. No other way leads here: not the pipe, not MCP, not a friend.
pub async fn window(home: &Path, args: &[String]) -> Result<Value> {
    let (home, args) = (home.to_owned(), args.to_vec());
    tokio::task::spawn_blocking(move || {
        let words: Vec<_> = args.iter().map(String::as_str).collect();
        match words.as_slice() {
            ["list"] => Ok(list(&home)),
            // For setup and My projects, which only want names. Orca isn't asked.
            ["found"] => Ok(json!(all(&Pc::here(), &kept(&home), &[]).iter().filter(|f| !f.hidden && f.why != "starter").map(|f| json!({"id":f.id,"name":f.name,"kind":f.kind})).collect::<Vec<_>>())),
            [how @ ("hide" | "show"), id] => keep(&home, |k| {
                ensure!(known(id).is_ok() || k.hand.iter().any(|h| h.id == *id), "unknown AI");
                k.hidden.retain(|h| h != id);
                if *how == "hide" { k.hidden.push(id.to_string()) }
                Ok(json!(true))
            }),
            ["add", id, name, path] => add(&home, id, name, path),
            ["remove", id] => keep(&home, |k| { k.hand.retain(|h| h.id != *id); k.hidden.retain(|h| h != id); Ok(json!(true)) }),
            ["tools", ..] => connect::command(&home, &Pc::here(), &words[1..]),
            _ => bail!("unknown command"),
        }
    }).await?
}
