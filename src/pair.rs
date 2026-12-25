use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    id: String,
    port: u16,
    challenge: String,
    expires: u64,
    /// How the inviter connects. Absent from 0.6.1 and from friends' beta builds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    via: Option<reach::Via>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    nonce: String,
    id: String,
    port: u16,
    epoch: String,
    commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    via: Option<reach::Via>,
}
#[derive(Serialize, Deserialize)]
enum Code {
    Invite(Offer),
    Redeem(Response),
}
struct Pending {
    nonce: String,
    id: String,
    port: u16,
    epoch: String,
    sas: String,
    deadline: Instant,
    secret: String,
    remote: Option<String>,
    challenge: String,
    via: Option<reach::Via>,
    /// The response of this exchange: what the guest sends, and what the host took.
    response: String,
    /// The host's answer to it. Shown once more, and sent again if the guest didn't get it.
    receipt: Option<String>,
}
#[derive(Default)]
pub struct Pairing {
    offer: Option<(Offer, Instant, String)>,
    pending: Option<Pending>,
}

/// From using a code to comparing the digits. Copying codes by hand and starting a call takes people minutes. The digits
/// are bound to both PCs and to this one exchange, so more time gives an attacker no second guess.
const CONFIRM: Duration = Duration::from_secs(300);
impl Pairing {
    pub(super) fn inline_offer(&self, previous: &str) -> Result<bool> {
        if self.pending.is_some() {
            return Ok(false);
        }
        if let Some((offer, deadline, _)) = &self.offer
            && *deadline > Instant::now()
        {
            return Ok(code(&Code::Invite(offer.clone()))? == previous);
        }
        Ok(false)
    }
    pub(super) fn available(&self) -> bool {
        self.offer
            .as_ref()
            .is_none_or(|(_, deadline, _)| *deadline <= Instant::now())
            && self.pending.is_none()
    }
    /// A swap has started and waits for the owner to compare the digits.
    pub(super) fn waiting(&self) -> bool {
        self.pending.is_some()
    }
    /// Whether an invite is out and nobody has answered it yet.
    pub(super) fn open(&self) -> bool {
        self.pending.is_none() && self.offer.as_ref().is_some_and(|(_, deadline, _)| *deadline > Instant::now())
    }
    /// As if the time had passed.
    #[cfg(test)]
    pub(super) fn run_out(&mut self) {
        self.pending.as_mut().unwrap().deadline = Instant::now();
    }
    pub fn expire(&mut self) {
        let now = Instant::now();
        if self.pending.as_ref().is_some_and(|p| p.deadline <= now) {
            self.pending = None;
        }
    }
}
fn digest(parts: &[&str]) -> String {
    let mut h = blake3::Hasher::new_derive_key("kinlink/1 pairing");
    for p in parts {
        h.update(&(p.len() as u64).to_be_bytes())
            .update(p.as_bytes());
    }
    h.finalize().to_hex().to_string()
}
fn sas(a: &str, b: &str, challenge: &str, nonce: &str) -> Result<String> {
    let mut h = blake3::Hasher::new_derive_key("kinlink/1 invite SAS v2");
    h.update(a.parse::<EndpointId>()?.as_bytes())
        .update(b.parse::<EndpointId>()?.as_bytes())
        .update(&hex::decode(challenge)?)
        .update(&hex::decode(nonce)?);
    let v = u64::from_be_bytes(h.finalize().as_bytes()[..8].try_into()?) % 10_000_000_000;
    Ok(format!("{:05} {:05}", v / 100000, v % 100000))
}
pub fn commitment(owner: &str, other: &str, epoch: &str, secret: &str) -> String {
    digest(&["offline revoke", owner, other, epoch, secret])
}
fn valid(s: &str) -> bool {
    s.len() == 64 && hex::decode(s).is_ok()
}
fn code(c: &Code) -> Result<String> {
    Ok(hex::encode(serde_json::to_vec(c)?))
}
impl State {
    /// Reads a friend's code without using it: how they connect, next to how this PC does.
    pub(super) fn read_via(&self, input: &str) -> Result<Value> {
        Ok(self.compare(self.via_in(input)?.as_ref()))
    }
    pub(super) fn via_in(&self, input: &str) -> Result<Option<reach::Via>> {
        ensure!(input.len() <= 2048, "invalid code");
        let input = input.strip_prefix("kinlink://invite/").unwrap_or(input);
        let via = match outside::json(&hex::decode(input)?)? {
            Code::Invite(o) => o.via,
            Code::Redeem(r) => r.via,
        };
        if let Some(v) = &via {
            v.validate()?;
        }
        Ok(via)
    }
    pub fn invite(&mut self) -> Result<Value> {
        self.invite_within(self.config.invite_seconds)
    }
    /// Invites meant for groups or Telegram chats expire sooner. Never longer than the configured lifetime.
    pub fn invite_within(&mut self, seconds: u64) -> Result<Value> {
        // An invite names this PC's choice, never one that a stranger's code brought and nobody confirmed.
        ensure!(!self.choice_on_trial(), "finish the open pairing first");
        let ttl = seconds.min(self.config.invite_seconds);
        let opening = hex::encode(random());
        let o = Offer {
            id: self.id.clone(),
            port: self.config.port,
            challenge: digest(&["invite v2", &opening]),
            expires: now() + ttl,
            via: self.announce()?,
        };
        let c = code(&Code::Invite(o.clone()))?;
        self.store.record("invite issued", o.expires)?;
        self.pair = Pairing {
            offer: Some((o, Instant::now() + Duration::from_secs(ttl), opening)),
            pending: None,
        };
        Ok(json!({"invite":c}))
    }
    pub fn redeem(&mut self, input: &str) -> Result<Value> {
        ensure!(input.len() <= 2048, "invalid code");
        let secret = hex::encode(random());
        let mut out = json!({});
        let mut response = input.to_owned();
        let (id, port, challenge, remote, nonce, opening, via) =
            match outside::json(&hex::decode(input)?)? {
                Code::Invite(o) => {
                    // Their clock wrote this. The inviting PC ends the invite by its own clock, whatever this one says.
                    ensure!(o.expires <= now() + 600 + wire::SKEW, Reason::ClockOff);
                    ensure!(
                        valid(&o.challenge) && o.expires.saturating_add(wire::SKEW) > now(),
                        "expired or invalid invite"
                    );
                    ensure!(
                        self.pair
                            .pending
                            .as_ref()
                            .is_none_or(|p| p.deadline <= Instant::now()),
                        "confirmation pending"
                    );
                    let epoch = digest(&["epoch", &o.challenge]);
                    let nonce = hex::encode(random());
                    let commit = commitment(&self.id, &o.id, &epoch, &secret);
                    response = code(&Code::Redeem(Response {
                        nonce: nonce.clone(),
                        id: self.id.clone(),
                        port: self.config.port,
                        epoch,
                        commit,
                        via: self.announce()?,
                    }))?;
                    out["response"] = json!(response);
                    (o.id, o.port, o.challenge, None, nonce, None, o.via)
                }
                Code::Redeem(r) => {
                    let Some((o, deadline, opening)) = self
                        .pair
                        .offer
                        .as_ref()
                        .filter(|(o, _, _)| r.epoch == digest(&["epoch", &o.challenge]))
                    else {
                        self.store
                            .record("ALERT replay or unknown redemption", ())?;
                        bail!("replayed or unknown invite")
                    };
                    ensure!(
                        Instant::now() < *deadline && now() < o.expires,
                        "expired invite"
                    );
                    ensure!(valid(&r.commit) && valid(&r.nonce), "invalid commitment");
                    let challenge = o.challenge.clone();
                    let opening = opening.clone();
                    self.pair.offer = None;
                    (
                        r.id,
                        r.port,
                        challenge,
                        Some(r.commit),
                        r.nonce,
                        Some(opening),
                        r.via,
                    )
                }
            };
        ensure!(id.parse::<EndpointId>()?.to_string() == id && id != self.id, "invalid peer");
        // A pairing that only one side finished can be done again. One that ever worked can't be replaced by a code.
        if let Some(p) = self.peers.get(&id) {
            ensure!(!p.revoked, Reason::Blocked);
            ensure!(p.real() && !p.social.met(), Reason::AlreadyFriends);
        }
        if let Some(v) = &via {
            v.validate()?;
        }
        let epoch = digest(&["epoch", &challenge]);
        let mut digits = String::new();
        let mut receipt = None;
        if let Some(opening) = opening {
            digits = sas(&self.id, &id, &opening, &nonce)?;
            let own = commitment(&self.id, &id, &epoch, &secret);
            receipt = Some(format!("{own}.{opening}"));
            out["receipt"] = json!(receipt);
            out["sas"] = json!(digits);
            out["name"] = json!(self.name_for(&id));
        }
        self.store.record("await confirmation", &id)?;
        if self.practice.as_ref().is_none_or(|(p, _)| *p != id) {
            self.phone.pair_notice();
        }

        out["id"] = json!(id);
        self.pair.pending = Some(Pending {
            id,
            port,
            epoch,
            nonce,
            sas: digits,
            deadline: Instant::now() + CONFIRM,
            secret,
            remote,
            challenge,
            via,
            response,
            receipt,
        });
        Ok(out)
    }
    /// Where the exchange stands. The page asks, because the friend's Kinlink may have answered by itself.
    pub(super) fn pairing(&mut self) -> Value {
        self.pair.expire();
        let left = |end: Instant| end.saturating_duration_since(Instant::now()).as_secs();
        match &self.pair.pending {
            Some(p) if !p.sas.is_empty() => {
                json!({"stage":"compare","id":p.id,"sas":p.sas,"name":self.name_for(&p.id),"receipt":p.receipt,"left":left(p.deadline)})
            }
            Some(p) => json!({"stage":"waiting","id":p.id,"response":p.response,"left":left(p.deadline)}),
            None if self.pair.open() => json!({"stage":"invited"}),
            None => json!({"stage":"none"}),
        }
    }
    /// The friend's Kinlink brings the response itself. `from` is who the connection proved to be.
    pub(super) fn knocked(&mut self, from: &str, response: &str) -> Result<String> {
        ensure!(response.len() <= 2048, "invalid code");
        if let Some(p) = self.pair.pending.as_ref().filter(|p| p.id == from && p.response == response) {
            return p.receipt.clone().ok_or(anyhow!("invalid stage"));
        }
        // Checked before anything is used up or written down: nobody but the holder of this invite gets further.
        let Code::Redeem(r) = outside::json(&hex::decode(response)?)? else { bail!("not a response") };
        ensure!(r.id == from && self.pair.open(), "not expected");
        let mine = self.pair.offer.as_ref().is_some_and(|(o, _, _)| r.epoch == digest(&["epoch", &o.challenge]));
        ensure!(mine, "not expected");
        self.redeem(response)?;
        self.pair.pending.as_ref().and_then(|p| p.receipt.clone()).ok_or(anyhow!("invalid stage"))
    }
    /// For the guest: where the inviter is, and what to bring there.
    pub(super) fn knock(&self) -> Result<(iroh::EndpointAddr, String)> {
        let p = self.pair.pending.as_ref().filter(|p| p.remote.is_none()).ok_or(anyhow!("no pending pair"))?;
        ensure!(p.via.is_some() && self.config.relay != "disabled", Reason::DifferentConnection);
        Ok((self.address(&p.id, p.via.as_ref(), p.port, false)?, p.response.clone()))
    }
    /// The receipt belongs to this very exchange, not to one that started while it was on its way.
    pub(super) fn knock_answered(&mut self, response: &str, receipt: &str) -> Result<Value> {
        ensure!(self.pair.pending.as_ref().is_some_and(|p| p.response == response), "expired");
        self.reveal(receipt)
    }
    /// A short name that nobody has or had, so that accepting it can't fail. The owner may type another one.
    fn name_for(&self, id: &str) -> String {
        if let Some(p) = self.peers.get(id) {
            return p.alias.clone();
        }
        let free = |n: &String| !self.peers.values().any(|p| p.alias == *n);
        std::iter::once("friend".to_owned()).chain((2..).map(|n| format!("friend-{n}"))).find(free).unwrap_or_default()
    }
    pub fn reveal(&mut self, receipt: &str) -> Result<Value> {
        let mut p = self.pair.pending.take().ok_or(anyhow!("no pending pair"))?;
        ensure!(
            p.remote.is_none() && Instant::now() < p.deadline,
            "invalid stage"
        );
        let (remote, opening) = receipt.split_once('.').ok_or(anyhow!("receipt required"))?;
        ensure!(
            valid(remote) && valid(opening) && digest(&["invite v2", opening]) == p.challenge,
            "bad receipt"
        );
        p.sas = sas(&p.id, &self.id, opening, &p.nonce)?;
        p.remote = Some(remote.into());
        let result = json!({"id":p.id,"sas":p.sas,"name":self.name_for(&p.id)});
        self.pair.pending = Some(p);
        Ok(result)
    }
    pub fn accept(&mut self, args: &[String]) -> Result<Value> {
        // A name that can't be used costs nothing: the digits were compared, and the owner types another one.
        let who = self.pair.pending.as_ref().map(|p| p.id.clone());
        let alias = &self.new_name(args.get(1).map_or("", String::as_str), who.as_deref())?;
        let p = self.pair.pending.take().ok_or(anyhow!("no pending pair"))?;
        ensure!(Instant::now() < p.deadline, "confirmation expired");
        ensure!(
            args.len() == 2 && !p.sas.is_empty() && args[0] == p.sas,
            "SAS mismatch"
        );
        let out = json!({"id":p.id,"offline_notice":p.secret});
        let commit = p.remote.ok_or(anyhow!("receipt required"))?;
        let peer = Peer {
            social: social::History::paired(),
            alias: alias.clone(),
            port: p.port,
            epoch: p.epoch,
            commit,
            trust: Trust::Stranger,
            revoked: false,
            snoozed_until: 0,
            via: p.via,
            practice: self.practice.as_ref().is_some_and(|(id, _)| *id == p.id),
            asked: 0,
            quiet: 0,
        };
        self.store.record("accepted", &p.id)?;
        self.store.save(&p.id, &peer)?;
        self.peers.insert(p.id, peer);
        self.keep_choice()?;
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmation_timeout() {
        let mut pairing = Pairing {
            offer: None,
            pending: Some(Pending {
                id: String::new(),
                port: 0,
                epoch: String::new(),
                sas: String::new(),
                deadline: Instant::now(),
                secret: String::new(),
                remote: None,
                nonce: String::new(),
                challenge: String::new(),
                via: None,
                response: String::new(),
                receipt: None,
            }),
        };
        assert_eq!(CONFIRM.as_secs(), 300);
        pairing.expire();
        assert!(pairing.pending.is_none());
    }
    #[test]
    fn notice_bound_to_direction_and_epoch() {
        let c = commitment("a", "b", "1", "secret");
        assert_ne!(c, commitment("b", "a", "1", "secret"));
        assert_ne!(c, commitment("a", "b", "2", "secret"));
    }
}
