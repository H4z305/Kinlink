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
        c.env(
            if r.a.exe.file_stem().unwrap() == "codex-acp" {
                "CODEX_PATH"
            } else {
                "CLAUDE_CODE_EXECUTABLE"
            },
            &r.a.cli,
        );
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
            loop {
                let v = read(rd)?;
                ensure!(v["jsonrpc"] == "2.0" && !s.stopped());
                let id = &v["id"];
                if let Some(method) = v["method"].as_str() {
                    let p = &v["params"];
                    let active = phase == 3 && p["sessionId"] == sid;
                    if id.is_null() {
                        if active && method == "session/update" {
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
                ensure!(id == phase && v.get("error").is_none());
                let result = &v["result"];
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
                        let mut parts = vec![json!({"type":"text","text":prompt})];
                        if !img.is_empty() {
                            parts.push(json!({"type":"image","mimeType":"image/png","data":img}));
                        }
                        send(
                            w,
                            call(3, "session/prompt", json!({"sessionId":sid,"prompt":parts})),
                        )?;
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
                    bail!("a tool would run unasked");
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
                        ensure!(v["is_error"] != true && v["subtype"] == "success");
                        return Ok(());
                    }
                    _ => {}
                }
            }
        })
    }
}
