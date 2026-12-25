//! "Bring in what you already have": which projects and skills are on this PC. Kinlink only remembers where they are. It
//! moves, copies and changes nothing. The list is encrypted in the profile, and only the owner's window can ask for it: not
//! the pipe, not MCP, not a friend. Nothing found here is written to the log.
//!
//! A search looks at names. The only words it reads are the title and first line of a README.md or SKILL.md.
use super::*;
use std::{
    fs::{self, Metadata},
    io::Read,
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    time::{Duration, Instant},
};

const FILE: &str = "things.bin";
/// A search ends after this long, this many folders or this many finds, and says so.
const TIME: Duration = Duration::from_secs(60);
const FOLDERS: usize = 60_000;
const FINDS: usize = 3000;
const DEEP: usize = 8;
/// Of a README or SKILL.md.
const HEAD: u64 = 2048;

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub(crate) struct Thing {
    pub id: String,
    /// project or skill
    pub kind: String,
    pub name: String,
    pub path: String,
    /// What it is built with, by its marker: rust, node, python, dotnet, go, ai or git.
    pub made: String,
    pub git: bool,
    /// When something in it changed last, as far as its folder shows.
    pub used: u64,
    pub about: String,
    /// Orca knows this folder.
    pub orca: bool,
    pub missing: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    folders: Vec<String>,
    /// Never looked into and never shown, with everything below.
    never: Vec<String>,
    things: Vec<Thing>,
    /// What earlier searches found, so that new finds can be marked.
    seen: std::collections::HashSet<String>,
    at: u64,
}
#[derive(Default)]
struct Search {
    running: bool,
    folders: usize,
    found: Vec<Thing>,
    /// done, time, many or stopped
    end: &'static str,
    /// Folders Windows didn't let Kinlink open.
    shut: usize,
    orca: &'static str,
}
static SEARCH: Mutex<Option<Search>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);

