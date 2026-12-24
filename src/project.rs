//! Two signed author streams. Concurrent operations replay by causal depth then creator first.
use super::*;
use ring::digest::{SHA256, digest};
use rusqlite::{OptionalExtension, params};
fn hash(b: &[u8]) -> String {
    hex::encode(digest(&SHA256, b))
}
/// The rule for every entry, new or old. It stays the one of 0.6.1: an entry is signed and counted by all that follow, so
/// refusing it now would stop the project for good. `view` shows hidden characters as codes.
fn clean(v: &str, n: usize) -> bool {
    !v.trim().is_empty()
        && v.len() <= n
        && !v.chars().any(|c| {
            c.is_control() && c != '\n'
                || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}
/// What the owner writes now holds no hidden characters at all.
fn own_words(a: &Action) -> Result<()> {
    ensure!(!serde_json::to_string(a)?.contains(review::smuggled), "hidden characters");
    Ok(())
}
/// What a sitting in this project is about. Both sides work it out for themselves.
fn scope(b: &Board) -> String {
    format!("{} · v{} · {}", review::coded(&b.goal), b.version, b.digest)
}
fn ident(v: &str) -> bool {
    clean(v, 60)
        && !v.starts_with(['-', '.'])
        && !v.ends_with(['.'])
        && !v.contains("..")
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    title: String,
    area: String,
    deps: Vec<usize>,
    anyone: bool,
    side: String,
    #[serde(default)]
    owner: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    active: u64,
}
impl Task {
    fn stale(&self, id: &str, days: u64, at: u64) -> bool {
        self.owner == id && self.status != "done" && at.saturating_sub(self.active) >= days * 86400
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Chat {
        text: String,
    },
    Reply {
        message: String,
        text: String,
    },
    Pin {
        message: String,
    },
    Accept {
        message: String,
    },
    Baton {
        note: String,
        release: Vec<usize>,
    },
    Create {
        goal: String,
        repo: String,
        days: u64,
    },
    Propose {
        spec: String,
        version: usize,
    },
    Consent {
        task: usize,
    },
    Approve {
        digest: String,
    },
    Add {
        task: Task,
    },
    Move {
        task: usize,
        status: String,
    },
    State {
        status: String,
    },
    Sitting {
        nonce: String,
        checkpoint: usize,
        recap: String,
    },
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    creator: String,
    guest: String,
    epoch: String,
    actor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context: Option<Context>,
    prev: String,
    at: u64,
    action: Action,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signed {
    entry: Entry,
    sig: String,
}
impl Entry {
    fn bytes(&self) -> Result<Vec<u8>> {
        Ok([
            b"kinlink-project-v1\0".as_slice(),
            &serde_json::to_vec(self)?,
        ]
        .concat())
    }
    fn sign(self, key: &SecretKey) -> Result<Signed> {
        let sig = hex::encode(key.sign(&self.bytes()?).to_bytes());
        Ok(Signed { entry: self, sig })
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Proposal {
    author: String,
    spec: String,
    digest: String,
    consents: Vec<usize>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Board {
    counts: [usize; 2],
    tips: [String; 2],
    keys: Vec<String>,
    branches: Vec<String>,
    conflicts: Vec<Value>,
    chat: Vec<Value>,
    ideas: Vec<Value>,
    batons: Vec<Value>,
    id: String,
    creator: String,
    guest: String,
    epoch: String,
    goal: String,
    repo: String,
    days: u64,
    status: String,
    version: usize,
    spec: String,
    digest: String,
    pending: Option<Proposal>,
    tasks: Vec<Task>,
    head: String,
    n: usize,
    timeline: Vec<Value>,
    changes: Vec<Value>,
    final_count: Option<usize>,
}
fn overlaps(a: &str, b: &str) -> bool {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let prefix = |s: &str| {
        s.split(['*', '?', '[', '{'])
            .next()
            .unwrap()
            .trim_end_matches('/')
            .to_owned()
    };
    let (x, y) = (prefix(&a), prefix(&b));
    x.is_empty()
        || y.is_empty()
        || x == y
        || x.starts_with(&(y.clone() + "/"))
        || y.starts_with(&(x.clone() + "/"))
        || (x.len() < a.len() && y.starts_with(&x))
        || (y.len() < b.len() && x.starts_with(&y))
}
impl Board {
    fn peer(&self, me: &str) -> Result<String> {
        if self.creator == me {
            Ok(self.guest.clone())
        } else {
            ensure!(self.guest == me);
            Ok(self.creator.clone())
        }
    }
    fn verify(&self, s: &Signed) -> Result<()> {
        let e = &s.entry;
        ensure!(
            e.creator != e.guest
                && (e.actor == e.creator || e.actor == e.guest)
                && e.at <= now() + wire::SKEW,
            "stale or invalid event"
        );
        // Each side has its own number of entries, and the last place is for ending the project.
        let ends = matches!(&e.action, Action::State { status } if status == "archived");
        ensure!(self.counts[side(s)] < 4095 + usize::from(ends), "project history full");
        ensure!(s.sig == s.sig.to_ascii_lowercase());
        let sig: [u8; 64] = hex::decode(&s.sig)?
            .try_into()
            .map_err(|_| anyhow!("signature"))?;
        e.actor
            .parse::<EndpointId>()?
            .verify(&e.bytes()?, &iroh::Signature::from_bytes(&sig))
            .map_err(|_| anyhow!("signature"))?;
        Ok(())
    }
    fn next(&self, s: &Signed) -> Result<Self> {
        self.verify(s)?;
        ensure!(s.entry.prev == self.head);
        if let Some(ctx) = &s.entry.context {
            ensure!(*ctx == self.context(&s.entry.action)?);
        }
        self.apply(s)
    }
    fn apply(&self, s: &Signed) -> Result<Self> {
        let mut b = self.clone();
        b.step(s)?;
        Ok(b)
    }
    /// Changes the board in place, so that a long history replays without copying the board for every entry.
    /// Every arm checks first and changes afterwards: when this fails, the board is as it was.
    fn step(&mut self, s: &Signed) -> Result<()> {
        let e = &s.entry;
        let b = self;
        let key = hash(&serde_json::to_vec(s)?);
        let mut action = e.action.clone();
        if let Some(c) = &e.context {
            b.translate(c, &mut action)?;
        }
        if b.n == 0 {
            ensure!(
                matches!(e.action, Action::Create { .. })
                    && e.actor == e.creator
                    && e.id.len() == 16
                    && hex::decode(&e.id).is_ok()
            );
        } else {
            ensure!(
                (&b.id, &b.creator, &b.guest, &b.epoch)
                    == (&e.id, &e.creator, &e.guest, &e.epoch)
                    && b.status != "archived"
            );
            ensure!(b.status == "active" || matches!(e.action, Action::State { .. }));
        }
        let who = &e.actor;
        let mut item = None;
        let label = match &action {
            Action::Chat { text } => {
                ensure!(clean(text, 2048));
                b.chat
                    .push(json!({"id":key,"actor":who,"text":text,"at":e.at}));
                "chat"
            }
            Action::Reply { message, text } => {
                ensure!(
                    clean(text, 2048)
                        && (b
                            .chat
                            .iter()
                            .any(|m| m["id"] == *message && m["reply"].is_null())
                            || b.ideas.iter().any(|m| m["id"] == *message))
                        && !b
                            .chat
                            .iter()
                            .any(|m| m["reply"] == *message && m["actor"] == *who)
                );
                let reply = json!({"id":key,"actor":who,"text":text,"reply":message,"at":e.at});
                if let Some(idea) = b.ideas.iter_mut().find(|i| i["id"] == *message) {
                    let assessments = idea["assessments"].as_array_mut().ok_or(anyhow!("idea"))?;
                    ensure!(!assessments.iter().any(|r| r["actor"] == *who));
                    assessments.push(reply.clone());
                }
                b.chat.push(reply);
                "reply"
            }
            Action::Pin { message } => {
                let m = b
                    .chat
                    .iter()
                    .find(|m| m["id"] == *message)
                    .ok_or(anyhow!("message"))?;
                ensure!(b.ideas.len() < 64 && !b.ideas.iter().any(|i| i["id"] == *message));
                let assessments = b
                    .chat
                    .iter()
                    .filter(|r| r["reply"] == *message)
                    .collect::<Vec<_>>();
                b.ideas.push(
                    json!({"id":message,"text":m["text"],"accepted":[],"assessments":assessments}),
                );
                "pin"
            }
            Action::Accept { message } => {
                let idea = b
                    .ideas
                    .iter_mut()
                    .find(|m| m["id"] == *message)
                    .ok_or(anyhow!("idea"))?;
                let votes = idea["accepted"].as_array_mut().unwrap();
                ensure!(!votes.contains(&json!(who)));
                votes.push(json!(who));
                if votes.len() == 2 {
                    idea["draft"] = json!(format!(
                        "{}\nCreator: implement and document. Guest: review and test.\n{}",
                        b.spec,
                        idea["text"].as_str().unwrap()
                    ));
                }
                "accept"
            }
            Action::Baton { note, release } => {
                ensure!(clean(note, 2048) && release.len() <= 96);
                let mut once = std::collections::HashSet::new();
                for i in release {
                    let t = b.tasks.get(*i).ok_or(anyhow!("task"))?;
                    ensure!(t.owner == *who && t.status != "done" && once.insert(i));
                }
                for &i in release {
                    let t = &mut b.tasks[i];
                    t.owner.clear();
                    t.status = "open".into();
                    t.anyone = true;
                    if let Some(p) = &mut b.pending {
                        p.consents.retain(|x| *x != i);
                    }
                }
                b.batons
                    .push(json!({"actor":who,"note":note,"at":e.at,"id":key}));
                if b.batons.len() > 16 {
                    b.batons.remove(0);
                }
                "baton"
            }
            Action::Create { goal, repo, days } => {
                ensure!(
                    b.n == 0
                        && clean(goal, 240)
                        && !goal.contains('\n')
                        && repo.split('/').count() == 2
                        && repo.split('/').all(ident)
                        && (1..=90).contains(days)
                );
                b.id = e.id.clone();
                b.creator = e.creator.clone();
                b.guest = e.guest.clone();
                b.epoch = e.epoch.clone();
                b.goal = goal.clone();
                b.repo = repo.clone();
                b.days = *days;
                b.status = "active".into();
                "create"
            }
            Action::Propose { spec, version } => {
                ensure!(*version == b.version + 1 && clean(spec, 8192));
                b.pending = Some(Proposal {
                    author: who.clone(),
                    spec: spec.clone(),
                    digest: hash(spec.as_bytes()),
                    consents: vec![],
                });
                "propose"
            }
            Action::Consent { task } => {
                ensure!(
                    b.tasks
                        .get(*task)
                        .is_some_and(|t| t.owner == *who && t.status != "done")
                );
                let p = b.pending.as_mut().ok_or(anyhow!("no proposal"))?;
                ensure!(!p.consents.contains(task));
                p.consents.push(*task);
                item = Some(*task);
                "consent"
            }
            Action::Approve { digest } => {
                let p = b.pending.as_ref().ok_or(anyhow!("no proposal"))?;
                ensure!(
                    p.author != *who && digest == &p.digest && *digest == hash(p.spec.as_bytes()),
                    "second signature required"
                );
                // A free-text spec can affect any unfinished claim. Require explicit consent on all of them.
                ensure!(
                    b.tasks.iter().enumerate().all(|(i, t)| t.owner.is_empty()
                        || t.status == "done"
                        || p.consents.contains(&i)),
                    "owner consent required"
                );
                let p = b.pending.take().ok_or(anyhow!("no proposal"))?;
                b.version += 1;
                b.spec = p.spec;
                b.digest = p.digest;
                "approve"
            }
            Action::Add { task: t } => {
                ensure!(
                    b.version > 0
                        && b.tasks.len() < 96
                        && clean(&t.title, 120)
                        && clean(&t.area, 180)
                        && !t.area.starts_with('/')
                        && !t.area.contains([':', '\\', '\n'])
                        && t.area.split('/').all(|x| !matches!(x, "" | "." | "..")
                            && x.trim() == x
                            && !x.ends_with('.'))
                        && t.deps.len() <= 16
                        && t.deps.iter().all(|i| *i < b.tasks.len())
                        && (t.side == e.creator || t.side == e.guest)
                        && t.owner.is_empty()
                        && t.status.is_empty()
                        && t.active == 0
                );
                if let Some(other) = b
                    .tasks
                    .iter()
                    .find(|o| o.status != "done" && overlaps(&o.area, &t.area))
                {
                    bail!("overlap: {}", other.title)
                }
                let mut t = t.clone();
                t.status = "open".into();
                item = Some(b.tasks.len());
                b.tasks.push(t);
                b.keys.push(key.clone());
                let suffix = if e.context.is_none() {
                    b.tasks.len().to_string()
                } else {
                    key[..20].to_string()
                };
                b.branches.push(format!("kl/{}/{suffix}", b.id));
                "add"
            }
            Action::Move { task, status } => {
                let i = *task;
                item = Some(i);
                let t = b.tasks.get(i).ok_or(anyhow!("task"))?;
                ensure!(
                    t.status != "done" && t.deps.iter().all(|d| b.tasks[*d].status == "done"),
                    "blocked"
                );
                if status == "claimed" {
                    ensure!(
                        t.owner.is_empty() && (t.anyone || t.side == *who),
                        "already claimed or reserved"
                    );
                } else {
                    ensure!(
                        t.owner == *who
                            && matches!(
                                status.as_str(),
                                "open" | "progress" | "blocked" | "done" | "keep"
                            )
                    );
                }
                let t = &mut b.tasks[i];
                if status != "keep" {
                    t.status = status.clone();
                }
                if status == "open" {
                    t.owner.clear();
                    if let Some(p) = &mut b.pending {
                        p.consents.retain(|x| *x != i);
                    }
                } else {
                    t.owner = who.clone();
                }
                t.active = e.at;
                status.as_str()
            }
            Action::State { status } => {
                ensure!(
                    status != &b.status
                        && matches!(status.as_str(), "active" | "paused" | "archived")
                );
                b.status = status.clone();
                if status == "archived" {
                    b.final_count = Some(b.tasks.iter().filter(|t| t.status == "done").count());
                }
                status.as_str()
            }
            Action::Sitting {
                nonce,
                checkpoint,
                recap,
            } => {
                ensure!(
                    nonce.len() == 64
                        && hex::decode(nonce).is_ok()
                        && clean(recap, 8192)
                        && !b
                            .timeline
                            .iter()
                            .any(|v| v["nonce"] == *nonce && v["actor"] == *who)
                        && *checkpoint <= 10000
                        && b.timeline.len() < 256
                );
                b.timeline.push(json!({"nonce":nonce,"checkpoint":checkpoint,"recap":recap,"at":e.at,"actor":who}));
                "sitting"
            }
        };
        if b.chat.len() > 128 {
            b.chat.remove(0);
        }
        b.advance(s, key)?;
        b.changes.push(json!([label, item, who]));
        if b.changes.len() > 32 {
            b.changes.remove(0);
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Packet {
    presence: Value,
    id: String,
    counts: [usize; 2],
    head: String,
    event: Option<Signed>,
}
/// Where a project stands on this PC. Never sent.
const INVITED: u8 = 0;
const OPEN: u8 = 1;
/// The friend was unpaired. A copy to read.
const CLOSED: u8 = 2;
/// Limits for each friend, so that nobody can use up another friend's places or the owner's.
const PER_FRIEND: usize = 16;
const INVITES: usize = 4;
const INVITE_ENTRIES: usize = 64;
/// What one friend may write, in all projects with them. What the owner writes is never counted or refused.
const LOG_FRIEND: usize = 3 << 20;
/// What all friends may write together, so that the history and the pictures keep their room.
const LOG_ALL: usize = 12 << 20;
/// This much each friend gets even when others have used up the rest.
const LOG_SURE: usize = 256 << 10;

fn standing(s: &State, id: &str) -> Result<u8> {
    let row = s.store.db.query_row("SELECT state FROM projects WHERE id=?", [id], |r| r.get(0)).optional()?;
    row.ok_or(anyhow!("unknown project"))
}
fn accepted(s: &State, id: &str) -> Result<()> {
    ensure!(standing(s, id)? == OPEN, "not accepted yet");
    Ok(())
}
/// Everything of one project, its saved sandbox copies included.
fn erase(home: &Path, store: &storage::Store, id: &str) -> Result<()> {
    if id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        match std::fs::remove_dir_all(home.join("checkpoints").join(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    for table in ["projects", "project_log", "project_options", "project_sittings"] {
        store.db.execute(&format!("DELETE FROM {table} WHERE id=?"), [id])?;
    }
    Ok(())
}
/// Erases a project for good. The friend's copy may still be offered by their PC, and that is refused from now on.
fn refuse(s: &State, id: &str, peer: &str) -> Result<()> {
    let tx = s.store.db.unchecked_transaction()?;
    erase(&s.home, &s.store, id)?;
    tx.execute("INSERT OR REPLACE INTO project_refused(id,peer) VALUES(?,?)", [id, peer])?;
    tx.execute(
        "DELETE FROM project_refused WHERE peer=?1 AND rowid NOT IN (SELECT rowid FROM project_refused WHERE peer=?1 ORDER BY rowid DESC LIMIT 128)",
        [peer],
    )?;
    tx.commit()?;
    Ok(())
}
/// A friend was unpaired: what they only offered goes, and what both worked on stays to read unless `delete`.
pub(super) fn unpaired(home: &Path, store: &storage::Store, peer: &str, delete: bool) -> Result<()> {
    let tx = store.db.unchecked_transaction()?;
    let ids = tx
        .prepare("SELECT id FROM projects WHERE peer=? AND (state=0 OR ?)")?
        .query_map(params![peer, delete], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for id in ids {
        erase(home, store, &id)?;
    }
    tx.execute("UPDATE projects SET state=2 WHERE peer=?", [peer])?;
    tx.execute("DELETE FROM project_refused WHERE peer=?", [peer])?;
    tx.commit()?;
    Ok(())
}
/// Notes the friend of each project, and the side of each entry, for profiles from before 0.7.0.
pub(super) fn upgrade(store: &storage::Store, me: &str) -> Result<()> {
    let tx = store.db.unchecked_transaction()?;
    let old = tx
        .prepare("SELECT id,body,peer IS NULL FROM projects WHERE theirs IS NULL")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?, r.get::<_, bool>(2)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let peers = store.peers()?;
    for (id, body, unknown) in old {
        let b: Board = store.read(&format!("project/{id}"), body)?;
        let peer = b.peer(me)?;
        tx.execute("UPDATE projects SET theirs=? WHERE id=?", params![b.creator != peer, id])?;
        if !unknown {
            continue; // from a test build of 0.7.0
        }
        let state = if peers.get(&peer).is_some_and(|p| !p.revoked) { OPEN } else { CLOSED };
        tx.execute("UPDATE projects SET peer=?,state=? WHERE id=?", params![peer, state, id])?;
        for n in 0..b.n {
            let entry = tx.query_row("SELECT body FROM project_log WHERE id=? AND n=?", params![id, n], |r| r.get(0))?;
            let ev: Signed = store.read(&format!("project/{id}/{n}"), entry)?;
            tx.execute("UPDATE project_log SET side=? WHERE id=? AND n=?", params![side(&ev), id, n])?;
        }
    }
    tx.commit()?;
    Ok(())
}
fn load(s: &State, id: &str) -> Result<Board> {
    let row = s
        .store
        .db
        .query_row("SELECT body FROM projects WHERE id=?", [id], |r| r.get(0))
        .optional()?;
    match row {
        Some(v) => {
            let b: Board = s.store.read(&format!("project/{id}"), v)?;
            if b.n > 0 && b.counts == [0, 0] {
                return replay(&history(s, &b)?);
            }
            Ok(b)
        }
        None => Ok(Board::default()),
    }
}
fn logged(s: &State, id: &str, n: usize) -> Result<Signed> {
    let data = s.store.db.query_row(
        "SELECT body FROM project_log WHERE id=? AND n=?",
        params![id, n],
        |r| r.get(0),
    )?;
    s.store.read(&format!("project/{id}/{n}"), data)
}
fn commit(s: &State, b: &Board, event: &Signed) -> Result<Board> {
    let next = merge(s, b, event)?;
    let id = &next.id;
    let peer = next.peer(&s.id)?;
    let own = event.entry.actor == s.id;
    if own {
        own_words(&event.entry.action)?;
    }
    let tx = s.store.db.unchecked_transaction()?;
    let state = if b.n > 0 {
        standing(s, id)?
    } else {
        let count = |state: u8| {
            tx.query_row("SELECT count(*) FROM projects WHERE peer=? AND state=?", params![peer, state], |r| r.get::<_, usize>(0))
        };
        // A project the friend started is an invitation until the owner accepts it.
        let state = if next.creator == s.id { OPEN } else { INVITED };
        ensure!(count(OPEN)? < PER_FRIEND, "too many projects with this friend");
        ensure!(state == OPEN || count(INVITED)? < INVITES, "too many invitations");
        state
    };
    ensure!(state != CLOSED, "closed project");
    ensure!(state == OPEN || next.n <= INVITE_ENTRIES, "waiting for the owner");
    let body = s.store.seal(&format!("project/{id}/{0}", b.n), event)?;
    if !own {
        let used = |only: Option<&str>| {
            tx.query_row(
                "SELECT coalesce(sum(length(l.body)),0) FROM project_log l JOIN projects p ON p.id=l.id AND p.theirs=l.side WHERE p.state<2 AND (?1 IS NULL OR p.peer=?1)",
                [only],
                |r| r.get::<_, usize>(0),
            )
        };
        let theirs = used(Some(&peer))? + body.len();
        ensure!(theirs < LOG_FRIEND && (theirs < LOG_SURE || used(None)? + body.len() < LOG_ALL), "project history full");
    }
    tx.execute(
        "INSERT INTO project_log(id,n,body,side) VALUES(?,?,?,?)",
        params![id, b.n, body, side(event)],
    )?;
    tx.execute(
        "INSERT INTO projects(id,body,peer,state,theirs) VALUES(?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body",
        params![id, s.store.seal(&format!("project/{id}"), &next)?, peer, state, next.creator != peer],
    )?;
    tx.commit()?;
    Ok(next)
}
fn check(s: &State, b: &Board, peer: &str) -> Result<()> {
    majlis::trusted(s, peer)?;
    ensure!(b.peer(&s.id)? == peer && s.peers[peer].epoch == b.epoch);
    Ok(())
}
mod planning;
#[cfg(windows)]
pub(super) mod boards;
pub(super) fn retention(s: &State, id: &str) -> Result<usize> {
    Ok(planning::options(s, id)?.keep)
}
/// For the Elauncher tile: active projects, batons the friend passed to this side, projects with news.
pub(super) fn counts(s: &State) -> Result<[usize; 3]> {
    let mut q = s.store.db.prepare("SELECT id,seen,state FROM projects WHERE state<2")?;
    let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, usize>(1)?, r.get::<_, u8>(2)?)))?;
    let mut n = [0; 3];
    for row in rows {
        let (id, seen, state) = row?;
        // An invitation is something to look at, not a project yet.
        if state == INVITED {
            n[2] += 1;
            continue;
        }
        let b = load(s, &id)?;
        let peer = b.peer(&s.id)?;
        if check(s, &b, &peer).is_err() || b.status == "archived" {
            continue;
        }
        n[2] += usize::from(b.n > seen);
        if b.status == "active" {
            n[0] += 1;
            n[1] += usize::from(b.batons.last().is_some_and(|v| v["actor"] != s.id));
        }
    }
    Ok(n)
}
mod relay;
pub(super) use relay::receive;
use relay::*;
fn view(s: &State, b: &Board) -> Result<Value> {
    let seen: usize =
        s.store
            .db
            .query_row("SELECT seen FROM projects WHERE id=?", [&b.id], |r| {
                r.get(0)
            })?;
    let mut v = json!(b);
    planning::decorate(s, b, &mut v)?;
    if standing(s, &b.id)? == CLOSED {
        v["status"] = json!("closed");
    }
    v["me"] = json!(s.id);
    v["local"] = json!(local_sittings(s, &b.id)?);
    v["unread"] = json!(b.n.saturating_sub(seen));
    v["stale"] = json!(
        b.tasks
            .iter()
            .map(|t| t.stale(&s.id, b.days, now()))
            .collect::<Vec<_>>()
    );
    s.store
        .db
        .execute("UPDATE projects SET seen=? WHERE id=?", params![b.n, b.id])?;
    // The page, and what it hands to agents, is made from this. Nothing in it is invisible.
    review::code_all(&mut v);
    Ok(v)
}
pub async fn window(home: &Path, args: &[String]) -> Result<Value> {
    let state = majlis::lookup(home)?;
    let a = args.iter().map(String::as_str).collect::<Vec<_>>();
    if let ["plan", id, head, message, mode] = a.as_slice() {
        return planning::answer(&state, id, head, message, mode).await;
    }
    let b = {
        let s = state.lock().unwrap();
        if let ["list"] = a.as_slice() {
            let mut q = s
                .store
                .db
                .prepare("SELECT id,state FROM projects ORDER BY rowid DESC")?;
            let mut rows = vec![];
            for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u8>(1)?)))? {
                let (id, state) = row?;
                let b = load(&s, &id)?;
                let peer = b.peer(&s.id)?;
                let status = match state {
                    CLOSED => "closed",
                    _ if check(&s, &b, &peer).is_err() => continue,
                    INVITED => "invited",
                    _ => &b.status,
                };
                let alias = s.peers.get(&peer).map_or("", |p| &p.alias);
                rows.push(json!({"id":b.id,"goal":review::coded(&b.goal),"repo":b.repo,"alias":alias,"status":status}));
            }
            return Ok(json!(rows));
        }
        // For the question before a friend is unpaired: how many projects the owner would lose sight of.
        if let ["with", peer] = a.as_slice() {
            let n: usize = s.store.db.query_row("SELECT count(*) FROM projects WHERE peer=? AND state=1", [peer], |r| r.get(0))?;
            return Ok(json!(n));
        }
        if let ["create", peer, raw] = a.as_slice() {
            majlis::trusted(&s, peer)?;
            let e = Entry {
                id: hex::encode(&random()[..8]),
                creator: s.id.clone(),
                guest: peer.to_string(),
                actor: s.id.clone(),
                epoch: s.peers[*peer].epoch.clone(),
                context: None,
                prev: String::new(),
                at: now(),
                action: outside::text(raw)?,
            };
            let b = commit(&s, &Board::default(), &e.sign(&s.sign)?)?;
            return view(&s, &b);
        }
        let b = load(&s, a.get(1).ok_or(anyhow!("project"))?)?;
        let peer = b.peer(&s.id)?;
        match (standing(&s, &b.id)?, a.as_slice()) {
            (CLOSED, ["view", _]) => return view(&s, &b),
            (CLOSED, ["delete", _]) => {
                erase(&s.home, &s.store, &b.id)?;
                return Ok(json!(true));
            }
            // Without archiving first: that writes an entry, and deleting must work on a full disk too.
            (OPEN, ["delete", _]) => {
                refuse(&s, &b.id, &peer)?;
                return Ok(json!(true));
            }
            (INVITED, ["decline", _]) => {
                refuse(&s, &b.id, &peer)?;
                return Ok(json!(true));
            }
            (INVITED, ["accept", _]) => {
                check(&s, &b, &peer)?;
                let tx = s.store.db.unchecked_transaction()?;
                let open: usize = tx.query_row("SELECT count(*) FROM projects WHERE peer=? AND state=1", [&peer], |r| r.get(0))?;
                ensure!(open < PER_FRIEND, "too many projects with this friend");
                tx.execute("UPDATE projects SET state=1 WHERE id=?", [&b.id])?;
                tx.commit()?;
                return view(&s, &b);
            }
            (OPEN, _) => {}
            _ => bail!("not an open project"),
        }
        check(&s, &b, &peer)?;
        match a.as_slice() {
            ["options", _, raw] => {
                planning::configure(&s, &b.id, raw)?;
                return view(&s, &b);
            }
            ["view", _] => return view(&s, &b),
            ["sync", _] => b,
            ["reconnect", _] => {
                planning::mark_active(&s, &b.id, b.status == "active")?;
                b
            }
            ["local", _, nonce, raw] => {
                let mut note = local_sittings(&s, &b.id)?
                    .into_iter()
                    .find(|v| v["nonce"] == *nonce)
                    .ok_or(anyhow!("unknown sitting"))?;
                let input: Value = outside::text(raw)?;
                ensure!(
                    raw.len() <= 32768
                        && input["recap"].is_string()
                        && input["checkpoint"].as_u64().is_some_and(|n| n <= 10000)
                );
                note["recap"] = input["recap"].clone();
                note["checkpoint"] = input["checkpoint"].clone();
                note["steps"] = input["steps"].clone();
                save_sitting(&s, &b.id, nonce, &note)?;
                return Ok(json!(true));
            }
            ["continue", _] => {
                ensure!(b.status == "active" && b.version > 0);
                let local = local_sittings(&s, &b.id)?;
                let cp = b
                    .timeline
                    .iter()
                    .chain(local.iter())
                    .max_by_key(|v| v["at"].as_u64())
                    .and_then(|v| v["checkpoint"].as_u64())
                    .unwrap_or(0);
                return Ok(
                    json!({"peer":peer,"workspace":format!("kl/{}@{}",b.id,cp),"scope":scope(&b)}),
                );
            }
            ["handoff", _, i, path] => {
                let i = i.parse::<usize>()?;
                let me = s.id.clone();
                let path = PathBuf::from(path);
                drop(s);
                return preflight(&b, &me, i, &path);
            }
            ["logoff", _, head, path, raw] => {
                ensure!(*head == b.head);
                let action: Action = outside::text(raw)?;
                ensure!(matches!(action, Action::Baton { .. }));
                own_words(&action)?;
                let ev = Entry {
                    id: b.id.clone(),
                    creator: b.creator.clone(),
                    guest: b.guest.clone(),
                    epoch: b.epoch.clone(),
                    actor: s.id.clone(),
                    prev: b.head.clone(),
                    at: now(),
                    context: Some(b.context(&action)?),
                    action,
                }
                .sign(&s.sign)?;
                b.next(&ev)?;
                let me = s.id.clone();
                drop(s);
                checkpoint_branches(&b, &me, Path::new(path))?;
                let s = state.lock().unwrap();
                check(&s, &b, &peer)?;
                ensure!(load(&s, &b.id)?.head == b.head);
                let updated = commit(&s, &b, &ev)?;
                planning::mark_active(&s, &b.id, false)?;
                return view(&s, &updated);
            }
            ["act", _, head, raw] => {
                ensure!(*head == b.head, "refresh project");
                let action: Action = outside::text(raw)?;
                ensure!(!matches!(
                    action,
                    Action::Reply { .. } | Action::Baton { .. }
                ));
                let e = Entry {
                    context: Some(b.context(&action)?),
                    id: b.id.clone(),
                    creator: b.creator.clone(),
                    guest: b.guest.clone(),
                    actor: s.id.clone(),
                    epoch: b.epoch.clone(),
                    prev: b.head.clone(),
                    at: now(),
                    action,
                }
                .sign(&s.sign)?;
                return view(&s, &commit(&s, &b, &e)?);
            }
            _ => bail!("invalid project command"),
        }
    };
    sync(&state, b.clone()).await?;
    let s = state.lock().unwrap();
    view(&s, &load(&s, &b.id)?)
}
fn local_sittings(s: &State, id: &str) -> Result<Vec<Value>> {
    let mut q = s
        .store
        .db
        .prepare("SELECT nonce,body FROM project_sittings WHERE id=? ORDER BY rowid")?;
    let mut rows = q.query([id])?;
    let mut notes = vec![];
    while let Some(row) = rows.next()? {
        let nonce: String = row.get(0)?;
        notes.push(
            s.store
                .read(&format!("sitting/{id}/{nonce}"), row.get(1)?)?,
        );
    }
    Ok(notes)
}
fn save_sitting(s: &State, id: &str, nonce: &str, v: &Value) -> Result<()> {
    s.store.db.execute("INSERT INTO project_sittings VALUES(?,?,?) ON CONFLICT(id,nonce) DO UPDATE SET body=excluded.body",params![id,nonce,s.store.seal(&format!("sitting/{id}/{nonce}"),v)?])?;
    Ok(())
}
pub(super) fn binding(s: &State, peer: &str, workspace: &str, scope: &str) -> Result<()> {
    if let Some(rest) = workspace.strip_prefix("kl/") {
        let (id, cp) = rest.split_once('@').ok_or(anyhow!("checkpoint"))?;
        let b = load(s, id)?;
        check(s, &b, peer)?;
        accepted(s, id)?;
        ensure!(
            cp.parse::<u32>()? <= 10000
                && b.status == "active"
                && b.version > 0
                && scope == self::scope(&b)
        );
    }
    Ok(())
}
pub(super) fn ended(s: &State, workspace: &str, nonce: &str, cards: usize) -> Result<()> {
    if let Some((id, _)) = workspace
        .strip_prefix("kl/")
        .and_then(|v| v.split_once('@'))
    {
        ensure!(
            s.store.db.query_row(
                "SELECT count(*) FROM project_sittings WHERE id=?",
                [id],
                |r| r.get::<_, usize>(0)
            )? < 256
        );
        save_sitting(
            s,
            id,
            nonce,
            &json!({"nonce":nonce,"at":now(),"actor":s.id,"cards":cards,"checkpoint":0}),
        )?;
    }
    Ok(())
}
// Only use object IDs from the selected clone. No checkout, hooks, custom
// merge drivers or writes to the clone. Missing objects are a hard failure.
fn git_local() -> std::process::Command {
    let mut command = std::process::Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            command.env_remove(k);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .args(["-c", "core.hooksPath=NUL", "-c", "core.fsmonitor=false"]);
    command
}
fn checkpoint_branches(b: &Board, me: &str, path: &Path) -> Result<()> {
    for (i, t) in b.tasks.iter().enumerate() {
        if t.owner != me || t.status == "done" {
            continue;
        }
        ensure!(path.is_absolute() && path.join(".git").is_dir());
        let branch = &b.branches[i];
        let head = revision(path, branch)?;
        let reference = format!("refs/kinlink/checkpoints/{branch}/{head}");
        ensure!(
            git_local()
                .arg("-C")
                .arg(path)
                .args(["update-ref", &reference, &head])
                .status()?
                .success()
        );
    }
    Ok(())
}
fn revision(path: &Path, branch: &str) -> Result<String> {
    let result = git_local()
        .arg("-C")
        .arg(path)
        .args([
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("refs/heads/{branch}^{{commit}}"),
        ])
        .output()?;
    let oid = std::str::from_utf8(&result.stdout)?.trim();
    ensure!(result.status.success() && oid.len() == 40 && hex::decode(oid).is_ok());
    Ok(oid.into())
}
#[cfg(windows)]
pub(super) fn push_guard(
    s: &Shared,
    id: &str,
    repo: &str,
    branch: &str,
    sha: &str,
    path: &Path,
) -> Result<()> {
    let (board, me) = {
        let state = s.lock().unwrap();
        let b = load(&state, id)?;
        check(&state, &b, &b.peer(&state.id)?)?;
        accepted(&state, id)?;
        (b, state.id.clone())
    };
    ensure!(board.repo == repo);
    let i = board
        .tasks
        .iter()
        .enumerate()
        .position(|(i, _)| branch == board.branches[i])
        .ok_or(anyhow!("task branch"))?;
    let report = preflight(&board, &me, i, path)?;
    ensure!(report["head"] == sha && report["warnings"] == json!([]));
    let state = s.lock().unwrap();
    ensure!(load(&state, id)?.head == board.head);
    Ok(())
}
fn preflight(b: &Board, me: &str, i: usize, path: &Path) -> Result<Value> {
    ensure!(
        b.status == "active"
            && path.is_absolute()
            && path.join(".git").is_dir()
            && b.tasks
                .get(i)
                .is_some_and(|t| t.owner == me && t.status != "done")
    );
    let branch = b.branches[i].clone();
    let head = revision(path, &branch)?;
    let tmp = tempfile::Builder::new().prefix("kl-merge-").tempdir()?;
    for folder in ["objects", "refs"] {
        std::fs::create_dir(tmp.path().join(folder))?;
    }
    std::fs::write(tmp.path().join("HEAD"), "ref: refs/heads/main\n")?;
    let objects = std::env::join_paths([path.join(".git/objects")])?;
    let mut warnings = vec![];
    for other in std::iter::once("main".to_string()).chain(
        b.tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.owner.is_empty() && t.owner != me && t.status != "done")
            .map(|(j, _)| b.branches[j].clone()),
    ) {
        let Ok(base) = revision(path, &other) else {
            warnings.push(json!({"branch":other,"conflict":false}));
            continue;
        };
        let result = git_local()
            .current_dir(tmp.path())
            .env("GIT_DIR", tmp.path())
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &objects)
            .args(["merge-tree", "--write-tree", &base, &head])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()?;
        if !result.status.success() {
            warnings.push(json!({"branch":other,"conflict":result.status.code()==Some(1)}));
        }
    }
    Ok(json!({"branch":branch,"head":head,"warnings":warnings}))
}
#[cfg(all(test, windows))]
mod tests;
