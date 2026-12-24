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
    update(json!({"sessionUpdate":"tool_call","title":"fixture tool"}));
    emit(
        json!({"jsonrpc":"2.0","id":6,"method":"session/request_permission","params":{"sessionId":"a","toolCall":{"title":"write","rawInput":{"path":"fixture"}},"options":[{"kind":"allow_always","optionId":"bad"},{"kind":"allow_once","optionId":"once"},{"kind":"reject_once","optionId":"deny"}]}}),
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
fn req(a: &[&str]) -> Result<V> {
    workers::request(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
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
                ensure!(root.join("tool").exists())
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
