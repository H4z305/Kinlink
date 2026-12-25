//! A board: agreed steps, each done by an agent in the owner's Orca, by the owner, or by a friend on their own PC.
//!
//! The owner approves a board as a whole, by its digest, after seeing the exact text of each step. Nothing a friend sends
//! can start, change or steer a worker: their words only ever fill a draft, and a step that waits for a friend's step
//! waits for the owner's click as well.
use super::*;
use rusqlite::{OptionalExtension, params};
mod engine;
pub mod link;
mod orca;
pub(crate) use engine::draft_step;
pub use engine::{from_spec, monitor, window};
pub use orca::desk;
pub(crate) use orca::{add_to_orca, open_in_orca, orca_agents, orca_folders, plain, run_child};

pub(super) const STEPS: usize = 24;
const BOARDS: usize = 64;
const TEXT: usize = 8192;
/// At most this many workers at the same time, over all boards.
pub(super) const MOST: usize = 4;
pub(super) const EFFORTS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Now {
    /// Something it depends on isn't done, or no place is free.
    #[default]
    Waiting,
    /// It is the owner's turn: to do it, or to start it.
    Ready,
    /// The agent has no allowance left. `until` says when it has again.
    Held,
    Starting,
    Running,
    Asks,
    Done,
    Failed,
    Stopped,
    /// Orca didn't say whether it started or ended. Kinlink never starts such a step again by itself.
    Unclear,
}
impl Now {
    /// A worker may exist.
    pub(super) fn live(self) -> bool {
        matches!(self, Now::Starting | Now::Running | Now::Asks | Now::Unclear)
    }
    fn open(self) -> bool {
        matches!(self, Now::Waiting | Now::Ready | Now::Held)
    }
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub(super) struct Ask {
    pub id: String,
    pub text: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Step {
    pub id: String,
    pub title: String,
    /// Exactly what the worker gets.
    pub text: String,
    /// Places in the list, always before this one.
    pub deps: Vec<usize>,
    pub friend: bool,
    pub orca: bool,
    pub agent: String,
    pub model: String,
    pub effort: String,
    /// The draft came with words of a friend.
    pub theirs: bool,
    /// The task of a shared project that this step stands for.
    pub task: String,
    pub now: Now,
    pub why: String,
    pub until: Option<u64>,
    /// What Orca or the worker said about a failure. Shown as quoted text only.
    pub said: String,
    /// The owner clicked Start on this step.
    pub go: bool,
    /// The owner wants it started without looking at the allowance.
    pub force: bool,
    /// Stop it as soon as it has started.
    pub cancel: bool,
    /// Kinlink's own worker, by Orca's ID for it.
    pub dispatch: String,
    pub before: Vec<String>,
    pub since: u64,
    pub ended: u64,
    pub ask: Option<Ask>,
    pub answered: Vec<String>,
    pub report: String,
    pub shared: bool,
    pub told: String,
    pub told_at: u64,
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Place {
    pub id: String,
    pub path: String,
    pub name: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Board {
    pub id: String,
    pub name: String,
    pub project: String,
    pub place: Place,
    pub limit: usize,
    /// The digest the owner approved. Empty in a draft.
    pub approved: String,
    pub made: u64,
    pub paused: bool,
    /// Orca's IDs for the Run and for the one terminal Kinlink opened to speak from.
    pub run: String,
    pub desk: String,
    /// Why Orca can't be used right now, and when to try again.
    pub trouble: String,
    pub again: u64,
    pub steps: Vec<Step>,
}
/// What the page may send for a draft.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    name: String,
    #[serde(default)]
    place: Place,
    limit: usize,
    steps: Vec<Line>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    #[serde(default)]
    id: String,
    title: String,
    text: String,
    #[serde(default)]
    deps: Vec<usize>,
    #[serde(default)]
    friend: bool,
    #[serde(default)]
    orca: bool,
    #[serde(default)]
    agent: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    effort: String,
}
pub(super) fn key(prefix: &str) -> String {
    format!("{prefix}{}", hex::encode(&random()[..8]))
}
fn hash(v: &impl Serialize) -> Result<String> {
    Ok(hex::encode(ring::digest::digest(&ring::digest::SHA256, &serde_json::to_vec(v)?)))
}
fn words(s: &str, most: usize, lines: bool) -> bool {
    !s.trim().is_empty() && s.len() <= most && !s.contains(review::smuggled) && !s.contains(|c: char| c.is_control() && !(lines && c == '\n'))
}
/// A name Orca gave for an agent or a model. It becomes an argument of a command, so it can't look like an option.
pub(super) fn name(s: &str, most: usize) -> bool {
    !s.is_empty() && s.len() <= most && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-/:[]".contains(&b))
}
impl Board {
    /// Everything a worker's start depends on. The page shows the same, and the owner approves this.
    pub(super) fn digest(&self) -> Result<String> {
        let steps: Vec<_> = self.steps.iter()
            .map(|s| (&s.id, &s.title, &s.text, &s.deps, s.friend, s.orca, &s.agent, &s.model, &s.effort)).collect();
        hash(&("kinlink-board-1", &self.id, &self.name, &self.project, &self.place.id, &self.place.path, self.limit, steps))
    }
    pub(super) fn on(&self) -> bool {
        !self.approved.is_empty()
    }
    pub(super) fn step(&mut self, id: &str) -> Result<&mut Step> {
        self.steps.iter_mut().find(|s| s.id == id).ok_or(anyhow!("no such step"))
    }
    pub(super) fn live(&self) -> usize {
        self.steps.iter().filter(|s| s.orca && !s.friend && s.now.live()).count()
    }
    pub(super) fn finished(&self) -> bool {
        self.steps.iter().all(|s| s.now == Now::Done)
    }
    fn write(&mut self, raw: &str) -> Result<()> {
        ensure!(!self.on() && self.live() == 0, "not a draft");
        let d: Draft = outside::text(raw)?;
        ensure!(words(&d.name, 120, false) && (1..=MOST).contains(&d.limit) && d.steps.len() <= STEPS, Reason::BadText);
        let mut steps = vec![];
        for (i, l) in d.steps.into_iter().enumerate() {
            let old = self.steps.iter().find(|s| !l.id.is_empty() && s.id == l.id);
            ensure!(l.id.is_empty() || old.is_some(), "unknown step");
            ensure!(l.deps.len() <= STEPS && l.deps.iter().all(|d| *d < i), "a step can only wait for one before it");
            let orca = l.orca && !l.friend;
            ensure!(words(&l.title, 120, false) && words(&l.text, TEXT, true), Reason::BadText);
            ensure!(!orca || name(&l.agent, 32), "agent");
            ensure!(l.model.is_empty() || name(&l.model, 80), "model");
            ensure!(l.effort.is_empty() || (!l.model.is_empty() && EFFORTS.contains(&l.effort.as_str())), "effort");
            let mut s = Step {
                id: old.map_or_else(|| key("s"), |o| o.id.clone()),
                theirs: old.is_some_and(|o| o.theirs),
                task: old.map(|o| o.task.clone()).unwrap_or_default(),
                before: old.map(|o| o.before.iter().chain([&o.dispatch]).filter(|d| !d.is_empty()).cloned().collect()).unwrap_or_default(),
                title: l.title, text: l.text, deps: l.deps, friend: l.friend, orca, ..Default::default()
            };
            if orca {
                (s.agent, s.model, s.effort) = (l.agent, l.model, l.effort);
            }
            // What is done stays done, with the words it was done under.
            if let Some(o) = old.filter(|o| o.now == Now::Done) {
                s = Step { deps: s.deps, ..o.clone() };
            }
            steps.push(s);
        }
        let mut seen = std::collections::HashSet::new();
        ensure!(steps.iter().all(|s| seen.insert(s.id.clone())), "a step twice");
        ensure!(d.place == Place::default() || orca::place(&d.place), "place");
        (self.name, self.place, self.limit, self.steps) = (d.name, d.place, d.limit, steps);
        Ok(())
    }
    /// The owner's yes to exactly what the page showed.
    fn approve(&mut self, digest: &str) -> Result<()> {
        ensure!(!self.on() && !self.steps.is_empty() && self.digest()? == digest, "the board changed; look at it again");
        ensure!(self.steps.iter().all(|s| !s.orca || s.friend) || orca::place(&self.place), "choose a place first");
        self.approved = digest.into();
        self.paused = false;
        (self.trouble, self.again) = Default::default();
        Ok(())
    }
    /// Moves every step that can move, and names the one Orca step to start now, if any. `busy` counts the workers of other
    /// boards. `quota` says until when an agent has no allowance left.
    pub(super) fn next(&mut self, busy: usize, quota: impl Fn(&str) -> Option<Option<u64>>) -> Option<String> {
        if !self.on() || self.digest().ok().as_ref() != Some(&self.approved) {
            return None;
        }
        let mut free = self.limit.min(MOST).saturating_sub(self.live());
        if busy + self.live() >= MOST {
            free = 0;
        }
        let mut start = None;
        for i in 0..self.steps.len() {
            let deps = self.steps[i].deps.clone();
            let ready = deps.iter().all(|d| self.steps[*d].now == Now::Done);
            let from_friend = deps.iter().any(|d| self.steps[*d].friend);
            let s = &mut self.steps[i];
            if !s.now.open() || s.friend {
                continue;
            }
            (s.now, s.until) = (Now::Waiting, None);
            s.why.clear();
            if !ready {
                s.why = "inputs".into();
            } else if !s.orca {
                s.now = Now::Ready;
            } else if from_friend && !s.go {
                // A friend's "done" is a message of theirs. It opens the way, and the owner decides.
                (s.now, s.why) = (Now::Ready, "after_friend".into());
            } else if self.paused {
                s.why = "paused".into();
            } else if let Some(until) = (!s.force).then(|| quota(&s.agent)).flatten() {
                (s.now, s.why, s.until) = (Now::Held, "quota".into(), until);
            } else if free == 0 || start.is_some() {
                s.why = "limit".into();
            } else {
                start = Some(s.id.clone());
            }
        }
        start
    }
    fn view(&self) -> Result<Value> {
        let mut v = json!(self);
        v["digest"] = json!(self.digest()?);
        v["on"] = json!(self.on());
        v["finished"] = json!(self.finished());
        for s in v["steps"].as_array_mut().into_iter().flatten() {
            if let Some(s) = s.as_object_mut() {
                for hide in ["before", "answered", "told", "told_at"] {
                    s.remove(hide);
                }
            }
        }
        if let Some(v) = v.as_object_mut() {
            for hide in ["run", "desk", "again", "approved"] {
                v.remove(hide);
            }
        }
        review::code_all(&mut v);
        Ok(v)
    }
}
impl State {
    pub(super) fn boards(&self) -> Result<Vec<Board>> {
        let mut q = self.store.db.prepare("SELECT id,body FROM boards ORDER BY rowid DESC")?;
        q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?
            .map(|row| { let (id, body) = row?; self.store.read(&format!("board/{id}"), body) }).collect()
    }
    pub(super) fn board(&self, id: &str) -> Result<Board> {
        let body = self.store.db.query_row("SELECT body FROM boards WHERE id=?", [id], |r| r.get(0)).optional()?;
        self.store.read(&format!("board/{id}"), body.ok_or(anyhow!("no such board"))?)
    }
    fn keep(&self, b: &Board) -> Result<()> {
        let body = self.store.seal(&format!("board/{}", b.id), b)?;
        self.store.db.execute(
            "INSERT INTO boards VALUES(?,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body", params![b.id, body])?;
        Ok(())
    }
    /// A new draft. Text that isn't the owner's own arrives with `theirs`, coded, and stays a draft until approved.
    fn draft(&self, title: &str, project: &str, steps: Vec<Step>) -> Result<Board> {
        let n: usize = self.store.db.query_row("SELECT count(*) FROM boards", [], |r| r.get(0))?;
        ensure!(n < BOARDS && steps.len() <= STEPS, "too many");
        let title: String = review::coded(title).chars().filter(|c| !c.is_control()).take(60).collect();
        let b = Board { id: key("b"), name: if title.trim().is_empty() { "Board".into() } else { title },
            project: project.into(), limit: 2, made: now(), steps, ..Default::default() };
        self.keep(&b)?;
        Ok(b)
    }
}
#[cfg(test)]
pub(crate) mod tests;
