use super::*;
use iroh::{EndpointAddr, RelayMode, Watcher, endpoint::{ConnectOptions, presets}};
use reason::Goodbye;
use std::{collections::HashSet, net::SocketAddr, time::Duration};
use tokio::time::timeout;
pub(crate) mod redteam;
const ALPN: &[u8] = b"kinlink/1";
/// The same frames, from 0.7.1 on. Both ends learn from the handshake alone that the other knows the newer requests and
/// the numbers in `reason.rs`. An older friend offers only the first name, and nothing changes for them.
const NEWER: &[u8] = b"kinlink/1.1";
/// The same again, from 0.8.0 on: an answer about standing may say what the friend works with. Nobody older is sent that.
const LATEST: &[u8] = b"kinlink/1.2";
/// From 0.9.0 on, and for one thing only: the holder of an open invite brings the response and takes the receipt. See
/// `knock.rs`. Nothing else is spoken on such a connection.
pub(crate) const PAIR: &[u8] = b"kinlink-pair/1";
/// How far apart the clocks of two paired PCs may be. Windows sets a home PC's clock about once a week, and some never.
/// The time in a message only ends its life: the pinned keys of the connection say who sent it, and `State::heard`
/// remembers its ID for as long as it could still pass.
pub(crate) const SKEW: u64 = 300;
const MAX: usize = 65536;
/// The one failure with a cause the owner can fix, so it is not left to look like a timeout.
pub(crate) const UNREACHABLE: &str =
    "you and this friend connect in different ways; open Settings, Connection and make the same choice";
