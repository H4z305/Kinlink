use super::*;
use protocol::{read, send};
use std::net::{TcpListener, TcpStream};
pub fn serve() -> Result<()> {
    let mut args = std::env::args().skip(2);
    let port = args.next().context("port")?.parse::<u16>()?;
    let token = args.next().context("token")?;
    let mut conn = TcpStream::connect(("127.0.0.1", port))?;
    send(&mut conn, json!(token))?;
    let mut tx = conn.try_clone()?;
    thread::spawn(move || std::io::copy(&mut std::io::stdin(), &mut tx));
    std::io::copy(&mut conn, &mut std::io::stdout())?;
    Ok(())
}
pub(super) fn listen(s: Session) -> Result<String> {
    let socket = TcpListener::bind(("127.0.0.1", 0))?;
    socket.set_nonblocking(true)?;
    let token = nonce()?;
    let config = json!({"mcpServers":{"kinlink":{"command":std::env::current_exe()?,"args":["--kinlink-mcp",socket.local_addr()?.port().to_string(),token]}}});
    thread::spawn(move || {
        while !s.stopped() {
            if let Ok((mut conn, _)) = socket.accept() {
                let _ = handle(&s, &mut conn, &token);
            } else {
                thread::sleep(Duration::from_millis(40))
            }
        }
    });
    Ok(config.to_string())
}
fn handle(s: &Session, w: &mut TcpStream, token: &str) -> Result<()> {
    w.set_nonblocking(false)?;
    w.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut rd = BufReader::new(w.try_clone()?);
    ensure!(read(&mut rd)? == token);
    w.set_read_timeout(Some(Duration::from_secs(180)))?;
    while !s.stopped() {
        let v = read(&mut rd)?;
        let id = &v["id"];
        if id.is_null() {
            continue;
        }
        let p = &v["params"];
        let result = match v["method"].as_str() {
            Some("initialize") => {
                json!({"protocolVersion":p["protocolVersion"],"capabilities":{"tools":{}},"serverInfo":{"name":"kinlink","version":"1"}})
            }
            Some("ping") => json!({}),
            Some("tools/list") => {
                json!({"tools":[{"name":"approve","description":"Ask the owner to approve one tool call","inputSchema":{"type":"object","properties":{"tool_name":{"type":"string"},"input":{"type":"object"}},"required":["tool_name","input"]}}]})
            }
            Some("tools/call") if p["name"] == "approve" => {
                let a = &p["arguments"];
                s.state.lock().unwrap().asked.insert(a["tool_use_id"].as_str().unwrap_or_default().into());
                let decision = if a["input"].is_object()
                    && a["tool_name"].is_string()
                    && a.to_string().len() < 16384
                    && s.ask(json!({"permission":a}))? == "once"
                    && !s.stopped()
                {
                    json!({"behavior":"allow","updatedInput":a["input"]})
                } else {
                    json!({"behavior":"deny","message":"Declined"})
                };
                json!({"content":[{"type":"text","text":decision.to_string()}]})
            }
            _ => {
                send(
                    w,
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported"}}),
                )?;
                continue;
            }
        };
        send(w, json!({"jsonrpc":"2.0","id":id,"result":result}))?
    }
    Ok(())
}
