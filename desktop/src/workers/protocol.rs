use super::*;
pub(super) fn valid(data: &str) -> bool {
    if data.len() > MAX {
        return false;
    }
    let Ok(bytes) = B64.decode(data) else {
        return false;
    };
    let Ok(mut r) = png::Decoder::new(std::io::Cursor::new(bytes)).read_info() else {
        return false;
    };
    let Some(n) = r.output_buffer_size() else {
        return false;
    };
    let i = r.info();
    i.width <= 2048
        && i.height <= 2048
        && n <= 16 * MAX
        && i.animation_control.is_none()
        && r.next_frame(&mut vec![0; n]).is_ok()
        && r.finish().is_ok()
}
pub(super) fn read(rd: &mut dyn BufRead) -> Result<V> {
    let mut buf = vec![];
    rd.take((2 * MAX) as u64).read_until(b'\n', &mut buf)?;
    ensure!(buf.last() == Some(&b'\n'));
    kinlink_core::outside::json(&buf)
}
pub(super) fn send(w: &mut dyn Write, v: V) -> Result<()> {
    writeln!(w, "{v}")?;
    w.flush()?;
    Ok(())
}
fn block(s: &Session, b: &V) {
    match b["type"].as_str().unwrap_or_default() {
        "text" => {
            if let Some(t) = b["text"].as_str() {
                s.emit(json!({"text":t}))
            }
        }
        "image" => {
            let src = if b["source"].is_object() {
                &b["source"]
            } else {
                b
            };
            let png = src["mimeType"] == "image/png" || src["media_type"] == "image/png";
            let shown = src["data"].as_str().filter(|d| png && valid(d)).and_then(|d| kinlink_core::media::rebuilt(d).ok());
            s.emit(match shown {
                Some(url) => json!({"image":url}),
                None => json!({"invalid":true}),
            })
        }
        "resource" | "resource_link" | "document" | "file" => {
            let f = if b["resource"].is_object() {
                &b["resource"]
            } else {
                b
            };
            s.emit(json!({"file":f["name"].as_str().or(f["uri"].as_str()).unwrap_or("Document"),"mime":f["mimeType"].as_str().or(f["source"]["media_type"].as_str()).unwrap_or("file")}))
        }
        "tool_use" => s.emit(json!({"tool":b["name"]})),
        _ => {}
    }
}
fn question(s: &Session, p: &V) -> V {
    let no = json!({"action":"decline"});
    // Restrict fields to a fixed, non-sensitive choice vocabulary. Never display arbitrary form copy.
    if p["mode"] != "form" || p.get("url").is_some() {
        return no;
    }
    let schema = &p["requestedSchema"];
    let a = &schema["properties"]["format"];
    if schema["type"] != "object"
        || schema["properties"].as_object().map(|m| m.len()) != Some(1)
        || a["type"] != "string"
        || a.as_object().is_none_or(|o| {
            o.keys()
                .any(|k| !matches!(k.as_str(), "type" | "enum" | "title"))
        })
    {
        return no;
    }
    let options = match a.get("enum") {
        Some(V::Array(v))
            if !v.is_empty()
                && v.len() <= 12
                && v.iter().all(|x| x.as_str().is_some_and(format_name)) =>
        {
            v.clone()
        }
        None => vec![],
        _ => return no,
    };
    let Ok(value) = s.ask(json!({"question":"format","options":options})) else {
        return no;
    };
    if !format_name(&value) || (!options.is_empty() && !options.iter().any(|x| x == &value)) {
        return no;
    }
    json!({"action":"accept","content":{"format":value}})
}
fn format_name(v: &str) -> bool {
    matches!(
        v.to_ascii_lowercase().as_str(),
        "pdf"
            | "png"
            | "svg"
            | "jpeg"
            | "webp"
            | "csv"
            | "json"
            | "txt"
            | "html"
            | "markdown"
            | "md"
            | "docx"
            | "xlsx"
    )
}
fn permission(s: &Session, p: &V) -> Result<V> {
    let options = p["options"].as_array().context("options")?;
    let find = |kind: &str| {
        options
            .iter()
            .find(|v| v["kind"] == kind)
            .and_then(|v| v["optionId"].as_str())
            .filter(|id| options.iter().filter(|o| o["optionId"] == *id).count() == 1)
    };
    s.state.lock().unwrap().asked.insert(p["toolCall"]["toolCallId"].as_str().unwrap_or("?").into());
    let allow = find("allow_once");
    let yes = allow.is_some()
        && p["toolCall"].is_object()
        && p.to_string().len() < 16384
        && s.ask(json!({"permission":p["toolCall"]}))? == "once";
    Ok(match if yes { allow } else { find("reject_once") } {
        Some(id) => json!({"outcome":{"outcome":"selected","optionId":id}}),
        None => json!({"outcome":{"outcome":"cancelled"}}),
    })
}
pub(super) struct Acp;
impl Driver for Acp {
    fn run(self, r: Run) -> Result<()> {
        let mut c = r.command();
        match r.a.exe.file_stem().and_then(|n| n.to_str()) {
            Some("codex-acp") => { c.env("CODEX_PATH", &r.a.cli); }
            Some("claude-agent-acp") => { c.env("CLAUDE_CODE_EXECUTABLE", &r.a.cli); }
            // OpenCode allows everything unless told otherwise. This is its own way to be told, for one run.
            _ if r.a.id == "opencode" => { c.env("OPENCODE_CONFIG_CONTENT", r#"{"permission":{"*":"ask"}}"#); }
            _ => {}
        }
        let (s, root, img, prompt) = (
            r.s.clone(),
            r.root.clone(),
            r.image.clone(),
            r.prompt.clone(),
        );
        r.pipe(c, move |rd, w| {
            send(
                w,
                call(
                    1,
                    "initialize",
                    json!({
                        "protocolVersion":1,
                        "clientCapabilities":{"elicitation":{"form":{}}}
                    }),
                ),
            )?;
            let mut phase = 1;
            let mut sid = V::Null;
            let mut tools = Tools::default();
            loop {
                let v = read(rd)?;
                ensure!(v["jsonrpc"] == "2.0" && !s.stopped());
                let id = &v["id"];
                if let Some(method) = v["method"].as_str() {
                    let p = &v["params"];
                    let active = phase == 3 && p["sessionId"] == sid;
                    if id.is_null() {
                        if active && method == "session/update" {
                            if tools.unasked(&s, &p["update"]) {
                                s.emit(json!({"unasked":true}));
                                return Err(s.blame("unasked"));
                            }
                            update(&s, &p["update"]);
                        }
                        continue;
                    }
                    let response = match method {
                        "session/request_permission" if active => permission(&s, p)?,
                        "elicitation/create" if active => question(&s, p),
                        _ => {
                            send(
                                w,
                                json!({"jsonrpc":"2.0","id":id,
                                "error":{"code":-32601,"message":"Unsupported"}}),
                            )?;
                            continue;
                        }
                    };
                    ensure!(!s.stopped());
                    send(w, json!({"jsonrpc":"2.0","id":id,"result":response}))?;
                    continue;
                }
                // -32000 is the protocol's own number for "sign in first".
                if v["error"]["code"] == -32000 || v["error"].is_object() && login(&v["error"].to_string()) {
                    return Err(s.blame("signin"));
                }
                let result = &v["result"];
                if id == MODE {
                    ensure!(v.get("error").is_none());
                    ask(w, &sid, &prompt, &img)?;
                    phase = 3;
                    continue;
                }
                ensure!(id == phase && v.get("error").is_none());
                match phase {
                    1 => {
                        ensure!(result["protocolVersion"] == 1);
                        ensure!(
                            img.is_empty()
                                || result["agentCapabilities"]["promptCapabilities"]["image"]
                                    == true
                        );
                        send(
                            w,
                            call(2, "session/new", json!({"cwd":root,"mcpServers":[]})),
                        )?;
                    }
                    2 => {
                        sid = result["sessionId"].clone();
                        ensure!(sid.as_str().is_some_and(|v| !v.is_empty()));
                        match strict(&result["modes"]) {
                            Ok(None) => ask(w, &sid, &prompt, &img)?,
                            Ok(Some(mode)) => {
                                send(w, call(MODE, "session/set_mode", json!({"sessionId":sid,"modeId":mode})))?;
                                continue;
                            }
                            // It is set to work without asking, and has no other way.
                            Err(()) => return Err(s.blame("unasked")),
                        }
                    }
                    _ => {
                        ensure!(result["stopReason"].is_string());
                        return Ok(());
                    }
                }
                phase += 1;
            }
        })
    }
}
const MODE: i32 = 90;
fn ask(w: &mut dyn Write, sid: &V, prompt: &str, img: &str) -> Result<()> {
    let mut parts = vec![json!({"type":"text","text":prompt})];
    if !img.is_empty() {
        parts.push(json!({"type":"image","mimeType":"image/png","data":img}));
    }
    send(w, call(3, "session/prompt", json!({"sessionId":sid,"prompt":parts})))
}
/// Words of a program that isn't signed in.
fn login(said: &str) -> bool {
    let said = said.to_lowercase();
    ["/login", "not logged in", "log in", "sign in", "authentication required", "api key", "unauthorized"].iter().any(|w| said.contains(w))
}
/// An agent may stand in a mode that lets it work without a question. Then it is told to ask, if it knows such a mode.
fn strict(modes: &V) -> Result<Option<String>, ()> {
    let name = |v: &V| v.as_str().unwrap_or_default().to_lowercase().replace(['_', '-', ' '], "");
    let loose = |m: &str| ["yolo", "bypass", "auto", "accept", "dontask", "full", "skip", "never"].iter().any(|w| m.contains(w));
    if !loose(&name(&modes["currentModeId"])) {
        return Ok(None);
    }
    let all = modes["availableModes"].as_array().ok_or(())?;
    let pick = |want: &[&str]| all.iter().find(|m| want.contains(&name(&m["id"]).as_str())).and_then(|m| m["id"].as_str());
    pick(&["default", "ask", "manual"]).map(|m| Some(m.into())).ok_or(())
}
/// What each tool call of an ACP agent is, so that one that changed something without a question is noticed. Reading,
/// searching and thinking are its own affair, and the page says so before the start.
#[derive(Default)]
struct Tools(std::collections::HashMap<String, String>);
impl Tools {
    fn unasked(&mut self, s: &Session, u: &V) -> bool {
        if !matches!(u["sessionUpdate"].as_str(), Some("tool_call" | "tool_call_update")) || self.0.len() > 4096 {
            return self.0.len() > 4096;
        }
        let id = u["toolCallId"].as_str().unwrap_or_default().to_owned();
        if let Some(kind) = u["kind"].as_str() {
            self.0.insert(id.clone(), kind.into());
        }
        let harmless = matches!(self.0.get(&id).map(String::as_str), Some("read" | "search" | "think" | "switch_mode"));
        u["status"] == "completed" && !harmless && !s.state.lock().unwrap().asked.contains(&id)
    }
}
/// Codex through its own app-server. It reads by itself, in a sandbox that can't write, and asks before anything beyond.
pub(super) struct Codex;
impl Driver for Codex {
    fn run(self, r: Run) -> Result<()> {
        let c = r.command();
        let (s, root, img, prompt) = (r.s.clone(), r.root.clone(), r.image.clone(), r.prompt.clone());
        r.pipe(c, move |rd, w| {
            let say = |w: &mut dyn Write, id: i32, method: &str, params: V| send(w, json!({"id":id,"method":method,"params":params}));
            say(w, 1, "initialize", json!({"clientInfo":{"name":"kinlink","version":env!("CARGO_PKG_VERSION")}}))?;
            let mut items = std::collections::HashMap::<String, V>::new();
            let mut streamed = false;
            loop {
                let v = read(rd)?;
                ensure!(!s.stopped());
                let (id, p) = (&v["id"], &v["params"]);
                let Some(method) = v["method"].as_str() else {
                    if v["error"].is_object() {
                        return Err(if login(&v["error"].to_string()) { s.blame("signin") } else { anyhow::anyhow!("refused") });
                    }
                    let result = &v["result"];
                    match id.as_i64() {
                        Some(1) => {
                            send(w, json!({"method":"initialized"}))?;
                            say(w, 2, "account/read", json!({}))?;
                        }
                        Some(2) => {
                            if result["account"].is_null() && result["requiresOpenaiAuth"] != false {
                                return Err(s.blame("signin"));
                            }
                            say(w, 3, "thread/start", json!({"cwd":root,"approvalPolicy":"untrusted","sandbox":"read-only","config":{"web_search":"disabled"}}))?;
                        }
                        Some(3) => {
                            // An organisation may set other rules. Then this isn't what the owner was promised.
                            if result["approvalPolicy"] != "untrusted" || result["sandbox"]["type"] != "readOnly" {
                                return Err(s.blame("unasked"));
                            }
                            let mut input = vec![json!({"type":"text","text":prompt})];
                            if !img.is_empty() {
                                input.push(json!({"type":"image","url":format!("data:image/png;base64,{img}")}));
                            }
                            say(w, 4, "turn/start", json!({"threadId":result["thread"]["id"],"input":input}))?;
                        }
                        Some(4) => {}
                        _ => bail!("unexpected answer"),
                    }
                    continue;
                };
                if !id.is_null() {
                    let item = p["itemId"].as_str().unwrap_or_default().to_owned();
                    let (kind, input) = match method {
                        "item/commandExecution/requestApproval" => ("execute", json!({"command":p["command"],"cwd":p["cwd"],"reason":p["reason"]})),
                        "item/fileChange/requestApproval" => ("edit", json!({"changes":items.get(&item).map(|i| &i["changes"]),"reason":p["reason"]})),
                        _ => {
                            send(w, json!({"id":id,"error":{"code":-32601,"message":"Unsupported"}}))?;
                            continue;
                        }
                    };
                    s.state.lock().unwrap().asked.insert(item);
                    let shown = json!({"permission":{"title":kind,"kind":kind,"rawInput":input}});
                    let yes = shown.to_string().len() < 65536 && s.ask(shown)? == "once";
                    ensure!(!s.stopped());
                    send(w, json!({"id":id,"result":{"decision":if yes { "accept" } else { "decline" }}}))?;
                    continue;
                }
                let item = &p["item"];
                match method {
                    "item/agentMessage/delta" => if let Some(t) = p["delta"].as_str() {
                        streamed = true;
                        s.emit(json!({"text":t}))
                    },
                    "item/started" | "item/completed" => {
                        let key = item["id"].as_str().unwrap_or_default();
                        let asked = s.state.lock().unwrap().asked.contains(key);
                        let kind = item["type"].as_str().unwrap_or_default();
                        // A tool of the owner's own Codex settings, or a change that nobody was asked about.
                        if !asked && (matches!(kind, "mcpToolCall" | "dynamicToolCall") || kind == "fileChange" && method == "item/completed" && item["status"] == "completed") {
                            s.emit(json!({"unasked":true}));
                            return Err(s.blame("unasked"));
                        }
                        match (kind, method) {
                            ("fileChange", "item/started") => { items.insert(key.into(), item.clone()); }
                            ("commandExecution", "item/started") => s.emit(json!({"tool":item["command"]})),
                            ("agentMessage", "item/completed") if !std::mem::take(&mut streamed) => if let Some(t) = item["text"].as_str() { s.emit(json!({"text":t})) },
                            _ => {}
                        }
                    }
                    "turn/completed" => {
                        let turn = &p["turn"];
                        if turn["status"] == "completed" {
                            return Ok(());
                        }
                        return Err(if login(&turn["error"].to_string()) { s.blame("signin") } else { anyhow::anyhow!("turn failed") });
                    }
                    _ => {}
                }
            }
        })
    }
}
fn call(id: i32, method: &str, params: V) -> V {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}
fn update(s: &Session, u: &V) {
    match u["sessionUpdate"].as_str() {
        Some("agent_message_chunk") => block(s, &u["content"]),
        Some("tool_call" | "tool_call_update") => {
            if let Some(title) = u["title"].as_str() {
                s.emit(json!({"tool":title}))
            }
            if let Some(items) = u["content"].as_array() {
                for item in items {
                    block(s, &item["content"])
                }
            }
        }
        _ => {}
    }
}
/// Claude reads no settings of the owner's, of the folder or of a hook, because any of them could let a tool run without
/// the question. "ask" covers every tool, also reading, which Claude would do unasked. The sign-in is not a setting, so
/// it stays. Rules an organisation has installed on this PC still apply, and `unasked` looks after those.
pub fn claude_args(config: &str) -> Vec<String> {
    let rules = json!({
        "permissions":{"defaultMode":"default","disableBypassPermissionsMode":"disable","ask":["*"]},
        "disableAllHooks":true,
    });
    [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool",
        "mcp__kinlink__approve",
        "--strict-mcp-config",
        "--mcp-config",
        config,
        "--max-budget-usd",
        "1",
        "--max-turns",
        "5",
        "--setting-sources",
        "",
        "--settings",
        &rules.to_string(),
        "--tools",
        "Bash,PowerShell,Read,Glob,Grep,Edit,Write,NotebookEdit,WebFetch,WebSearch",
    ]
    .map(String::from)
    .to_vec()
}
/// Holds Claude to its word. It reports how it was started and every tool result, so a run that would not ask is
/// stopped before the first tool, and one that did not ask is stopped right after it, and the owner is told.
fn unasked(s: &Session, v: &V) -> bool {
    match (v["type"].as_str(), v["subtype"].as_str()) {
        (Some("system"), Some("init")) => {
            let others = v["mcp_servers"].as_array().is_some_and(|m| m.iter().any(|m| m["name"] != "kinlink"));
            others || v["permissionMode"].as_str().is_some_and(|m| m != "default")
        }
        (Some("user"), _) => {
            let asked = &s.state.lock().unwrap().asked;
            v["message"]["content"].as_array().is_some_and(|c| {
                c.iter().any(|b| {
                    b["type"] == "tool_result"
                        && b["is_error"] != true
                        && !asked.contains(b["tool_use_id"].as_str().unwrap_or_default())
                        && !asked.contains("")
                })
            })
        }
        _ => false,
    }
}
pub(super) struct Claude;
impl Driver for Claude {
    fn run(self, r: Run) -> Result<()> {
        let config = mcp::listen(r.s.clone())?;
        let mut c = r.command();
        c.args(claude_args(&config));
        let mut content = vec![json!({"type":"text","text":r.prompt})];
        if !r.image.is_empty() {
            content.push(json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":r.image}}))
        }
        let s = r.s.clone();
        r.pipe(c, move |rd, w| {
            send(
                w,
                json!({"type":"user","message":{"role":"user","content":content}}),
            )?;
            let mut partial = false;
            loop {
                let v = read(rd)?;
                if unasked(&s, &v) {
                    s.emit(json!({"unasked":true}));
                    return Err(s.blame("unasked"));
                }
                match v["type"].as_str() {
                    Some("stream_event") => {
                        if let Some(t) = v["event"]["delta"]["text"].as_str() {
                            partial = true;
                            s.emit(json!({"text":t}))
                        }
                    }
                    Some("assistant") => {
                        if let Some(items) = v["message"]["content"].as_array() {
                            for b in items {
                                if !partial || b["type"] != "text" {
                                    block(&s, b)
                                }
                            }
                        }
                        partial = false
                    }
                    Some("result") => {
                        if v["is_error"] == true && login(v["result"].as_str().unwrap_or_default()) {
                            return Err(s.blame("signin"));
                        }
                        ensure!(v["is_error"] != true && v["subtype"] == "success");
                        return Ok(());
                    }
                    _ => {}
                }
            }
        })
    }
}
