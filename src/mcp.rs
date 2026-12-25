use super::*;
mod circle;
use std::io::{BufRead, Read};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Inbox {
    results: Vec<(Draft, Value)>,
    queue: HashMap<String, Draft>,
    rates: HashMap<String, Vec<Instant>>,
}
struct Draft {
    caller: String,
    peer: String,
    epoch: String,
    body: Value,
    created: Instant,
}
impl Inbox {
    pub(crate) fn expire(&mut self) {
        self.results
            .retain(|(d, _)| d.created.elapsed() < Duration::from_secs(600));
        self.queue
            .retain(|_, d| d.created.elapsed() < Duration::from_secs(600));
    }
    fn hold(&mut self, caller: &str, peer: String, epoch: String, body: Value) -> Result<Value> {
        let times = self
            .rates
            .entry(if caller == "owner" {
                "owner".into()
            } else {
                "agents".into()
            })
            .or_default();
        times.retain(|t| t.elapsed() < Duration::from_secs(60));
        ensure!(times.len() < 6, "rate limited");
        times.push(Instant::now());
        let id = hex::encode(random());
        self.queue.insert(
            id.clone(),
            Draft {
                caller: caller.into(),
                peer,
                epoch,
                body,
                created: Instant::now(),
            },
        );
        Ok(json!({"held":id}))
    }
    pub(super) fn approval_ids(&self) -> impl Iterator<Item=&String> {
        self.queue.keys()
    }
    pub fn preview(&mut self) -> Value {
        self.expire();
        let mut previews = Vec::new();
        for (id, d) in &self.queue {
            previews.push(json!({
                "id":id,"caller":d.caller,"destination":d.peer,
                "body":d.body,"utf8_hex":hex::encode(d.body.to_string())
            }));
        }
        json!(previews)
    }
    pub fn discard(&mut self, id: &str) -> Result<Value> {
        ensure!(self.queue.remove(id).is_some(), "unknown draft");
        Ok(json!({"discarded":true}))
    }
}
pub(crate) async fn release(ep: &Endpoint, s: &Shared, id: &str) -> Result<Value> {
    let circle = {
        let mut st = s.lock().unwrap();
        st.inbox.expire();
        if st
            .inbox
            .queue
            .get(id)
            .is_some_and(|d| d.body["kind"] == "circle")
        {
            st.inbox.queue.remove(id)
        } else {
            None
        }
    };
    if let Some(d) = circle {
        return circle::send(ep, s, d).await;
    }
    let (args, draft) = {
        let mut st = s.lock().unwrap();
        st.inbox.expire();
        let d = st.inbox.queue.get(id).ok_or(anyhow!("unknown draft"))?;
        ensure!(
            st.peers
                .get(&d.peer)
                .is_some_and(|p| !p.revoked && p.epoch == d.epoch),
            "expired pairing"
        );
        let mut args = vec![];
        match d.body["kind"].as_str() {
            Some("ping") => args.extend(["ping".into(), d.peer.clone()]),
            Some("shelf_query") => args.extend([
                "query".into(),
                d.peer.clone(),
                d.body["query"].as_str().unwrap().into(),
            ]),
            _ => bail!("message delivery unavailable"),
        }
        let draft = st.inbox.queue.remove(id).unwrap();
        (args, draft)
    };
    let result = wire::dial(ep, s, &args).await?;
    if args[0] == "query" {
        let mut st = s.lock().unwrap();
        let peer = &st.peers[&draft.peer];
        let mut safe = agent_items(&result);
        for h in safe["items"].as_array_mut().unwrap() {
            h["peer"] = json!(peer.alias);
            h["trust"] = json!(peer.trust);
        }
        st.inbox.results.push((draft, safe));
    }
    Ok(result)
}

