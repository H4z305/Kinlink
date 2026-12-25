use super::*;

/// A made-up PC: one folder of programs, one home folder.
struct Made {
    dir: tempfile::TempDir,
    pc: Pc,
}
impl Made {
    fn new(programs: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (tools, home) = (dir.path().join("tools"), dir.path().join("home"));
        fs::create_dir_all(&tools).unwrap();
        fs::create_dir_all(&home).unwrap();
        for p in programs {
            let p = tools.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "not a program").unwrap();
        }
        let vars = [(HOME, home.clone()), (LOCAL, home.join("local")), ("APPDATA", home.join("roaming"))].into();
        Self { pc: Pc { dirs: vec![tools.clone(), tools.join("copilot-shim")], vars, only: false }, dir }
    }
    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }
    fn put(&self, path: &str, text: &str) -> PathBuf {
        let p = self.home().join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
        p
    }
    fn see(&self, id: &str, orca: &[&str], k: &Kept) -> Option<Found> {
        row(&self.pc, k, known(id).unwrap(), &orca.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }
    fn state(&self, id: &str) -> (&'static str, &'static str) {
        self.see(id, &[], &Kept::default()).map_or(("", ""), |f| (f.state, f.why))
    }
}
#[test]
fn every_kind_of_installation_is_found_and_none_is_started() {
    // The files are no programs at all: starting one would fail, and nothing here notices.
    let m = Made::new(&["claude.exe", "gemini.cmd", "opencode2.cmd", "aider.exe", "copilot-shim/copilot.exe", "grok.exe"]);
    for (rest, id) in [("local/agy/bin/agy.exe", "antigravity"), ("local/pnpm/hermes.cmd", "hermes"), (".bun/bin/pi.exe", "pi"),
        ("local/Programs/DeepSeek Harness/resources/runtime/cli/bin/dsh.cmd", "dsh"), ("local/Microsoft/WinGet/Links/cursor-agent.exe", "cursor"),
        ("local/Programs/Perplexity/Perplexity.exe", "perplexity")] {
        assert!(m.see(id, &[], &Kept::default()).is_none());
        m.put(rest, "");
        assert!(m.see(id, &[], &Kept::default()).unwrap().path.unwrap().ends_with(rest), "{id}");
    }
    assert!(m.see("opencode", &[], &Kept::default()).unwrap().path.unwrap().ends_with("opencode2.cmd"));
    assert_eq!((m.state("perplexity"), m.state("grok")), (("unusable", "window_only"), ("unusable", "orca_only")));
    assert_eq!(m.see("grok", &["grok"], &Kept::default()).unwrap().state, "unknown");
    // VS Code's starter isn't Copilot. The real one wins as soon as it is there, whatever the order of the search path.
    assert_eq!(m.state("copilot"), ("unusable", "starter"));
    m.put(".local/bin/copilot.exe", "");
    assert_eq!(m.state("copilot"), ("unknown", ""));
    // Known to Orca only.
    let f = m.see("muse", &["muse", "someone-private"], &Kept::default()).unwrap();
    assert!(f.path.is_none() && !f.runs() && f.orca.as_deref() == Some("muse"));
}
#[test]
fn a_state_says_only_what_is_known() {
    let m = Made::new(&["claude.exe", "gemini.cmd", "aider.exe"]);
    assert_eq!((m.state("claude"), m.state("gemini"), m.state("aider")), (("signin", ""), ("unknown", ""), ("unknown", "")));
    let file = m.put(".gemini/oauth_creds.json", "secret, and never read");
    m.put(".claude/.credentials.json", "");
    assert_eq!((m.state("claude"), m.state("gemini")), (("ready", "signed"), ("ready", "signed")));
    // A question that failed counts more than the file, until the file is newer than the question.
    let mut k = Kept::default();
    k.tried.insert("gemini".into(), Tried { at: when(&file) + 5, ok: false, ms: 3, why: "signin".into() });
    assert_eq!(m.see("gemini", &[], &k).unwrap().state, "signin");
    k.tried.get_mut("gemini").unwrap().why = "unasked".into();
    let f = m.see("gemini", &[], &k).unwrap();
    assert_eq!((f.state, f.why), ("unknown", "last"));
    k.tried.get_mut("gemini").unwrap().at -= 100;
    assert_eq!(m.see("gemini", &[], &k).unwrap().state, "ready");
}
#[test]
fn the_owners_own_choices_are_kept_and_checked() {
    let m = Made::new(&["mine.exe", "notes.txt"]);
    let (home, tools) = (m.home(), m.dir.path().join("tools"));
    let path = |n: &str| tools.join(n).to_string_lossy().into_owned();
    for bad in [path("notes.txt"), path("gone.exe"), "mine.exe".into(), r"\\server\x\mine.exe".into()] {
        assert!(add(&home, "gemini", "", &bad).is_err(), "{bad}");
    }
    assert!(add(&home, "", "a\u{202e}b", &path("mine.exe")).is_err());
    add(&home, "", "My helper", &path("mine.exe")).unwrap();
    add(&home, "gemini", "", &path("mine.exe")).unwrap();
    let k = kept(&home);
    let all = all(&m.pc, &k, &[]);
    let own = all.iter().find(|f| f.name == "My helper").unwrap();
    assert!(own.asks == "never" && own.way == Way::Window && all.iter().any(|f| f.id == "gemini" && f.hand));
    fs::write(home.join("ais.json"), "{broken").unwrap();
    assert!(kept(&home).hand.is_empty());
}
/// One answer per connection, then closed.
fn server(answers: Vec<&'static str>) -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || for a in answers {
        let (mut s, _) = l.accept().unwrap();
        let _ = s.read(&mut [0; 4096]);
        let _ = s.write_all(a.as_bytes());
    });
    port
}
#[test]
fn a_local_server_is_believed_only_when_it_answers_like_one() {
    let ask = |a: &'static str| http(server(vec![a]), "/", None, Duration::from_secs(2), &|| true);
    let ok = ask("HTTP/1.0 200 OK\r\nX: y\r\n\r\n{\"a\":1}").unwrap();
    assert_eq!((ok.0, ok.1.as_slice()), (200, b"{\"a\":1}".as_slice()));
    assert!(ask("hello there").is_err() && ask("HTTP/9 what\r\n\r\n").is_err() && ask("").is_err());
    // Nobody waits longer than asked, and a stop is heard.
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let begun = Instant::now();
    assert!(http(port, "/", None, Duration::from_millis(600), &|| true).is_err());
    assert!(http(port, "/", None, Duration::from_secs(60), &|| begun.elapsed() < Duration::from_secs(1)).is_err() && begun.elapsed() < Duration::from_secs(4));
}
#[test]
fn every_change_is_spelt_out_and_only_ours_goes_away() {
    let own: Vec<String> = ["C:\\Program Files\\Kin link\\kl.exe", "--home", "C:\\a b\\p", "mcp", "x"].map(String::from).into();
    let kl = &own[0];
    // As each program's own help has it, tried against the real ones with a copy of their settings on 2026-12-25.
    for (id, want) in [
        ("claude", format!("mcp add --transport stdio --scope user kinlink -- \"{kl}\" --home \"C:\\a b\\p\" mcp x")),
        ("gemini", format!("mcp add --scope user kinlink \"{kl}\" -- --home \"C:\\a b\\p\" mcp x")),
        ("antigravity", format!("mcp add kinlink -- \"{kl}\" --home \"C:\\a b\\p\" mcp x")),
        ("opencode", format!("mcp add --global kinlink -- \"{kl}\" --home \"C:\\a b\\p\" mcp x")),
        ("hermes", format!("mcp add kinlink --command \"{kl}\" --args --home \"C:\\a b\\p\" mcp x")),
    ] {
        let Tools::Command { add, .. } = known(id).unwrap().tools else { panic!("{id}") };
        assert_eq!(connect::line(Path::new("C:\\t\\n.exe"), &connect::adding(add, &own)), format!("n {want}"), "{id}");
    }
    assert_eq!(connect::adding(&["add", "{kl}", "{--arg=args}"], &own)[2..4], ["--arg=--home", "--arg=C:\\a b\\p"]);
    // The owner's file keeps every other character, on the way in and on the way out.
    let old = "{\r\n\t\"other\" : [1,2], // odd spacing stays\r\n}".replace(" // odd spacing stays", "").replace("],", "]");
    for (path, old) in [(&["mcpServers"][..], old.as_str()), (&["mcpServers"], "{\"mcpServers\": {\n  \"mine\":{\"command\":\"x\"}\n}, \"z\":null}"), (&["mcp", "servers"], "{\"mcp\":{\"servers\":{}}}")] {
        let new = connect::nested(old, path, Some("{\"command\":\"kl\"}")).unwrap();
        let v: Value = outside::text(&new).unwrap();
        assert_eq!(path.iter().fold(&v, |v, k| &v[*k])["kinlink"]["command"], "kl");
        let back = connect::nested(&new, path, None).unwrap();
        let (a, mut b): (Value, Value) = (outside::text(old).unwrap(), outside::text(&back).unwrap());
        if a["mcpServers"].is_null() && b["mcpServers"] == json!({}) { b.as_object_mut().unwrap().remove("mcpServers"); }
        assert_eq!(a, b);
        for kept in ["\"other\" : [1,2]", "\"mine\":{\"command\":\"x\"}", "\"z\":null"] { assert_eq!(old.contains(kept), back.contains(kept)); }
    }
    assert!(connect::nested("{\"a\":1} // a comment", &["mcpServers"], Some("{}")).is_err(), "what Kinlink can't read, it doesn't touch");
    let text = "model: x\nmcp_servers:\n  other:\n    command: y\n  kinlink:\n    command: C:\\K\\kl.exe\n    args:\n    - --home\n  third:\n    command: z\nend: 1\n";
    let mine = connect::yaml(text).unwrap();
    assert!(mine.contains("kl.exe") && mine.contains("--home") && !mine.contains("command: z"));
    assert!(connect::yaml("mcp_servers:\n  other:\n    kinlink: 1\nkinlink:\n  a: b\n").is_none());
}
#[test]
fn callers_and_kinds_follow_the_table() {
    for ai in ALL.iter().filter(|a| a.tools != Tools::No) {
        assert!(mcp::CALLERS.contains(&ai.id), "{}", ai.id);
    }
    assert!(mcp::CALLERS.iter().all(|c| known(c).is_ok()));
    // What 0.8.0 and 0.9.0 know must stay the same words.
    for old in ["claude", "codex", "gemini", "antigravity", "copilot", "cursor", "opencode", "grok", "pi", "muse"] {
        assert!(kinds().any(|k| k == old), "{old}");
    }
    let mut ids: Vec<_> = ALL.iter().map(|a| a.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), ALL.len());
}
/// The whole way with stand-ins: what is shown, one yes to exactly that, a result for each, and out again.
#[test]
fn connecting_all_does_what_was_shown_and_nothing_else() {
    let w = board::tests::World::new();
    let tools = PathBuf::from(std::env::var_os("KINLINK_TEST_TOOLS").unwrap());
    let m = Made::new(&[]);
    for p in ["lms.exe", "dsh.cmd", "copilot.exe"] { fs::write(tools.join(p), "").unwrap(); }
    let pc = Pc { dirs: vec![tools.clone()], only: true, ..m.pc.clone() };
    let ask = |a: &[&str]| connect::command(&w.home, &pc, a);
    let state = |id: &str| ask(&["look"]).unwrap()["items"].as_array().unwrap().iter().find(|v| v["id"] == id).unwrap()["state"].as_str().unwrap().to_owned();
    let file = m.put(".lmstudio/mcp.json", "{\n  \"mcpServers\": { \"mine\" :{\"command\":\"x\"}}\n}");
    let odd = m.put(".copilot/mcp-config.json", "{ // mine\n}");
    assert_eq!((state("claude").as_str(), state("dsh").as_str(), state("copilot").as_str()), ("absent", "none", "unreadable"));
    let ids = r#"["claude","codex","lmstudio","copilot","dsh"]"#;
    let plan = ask(&["plan", ids]).unwrap();
    assert_eq!(plan["items"].as_array().unwrap().iter().map(|v| v["id"].as_str().unwrap()).collect::<Vec<_>>(), ["claude", "codex", "lmstudio"]);
    let digest = plan["digest"].as_str().unwrap();
    assert!(ask(&["add", r#"["claude"]"#, digest]).is_err(), "a yes to three isn't a yes to one");
    assert!(ask(&["undo", "claude"]).is_err());
    let done = ask(&["add", ids, digest]).unwrap();
    assert!(done.as_array().unwrap().len() == 3 && done.as_array().unwrap().iter().all(|v| v["ok"] == true), "{done}");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("{ \"mine\" :{\"command\":\"x\"}") || text.contains("\"mine\" :{\"command\":\"x\"}"), "{text}");
    assert_eq!(fs::read_to_string(&odd).unwrap(), "{ // mine\n}");
    assert!(ask(&["add", ids, digest]).is_err(), "nothing left to add");
    // An entry someone else wrote under that name stays, whatever is asked.
    fs::write(tools.join("mcp-codex.txt"), "something else").unwrap();
    assert!(state("codex") == "other" && ask(&["undo", "codex"]).is_err());
    for id in ["claude", "lmstudio"] {
        assert_eq!(ask(&["undo", id]).unwrap()["state"], "absent");
    }
    assert_eq!(outside::text::<Value>(&fs::read_to_string(&file).unwrap()).unwrap(), json!({"mcpServers":{"mine":{"command":"x"}}}));
}
/// By hand on a real PC: `cargo test --lib live_ -- --ignored --nocapture`. It looks, and asks one local model for one word.
#[test]
#[ignore]
fn live_look_and_one_local_word() {
    let begun = Instant::now();
    for f in all(&Pc::here(), &Kept::default(), &[]) {
        println!("{:<12} {:<9} {:<12} {:<6} {} {}", f.id, f.state, f.why, f.asks, f.path.map(|p| p.display().to_string()).unwrap_or_default(), f.models.join(" "));
    }
    println!("looked in {} ms", begun.elapsed().as_millis());
    if let Ok(model) = std::env::var("KINLINK_LIVE_MODEL") {
        let begun = Instant::now();
        println!("{:?} after {} ms", answer("ollama", &model, "Reply with one word: ready.", Duration::from_secs(120), &|| true), begun.elapsed().as_millis());
    }
}
/// By hand, with the real programs and a copied home folder: USERPROFILE, APPDATA, LOCALAPPDATA and HOME point into the
/// temporary folder, KINLINK_LIVE_TOOLS lists where the programs are, KINLINK_TEST_TOOLS holds kl.exe.
#[test]
#[ignore]
fn live_connect_on_a_copy() {
    let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let temp = PathBuf::from(std::env::var_os("TEMP").unwrap());
    assert!(home.starts_with(&temp) && home != temp, "only ever on a copy");
    let mut pc = Pc::here();
    (pc.only, pc.dirs) = (false, std::env::split_paths(&std::env::var_os("KINLINK_LIVE_TOOLS").unwrap()).collect());
    let profile = home.join("profile");
    fs::create_dir_all(&profile).unwrap();
    let seed = |p: &str, t: &str| { let p = home.join(p); fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, t).unwrap(); };
    seed(".gemini/settings.json", r#"{"mine":{"a":[1,2]},"mcpServers":{"other":{"command":"x"}}}"#);
    seed(".gemini/config/mcp_config.json", r#"{"mcpServers":{"other":{"command":"x","args":[]}}}"#);
    seed(".config/opencode/opencode.json", r#"{"mine":true,"mcp":{"servers":{"other":{"type":"local","command":["x"]}}}}"#);
    seed(".lmstudio/mcp.json", r#"{"mcpServers":{"other":{"command":"x"}}}"#);
    seed(".copilot/mcp-config.json", "");
    seed(".claude.json", r#"{"mine":1,"mcpServers":{"other":{"command":"x","args":[],"env":{},"type":"stdio"}}}"#);
    seed(".codex/config.toml", "model = \"m\"\n\n[mcp_servers.other]\ncommand = \"x\"\n");
    let ask = |a: &[&str]| connect::command(&profile, &pc, a).unwrap();
    let look = ask(&["look"]);
    let ids: Vec<&str> = look["items"].as_array().unwrap().iter().filter(|v| v["state"] == "absent").map(|v| v["id"].as_str().unwrap()).collect();
    for v in look["items"].as_array().unwrap() { println!("{} {}\n    {}", v["id"], v["state"], v["change"]); }
    let ids = json!(ids).to_string();
    let plan = ask(&["plan", &ids]);
    assert!(connect::command(&profile, &pc, &["add", &ids, "not what was shown"]).is_err());
    for v in ask(&["add", &ids, plan["digest"].as_str().unwrap()]).as_array().unwrap() { println!("add  {} ok={} {}", v["id"], v["ok"], v["state"]); }
    let kept = |when: &str| for p in [".gemini/settings.json", ".gemini/config/mcp_config.json", ".config/opencode/opencode.json", ".lmstudio/mcp.json", ".claude.json", ".codex/config.toml"] {
        let t = fs::read_to_string(home.join(p)).unwrap();
        println!("{when} {p}: other {} mine {}", t.contains("other"), t.contains("mine") || t.contains("model = \"m\""));
    };
    kept("after adding,");
    for v in ask(&["look"])["items"].as_array().unwrap().iter().filter(|v| v["state"] == "ours") {
        let v = ask(&["undo", v["id"].as_str().unwrap()]);
        println!("undo {} ok={} {}", v["id"], v["ok"], v["state"]);
    }
    kept("after undoing,");
}
