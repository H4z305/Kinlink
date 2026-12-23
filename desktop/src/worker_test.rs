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
    let opts = json!([path, "gpt-test", "low", root.join("orca.exe")]).to_string();
    ensure!(
        req(&[
            "start",
            &json!({"kind":"Orca"}).to_string(),
            path,
            "peer",
            ""
        ])
        .is_err()
    );
    let hash = kinlink_core::sandbox::sha256("approved step");
    ensure!(workers::dispatch(("changed".into(), hash.clone()), &opts).is_err());
    let id = workers::dispatch(("approved step".into(), hash), &opts)?;
    ensure!(wait(&id, "")?.contains("dispatched") && root.join("args.json").exists());
    println!("PASS Orca stub recorded disposable worktree, model, effort and exact temporary spec");
    Ok(())
}
fn main() -> Result<()> {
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
        "orca" => {
            let args = env::args().skip(1).collect::<Vec<_>>();
            ensure!(
                args[..13]
                    == [
                        "orchestration",
                        "worker-start",
                        "--environment",
                        "local",
                        "--worktree",
                        "new-child",
                        "--agent",
                        "codex",
                        "--model",
                        "gpt-test",
                        "--effort",
                        "low",
                        "--spec-file"
                    ]
                    && fs::read_to_string(&args[13])? == "approved step"
            );
            fs::write("args.json", json!(args).to_string())?;
            emit(json!({"dispatch":"stub"}))
        }
        _ => bail!("fixture only"),
    }
    Ok(())
}
