//! How two friends reach each other. Each PC makes one choice, invites carry it, and Kinlink says so when
//! two choices cannot meet. It is a description only: the pinned identity decides who is who, never this.
use super::*;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// Addresses in one invite or remembered for one friend.
const MAX_ADDRS: usize = 4;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Via {
    /// The free relays run by n0, the makers of iroh.
    Public,
    /// One relay both friends use.
    Own(String),
    /// Straight across the local network, no relay.
    Lan(Vec<Ipv4Addr>),
}
/// Private IPv4 only. Debug builds also take loopback, so tests need no real network.
pub(crate) fn local_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_link_local() || (cfg!(debug_assertions) && a.is_loopback()),
        IpAddr::V6(_) => false,
    }
}
/// Where the "same network only" socket listens. Debug builds may keep it on this PC.
pub(crate) fn lan_bind() -> Ipv4Addr {
    cfg!(debug_assertions)
        .then(|| std::env::var("KINLINK_TEST_LAN_IP").ok()?.parse().ok())
        .flatten()
        .unwrap_or(Ipv4Addr::UNSPECIFIED)
}
/// True when a relay address points into a private network or at this PC itself. An honest invite rarely does.
/// A public name can still resolve to such an address; the page cannot see that, and says to ask the friend.
pub(crate) fn inside(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else { return true };
    match u.host() {
        Some(url::Host::Ipv4(a)) => {
            let [x, y, ..] = a.octets();
            a.is_private() || a.is_loopback() || a.is_link_local() || a.is_unspecified() || (x == 100 && (64..128).contains(&y))
        }
        Some(url::Host::Ipv6(a)) => {
            a.is_loopback() || a.is_unspecified() || a.is_unique_local() || a.is_unicast_link_local() || a.to_ipv4_mapped().is_some()
        }
        Some(url::Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            !d.contains('.') || [".local", ".localhost", ".lan", ".home", ".internal", ".home.arpa"].iter().any(|e| d.ends_with(e))
        }
        None => true,
    }
}
impl Via {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Own(_) => "own",
            Self::Lan(_) => "lan",
        }
    }
    /// From an invite: a stranger wrote it, so only addresses the owner could have typed get through.
    pub(crate) fn validate(&self) -> Result<()> {
        match self {
            Self::Public => {}
            Self::Own(url) => {
                settings::relay_url(url)?;
            }
            Self::Lan(ips) => ensure!(
                ips.len() <= MAX_ADDRS && ips.iter().all(|ip| local_ip(&IpAddr::V4(*ip))),
                "invalid address"
            ),
        }
        Ok(())
    }
    pub(crate) fn meets(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Own(a), Self::Own(b)) => a.trim_end_matches('/') == b.trim_end_matches('/'),
            _ => self.kind() == other.kind(),
        }
    }
    pub(crate) fn view(&self) -> Value {
        let url = if let Self::Own(u) = self { Some(u) } else { None };
        json!({"kind":self.kind(),"url":url,"local":url.is_some_and(|u| inside(u))})
    }
}
/// The relay a friends' beta is built with. Such builds leave it out of invites: older versions refuse
/// fields they do not know, and everyone in that beta already uses it.
fn built_in() -> Option<Via> {
    option_env!("KINLINK_RELAY_URL")
        .filter(|u| !u.is_empty())
        .map(|u| Via::Own(u.into()))
}
impl State {
    /// This PC's choice, or None while there is none. An own relay counts from the moment it is saved,
    /// because it only switches on after the first pairing.
    pub(crate) fn via(&self) -> Option<Via> {
        if let Ok(url) = std::fs::read_to_string(self.home.join("pending-relay")) {
            return Some(Via::Own(url));
        }
        self.via_of(&self.config.relay)
    }
    /// The same for a choice in the words of config.json.
    pub(crate) fn via_of(&self, relay: &str) -> Option<Via> {
        match relay {
            "disabled" => None,
            "n0" => Some(Via::Public),
            "lan" => Some(Via::Lan(self.lan_ips())),
            own => own
                .strip_prefix("self_hosted(")
                .and_then(|u| u.strip_suffix(')'))
                .map(|u| Via::Own(u.into())),
        }
    }
    fn lan_ips(&self) -> Vec<Ipv4Addr> {
        let Some(ep) = self.endpoints.as_ref().map(|e| e.borrow().clone()) else {
            return vec![];
        };
        let mut ips: Vec<_> = ep
            .addr()
            .ip_addrs()
            .filter(|a| local_ip(&a.ip()))
            .filter_map(|a| if let IpAddr::V4(ip) = a.ip() { Some(ip) } else { None })
            .collect();
        ips.sort();
        ips.dedup();
        ips.truncate(MAX_ADDRS);
        ips
    }
    /// What goes into an invite or a response.
    pub(crate) fn announce(&self) -> Result<Option<Via>> {
        let mine = self.via();
        if let Some(Via::Lan(ips)) = &mine {
            ensure!(!ips.is_empty(), "no local network");
        }
        Ok(mine.filter(|v| built_in().is_none_or(|b| !v.meets(&b))))
    }
    /// Both choices side by side. `match` is null when either side has not said.
    pub(crate) fn compare(&self, theirs: Option<&Via>) -> Value {
        let theirs = theirs.cloned().or_else(built_in);
        let mine = self.via();
        // A friend who chose something cannot reach a PC that has no choice yet.
        let fits = match (&mine, &theirs) {
            (Some(a), Some(b)) => Some(a.meets(b)),
            (None, Some(_)) => Some(false),
            _ => None,
        };
        json!({"mine":mine.map(|v| v.view()),"theirs":theirs.map(|v| v.view()),"match":fits})
    }
    /// False only when both choices are known and cannot meet. The friend may have changed theirs since.
    pub(crate) fn may_reach(&self, id: &str) -> bool {
        match (self.via(), self.peers.get(id).and_then(|p| p.via.as_ref())) {
            (Some(a), Some(b)) => a.meets(b),
            _ => true,
        }
    }
    /// A connection with a paired friend worked, so both choices meet. On a local network this is also how
    /// a friend's new address is learned: only from a connection that proved the pinned identity.
    pub(crate) fn met(&mut self, id: &str, from: Option<SocketAddr>) -> Result<()> {
        let Some(old) = self.peers.get(id).filter(|p| p.real()) else {
            return Ok(());
        };
        let mut next = old.clone();
        match (self.via(), &old.via) {
            (Some(Via::Lan(_)), known) => {
                let mut ips = if let Some(Via::Lan(ips)) = known { ips.clone() } else { vec![] };
                if let Some(SocketAddr::V4(a)) = from.filter(|a| local_ip(&a.ip())) {
                    ips.retain(|ip| ip != a.ip());
                    ips.insert(0, *a.ip());
                    ips.truncate(MAX_ADDRS);
                    next.port = a.port();
                }
                next.via = Some(Via::Lan(ips));
            }
            (Some(mine), known) if known.as_ref().is_none_or(|v| !v.meets(&mine)) => next.via = Some(mine),
            _ => return Ok(()),
        }
        if next.via != old.via || next.port != old.port {
            // A new port with every connection must not mean a write to disk with every connection.
            if self.charge(format!("address:{id}"), 2) {
                self.store.save(id, &next)?;
            }
            self.peers.insert(id.into(), next);
        }
        Ok(())
    }
}
/// This PC's choice as it was before a friend's code changed it. It is written down first, so even a crash in the
/// middle of a pairing cannot leave a stranger's relay behind.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Before {
    relay: String,
    pending: Option<String>,
}
const BEFORE: &str = "choice-before.json";
/// A choice taken from a code lives as long as that exchange. It becomes the owner's own when they accept the
/// friend. Every other end puts the earlier one back: Reject, a bad receipt, wrong digits, the time limit, a new
/// invite, a code that could not be used, or a restart.
#[derive(Default)]
pub(crate) struct Trial {
    before: Option<Before>,
    busy: bool,
}
pub(crate) fn set_pending(home: &Path, url: Option<&str>) -> Result<()> {
    let file = home.join("pending-relay");
    match url {
        Some(u) => Ok(std::fs::write(file, u)?),
        None => gone(&file),
    }
}
fn gone(file: &Path) -> Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
/// Before the service opens for business: an exchange that a stop cut short is over. True when there was one.
pub(crate) fn recover(home: &Path, config: &mut Config) -> Result<bool> {
    let file = home.join(BEFORE);
    if !file.exists() {
        return Ok(false);
    }
    let before: Before = outside::json(&std::fs::read(&file)?)?;
    config.relay = before.relay;
    let tmp = home.join("settings.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&config)?)?;
    std::fs::rename(tmp, home.join("config.json"))?;
    set_pending(home, before.pending.as_deref())?;
    gone(&file)?;
    Ok(true)
}
impl State {
    /// The present choice is the owner's own from here on.
    pub(crate) fn keep_choice(&mut self) -> Result<()> {
        self.trial.before = None;
        gone(&self.home.join(BEFORE))
    }
    pub(crate) fn choice_on_trial(&self) -> bool {
        self.trial.before.is_some()
    }
    /// Notes the present choice and says what to change for this code, if anything.
    fn try_choice(&mut self, code: &str) -> Result<Option<(String, Option<String>)>> {
        self.pair.expire();
        ensure!(!self.trial.busy && !self.pair.waiting(), "confirmation pending");
        let mine = self.via();
        let Some(theirs) = self.via_in(code)?.filter(|t| mine.is_none_or(|m| !m.meets(t))) else {
            return Ok(None);
        };
        if self.trial.before.is_none() {
            let before = Before {
                relay: self.config.relay.clone(),
                pending: std::fs::read_to_string(self.home.join("pending-relay")).ok(),
            };
            let tmp = self.home.join("choice-before.tmp");
            std::fs::write(&tmp, serde_json::to_vec(&before)?)?;
            std::fs::rename(tmp, self.home.join(BEFORE))?;
            self.trial.before = Some(before);
        }
        Ok(Some(self.config_for(theirs)))
    }
    /// What `settings::switch` needs to take up a way of connecting.
    pub(crate) fn config_for(&self, via: Via) -> (String, Option<String>) {
        match via {
            Via::Public => ("n0".into(), None),
            Via::Lan(_) => ("lan".into(), None),
            // Before the first pairing it waits, as an own relay always does.
            Via::Own(u) if self.peers.values().any(Peer::real) => (format!("self_hosted({u})"), None),
            Via::Own(u) => ("disabled".into(), Some(u)),
        }
    }
}
/// Whatever happens to the request, the next one can start.
struct Busy<'a>(&'a Shared);
impl<'a> Busy<'a> {
    fn new(s: &'a Shared, st: &mut State) -> Self {
        st.trial.busy = true;
        Self(s)
    }
}
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap().trial.busy = false;
    }
}
/// Uses a friend's code together with the way of connecting it names, which the owner has just approved.
pub(crate) async fn join(s: &Shared, code: &str) -> Result<Value> {
    let (busy, choice) = {
        let mut st = s.lock().unwrap();
        let choice = st.try_choice(code)?;
        (Busy::new(s, &mut st), choice)
    };
    let switched = match choice {
        Some((relay, pending)) => settings::switch(s, relay, pending).await,
        None => Ok(()),
    };
    let used = switched.and_then(|()| s.lock().unwrap().redeem(code));
    drop(busy);
    settle(s).await;
    used
}
/// Puts the owner's earlier choice back once no exchange is open any more. If it can't, the next second tries again.
pub(crate) async fn settle(s: &Shared) {
    let (busy, before) = {
        let mut st = s.lock().unwrap();
        st.pair.expire();
        if st.trial.busy || st.pair.waiting() {
            return;
        }
        let Some(before) = st.trial.before.clone() else { return };
        (Busy::new(s, &mut st), before)
    };
    if settings::switch(s, before.relay, before.pending).await.is_ok() {
        let mut st = s.lock().unwrap();
        let _ = st.keep_choice();
        let _ = st.store.record("connection choice put back", ());
    }
    drop(busy);
}
#[cfg(test)]
mod tests;
