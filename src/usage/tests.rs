use super::*;

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kinlink-usage-{}", hex::encode(&random()[..8])));
    fs::create_dir(&dir).unwrap();
    dir
}
/// A stand-in for npm's `codex.cmd`. Every answer of the real program was looked at first (codex-cli 0.180.0).
fn codex(dir: &Path, how: &str) -> PathBuf {
    let hello = r#"{"id":1,"result":{"userAgent":"x"}}"#;
    let news = r#"{"method":"remoteControl/status/changed","params":{},"emittedAtMs":1}"#;
    let limits = r#"{"id":2,"result":{"ordinaryUsageAllowed":true,"accountId":"private-account","rateLimits":{"planType":"plus","primary":{"usedPercent":2,"windowDurationMins":300,"resetsAt":4102444800},"secondary":{"usedPercent":91.5,"windowDurationMins":10080,"resetsAt":4102444800}}}}"#;
    let refused = r#"{"error":{"code":-32600,"message":"authentication required"},"id":2}"#;
    let nobody = r#"{"id":3,"result":{"account":null,"requiresOpenaiAuth":true}}"#;
    let lines = match how {
        "good" => vec![hello, news, limits],
        "signed out" => vec![hello, news, refused, nobody],
        "refused" => vec![hello, refused, r#"{"id":3,"result":{"account":{"type":"chatgpt"}}}"#],
        "nonsense" => vec![hello, "no json at all"],
        "other shape" => vec![hello, r#"{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":"2","windowDurationMins":300}}}}"#],
        "slow" => vec![hello],
        _ => vec![],
    };
    let answers = dir.join("answers.txt");
    fs::write(&answers, lines.join("\r\n") + "\r\n").unwrap();
    // The real one stays until its input ends. One that leaves early would break the pipe before the next question.
    let wait = match how { "slow" => "ping -n 30 127.0.0.1 >nul\r\n", "nothing" => "", _ => "findstr nobody-asks-this >nul\r\n" };
    let file = dir.join("codex.cmd");
    fs::write(&file, format!("@echo off\r\ntype \"{}\"\r\n{wait}", answers.display())).unwrap();
    file
}
#[test]
fn codex_in_every_state() {
    for (how, want) in [("good", Asked::Fresh), ("signed out", Asked::SignedOut), ("refused", Asked::Odd), ("nonsense", Asked::Odd), ("other shape", Asked::Odd), ("nothing", Asked::Odd)] {
        let home = folder();
        let program = codex(&home, how);
        assert_eq!(ask_codex(&home, Some(program), Duration::from_secs(15)), want, "{how}");
        let kept = fs::read_to_string(home.join("usage-codex.json"));
        assert_eq!(kept.is_ok(), want == Asked::Fresh, "{how}");
        if let Ok(text) = kept {
            assert!(!text.contains("private") && !text.contains("plus"), "numbers and times only: {text}");
            let q = quota::report(&home, &[]).unwrap();
            assert_eq!((&q["pools"]["codex"]["5h"]["used"], &q["pools"]["codex"]["7d"]["band"]), (&json!(2.0), &json!("RED")));
        }
        fs::remove_dir_all(home).unwrap();
    }
    let home = folder();
    assert_eq!(ask_codex(&home, None, LIMIT), Asked::NotInstalled);
    assert_eq!(ask_codex(&home, Some(home.join("gone.exe")), LIMIT), Asked::Blocked);
    fs::remove_dir_all(home).unwrap();
}
#[test]
fn a_slow_codex_is_ended_with_everything_it_started() {
    let home = folder();
    let program = codex(&home, "slow");
    let start = Instant::now();
    assert_eq!(ask_codex(&home, Some(program), Duration::from_secs(2)), Asked::Slow);
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    // `ping` ran inside cmd.exe, two steps away. Its working folder could not be removed while it lived.
    std::thread::sleep(Duration::from_millis(300));
    fs::remove_dir_all(&home).expect("nothing holds the folder");
}
#[test]
fn codex_is_found_behind_npm() {
    let dir = folder();
    for inner in ["node_modules/@openai/codex/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/bin", "node_modules/@openai/codex/vendor/x86_64-pc-windows-msvc/codex"] {
        let bin = dir.join(inner);
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("codex.exe"), b"").unwrap();
        assert_eq!(behind_npm(&dir), Some(bin.join("codex.exe")));
        fs::remove_dir_all(dir.join("node_modules")).unwrap();
    }
    assert_eq!(behind_npm(&dir), None);
    fs::remove_dir_all(dir).unwrap();
}
const HOOK: &str = "C:/Kinlink/kl.exe --home C:/Profile ";
#[test]
fn only_the_status_line_changes_and_comes_back() {
    let line = |c: &str| json!({"type":"command","command":c});
    for old in [
        "",
        "{}",
        "{ }\n",
        "{\n  \"model\": \"opus\"\n}\n",
        "{\r\n  \"env\": {\"A\": \"x, \\\"statusLine\\\": 1\"},\r\n  \"list\": [1, {\"statusLine\": 2}]\r\n}",
        "\u{feff}{\"a\":1}",
    ] {
        let on = with_line(old, Some(&line("x"))).unwrap();
        let v: Value = outside::text(on.trim_start_matches('\u{feff}')).unwrap();
        assert_eq!(v["statusLine"], line("x"), "{old:?}");
        let off = with_line(&on, None).unwrap();
        if old.contains('"') {
            assert_eq!(off, old, "back to the same text");
        }
    }
    for old in [
        "{\"statusLine\": {\"type\":\"command\",\"command\":\"a\"}, \"b\": 2}",
        "{\"b\": 2, \"statusLine\" : {\"type\":\"command\",\"command\":\"a, }\"} }",
        "{\n  \"a\": 1,\n  \"statusLine\": {\n    \"type\": \"command\",\n    \"command\": \"a\"\n  },\n  \"b\": \"z\"\n}",
    ] {
        let on = with_line(old, Some(&line("new"))).unwrap();
        assert!(on.contains("\"command\":\"new\""), "{on}");
        let gone: Value = outside::text(&with_line(old, None).unwrap()).unwrap();
        assert!(gone.get("statusLine").is_none() && gone["b"] == serde_json::from_str::<Value>(old).unwrap()["b"], "{gone}");
    }
    for bad in ["[1]", "{\"a\":1", "nonsense", "{\"statusLine\":1,\"statusLine\":2}"] {
        assert!(with_line(bad, Some(&line("x"))).is_err(), "{bad}");
    }
}
#[test]
fn the_hook_goes_on_and_off() {
    let dir = folder();
    let file = dir.join("settings.json");
    let was = "{\n  \"env\": {\"TOKEN\": \"private-token\"},\n  \"statusLine\": {\"type\": \"command\", \"command\": \"~/.claude/line.sh --wide\", \"padding\": 2}\n}\n";
    fs::write(&file, was).unwrap();
    let old = Line::at(file.clone()).unwrap();
    assert!(!old.on());
    let mut next = old.now.clone().unwrap();
    next["command"] = json!(format!("{HOOK}{PASS}~/.claude/line.sh --wide"));
    old.write(Some(&next)).unwrap();
    let on = Line::at(file.clone()).unwrap();
    assert!(on.on() && on.now.as_ref().unwrap()["padding"] == 2);
    assert!(old.write(Some(&next)).is_err(), "a file that changed meanwhile is left alone");
    on.off().unwrap();
    let back: Value = outside::text(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(back, outside::text::<Value>(was).unwrap());
    // With no line before, none is left behind.
    fs::write(&file, "{\"a\":1}").unwrap();
    Line::at(file.clone()).unwrap().write(Some(&json!({"type":"command","command":format!("{HOOK}claude-usage")}))).unwrap();
    Line::at(file.clone()).unwrap().off().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"a\":1}");
    // What Kinlink can't stand in front of safely, it leaves alone.
    for several in ["a; b", "a && b", "{ a", "a\nb", "a `b`"] {
        fs::write(&file, json!({"statusLine":{"type":"command","command":several}}).to_string()).unwrap();
        assert!(Line::at(file.clone()).unwrap().wanted(&dir).unwrap_err().to_string() == "compound", "{several}");
    }
    fs::remove_dir_all(dir).unwrap();
}
