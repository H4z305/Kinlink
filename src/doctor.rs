use super::*;
use std::{
    fs,
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
/// How long one check may take. The others don't wait for it, and it is reported as not finished.
const LIMIT: Duration = Duration::from_secs(20);

/// Runs a program without a window and ends it, with all it started, when its time is up. None when it didn't finish.
fn finish(cmd: &mut Command, limit: Duration) -> Option<(bool, String)> {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(cmd, 0x08000000);
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    #[cfg(windows)]
    let job = usage::own_tree(std::os::windows::io::AsHandle::as_handle(&child));
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = stdout.by_ref().take(1 << 20).read_to_end(&mut b);
        b
    });
    let end = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(25)),
            _ => break None,
        }
    };
    #[cfg(windows)]
    drop(job);
    let _ = child.kill();
    let _ = child.wait();
    let status = status?;
    Some((status.success(), String::from_utf8_lossy(&reader.join().ok()?).into_owned()))
}
/// One part of the PowerShell look at this PC: "files", "orca" or "wsl". Its words, one in each line.
#[cfg(windows)]
fn probe(home: &Path, part: &str, fix: bool, limit: Duration) -> Option<Vec<String>> {
    let ps = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut cmd = Command::new(ps);
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", include_str!("doctor.ps1")])
        .env("KL_PROFILE", home)
        .env("KL_PART", part)
        .env("KL_FIX", if fix { "1" } else { "0" })
        .env_remove("ORCA_PAIRING_CODE");
    finish(&mut cmd, limit).map(|(_, text)| text.lines().map(str::to_owned).collect())
}
fn word(words: &Option<Vec<String>>, w: &str) -> bool {
    words.iter().flatten().any(|l| l == w)
}
fn mcp_starts(home: &Path) -> Option<bool> {
    let kl = std::env::current_exe().ok()?.with_file_name(if cfg!(windows) { "kl.exe" } else { "kl" });
    finish(Command::new(kl).arg("--home").arg(home).args(["mcp", "orca"]), LIMIT).map(|(ok, _)| ok)
}
/// Directory entries only, even when token file access is denied.
fn secret(home: &Path, name: &str) -> bool {
    fs::read_dir(home.join("secrets"))
        .is_ok_and(|entries| entries.flatten().any(|e| e.file_name() == name && e.file_type().is_ok_and(|t| t.is_file())))
}
fn files(home: &Path, words: &Option<Vec<String>>) -> [(&'static str, bool); 3] {
    [
        ("directory", word(words, "private")),
        ("identity", word(words, "identity.key") && storage::key(home, "identity.key").is_ok()),
        ("transcript", word(words, "history.key") && word(words, "state.sqlite") && storage::Store::check_history(home).is_ok()),
    ]
}
/// Orca and WSL 2 are not part of Kinlink. Without them nothing is wrong.
fn orca(words: &Option<Vec<String>>) -> &'static str {
    match () {
        _ if word(words, "public") => "public",
        _ if word(words, "local") => "local",
        _ if word(words, "absent") => "absent",
        _ => "quiet",
    }
}
/// `kl doctor [--fix]`: everything that can be told without the running service. Changes nothing without --fix.
pub fn run(home: &Path, args: &[String]) -> Result<Value> {
    let fix = args == ["--fix"];
    ensure!(fix || args.is_empty(), "expected doctor [--fix]");
    let mut fixes: Vec<String> = Vec::new();
    if fix && !home.exists() {
        ipc::new_home(home)?;
        fixes.push("created profile directory".into())
    }
    #[cfg(windows)]
    if fix && home.exists() {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            home.symlink_metadata()?.file_attributes() & 0x400 == 0,
            "cannot fix linked profile"
        );
    }
    let (seen, orca_said, wsl, mcp) = std::thread::scope(|s| {
        let seen = s.spawn(|| probe(home, "files", fix, LIMIT));
        let orca = s.spawn(|| probe(home, "orca", false, LIMIT));
        let wsl = s.spawn(|| probe(home, "wsl", false, LIMIT));
        let mcp = s.spawn(|| mcp_starts(home));
        (seen.join().unwrap_or(None), orca.join().unwrap_or(None), wsl.join().unwrap_or(None), mcp.join().unwrap_or(None))
    });
    fixes.extend(seen.iter().flatten().filter(|s| s.starts_with("fixed-")).cloned());
    let path = home.join("config.json");
    if fix && word(&seen, "private") && !path.exists() {
        fs::File::create_new(&path)?
            .write_all(&serde_json::to_vec_pretty(&storage::defaults())?)?;
        fixes.push("created default config".into());
    }
    let mut checks = serde_json::Map::new();
    let mut say = |key: &str, status: &str, en: &str| {
        checks.insert(key.into(), json!({"status":status,"en":en}));
    };
    for (key, ok) in files(home, &seen) {
        let en = match (key, ok) {
            ("directory", true) => "Profile permissions restrict access",
            ("directory", false) => "Profile missing or permissions too broad",
            ("identity", true) => "Identity key is present and protected",
            ("identity", false) => "Identity key missing, unreadable or exposed",
            (_, true) => "History key and encrypted records can be verified",
            (_, false) => "Cannot verify protected history key and encrypted records",
        };
        say(key, if ok { "PASS" } else { "FAIL" }, if seen.is_none() { "This check didn't finish" } else { en });
    }
    let cfg = fs::read(path).ok().and_then(|b| outside::json::<Config>(&b).ok());
    match cfg.as_ref().map(|c| (c.relay.as_str(), wire::mode(c, true).is_ok())) {
        Some(("n0", _)) => say("relay", "PASS", "The free public relays are chosen"),
        Some((_, true)) => say("relay", "PASS", "Relay disabled or private relay URL valid"),
        _ => say("relay", "FAIL", "Missing config or invalid relay URL"),
    }
    let (token, lock) = (secret(home, "telegram-bot-token.dpapi"), secret(home, "telegram-owner.json"));
    let half = |on: bool| if on { "PASS" } else if token || lock { "WARN" } else { "OFF" };
    say("telegram_token", half(token), if token { "Telegram token file present" } else { "No Telegram token saved" });
    say("owner_lock", half(lock), if lock { "Telegram owner lock present" } else { "Telegram isn't linked to an account" });
    match orca(&orca_said) {
        "public" => say("orca", "WARN", "Public Orca flag or non-loopback bind detected"),
        "local" => say("orca", "PASS", "Orca status available without public flags"),
        "absent" => say("orca", "OFF", "Orca isn't installed. Kinlink doesn't need it"),
        _ => say("orca", "OFF", "Orca is installed but isn't running"),
    }
    if word(&wsl, "wsl2") {
        say("wsl2", "PASS", "A WSL 2 distribution is available");
    } else {
        say("wsl2", "OFF", "No WSL 2. Only the sandbox needs it, and only the owner can turn it on");
    }
    match mcp {
        Some(true) => say("mcp", "PASS", "MCP server starts"),
        _ => say("mcp", "FAIL", "MCP server could not start"),
    }
    Ok(json!({"checks":checks,"fixes":fixes}))
}
/// Linux has no PowerShell probe: the profile folder must be private and the key and state files present.
#[cfg(not(windows))]
fn probe(home: &Path, part: &str, _: bool, _: Duration) -> Option<Vec<String>> {
    use std::os::unix::fs::PermissionsExt;
    let mut lines = vec![];
    if part != "files" {
        return Some(vec!["absent".into()]);
    }
    if home
        .metadata()
        .is_ok_and(|m| m.is_dir() && m.permissions().mode() & 0o077 == 0)
    {
        lines.push("private".to_owned());
    }
    for file in ["identity.key", "history.key", "state.sqlite"] {
        if home.join(file).is_file() {
            lines.push(file.to_owned());
        }
    }
    Some(lines)
}
/// The parts of the Doctor page that this program can answer. Each is asked alone, so that none can hold up another.
pub const PARTS: [&str; 7] = ["files", "relay", "clock", "mcp", "telegram", "orca", "wsl2"];
fn row(key: &str, status: &str, why: &str) -> Value {
    json!({"key":key,"status":status,"why":why})
}
/// Rows with a code for each finding. The page has the words, in both languages.
pub async fn part(home: &Path, name: &str) -> Result<Value> {
    let name = *PARTS.iter().find(|p| **p == name).ok_or(anyhow!("unknown check"))?;
    if name == "relay" {
        return Ok(json!([relay(&owned(home)?).await]));
    }
    if name == "clock" {
        // The largest difference counts, in either direction.
        let worst = owned(home)?.lock().unwrap().clocks().into_iter().max_by_key(|d| d.unsigned_abs());
        return Ok(json!([match worst {
            None => row("clock", "OFF", "not_compared"),
            Some(d) => {
                let mut v = match d.unsigned_abs() {
                    0..=60 => row("clock", "PASS", "clock_right"),
                    61..=wire::SKEW => row("clock", "WARN", "clock_some"),
                    _ => row("clock", "FAIL", "clock_off"),
                };
                v["seconds"] = json!(d);
                v
            }
        }]));
    }
    let home = home.to_owned();
    tokio::task::spawn_blocking(move || {
        Ok(match name {
            "files" => {
                let seen = probe(&home, "files", false, LIMIT);
                let rows = files(&home, &seen).map(|(key, ok)| match (ok, &seen) {
                    (_, None) => row(key, "WARN", "unfinished"),
                    (true, _) => row(key, "PASS", key),
                    (false, _) => row(key, "FAIL", &format!("{key}_bad")),
                });
                json!(rows)
            }
            "mcp" => json!([match mcp_starts(&home) {
                Some(true) => row("mcp", "PASS", "mcp"),
                Some(false) => row("mcp", "FAIL", "mcp_bad"),
                None => row("mcp", "WARN", "unfinished"),
            }]),
            "telegram" => json!([match (secret(&home, "telegram-bot-token.dpapi"), secret(&home, "telegram-owner.json")) {
                (true, true) => row("telegram", "PASS", "telegram"),
                (false, false) => row("telegram", "OFF", "telegram_unused"),
                _ => row("telegram", "WARN", "telegram_half"),
            }]),
            "orca" => {
                let said = probe(&home, "orca", false, LIMIT);
                json!([match orca(&said) {
                    _ if said.is_none() => row("orca", "WARN", "unfinished"),
                    "public" => row("orca", "WARN", "orca_public"),
                    "local" => row("orca", "PASS", "orca"),
                    "absent" => row("orca", "OFF", "orca_unused"),
                    _ => row("orca", "OFF", "orca_quiet"),
                }])
            }
            _ => {
                let said = probe(&home, "wsl", false, LIMIT);
                json!([match word(&said, "wsl2") {
                    _ if said.is_none() => row("wsl2", "WARN", "unfinished"),
                    true => row("wsl2", "PASS", "wsl2"),
                    false => row("wsl2", "OFF", "wsl2_unused"),
                }])
            }
        })
    })
    .await?
}
/// Not only a valid setting: whether this PC is connected to its relay now.
async fn relay(s: &Shared) -> Value {
    let (ep, choice, pending, addresses) = {
        let st = s.lock().unwrap();
        let choice = st.via();
        let addresses = matches!(&choice, Some(reach::Via::Lan(ips)) if !ips.is_empty());
        (st.endpoints.as_ref().map(|e| e.borrow().clone()), choice, st.home.join("pending-relay").is_file(), addresses)
    };
    let (Some(ep), Some(choice)) = (ep, choice) else { return row("relay", "FAIL", "relay_not_chosen") };
    match choice {
        _ if pending => row("relay", "WARN", "relay_pending"),
        reach::Via::Lan(_) if addresses => row("relay", "PASS", "relay_lan"),
        reach::Via::Lan(_) => row("relay", "FAIL", "relay_no_network"),
        _ if !standing::relay_ready(&ep, s).await => row("relay", "FAIL", "relay_unreachable"),
        reach::Via::Public => row("relay", "PASS", "relay_public"),
        reach::Via::Own(_) => row("relay", "PASS", "relay_own"),
    }
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    fn profile() -> PathBuf {
        let home = std::env::temp_dir().join(format!("kinlink-doctor-{}", hex::encode(&random()[..8])));
        init(&home).unwrap();
        home
    }
    fn rights(p: &Path) -> String {
        let out = Command::new("icacls.exe").arg(p).output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
    #[test]
    fn a_plain_look_changes_nothing_and_claims_nothing() {
        let home = profile();
        let key = home.join("identity.key");
        let v = run(&home, &[]).unwrap();
        assert_eq!(v["fixes"], json!([]), "nothing was fixed, so nothing is said to be");
        assert_eq!((&v["checks"]["identity"]["status"], &v["checks"]["directory"]["status"]), (&json!("PASS"), &json!("PASS")));
        // Open to everybody: found, and left as it is without --fix.
        assert!(Command::new("icacls.exe").arg(&key).args(["/grant", "*S-1-1-0:R"]).output().unwrap().status.success());
        let open = rights(&key);
        let v = run(&home, &[]).unwrap();
        assert_eq!((&v["fixes"], &v["checks"]["identity"]["status"]), (&json!([]), &json!("FAIL")));
        assert_eq!(rights(&key), open);
        let v = run(&home, &["--fix".into()]).unwrap();
        assert_eq!((&v["fixes"], &v["checks"]["identity"]["status"]), (&json!(["fixed-identity.key"]), &json!("PASS")));
        assert_ne!(rights(&key), open);
        assert_eq!(run(&home, &["--fix".into()]).unwrap()["fixes"], json!([]), "nothing left to fix");
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn the_public_relay_is_a_normal_choice() {
        let home = profile();
        let mut cfg = storage::defaults();
        cfg.relay = "n0".into();
        fs::write(home.join("config.json"), serde_json::to_vec(&cfg).unwrap()).unwrap();
        let v = run(&home, &[]).unwrap();
        assert_eq!(v["checks"]["relay"]["status"], "PASS");
        // Nobody has to use Telegram.
        assert_eq!((&v["checks"]["telegram_token"]["status"], &v["checks"]["owner_lock"]["status"]), (&json!("OFF"), &json!("OFF")));
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn a_check_that_hangs_ends_in_time() {
        let start = Instant::now();
        assert!(finish(Command::new("cmd.exe").args(["/c", "ping -n 30 127.0.0.1"]), Duration::from_secs(1)).is_none());
        assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
    }
}
