//! The only origin for local planning actions is the focused desktop.
//! Network events carry no command, context, approval or worker capability.
use super::*;
use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
pub(crate) mod planner;
use planner::Card;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Grant {
    initiator: String,
    guest: String,
    epoch: String,
    nonce: String,
    workspace: String,
    scope: String,
    start: u64,
    end: u64,
    turns: u32,
}
impl Grant {
    fn bytes(&self) -> Result<Vec<u8>> {
        Ok([
            b"kinlink-majlis-grant-v1\0".as_slice(),
            &serde_json::to_vec(self)?,
        ]
        .concat())
    }
    fn sign(&self, k: &SecretKey) -> Result<String> {
        Ok(hex::encode(k.sign(&self.bytes()?).to_bytes()))
    }
    fn verify(&self, peer: &str, sig: &str) -> Result<()> {
        ensure!(
            self.start <= now()
                && self.end > now()
                && self.end - self.start <= 14400
                && self.turns == 32
        );
        ensure!(
            self.nonce.len() == 64
                && hex::decode(&self.nonce).is_ok()
                && self.initiator != self.guest
        );
        clean(&self.scope, 512)?;
        clean(&self.workspace, 128)?;
        let bytes: [u8; 64] = hex::decode(sig)?
            .try_into()
            .map_err(|_| anyhow!("invalid signature"))?;
        peer.parse::<EndpointId>()?
            .verify(&self.bytes()?, &iroh::Signature::from_bytes(&bytes))
            .map_err(|_| anyhow!("invalid signature"))
    }
}
fn clean(s: &str, max: usize) -> Result<()> {
    ensure!(!s.trim().is_empty() && s.len()<=max && !s.chars().any(|c| c == '\n' || review::smuggled(c)));
    Ok(())
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "op", deny_unknown_fields)]
pub(super) enum Event {
    Offer { grant: Grant, sig: String },
    Accept { grant: Grant, sig: String },
    Share { nonce: String, seq: u32, card: Card },
    End { nonce: String },
    Pulse { nonce: String },
    Recap { nonce: String, text: String },
    /// A picture the sender approved for this session. Only the manifest travels here; the bytes are
    /// pulled in verified chunks and pass the full image pipeline before anything is shown.
    Media { nonce: String, manifest: media::Manifest },
}
impl Event {
    fn nonce(&self) -> &str {
        match self {
            Self::Offer { grant, .. } | Self::Accept { grant, .. } => &grant.nonce,
            Self::Recap { nonce, .. }
            | Self::Share { nonce, .. }
            | Self::End { nonce }
            | Self::Media { nonce, .. }
            | Self::Pulse { nonce } => nonce,
        }
    }
}
#[derive(Default)]
pub(super) struct Room {
    live: Option<Live>,
    closed: Option<Closed>,
    cli: Option<PathBuf>,
}
struct Closed {
    peer: String,
    grant: Grant,
    until: u64,
    held: Option<(String, String)>,
    received: Option<String>,
}
/// A friend's invitation waits for the owner's signature.
pub(super) fn invited(s: &State) -> bool {
    s.joint.live.as_ref().is_some_and(|l| !l.active && l.grant.guest == s.id)
}
fn close(s: &mut State) {
    if let Some(l) = s.joint.live.take().filter(|l| l.active) {
        s.observe(&l.peer, social::Event::Ended(&l.grant.nonce,l.history.len()));
        if project::ended(s,&l.grant.workspace,&l.grant.nonce,l.history.len()).is_err(){
            let _=s.store.record("project recap unavailable",());
        }
        s.media.queue.clear();
        s.gc_media();
        s.joint.closed = Some(Closed {
            peer: l.peer.clone(),
            grant: l.grant.clone(),
            until: now() + 900,
            held: None,
            received: None,
        });
    }
}
fn closed<'a>(s: &'a mut State, n: &str) -> Result<&'a mut Closed> {
    let c = s.joint.closed.as_ref().ok_or(anyhow!("no recap"))?;
    trusted(s, &c.peer)?;
    ensure!(c.grant.nonce == n && now() < c.until && s.peers[&c.peer].epoch == c.grant.epoch);
    Ok(s.joint.closed.as_mut().unwrap())
}
struct Live {
    grant: Grant,
    peer: String,
    policy: u64,
    active: bool,
    last: Instant,
    started: Instant,
    sent: u32,
    received: u32,
    history: Vec<(bool, Card)>,
    draft: Option<(String, Card)>,
    stop: Arc<AtomicBool>,
    turns: u32,
    /// Pictures in this session: (sent by us, sha256 of the original bytes).
    media: Vec<(bool, String)>,
}
impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst)
    }
}
impl Live {
    fn new(grant: Grant, peer: String, policy: u64) -> Self {
        Self {
            grant,
            peer,
            policy,
            active: false,
            last: Instant::now(),
            started: Instant::now(),
            sent: 0,
            received: 0,
            history: vec![],
            draft: None,
            stop: Arc::default(),
            turns: 0,
            media: vec![],
        }
    }
}
pub(super) fn trusted(s: &State, id: &str) -> Result<()> {
    ensure!(
        s.peers
            .get(id)
            .is_some_and(|p| !p.revoked && p.trust == Trust::Trusted)
            && !s.store.paused(id)?
    );
    Ok(())
}
fn expire(s: &mut State) {
    if s.joint.closed.as_ref().is_some_and(|c| now() >= c.until) {
        s.joint.closed = None;
    }
    if let Some(l) = &s.joint.live
        && (l.grant.end <= now()
            || now() < l.grant.start
            || l.started.elapsed().as_secs() >= l.grant.end - l.grant.start
            || (l.active && l.last.elapsed().as_secs() > 15)
            || trusted(s, &l.peer).is_err()
            || s.peers[&l.peer].epoch != l.grant.epoch
            || s.shelf.epoch != l.policy
            || project::binding(s,&l.peer,&l.grant.workspace,&l.grant.scope).is_err())
    {
        close(s);
    }
}
fn current<'a>(s: &'a mut State, n: &str) -> Result<&'a mut Live> {
    expire(s);
    s.joint
        .live
        .as_mut()
        .filter(|l| l.grant.nonce == n)
        .ok_or(anyhow!("closed"))
}
pub(super) fn outgoing(s: &mut State, id: &str, e: &Event) -> Result<()> {
    trusted(s, id)?;
    if let Event::Recap { nonce, .. } = e {
        ensure!(closed(s, nonce)?.peer == id);
    } else if !matches!(e, Event::End { .. }) {
        ensure!(current(s, e.nonce())?.peer == id);
    }
    Ok(())
}
pub(super) fn receive(s: &mut State, id: &str, e: &Event) -> Result<()> {
    trusted(s, id)?;
    expire(s);
    if let Event::Recap { nonce, text } = e {
        let c = closed(s, nonce)?;
        ensure!(c.peer == id && c.received.is_none() && text.len() <= 16384);
        c.received = Some(text.clone());
        s.observe(id, social::Event::Recap(nonce));
        return Ok(());
    }
    if let Event::Offer { grant: g, sig } = e {
        ensure!(
            s.joint.live.is_none()
                && g.guest == s.id
                && g.initiator == id
                && g.epoch == s.peers[id].epoch
                && s.charge(format!("offer:{id}"), 3)
        );
        g.verify(id, sig)?;
        project::binding(s,id,&g.workspace,&g.scope)?;
        s.store.consume_majlis(&g.nonce, g.end)?;
        s.joint.live = Some(Live::new(g.clone(), id.into(), s.shelf.epoch));
        return Ok(());
    }
    if matches!(e, Event::Share { .. }) {
        ensure!(s.charge(format!("card:{id}"), 8));
    }
    if let Event::Media { manifest, .. } = e {
        manifest.validate()?;
        ensure!(s.charge(format!("media:{id}"), 8));
    }
    let l = current(s, e.nonce())?;
    ensure!(l.peer == id);
    match e {
        Event::Accept { grant, sig } => {
            ensure!(!l.active && grant == &l.grant && grant.guest == id);
            grant.verify(id, sig)?;
            l.active = true;
            l.last = Instant::now();
            s.observe(id, social::Event::Started(&grant.nonce));
        }
        Event::End { .. } => close(s),
        Event::Pulse { .. } => {
            ensure!(l.active);
            l.last = Instant::now()
        }
        Event::Media { manifest, .. } => {
            ensure!(
                l.active
                    && !manifest.is_pdf()
                    && l.media.iter().filter(|m| !m.0).count() < 6
                    && !l.media.iter().any(|m| m.1 == manifest.sha256)
            );
            l.media.push((false, manifest.sha256.clone()));
            let queued = (id.to_string(), manifest.clone());
            s.media.queue.push(queued);
        }
        Event::Share { seq, card, .. } => {
            ensure!(l.active);
            if *seq != l.received + 1 || *seq > l.grant.turns {
                s.joint.live = None;
                bail!("stream interrupted");
            }
            card.validate()?;
            l.received = *seq;
            l.history.push((false, card.clone()));
        }
        _ => bail!("unexpected event"),
    }
    Ok(())
}
/// Registers an approved picture with the live session and returns the event to send.
pub(super) fn attach(s: &mut State, nonce: &str, m: &media::Manifest) -> Result<(String, String, Event)> {
    let l = current(s, nonce)?;
    ensure!(l.active && l.media.iter().filter(|x| x.0).count() < 6 && !l.media.iter().any(|x| x.1 == m.sha256), "picture limit");
    l.media.push((true, m.sha256.clone()));
    let out = (l.peer.clone(), l.grant.epoch.clone(), Event::Media { nonce: nonce.into(), manifest: m.clone() });
    Ok(out)
}
/// May `peer` pull this picture? Only while a live session with that peer exists and we sent it.
pub(super) fn may_serve(s: &mut State, peer: &str, sha: &str) -> bool {
    expire(s);
    s.joint.live.as_ref().is_some_and(|l| l.active && l.peer == peer && l.media.iter().any(|(mine, h)| *mine && h == sha))
}
/// (sent by us, sha256, peer id) for every picture in the current session.
pub(super) fn media_list(s: &State) -> Vec<(bool, String, String)> {
    s.joint.live.iter().flat_map(|l| l.media.iter().map(|(m, h)| (*m, h.clone(), l.peer.clone()))).collect()
}
pub(super) async fn send(ep: &Endpoint, state: &Shared, id: String, epoch: String, e: Event) -> Result<()> {
    let args = ["majlis".into(), id, serde_json::to_string(&e)?];
    wire::dial_epoch(ep, state, &args, Some(&epoch)).await?;
    Ok(())
}
pub(super) fn tick(s: &mut State, ep: &Endpoint, state: &Shared) {
    expire(s);
    if let Some(l) = &s.joint.live
        && l.active
        && now().is_multiple_of(5)
    {
        let (ep, state, id, epoch, nonce) = (
            ep.clone(),
            state.clone(),
            l.peer.clone(),
            l.grant.epoch.clone(),
            l.grant.nonce.clone(),
        );
        tokio::spawn(async move {
            let _ = send(&ep, &state, id, epoch, Event::Pulse { nonce }).await;
        });
    }
}
pub(super) fn lookup(home: &Path) -> Result<Shared> {
    owners()
        .lock()
        .unwrap()
        .get(home)
        .and_then(|w| w.upgrade())
        .ok_or(anyhow!("offline"))
}
#[cfg(windows)]
pub(super) fn push_guard(home:&Path,n:&str,repo:&str,branch:&str,sha:&str,path:&Path)->Result<()>{
    let state=lookup(home)?;
    let workspace={
        let mut s=state.lock().unwrap();
        let l=current(&mut s,n)?;
        ensure!(l.active);
        l.grant.workspace.clone()
    };
    if let Some((id,_))=workspace.strip_prefix("kl/").and_then(|v|v.split_once('@')){
        project::push_guard(&state,id,repo,branch,sha,path)?;
    }else{ensure!(!branch.starts_with("kl/"),"project sitting required");}
    Ok(())
}
pub fn project_archive(home:&Path,n:&str)->Result<Option<(String,usize)>>{
    let state=lookup(home)?;
    let mut s=state.lock().unwrap();
    let l=current(&mut s,n)?;
    ensure!(l.active);
    let workspace=l.grant.workspace.clone();
    if let Some((id,_))=workspace.strip_prefix("kl/").and_then(|w|w.split_once('@')){
        return Ok(Some((id.into(),project::retention(&s,id)?)));
    }
    Ok(None)
}
pub fn permit(home: &Path, n: &str) -> Result<Arc<AtomicBool>> {
    let state = lookup(home)?;
    let mut s = state.lock().unwrap();
    let l = current(&mut s, n)?;
    ensure!(l.active);
    Ok(l.stop.clone())
}
pub async fn window(home: &Path, args: &[String]) -> Result<Value> {
    let state = lookup(home)?;
    let a = args.iter().map(String::as_str).collect::<Vec<_>>();
    if let ["recap", n, op, value] = a.as_slice() {
        let (ep, id, epoch, event) = {
            let mut s = state.lock().unwrap();
            let ep = s.endpoints.as_ref().unwrap().borrow().clone();
            let c = closed(&mut s, n)?;
            match *op {
                "read" => return Ok(json!(c.received)),
                "preview" => {
                    ensure!(!value.is_empty() && value.len() <= 16384);
                    let token = hex::encode(random());
                    c.held = Some((token.clone(), value.to_string()));
                    return Ok(json!({"token":token,"text":value,"peer":c.peer}));
                }
                "cancel" => {
                    ensure!(c.held.take().is_some_and(|(token, _)| token == *value));
                    return Ok(json!(true));
                }
                "approve" => {
                    let (token, text) = c.held.take().ok_or(anyhow!("preview first"))?;
                    ensure!(token == *value);
                    (
                        ep,
                        c.peer.clone(),
                        c.grant.epoch.clone(),
                        Event::Recap {
                            nonce: n.to_string(),
                            text,
                        },
                    )
                }
                _ => bail!("unknown"),
            }
        };
        send(&ep, &state, id, epoch, event).await?;
        return Ok(json!(true));
    }
    if let ["plan", n, context] = a.as_slice() {
        let job = planner::prepare(&mut state.lock().unwrap(), n, context)?;
        let card = tokio::task::spawn_blocking(move || job.infer()).await??;
        let mut s = state.lock().unwrap();
        let l = current(&mut s, n)?;
        l.draft = Some((hex::encode(random()), card));
        return Ok(json!(true));
    }
    let (ep, id, epoch, event) = {
        let mut s = state.lock().unwrap();
        expire(&mut s);
        let ep = s.endpoints.as_ref().unwrap().borrow().clone();
        let event = match a.as_slice() {
            ["view"] => {
                let l = &s.joint.live;
                return Ok(
                    json!({"cost":planner::cost(&s)?,"session":l.as_ref().map(|l|json!({"peer":s.peers[&l.peer].alias,"grant":l.grant,"active":l.active,"incoming":l.grant.guest==s.id,"history":l.history,"draft":l.draft}))}),
                );
            }
            ["backend", path] => {
                ensure!(s.joint.live.is_none());
                s.joint.cli = if path.is_empty() {
                    None
                } else {
                    let p = PathBuf::from(path);
                    ensure!(
                        p.is_absolute()
                            && p.is_file()
                            && p.file_name().is_some_and(|f| f == "claude.exe")
                    );
                    Some(p)
                };
                return Ok(json!(true));
            }
            ["offer", name, workspace, scope, minutes] => {
                ensure!(s.joint.live.is_none());
                let id = s.resolve(name)?;
                trusted(&s, &id)?;
                project::binding(&s,&id,workspace,scope)?;
                let minutes = if minutes.is_empty() {
                    60
                } else {
                    minutes.parse::<u64>()?
                };
                ensure!((1..=240).contains(&minutes));
                let start = now();
                let grant = Grant {
                    initiator: s.id.clone(),
                    guest: id.clone(),
                    epoch: s.peers[&id].epoch.clone(),
                    nonce: hex::encode(random()),
                    workspace: workspace.to_string(),
                    scope: scope.to_string(),
                    start,
                    end: start + minutes * 60,
                    turns: 32,
                };
                let sig = grant.sign(&s.sign)?;
                grant.verify(&s.id, &sig)?;
                s.joint.live = Some(Live::new(grant.clone(), id, s.shelf.epoch));
                Event::Offer { grant, sig }
            }
            ["accept", n] => {
                let l = current(&mut s, n)?;
                ensure!(!l.active && l.grant.initiator == l.peer);
                let grant = l.grant.clone();
                let sig = grant.sign(&s.sign)?;
                Event::Accept { grant, sig }
            }
            ["share", n, token] => {
                let l = current(&mut s, n)?;
                ensure!(l.active && l.sent < l.grant.turns);
                let (key, card) = l.draft.take().ok_or(anyhow!("preview first"))?;
                ensure!(key == *token);
                l.sent += 1;
                l.history.push((true, card.clone()));
                Event::Share {
                    nonce: n.to_string(),
                    seq: l.sent,
                    card,
                }
            }
            ["end", n] => {
                current(&mut s, n)?;
                Event::End {
                    nonce: n.to_string(),
                }
            }
            _ => bail!("unknown"),
        };
        let l = s.joint.live.as_ref().unwrap();
        let pair = (ep, l.peer.clone(), l.grant.epoch.clone(), event);
        if matches!(pair.3, Event::End { .. }) {
            close(&mut s);
        }
        pair
    };
    let n = event.nonce().to_owned();
    let accept = matches!(event, Event::Accept { .. });
    let result = send(&ep, &state, id, epoch, event).await;
    let mut s = state.lock().unwrap();
    if let Ok(l) = current(&mut s, &n) {
        if result.is_err() {
            s.joint.live = None
        } else if accept {
            l.active = true;
            l.last = Instant::now();
            let peer = l.peer.clone();
            s.observe(&peer, social::Event::Started(&n));
        }
    }
    result?;
    Ok(json!(true))
}
#[cfg(all(test, windows))]
pub(crate) mod tests;
#[cfg(all(test,windows))] pub(crate) fn expire_fixture(s:&Shared){s.lock().unwrap().joint.live.as_mut().unwrap().grant.end=now();}
