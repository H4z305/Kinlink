// Style only: Rust 1.100 suggests as_chunks for every fixed-size chunk. The media and capture code stays as reviewed.
#![allow(clippy::chunks_exact_to_as_chunks)]
use anyhow::{Result, anyhow, bail, ensure};
use reason::Reason;
use iroh::{Endpoint, EndpointId, SecretKey, endpoint::Connection};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg(windows)]
pub mod ais;
#[cfg(windows)]
pub mod board;
pub mod doctor;
mod feedback;
pub mod majlis;
pub mod project;
pub mod media;
pub mod github;
pub mod ipc;
pub mod mcp;
mod knock;
mod names;
mod pair;
pub mod host;
pub mod practice;
mod quota;
mod reach;
mod reason;
mod standing;
mod review;
mod bundle;
mod calendar;
mod prayer;
pub mod things;
mod tile;
#[cfg(windows)]
pub mod sandbox;
mod settings;
mod shelf;
mod social;
mod storage;
mod switch;
pub mod suggest;
pub mod telegram;
pub mod update;
pub mod usage;
pub use kinlink_notifier::outside;
mod voice;
mod wire;
#[cfg(all(test, windows))]
mod hardening;
const fn set(value: Option<&str>) -> bool {
    match value {
        Some(v) => !v.is_empty(),
        None => false,
    }
}
const fn on_workers_dev(value: Option<&str>) -> bool {
    let (Some(v), end) = (value, b".workers.dev") else { return false };
    let v = v.as_bytes();
    let mut i = 0;
    while i + end.len() <= v.len() {
        let mut n = 0;
        while n < end.len() && v[i + n].to_ascii_lowercase() == end[n] {
            n += 1;
        }
        if n == end.len() {
            return true;
        }
        i += 1;
    }
    false
}
/// The developer's own circle, whose builds come with a relay. Set when the app is built.
const FRIENDS: bool = set(option_env!("KINLINK_FRIENDS"));
pub const BETA: bool = FRIENDS || set(option_env!("KINLINK_FEEDBACK_TO"));
// Nothing in a public build may lead to the developer, except the GitHub page the user opens.
const _: () = {
    let public = set(option_env!("KINLINK_REPO_URL"));
    assert!(!(public && set(option_env!("KINLINK_FEEDBACK_TO"))), "a build with the public page cannot pin feedback to a PC");
    assert!(
        FRIENDS || !(public && (set(option_env!("KINLINK_RELAY_URL")) || on_workers_dev(option_env!("KINLINK_FEED_URL")))),
        "a public build cannot have a built-in relay or a private feed"
    );
};
fn owned(home: &Path) -> Result<Shared> {
    owners()
        .lock()
        .unwrap()
        .get(home)
        .and_then(|w| w.upgrade())
        .ok_or(anyhow!("service unavailable"))
}
pub use names::known_form;
pub use reason::code as reason;
pub use social::chime_waiting;
pub use storage::init;
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(default)]
    settings: settings::Settings,
    // Older profiles carried this boolean. Ignore it and omit it on the next save.
    #[serde(default, rename = "auto_send_circle_queries", skip_serializing)]
    _legacy_auto: bool,
    port: u16,
    relay: String,
    retention_seconds: u64,
    invite_seconds: u64,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    Stranger,
    Friend,
    Trusted,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Peer {
    #[serde(default)]
    social: social::History,
    pub alias: String,
    pub trust: Trust,
    pub epoch: String,
    pub revoked: bool,
    #[serde(default)]
    snoozed_until: u64,
    port: u16,
    commit: String,
    /// How this friend connects, as far as we know. Older pairings have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    via: Option<reach::Via>,
    /// The practice friend of the first-friend tour. It never counts as a friend and never outlives a restart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    practice: bool,
    /// When this friend asked to be trusted, until the owner answers. 0 for never.
    #[serde(default, skip_serializing_if = "zero")]
    asked: u64,
    /// The owner said "Not now": such questions stay quiet until then.
    #[serde(default, skip_serializing_if = "zero")]
    quiet: u64,
}
fn zero(n: &u64) -> bool {
    *n == 0
}
impl Peer {
    /// A paired person, as opposed to a revoked one or the practice friend.
    fn real(&self) -> bool {
        !self.revoked && !self.practice
    }
}
struct State {
    calendar: calendar::Calendar,
    social: social::Runtime,
    dev_owner: bool,
    endpoints: Option<tokio::sync::watch::Sender<Endpoint>>,
    /// Set while the tour runs: the practice friend's ID, and a loopback endpoint that only dials it.
    practice: Option<(String, Endpoint)>,
    stop: Arc<tokio::sync::Notify>,
    making: host::make::Progress,
    phone: telegram::Phone,
    media: media::Media,
    voice: voice::Voice,
    inbox: mcp::Inbox,
    home: PathBuf,
    shelf: shelf::Shelf,
    reviews: review::Reviews,
    id: String,
    sign: SecretKey,
    joint: majlis::Room,
    rt: wire::redteam::Owner,
    fb: feedback::Hold,
    #[cfg(feature = "redteam-friend")]
    friend_mode: bool,
    #[cfg(feature = "redteam-friend")]
    frt: wire::redteam::Friend,
    config: Config,
    store: storage::Store,
    peers: HashMap<String, Peer>,
    pair: pair::Pairing,
    trial: reach::Trial,
    links: HashMap<usize, Connection>,
    completed: std::collections::HashSet<usize>,
    rates: HashMap<String, (u64, u32)>,
    /// How long each friend's project messages have held this state in the running minute.
    held: HashMap<String, (u64, std::time::Duration)>,
    /// Messages taken in lately, by their ID, until their time has passed. None is taken twice, on any connection.
    heard: HashMap<String, u64>,
    /// What this PC last learned of each friend. Not kept over a restart.
    looks: HashMap<String, standing::Look>,
}
type Shared = Arc<Mutex<State>>;
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        .saturating_add_signed(wrong_clock())
}
/// Debug builds can run with a clock that is wrong by some seconds, as two PCs at two homes do.
fn wrong_clock() -> i64 {
    static BY: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *BY.get_or_init(|| cfg!(debug_assertions).then(|| std::env::var("KINLINK_TEST_CLOCK").ok()?.parse().ok()).flatten().unwrap_or(0))
}
fn random() -> [u8; 32] {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).expect("OS entropy");
    bytes
}
pub fn args() -> Result<(PathBuf, Vec<String>)> {
    let mut a = std::env::args().skip(1);
    ensure!(a.next().as_deref() == Some("--home"), "expected --home DIR");
    Ok((a.next().ok_or(anyhow!("missing home"))?.into(), a.collect()))
}
impl State {
    fn resolve(&self, name: &str) -> Result<String> {
        self.peers
            .iter()
            .find(|(id, p)| !p.revoked && (id.as_str() == name || p.alias == name))
            .map(|(id, _)| id.clone())
            .ok_or(anyhow!("unknown or revoked peer"))
    }
    /// Shared projects stay as a copy to read, unless the owner chose to delete them.
    fn revoke(&mut self, name: &str, notice: Option<&String>, delete: bool) -> Result<Value> {
        let id = self.resolve(name)?;
        let mut p = self.peers[&id].clone();
        // Nothing was ever exchanged with this one, so there is nothing to block. The two may simply try again.
        let shared: u64 = self.store.db.query_row("SELECT count(*) FROM projects WHERE peer=?", [&id], |r| r.get(0))?;
        if notice.is_none() && p.real() && !p.social.met() && shared == 0 {
            self.store.forget(&id)?;
            self.store.record("pairing given up", &id)?;
            self.peers.remove(&id);
            self.looks.remove(&id);
            self.links.retain(|_, c| c.remote_id().to_string() != id || { c.close(0u32.into(), b""); false });
            return Ok(json!({"revoked":id,"closed":0}));
        }
        if let Some(secret) = notice {
            ensure!(
                p.commit == pair::commitment(&id, &self.id, &p.epoch, secret),
                "invalid notice"
            )
        }
        p.revoked = true;
        p.social = Default::default();
        self.store.record("revoked", &id)?;
        self.store.save(&id, &p)?;
        project::unpaired(&self.home, &self.store, &id, delete)?;
        self.peers.insert(id.clone(), p);
        let count = self.links.len();
        self.links.retain(|_, c| {
            if c.remote_id().to_string() == id {
                c.close(0u32.into(), b"");
                false
            } else {
                true
            }
        });
        Ok(json!({"revoked":id,"closed":count-self.links.len()}))
    }
    fn local(&mut self, a: &[String]) -> Result<Value> {
        match a[0].as_str() {
            "social" => self.social_command(a),
            "availability" | "settings" => self.settings(a),
            "telegram" => self.telegram(&a[1..]),
            "bundle" => self.bundle(a),
            "trust" | "shelf" => self.manage(a),
            "feedback" => self.feedback(a),
            "card" => self.card(&a[1..]),
            "dev-owner" if self.dev_owner => Ok(json!(true)),
            "invite" if a.len() == 1 => self.invite(),
            "invite" if a.len() == 2 && a[1] == "5m" => self.invite_within(300),
            "redeem" if a.len() == 2 => {
                self.redeem(a[1].strip_prefix("kinlink://invite/").unwrap_or(&a[1]))
            }
            "reveal" if a.len() == 2 => self.reveal(&a[1]),
            "accept" => self.accept(&a[1..]),
            "rename" if a.len() == 3 => self.rename(&a[1], &a[2]),
            // The owner's answer to a friend who asked to be trusted. Trust itself has its own command.
            "trust-later" if a.len() == 2 => self.trust_later(&a[1]),
            "reject" if a.len() == 1 => {
                self.pair = Default::default();
                Ok(json!(true))
            }
            "volume-notices" if a.len() == 1 => {
                let ids = self.store.notices()?;
                Ok(json!(
                    ids.iter()
                        .filter_map(|id| self.peers.get(id))
                        .filter(|p| !p.revoked)
                        .map(|p| format!("{} is sending unusual volume; paused", p.alias))
                        .collect::<Vec<_>>()
                ))
            }
            "snooze" if a.len() == 3 => {
                let id = self.resolve(&a[1])?;
                let seconds = match a[2].as_str() {
                    "1h" => 3600,
                    "8h" => 28800,
                    "1d" => 86400,
                    "off" => 0,
                    _ => bail!("expected 1h, 8h, 1d or off"),
                };
                let mut peer = self.peers[&id].clone();
                // Ending early releases held reminders into the inbox, as expiry does.
                let until = if seconds == 0 { 0 } else { now() + seconds };
                peer.snoozed_until = until;
                self.store.save(&id, &peer)?;
                self.peers.insert(id.clone(), peer);
                Ok(json!({"peer":id,"until":until}))
            }
            "resume" if a.len() == 2 => {
                self.store.resume(&a[1])?;
                Ok(json!(true))
            }
            "friends" if a.len() == 1 => {
                let active = self.peers.iter().filter(|(_, p)| p.real());
                let friends = active.map(|(id, p)| {
                    let snoozed = (p.snoozed_until > now()).then_some(p.snoozed_until);
                    Ok(json!({"id":id,"alias":p.alias,"trust":p.trust,"online":self.online(id),"met":p.social.met_or_unknown(),"look":self.looks.get(id).map(standing::Look::view),"asked":p.asked > 0,"paused":self.store.paused(id)?,"manual":self.store.manual(id)?,
                        "snoozedUntil":snoozed,"activity":self.store.activity(id)?,"via":p.via.as_ref().map(reach::Via::kind),"reach":self.may_reach(id)}))
                });
                Ok(Value::Array(friends.collect::<Result<_>>()?))
            }
            "via" if a.len() == 2 => self.read_via(&a[1]),
            "pairing" if a.len() == 1 => Ok(self.pairing()),
            "switch" => self.switch_command(&a[1..]),
            "peers" => Ok(serde_json::to_value(&self.peers)?),
            "revoke" if a.len() == 4 && a[2] == "projects" && matches!(a[3].as_str(), "keep" | "delete") => {
                self.revoke(&a[1], None, a[3] == "delete")
            }
            "revoke" if (2..=3).contains(&a.len()) => self.revoke(&a[1], a.get(2), false),
            "status" => {
                self.links.retain(|_, c| c.close_reason().is_none());
                let (availability, back) = self.availability();
                Ok(
                    json!({"id":self.id,"port":self.config.port,"relay":self.config.relay,"connections":self.links.len(),"availability":availability,"back":back}),
                )
            }
            "tile" if a.len() == 1 => self.tile(),
            // The settings page's city list and today's times for choices that are not saved yet.
            "prayer" if a.len() == 2 => {
                let p: prayer::Prayer = outside::text(&a[1])?;
                p.validate()?;
                Ok(p.preview())
            }
            "quota" => quota::report(&self.home, &a[1..]),
            "mcp-request" if a.len() == 3 => self.mcp(&a[1], &a[2]),
            "preview" if a.len() == 1 => Ok(self.inbox.preview()),
            "discard" if a.len() == 2 => self.inbox.discard(&a[1]),
            "log" => self.store.log(),
            _ => bail!("invalid command"),
        }
    }
}
async fn command(ep: &Endpoint, s: &Shared, a: Vec<String>) -> Result<Value> {
    ensure!(!a.is_empty(), "empty command");
    if a[0] == "relay" {
        return settings::restart(s, &a).await;
    }
    if a.len() == 2 && a[0] == "join" {
        return reach::join(s, a[1].strip_prefix("kinlink://invite/").unwrap_or(&a[1])).await;
    }
    if a == ["knock"] {
        let said = knock::window(ep, s).await;
        reach::settle(s).await;
        return said;
    }
    if a.len() == 3 && a[0] == "switch" && matches!(a[1].as_str(), "use" | "follow") {
        return switch::apply(s, &a[1], &a[2]).await;
    }
    // A new invite ends the exchange before it, and with it a choice that came from there.
    if a[0] == "invite" && s.lock().unwrap().choice_on_trial() {
        s.lock().unwrap().pair = Default::default();
        reach::settle(s).await;
    }
    if matches!(a[0].as_str(), "media" | "voice") {
        return media::exec(ep, s, &a).await;
    }
    if a[0] == "usage" {
        let home = s.lock().unwrap().home.clone();
        return usage::command(&home, &a[1..]).await;
    }
    if a[0] == "redteam" {
        return wire::redteam::owner(ep, s, &a).await;
    }
    if a.len() == 3 && a[..2] == ["feedback", "send"] {
        return feedback::send(ep, s, &a[2]).await;
    }
    if a.len() == 2 && a[0] == "release" {
        return mcp::release(ep, s, &a[1]).await;
    }
    if matches!(a[0].as_str(), "look" | "test" | "ask-trust") && a.len() == 2 {
        return standing::window(ep, s, &a).await;
    }
    // These belong to the window alone. Tests of two separate programs have no window.
    if cfg!(debug_assertions) && matches!(a[0].as_str(), "majlis" | "project" | "board" | "things") && s.lock().unwrap().dev_owner {
        let home = s.lock().unwrap().home.clone();
        return match a[0].as_str() {
            "majlis" => Box::pin(majlis::window(&home, &a[1..])).await,
            "project" => Box::pin(project::window(&home, &a[1..])).await,
            "things" => Box::pin(things::window(&home, &a[1..])).await,
            #[cfg(windows)]
            _ => Box::pin(board::window(&home, &a[1..])).await,
            #[cfg(not(windows))]
            _ => bail!("invalid command"),
        };
    }
    if matches!(
        a[0].as_str(),
        "hop" | "ping" | "capabilities" | "query" | "fetch" | "adopt"
    ) {
        return wire::dial(ep, s, &a).await;
    }
    let result = local(s, &a);
    if matches!(a[0].as_str(), "redeem" | "reveal" | "accept" | "reject") {
        reach::settle(s).await;
    }
    result
}
fn local(s: &Shared, a: &[String]) -> Result<Value> {
    let mut state = s.lock().unwrap();
    if a.len() == 3 && a[..2] == ["circle", "ask"] {
        return state.circle("owner", &a[2]);
    }
    let result = state.local(a);
    if result.is_err() {
        state.store.record(
            "local denial",
            match a[0].as_str() {
                "redeem" | "accept" | "revoke" => &a[0],
                _ => "invalid",
            },
        )?;
    }
    result
}
type Registry = Mutex<HashMap<PathBuf, std::sync::Weak<Mutex<State>>>>;
fn owners() -> &'static Registry {
    static REGISTRY: std::sync::OnceLock<Registry> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}
