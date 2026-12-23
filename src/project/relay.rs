use super::*;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Context {
    pub(super) counts: [usize; 2],
    refs: Vec<String>,
    plan: String,
    proposal: Option<String>,
}
fn refs(a: &Action) -> Vec<usize> {
    match a {
        Action::Add { task } => task.deps.clone(),
        Action::Consent { task } | Action::Move { task, .. } => vec![*task],
        Action::Baton { release, .. } => release.clone(),
        _ => vec![],
    }
}
impl Board {
    pub(super) fn context(&self, a: &Action) -> Result<Context> {
        Ok(Context {
            counts: self.counts,
            refs: refs(a)
                .iter()
                .map(|&i| self.keys.get(i).cloned().ok_or(anyhow!("task")))
                .collect::<Result<_>>()?,
            plan: self.digest.clone(),
            proposal: self.pending.as_ref().map(|p| p.digest.clone()),
        })
    }
    pub(super) fn translate(&self, c: &Context, a: &mut Action) -> Result<()> {
        let ids = c
            .refs
            .iter()
            .map(|k| {
                self.keys
                    .iter()
                    .position(|x| x == k)
                    .ok_or(anyhow!("conflicting task"))
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(ids.len() == refs(a).len());
        match a {
            Action::Move { task, .. } | Action::Consent { task } => *task = ids[0],
            Action::Baton { release, .. } => *release = ids,
            Action::Add { task } => task.deps = ids,
            _ => {}
        }
        if matches!(
            a,
            Action::Propose { .. } | Action::Consent { .. } | Action::Approve { .. }
        ) {
            ensure!(
                c.proposal == self.pending.as_ref().map(|p| p.digest.clone()),
                "proposal changed"
            );
        }
        if matches!(
            a,
            Action::Add { .. }
                | Action::Move { .. }
                | Action::Propose { .. }
                | Action::Approve { .. }
                | Action::Consent { .. }
        ) {
            ensure!(c.plan == self.digest, "plan changed");
        }
        Ok(())
    }
    pub(super) fn advance(&mut self, s: &Signed, key: String) -> Result<()> {
        let i = side(s);
        self.counts[i] += 1;
        self.tips[i] = key.clone();
        self.n += 1;
        self.head = if s.entry.context.is_none() {
            key
        } else {
            hash(&serde_json::to_vec(&self.tips)?)
        };
        Ok(())
    }
}
pub(super) fn side(s: &Signed) -> usize {
    usize::from(s.entry.actor != s.entry.creator)
}
pub(super) fn history(s: &State, b: &Board) -> Result<Vec<Signed>> {
    let mut q = s.store.db.prepare("SELECT n,body FROM project_log WHERE id=? ORDER BY n")?;
    let mut rows = q.query([&b.id])?;
    let mut all = Vec::with_capacity(b.n);
    while let Some(r) = rows.next()? {
        let n: usize = r.get(0)?;
        ensure!(n == all.len(), "missing history");
        all.push(s.store.read(&format!("project/{}/{n}", b.id), r.get(1)?)?);
    }
    ensure!(all.len() == b.n, "missing history");
    Ok(all)
}
// Only replay already authenticated entries. Failed operations remain in the signed history.
pub(super) fn replay(events: &[Signed]) -> Result<Board> {
    let mut ordered = events.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|s| {
        s.entry
            .context
            .as_ref()
            .map(|c| (c.counts[0] + c.counts[1], side(s)))
    });
    let mut b = Board::default();
    for ev in ordered {
        if let Some(c) = &ev.entry.context {
            let i = side(ev);
            ensure!(
                c.counts[i] == b.counts[i] && c.counts[1 - i] <= b.counts[1 - i],
                "missing parent"
            );
        }
        if let Err(err) = b.step(ev) {
            let key = hash(&serde_json::to_vec(ev)?);
            b.conflicts.push(json!({"actor":ev.entry.actor,"event":key,"action":ev.entry.action,"reason":err.to_string()}));
            if b.conflicts.len() > 64 {
                b.conflicts.remove(0);
            }
            b.advance(ev, key)?;
        }
    }
    Ok(b)
}
pub(super) fn merge(s: &State, b: &Board, ev: &Signed) -> Result<Board> {
    let e = &ev.entry;
    if b.n == 0 {
        return b.next(ev);
    }
    ensure!((&b.id, &b.creator, &b.guest, &b.epoch) == (&e.id, &e.creator, &e.guest, &e.epoch));
    let Some(c) = e.context.as_ref() else {
        // A lagging V1-6c log may still contain a linear, pre-upgrade suffix.
        ensure!(b.tips.contains(&b.head));
        return b.next(ev);
    };
    let i = side(ev);
    ensure!(
        c.counts[i] == b.counts[i] && c.counts[1 - i] <= b.counts[1 - i],
        "replay or missing parent"
    );
    if c.counts == b.counts {
        return b.next(ev);
    }
    let mut events = history(s, b)?;
    let mut seen = [0; 2];
    let base = events
        .iter()
        .filter(|x| {
            let j = side(x);
            seen[j] += 1;
            seen[j] <= c.counts[j]
        })
        .cloned()
        .collect::<Vec<_>>();
    let parent = replay(&base)?;
    ensure!(parent.n > 0);
    parent.next(ev)?;
    events.push(ev.clone());
    replay(&events)
}
fn outgoing(s: &State, b: &Board, have: [usize; 2]) -> Result<Option<Signed>> {
    if b.n == 0 {
        return Ok(None);
    }
    let i = usize::from(s.id != b.creator);
    if have[i] >= b.counts[i] {
        return Ok(None);
    }
    // Straight to the entry asked for: a friend who claims to have none must not make this PC open them all.
    let n = s.store.db.query_row(
        "SELECT n FROM project_log WHERE id=? AND side=? ORDER BY n LIMIT 1 OFFSET ?",
        params![b.id, i, have[i]],
        |r| r.get(0),
    )?;
    Ok(Some(logged(s, &b.id, n)?))
}
/// Everything in the program waits while a project message is worked on. Each friend gets this much of a minute.
pub(super) const PATIENCE: std::time::Duration = std::time::Duration::from_secs(if cfg!(debug_assertions) { 20 } else { 4 });
fn ingest(s: &mut State, peer: &str, p: &Packet) -> Result<Board> {
    let minute = now() / 60;
    s.held.retain(|_, h| h.0 == minute);
    ensure!(s.held.get(peer).is_none_or(|h| h.1 < PATIENCE), "project messages take too long");
    let start = std::time::Instant::now();
    let done = take_in(s, peer, p);
    s.held.entry(peer.into()).or_insert((minute, Default::default())).1 += start.elapsed();
    done
}
fn take_in(s: &mut State, peer: &str, p: &Packet) -> Result<Board> {
    majlis::trusted(s, peer)?;
    ensure!(p.id.len() == 16 && p.counts.iter().all(|&n| n <= 4096));
    let refused = s.store.db.query_row("SELECT EXISTS(SELECT 1 FROM project_refused WHERE id=?)", [&p.id], |r| r.get::<_, bool>(0))?;
    ensure!(!refused, "declined");
    let mut b = load(s, &p.id)?;
    if b.n > 0 {
        check(s, &b, peer)?;
    }
    if let Some(ev) = &p.event {
        let e = &ev.entry;
        ensure!(
            e.id == p.id
                && e.actor == peer
                && e.epoch == s.peers[peer].epoch
                && (e.creator == s.id || e.guest == s.id)
        );
        b = commit(s, &b, ev)?;
    }
    planning::received(s, &b, p)?;
    Ok(b)
}
pub(in crate::project) fn packet(s: &State, b: &Board, event: Option<Signed>) -> Packet {
    Packet {
        presence: planning::presence(s, &b.id),
        id: b.id.clone(),
        counts: b.counts,
        head: b.head.clone(),
        event,
    }
}
pub(crate) fn receive(s: &mut State, peer: &str, p: &Packet) -> Result<Packet> {
    let b = ingest(s, peer, p)?;
    let mut reply = packet(s, &b, outgoing(s, &b, p.counts)?);
    reply.id = p.id.clone();
    Ok(reply)
}
pub(super) async fn sync(state: &Shared, mut b: Board) -> Result<()> {
    let mut have = None;
    for _ in 0..32 {
        let (ep, peer, request) = {
            let s = state.lock().unwrap();
            let peer = b.peer(&s.id)?;
            check(&s, &b, &peer)?;
            let event = if let Some(counts) = have {
                outgoing(&s, &b, counts)?
            } else {
                None
            };
            (
                s.endpoints
                    .as_ref()
                    .ok_or(anyhow!("offline"))?
                    .borrow()
                    .clone(),
                peer,
                packet(&s, &b, event),
            )
        };
        let args = [
            "project".into(),
            peer.clone(),
            serde_json::to_string(&request)?,
        ];
        let result = wire::dial_epoch(&ep, state, &args, Some(&b.epoch)).await?;
        let p: Packet = serde_json::from_value(result["packet"].clone())?;
        ensure!(p.id == b.id);
        b = ingest(&mut state.lock().unwrap(), &peer, &p)?;
        if p.counts == b.counts {
            ensure!(p.head == b.head, "divergent history");
            return Ok(());
        }
        have = Some(p.counts);
    }
    bail!("sync again")
}
