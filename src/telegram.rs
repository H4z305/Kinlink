use super::*;
use kinlink_notifier::{Notifier, Telegram};
use std::{fs, io::Write, time::Duration};
use tokio::{sync::oneshot, time::sleep};
const TOKEN: &str = "secrets/telegram-bot-token.dpapi";
const OWNER: &str = "secrets/telegram-owner.json";
fn bot(token: &str) -> Result<Telegram> {
    tls();
    Telegram::new(token)
}
fn load(home: &Path) -> Result<Telegram> {
    ensure!(cfg!(windows), "DPAPI required");
    let bytes = storage::protect(
        &hex::decode(fs::read_to_string(home.join(TOKEN))?.trim())?,
        false,
    )?;
    ensure!(bytes.len() % 2 == 0);
    let wide = bytes
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect::<Vec<_>>();
    bot(&String::from_utf16(&wide)?)
}
fn owner(home: &Path) -> Result<i64> {
    let v: Value = outside::json(&fs::read(home.join(OWNER))?)?;
    let id = v["owner_user_id"].as_i64().unwrap_or_default();
    ensure!(id > 0 && v["owner_chat_id"] == id, "invalid owner");
    Ok(id)
}
pub async fn cli(home: &Path, args: &[String]) -> Result<Value> {
    match args[0].as_str() {
        "set-token" if args.len() == 1 => {
            ensure!(
                cfg!(windows) && home.join("identity.key").is_file(),
                "initialize a Windows profile first"
            );
            let token = rpassword::prompt_password("Telegram token (hidden): ")?;
            save(home, &token).await
        }
        "test" if args.len() == 1 => {
            load(home)?
                .deliver(owner(home)?, "Kinlink test".into(), None)
                .await?;
            Ok(json!({"sent":true}))
        }
        "link" if args.len() == 1 || args.get(1).is_some_and(|a| a == "--plain") => {
            let name = load(home)?.name().await?;
            let call = |cmd: &str, arg: &str| {
                ipc::call(home, vec!["telegram".into(), cmd.into(), arg.into()])
            };
            let code = hex::encode(&random()[..16]);
            call(
                if args.len() == 1 {
                    "begin"
                } else {
                    "begin-plain"
                },
                &code,
            )
            .await?;
            eprintln!("https://t.me/{name}?start={code}");
            loop {
                sleep(Duration::from_millis(500)).await;
                let v = call("candidate", &code).await?;
                if !v.is_null() {
                    eprintln!("Lock bot to {} (id {})? Type yes", v["name"], v["id"]);
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line)?;
                    return call(
                        if line.trim() == "yes" {
                            "confirm"
                        } else {
                            "cancel"
                        },
                        &code,
                    )
                    .await;
                }
            }
        }
        _ => ipc::call(home, [vec!["telegram".into()], args.to_vec()].concat()).await,
    }
}
/// One fixed message to the locked owner. Used by the watchdog; the token never leaves this module.
pub async fn notify(home: &Path, text: &str) -> Result<()> {
    load(home)?.deliver(owner(home)?, text.into(), None).await?;
    Ok(())
}
pub async fn save(home: &Path, token: &str) -> Result<Value> {
    let name = bot(token)?.name().await?;
    let bytes: Vec<_> = token.encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs::create_dir_all(home.join("secrets"))?;
    let tmp = home.join("secrets").join(hex::encode(random()));
    fs::write(&tmp, hex::encode(storage::protect(&bytes, true)?))?;
    fs::rename(tmp, home.join(TOKEN))?;
    let _ = ipc::call(home, vec!["telegram".into(), "reload".into()]).await;
    Ok(json!({"bot":name,"next":"kl telegram link"}))
}