pub async fn desktop(home: &Path, args: Vec<String>) -> Result<Value> {
    let state = owners()
        .lock()
        .unwrap()
        .get(home)
        .and_then(|w| w.upgrade())
        .ok_or(anyhow!("desktop service unavailable"))?;
    let ep = state
        .lock()
        .unwrap()
        .endpoints
        .as_ref()
        .unwrap()
        .borrow()
        .clone();
    command(&ep, &state, args).await
}
/// Every HTTPS request of the notifier needs this first, or it panics: reqwest is built without a provider so that it uses
/// the same one as iroh.
fn tls() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
}
/// `unpaired_relay` lets a fresh test-friend service start on its private relay before its first pairing.
pub async fn run(home: &Path, n0: bool, unpaired_relay: bool) -> Result<()> {
    tls();
    let lock = std::fs::File::create(home.join("daemon.lock"))?;
    lock.try_lock()?;
    let mut config: Config = outside::json(&std::fs::read(home.join("config.json"))?)?;
    ensure!(
        config.invite_seconds <= 600 && config.retention_seconds > 0,
        "invalid lifetime"
    );
    // The window decided about n0 from the choice that stood before this.
    let n0 = (reach::recover(home, &mut config)? && config.relay == "n0" && home.join("desktop-n0-consent").is_file()) || n0;
    config.settings.validate()?;
    let key = SecretKey::from_bytes(&storage::key(home, "identity.key")?);
    let sign = key.clone();
    let mut store = storage::Store::open(home, config.retention_seconds)?;
    store.routine_ttl = config.settings.routine_days * 86400;
    store.purge()?;
    // A tour that was cut short leaves nothing behind.
    practice::sweep(home, &store)?;
    let mut peers = store.peers()?;
    for (id, p) in peers.iter_mut().filter(|(_, p)| p.real() && !p.social.met()) {
        if p.social.recall(store.heard(id)?) {
            store.save(id, p)?;
        }
    }
    project::upgrade(&store, &key.public().to_string())?;
    if config.relay.starts_with("self_hosted(") && !unpaired_relay {
        ensure!(
            peers.values().any(Peer::real),
            "pair offline before enabling private relay"
        );
    }
    let ep = wire::bind(&config, key, n0).await?;
    if config.port == 0 && matches!(config.relay.as_str(), "disabled" | "lan") {
        config.port = ep.bound_sockets()[0].port();
        std::fs::write(
            home.join("config.json"),
            serde_json::to_vec_pretty(&config)?,
        )?;
    }
    let (sender, mut endpoints) = tokio::sync::watch::channel(ep.clone());
    let state = Arc::new(Mutex::new(State {
        calendar: Default::default(),
        social: Default::default(),
        // Only next to --home, and without decoding arguments that may not be text.
        dev_owner: cfg!(debug_assertions)
            && std::env::args_os().nth(1).is_some_and(|a| a == "--home")
            && std::env::args_os().skip(3).any(|a| a == "--dev-owner"),
        endpoints: Some(sender),
        practice: None,
        stop: Default::default(),
        making: Default::default(),
        phone: telegram::Phone::init(home, &store)?,
        media: Default::default(),
        voice: Default::default(),
        inbox: Default::default(),
        id: ep.id().to_string(),
        sign,
        joint: Default::default(),
        rt: Default::default(),
        fb: Default::default(),
        #[cfg(feature = "redteam-friend")]
        friend_mode: std::env::args().skip(3).any(|a| a == "--redteam-friend"),
        #[cfg(feature = "redteam-friend")]
        frt: Default::default(),
        home: home.into(),
        shelf: store.load_shelf()?,
        reviews: Default::default(),
        config,
        store,
        peers,
        pair: Default::default(),
        trial: Default::default(),
        links: Default::default(),
        completed: Default::default(),
        rates: Default::default(),
        held: Default::default(),
        heard: Default::default(),
        looks: Default::default(),
    }));
    owners()
        .lock()
        .unwrap()
        .insert(home.into(), Arc::downgrade(&state));
    // They end with this service, so a practice friend can close its files.
    let mut helpers = tokio::task::JoinSet::new();
    helpers.spawn(telegram::run(state.clone()));
    helpers.spawn(social::weekly(state.clone()));
    helpers.spawn(calendar::watch(state.clone()));
    let stop = state.lock().unwrap().stop.clone();
    let mut swept = false;
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
    let mut ep = ep;
    let server = ipc::listen(home, ep.clone(), state.clone());
    tokio::pin!(server);
    loop {
        tokio::select! {
            res = &mut server => return res,
            _ = endpoints.changed() => ep = endpoints.borrow_and_update().clone(),
            _ = tick.tick() => {
                swept = swept || practice::clear(home);
                let mut st = state.lock().unwrap();
                let _ = st.store.purge();
                st.pair.expire();
                majlis::tick(&mut st, &ep, &state);
                st.expire_phone();
                st.inbox.expire();
                st.publish_needs();
                st.release_chimes();
                for id in std::mem::take(&mut st.fb.outbox) {
                    let (ep, s) = (ep.clone(), state.clone());
                    tokio::spawn(async move {
                        let ok = feedback::send(&ep, &s, &id).await.is_ok();
                        let note = if ok { "Feedback sent." } else { "Feedback not sent. Open Kinlink on your PC." };
                        s.lock().unwrap().phone.note(note.into(), None);
                    });
                }
                st.links.retain(|_, c| c.close_reason().is_none());
                if st.choice_on_trial() {
                    let s = state.clone();
                    tokio::spawn(async move { reach::settle(&s).await });
                }
                voice::drain(&mut st, &ep, &state);
                for (peer, m) in std::mem::take(&mut st.media.queue) {
                    let (ep, s) = (ep.clone(), state.clone());
                    tokio::spawn(async move { media::pull_majlis(&ep, &s, &peer, m).await });
                }
                for (peer, epoch, reply) in std::mem::take(&mut st.phone.outbox) {
                    let ep = ep.clone();
                    let s = state.clone();
                    tokio::spawn(async move {
                        let args = ["notice".into(), peer, reply];
                        if wire::dial_epoch(&ep, &s, &args, Some(&epoch)).await.is_err() {
                            let _ = s.lock().unwrap().store.record("status delivery failed", &args[1]);
                        }
                    });
                }
            },
            Some(incoming) = ep.accept() => {
                let s = state.clone();
                let from = match incoming.remote_addr() {
                    iroh::endpoint::IncomingAddr::Ip(a) => Some(a),
                    _ => None,
                };
                // "Same network only" means it: a forwarded port or a public address gets no answer.
                if from.is_some_and(|a| !reach::local_ip(&a.ip())) && s.lock().unwrap().config.relay == "lan" {
                    incoming.ignore();
                    continue;
                }
                tokio::spawn(async move {
                    let Ok(c) = incoming.await else { return };
                    let _ = if c.alpn() == wire::PAIR { knock::serve(c, s).await } else { wire::serve(c, s, from).await };
                });
            },
            _ = stop.notified() => break,
            _ = tokio::signal::ctrl_c() => break
        }
    }
    ep.close().await;
    // Whoever asks for this profile from here on gets a service started after this one, never what is left of it.
    helpers.shutdown().await;
    owners().lock().unwrap().remove(home);
    Ok(())
}
