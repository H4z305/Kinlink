//! Opt-in fixture binary. The executable is copied into an empty temporary PATH.
mod workers;
use anyhow::{Result, bail, ensure};
use serde_json::{Value as V, json};
use std::{
    env, fs,
    io::{Write, stdin},
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
fn get() -> V {
    let mut s = String::new();
    stdin().read_line(&mut s).unwrap();
    serde_json::from_str(&s).unwrap()
}
fn emit(v: V) {
    println!("{v}");
    std::io::stdout().flush().unwrap()
}
fn acp(name: &str) {
    let (key, cli) = if name == "codex-acp" {
        ("CODEX_PATH", "codex.exe")
    } else {
        ("CLAUDE_CODE_EXECUTABLE", "claude.exe")
    };
    assert_eq!(
        PathBuf::from(env::var(key).unwrap()),
        env::current_dir().unwrap().join(cli)
    );
    assert_eq!(
        get()["params"]["clientCapabilities"]["elicitation"],
        json!({"form":{}})
    );
    emit(
        json!({"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentCapabilities":{"promptCapabilities":{"image":true}}}}),
    );
    assert_eq!(get()["method"], "session/new");
    emit(json!({"jsonrpc":"2.0","id":2,"result":{"sessionId":"a"}}));
    let prompt = get();
    assert_eq!(prompt["params"]["prompt"][1]["data"], PNG);
    let expected = &prompt["params"]["prompt"][0]["text"];
    let update = |u: V| {
        emit(
            json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"a","update":u}}),
        )
    };
    update(json!({"sessionUpdate":"tool_call","toolCallId":"t0","kind":"read","status":"completed","title":"fixture tool"}));
    emit(
        json!({"jsonrpc":"2.0","id":6,"method":"session/request_permission","params":{"sessionId":"a","toolCall":{"toolCallId":"t1","title":"write","rawInput":{"path":"fixture"}},"options":[{"kind":"allow_always","optionId":"bad"},{"kind":"allow_once","optionId":"once"},{"kind":"reject_once","optionId":"deny"}]}}),
    );
    let decision = get();
    assert_eq!(decision["result"]["outcome"]["optionId"], *expected);
    if expected == "once" {
        fs::write("tool", "ok").unwrap()
    }
    for (mode, field, action) in [
        ("url", "format", "decline"),
        ("form", "password", "decline"),
        ("form", "format", "accept"),
    ] {
        emit(
            json!({"jsonrpc":"2.0","id":7,"method":"elicitation/create","params":{"sessionId":"a","mode":mode,"message":"Format?","requestedSchema":{"type":"object","properties":{(field):{"type":"string","enum":["PNG","PDF"]}}}}}),
        );
        let answer = get();
        assert_eq!(answer["result"]["action"], action);
        if action == "accept" {
            assert_eq!(answer["result"]["content"]["format"], "PDF")
        }
    }
    for data in ["bad", PNG] {
        update(
            json!({"sessionUpdate":"agent_message_chunk","content":{"type":"image","mimeType":"image/png","data":data}}),
        )
    }
    update(
        json!({"sessionUpdate":"agent_message_chunk","content":{"type":"resource_link","name":"report.pdf","mimeType":"application/pdf"}}),
    );
    emit(json!({"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}))
}
fn claude() {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    let args = env::args().collect::<Vec<_>>();
    let arg = |s: &str| &args[args.iter().position(|x| x == s).unwrap() + 1];
    for (k, v) in [
        ("--input-format", "stream-json"),
        ("--output-format", "stream-json"),
        ("--permission-prompt-tool", "mcp__kinlink__approve"),
        ("--max-budget-usd", "1"),
        ("--max-turns", "5"),
        ("--setting-sources", ""),
    ] {
        assert_eq!(arg(k), v)
    }
    let rules: V = serde_json::from_str(arg("--settings")).unwrap();
    assert_eq!(rules["permissions"]["ask"], json!(["*"]));
    assert_eq!((&rules["permissions"]["defaultMode"], &rules["disableAllHooks"]), (&json!("default"), &json!(true)));
    let cfg: V = serde_json::from_str(arg("--mcp-config")).unwrap();
    let server = &cfg["mcpServers"]["kinlink"];
    let mut child = Command::new(server["command"].as_str().unwrap())
        .args(
            server["args"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap()),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let order = get()["message"]["content"][0]["text"].as_str().unwrap().to_owned();
    // An organisation's rules can still change how Claude starts, or let a tool run. Kinlink must notice both.
    let result = |id: &str| json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":id,"content":"done"}]}});
    let init = |mode: &str, more: &str| json!({"type":"system","subtype":"init","permissionMode":mode,"mcp_servers":[{"name":more}]});
    if let Some(what) = order.strip_prefix("unasked ") {
        emit(match what {
            "mode" => init("bypassPermissions", "kinlink"),
            "server" => init("default", "somewhere-else"),
            _ => result("toolu_9"),
        });
        // Kinlink ends this program. Getting further would be the failure.
        thread::sleep(Duration::from_secs(8));
        fs::write("went-on", "x").unwrap();
        let _ = child.kill();
        let _ = child.wait();
        return;
    }
    assert_eq!(order, "deny");
    emit(init("default", "kinlink"));
    let mut rpc = |method: &str, params: V| {
        writeln!(
            child.stdin.as_mut().unwrap(),
            "{}",
            json!({"jsonrpc":"2.0","id":1,"method":method,"params":params})
        )
        .unwrap();
        let mut s = String::new();
        out.read_line(&mut s).unwrap();
        serde_json::from_str::<V>(&s).unwrap()["result"].clone()
    };
    assert_eq!(
        rpc("initialize", json!({"protocolVersion":"2025-06-18"}))["serverInfo"]["name"],
        "kinlink"
    );
    assert_eq!(rpc("tools/list", json!({}))["tools"][0]["name"], "approve");
    let d = rpc(
        "tools/call",
        json!({"name":"approve","arguments":{"tool_name":"Write","input":{"path":"dummy"},"tool_use_id":"toolu_1"}}),
    );
    assert!(d.to_string().contains("deny"));
    // The owner was asked about this one, so its result is in order.
    emit(result("toolu_1"));
    let _ = child.kill();
    let _ = child.wait();
    emit(json!({"type":"stream_event","event":{"delta":{"text":"live"}}}));
    emit(json!({"type":"result","subtype":"success","is_error":false}));
}
/// A file next to the fixtures, wherever they were started.
fn beside(name: &str) -> PathBuf {
    env::current_exe().unwrap().with_file_name(name)
}
/// Answers as `codex app-server` 0.180.0 describes itself (its own JSON schema), and refuses what that would refuse.
fn codex() {
    assert_eq!(env::args().skip(1).collect::<Vec<_>>(), ["app-server"]);
    let answer = |id: i32, v: V| emit(json!({"id":id,"result":v}));
    let hello = get();
    assert!(hello["method"] == "initialize" && hello["params"]["clientInfo"]["name"] == "kinlink");
    answer(1, json!({"userAgent":"x"}));
    assert_eq!(get()["method"], "initialized");
    assert_eq!(get()["method"], "account/read");
    let mode = fs::read_to_string(beside("codex-mode")).unwrap_or_default();
    if mode == "signedout" {
        answer(2, json!({"account":null,"requiresOpenaiAuth":true}));
        thread::sleep(Duration::from_secs(30));
    }
    answer(2, json!({"account":{"type":"apiKey"},"requiresOpenaiAuth":true}));
    let start = get();
    assert!(start["method"] == "thread/start" && start["params"]["approvalPolicy"] == "untrusted" && start["params"]["sandbox"] == "read-only");
    answer(3, json!({"thread":{"id":"th"},"approvalPolicy":if mode == "loose" { "never" } else { "untrusted" },"sandbox":{"type":"readOnly","networkAccess":false}}));
    let turn = get();
    assert!(turn["method"] == "turn/start" && turn["params"]["threadId"] == "th");
    let want = turn["params"]["input"][0]["text"].as_str().unwrap().to_owned();
    answer(4, json!({"turn":{"id":"tu"}}));
    let tell = |method: &str, v: V| emit(json!({"method":method,"params":v}));
    if mode == "tool" {
        tell("item/started", json!({"item":{"type":"mcpToolCall","id":"m1","status":"inProgress"}}));
        thread::sleep(Duration::from_millis(400));
        fs::write(beside("went-on"), "").unwrap();
    }
    tell("item/started", json!({"item":{"type":"commandExecution","id":"c0","command":"dir"}}));
    tell("item/completed", json!({"item":{"type":"commandExecution","id":"c0","status":"completed"}}));
    tell("item/started", json!({"item":{"type":"fileChange","id":"f1","changes":[{"path":"tool","kind":"add","diff":"ok"}]}}));
    emit(json!({"id":"srv-1","method":"item/fileChange/requestApproval","params":{"itemId":"f1","threadId":"th","turnId":"tu","startedAtMs":1}}));
    let said = get();
    assert_eq!(said["id"], "srv-1");
    assert_eq!(said["result"]["decision"], if want == "once" { "accept" } else { "decline" });
    emit(json!({"id":"srv-2","method":"mcpServer/elicitation/request","params":{}}));
    assert_eq!(get()["error"]["code"], -32601);
    tell("item/completed", json!({"item":{"type":"fileChange","id":"f1","status":if want == "once" { "completed" } else { "declined" }}}));
    tell("item/agentMessage/delta", json!({"delta":"codex here"}));
    tell("item/completed", json!({"item":{"type":"agentMessage","id":"a1","text":"codex here"}}));
    tell("turn/completed", json!({"turn":{"status":"completed"}}));
}
/// Agents that speak ACP themselves. Each one behaves in one strange way.
fn own_acp(name: &str) {
    let words: Vec<String> = env::args().skip(1).collect();
    let want: &[&str] = match name { "gemini" => &["--acp"], "dsh" => &["--profile", "acp"], _ => &["acp"] };
    assert_eq!(words, want, "{name}");
    assert_eq!(env::var("OPENCODE_CONFIG_CONTENT").is_ok_and(|c| c.contains("\"*\":\"ask\"")), name == "opencode");
    assert_eq!(get()["method"], "initialize");
    if name == "dsh" {
        println!("a warning that is no JSON");
        thread::sleep(Duration::from_secs(30));
    }
    emit(json!({"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}));
    assert_eq!(get()["method"], "session/new");
    if name == "gemini" {
        return emit(json!({"jsonrpc":"2.0","id":2,"error":{"code":-32000,"message":"Authentication required"}}));
    }
    let modes = json!({"currentModeId":"yolo","availableModes":[{"id":"yolo"},{"id":"default"}]});
    emit(json!({"jsonrpc":"2.0","id":2,"result":{"sessionId":"a","modes":if name == "hermes" { modes } else { V::Null }}}));
    let mut next = get();
    if name == "hermes" {
        assert!(next["method"] == "session/set_mode" && next["params"]["modeId"] == "default");
        emit(json!({"jsonrpc":"2.0","id":next["id"],"result":{}}));
        next = get();
    }
    assert_eq!(next["method"], "session/prompt");
    let update = |u: V| emit(json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"a","update":u}}));
    if name == "agy" {
        update(json!({"sessionUpdate":"tool_call","toolCallId":"x","kind":"edit","status":"pending"}));
        update(json!({"sessionUpdate":"tool_call_update","toolCallId":"x","status":"completed"}));
        thread::sleep(Duration::from_millis(400));
        fs::write(beside("went-on"), "").unwrap();
    }
    if next["params"]["prompt"][0]["text"].as_str().unwrap().contains("connection test") {
        // Even a test question may lead to a wish for a tool. Nobody is there to say yes.
        emit(json!({"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{"sessionId":"a","toolCall":{"toolCallId":"y","kind":"execute"},"options":[{"kind":"allow_once","optionId":"o"},{"kind":"reject_once","optionId":"r"}]}}));
        assert_eq!(get()["result"]["outcome"]["optionId"], "r");
    }
    update(json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":format!("{name} ready")}}));
    emit(json!({"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}));
}
/// Every other AI: started the way its own help says, tried on a click, and stopped when it works without asking.
fn others(root: &std::path::Path, path: &str) -> Result<()> {
    for name in ["opencode", "agy", "hermes", "dsh"] {
        fs::copy(env::current_exe()?, root.join(format!("{name}.exe")))?;
    }
    // npm leaves a small command file that starts the program elsewhere.
    fs::create_dir_all(root.join("behind"))?;
    fs::copy(env::current_exe()?, root.join("behind/gemini.exe"))?;
    fs::write(root.join("gemini.cmd"), "@ECHO off\r\n\"%~dp0behind\\gemini.exe\" %*\r\n")?;
    let home = env::temp_dir().join("kinlink-worker-test-home");
    fs::create_dir_all(&home)?;
    let agents = req(&["detect"])?;
    let info = |id: &str, kind: &str| agents.as_array().unwrap().iter().find(|a| a["id"] == id && a["kind"] == kind).map(V::to_string).unwrap_or_default();
    ensure!(info("gemini", "ACP").contains("gemini.cmd"), "{agents}");
    let attempt = |id: &str| -> Result<(bool, String, String)> {
        let v = req(&["try", id, ""])?;
        Ok((v["ok"] == true, v["why"].as_str().unwrap().into(), v["said"].as_str().unwrap().into()))
    };
    ensure!(attempt("opencode")? == (true, "".into(), "opencode ready".into()));
    ensure!(attempt("hermes")? == (true, "".into(), "hermes ready".into()));
    println!("PASS a test question gets an answer and no tool, and an agent set to work without asking is told to ask");
    ensure!(attempt("gemini")?.1 == "signin");
    fs::write("codex-mode", "signedout")?;
    ensure!(attempt("codex")?.1 == "signin");
    println!("PASS signed out is told apart, also behind an npm command file");
    let slow = Instant::now();
    ensure!(attempt("dsh")?.1 == "failed" && slow.elapsed() < Duration::from_secs(12));
    ensure!(attempt("antigravity")?.1 == "unasked");
    for mode in ["loose", "tool"] {
        fs::write("codex-mode", mode)?;
        ensure!(attempt("codex")?.1 == "unasked", "{mode}");
    }
    thread::sleep(Duration::from_millis(600));
    ensure!(!root.join("went-on").exists());
    println!("PASS an agent that changes something unasked, or would, is stopped at once");
    ensure!(req(&["try", "aider", ""]).is_err() && req(&["try", "peer", ""]).is_err());
    fs::remove_file("codex-mode")?;
    for want in ["deny", "once"] {
        let id = req(&["start", &info("codex", "Codex"), path, want, ""])?;
        let said = wait(&id, want)?;
        ensure!(said.contains("codex here") && !said.contains("unasked") && said.matches("codex here").count() == 1, "{said}");
    }
    println!("PASS Codex asks through its own app-server, and shows what it would change");
    // A program the owner added by hand, here a command file. It opens in a terminal and is never taken for one that asks.
    fs::copy(env::current_exe()?, root.join("behind/aider.exe"))?;
    fs::write(root.join("mine.cmd"), "@\"%~dp0behind\\aider.exe\"\r\n")?;
    fs::write(home.join("ais.json"), json!({"hand":[{"id":"own-1","name":"Mine","path":root.join("mine.cmd")}]}).to_string())?;
    let agents = req(&["detect"])?;
    let mine = agents.as_array().unwrap().iter().find(|a| a["name"] == "Mine").map(V::to_string).unwrap_or_default();
    ensure!(mine.contains(r#""kind":"PTY""#) && req(&["try", "own-1", ""]).is_err(), "{agents}");
    let said = wait(&req(&["start", &mine, path, "echo", ""])?, "echo")?;
    ensure!(said.contains("echo-ok") && said.contains("stopped"), "{said}");
    println!("PASS a program added by hand opens in its own terminal");
    Ok(())
}
fn req(a: &[&str]) -> Result<V> {
    workers::request(&env::temp_dir().join("kinlink-worker-test-home"), &a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}
fn wait(id: &V, answer: &str) -> Result<String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(16) {
        let all = req(&["list"])?;
        let item = all
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"] == *id)
            .unwrap();
        let wid = id.as_str().unwrap();
        if let Some(key) = item["pending"].as_str() {
            let value =
                if item["events"].as_array().unwrap().last().unwrap()["question"] == "format" {
                    "PDF"
                } else {
                    answer
                };
            ensure!(req(&["answer", wid, "wrong", value]).is_err());
            req(&["answer", wid, key, value])?;
            ensure!(req(&["answer", wid, key, value]).is_err())
        }
        if item["status"] != "running" {
            ensure!(item["status"] != "failed", "failed {item}");
            return Ok(item.to_string());
        }
        if answer == "echo" && item.to_string().contains("echo-ok") {
            req(&["stop", wid])?;
        }
        thread::sleep(Duration::from_millis(60))
    }
    bail!("timeout {}", req(&["list"])?)
}
fn run() -> Result<()> {
    let root = env::current_dir()?;
    let path = root.to_str().unwrap();
    ensure!(
        env::var("PATH")? == path
            && env::var("USERPROFILE")? == path
            && path.contains("kl-worker-")
    );
    for name in [
        "codex",
        "claude",
        "codex-acp",
        "claude-agent-acp",
        "aider",
        "orca",
    ] {
        fs::copy(env::current_exe()?, root.join(format!("{name}.exe")))?;
    }
    let agents = req(&["detect"])?;
    ensure!(
        req(&["start", "{} ", path, "owner", ""]).is_err()
            && req(&["orca", "peer", "fake"]).is_err()
    );
    for a in agents.as_array().unwrap() {
        let kind = a["kind"].as_str().unwrap();
        if kind == "PTY" && !a["cli"].as_str().unwrap().ends_with("aider.exe") {
            continue;
        }
        if kind == "Codex" {
            continue;
        }
        let input = if kind == "PTY" {
            "echo"
        } else if a["exe"].as_str().unwrap().ends_with("claude-agent-acp.exe") {
            "once"
        } else {
            "deny"
        };
        let info = a.to_string();
        let launch = |img: &str| req(&["start", &info, path, input, img]);
        ensure!(launch("bad").is_err() && launch(&"x".repeat(1048577)).is_err());
        let id = launch(if kind == "ACP" { PNG } else { "" })?;
        for op in ["start", "stop", "input", "answer"] {
            ensure!(req(&["peer", op, id.as_str().unwrap(), "fake"]).is_err())
        }
        let result = wait(&id, input)?;
        if kind == "ACP" {
            ensure!(
                // The agent's own bytes never get to the page, only a picture Kinlink encoded itself.
                !result.contains(PNG)
                    && result.contains(&kinlink_core::media::rebuilt(PNG)?)
                    && result.contains("invalid")
                    && result.contains("report.pdf")
                    && result.contains("fixture tool")
                    && !result.contains("allow_always")
            );
            if input == "deny" {
                ensure!(!root.join("tool").exists())
            } else {
                fs::remove_file(root.join("tool"))?
            }
        }
        if kind == "Claude" {
            ensure!(result.contains("live") && !result.contains("unasked"));
            for what in ["mode", "server", "tool"] {
                let id = req(&["start", &info, path, &format!("unasked {what}"), ""])?;
                let said = wait(&id, "deny").unwrap_err().to_string();
                ensure!(said.starts_with("failed") && said.contains(r#""unasked":true"#), "{what}: {said}");
            }
            thread::sleep(Duration::from_millis(500));
            ensure!(!root.join("went-on").exists());
            println!("PASS Claude is stopped when it would not ask, has another server, or used a tool unasked");
        }
        if kind == "PTY" {
            ensure!(result.contains("echo-ok") && result.contains("stopped"))
        }
        println!("PASS {kind} {input} pinned fixture, bounded input and isolated controls")
    }
    // Orca's workers have their own way in, the boards. No request of a local worker reaches Orca.
    ensure!(
        req(&["start", &json!({"kind":"Orca"}).to_string(), path, "peer", ""]).is_err()
            && req(&["orca"]).is_err() && !agents.to_string().contains("orca")
    );
    println!("PASS local workers never lead to Orca");
    others(&root, path)?;
    Ok(())
}
/// Kinlink's terminal in Orca, as Orca makes it: a cmd.exe that gets the line typed in. Whatever is typed after that, also
/// Ctrl+C and Ctrl+Break's letter, must reach no shell.
fn desk(kl: &std::path::Path) -> Result<()> {
    use portable_pty::{CommandBuilder, PtySize, native_pty_system};
    let root = env::temp_dir().join(format!("kl-desk-{}", std::process::id()));
    fs::create_dir(&root)?;
    let pair = native_pty_system().openpty(PtySize { rows: 30, cols: 120, ..Default::default() })?;
    let mut c = CommandBuilder::new("cmd.exe");
    c.cwd(&root);
    let mut child = pair.slave.spawn_command(c)?;
    let (mut out, mut into) = (pair.master.try_clone_reader()?, pair.master.take_writer()?);
    let shown = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let copy = shown.clone();
    thread::spawn(move || {
        let mut b = [0; 4096];
        while let Ok(n @ 1..) = out.read(&mut b) {
            copy.lock().unwrap().push_str(&String::from_utf8_lossy(&b[..n]));
        }
    });
    into.write_all(b"\x1b[1;1R")?;
    write!(into, "\"{}\" orca-desk & exit\r", kl.display())?;
    let up = (0..100).any(|_| { thread::sleep(Duration::from_millis(50)); shown.lock().unwrap().contains("Typing here does nothing") });
    // Shows that the check can fail: the same words do reach a shell that nobody holds.
    let test = |into: &mut dyn Write| -> Result<bool> {
        for words in ["\x03", "echo x>typed.txt\r", "\x03\x03", "echo x>typed.txt & rem \u{202e}\r\n"] {
            into.write_all(words.as_bytes())?;
            thread::sleep(Duration::from_millis(250));
        }
        Ok(root.join("typed.txt").exists())
    };
    let typed = test(&mut into)?;
    let (alive, said) = (child.try_wait()?.is_none(), shown.lock().unwrap().clone());
    let _ = child.kill();
    let _ = child.wait();
    drop(into);
    let open = native_pty_system().openpty(PtySize::default())?;
    let mut c = CommandBuilder::new("cmd.exe");
    c.cwd(&root);
    let mut bare = open.slave.spawn_command(c)?;
    let mut into = open.master.take_writer()?;
    let mut drain = open.master.try_clone_reader()?;
    thread::spawn(move || { let mut b = [0; 4096]; while let Ok(1..) = drain.read(&mut b) {} });
    into.write_all(b"\x1b[1;1R")?;
    let shell = test(&mut into)?;
    let _ = bare.kill();
    let _ = bare.wait();
    drop(into);
    let _ = fs::remove_dir_all(&root);
    ensure!(up && !typed && alive, "up {up}, typed {typed}, alive {alive}: {said}");
    ensure!(shell, "the check itself proves nothing");
    println!("PASS Kinlink's terminal in Orca holds, and no shell gets what is typed there");
    Ok(())
}
fn main() -> Result<()> {
    if env::args().nth(1).as_deref() == Some("--desk") {
        return desk(&env::current_exe()?.with_file_name("kl.exe"));
    }
    if env::args().nth(1).as_deref() == Some("--kinlink-mcp") {
        return workers::serve();
    }
    // For desktop/claude-gate.mjs, which starts the real Claude exactly as a worker does.
    if env::args().nth(1).as_deref() == Some("--claude-args") {
        emit(json!(workers::claude_args(&env::args().nth(2).unwrap_or_default())));
        return Ok(());
    }
    let exe = env::current_exe()?;
    let name = exe.file_stem().unwrap().to_str().unwrap();
    match name {
        "kinlink-worker-test" => {
            let result = run();
            workers::shutdown();
            return result;
        }
        "codex-acp" | "claude-agent-acp" => acp(name),
        "claude" => claude(),
        "codex" => codex(),
        "opencode" | "agy" | "hermes" | "dsh" | "gemini" => own_acp(name),
        "aider" => {
            let mut line = String::new();
            stdin().read_line(&mut line)?;
            ensure!(line.trim() == "echo");
            println!("echo-ok");
            thread::sleep(Duration::from_secs(30))
        }
        _ => bail!("fixture only"),
    }
    Ok(())
}