#[test]
fn s6_projection() {
    let r = agent_items(
        &json!({"items":[{"id":"ok","description":"private","score":99,"peer":"alice","trust":"friend"}]}),
    );
    assert_eq!(r, json!({"items":[{"rank":1,"peer":"alice","trust":"friend"}]}));
}
/// What an AI tool learns of a friend's answer: whose it is, how trusted, and its place in the list the owner sees.
/// The alias is the owner's own word. An item's ID and description are the friend's, and stay in the window.
pub(crate) fn agent_items(result: &Value) -> Value {
    let items: Vec<_> = result["items"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, h)| json!({"peer":h["peer"],"trust":h["trust"],"rank":i+1}))
        .collect();
    json!({"items":items})
}
fn tools(targets: &[String]) -> Value {
    let target = if targets.is_empty() {
        json!({"type":"string","not":{}})
    } else {
        json!({"type":"string","enum":targets})
    };
    let mut shelves = vec!["own".to_string()];
    shelves.extend_from_slice(targets);
    let mut list = vec![];
    for (name, description, props) in [
        (
            "circle_ask",
            "Search paired shelves. Repeat after owner release to collect held results. Results are numbered as in the owner's window, which also shows their text.",
            json!({"query":{"type":"string","maxLength":512}}),
        ),
        ("status", "Local daemon counts", json!({})),
        ("pending", "Count held requests", json!({})),
        ("quota", "Read local usage and routing advice", json!({})),
        (
            "shelf_search",
            "Search own shelf or stage a peer search for owner review. Repeat after approval for results. A friend's results are numbered as in the owner's window, which also shows their text.",
            json!({"target":{"type":"string","enum":shelves},"query":{"type":"string","maxLength":512}}),
        ),
        (
            "ping",
            "Stage a connectivity probe",
            json!({"target":target,"kind":{"type":"string","enum":["ping"]}}),
        ),
        (
            "propose",
            "Hold a proposal for local preview",
            json!({"target":target,"text":{"type":"string","maxLength":4096}}),
        ),
        (
            "ask_peer",
            "Hold a question for local preview",
            json!({"target":target,"text":{"type":"string","maxLength":4096}}),
        ),
    ] {
        let required = props.as_object().unwrap().keys().collect::<Vec<_>>();
        list.push(json!({"name":format!("kinlink_{name}"),"description":description,"inputSchema":{"type":"object","properties":props,"required":required,"additionalProperties":false}}));
    }
    json!({"tools":list})
}
/// Who may ask: the AIs Kinlink can be a tool of, by the names in `ais.rs`.
pub(crate) const CALLERS: [&str; 11] =
    ["claude", "codex", "gemini", "antigravity", "copilot", "opencode", "hermes", "cursor", "lmstudio", "claude-app", "cursor-app"];
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    name: String,
    #[serde(default = "empty")]
    arguments: Value,
    #[serde(rename = "_meta", default)]
    _meta: Option<Value>,
}
fn empty() -> Value {
    json!({})
}
impl State {
    pub(crate) fn mcp(&mut self, caller: &str, input: &str) -> Result<Value> {
        ensure!(
            caller == "orca" || CALLERS.contains(&caller),
            "invalid client"
        );
        let mut targets = self
            .peers
            .iter()
            .filter(|(_, p)| p.real())
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        targets.sort();
        if input == "list" {
            return Ok(tools(&targets));
        }
        let Call {
            name, arguments: a, ..
        } = outside::text(input)?;
        let schema = tools(&targets)["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .ok_or(anyhow!("invalid tool"))?["inputSchema"]["properties"]
            .clone();
        let fields = a.as_object().ok_or(anyhow!("expected object"))?;
        ensure!(
            fields.len() == schema.as_object().unwrap().len(),
            "invalid fields"
        );
        for (key, value) in fields {
            let spec = &schema[key];
            let text = value.as_str().ok_or(anyhow!("invalid field"))?;
            ensure!(
                !spec.is_null()
                    && spec.get("not").is_none()
                    && spec["enum"].as_array().is_none_or(|e| e.contains(value))
                    && spec["maxLength"]
                        .as_u64()
                        .is_none_or(|n| text.len() <= n as usize),
                "invalid field"
            );
        }
        self.inbox.expire();
        let peer = a["target"].as_str().unwrap_or_default();
        let body = match name.as_str() {
            "kinlink_circle_ask" => return self.circle(caller, a["query"].as_str().unwrap()),
            "kinlink_status" => return Ok(json!({"paired":targets.len(),"running":true})),
            "kinlink_pending" => return Ok(json!({"count":self.inbox.queue.len()})),
            "kinlink_quota" => return quota::report(&self.home, &[]),
            "kinlink_shelf_search" if peer == "own" => {
                return Ok(
                    json!({"items":self.shelf.search("own",Trust::Trusted,a["query"].as_str().unwrap())?}),
                );
            }
            "kinlink_shelf_search" => json!({"kind":"shelf_query","query":a["query"]}),
            "kinlink_ping" => json!({"kind":"ping"}),
            "kinlink_propose" | "kinlink_ask_peer" => {
                ensure!(a["text"] != "", "empty text");
                json!({"kind":&name[8..],"text":a["text"]})
            }
            _ => bail!("invalid tool"),
        };
        if let Some(i) = self.inbox.results.iter().position(|(d, _)| {
            d.caller == caller
                && d.peer == peer
                && d.epoch == self.peers[peer].epoch
                && d.body == body
        }) {
            return Ok(self.inbox.results.swap_remove(i).1);
        }
        self.inbox
            .hold(caller, peer.into(), self.peers[peer].epoch.clone(), body)
    }
}

pub async fn serve(home: &Path, caller: &str) -> Result<()> {
    let mut stdin = std::io::stdin().lock();
    let mut ready = false;
    loop {
        let mut line = Vec::new();
        if stdin.by_ref().take(65536).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        ensure!(line.ends_with(b"\n"), "oversize frame");
        let parsed = outside::json::<Value>(&line);
        let req = parsed.as_ref().ok();
        let id = req
            .and_then(|v| v.get("id"))
            .cloned()
            .unwrap_or(Value::Null);
        let response = match parsed {
            Err(_) => Err(-32700),
            Ok(r)
                if r["jsonrpc"] != "2.0"
                    || !r["method"].is_string()
                    || r.as_object()
                        .unwrap()
                        .keys()
                        .any(|k| !matches!(k.as_str(), "jsonrpc" | "id" | "method" | "params")) =>
            {
                Err(-32600)
            }
            Ok(r) if r.get("id").is_none() => continue,
            Ok(_) if !id.is_string() && !id.is_i64() => Err(-32600),
            Ok(r) => match r["method"].as_str().unwrap() {
                "initialize" if !ready => {
                    ready = true;
                    let version = r["params"]["protocolVersion"]
                        .as_str()
                        .filter(|v| matches!(*v, "2024-11-05" | "2025-03-26" | "2025-06-18"))
                        .unwrap_or("2025-11-25");
                    Ok(
                        json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"kinlink","version":env!("CARGO_PKG_VERSION")}}),
                    )
                }
                "ping" => Ok(empty()),
                "tools/list" | "tools/call" if ready => {
                    let list = r["method"] == "tools/list";
                    let input = if list {
                        "list".into()
                    } else {
                        r["params"].to_string()
                    };
                    match ipc::call(home, vec!["mcp-request".into(), caller.into(), input]).await {
                        Ok(v) if list => Ok(v),
                        Ok(v) => Ok(json!({"content":[{"type":"text","text":v.to_string()}]})),
                        Err(e) if e.to_string() == "rate limited" => Err(-32001),
                        Err(_) => Err(-32602),
                    }
                }
                _ => Err(-32601),
            },
        };
        let out = match response {
            Ok(v) => json!({"jsonrpc":"2.0","id":id,"result":v}),
            Err(code) => {
                json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":if code == -32001{"rate limited"}else{"request rejected"}}})
            }
        };
        println!("{out}");
    }
}
