//! Answers like Orca 1.4.318 did when its output was looked at (2026-12-25), including what it refuses. `mode.txt` beside it
//! makes it misbehave; words in a step's text decide what its worker does. Every call is written to `calls.jsonl`.
use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf, time::Duration};

fn out(v: Value) -> ! {
    println!("{v}");
    std::process::exit(if v["ok"] == true { 0 } else { 1 })
}
fn ok(v: Value) -> ! {
    out(json!({"id":"x","ok":true,"result":v,"_meta":{"runtimeId":"r"}}))
}
fn no(code: &str, message: &str) -> ! {
    out(json!({"id":"x","ok":false,"error":{"code":code,"message":message}}))
}
struct Args(Vec<String>);
impl Args {
    fn get(&self, flag: &str) -> Option<&str> {
        self.0.iter().position(|a| a == flag).and_then(|i| self.0.get(i + 1)).map(String::as_str)
    }
    fn need(&self, flag: &str) -> &str {
        self.get(flag).unwrap_or_else(|| no("invalid_argument", flag))
    }
    /// Orca refuses an option it doesn't know. So a misspelt one, or text that turned into one, fails here too.
    fn only(&self, known: &[&str], n: usize) {
        let mut i = n;
        while i < self.0.len() {
            let a = self.0[i].as_str();
            if matches!(a, "--json" | "--full" | "--keep-open") { i += 1; continue }
            if !known.contains(&a) { no("invalid_argument", a) }
            i += 2;
        }
        if self.get("--environment").is_some_and(|e| e != "local") { no("invalid_argument", "environment") }
    }
}
fn main() {
    let exe = std::env::current_exe().unwrap();
    let dir: PathBuf = exe.parent().unwrap().into();
    let me = exe.file_stem().unwrap().to_string_lossy().to_lowercase();
    let a = Args(std::env::args().skip(1).collect());
    let mode = fs::read_to_string(dir.join("mode.txt")).unwrap_or_default().trim().to_string();
    let spec = a.get("--spec-file").or(a.get("--body-file")).map(|f| fs::read_to_string(f).unwrap());
    let leaks: Vec<String> = std::env::vars().map(|v| v.0).filter(|k| k.starts_with("ORCA_")).collect();
    let mut log = fs::OpenOptions::new().create(true).append(true).open(dir.join("calls.jsonl")).unwrap();
    writeln!(log, "{}", json!({"who":me,"args":a.0,"text":spec,"leaks":leaks})).unwrap();
    if me != "orca" { tool(&dir, &me, &a) }
    match mode.as_str() {
        "slow" => std::thread::sleep(Duration::from_secs(600)),
        "odd" => { println!("Orca says hi"); return }
        "deep" => { println!("{}", "[".repeat(100_000)); return }
        "big" => { let _ = std::io::stdout().write_all(&vec![b' '; 5 << 20]); return }
        "closed" if a.0[0] != "status" => no("runtime_unavailable", "Orca is not running"),
        _ => {}
    }
    // One caller at a time.
    let lock = dir.join("lock");
    for _ in 0..500 { if fs::OpenOptions::new().write(true).create_new(true).open(&lock).is_ok() { break } std::thread::sleep(Duration::from_millis(10)) }
    struct Free(PathBuf);
    impl Drop for Free { fn drop(&mut self) { let _ = fs::remove_file(&self.0); } }
    let file = dir.join("fake.json");
    let mut s: Value = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({"n":100,"terms":[],"runs":[],"workers":[],"mail":[]}));
    let said = { let _free = Free(lock); let v = orca(&dir, &mode, &a, spec, &mut s); fs::write(&file, s.to_string()).unwrap(); v };
    match said { Ok(v) => ok(v), Err((code, words)) => no(code, words) }
}
type Said = Result<Value, (&'static str, &'static str)>;
fn next(s: &mut Value, prefix: &str) -> String {
    let n = s["n"].as_u64().unwrap() + 1;
    s["n"] = json!(n);
    format!("{prefix}_{n:012}")
}
fn from(a: &Args, s: &Value) -> Result<String, (&'static str, &'static str)> {
    let Some(f) = a.get("--from") else { return Err(("no_active_sender_terminal", "Could not determine the calling terminal")) };
    if s["terms"].as_array().unwrap().iter().any(|t| t == f) { Ok(f.into()) } else { Err(("terminal_handle_stale", "stale")) }
}
fn orca(dir: &std::path::Path, mode: &str, a: &Args, spec: Option<String>, s: &mut Value) -> Said {
    let words: Vec<&str> = a.0.iter().map(String::as_str).take_while(|w| !w.starts_with("--")).collect();
    match words.as_slice() {
        ["status"] => {
            a.only(&[], 1);
            let caps = if mode == "old" { json!(["orchestration.contract.v1"]) } else { json!(["orchestration.contract.v1","orchestration.worker-launch-preferences.v1","orchestration.worker-stop-verdict.v1"]) };
            Ok(json!({"runtime":{"state":if mode == "closed" {"stopped"} else {"ready"},"reachable":mode != "closed","appVersion":"1.4.318","capabilities":caps}}))
        }
        ["agent", "installed"] => {
            a.only(&["--environment"], 2);
            let mut v = json!([{"id":"claude","name":"Claude","default":true},{"id":"codex","name":"Codex"},{"id":"my-secret-agent","name":"C:\\Users\\someone\\agent"}]);
            if mode == "hostile" { v = json!([{"id":"--pairing-code","name":"x"},{"id":"claude","name":"Cl\u{202e}aude\u{200b}"},{"id":7},{"id":"a b","name":"y"}]) }
            Ok(json!({"agents":v}))
        }
        ["agent", "models"] => {
            a.only(&["--environment", "--agent"], 2);
            Ok(json!({"agent":a.need("--agent"),"models":match a.need("--agent") {
                "claude" => json!([{"id":"claude-opus-5-6","label":"Opus 5.6","isDefault":true,"efforts":[{"value":"low"},{"value":"medium"},{"value":"high"}]},{"id":"claude-sonnet-5-6","label":"Sonnet 5.6","efforts":[{"value":"medium"}]},{"id":"--x","label":"bad"}]),
                "codex" => json!([{"id":"gpt-6.2-sol","label":"GPT-6.2 Sol","isDefault":true,"efforts":[{"value":"medium"},{"value":"high"},{"value":"ludicrous"}]}]),
                _ => json!([]) }}))
        }
        ["repo", "list"] => {
            a.only(&["--environment"], 2);
            let path = dir.to_string_lossy().replace('\\', "/");
            Ok(json!({"repos":[{"id":"1","displayName":"Garden","path":path,"kind":"git"},{"id":"2","displayName":"far","path":"/srv/x"},{"id":"3","displayName":"net","path":"\\\\server\\x"}]}))
        }
        ["repo", "add"] => {
            a.only(&["--environment", "--path", "--kind"], 2);
            Ok(json!({"repo":{"path":a.need("--path")}}))
        }
        ["worktree", "activate"] => {
            a.only(&["--environment", "--worktree"], 2);
            Ok(json!({}))
        }
        ["worktree", "ps"] => {
            a.only(&["--environment"], 2);
            let path = dir.to_string_lossy().replace('\\', "/");
            Ok(json!({"worktrees":[
                {"worktreeId":"folder:11111111-2222-3333-4444-555555555555","hostId":"local","repo":"Garden","displayName":"main","path":path},
                {"worktreeId":format!("repo-1::{path}/other"),"hostId":"local","repo":"Notes","displayName":"spring","path":format!("{path}/other")},
                {"worktreeId":"folder:away","hostId":"ssh:x","repo":"Away","path":"/srv/x"},
                {"worktreeId":"--all","hostId":"local","repo":"bad","path":"C:/x"}]}))
        }
        ["terminal", "create"] => {
            a.only(&["--environment", "--worktree", "--title", "--shell", "--command"], 2);
            // The coordinator's terminal must not be a shell that reads what Orca types.
            assert!(a.need("--command").ends_with("kl.exe\" orca-desk & exit") && a.need("--shell") == "cmd.exe");
            let t = next(s, "term");
            s["terms"].as_array_mut().unwrap().push(json!(t));
            Ok(json!({"terminal":{"handle":t}}))
        }
        ["terminal", "close"] => {
            a.only(&["--environment", "--terminal"], 2);
            let t = a.need("--terminal").to_string();
            s["terms"].as_array_mut().unwrap().retain(|x| *x != t);
            Ok(json!({"closed":true}))
        }
        ["orchestration", "run-create"] => {
            a.only(&["--environment", "--from", "--objective"], 2);
            let f = from(a, s)?;
            let r = next(s, "run");
            s["runs"].as_array_mut().unwrap().push(json!({"id":r,"from":f}));
            Ok(json!({"runId":r,"objective":a.need("--objective")}))
        }
        ["orchestration", "run-use"] => {
            a.only(&["--environment", "--from", "--id"], 2);
            let (f, id) = (from(a, s)?, a.need("--id").to_string());
            let r = s["runs"].as_array_mut().unwrap().iter_mut().find(|r| r["id"] == id).ok_or(("run_not_found", "no such Run"))?;
            r["from"] = json!(f);
            Ok(json!({"runId":id}))
        }
        ["orchestration", "worker-start"] => {
            a.only(&["--environment", "--from", "--run", "--worktree", "--agent", "--model", "--effort", "--task-title", "--spec-file"], 2);
            let (f, run) = (from(a, s)?, a.need("--run").to_string());
            if !s["runs"].as_array().unwrap().iter().any(|r| r["id"] == run && r["from"] == f) { return Err(("consumer_fenced", "another terminal has this Run")) }
            if a.get("--effort").is_some() && a.get("--model").is_none() { return Err(("invalid_argument", "effort needs model")) }
            let text = spec.unwrap();
            if text.contains("[refuse]") { return Err(("agent_not_available", "This agent is turned off in Settings \u{202e}.")) }
            let (d, t) = (next(s, "ctx"), next(s, "task"));
            s["workers"].as_array_mut().unwrap().push(json!({"d":d,"t":t,"run":run,"text":text,"looks":0,"state":"in_progress","asked":""}));
            if mode == "lost-start" { fs::write(dir.join("fake.json"), s.to_string()).unwrap(); let _ = fs::remove_file(dir.join("lock")); println!("cut off"); std::process::exit(1) }
            if mode == "start-unknown" { return Err(("start_outcome_unknown", "terminal: x")) }
            if mode == "start-failed" { s["workers"].as_array_mut().unwrap().last_mut().unwrap()["state"] = json!("failed"); return Err(("start_failed", "agent_readiness: the agent never got ready")) }
            Ok(json!({"dispatchId":d,"taskId":t,"runId":run,"state":"ready"}))
        }
        ["orchestration", "worker-list"] => {
            a.only(&["--environment", "--run", "--limit"], 2);
            let run = a.need("--run").to_string();
            let mut workers = s["workers"].take();
            for w in workers.as_array_mut().unwrap().iter_mut().filter(|w| w["run"] == run && w["state"] == "in_progress") {
                let (looks, text) = (w["looks"].as_u64().unwrap() + 1, w["text"].as_str().unwrap().to_string());
                w["looks"] = json!(looks);
                let d = w["d"].as_str().unwrap().to_string();
                let mut mail = |kind: &str, body: &str, mut p: Value| {
                    let id = next(s, "msg");
                    p["dispatchId"] = json!(d);
                    let n = s["n"].clone();
                    s["mail"].as_array_mut().unwrap().push(json!({"id":id,"run_id":run,"from_handle":format!("dispatch:{d}"),"to_handle":format!("run:{run}"),"type":kind,"subject":"s","body":body,
                        "thread_id":if kind == "question" { json!(id) } else { Value::Null },"payload":p.to_string(),"sequence":n}));
                    id
                };
                let answered = w["answered"] == true;
                if text.contains("[ask]") && !answered {
                    if w["asked"] == "" { w["asked"] = json!(mail("question", "Which colour?", json!({"question":"Which colour? \u{202e}evil","options":[]}))) }
                } else if text.contains("[quota]") {
                    if looks == 1 { mail("escalation", "You've hit your limit", json!({"stopReason":"error","failureKind":"rate-limited","resetsAt":4102444800u64})); }
                    if looks == 3 { w["state"] = json!("failed") }
                } else if text.contains("[stay]") {
                } else if text.contains("[fail]") {
                    mail("worker_done", "I couldn't reach the repo", json!({"outcome":"failed"}));
                    w["state"] = json!("failed");
                } else if looks >= 2 {
                    let first = text.lines().next().unwrap_or("").to_string();
                    mail("worker_done", &format!("Did it: {first}"), json!({"outcome":"succeeded"}));
                    w["state"] = json!("succeeded");
                }
            }
            let row = |w: &Value| json!({"dispatchId":w["d"],"taskId":w["t"],"runId":w["run"],"workerState":if w["state"] == "in_progress" { json!("ready") } else { w["state"].clone() },
                "projection":{"outcome":w["state"],"liveness":{"verdict":"live"},"attention":{"requiresAction":false,"categories":[]}}});
            let mut rows: Vec<Value> = workers.as_array().unwrap().iter().filter(|w| w["run"] == run || mode == "hostile").map(row).collect();
            if mode == "hostile" { rows.push(json!({"dispatchId":"ctx_1; calc","taskId":"task_0001","runId":run,"projection":{"outcome":"succeeded"}})) }
            s["workers"] = workers;
            Ok(json!({"workers":rows}))
        }
        ["orchestration", "inbox"] => {
            a.only(&["--environment", "--run", "--limit"], 2);
            let run = a.need("--run");
            Ok(json!({"messages":s["mail"].as_array().unwrap().iter().filter(|m| m["run_id"] == run).collect::<Vec<_>>()}))
        }
        ["orchestration", "reply"] => {
            a.only(&["--environment", "--from", "--run", "--id", "--body-file"], 2);
            let (f, q) = (from(a, s)?, a.need("--id").to_string());
            let run = a.need("--run").to_string();
            if !s["runs"].as_array().unwrap().iter().any(|r| r["id"] == run && r["from"] == f) { return Err(("consumer_fenced", "x")) }
            let w = s["workers"].as_array_mut().unwrap().iter_mut().find(|w| w["asked"] == q).ok_or(("message_not_found", "x"))?;
            w["answered"] = json!(true);
            let d = w["d"].as_str().unwrap().to_string();
            let (id, n) = (next(s, "msg"), s["n"].clone());
            s["mail"].as_array_mut().unwrap().push(json!({"id":id,"run_id":run,"from_handle":format!("run:{run}"),"to_handle":format!("dispatch:{d}"),"type":"status","body":spec,"thread_id":q,"payload":null,"sequence":n}));
            Ok(json!({"messageId":id}))
        }
        ["orchestration", "worker-stop"] => {
            a.only(&["--environment", "--dispatch"], 2);
            let d = a.need("--dispatch").to_string();
            if mode == "stop-unknown" { return Err(("stop_unknown", "could not prove it")) }
            let w = s["workers"].as_array_mut().unwrap().iter_mut().find(|w| w["d"] == d).ok_or(("dispatch_not_found", "x"))?;
            w["state"] = json!("stopped");
            Ok(json!({"state":"stopped"}))
        }
        _ => Err(("unknown_command", "Unknown command")),
    }
}
/// `claude mcp …` and `codex mcp …`, as far as Kinlink uses them.
fn tool(dir: &std::path::Path, me: &str, a: &Args) -> ! {
    let file = dir.join(format!("mcp-{me}.txt"));
    let w: Vec<&str> = a.0.iter().map(String::as_str).collect();
    let code = match w.as_slice() {
        ["mcp", "get", "kinlink"] => match fs::read_to_string(&file) { Ok(t) => { println!("{t}"); 0 } Err(_) => 1 },
        ["mcp", "add", rest @ ..] => {
            let at = rest.iter().position(|x| *x == "--").unwrap();
            assert!(rest[at - 1] == "kinlink" && (me == "codex" || rest[..at - 1] == ["--transport", "stdio", "--scope", "user"]));
            fs::write(&file, rest[at + 1..].join("\n")).unwrap();
            0
        }
        ["mcp", "remove", .., "kinlink"] => i32::from(fs::remove_file(&file).is_err()),
        _ => 1,
    };
    std::process::exit(code)
}