pub(crate) fn mode(config: &Config, n0: bool) -> Result<RelayMode> {
    Ok(match config.relay.as_str() {
        "disabled" | "lan" => RelayMode::Disabled,
        // Debug builds point this choice at local relays, so no test ever reaches n0's.
        #[cfg(debug_assertions)]
        "n0" if n0 && std::env::var_os("KINLINK_TEST_PUBLIC_RELAYS").is_some() => {
            let list = std::env::var("KINLINK_TEST_PUBLIC_RELAYS")?;
            RelayMode::custom(list.split(',').map(|u| Ok(u.parse()?)).collect::<Result<Vec<iroh::RelayUrl>>>()?)
        }
        "n0" if n0 => RelayMode::Default,
        s => {
            let url = s
                .strip_prefix("self_hosted(")
                .and_then(|x| x.strip_suffix(')'))
                .ok_or(anyhow!("invalid relay or missing --allow-n0"))?;
            ensure!(url.starts_with("https://") || url.starts_with("http://"));
            RelayMode::custom([url.parse()?])
        }
    })
}
pub async fn bind(config: &Config, key: SecretKey, n0: bool) -> Result<Endpoint> {
    let relay = mode(config, n0)?;
    let mut b = Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(vec![LATEST.to_vec(), NEWER.to_vec(), ALPN.to_vec(), PAIR.to_vec()])
        .clear_ip_transports()
        .clear_address_lookup()
        .max_tls_tickets(0);
    // Relay choices use no direct path, so friends never see each other's IP address. The others have no relay.
    if matches!(relay, RelayMode::Disabled) {
        let ip = if config.relay == "lan" { reach::lan_bind() } else { std::net::Ipv4Addr::LOCALHOST };
        b = b.bind_addr(SocketAddr::from((ip, config.port)))?;
    }
    Ok(b.relay_mode(relay).bind().await?)
}
/// Dials the practice friend on this PC. It names no protocol, so nothing can connect to it.
pub(crate) async fn loopback(key: SecretKey) -> Result<Endpoint> {
    Ok(Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .clear_ip_transports()
        .clear_address_lookup()
        .max_tls_tickets(0)
        .bind_addr(SocketAddr::from(([127, 0, 0, 1], 0)))?
        .relay_mode(RelayMode::Disabled)
        .bind()
        .await?)
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Envelope {
    v: u8,
    from: String,
    to: String,
    issued_at: u64,
    expires_at: u64,
    task_id: String,
    message: Message,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Message {
    message_id: String,
    body: Body,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Body {
    Project { packet: Box<project::Packet> },
    ProjectReply { packet: Box<project::Packet> },
    Majlis {
        event: Box<majlis::Event>,
    },
    Queued {},
    Notice {
        reply: Reply,
    },
    Received {},
    /// From 0.7.1: whether the friend has set the asker to Trusted. Asked with nothing in it.
    Standing {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trusted: Option<bool>,
        /// From 0.8.0, and only when the friend chose to tell: the kinds of agents they run in Orca.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        works: Option<Vec<String>>,
    },
    /// From 0.7.1: "please trust me". It only puts a question before the friend.
    AskTrust {},
    Hop {},
    HopAccepted {},
    Ping {},
    Pong {
        relay: bool,
    },
    Capabilities {
        status: Option<settings::Presence>,
        back: Option<String>,
        relay: Option<bool>,
    },
    ShelfQuery {
        query: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ranked: bool,
    },
    ShelfResults {
        items: Vec<shelf::Hit>,
    },
    Fetch {
        id: String,
    },
    Artifact {
        item: shelf::Item,
    },
    /// One verified slice of a published image or PDF (see media.rs). `id` is a shelf item, or `@<sha256>`
    /// for a picture shared inside a live majlis.
    MediaChunk {
        id: String,
        index: u32,
    },
    Chunk {
        index: u32,
        total: u32,
        data: String,
    },
    /// Text transcribed on the owner's PC from their own voice note, released after owner approval.
    Say {
        text: String,
    },
    Feedback {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shot: Option<String>,
    },
    RedTeam {
        request: String,
        sig: String,
    },
    RedTeamAccepted {},
    RedTeamPoll {
        nonce: String,
    },
    RedTeamStop {
        nonce: String,
    },
    RedTeamReport {
        nonce: String,
        state: String,
        results: Vec<redteam::Row>,
    },
}
impl Envelope {
    fn new(from: &str, to: &str, task_id: String, body: Body) -> Self {
        let t = now();
        Self {
            v: 1,
            from: from.into(),
            to: to.into(),
            issued_at: t,
            expires_at: t + 60,
            task_id,
            message: Message {
                message_id: hex::encode(random()),
                body,
            },
        }
    }
    fn validate(&self, remote: &str, local: &str) -> Result<()> {
        let t = now();
        ensure!(
            self.v == 1
                && self.from == remote
                && self.to == local
                && self.expires_at > self.issued_at
                && self.expires_at - self.issued_at <= 300,
            "bad envelope"
        );
        for id in [&self.task_id, &self.message.message_id] {
            ensure!(id.len() == 64 && hex::decode(id).is_ok(), "bad id")
        }
        ensure!(self.issued_at <= t + SKEW && self.expires_at.saturating_add(SKEW) > t, Reason::ClockOff);
        Ok(())
    }
    fn limit_results(&mut self, store: &storage::Store, id: &str, query: &str) -> Result<()> {
        if let Body::ShelfResults { items } = &mut self.message.body {
            store.truncation(id, shelf::rank(items, query)?)?;
        }
        Ok(())
    }
    fn frame(&self) -> Result<Vec<u8>> {
        let body = serde_json::to_vec(self)?;
        ensure!(body.len() <= MAX);
        Ok([&(body.len() as u32).to_be_bytes()[..], &body].concat())
    }
    fn parse(data: &[u8]) -> Result<Self> {
        ensure!(
            data.len() >= 4
                && data.len() <= MAX + 4
                && u32::from_be_bytes(data[..4].try_into()?) as usize == data.len() - 4,
            "bad frame"
        );
        let q: Self = outside::json(&data[4..])?;
        match &q.message.body {
            Body::ShelfQuery { query, .. } => ensure!(query.len() <= 512, "field limit"),
            Body::Feedback { text, shot } => ensure!(
                text.len() <= feedback::TEXT * 4
                    && shot.as_ref().is_none_or(|s| s.len() <= feedback::SHOT),
                "field limit"
            ),
            Body::MediaChunk { id, .. } => ensure!(id.len() <= 65, "field limit"),
            Body::Chunk { data, .. } => ensure!(data.len() <= 56000, "field limit"),
            Body::Say { text } => ensure!(text.len() <= voice::MAX_TEXT * 4, "field limit"),
            Body::RedTeam { request, sig } => {
                ensure!(request.len() <= 1024 && sig.len() == 128, "field limit")
            }
            Body::RedTeamPoll { nonce } | Body::RedTeamStop { nonce } => {
                ensure!(nonce.len() == 64, "field limit")
            }
            Body::RedTeamReport { results, .. } => ensure!(results.len() <= 8, "field limit"),
            _ => {}
        }
        Ok(q)
    }
}
/// For tests of hostile input: whether a frame would be taken apart at all.
#[cfg(test)]
pub(super) fn readable(frame: &[u8]) -> bool {
    Envelope::parse(frame).is_ok()
}
fn check_id(seen: &mut HashSet<String>, q: &Envelope) -> Result<()> {
    ensure!(
        seen.len() < 4096 && seen.insert(q.message.message_id.clone()),
        "duplicate or limit"
    );
    Ok(())
}
impl State {
    pub(super) fn charge(&mut self, key: String, limit: u32) -> bool {
        let minute = now() / 60;
        self.rates.retain(|_, r| r.0 == minute);
        if self.rates.len() >= 4096 && !self.rates.contains_key(&key) {
            return false;
        }
        let rate = self.rates.entry(key).or_insert((minute, 0));
        if rate.1 >= limit {
            return false;
        }
        rate.1 += 1;
        true
    }
    /// Address for dialing a paired peer: the relay URLs, its local network addresses, or its loopback port.
    /// On the public relays every one is listed, because the friend listens on whichever is nearest to them.
    pub(crate) fn addr_of(&self, id: &str) -> Result<EndpointAddr> {
        let peer = &self.peers[id];
        self.address(id, peer.via.as_ref(), peer.port, peer.practice)
    }
    /// The same for someone who isn't a friend yet: the inviter named by a code.
    pub(crate) fn address(&self, id: &str, via: Option<&reach::Via>, port: u16, practice: bool) -> Result<EndpointAddr> {
        let mut addr = EndpointAddr::new(id.parse()?);
        let relay = mode(&self.config, true)?;
        if self.config.relay == "lan" && !practice {
            if let Some(reach::Via::Lan(ips)) = via {
                for ip in ips {
                    addr = addr.with_ip_addr(SocketAddr::from((*ip, port)))
                }
            }
            ensure!(addr.ip_addrs().next().is_some(), Reason::DifferentConnection);
        } else if practice || matches!(relay, RelayMode::Disabled) {
            addr = addr.with_ip_addr(SocketAddr::from(([127, 0, 0, 1], port)))
        } else {
            for url in relay.relay_map().urls::<Vec<_>>() {
                addr = addr.with_relay_url(url)
            }
        }
        Ok(addr)
    }
    pub(super) fn denial(&mut self, id: &str, kind: &str, data: &[u8], reason: &str) -> Result<()> {
        self.rt.denied(id);
        // Identities cost nothing to make. Strangers share one counter and one small part of the history, so they can
        // neither fill the table that friends are counted in nor push anyone's records out.
        let known = self.peers.contains_key(id);
        let who = if known { id } else { "strangers" };
        if self.charge(format!("audit:{who}"), if known { 6 } else { 120 }) {
            self.store.security(
                who,
                "in denied",
                json!({
                    "peer":id, "kind":kind, "length":data.len(),
                    "hash":blake3::hash(data).to_hex().as_str(), "reason":reason
                }),
            )?;
        }
        Ok(())
    }
    fn register(&mut self, c: &Connection) -> Result<()> {
        let id = c.remote_id().to_string();
        self.links.retain(|_, conn| conn.close_reason().is_none());
        self.completed.retain(|key| self.links.contains_key(key));
        if self.store.paused(&id)? {
            c.close(0u32.into(), b"unusual volume; paused");
            self.denial(&id, "connection", &[], "unusual volume; paused")?;
            return Err(anyhow!(Reason::Paused).context("unusual volume; paused"));
        }
        // A friend may know that this PC is busy with them. A stranger learns nothing, and 0 is all they ever get.
        let friend = self.peers.get(&id).is_some_and(|p| !p.revoked);
        let busy = if friend { Reason::Unknown.to_friend() } else { 0 };
        if self
            .links
            .values()
            .filter(|old| old.remote_id() == c.remote_id())
            .count()
            >= 4
            || self.peers.get(&id).is_none_or(|p| p.revoked)
            || self.links.len() >= 128
        {
            c.close(busy.into(), b"");
            #[cfg(test)]
            eprintln!("connection refused: peer slots={}, total={}, paired={}",
                self.links.values().filter(|old| old.remote_id() == c.remote_id()).count(),
                self.links.len(), self.peers.get(&id).is_some_and(|p| !p.revoked));
            self.denial(&id, "connection", id.as_bytes(), "unpaired or excess")?;
            bail!("drop")
        }
        // As many as requests: Kinlink opens one for each. Opening and closing them costs this PC work as well.
        if c.side().is_server() && !self.charge(format!("connect:{id}"), 120) {
            c.close(busy.into(), b"");
            self.denial(&id, "connection", &[], "too many connections")?;
            bail!("too many connections")
        }
        self.links.insert(c.stable_id(), c.clone());
        Ok(())
    }
    fn answer(
        &mut self,
        c: &Connection,
        q: &Envelope,
        seen: &mut HashSet<String>,
    ) -> Result<Envelope> {
        let id = c.remote_id().to_string();
        ensure!(self.links.contains_key(&c.stable_id()));
        if self.store.paused(&id)? {
            c.close(0u32.into(), b"unusual volume; paused");
            self.denial(&id, "connection", &[], "unusual volume; paused")?;
            return Err(anyhow!(Reason::Paused).context("unusual volume; paused"));
        }
        self.compare_clock(&id, q.issued_at);
        q.validate(&id, &self.id)?;
        if matches!(q.message.body, Body::Ping {}) {
            ensure!(self.charge(format!("ping:{id}"), 6), "ping limit");
        }
        check_id(seen, q)?;
        let t = now();
        self.heard.retain(|_, until| *until > t);
        ensure!(self.heard.insert(q.message.message_id.clone(), q.expires_at.saturating_add(SKEW)).is_none(), "duplicate");
        let rate = self.rates.entry(id.clone()).or_default();
        let minute = now() / 60;
        if rate.0 != minute {
            *rate = (minute, 0)
        }
        ensure!(rate.1 < 120, "rate limit");
        rate.1 += 1;
        let relay = !matches!(self.config.relay.as_str(), "disabled" | "lan");
        let body = match q.message.body {
            Body::Project {ref packet} => Body::ProjectReply {packet: Box::new(project::receive(self,&id,packet)?)},
            Body::Majlis { ref event } => {
                majlis::receive(self, &id, event)?;
                Body::Received {}
            }
            Body::Standing { trusted: None, works: None } => Body::Standing { trusted: Some(self.peers[&id].trust == Trust::Trusted), works: self.told(&id, latest(c)) },
            Body::AskTrust {} => {
                self.trust_asked(&id)?;
                Body::Received {}
            }
            Body::Hop {} => Body::HopAccepted {},
            Body::Ping {} => Body::Pong { relay },
            Body::Capabilities {
                relay: None,
                status: None,
                back: None,
            } => Body::Capabilities {
                relay: Some(relay),
                status: Some(self.availability().0),
                back: Some(self.availability().1),
            },
            Body::Notice { ref reply } => {
                let text = reply.render(&self.peers[&id].alias)?;
                self.store.traffic(&id, "availability reply", &text)?;
                self.phone.replies.insert(id.clone(), text);
                Body::Received {}
            }
            Body::ShelfQuery { ref query, ranked } => {
                let mut items = self.shelf.search(&id, self.peers[&id].trust, query)?;
                // Keep ordinary replies readable by the original strict v0 decoder.
                if !ranked {
                    for hit in &mut items {
                        hit.score = None
                    }
                }
                let dropped = shelf::limit_hits(&mut items)?;
                self.store.truncation(&id, dropped)?;
                Body::ShelfResults { items }
            }
            Body::Fetch { id: ref key } => Body::Artifact {
                item: self.shelf.fetch(key, self.peers[&id].trust)?.clone(),
            },
            Body::MediaChunk { id: ref key, index } => {
                ensure!(self.charge(format!("chunk:{id}"), 110), "chunk limit");
                let (total, data) = self.serve_chunk(&id, key, index)?;
                Body::Chunk { index, total, data }
            }
            Body::Say { ref text } => {
                self.receive_say(&id, text)?;
                Body::Received {}
            }
            Body::Feedback { ref text, ref shot } => {
                self.receive_feedback(&id, text, shot.as_deref())?;
                Body::Received {}
            }
            Body::RedTeam { .. } | Body::RedTeamPoll { .. } | Body::RedTeamStop { .. } => {
                self.redteam_wire(&id, &q.message.body)?
            }
            _ => bail!("unsupported"),
        };
        let a = Envelope::new(&self.id, &id, q.task_id.clone(), body);
        match &q.message.body {
            Body::Project { .. } | Body::Majlis { .. } | Body::Standing { .. } => (),
            // Pictures stay out of the audit log; only the size is recorded.
            Body::Feedback { text, shot } => self.store.traffic(
                &id,
                "in allowed",
                json!({"kind":"feedback","bytes":text.len()+shot.as_ref().map_or(0,String::len)}),
            )?,
            Body::Say { text } => self.store.traffic(&id, "in allowed", json!({"kind":"say","bytes":text.len()}))?,
            _ => self.store.traffic(&id, "in allowed", q)?,
        }

        match &q.message.body {
            Body::Ping {} => self.observe(&id, social::Event::Ping),
            Body::Fetch {id: key} => self.observe(&id, social::Event::Ask(key)),
            _ => self.observe(&id, social::Event::Seen),
        }
        Ok(a)
    }
}
pub async fn serve(c: Connection, s: Shared, from: Option<SocketAddr>) -> Result<()> {
    // Said with the closing. Only a paired friend whose program understands it hears anything but 0.
    let mut bye = 0;
    let result = async {
        {
            let mut st = s.lock().unwrap();
            let id = c.remote_id().to_string();
            // The practice friend is only ever dialed.
            if st.peers.get(&id).is_some_and(|p| p.practice) {
                c.close(0u32.into(), b"");
                bail!("practice friend")
            }
            st.register(&c)?;
            st.met(&id, from)?;
            st.reached(&id, !newer(&c), None, None);
        }
        let mut seen = HashSet::new();
        while let Ok((mut tx, mut rx)) = timeout(Duration::from_secs(30), c.accept_bi()).await? {
            if rx.is_0rtt() {
                c.close(0u32.into(), b"");
                s.lock()
                    .unwrap()
                    .denial(&c.remote_id().to_string(), "frame", &[], "early data")?;
                break;
            }
            let bytes = timeout(Duration::from_secs(10), rx.read_to_end(MAX + 4)).await??;
            let q = match Envelope::parse(&bytes) {
                Ok(q) => q,
                Err(_) => {
                    s.lock().unwrap().denial(
                        &c.remote_id().to_string(),
                        "frame",
                        &bytes,
                        "invalid frame",
                    )?;
                    bye = Reason::Unknown.to_friend();
                    break;
                }
            };
            // In this PC's own time. The friend's clock may differ.
            let until = now() + q.expires_at.saturating_sub(q.issued_at).min(300);
            let (answer, gate, policy) = {
                let mut st = s.lock().unwrap();
                match st.answer(&c, &q, &mut seen) {
                    Ok(mut a) => {
                        let kind = match q.message.body {
                            Body::Ping {} => Some("ping"),
                            Body::Hop {} => Some("hop"),
                            Body::Fetch { .. } => Some("fetch"),
                            _ => None,
                        };
                        let gate = match kind {
                            Some(k)
                                if st.peers[&q.from].snoozed_until > now()
                                    || st.availability().0 != settings::Presence::Available =>
                            {
                                st.queue(&q.from, k)?;
                                a.message.body = Body::Queued {};
                                None
                            }
                            Some(k) => st.gate(&q.from, k, until)?,
                            None => None,
                        };
                        (a, gate, st.shelf.epoch)
                    }
                    Err(e) => {
                        bye = reason::of(&e).to_friend();
                        st.denial(&c.remote_id().to_string(), "request", &bytes, "policy")?;
                        break;
                    }
                }
            };
            if let Some(rx) = gate
                && !rx.await.unwrap_or(false)
            {
                bye = Reason::Unknown.to_friend();
                break;
            }
            {
                let mut st = s.lock().unwrap();
                ensure!(
                    st.links.contains_key(&c.stable_id())
                        && st.shelf.epoch == policy
                        && until > now(),
                    "request expired"
                );
                match &answer.message.body {
                    _ if matches!(q.message.body, Body::Project {..} | Body::Majlis { .. } | Body::Standing { .. }) => {}
                    Body::Chunk { index, data, .. } => st.store.traffic(&q.from, "out reply", json!({"kind":"chunk","index":index,"bytes":data.len()}))?,
                    _ => st.store.traffic(&q.from, "out reply", &answer)?,
                }
                // A media fetch the owner released (or that needed no release) opens the chunk window for this item.
                if let Body::Artifact { item } = &answer.message.body
                    && matches!(item.kind, shelf::Kind::Image | shelf::Kind::Pdf)
                {
                    let epoch = st.peers[&q.from].epoch.clone();
                    st.media.grant(&q.from, item, epoch);
                }
            }
            timeout(Duration::from_secs(10), tx.write_all(&answer.frame()?)).await??;
            tx.finish()?;
        }
        Ok(())
    }
    .await;
    let mut st = s.lock().unwrap();
    if st.store.paused(&c.remote_id().to_string()).unwrap_or(false) {
        c.close(0u32.into(), b"unusual volume; paused");
    } else {
        let paired = st.peers.get(&c.remote_id().to_string()).is_some_and(|p| !p.revoked);
        c.close(if paired && newer(&c) { bye } else { 0 }.into(), b"");
    }
    st.links.remove(&c.stable_id());
    result
}
fn newer(c: &Connection) -> bool {
    c.alpn() == NEWER || latest(c)
}
fn latest(c: &Connection) -> bool {
    c.alpn() == LATEST
}
async fn connect(ep: &Endpoint, addr: EndpointAddr) -> Result<Connection> {
    let all = ConnectOptions::new().with_additional_alpns(vec![NEWER.to_vec(), ALPN.to_vec()]);
    Ok(ep.connect_with_opts(addr, LATEST, all).await?.await?)
}
/// Whether this PC is connected to its relay right now. iroh connects again by itself, at the latest every 16 seconds.
pub(crate) fn relay_up(ep: &Endpoint) -> bool {
    ep.home_relay_status().get().iter().any(|r| r.is_connected())
}
/// Ends once this PC has had no relay for 8 seconds in a row. Another of the public relays may take over before that.
async fn relay_missing(ep: &Endpoint) {
    let mut since = std::time::Instant::now();
    while since.elapsed() < Duration::from_secs(8) {
        if relay_up(ep) {
            since = std::time::Instant::now();
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}
/// A friend who doesn't know this PC closes a connection at once. One who does leaves it open for a request.
const AT_ONCE: Duration = Duration::from_millis(1500);
/// Why nothing came of a request, in the words of `reason.rs`.
async fn why(ep: &Endpoint, s: &Shared, id: &str, t: Try, e: Option<anyhow::Error>) -> anyhow::Error {
    // "No answer" may still mean that the two of them connect in different ways.
    let e = match e {
        Some(e) if e.downcast_ref::<Reason>().is_some_and(|r| *r != Reason::Offline) => return e,
        e => e,
    };
    let (meets, addr, relay) = {
        let st = s.lock().unwrap();
        let chosen = st.config.relay != "disabled" || st.peers.get(id).is_none_or(|p| p.via.is_none());
        (st.may_reach(id) && chosen, st.addr_of(id), !matches!(st.config.relay.as_str(), "disabled" | "lan"))
    };
    let unheard = if relay && !relay_up(ep) { Reason::RelayUnreachable } else { Reason::Offline };
    if t.old.is_none() {
        return if meets { unheard } else { Reason::DifferentConnection }.into();
    }
    let reason = match t.goodbye {
        Some(Goodbye::Said(r)) => r,
        // Someone who unpaired this PC says nothing, and neither does a friend whose program was just closed or is
        // too old. A bare connection tells them apart.
        Some(Goodbye::Silent) => match addr {
            Ok(addr) => match timeout(Duration::from_secs(8), connect(ep, addr)).await {
                Ok(Ok(again)) => {
                    let _ = timeout(AT_ONCE, again.closed()).await;
                    let end = reason::goodbye(&again);
                    again.close(0u32.into(), b"");
                    match end {
                        Some(Goodbye::Silent) => Reason::Unpaired,
                        Some(Goodbye::Said(r)) => r,
                        _ if newer(&again) => Reason::Unknown,
                        _ => Reason::FriendOutdated,
                    }
                }
                _ => unheard,
            },
            Err(_) => Reason::Unknown,
        },
        Some(Goodbye::Lost) => Reason::Timeout,
        // This end gave up: nothing came in time, or what came made no sense.
        None if e.is_none() => Reason::Timeout,
        None => Reason::Unknown,
    };
    match e {
        // The page says "unknown" either way. Logs and tests keep the words.
        Some(e) if reason == Reason::Unknown => e,
        _ => reason.into(),
    }
}
/// How one try to reach a friend ended.
#[derive(Default)]
struct Try {
    /// Set once there is a connection: whether the friend's program is from before 0.7.1.
    old: Option<bool>,
    goodbye: Option<Goodbye>,
}
struct CloseOnDrop<'a>(Option<Connection>, &'a Mutex<Try>);
impl Drop for CloseOnDrop<'_> {
    fn drop(&mut self) {
        if let Some(c) = self.0.take() {
            // Closing from this end would hide what the friend said.
            self.1.lock().unwrap().goodbye = reason::goodbye(&c);
            c.close(0u32.into(), b"");
        }
    }
}
pub async fn dial(ep: &Endpoint, s: &Shared, args: &[String]) -> Result<Value> {
    dial_epoch(ep, s, args, None).await
}
pub(crate) async fn dial_epoch(
    ep: &Endpoint,
    s: &Shared,
    args: &[String],
    epoch: Option<&str>,
) -> Result<Value> {
    let request = match args[0].as_str() {
        "project" if epoch.is_some() && args.len()==3 => Body::Project {packet:outside::text(&args[2])?},
        "majlis" if epoch.is_some() && args.len() == 3 => Body::Majlis {
            event: outside::text(&args[2])?,
        },
        "notice" if epoch.is_some() && args.len() == 3 => Body::Notice {
            reply: outside::text(&args[2])?,
        },
        "standing" if args.len() == 2 => Body::Standing { trusted: None, works: None },
        "ask-trust" if args.len() == 2 => Body::AskTrust {},
        "hop" if args.len() == 2 => Body::Hop {},
        "ping" if args.len() == 2 => Body::Ping {},
        "capabilities" if args.len() == 2 => Body::Capabilities {
            relay: None,
            status: None,
            back: None,
        },
        "query" if (2..=3).contains(&args.len()) => Body::ShelfQuery {
            ranked: epoch.is_some(),
            query: args.get(2).cloned().unwrap_or_default(),
        },
        "fetch" if args.len() == 3 => Body::Fetch {
            id: args[2].clone(),
        },
        "chunk" if args.len() == 4 => Body::MediaChunk {
            id: args[2].clone(),
            index: args[3].parse()?,
        },
        "say" if args.len() == 3 => Body::Say {
            text: args[2].clone(),
        },
        "feedback" if args.len() == 4 => Body::Feedback {
            text: args[2].clone(),
            shot: (!args[3].is_empty()).then(|| args[3].clone()),
        },
        "redteam" if args.len() == 4 => Body::RedTeam {
            request: args[2].clone(),
            sig: args[3].clone(),
        },
        "redteam-poll" if args.len() == 3 => Body::RedTeamPoll {
            nonce: args[2].clone(),
        },
        "redteam-stop" if args.len() == 3 => Body::RedTeamStop {
            nonce: args[2].clone(),
        },
        "adopt" if args.len() == 3 || (args.len() == 6 && args[3] == "--confirm") => Body::Fetch {
            id: args[2].clone(),
        },
        _ => bail!("invalid command"),
    };
    let name = &args[1];
    let (id, addr, practice, limit, relay) = {
        let st = s.lock().unwrap();
        let id = if let Some(epoch) = epoch {
            ensure!(
                st.peers
                    .get(name)
                    .is_some_and(|p| !p.revoked && p.epoch == epoch),
                "expired pairing"
            );
            name.clone()
        } else {
            st.resolve(name)?
        };
        let addr = st.addr_of(&id)?;
        let practice = st.peers[&id].practice.then(|| st.practice.as_ref().map(|(_, ep)| ep.clone())).flatten();
        ensure!(practice.is_some() || !st.peers[&id].practice, "the practice friend has gone");
        // The friend may have changed their choice since we last heard, so still knock, but briefly.
        (id.clone(), addr, practice, if st.may_reach(&id) { 22 } else { 6 }, !st.peers[&id].practice && !matches!(st.config.relay.as_str(), "disabled" | "lan"))
    };
    let ep = practice.as_ref().unwrap_or(ep);
    let met: Mutex<Try> = Default::default();
    let mut waited = Duration::ZERO;
    let sent = timeout(Duration::from_secs(limit), async {
        // One stream per chunk on the completed outbound connection. Opening a new
        // connection for every chunk can fill the peer's four slots before close
        // notifications arrive. Reserve it so concurrent dials cannot retire it.
        let reusable = if matches!(&request, Body::MediaChunk { .. }) {
            let mut st = s.lock().unwrap();
            let old = st.completed.iter().filter_map(|key| st.links.get(key))
                .find(|c| c.remote_id() == addr.id && c.close_reason().is_none()).cloned();
            if let Some(c) = &old {
                st.completed.remove(&c.stable_id());
            }
            old
        } else { None };
        let c = match reusable {
            Some(c) => c,
            None => tokio::select! {
                c = timeout(Duration::from_secs(16), connect(ep, addr)) => c.map_err(|_| Reason::Offline)??,
                _ = relay_missing(ep), if relay => bail!(Reason::RelayUnreachable),
            },
        };
        met.lock().unwrap().old = Some(!newer(&c));
        // Close on every failure, timeout or cancellation; only a successful probe stays linked.
        let mut guard = CloseOnDrop(Some(c.clone()), &met);
        if matches!(request, Body::Standing { .. } | Body::AskTrust {}) && !newer(&c) {
            // Too old for the question, but there. Unless they unpaired this PC, and then they hang up now.
            let _ = timeout(AT_ONCE, c.closed()).await;
            ensure!(reason::goodbye(&c).is_none(), "closed");
            c.close(0u32.into(), b"");
            bail!(Reason::FriendOutdated);
        }
        let q = Envelope::new(&ep.id().to_string(), &id, hex::encode(random()), request);
        {
            let mut st = s.lock().unwrap();
            if let Some(epoch) = epoch {
                ensure!(st.peers[&id].epoch == epoch, "expired pairing");
            }
            // Re-check pairing and pause policy without counting this slot twice.
            st.links.remove(&c.stable_id());
            st.register(&c)?;
            match &q.message.body {
                Body::Project {..} => majlis::trusted(&st,&id)?,
                Body::Majlis {event} => majlis::outgoing(&mut st,&id,event)?,
                Body::Feedback { text, shot } => st.store.traffic(
                    &id,
                    "out request",
                    json!({"kind":"feedback","bytes":text.len()+shot.as_ref().map_or(0,String::len)}),
                )?,
                Body::Say { text } => st.store.traffic(&id, "out request", json!({"kind":"say","bytes":text.len()}))?,
                Body::Standing { .. } => {}
                _ => st.store.traffic(&id, "out request", &q)?,
            }
        }
        let (mut tx, mut rx) = c.open_bi().await?;
        tx.write_all(&q.frame()?).await?;
        tx.finish()?;
        ensure!(!rx.is_0rtt());
        let asked = std::time::Instant::now();
        let mut a = Envelope::parse(&rx.read_to_end(MAX + 4).await?)?;
        waited = asked.elapsed();
        let mut st = s.lock().unwrap();
        st.compare_clock(&id, a.issued_at);
        let fresh = a.validate(&id, &st.id);
        let late = fresh.as_ref().is_err_and(|e| reason::of(e) == Reason::ClockOff);
        let ok = st.links.contains_key(&c.stable_id())
            && fresh.is_ok()
            && a.task_id == q.task_id
            && matches!(
                (&q.message.body, &a.message.body),
                (Body::Project {..},Body::ProjectReply {..}) | (Body::Majlis {..} | Body::Notice { .. } | Body::Feedback { .. } | Body::Say { .. }, Body::Received {})
                    | (Body::MediaChunk { .. }, Body::Chunk { .. })
                    | (Body::RedTeam { .. }, Body::RedTeamAccepted {})
                    | (
                        Body::RedTeamPoll { .. } | Body::RedTeamStop { .. },
                        Body::RedTeamReport { .. },
                    )
                    | (
                        Body::Ping {} | Body::Hop {} | Body::Fetch { .. },
                        Body::Queued {}
                    )
                    | (Body::ShelfQuery { .. }, Body::ShelfResults { .. })
                    | (Body::Fetch { .. }, Body::Artifact { .. })
                    | (Body::Hop {}, Body::HopAccepted {})
                    | (Body::Standing { .. }, Body::Standing { trusted: Some(_), .. })
                    | (Body::AskTrust {}, Body::Received {})
                    | (Body::Ping {}, Body::Pong { .. })
                    | (
                        Body::Capabilities { .. },
                        Body::Capabilities {
                            relay: Some(_),
                            status: Some(_),
                            ..
                        }
                    )
            );
        if !ok {
            st.denial(&id, "reply", &a.frame()?, "invalid response")?;
            ensure!(!late, Reason::ClockOff);
            bail!("invalid response")
        }
        a.limit_results(&st.store, &id, args.get(2).map_or("", String::as_str))?;
        if let Body::Artifact { item } = &a.message.body {
            item.validate()?;
            ensure!(item.id == args[2]);
        }
        match &a.message.body {
            _ if matches!(q.message.body, Body::Project {..} | Body::Majlis { .. } | Body::Standing { .. }) => {}
            Body::Chunk { index, data, .. } => st.store.traffic(&id, "in reply", json!({"kind":"chunk","index":index,"bytes":data.len()}))?,
            _ => st.store.traffic(&id, "in reply", &a)?,
        }
        match &a.message.body {
            Body::ShelfResults { items } => st.observe(&id, social::Event::Shared(items.iter().map(|i| i.id.clone()).collect())),
            Body::Artifact {item} => st.observe(&id, social::Event::Shared(vec![item.id.clone()])),
            _ => st.observe(&id, social::Event::Seen),
        }
        st.met(&id, None)?;
        // Retire only completed probes. A concurrent dial may still be reading a chunk.
        let State { links, completed, .. } = &mut *st;
        completed.insert(c.stable_id());
        links.retain(|key, old| {
            if completed.contains(key) && old.remote_id() == c.remote_id()
                && old.side() == c.side()
                && old.stable_id() != c.stable_id()
            {
                old.close(0u32.into(), b"");
                false
            } else {
                true
            }
        });
        guard.0 = None;
        if let Body::Artifact { item } = &a.message.body {
            ensure!(item.id == args[2]);
            item.validate()?;
            if item.kind == shelf::Kind::Template {
                ensure!(st.peers[&id].trust >= Trust::Friend, "friend required");
                return st.quarantine_template(&item.body, Some((&id,item)));
            }
            if args[0] == "adopt" {
                return st.adopt(&id, item, &args[3..]);
            }
        }
        let mut result = json!(a.message.body);
        if let Body::Capabilities {
            status: Some(status),
            back,
            ..
        } = &a.message.body
        {
            let mut text = format!(
                "{} is {}",
                st.peers[&id].alias,
                json!(status).as_str().unwrap()
            );
            if let Some(t) = back
                && !t.is_empty()
            {
                settings::clock(t)?;
                text.push_str(&format!(", back at {t}"));
            }
            result["template"] = json!(text);
        }
        Ok(result)
    })
    .await;
    let t = met.into_inner().unwrap();
    match sent {
        Ok(Ok(v)) => {
            let trusts = v["kind"].as_str().filter(|k| *k == "standing").and_then(|_| v["trusted"].as_bool());
            let mut st = s.lock().unwrap();
            st.reached(&id, t.old == Some(true), Some(waited), trusts);
            if v["kind"] == "standing" {
                st.heard_of_tools(&id, outside::text(&v["works"].to_string()).ok());
            }
            drop(st);
            Ok(v)
        }
        failed => {
            let e = why(ep, s, &id, t, failed.ok().and_then(Result::err)).await;
            s.lock().unwrap().missed(&id, reason::of(&e));
            Err(e)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dedupe_per_connection() {
        let q = Envelope::new("a", "b", hex::encode(random()), Body::Ping {});
        let mut first = HashSet::new();
        assert!(check_id(&mut first, &q).is_ok());
        assert!(check_id(&mut first, &q).is_err());
        assert!(check_id(&mut HashSet::new(), &q).is_ok());
    }
    #[test]
    fn s6_reply_limits_frame() -> Result<()> {
        let home = std::env::temp_dir().join(format!("kinlink-{}", hex::encode(random())));
        init(&home)?;
        let store = storage::Store::open(&home, 90 * 86400)?;
        let items = (0..1500)
            .map(|i| shelf::Hit {
                id: i.to_string(),
                description: "match".into(),
                score: None,
            })
            .collect();
        let frame = Envelope::new(
            "peer",
            "owner",
            hex::encode(random()),
            Body::ShelfResults { items },
        )
        .frame()?;
        let mut reply = Envelope::parse(&frame)?;
        reply.limit_results(&store, "peer", "match")?;
        assert!(matches!(reply.message.body,Body::ShelfResults{items} if items.len()==50));
        let log = store.log()?;
        assert_eq!(log.as_array().unwrap().len(), 1);
        assert_eq!(log[0]["event"], "reply truncated");
        assert_eq!(log[0]["body"]["dropped"], 1450);
        drop(store);
        std::fs::remove_dir_all(home)?;
        Ok(())
    }
    #[test]
    fn s6_query_limit() {
        for n in [512, 513] {
            let q = Envelope::new(
                "a",
                "b",
                hex::encode(random()),
                Body::ShelfQuery {
                    query: "a".repeat(n),
                    ranked: false,
                },
            );
            assert_eq!(Envelope::parse(&q.frame().unwrap()).is_ok(), n == 512);
        }
    }
    #[test]
    fn envelope() {
        let mut q = Envelope::new("a", "b", hex::encode(random()), Body::Ping {});
        assert!(
            Envelope::parse(&q.frame().unwrap())
                .unwrap()
                .validate("a", "b")
                .is_ok()
        );
        assert!(q.validate("b", "a").is_err());
        q.expires_at = now();
        assert!(q.validate("a", "b").is_err());
        assert!(Envelope::parse(&[0; 5]).is_err());
        assert!(outside::text::<Body>(r#"{"kind":"ping","extra":1}"#).is_err());
    }
    #[test]
    fn n0_requires_flag() {
        let cfg = Config {
            _legacy_auto: false,
            settings: Default::default(),

            relay: "n0".into(),
            port: 0,
            invite_seconds: 600,
            retention_seconds: 1,
        };
        assert!(mode(&cfg, false).is_err());
        assert!(mode(&cfg, true).is_ok());
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reply {
    Coming,
    Later(String),
    NotToday,
}
impl Reply {
    fn render(&self, name: &str) -> Result<String> {
        Ok(match self {
            Self::Coming => format!("{name} is on the way"),
            Self::Later(t) => {
                settings::clock(t)?;
                format!("{name} is back at {t}")
            }
            Self::NotToday => format!("{name}: not today"),
        })
    }
}
