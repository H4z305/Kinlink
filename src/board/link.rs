//! Whether the owner works with Orca, what friends may hear of it, and Kinlink as a tool of the agents Orca runs.
use super::{orca::{self, Fail}, *};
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
    orca::KINDS.iter().filter(|k| said.iter().any(|s| s == *k)).map(|k| k.to_string()).collect()
}

/// Agents that keep their list of tools in their own settings, and have a command to change it. Orca starts the same
/// programs, so they bring Kinlink along. Orca's own command line can list such tools and not add any.
fn program(who: &str) -> Result<Option<PathBuf>> {
    Ok(match who {
        "claude" => usage::claude_program(),
        "codex" => usage::codex_program(),
        _ => bail!("unknown agent"),
    })
}
fn server(home: &Path, who: &str) -> Result<Vec<String>> {
    let kl = orca::kl().ok_or(anyhow!("kl"))?;
    let words = [&kl, home].map(|p| p.to_str().map(String::from));
    let [Some(kl), Some(home)] = words else { bail!("a path Kinlink can't write down") };
    Ok(vec![kl, "--home".into(), home, "mcp".into(), who.into()])
}
fn adding(home: &Path, who: &str) -> Result<Vec<String>> {
    let mut a: Vec<String> = ["mcp", "add"].map(String::from).into();
    if who == "claude" {
        a.extend(["--transport", "stdio", "--scope", "user"].map(String::from));
    }
    a.extend(["kinlink", "--"].map(String::from));
    a.extend(server(home, who)?);
    Ok(a)
}
fn removing(who: &str) -> Vec<&'static str> {
    if who == "claude" { vec!["mcp", "remove", "--scope", "user", "kinlink"] } else { vec!["mcp", "remove", "kinlink"] }
}
fn call(exe: &Path, args: &[&str]) -> std::result::Result<(bool, String), Fail> {
    let mut c = orca::plain(exe);
    // The owner may keep these settings elsewhere. Orca's own copies are Orca's business.
    for k in ["CLAUDE_CONFIG_DIR", "CODEX_HOME"] {
        if let Some(v) = std::env::var_os(k).filter(|v| !v.to_string_lossy().to_lowercase().replace('/', "\\").contains("\\orca\\")) {
            c.env(k, v);
        }
    }
    if let Some(dir) = std::env::var_os("TEMP") {
        c.current_dir(dir);
    }
    c.args(args);
    let (ok, out) = orca::run(c, None, Duration::from_secs(40))?;
    Ok((ok, String::from_utf8_lossy(&out).into_owned()))
}
/// "absent", "ours", "other" for a Kinlink entry someone else wrote, or why it can't be known.
fn state(exe: &Path, home: &Path, who: &str) -> Result<&'static str> {
    let own = server(home, who)?;
    let same = |s: &str| s.to_lowercase().replace("\\\\", "\\").replace('/', "\\");
    Ok(match call(exe, &["mcp", "get", "kinlink"]) {
        Ok((true, said)) if [&own[0], &own[2]].iter().all(|p| same(&said).contains(&same(p))) => "ours",
        Ok((true, _)) => "other",
        Ok((false, _)) => "absent",
        Err(_) => "slow",
    })
}
/// Starts what was registered, says hello as an agent would, and calls the tool that counts. Changes nothing.
fn test(home: &Path, who: &str) -> Result<bool> {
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
pub(super) fn connect(home: &Path, who: &str, how: &str) -> Result<Value> {
    let Some(exe) = program(who)? else { return Ok(json!({"state":"no_agent"})) };
    let now = state(&exe, home, who)?;
    let tried = match how {
        "look" => None,
        "add" if now == "absent" => {
            let args = adding(home, who)?;
            Some(call(&exe, &args.iter().map(String::as_str).collect::<Vec<_>>()).is_ok_and(|r| r.0))
        }
        // Only an entry that starts this Kinlink with this profile is Kinlink's to remove.
        "remove" if now == "ours" => Some(call(&exe, &removing(who)).is_ok_and(|r| r.0)),
        "test" if now == "ours" => return Ok(json!({"state":now,"works":test(home, who)?})),
        "add" | "remove" | "test" => Some(false),
        _ => bail!("unknown command"),
    };
    let quote = |s: &String| if s.contains([' ', '&', '(', ')']) { format!("\"{s}\"") } else { s.clone() };
    let now = if tried == Some(true) { state(&exe, home, who)? } else { now };
    Ok(json!({"state":now,"ok":tried,"add":format!("{who} {}", adding(home, who)?.iter().map(quote).collect::<Vec<_>>().join(" ")),
        "remove":format!("{who} {}", removing(who).join(" ")),"server":server(home, who)?}))
}
#[cfg(test)]
pub(super) fn lines(home: &Path, who: &str) -> (Vec<String>, Vec<&'static str>) {
    (adding(home, who).unwrap(), removing(who))
}
