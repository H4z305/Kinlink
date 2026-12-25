//! Whether the owner works with Orca, what friends may hear of it, and Kinlink as a tool of the agents Orca runs.
use super::{orca, *};
use std::{process::Command, time::Duration};

/// `orca.json`. Nothing in it is secret, and a missing or broken one means that nobody was asked yet.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// "yes", "later" or "no". Empty: not asked yet.
    pub works: String,
    /// Friends see "Works with Orca" and `agents`. Off until the owner turns it on.
    pub tell: bool,
    pub agents: Vec<String>,
}
pub fn choice(home: &Path) -> Choice {
    std::fs::read(home.join("orca.json")).ok().and_then(|b| outside::json::<Choice>(&b).ok()).unwrap_or_default()
}
pub(super) fn set(home: &Path, f: impl FnOnce(&mut Choice)) -> Result<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap();
    let mut c = choice(home);
    f(&mut c);
    let mut file = tempfile::NamedTempFile::new_in(home)?;
    std::io::Write::write_all(&mut file, &serde_json::to_vec(&c)?)?;
    file.persist(home.join("orca.json"))?;
    Ok(())
}
/// What a friend's Kinlink hears, if anything: kinds of agents from a fixed list. No names, paths, projects or numbers.
pub(crate) fn told(home: &Path) -> Option<Vec<String>> {
    let c = choice(home);
    (c.tell && c.works == "yes").then(|| known(c.agents))
}
/// The same rule for what a friend says. An unknown word is dropped, never shown.
pub(crate) fn known(said: Vec<String>) -> Vec<String> {
    ais::kinds().filter(|k| said.iter().any(|s| s == k)).map(String::from).collect()
}

/// The program every AI is told to start: this Kinlink, this profile, and who is asking.
pub(crate) fn server(home: &Path, who: &str) -> Result<Vec<String>> {
    let kl = orca::kl().ok_or(anyhow!("kl"))?;
    let words = [&kl, home].map(|p| p.to_str().map(String::from));
    let [Some(kl), Some(home)] = words else { bail!("a path Kinlink can't write down") };
    Ok(vec![kl, "--home".into(), home, "mcp".into(), who.into()])
}
pub(crate) fn call(exe: &Path, args: &[&str], input: Option<&[u8]>) -> Option<(bool, String)> {
    let mut c = orca::plain(exe);
    // The owner may keep these settings elsewhere. Orca's own copies are Orca's business.
    for k in ["CLAUDE_CONFIG_DIR", "CODEX_HOME", "HERMES_HOME"] {
        if let Some(v) = std::env::var_os(k).filter(|v| !v.to_string_lossy().to_lowercase().replace('/', "\\").contains("\\orca\\")) {
            c.env(k, v);
        }
    }
    if let Some(dir) = std::env::var_os("TEMP") {
        c.current_dir(dir);
    }
    c.args(args);
    let (ok, out) = orca::run(c, input, Duration::from_secs(60)).ok()?;
    Some((ok, String::from_utf8_lossy(&out).into_owned()))
}
/// An entry that starts this Kinlink with this profile. Only such a one is Kinlink's to remove.
pub(crate) fn ours(said: &str, own: &[String]) -> bool {
    let same = |s: &str| s.to_lowercase().replace("\\\\", "\\").replace('/', "\\");
    [&own[0], &own[2]].iter().all(|p| same(said).contains(&same(p)))
}
/// Of Claude or Codex, by their own answer: "absent", "ours", "other" for an entry someone else wrote, or "slow".
pub(crate) fn state(exe: &Path, own: &[String]) -> &'static str {
    match call(exe, &["mcp", "get", "kinlink"], None) {
        Some((true, said)) if ours(&said, own) => "ours",
        Some((true, _)) => "other",
        Some((false, _)) => "absent",
        None => "slow",
    }
}
/// Starts what was registered, says hello as an agent would, and calls the tool that counts. Changes nothing.
pub(crate) fn test(home: &Path, who: &str) -> Result<bool> {
    let own = server(home, who)?;
    let mut c: Command = orca::plain(Path::new(&own[0]));
    c.args(&own[1..]);
    let hello = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"kinlink-test","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"kinlink_status","arguments":{}}}),
    ].map(|v| v.to_string()).join("\n") + "\n";
    let Ok((_, out)) = orca::run(c, Some(hello.as_bytes()), Duration::from_secs(20)) else { return Ok(false) };
    Ok(out.split(|b| *b == b'\n').filter_map(|l| outside::json::<Value>(l).ok())
        .any(|v| v["id"] == 2 && v["result"].is_object() && v["result"]["isError"] != true))
}