#[derive(Default)]
pub(super) struct Phone {
    pub(super) outbox: Vec<(String, String, String)>,
    queued: HashMap<String, Reminder>,
    pub(super) replies: HashMap<String, String>,
    prompts: Vec<(String, String, Option<String>)>,
    owner: Option<i64>,
    name: Option<String>,
    generation: u64,
    link: Option<(String, u64, Value, bool)>,
    inline_invite: String,
    pc_notice: bool,
    last_notice: u64,
    card: Option<(u64, Value)>,
    requests: HashMap<String, Request>,
    modes: HashMap<String, String>,
    rates: HashMap<String, (u64, u32)>,
    digest: HashMap<String, (u64, u32)>,
    retract: Vec<i64>,
    /// Fixed-template messages for the owner's phone, with an optional button key.
    notes: Vec<(String, Option<String>)>,
    /// Fixed-template notices about something a friend did. A prayer window holds these; notes, which
    /// answer the owner's own phone, pass.
    news: Vec<String>,
    /// How many of them are on disk.
    stored: usize,
}
struct Request {
    peer: String,
    epoch: String,
    policy: u64,
    kind: &'static str,
    nonce: String,
    until: u64,
    message: Option<i64>,
    sent: bool,
    tx: oneshot::Sender<bool>,
}
fn label(kind: &str) -> Option<&'static str> {
    match kind {
        "ping" => Some("Reply to ping"),
        "hop" => Some("Accept hop-on request"),
        "fetch" => Some("Release permitted shelf item"),
        _ => None,
    }
}
fn template(alias: &str, kind: &str, key: String) -> (String, Option<String>) {
    match label(kind) {
        Some(t) => (format!("{alias}: {t}? (1 request)"), Some(key)),
        None => (format!("{alias}: Open Kinlink on your PC."), None),
    }
}
impl State {
    /// True when the phone is already allowed to answer this friend: a ping from them awaits a reply.
    pub(crate) fn phone_may_reply(&self, peer: &str) -> bool {
        self.phone.owner.is_some()
            && self.peers.get(peer).is_some_and(|p| !p.revoked)
            && (self.phone.requests.values().any(|r| r.peer == peer && r.kind == "ping" && r.until > now())
                || self.phone.queued.values().any(|r| r.peer == peer && r.kind == "ping" && r.until > now()))
    }
    pub(super) fn telegram(&mut self, a: &[String]) -> Result<Value> {
        let p = &mut self.phone;
        match a.first().map(String::as_str) {
            Some("remove" | "relink") if a.len() == 1 => {
                for file in [OWNER, TOKEN] {
                    if file == TOKEN && a[0] == "relink" {
                        continue;
                    }
                    let path = self.home.join(file);
                    if path.try_exists()? {
                        fs::remove_file(path)?;
                    }
                }
                p.owner = None;
                p.link = None;
                p.card = None;
                p.prompts.clear();
                p.generation += 1;
                if a[0] == "remove" {
                    p.name = None;
                }
                for r in p.requests.values_mut() {
                    r.nonce.clear();
                    r.sent = true;
                }
                for r in p.queued.values_mut() {
                    r.nonce.clear();
                }
                Ok(json!(true))
            }
            Some("back-at") if a.len() == 3 => {
                settings::clock(&a[2])?;
                let r = p.queued.get(&a[1]).ok_or(anyhow!("unknown reminder"))?;
                ensure!(
                    self.peers
                        .get(&r.peer)
                        .is_some_and(|v| !v.revoked && v.epoch == r.epoch)
                );
                self.send_presence(
                    &a[1],
                    settings::Presence::Away,
                    a[2].clone(),
                    wire::Reply::Later(a[2].clone()),
                )?;
                Ok(json!(true))
            }
            Some("handled") if a.len() == 2 => {
                let mut next = p.queued.clone();
                ensure!(next.remove(&a[1]).is_some());
                self.store.save_reminders(&next)?;
                p.queued = next;
                Ok(json!(true))
            }
            Some("reload") => {
                p.owner = owner(&self.home).ok();
                p.generation += 1;
                p.name = None;
                p.link = None;
                Ok(json!(true))
            }
            Some("status") => Ok(
                json!({"replies":p.replies,"bot":p.name,"owner":p.owner,"configured":self.home.join(TOKEN).is_file(),"pending":p.requests.iter().map(|(id,r)|json!({"id":id,"kind":r.kind,"peer":self.peers[&r.peer].alias})).chain(p.queued.iter().filter(|(_,r)|self.peers.get(&r.peer).is_some_and(|v|!v.revoked&&v.epoch==r.epoch&&v.snoozed_until<=now())).map(|(id,r)|json!({"id":id,"kind":r.kind,"peer":self.peers[&r.peer].alias,"queued":true}))).collect::<Vec<_>>()}),
            ),
            Some("begin" | "begin-plain") if a.len() == 2 => {
                ensure!(
                    !self.home.join(OWNER).try_exists()? && p.owner.is_none(),
                    "already locked"
                );
                p.link = Some((
                    a[1].clone(),
                    now() + 300,
                    Value::Null,
                    a[0] == "begin-plain",
                ));
                Ok(json!(true))
            }
            Some("candidate" | "confirm" | "cancel") if a.len() == 2 => {
                let (_, _, v, _) = p
                    .link
                    .as_ref()
                    .filter(|(code, t, _, _)| code == &a[1] && *t > now())
                    .ok_or(anyhow!("expired link"))?;
                if a[0] == "candidate" {
                    return Ok(v.clone());
                }
                if a[0] == "confirm" {
                    let id = v["id"].as_i64().ok_or(anyhow!("no candidate"))?;
                    self.store.record("telegram locked", id)?;
                    fs::File::create_new(self.home.join(OWNER))?.write_all(&serde_json::to_vec(
                        &json!({"owner_user_id":id,"owner_chat_id":id}),
                    )?)?;
                    p.owner = Some(id);
                }
                p.link = None;
                Ok(json!({"owner":p.owner}))
            }
            Some("mode")
                if a.len() == 3 && matches!(a[2].as_str(), "instant" | "digest" | "off") =>
            {
                let peer = self.resolve(&a[1])?;
                self.store.set_mode(&peer, &a[2])?;
                self.phone.modes.insert(peer, a[2].clone());
                Ok(json!(true))
            }
            Some("share") if a.len() == 2 => {
                let (token, epoch, data) = self
                    .reviews
                    .card
                    .take()
                    .ok_or(anyhow!("preview required"))?;
                ensure!(
                    token == a[1] && epoch == self.shelf.epoch,
                    "preview required"
                );
                self.store.record("telegram card approved", epoch)?;
                p.card = Some((epoch, data));
                Ok(json!(true))
            }
            Some("accept" | "deny") if a.len() == 2 => {
                self.decide(&a[1], None, a[0] == "accept")?;
                Ok(json!(true))
            }
            _ => bail!("invalid telegram command"),
        }
    }
    pub(super) fn gate(
        &mut self,
        peer: &str,
        kind: &'static str,
        expires: u64,
    ) -> Result<Option<oneshot::Receiver<bool>>> {
        let p = &mut self.phone;
        let mode = p.modes.get(peer).map_or("off", String::as_str);
        if mode == "off" && kind != "hop" {
            return Ok(None);
        }
        let hour = now() / 3600;
        if mode == "digest" || self.config.settings.digest {
            let d = p.digest.entry(peer.into()).or_insert((hour, 0));
            d.1 = d.1.saturating_add(1);
        }
        ensure!(
            p.requests.len() < 32
                && p.requests.values().filter(|r| r.peer == peer).count() < 4
                && label(kind).is_some(),
            "busy"
        );
        let id = hex::encode(&random()[..10]);
        let (tx, rx) = oneshot::channel();
        let rate = p.rates.entry(peer.into()).or_default();
        if rate.0 != now() / 60 {
            *rate = (now() / 60, 0)
        }
        let cfg = &self.config.settings;
        let sent = mode == "off"
            || !cfg.notify
            || cfg.quiet()
            || cfg.digest
            || mode == "digest"
            || rate.1 >= cfg.rate;
        if !sent {
            rate.1 += 1
        }
        self.store
            .record("decision requested", json!([id, peer, kind]))?;
        p.requests.insert(
            id,
            Request {
                peer: peer.into(),
                epoch: self.peers[peer].epoch.clone(),
                policy: self.shelf.epoch,
                kind,
                nonce: if sent {
                    String::new()
                } else {
                    hex::encode(&random()[..16])
                },
                until: expires.min(now() + 18),
                message: None,
                sent,
                tx,
            },
        );
        Ok(Some(rx))
    }
    fn decide(&mut self, id: &str, nonce: Option<&str>, accept: bool) -> Result<()> {
        let p = &mut self.phone;
        let r = p.requests.get(id).ok_or(anyhow!("unknown decision"))?;
        if let Some(n) = nonce {
            ensure!(
                !n.is_empty()
                    && self.config.settings.notify
                    && n == r.nonce
                    && r.until > now()
                    && r.sent,
                "invalid callback"
            )
        }
        if accept {
            ensure!(
                r.until > now()
                    && !r.tx.is_closed()
                    && r.policy == self.shelf.epoch
                    && self
                        .peers
                        .get(&r.peer)
                        .is_some_and(|peer| !peer.revoked && peer.epoch == r.epoch)
                    && label(r.kind).is_some(),
                "expired"
            );
            if nonce.is_some() {
                self.store
                    .phone_accept(now() / 86400, self.config.settings.cap)?;
            }
        }
        self.store
            .record("decision", json!([id, accept, nonce.is_some()]))?;
        let r = p.requests.remove(id).unwrap();
        p.retract.extend(r.message);
        let _ = r.tx.send(accept);
        Ok(())
    }
    pub(super) fn expire_phone(&mut self) {
        let expired: Vec<_> = self
            .phone
            .requests
            .iter()
            .filter(|(_, r)| {
                r.until <= now()
                    || r.tx.is_closed()
                    || r.policy != self.shelf.epoch
                    || self.peers[&r.peer].revoked
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in expired {
            if self.decide(&id, None, false).is_err() {
                // Dropping the sender also denies if audit storage has failed.
                self.phone.requests.remove(&id);
            }
        }
    }
}
enum Response {
    Inline(String, Vec<Value>),
    Ack(String),
    None,
}
impl State {
    fn update(&mut self, u: &Value) -> Result<Response> {
        let msg = &u["message"];
        let cb = &u["callback_query"];
        let iq = &u["inline_query"];
        let private = |m: &Value, id: i64| m["chat"]["type"] == "private" && m["chat"]["id"] == id;
        if let Some(id) = self.phone.owner {
            if iq["from"]["id"] == id {
                let mut results = vec![];
                if let Some((epoch, data)) = self.phone.card.clone()
                    && epoch == self.shelf.epoch
                    && (self.pair.available()
                        || self.pair.inline_offer(&self.phone.inline_invite)?)
                {
                    // Inline results can be posted into groups, so their invites expire after 5 minutes.
                    if self.pair.available() {
                        self.phone.inline_invite = self.invite_within(300)?["invite"]
                            .as_str()
                            .unwrap()
                            .to_owned();
                    }
                    let text = format!(
                        "{}\n{}\nRead all 10 SAS digits aloud before pairing.\nWorks once, for 5 minutes. If this was posted in a group, ask the sender in a private chat first.\nkinlink://invite/{}",
                        data["display"].as_str().unwrap(),
                        data["help"].as_str().unwrap(),
                        self.phone.inline_invite
                    );
                    results.push(json!({"type":"article","id":hex::encode(&random()[..12]),"title":data["display"],"description":data["help"],"input_message_content":{"message_text":text}}));
                }
                return Ok(Response::Inline(
                    iq["id"].as_str().unwrap_or_default().into(),
                    results,
                ));
            }
            if cb["from"]["id"] == id && private(&cb["message"], id) {
                if let Some((action @ ("fs" | "fx"), k)) =
                    cb["data"].as_str().and_then(|d| d.split_once(':'))
                    && self.phone_feedback_choice(k, action == "fs")
                {
                    return Ok(Response::Ack(cb["id"].as_str().unwrap_or_default().into()));
                }
                if let Some((action @ ("vs" | "vx"), k)) =
                    cb["data"].as_str().and_then(|d| d.split_once(':'))
                    && self.phone_voice_choice(k, action == "vs")
                {
                    return Ok(Response::Ack(cb["id"].as_str().unwrap_or_default().into()));
                }
                if let Some(data) = cb["data"].as_str()
                    && self.away_choice(data).is_ok()
                {
                    return Ok(Response::Ack(cb["id"].as_str().unwrap_or_default().into()));
                }
                let mut parts = cb["data"].as_str().unwrap_or_default().split(':');
                if let (Some(action @ ("a" | "d")), Some(req), Some(n), None) =
                    (parts.next(), parts.next(), parts.next(), parts.next())
                    && self.decide(req, Some(n), action == "a").is_ok()
                {
                    return Ok(Response::Ack(cb["id"].as_str().unwrap_or_default().into()));
                }
            }
            if msg["from"]["id"] == id && private(msg, id) {
                if let Some(t) = msg["text"].as_str()
                    && let Some(rest) = t.strip_prefix("/feedback ").or(t.strip_prefix("/idea "))
                {
                    self.phone_feedback(rest);
                }
                return Ok(Response::None);
            }
        } else if let Some((code, until, v, plain)) = &mut self.phone.link
            && *until > now()
            && v.is_null()
            && let Some(id) = msg["from"]["id"].as_i64()
            && id > 0
            && private(msg, id)
            && (msg["text"] == format!("/start {code}") || (*plain && msg["text"] == "/start"))
        {
            let field = |k: &str| {
                msg["from"][k]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| c.is_alphanumeric() || " _-".contains(*c))
                    .take(64)
                    .collect::<String>()
            };
            *v = json!({"id":id,"username":format!("@{}",field("username")),"name":format!("{} {} @{}",field("first_name"),field("last_name"),field("username"))});
            return Ok(Response::None);
        }
        let sender = [msg, cb, iq]
            .iter()
            .find_map(|v| v["from"]["id"].as_i64())
            .unwrap_or_default();
        if self.charge("telegram:all".into(), 60) && self.charge(format!("telegram:{sender}"), 6) {
            self.store.record("telegram ignored", ())?;
        }
        Ok(Response::None)
    }
    fn outgoing(&mut self) -> Vec<(String, String, Option<String>)> {
        if !self.config.settings.notify || self.config.settings.quiet() {
            return vec![];
        }
        let hold = self.config.settings.prayer.held(now()).is_some();
        if hold {
            self.keep_news();
        } else {
            if self.phone.news.is_empty() {
                self.keep_news();
            }
            self.release_reminders();
        }
        let mut out = std::mem::take(&mut self.phone.prompts);
        out.retain(|(id, _, _)| {
            self.phone.queued.get(id).is_some_and(|r| {
                r.until > now()
                    && self.peers[&r.peer].snoozed_until <= now()
                    && !self.peers[&r.peer].revoked
            })
        });
        // Security: someone redeemed an invite and the owner has 90 seconds. Never held for prayer.
        if std::mem::take(&mut self.phone.pc_notice) {
            let (text, key) = template("Pairing", "pairing", String::new());
            out.push((String::new(), text, key));
        }
        out.extend(
            std::mem::take(&mut self.phone.notes)
                .into_iter()
                .map(|(text, key)| (String::new(), text, key)),
        );
        if !hold && !self.phone.news.is_empty() {
            // The stored copy stays until the next round finds these sent.
            let news = std::mem::take(&mut self.phone.news);
            out.extend(news.into_iter().map(|text| (String::new(), text, None)));
        }
        for (id, r) in &mut self.phone.requests {
            if !r.sent
                && self.peers[&r.peer].snoozed_until <= now()
                && r.until > now()
                && !self.peers[&r.peer].revoked
                && r.policy == self.shelf.epoch
            {
                r.sent = true;
                let (text, key) = template(
                    &self.peers[&r.peer].alias,
                    r.kind,
                    format!("{id}:{}", r.nonce),
                );
                out.push((id.clone(), text, key))
            }
        }
        self.phone.digest.retain(|peer, (hour, count)| {
            if hold || self.peers[peer].snoozed_until > now() || *hour >= now() / 3600 {
                return true;
            }
            if !self.peers[peer].revoked {
                out.push((
                    String::new(),
                    format!(
                        "{}: {} requests last hour. Open Kinlink on your PC.",
                        self.peers[peer].alias, count
                    ),
                    None,
                ))
            }
            false
        });
        out
    }
    /// A notice about something a friend did. During a prayer window it is on disk before the friend's
    /// message is acknowledged, so losing power cannot lose it.
    pub(super) fn news(&mut self, text: String) {
        self.phone.add_news(text);
        if self.config.settings.prayer.held(now()).is_some() {
            self.keep_news();
        }
    }
    /// Telegram did not take a message. Reminders and plain notices are offered again later; a button on a
    /// live request would have expired by then.
    fn undelivered(&mut self, id: &str, text: String, key: Option<String>) {
        if let Some(r) = self.phone.queued.get_mut(id) {
            r.held = true;
            let _ = self.store.save_reminders(&self.phone.queued);
        } else if id.is_empty() && key.is_none() {
            self.phone.add_news(text);
        }
    }
    /// Mirrors held notices to disk when they changed.
    fn keep_news(&mut self) {
        if self.phone.stored != self.phone.news.len() && self.store.hold_news(&self.phone.news).is_ok() {
            self.phone.stored = self.phone.news.len();
        }
    }
    /// After a prayer window: every reminder it held is offered now, with a fresh button.
    fn release_reminders(&mut self) {
        let due: Vec<_> = self
            .phone
            .queued
            .iter()
            .filter(|(_, r)| {
                r.held
                    && self
                        .peers
                        .get(&r.peer)
                        .is_some_and(|p| !p.revoked && p.epoch == r.epoch && p.snoozed_until <= now())
            })
            .map(|(id, _)| id.clone())
            .collect();
        if due.is_empty() {
            return;
        }
        let mut next = self.phone.queued.clone();
        for id in &due {
            let r = next.get_mut(id).unwrap();
            r.held = false;
            r.nonce = hex::encode(&random()[..16]);
            r.until = now() + 600;
        }
        // Still marked as held if this fails, so the next round tries again.
        if self.store.save_reminders(&next).is_err() {
            return;
        }
        self.phone.queued = next;
        for id in due {
            let r = &self.phone.queued[&id];
            let prompt = away_prompt(&id, &self.peers[&r.peer].alias, &r.nonce);
            self.phone.prompts.push(prompt);
        }
    }
}
fn away_prompt(id: &str, alias: &str, nonce: &str) -> (String, String, Option<String>) {
    (
        id.into(),
        format!("Your friend {alias} needs you. Are you away?"),
        Some(format!("away:{id}:{nonce}")),
    )
}
async fn deliver(s: Shared, bot: Arc<impl Notifier>) {
    loop {
        sleep(Duration::from_millis(150)).await;
        let (id, out, remove) = {
            let mut st = s.lock().unwrap();
            let Some(id) = st.phone.owner else { continue };
            (id, st.outgoing(), std::mem::take(&mut st.phone.retract))
        };
        for mid in remove {
            let _ = bot.retract(id, mid).await;
        }
        let mut failed = false;
        for (req, text, key) in out {
            let reminder = s.lock().unwrap().phone.queued.contains_key(&req);
            if !reminder && !req.is_empty() && !s.lock().unwrap().phone.requests.contains_key(&req)
            {
                continue;
            }
            let sent = bot.deliver(id, text.clone(), key.clone()).await;
            let mut st = s.lock().unwrap();
            let Ok(mid) = sent else {
                failed = true;
                st.undelivered(&req, text, key);
                continue;
            };
            if !reminder && !req.is_empty() {
                if let Some(r) = st.phone.requests.get_mut(&req) {
                    r.message = Some(mid)
                } else {
                    st.phone.retract.push(mid)
                }
            }
        }
        if failed {
            sleep(Duration::from_secs(5)).await;
        }
    }
}
pub(super) async fn run(s: Shared) {
    let home = s.lock().unwrap().home.clone();
    loop {
        let generation = s.lock().unwrap().phone.generation;
        let session = async {
            let Ok(bot) = load(&home) else { return };
            let bot = Arc::new(bot);
            let Ok(name) = bot.name().await else { return };
            {
                let mut st = s.lock().unwrap();
                if st.phone.generation != generation {
                    return;
                }
                st.phone.name = Some(name);
            }
            let poll = async {
                let mut offset = 0;
                loop {
                    let Ok(updates) = bot.receive(offset).await else {
                        sleep(Duration::from_secs(2)).await;
                        continue;
                    };
                    for u in updates {
                        let Some(n) = u["update_id"].as_i64().filter(|n| *n >= offset) else {
                            continue;
                        };
                        offset = n.saturating_add(1);
                        // A voice note from the locked owner is handled off the poll loop: download, transcribe locally, delete.
                        let offer = {
                            let mut st = s.lock().unwrap();
                            if st.phone.generation != generation {
                                return;
                            }
                            st.voice_offer(&u["message"])
                        };
                        if let Some((file_id, seconds)) = offer {
                            tokio::spawn(voice::ingest(s.clone(), bot.clone(), file_id, seconds));
                            continue;
                        }
                        // Give a simultaneous PC decision priority before committing a phone callback.
                        if u.get("callback_query").is_some() {
                            sleep(Duration::from_millis(300)).await;
                            // A test that must decide on the PC first keeps the phone's answer here while this file exists.
                            #[cfg(debug_assertions)]
                            if let Some(hold) = std::env::var_os("KINLINK_TEST_HOLD_PHONE") {
                                while Path::new(&hold).exists() {
                                    sleep(Duration::from_millis(20)).await;
                                }
                            }
                        }
                        let response = {
                            let mut st = s.lock().unwrap();
                            if st.phone.generation != generation {
                                return;
                            }
                            st.update(&u)
                        };
                        match response {
                            Ok(Response::Inline(q, results)) => {
                                let _ = bot.inline(&q, results).await;
                            }
                            Ok(Response::Ack(id)) => {
                                let _ = bot.acknowledge(&id).await;
                            }
                            _ => {}
                        }
                    }
                }
            };
            tokio::select! {_=poll=>{},_=deliver(s.clone(),bot.clone())=>{}}
        };
        let changed = async {
            while s.lock().unwrap().phone.generation == generation {
                sleep(Duration::from_millis(300)).await;
            }
        };
        tokio::select! {_=session=>sleep(Duration::from_secs(2)).await,_=changed=>{}}
    }
}
impl Phone {
    pub(crate) fn owner_id(&self) -> Option<i64> {
        self.owner
    }
    pub(crate) fn owner_linked(&self) -> bool {
        self.owner.is_some()
    }
    #[cfg(test)]
    pub(crate) fn fixture_baton_notes(&mut self) -> usize {
        // Disposable profile without a bot token. Exercise only the in-memory queue.
        self.owner=Some(1);
        self.news.iter().filter(|text|text.contains("The baton is yours")).count()
    }
    pub(super) fn note(&mut self, text: String, key: Option<String>) {
        if self.owner.is_some() && self.notes.len() < 16 {
            self.notes.push((text, key));
        }
    }
    /// Repeats of a waiting notice say nothing new. Past the cap one line stands for the rest.
    fn add_news(&mut self, text: String) {
        const MORE: &str = "More from your friends. Open Kinlink on your PC.";
        let text = if self.news.len() < 32 { text } else { MORE.into() };
        if self.owner.is_some() && !self.news.contains(&text) {
            self.news.push(text);
        }
    }
    pub(super) fn pair_notice(&mut self) {
        if self.owner.is_some() && now() >= self.last_notice + 60 {
            self.pc_notice = true;
            self.last_notice = now();
        }
    }
    pub(super) fn init(home: &Path, store: &storage::Store) -> Result<Self> {
        let news = store.held_news()?;
        Ok(Self {
            stored: news.len(),
            news,
            queued: store.reminders()?,
            owner: owner(home).ok(),
            modes: store.modes()?,
            ..Default::default()
        })
    }
}
#[cfg(test)]
pub(super) mod tests {
    use super::*;
    #[test]
    fn forbidden_is_pc_only() {
        for kind in [
            "pairing",
            "promotion",
            "majlis",
            "presence",
            "overspend",
            "danger",
            "unknown",
        ] {
            let (text, key) = template("Bob", kind, "unused".into());
            assert!(key.is_none() && text.contains("Open Kinlink on your PC"));
        }
    }
    pub(crate) fn fixture() -> Result<(PathBuf, State)> {
        let home = std::env::temp_dir().join(format!("kinlink-{}", hex::encode(random())));
        init(&home)?;
        let store = storage::Store::open(&home, 3600)?;
        let st = State {
            calendar: Default::default(),
            social: Default::default(),
            media: Default::default(),
            voice: Default::default(),
            joint: Default::default(),
            dev_owner: false,
            endpoints: None,
            practice: None,
            making: Default::default(),
            stop: Default::default(),
            phone: Phone::init(&home, &store)?,
            store,
            home: home.clone(),
            config: storage::defaults(),
            id: "local".into(),
            sign: SecretKey::from_bytes(&random()),
            rt: Default::default(),
            fb: Default::default(),
            #[cfg(feature = "redteam-friend")]
            friend_mode: false,
            #[cfg(feature = "redteam-friend")]
            frt: Default::default(),
            inbox: Default::default(),
            shelf: Default::default(),
            reviews: Default::default(),
            pair: Default::default(),
            trial: Default::default(),
            links: Default::default(),
            completed: Default::default(),
            rates: Default::default(),
            held: Default::default(),
            heard: Default::default(),
            looks: Default::default(),
            peers: HashMap::from([(
                "peer".into(),
                Peer {
                    social: Default::default(),
                    alias: "Bob".into(),
                    trust: Trust::Friend,
                    epoch: "epoch".into(),
                    revoked: false,
                    snoozed_until: 0,
                    port: 1,
                    commit: String::new(),
                    via: None,
                    practice: false,
                    asked: 0,
                    quiet: 0,
                },
            )]),
        };
        Ok((home, st))
    }
    /// Quiet settings with one Dhuhr window that covers this moment.
    pub(crate) fn praying() -> prayer::Prayer {
        (-180..180)
            .map(|lon| prayer::Prayer {
                on: true,
                city: "custom".into(),
                lon: lon.into(),
                before: [0; 5],
                after: [0, 30, 0, 0, 0],
                ..Default::default()
            })
            .find(|p| p.held(now()).is_some_and(|end| end > now() + 600))
            .unwrap()
    }
    #[test]
    fn prayer_window_holds_then_delivers() -> Result<()> {
        let (home, mut st) = fixture()?;
        st.phone.owner = Some(42);
        st.phone.modes.insert("peer".into(), "instant".into());
        st.config.settings.prayer = praying();
        assert!(st.availability().0 == settings::Presence::Away && st.availability().1.len() == 5);
        for _ in 0..4 {
            st.queue("peer", "ping")?;
        }
        for _ in 0..3 {
            st.news("New feedback from Bob. Open Kinlink on your PC.".into());
        }
        st.phone.note("Voice note transcribed.".into(), None);
        st.phone.pair_notice();
        // Only the security alert and the answer to the owner's own phone get through.
        let out = st.outgoing();
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(out[0].1.starts_with("Pairing") && out[1].1.starts_with("Voice note"));
        assert!(st.outgoing().is_empty());
        // Quiet hours on top keep holding, and so does a restart.
        st.phone = Phone::init(&home, &st.store)?;
        st.phone.owner = Some(42);
        st.config.settings.prayer.on = false;
        let hour = chrono::Timelike::hour(&chrono::Local::now());
        st.config.settings.quiet_start = format!("{hour:02}:00");
        st.config.settings.quiet_end = format!("{:02}:00", (hour + 2) % 24);
        assert!(st.outgoing().is_empty());
        st.config.settings.quiet_start.clear();
        st.config.settings.quiet_end.clear();
        // A snoozed friend's reminders wait for the snooze as well.
        st.peers.get_mut("peer").unwrap().snoozed_until = now() + 60;
        assert_eq!(st.outgoing().len(), 1);
        st.peers.get_mut("peer").unwrap().snoozed_until = 0;
        let out = st.outgoing();
        assert_eq!(out.len(), 4);
        for (id, text, key) in &out {
            assert!(text.contains("Bob needs you"));
            let nonce = key.as_ref().unwrap().rsplit(':').next().unwrap().to_owned();
            st.away_choice(&format!("no:{id}:{nonce}"))?;
        }
        assert!(st.outgoing().is_empty());
        assert!(Phone::init(&home, &st.store)?.news.is_empty());
        // Telegram refused both kinds: they come back, a dead button does not.
        let id = out[0].0.clone();
        st.undelivered(&id, String::new(), None);
        st.undelivered("", "New feedback from Bob. Open Kinlink on your PC.".into(), None);
        st.undelivered("", "Send this?".into(), Some("fb:x".into()));
        let again = st.outgoing();
        assert_eq!(again.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), [id.as_str(), ""]);
        assert!(st.outgoing().is_empty());
        // Many different notices: the last line stands for the rest instead of dropping them.
        for i in 0..40 {
            st.news(format!("n{i}"));
        }
        assert!(st.phone.news.len() == 33 && st.phone.news[32].starts_with("More from your friends"));
        drop(st);
        fs::remove_dir_all(home)?;
        println!("PASS hold then deliver: reminders and notices kept across a restart, each sent once; pairing alert and own replies pass");
        Ok(())
    }
    #[test]
    fn invite_safety_and_snooze() -> Result<()> {
        let (home, mut st) = fixture()?;
        let expires = |code: &str| -> Result<u64> {
            let v: Value = outside::json(&hex::decode(code)?)?;
            Ok(v["Invite"]["expires"].as_u64().unwrap())
        };
        let normal = st.local(&["invite".into()])?;
        assert!(expires(normal["invite"].as_str().unwrap())? >= now() + 590);
        let short = st.local(&["invite".into(), "5m".into()])?;
        let left = expires(short["invite"].as_str().unwrap())? - now();
        assert!((290..=300).contains(&left));
        assert!(st.local(&["invite".into(), "20m".into()]).is_err());
        st.pair = Default::default();
        st.phone.owner = Some(42);
        st.phone.card = Some((
            st.shelf.epoch,
            json!({"display":"Atlas","help":"Design reviews"}),
        ));
        let Response::Inline(_, results) =
            st.update(&json!({"inline_query":{"id":"q","from":{"id":42}}}))?
        else {
            panic!("inline answer expected")
        };
        let text = results[0]["input_message_content"]["message_text"]
            .as_str()
            .unwrap();
        assert!(text.contains("Works once, for 5 minutes"));
        let code = text.rsplit("kinlink://invite/").next().unwrap();
        assert!(expires(code)? <= now() + 300);
        st.local(&["snooze".into(), "Bob".into(), "8h".into()])?;
        let friends = st.local(&["friends".into()])?;
        assert!(friends[0]["snoozedUntil"].as_u64().unwrap() > now() + 28000);
        assert_eq!(friends[0]["activity"], json!(0.0));
        st.local(&["snooze".into(), "Bob".into(), "off".into()])?;
        assert_eq!(
            st.local(&["friends".into()])?[0]["snoozedUntil"],
            Value::Null
        );
        assert!(
            st.local(&["snooze".into(), "Bob".into(), "2h".into()])
                .is_err()
        );
        st.store.traffic("peer", "in ping", "x".repeat(4096))?;
        let share = st.local(&["friends".into()])?[0]["activity"]
            .as_f64()
            .unwrap();
        assert!(share > 0.0 && share < 0.01);
        drop(st);
        fs::remove_dir_all(home)?;
        Ok(())
    }
    #[test]
    fn authority_and_limits() -> Result<()> {
        let (home, mut st) = fixture()?;
        st.phone.modes.insert("peer".into(), "instant".into());
        for _ in 0..6 {
            assert!(st.charge("test".into(), 6));
        }
        assert!(!st.charge("test".into(), 6));
        assert!(st.charge("other".into(), 6));
        for kind in ["ping", "hop", "fetch", "hop"] {
            let mut rx = st.gate("peer", kind, now() + 30)?.unwrap();
            let out = st.outgoing();
            if out.is_empty() {
                assert_eq!(kind, "hop");
                assert_eq!(st.phone.rates["peer"].1, 3);
                break;
            }
            let (id, _, key) = &out[0];
            let nonce = key.as_ref().unwrap().split_once(':').unwrap().1;
            st.decide(id, Some(nonce), true)?;
            assert!(rx.try_recv()?);
            assert!(st.decide(id, Some(nonce), true).is_err());
        }
        st.expire_phone();
        st.phone.modes.insert("peer".into(), "digest".into());
        for _ in 0..2 {
            let mut rx = st.gate("peer", "ping", now() + 15)?.unwrap();
            assert!(st.outgoing().is_empty());
            let (id, r) = st.phone.requests.iter().next().unwrap();
            assert!(
                st.decide(&id.clone(), Some(&r.nonce.clone()), true)
                    .is_err()
            );
            st.phone.requests.values_mut().for_each(|r| r.until = now());
            st.expire_phone();
            assert!(!rx.try_recv()?);
        }
        st.phone.digest.get_mut("peer").unwrap().0 -= 1;
        let out = st.outgoing();
        assert!(out.len() == 1 && out[0].1.contains("Bob: 2 requests") && out[0].2.is_none());
        assert!(st.outgoing().is_empty());
        st.phone.modes.insert("peer".into(), "instant".into());
        for i in 3..=10 {
            st.phone.rates.clear();
            let mut rx = st.gate("peer", "fetch", now() + 30)?.unwrap();
            let (id, _, key) = st.outgoing().pop().unwrap();
            let nonce = key.as_ref().unwrap().split_once(':').unwrap().1;
            if i == 10 {
                st.store = storage::Store::open(&home, 3600)?;
                assert!(st.decide(&id, Some(nonce), true).is_err());
                st.decide(&id, Some(nonce), false)?;
                assert!(!rx.try_recv()?);
            } else {
                st.decide(&id, Some(nonce), true)?;
                assert!(rx.try_recv()?);
            }
        }
        st.phone.owner = Some(42);
        st.presence(settings::Presence::Away, "21:30".into())?;
        assert!(st.queue("peer", "danger").is_err());
        st.local(&["snooze".into(), "Bob".into(), "1h".into()])?;
        st.queue("peer", "ping")?;
        assert!(st.outgoing().is_empty());
        let status = ["status".into()];
        assert_eq!(st.telegram(&status)?["pending"], json!([]));
        st.peers.get_mut("peer").unwrap().snoozed_until = now();
        let released = st.telegram(&status)?["pending"][0].clone();
        assert_eq!(released["kind"], "ping");
        st.telegram(&["handled".into(), released["id"].as_str().unwrap().into()])?;
        assert!(st.outgoing().is_empty());
        st.phone.rates.clear();
        st.queue("peer", "ping")?;
        let (id, _, key) = st.outgoing().pop().unwrap();
        let nonce = key.unwrap().split(':').next_back().unwrap().to_string();
        assert!(st.away_choice(&format!("a:{id}:{nonce}")).is_err());
        assert!(st.away_choice(&format!("21:30:{id}:{nonce}")).is_err());
        st.away_choice(&format!("back:{id}:{nonce}"))?;
        assert!(st.away_choice(&format!("now:{id}:{nonce}")).is_err());
        let nonce = &st.phone.queued[&id].nonce;
        let callback = format!("tomorrow:{id}:{nonce}");
        st.away_choice(&callback)?;
        assert_eq!(st.config.settings.back, "09:00");
        assert!(st.away_choice(&callback).is_err());
        assert!(st.phone.queued.contains_key(&id));
        drop(st);
        fs::remove_dir_all(home)?;
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Reminder {
    peer: String,
    epoch: String,
    kind: String,
    /// Kept back by a prayer window; offered to the phone when it ends.
    #[serde(default)]
    held: bool,
    #[serde(skip)]
    nonce: String,
    #[serde(skip)]
    until: u64,
    #[serde(skip)]
    presets: bool,
}
impl State {
    pub(super) fn queue(&mut self, peer: &str, kind: &str) -> Result<()> {
        ensure!(label(kind).is_some());
        let p = &mut self.phone;
        p.queued.retain(|_, r| {
            self.peers
                .get(&r.peer)
                .is_some_and(|v| !v.revoked && v.epoch == r.epoch)
        });
        ensure!(
            p.queued.len() < 32 && p.queued.values().filter(|r| r.peer == peer).count() < 4,
            "full inbox"
        );
        let id = hex::encode(&random()[..10]);
        let nonce = hex::encode(&random()[..16]);
        let mut next = p.queued.clone();
        let cfg = &self.config.settings;
        let snoozed = self.peers[peer].snoozed_until > now();
        let phone = cfg.notify && p.owner.is_some() && p.modes.get(peer).is_none_or(|m| m != "off");
        let digest = cfg.digest || p.modes.get(peer).is_some_and(|m| m == "digest");
        let held = phone && !digest && !snoozed && cfg.prayer.held(now()).is_some();
        next.insert(
            id.clone(),
            Reminder {
                held,
                peer: peer.into(),
                epoch: self.peers[peer].epoch.clone(),
                kind: kind.into(),
                nonce: nonce.clone(),
                until: now() + 600,
                presets: false,
            },
        );
        self.store.save_reminders(&next)?;
        p.queued = next;
        if snoozed || held {
            return Ok(());
        }
        let rate = p.rates.entry(peer.into()).or_default();
        if rate.0 != now() / 60 {
            *rate = (now() / 60, 0);
        }
        if phone && !cfg.quiet() {
            if digest {
                let d = p.digest.entry(peer.into()).or_insert((now() / 3600, 0));
                d.1 = d.1.saturating_add(1);
            } else if rate.1 < cfg.rate {
                rate.1 += 1;
                p.prompts.push(away_prompt(&id, &self.peers[peer].alias, &nonce));
            }
        }
        Ok(())
    }
    fn away_choice(&mut self, data: &str) -> Result<()> {
        let mut parts = data.split(':');
        let (Some(action), Some(id), Some(n), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            bail!("bad callback")
        };
        let r = self.phone.queued.get_mut(id).ok_or(anyhow!("expired"))?;
        ensure!(
            self.config.settings.notify
                && !n.is_empty()
                && r.nonce == n
                && r.until > now()
                && self
                    .peers
                    .get(&r.peer)
                    .is_some_and(|v| !v.revoked && v.epoch == r.epoch)
        );
        if !r.presets && action == "back" {
            r.presets = true;
            r.nonce = hex::encode(&random()[..16]);
            self.phone.prompts.push((
                id.into(),
                "Back at…".into(),
                Some(format!("time:{id}:{}", r.nonce)),
            ));
            return Ok(());
        }
        use settings::Presence::*;
        let (status, back, reply) = match (r.presets, action) {
            (false, "now") => (Available, String::new(), wire::Reply::Coming),
            (false, "no") => (Away, String::new(), wire::Reply::NotToday),
            (true, "30" | "60" | "tonight" | "tomorrow") => {
                let t = settings::preset(action)?;
                (Away, t.clone(), wire::Reply::Later(t))
            }
            _ => bail!("bad choice"),
        };
        self.send_presence(id, status, back, reply)
    }
    fn send_presence(
        &mut self,
        id: &str,
        status: settings::Presence,
        back: String,
        reply: wire::Reply,
    ) -> Result<()> {
        let r = &self.phone.queued[id];
        let peer = r.peer.clone();
        let epoch = r.epoch.clone();
        if !matches!(reply, wire::Reply::Coming) {
            self.presence(status, back)?;
        }
        self.phone.queued.get_mut(id).unwrap().nonce.clear();
        self.store.record("status reply", json!([peer, reply]))?;
        self.phone
            .outbox
            .push((peer, epoch, serde_json::to_string(&reply)?));
        Ok(())
    }
}

impl Phone {
    pub(super) fn needs(&self, peers: &HashMap<String, Peer>) -> Vec<(String,String,bool)> {
        self.requests.iter().map(|(id,r)|(id.clone(),r.peer.clone(),r.kind=="ping"))
            .chain(self.queued.iter().filter(|(_,r)|peers.get(&r.peer).is_some_and(|p| !p.revoked && p.epoch==r.epoch && p.snoozed_until<=now())).map(|(id,r)|(id.clone(),r.peer.clone(),r.kind=="ping"))).collect()
    }
}
