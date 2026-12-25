//! Where this PC stands with each friend: whether they answer, whether they trust this PC, how far their clock is off.
//! The window asks when the owner looks at a page that shows it, never on its own.
use super::*;
use std::time::{Duration, Instant};

/// What the last contact, or the last try, said. Kept in memory only.
#[derive(Default)]
pub(super) struct Look {
    at: u64,
    /// Why the last try failed. None when the friend was there.
    failed: Option<Reason>,
    /// Their program is from before 0.7.1.
    old: bool,
    /// Whether they set this PC to Trusted, as far as they said.
    trusts: Option<bool>,
    /// Between the question and the answer.
    ms: Option<u64>,
    /// Their clock minus ours, in seconds.
    clock: Option<i64>,
    /// The kinds of agents they run in Orca, if they chose to say so.
    works: Option<Vec<String>>,
}
/// A friend counts as there for this long after the last sign of them. The page asks again every 30 seconds.
const FRESH: u64 = 75;
impl Look {
    pub(super) fn view(&self) -> Value {
        json!({"at":self.at,"why":self.failed.map(Reason::code),"old":self.old,"trusts":self.trusts,"ms":self.ms,"clock":self.clock,"works":self.works})
    }
}
/// There, but not able to do this. Everything else means nobody was reached.
fn there(r: Reason) -> bool {
    use Reason::*;
    matches!(r, NotTrustedByMe | NotTrustedByFriend | ClockOff | SessionOpen | BadText | FriendOutdated | Timeout | Unknown)
}
impl State {
    pub(super) fn online(&self, id: &str) -> bool {
        let look = self.looks.get(id);
        // A connection that broke without a word looks open for half a minute. The last try knows better.
        look.is_none_or(|l| l.failed.is_none())
            && (look.is_some_and(|l| l.at > 0 && now().saturating_sub(l.at) < FRESH)
                || self.links.values().any(|c| c.close_reason().is_none() && c.remote_id().to_string() == id))
    }
    fn look_at(&mut self, id: &str) -> Option<&mut Look> {
        self.peers.get(id).filter(|p| p.real())?;
        Some(self.looks.entry(id.into()).or_default())
    }
    pub(super) fn reached(&mut self, id: &str, old: bool, waited: Option<Duration>, trusts: Option<bool>) {
        let Some(l) = self.look_at(id) else { return };
        (l.at, l.failed, l.old) = (now(), None, old);
        l.trusts = trusts.or(if old { None } else { l.trusts });
        l.ms = waited.map(|w| w.as_millis() as u64).or(l.ms);
        // They may have been missing. What waits for them can go now.
        majlis::hurry(self, id);
    }
    pub(super) fn missed(&mut self, id: &str, why: Reason) {
        let Some(l) = self.look_at(id) else { return };
        l.at = now();
        l.failed = (!there(why)).then_some(why);
        match why {
            Reason::NotTrustedByFriend => l.trusts = Some(false),
            Reason::FriendOutdated => (l.old, l.trusts) = (true, None),
            _ => {}
        }
    }
    pub(super) fn compare_clock(&mut self, id: &str, theirs: u64) {
        if let Some(l) = self.look_at(id) {
            l.clock = Some((theirs as i64).saturating_sub(now() as i64));
        }
    }
    /// The clock differences seen so far.
    pub(super) fn clocks(&self) -> Vec<i64> {
        self.looks.iter().filter(|(id, _)| self.peers.get(*id).is_some_and(Peer::real)).filter_map(|(_, l)| l.clock).collect()
    }
    /// What this PC tells a friend about its agents: nothing, unless the owner turned it on, and never to a stranger.
    pub(super) fn told(&self, id: &str, new: bool) -> Option<Vec<String>> {
        #[cfg(windows)]
        if new && self.peers.get(id).is_some_and(|p| p.real() && p.trust >= Trust::Friend) {
            return board::link::told(&self.home);
        }
        #[cfg(not(windows))]
        let _ = (id, new);
        None
    }
    pub(super) fn heard_of_tools(&mut self, id: &str, works: Option<Vec<String>>) {
        #[cfg(windows)]
        if let Some(l) = self.look_at(id) {
            l.works = works.map(board::link::known);
        }
        #[cfg(not(windows))]
        let _ = (id, works);
    }
    /// A friend asks to be trusted. It becomes a question on the Friends page, once, and nothing else.
    pub(super) fn trust_asked(&mut self, id: &str) -> Result<()> {
        let p = &self.peers[id];
        if p.trust < Trust::Trusted && p.asked == 0 && p.quiet <= now() {
            let next = Peer { asked: now(), ..p.clone() };
            self.store.save(id, &next)?;
            self.peers.insert(id.into(), next);
        }
        Ok(())
    }
    /// "Not now". The friend isn't told, and the same question stays away for a day.
    pub(super) fn trust_later(&mut self, who: &str) -> Result<Value> {
        let id = self.resolve(who)?;
        let next = Peer { asked: 0, quiet: now() + 86400, ..self.peers[&id].clone() };
        self.store.save(&id, &next)?;
        self.peers.insert(id, next);
        Ok(json!(true))
    }
}
async fn ask(ep: &Endpoint, s: &Shared, id: &str) -> Result<Value> {
    let said = wire::dial(ep, s, &["standing".into(), id.into()]).await;
    // The first contact with an older friend: they can't be asked that, but a pairing counts only once they answered.
    let first = !s.lock().unwrap().peers.get(id).is_some_and(|p| p.social.met());
    if first && said.as_ref().is_err_and(|e| reason::of(e) == Reason::FriendOutdated) {
        wire::dial(ep, s, &["capabilities".into(), id.into()]).await?;
    }
    said
}
/// Waits a little for this PC's relay, which may just be connecting. True where there is no relay in the choice.
pub(super) async fn relay_ready(ep: &Endpoint, s: &Shared) -> bool {
    if matches!(s.lock().unwrap().config.relay.as_str(), "disabled" | "lan") {
        return true;
    }
    let start = Instant::now();
    while !wire::relay_up(ep) {
        if start.elapsed() > Duration::from_secs(12) {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    true
}
pub(super) async fn window(ep: &Endpoint, s: &Shared, a: &[String]) -> Result<Value> {
    let (id, relay) = {
        let st = s.lock().unwrap();
        (st.resolve(&a[1])?, !matches!(st.config.relay.as_str(), "disabled" | "lan"))
    };
    let view = |s: &Shared| {
        let st = s.lock().unwrap();
        json!({"online":st.online(&id),"met":st.peers[&id].social.met_or_unknown(),"look":st.looks.get(&id).map(Look::view)})
    };
    match a[0].as_str() {
        // The answer is what counts here, also when there is none.
        "look" => {
            let _ = ask(ep, s, &id).await;
            Ok(view(s))
        }
        "ask-trust" => wire::dial(ep, s, &["ask-trust".into(), id.clone()]).await.map(|_| json!(true)),
        "test" => {
            let mut steps = vec![];
            let mut step = |name: &str, ok: bool, ms: Option<u64>| steps.push(json!({"step":name,"ok":ok,"ms":ms}));
            let t = Instant::now();
            if relay {
                let up = relay_ready(ep, s).await;
                step("relay", up, up.then(|| t.elapsed().as_millis() as u64));
                if !up {
                    return Ok(json!({"steps":steps,"why":Reason::RelayUnreachable.code()}));
                }
            }
            let said = ask(ep, s, &id).await;
            let why = said.as_ref().err().map(reason::of);
            // An older friend can't be asked. That the connection stands is the answer then.
            let old = why == Some(Reason::FriendOutdated);
            step("friend", why.is_none_or(there), None);
            if why.is_none_or(there) {
                let v = view(s);
                step("answer", why.is_none() || old, v["look"]["ms"].as_u64().filter(|_| why.is_none()));
            }
            Ok(json!({"steps":steps,"why":why.filter(|_| !old).map(Reason::code),"old":old,"look":view(s)["look"]}))
        }
        _ => bail!("invalid command"),
    }
}
#[cfg(all(test, windows))]
mod tests;