fn low(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}
/// `path` is `root` or lies below it.
fn under(path: &str, root: &str) -> bool {
    let (path, root) = (low(path), low(root));
    path == root || path.strip_prefix(&root).is_some_and(|r| r.starts_with('\\'))
}
fn id(kind: &str, path: &str) -> String {
    blake3::hash(format!("{kind}\0{}", low(path)).as_bytes()).to_hex()[..16].to_owned()
}
#[cfg(windows)]
fn attributes(m: &Metadata) -> u32 {
    std::os::windows::fs::MetadataExt::file_attributes(m)
}
#[cfg(not(windows))]
fn attributes(m: &Metadata) -> u32 {
    if m.is_symlink() { 0x400 } else { 0 }
}
/// A link, or something whose content is only in the cloud. Opening the latter would download it.
fn elsewhere(m: &Metadata) -> bool {
    attributes(m) & (0x400 | 0x1000 | 0x4_0000 | 0x40_0000) != 0
}
/// Folders that are never opened, wherever they are: hidden and private ones, and those that tools fill.
fn closed(name: &str) -> bool {
    let n = name.to_lowercase();
    kinlink_onboard::excluded(name)
        || n.starts_with('$')
        || ["keepass", "bitwarden", "1password", "thunderbird", "outlook", "wallet"].iter().any(|w| n.contains(w))
        || matches!(
            n.as_str(),
            "dist" | "build" | "out" | "bin" | "obj" | "venv" | "env" | "__pycache__" | "site-packages" | "packages" | "caches" | "temp" | "tmp"
                | "windows" | "program files" | "program files (x86)" | "programdata" | "system volume information" | "logs" | "coverage"
                | "certificates" | "certs" | "secret" | "gnupg" | "mails" | "emails" | "contacts" | "favorites" | "saved games"
        )
}
/// A folder the owner chose. Their word opens Documents, but not a whole drive or home folder, and no place of keys.
fn root(path: &str, home: Option<&Path>) -> Result<PathBuf> {
    let p = PathBuf::from(path);
    ensure!(path.len() <= 1024 && p.is_absolute() && !path.starts_with(r"\\"), "folder");
    ensure!(p.components().all(|c| !matches!(c, std::path::Component::ParentDir)), "folder");
    let m = fs::symlink_metadata(&p)?;
    ensure!(m.is_dir() && !elsewhere(&m), "folder");
    ensure!(p.parent().is_some() && p.file_name().is_some(), "whole drive");
    ensure!(home.is_none_or(|h| !under(&h.to_string_lossy(), path)), "home folder");
    for part in p.components().filter_map(|c| if let std::path::Component::Normal(n) = c { Some(n.to_string_lossy()) } else { None }) {
        let n = part.to_lowercase();
        ensure!(!(n.starts_with('.') && n != ".claude" && n != ".codex" && n != ".agents" && n != ".gemini"), "private folder");
        ensure!(!matches!(n.as_str(), "windows" | "program files" | "program files (x86)" | "programdata" | "$recycle.bin"), "private folder");
        ensure!(n != "appdata" || cfg!(test) || test_home().is_some(), "private folder");
    }
    Ok(p)
}
/// Debug builds can be given another home folder, so no test looks at the owner's.
fn test_home() -> Option<PathBuf> {
    cfg!(debug_assertions).then(|| std::env::var_os("KINLINK_TEST_HOME").map(PathBuf::from)).flatten()
}
fn user() -> Option<PathBuf> {
    test_home().or_else(|| std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from))
}
/// One line of someone's file, to be shown as text only. A line that looks like a secret isn't kept at all.
fn line(s: &str) -> String {
    let s: String = review::coded(s.trim()).chars().filter(|c| !c.is_control()).take(160).collect();
    if kinlink_onboard::looks_secret(&s) || !github::private_details(&s).is_empty() { String::new() } else { s }
}
/// The first lines of a small text file next to the marker. Never one that would have to be downloaded.
fn head(dir: &Path, m: &Metadata, name: &str) -> String {
    if !m.is_file() || elsewhere(m) {
        return String::new();
    }
    let mut raw = vec![];
    let read = fs::File::open(dir.join(name)).and_then(|f| f.take(HEAD).read_to_end(&mut raw));
    if read.is_ok() { String::from_utf8_lossy(&raw).replace('\u{feff}', "") } else { String::new() }
}
/// Title and first line of a README.
fn readme(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(['<', '!', '[', '-', '=', '`', '|']));
    let first = lines.next().unwrap_or_default();
    let title = line(first.trim_start_matches('#'));
    let next = lines.find(|l| !l.starts_with('#')).map(line).unwrap_or_default();
    [title, next].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(": ")
}
/// Name and description of a skill, from its first lines.
fn skill(text: &str) -> (String, String) {
    let field = |key: &str| {
        text.lines().take(30).find_map(|l| l.strip_prefix(key)).map(|v| line(v.trim().trim_matches(['"', '\'']))).unwrap_or_default()
    };
    let about = field("description:");
    (field("name:"), if about.is_empty() { readme(text) } else { about })
}
fn seconds(m: &Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs())
}
struct Walk<'a> {
    never: &'a [String],
    stop: &'a AtomicBool,
    until: Instant,
    progress: &'a dyn Fn(usize, usize),
    out: Search,
    had: std::collections::HashSet<String>,
}
impl Walk<'_> {
    fn over(&mut self) -> bool {
        if self.out.end.is_empty() {
            self.out.end = if self.stop.load(SeqCst) { "stopped" }
                else if Instant::now() > self.until { "time" }
                else if self.out.folders >= FOLDERS || self.out.found.len() >= FINDS { "many" }
                else { return false };
        }
        true
    }
    fn barred(&self, path: &Path) -> bool {
        let p = path.to_string_lossy();
        self.never.iter().any(|n| under(&p, n))
    }
    fn add(&mut self, t: Thing) {
        if self.had.insert(t.id.clone()) {
            self.out.found.push(t);
        }
    }
    /// The names in a folder. Windows gives their attributes along with them, so nothing is opened for this.
    fn list(&mut self, dir: &Path) -> Vec<(String, Metadata)> {
        self.out.folders += 1;
        if self.out.folders.is_multiple_of(50) {
            (self.progress)(self.out.folders, self.out.found.len());
        }
        let Ok(all) = fs::read_dir(dir) else {
            self.out.shut += 1;
            return vec![];
        };
        // A name that isn't text can't be shown or saved, so it is left out.
        all.flatten().take(20_000).filter_map(|e| Some((e.file_name().into_string().ok()?, e.metadata().ok()?))).collect()
    }
    /// Skills lie one level below their place.
    fn skills(&mut self, place: &Path) {
        let Ok(m) = fs::symlink_metadata(place) else { return };
        if !m.is_dir() || elsewhere(&m) || self.barred(place) {
            return;
        }
        for (name, m) in self.list(place) {
            let dir = place.join(&name);
            if self.over() || !m.is_dir() || elsewhere(&m) || name.starts_with('.') || self.barred(&dir) {
                continue;
            }
            let Ok(file) = fs::symlink_metadata(dir.join("SKILL.md")) else { continue };
            let (title, about) = skill(&head(&dir, &file, "SKILL.md"));
            let path = dir.to_string_lossy().into_owned();
            self.add(Thing { id: id("skill", &path), kind: "skill".into(), name: if title.is_empty() { name } else { title }, path, about, used: seconds(&file).max(seconds(&m)), ..Default::default() });
        }
    }
    fn folder(&mut self, top: &Path) {
        let mut todo = vec![(top.to_owned(), 0)];
        while let Some((dir, deep)) = todo.pop() {
            if self.over() {
                return;
            }
            let entries = self.list(&dir);
            let has = |n: &str| entries.iter().find(|(e, _)| e.eq_ignore_ascii_case(n));
            let ends = |x: &str| entries.iter().any(|(e, m)| m.is_file() && e.to_lowercase().ends_with(x));
            let git = has(".git").filter(|(_, m)| !elsewhere(m));
            let made = if has("Cargo.toml").is_some() { "rust" }
                else if has("package.json").is_some() { "node" }
                else if has("pyproject.toml").is_some() { "python" }
                else if ends(".sln") || ends(".slnx") { "dotnet" }
                else if has("go.mod").is_some() { "go" }
                else if has("AGENTS.md").is_some() || has("CLAUDE.md").is_some() { "ai" }
                else if git.is_some() { "git" }
                else { "" };
            if !made.is_empty() {
                let mut used = entries.iter().map(|(_, m)| seconds(m)).max().unwrap_or(0);
                if git.is_some() {
                    // Only the time of these two. Neither is opened.
                    used = ["index", "HEAD"].iter().filter_map(|f| fs::symlink_metadata(dir.join(".git").join(f)).ok()).map(|m| seconds(&m)).fold(used, u64::max);
                }
                let about = has("README.md").map(|(n, m)| readme(&head(&dir, m, n))).unwrap_or_default();
                let path = dir.to_string_lossy().into_owned();
                let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let git = git.is_some();
                self.add(Thing { id: id("project", &path), kind: "project".into(), name, path, made: made.into(), git, used, about, ..Default::default() });
                for place in [".claude", ".codex", ".agents"] {
                    // The folder itself could be a link that leads out of the chosen one.
                    if has(place).is_some_and(|(_, m)| !elsewhere(m)) {
                        self.skills(&dir.join(place).join("skills"));
                    }
                }
                self.skills(&dir.join("skills"));
            }
            // What lies inside a project of code belongs to it. A workspace of AI tools often holds projects.
            if deep >= DEEP || (deep > 0 && !matches!(made, "" | "ai")) {
                continue;
            }
            for (name, m) in &entries {
                let path = dir.join(name);
                if m.is_dir() && !elsewhere(m) && attributes(m) & 2 == 0 && !closed(name) && !(made == "ai" && name.eq_ignore_ascii_case("skills")) && !self.barred(&path) {
                    todo.push((path, deep + 1));
                }
            }
        }
    }
}
fn walk(folders: &[PathBuf], places: &[PathBuf], never: &[String], stop: &AtomicBool, time: Duration, progress: &dyn Fn(usize, usize)) -> Search {
    let mut w = Walk { never, stop, until: Instant::now() + time, progress, out: Default::default(), had: Default::default() };
    for f in folders {
        if !w.barred(f) {
            w.folder(f);
        }
    }
    for p in places {
        w.skills(p);
    }
    let over = w.over();
    let mut out = w.out;
    if !over {
        out.end = "done";
    }
    out.found.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.used.cmp(&a.used)).then(a.path.cmp(&b.path)));
    out
}
/// Where Claude, Codex and others keep the owner's own skills.
fn skill_places() -> Vec<PathBuf> {
    let Some(h) = user() else { return vec![] };
    [".claude", ".codex", ".agents", ".gemini"].iter().map(|d| h.join(d).join("skills")).collect()
}
/// Likely folders of projects, by fixed names. Only whether they exist is looked at.
fn suggest(home: &Path) -> Vec<String> {
    let setup = fs::read(home.join("workspace.json")).ok().and_then(|b| outside::json::<Value>(&b).ok()).and_then(|v| v["root"].as_str().map(PathBuf::from));
    const USUAL: [&str; 14] = ["AI Workspace", "Projects", "source\\repos", "repos", "code", "dev", "GitHub", "git", "src", "workspace",
        "Documents\\GitHub", "Documents\\Projects", "Desktop\\Projects", "OneDrive\\Projects"];
    let usual = user().into_iter().flat_map(|h| USUAL.map(|d| h.join(d)));
    // Many keep their work at the top of a drive. Only these names are looked for, on the drives this PC has built in.
    let top = if test_home().is_some() { vec![] } else { ["C:\\", "D:\\", "E:\\"].iter().flat_map(|d| ["Projects", "dev", "code", "repos", "src", "work"].map(|n| Path::new(d).join(n))).collect() };
    let mut out: Vec<String> = vec![];
    for p in setup.into_iter().chain(usual).chain(top) {
        let s = p.to_string_lossy().into_owned();
        if root(&s, user().as_deref()).is_ok() && !out.iter().any(|o| under(&s, o)) {
            out.push(s);
        }
    }
    out
}
impl State {
    fn kept(&self) -> Result<Kept> {
        match fs::read(self.home.join(FILE)) {
            Ok(b) => self.store.read("things", b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
            Err(e) => Err(e.into()),
        }
    }
    fn keep_things(&self, k: &Kept) -> Result<()> {
        let part = self.home.join("things.tmp");
        fs::write(&part, self.store.seal("things", k)?)?;
        Ok(fs::rename(part, self.home.join(FILE))?)
    }
    pub(crate) fn thing(&self, id: &str) -> Result<Thing> {
        self.kept()?.things.into_iter().find(|t| t.id == id).ok_or(anyhow!("not imported"))
    }
}
fn shown(mut v: Value) -> Value {
    review::code_all(&mut v);
    v
}
fn state(s: &Shared) -> Result<Value> {
    let k = s.lock().unwrap().kept()?;
    let search = SEARCH.lock().unwrap();
    let have: std::collections::HashSet<_> = k.things.iter().map(|t| t.id.as_str()).collect();
    let search = search.as_ref().map(|r| {
        let found: Vec<_> = r.found.iter().filter(|t| !have.contains(t.id.as_str()) && !k.never.iter().any(|n| under(&t.path, n))).map(|t| {
            let mut v = json!(t);
            v["fresh"] = json!(!k.seen.is_empty() && !k.seen.contains(&t.id));
            v
        }).collect();
        json!({"running":r.running,"folders":r.folders,"count":r.found.len(),"end":r.end,"shut":r.shut,"orca":r.orca,"found":if r.running { vec![] } else { found }})
    });
    Ok(shown(json!({"folders":k.folders,"never":k.never,"things":k.things,"at":k.at,"search":search})))
}
/// Looks in the folders in the background. The page asks `state` how far it is.
fn start(s: &Shared, home: &Path, folders: &[String], skills: bool, orca: bool) -> Result<()> {
    let roots = folders.iter().map(|f| root(f, user().as_deref())).collect::<Result<Vec<_>>>()?;
    ensure!(roots.len() <= 20 && (!roots.is_empty() || skills || orca), "nothing chosen");
    let never = {
        let st = s.lock().unwrap();
        let mut k = st.kept()?;
        k.folders = folders.to_vec();
        st.keep_things(&k)?;
        k.never
    };
    {
        let mut now = SEARCH.lock().unwrap();
        ensure!(!now.as_ref().is_some_and(|r| r.running), "already looking");
        *now = Some(Search { running: true, ..Default::default() });
        STOP.store(false, SeqCst);
    }
    let (s, home) = (s.clone(), home.to_owned());
    std::thread::spawn(move || {
        slower();
        let places = if skills { skill_places() } else { vec![] };
        let progress = |folders, found| {
            if let Some(r) = SEARCH.lock().unwrap().as_mut() {
                (r.folders, r.found) = (folders, vec![Thing::default(); found]);
            }
        };
        let mut out = walk(&roots, &places, &never, &STOP, TIME, &progress);
        #[cfg(windows)]
        if orca && out.end != "stopped" {
            out.orca = from_orca(&mut out.found, &never);
        }
        #[cfg(not(windows))]
        let _ = orca;
        let _ = after(&s, &roots, &mut out);
        *SEARCH.lock().unwrap() = Some(out);
        let _ = home;
    });
    Ok(())
}
/// What Orca already knows: names and folders, nothing else.
#[cfg(windows)]
fn from_orca(found: &mut Vec<Thing>, never: &[String]) -> &'static str {
    let folders = match board::orca_folders() {
        Ok(f) => f,
        Err(word) => return word,
    };
    for (name, path) in folders {
        let key = id("project", &path);
        if let Some(t) = found.iter_mut().find(|t| t.id == key) {
            t.orca = true;
        } else if found.len() < FINDS && !never.iter().any(|n| under(&path, n)) {
            // Whether it is still there. A folder that isn't on this PC, or has gone, is of no use.
            let Ok(m) = fs::symlink_metadata(&path) else { continue };
            if m.is_dir() {
                let git = Path::new(&path).join(".git").exists();
                found.push(Thing { id: key, kind: "project".into(), name: line(&name), path, made: if git { "git" } else { "ai" }.into(), git, used: seconds(&m), orca: true, ..Default::default() });
            }
        }
    }
    "ready"
}
/// Brings what was imported before up to date: new words, and whether it is still there.
fn after(s: &Shared, roots: &[PathBuf], out: &mut Search) -> Result<()> {
    let st = s.lock().unwrap();
    let mut k = st.kept()?;
    for t in &mut k.things {
        if let Some(new) = out.found.iter().find(|n| n.id == t.id) {
            *t = Thing { orca: t.orca || new.orca, ..new.clone() };
        } else {
            t.missing = !Path::new(&t.path).is_dir();
        }
    }
    let _ = roots;
    if out.end == "done" {
        k.at = now();
    }
    st.keep_things(&k)
}
/// The PC stays usable while Kinlink looks around.
fn slower() {
    #[cfg(windows)]
    // SAFETY: a call about the running thread only.
    unsafe {
        use windows_sys::Win32::System::Threading::*;
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}
/// The address a project can be fetched from, for the owner to share. Its settings file is read only now, on a click.
fn address(t: &Thing) -> Result<Value> {
    let dir = Path::new(&t.path).join(".git");
    let file = dir.join("config");
    let (d, f) = (fs::symlink_metadata(&dir)?, fs::symlink_metadata(&file)?);
    ensure!(d.is_dir() && !elsewhere(&d) && f.is_file() && !elsewhere(&f) && f.len() <= 65536, "no address");
    let text = String::from_utf8_lossy(&fs::read(file)?).into_owned();
    let mut in_origin = false;
    let mut url = None;
    for l in text.lines().map(str::trim) {
        if l.starts_with('[') {
            in_origin = l.replace(' ', "").eq_ignore_ascii_case("[remote\"origin\"]");
        } else if in_origin && let Some((k, v)) = l.split_once('=') && k.trim().eq_ignore_ascii_case("url") {
            url = Some(v.trim().trim_matches('"').to_owned());
        }
    }
    let Some(url) = url else { return Ok(json!({"url":null,"why":"none"})) };
    Ok(match public_address(&url) {
        Some(u) => json!({"url":u}),
        // Someone's name or password in it, or an address that only works from here.
        None => json!({"url":null,"why":if url.contains('@') && url.contains("://") { "private" } else { "local" }}),
    })
}
/// Everyone signs in to those hosts under this one name.
const GIT: &str = "git";
/// An https address without a user, password, query or fragment, on a host that others can reach.
pub(crate) fn public_address(url: &str) -> Option<String> {
    // The usual short form of four well-known hosts means the same place.
    let url = ["github.com", "gitlab.com", "bitbucket.org", "codeberg.org"].iter()
        .find_map(|h| url.strip_prefix(&format!("{GIT}@{h}:")).or_else(|| url.strip_prefix(&["ssh://", GIT, "@", h, "/"].concat())).map(|p| format!("https://{h}/{p}")))
        .unwrap_or_else(|| url.to_owned());
    let u = url::Url::parse(&url).ok()?;
    let test = cfg!(debug_assertions) && std::env::var_os("KINLINK_TEST_GIT").is_some() && u.host_str() == Some("127.0.0.1");
    (url.len() <= 160
        && url.is_ascii()
        && (test || u.scheme() == "https" && !reach::inside(&url))
        && u.username().is_empty() && u.password().is_none() && !url.contains('@')
        && u.query().is_none() && u.fragment().is_none()
        && !url.contains(['%', '\\', ' ', '"', '\'', '`', '$', '^', '|', '<', '>'])
        && folder_name(&url).is_some())
    .then_some(url)
}
/// The folder a project gets: the last part of its address, if that is an ordinary name.
fn folder_name(url: &str) -> Option<&str> {
    let n = url.trim_end_matches('/').rsplit('/').next()?;
    let n = n.strip_suffix(".git").unwrap_or(n);
    let base = n.split('.').next().unwrap_or_default().to_ascii_lowercase();
    let device = matches!(base.as_str(), "con" | "prn" | "aux" | "nul") || base.len() == 4 && (base.starts_with("com") || base.starts_with("lpt"));
    (!n.is_empty() && n.len() <= 100 && !n.starts_with(['.', '-']) && !n.ends_with('.') && !device && url.matches('/').count() >= 4
        && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
    .then_some(n)
}
/// Fetches a friend's project after the owner saw the address and chose the folder. Nothing that comes with it runs: no
/// hooks, no filters, no settings, no parts from other addresses, and no sign-in of the owner's is offered.
#[cfg(windows)]
fn get(url: &str, into: &str) -> Result<Value> {
    let url = public_address(url).ok_or(Reason::BadCode)?;
    let into = root(into, None)?;
    let name = folder_name(&url).ok_or(Reason::BadCode)?;
    let to = into.join(name);
    ensure!(fs::symlink_metadata(&to).is_err(), "taken");
    let Some(git) = usage::on_path("git.exe") else { return Ok(json!({"ok":false,"why":"no_git"})) };
    let mut c = board::plain(&git);
    for set in ["core.hooksPath=NUL", "core.fsmonitor=false", "core.symlinks=false", "protocol.allow=never", "protocol.https.allow=always", "credential.helper=",
        "submodule.recurse=false", "http.sslBackend=schannel", "http.followRedirects=initial", "core.longpaths=true"] {
        c.args(["-c", set]);
    }
    if cfg!(debug_assertions) && std::env::var_os("KINLINK_TEST_GIT").is_some() {
        c.args(["-c", "protocol.http.allow=always"]);
    }
    c.args(["clone", "--quiet", "--no-recurse-submodules", "--template=", "--", &url]).arg(&to).current_dir(&into);
    for (k, v) in [("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_CONFIG_GLOBAL", "NUL"), ("GIT_TERMINAL_PROMPT", "0"), ("GCM_INTERACTIVE", "never"), ("GIT_ASKPASS", ""), ("GIT_LFS_SKIP_SMUDGE", "1")] {
        c.env(k, v);
    }
    let ok = board::run_child(c, Duration::from_secs(900)).unwrap_or(false);
    Ok(json!({"ok":ok,"why":if ok { "" } else { "failed" },"path":to}))
}
/// The window's commands. No other way leads here.
pub async fn window(home: &Path, args: &[String]) -> Result<Value> {
    let (s, home, args) = (majlis::lookup(home)?, home.to_owned(), args.to_vec());
    tokio::task::spawn_blocking(move || command(&s, &home, &args.iter().map(String::as_str).collect::<Vec<_>>())).await?
}
fn command(s: &Shared, home: &Path, a: &[&str]) -> Result<Value> {
    let change = |f: &dyn Fn(&mut Kept) -> Result<()>| -> Result<Value> {
        {
            let st = s.lock().unwrap();
            let mut k = st.kept()?;
            f(&mut k)?;
            st.keep_things(&k)?;
        }
        state(s)
    };
    match a {
        ["state"] => state(s),
        ["suggest"] => {
            let kept = s.lock().unwrap().kept()?.folders;
            Ok(shown(json!(if kept.is_empty() { suggest(home) } else { kept })))
        }
        // Whether a folder the owner picked may be searched, before it goes on the list.
        ["check", path] => Ok(json!(root(path, user().as_deref()).is_ok())),
        ["search", raw] => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Ask { folders: Vec<String>, skills: bool, orca: bool }
            let q: Ask = outside::text(raw)?;
            start(s, home, &q.folders, q.skills, q.orca)?;
            state(s)
        }
        ["stop"] => {
            STOP.store(true, SeqCst);
            Ok(json!(true))
        }
        ["import", raw] => {
            let ids: std::collections::HashSet<String> = outside::text(raw)?;
            let found = SEARCH.lock().unwrap().as_ref().map(|r| r.found.clone()).unwrap_or_default();
            change(&|k| {
                let new: Vec<_> = found.iter().filter(|t| ids.contains(&t.id) && !k.things.iter().any(|o| o.id == t.id)).cloned().collect();
                ensure!(k.things.len() + new.len() <= FINDS, "too many");
                k.things.extend(new);
                k.seen.extend(found.iter().map(|t| t.id.clone()));
                k.things.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.used.cmp(&a.used)));
                Ok(())
            })
        }
        ["forget", id] => change(&|k| { k.things.retain(|t| t.id != *id); Ok(()) }),
        // By the thing, so that a path never has to come back from the page.
        ["never", id] => {
            let path = {
                let found = SEARCH.lock().unwrap().as_ref().and_then(|r| r.found.iter().find(|t| t.id == *id).map(|t| t.path.clone()));
                found.map_or_else(|| s.lock().unwrap().thing(id).map(|t| t.path), Ok)?
            };
            change(&|k| hide(k, &path))
        }
        ["never-folder", path] => change(&|k| {
            ensure!(path.len() <= 1024 && Path::new(path).is_absolute(), "folder");
            hide(k, path)
        }),
        ["allow", n] => {
            let n: usize = n.parse()?;
            change(&|k| { ensure!(n < k.never.len()); k.never.remove(n); Ok(()) })
        }
        ["view", id] => Ok(shown(json!(s.lock().unwrap().thing(id)?))),
        ["address", id] => {
            let t = s.lock().unwrap().thing(id)?;
            Ok(address(&t).unwrap_or(json!({"url":null,"why":"none"})))
        }
        #[cfg(windows)]
        ["get", url, into] => get(url, into),
        ["gettable", url] => Ok(json!(public_address(url).is_some())),
        #[cfg(windows)]
        ["orca-open", id] => {
            let t = s.lock().unwrap().thing(id)?;
            Ok(json!(board::open_in_orca(&t.path)))
        }
        #[cfg(windows)]
        ["orca-add", id] => {
            let t = s.lock().unwrap().thing(id)?;
            Ok(json!(board::add_to_orca(&t.path)))
        }
        _ => bail!("invalid command"),
    }
}
fn hide(k: &mut Kept, path: &str) -> Result<()> {
    ensure!(k.never.len() < 500, "too many");
    if !k.never.iter().any(|n| under(path, n)) {
        k.never.retain(|n| !under(n, path));
        k.never.push(path.to_owned());
    }
    k.things.retain(|t| !under(&t.path, path));
    k.folders.retain(|f| !under(f, path));
    Ok(())
}
/// The folder of an imported thing, for the window to open.
pub fn folder(home: &Path, id: &str) -> Result<PathBuf> {
    let t = majlis::lookup(home)?.lock().unwrap().thing(id)?;
    let m = fs::symlink_metadata(&t.path)?;
    ensure!(m.is_dir(), "gone");
    Ok(t.path.into())
}
#[cfg(all(test, windows))]
mod tests;
