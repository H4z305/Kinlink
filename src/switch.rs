//! Changing how this PC connects while friends are paired. Friends who can't follow are named first, and a signed code
//! that people pass on by hand asks them to switch too: two PCs that can't reach each other can't ask each other.
use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reach::Via;

const MARK: &str = "kinlink-switch:";
const DOMAIN: &[u8] = b"kinlink/1 switch\0";
/// After this long a code says too little about how its sender connects now.
const LIFE: u64 = 30 * 86400;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Note {
    via: Via,
    port: u16,
    at: u64,
}
impl State {
    /// Friends this PC can reach now, as far as it knows, and couldn't with `next`.
    fn lost(&self, next: Option<&Via>, but: Option<&str>) -> Vec<&str> {
        let Some(mine) = self.via() else { return vec![] };
        let mut names: Vec<_> = self
            .peers
            .iter()
            .filter(|(id, p)| p.real() && Some(id.as_str()) != but)
            .map(|(_, p)| p)
            .filter(|p| {
                let theirs = p.via.as_ref().unwrap_or(&mine);
                theirs.meets(&mine) && next.is_none_or(|n| !theirs.meets(n))
            })
            .map(|p| p.alias.as_str())
            .collect();
        names.sort_unstable();
        names
    }
    /// How this PC connects, signed, for a friend to follow. It names nobody.
    fn note(&self) -> Result<String> {
        let via = self.announce()?.or_else(|| self.via()).ok_or(Reason::DifferentConnection)?;
        let body = serde_json::to_vec(&Note { via, port: self.config.port, at: now() })?;
        let sig = self.sign.sign(&[DOMAIN, &body].concat()).to_bytes();
        Ok(format!("{MARK}{}", URL_SAFE_NO_PAD.encode([&sig[..], &body].concat())))
    }
    /// Who signed the code, and what it says. Only a paired friend's code is worth anything.
    fn open_note(&self, code: &str) -> Result<(String, Note)> {
        ensure!(code.len() <= 4096, Reason::BadCode);
        let raw = code.trim().strip_prefix(MARK).and_then(|c| URL_SAFE_NO_PAD.decode(c).ok()).ok_or(Reason::BadCode)?;
        let (sig, body) = raw.split_first_chunk::<64>().ok_or(Reason::BadCode)?;
        let (sig, signed) = (iroh::Signature::from_bytes(sig), [DOMAIN, body].concat());
        let from = self
            .peers
            .iter()
            .filter(|(_, p)| p.real())
            .find(|(id, _)| id.parse::<EndpointId>().is_ok_and(|k| k.verify(&signed, &sig).is_ok()))
            .map(|(id, _)| id.clone())
            .ok_or(Reason::BadCode)?;
        let note: Note = outside::json(body).map_err(|_| Reason::BadCode)?;
        note.via.validate().map_err(|_| Reason::BadCode)?;
        ensure!(note.at <= now() + 86400 && note.at + LIFE > now(), Reason::BadCode);
        Ok((from, note))
    }
    fn plan(&self, id: &str, via: &Via) -> Value {
        json!({"id":id,"alias":self.peers[id].alias,"way":self.compare(Some(via)),"lost":self.lost(Some(via), Some(id))})
    }
    pub(crate) fn switch_command(&mut self, a: &[String]) -> Result<Value> {
        match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["note"] => Ok(json!(self.note()?)),
            ["read", code] => {
                let (id, note) = self.open_note(code)?;
                Ok(self.plan(&id, &note.via))
            }
            // The way a friend was last known to connect.
            ["last", who] => {
                let id = self.resolve(who)?;
                let via = self.peers[&id].via.clone().ok_or(Reason::Unknown)?;
                Ok(self.plan(&id, &via))
            }
            ["lost", ..] => {
                let (relay, pending) = settings::wanted(&a[1..])?;
                let next = pending.map(Via::Own).or_else(|| self.via_of(&relay));
                Ok(json!(self.lost(next.as_ref(), None)))
            }
            _ => bail!("invalid command"),
        }
    }
}
/// The owner's click on "Connect the way <name> does". `use` has the friend's code, `follow` the friend.
pub(crate) async fn apply(s: &Shared, how: &str, what: &str) -> Result<Value> {
    let (id, via, port, (relay, pending)) = {
        let st = s.lock().unwrap();
        ensure!(!st.choice_on_trial(), "finish the open pairing first");
        let (id, via, port) = if how == "use" {
            let (id, note) = st.open_note(what)?;
            (id, note.via, note.port)
        } else {
            let id = st.resolve(what)?;
            let p = &st.peers[&id];
            (id.clone(), p.via.clone().ok_or(Reason::Unknown)?, p.port)
        };
        (id, via.clone(), port, st.config_for(via))
    };
    settings::switch(s, relay, pending).await?;
    let mut st = s.lock().unwrap();
    st.keep_choice()?;
    let next = Peer { via: Some(via), port, ..st.peers.get(&id).ok_or(Reason::Unpaired)?.clone() };
    st.store.save(&id, &next)?;
    st.store.record("connection changed to a friend's", &id)?;
    st.peers.insert(id.clone(), next);
    st.looks.remove(&id);
    Ok(json!({"id":id}))
}
