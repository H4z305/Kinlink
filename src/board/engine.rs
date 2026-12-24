//! Runs the approved boards. One thread looks every few seconds, and only while a board has something to do. No lock is
//! held while Orca answers, and every change is saved before the next command, so a restart goes on where it stopped.
use super::{orca::{Cli, Fail, Mail, Row}, *};
use std::{collections::HashSet, sync::{Condvar, LazyLock}, time::Duration};

const LOOK: Duration = Duration::from_secs(4);
/// How long a start without an answer may stay unexplained.
const LOST: u64 = 300;
static WAKE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
/// Starts this process is waiting for. One that is saved as starting and isn't here was cut off by a restart.
static STARTS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

fn hurry() {
    *WAKE.0.lock().unwrap() = true;
    WAKE.1.notify_all();
}
/// Runs for as long as the program.
pub fn monitor(home: &Path) {
    let home = home.to_owned();
    std::thread::spawn(move || loop {
        {
            let (flag, _) = WAKE.1.wait_timeout_while(WAKE.0.lock().unwrap(), LOOK, |now| !*now).unwrap();
            let mut flag = flag;
            *flag = false;
        }
        if let Ok(s) = majlis::lookup(&home) {
            let _ = round(&s, &home);
        }
    });
}
pub(super) fn change<T>(s: &Shared, id: &str, f: impl FnOnce(&State, &mut Board) -> Result<T>) -> Result<T> {
    let st = s.lock().unwrap();
    let mut b = st.board(id)?;
    let before = serde_json::to_vec(&b)?;
    let v = f(&st, &mut b)?;
    // A board can wait for a person for days. Looking at it every few seconds writes nothing.
    if serde_json::to_vec(&b)? != before {
        st.keep(&b)?;
    }
    Ok(v)
}
/// Until when an agent has no allowance left. `Some(None)`: used up, and nobody said until when. What was used stays used
/// until the reset, however old the number is.
pub(super) fn used_up(pools: &Value, agent: &str, t: u64) -> Option<Option<u64>> {
    let p = pools.get(agent).filter(|_| matches!(agent, "codex" | "claude"))?;
    let out: Vec<_> = ["5h", "7d"].iter().map(|k| &p[k])
        .filter(|w| w["band"] == "CRITICAL" || w["used"].as_f64().is_some_and(|u| u >= 95.) && w["reset"].as_u64().is_some_and(|r| r > t))
        .map(|w| w["reset"].as_u64()).collect();
    (!out.is_empty()).then(|| out.into_iter().flatten().max())
}
fn pools(home: &Path) -> Value {
    quota::report(home, &[]).map(|mut v| v["pools"].take()).unwrap_or_default()
}
/// What Orca shows about this board's Run, put into its steps. Only workers of steps of this board count.
pub(super) fn apply(b: &mut Board, rows: &[Row], mail: &[Mail], starting: &HashSet<String>, t: u64) {
    let known: HashSet<String> = b.steps.iter().flat_map(|s| s.before.iter().chain([&s.dispatch])).cloned().collect();
    let mut strange = rows.iter().filter(|r| !known.contains(&r.dispatch));
    // Workers start one at a time. So one unknown worker in this Run belongs to the one start without an answer.
    let found = match (strange.next(), strange.next()) { (Some(r), None) => Some(r), _ => None };
    for s in b.steps.iter_mut().filter(|s| s.orca && !s.friend) {
        if matches!(s.now, Now::Starting | Now::Unclear) && s.dispatch.is_empty() && !starting.contains(&s.id) {
            (s.now, s.why) = (Now::Unclear, "start_unclear".into());
            if let Some(r) = found {
                s.dispatch = r.dispatch.clone();
            } else if t.saturating_sub(s.since) > LOST {
                (s.now, s.why, s.ended) = (Now::Failed, "not_started".into(), t);
            }
        }
        if !s.now.live() || s.dispatch.is_empty() {
            continue;
        }
        let Some(row) = rows.iter().find(|r| r.dispatch == s.dispatch) else {
            (s.now, s.why) = (Now::Unclear, "lost".into());
            continue;
        };
        let (mut ask, mut alarm) = (None, None);
        for m in mail.iter().filter(|m| m.dispatch == s.dispatch) {
            match m.kind {
                "question" => ask = Some(m),
                "answer" => {
                    if !s.answered.contains(&m.id) { s.answered.push(m.id.clone()) }
                    alarm = None;
                }
                "done" => (s.report, alarm) = (m.text.clone(), None),
                _ => alarm = Some(m),
            }
        }
        let quota = alarm.is_some_and(|m| m.resets.is_some_and(|r| r > t) || m.stop.contains("rate"));
        s.until = alarm.and_then(|m| m.resets).filter(|r| *r > t);
        let said = alarm.map(|m| m.text.clone()).unwrap_or_default();
        s.ask = None;
        match row.outcome {
            "succeeded" => (s.now, s.why, s.ended) = (Now::Done, String::new(), t),
            "stopped" => (s.now, s.why, s.ended) = (Now::Stopped, "in_orca".into(), t),
            "failed" => {
                let why = if quota { "quota" } else if s.report.is_empty() { "ended" } else { "reported" };
                (s.now, s.why, s.ended) = (Now::Failed, why.into(), t);
                // Without a word from the worker, what Orca said about the start stays.
                if !s.report.is_empty() { s.said = s.report.clone() } else if !said.is_empty() { s.said = said }
            }
            _ => {
                let ask = ask.filter(|m| !s.answered.contains(&m.id));
                s.ask = ask.map(|m| Ask { id: m.id.clone(), text: m.text.clone() });
                s.now = if s.ask.is_some() { Now::Asks } else { Now::Running };
                s.why = if quota { "quota" } else if alarm.is_some() || row.look && s.ask.is_none() { "look" } else { "" }.into();
                s.said = said;
            }
        }
    }
}
fn round(s: &Shared, home: &Path) -> Result<()> {
    let boards = s.lock().unwrap().boards()?;
    // A finished board is left alone once its terminal is closed and the project knows.
    let open = |b: &&Board| !b.desk.is_empty() || b.on() && (!b.finished() || b.steps.iter().any(|s| !s.task.is_empty() && !s.friend && s.told != "done"));
    for b in boards.iter().filter(open) {
        let busy = boards.iter().filter(|o| o.id != b.id).map(Board::live).sum();
        // One board's trouble is no reason to leave out the others. What it was is saved with the board.
        let _ = tick(s, home, &b.id, busy);
    }
    Ok(())
}
fn trouble(s: &Shared, id: &str, f: &Fail) -> Result<()> {
    change(s, id, |_, b| {
        b.trouble = f.word().into();
        b.again = now() + if *f == Fail::NoDesk { 0 } else { 20 };
        if *f == Fail::NoDesk {
            b.desk.clear();
        }
        Ok(())
    })
}
pub(super) fn tick(s: &Shared, home: &Path, id: &str, busy: usize) -> Result<()> {
    let b = change(s, id, |st, b| {
        project::boards::mirror(st, b);
        Ok(b.clone())
    })?;
    let quiet = now() < b.again;
    if b.live() > 0 && !quiet && !b.run.is_empty() {
        let seen = Cli::find().and_then(|c| Ok((c.rows(&b.run)?, c.mail(&b.run)?)));
        match seen {
            Ok((rows, mail)) => change(s, id, |_, b| {
                apply(b, &rows, &mail, &STARTS.lock().unwrap(), now());
                b.trouble.clear();
                Ok(())
            })?,
            Err(f) => return trouble(s, id, &f),
        }
    }
    let off = link::choice(home).works != "yes";
    let used = pools(home);
    let start = change(s, id, |st, b| {
        let start = b.next(busy, |agent| used_up(&used, agent, now()));
        if off && start.is_some() {
            b.trouble = "orca_off".into();
        } else if !off && b.trouble == "orca_off" {
            b.trouble.clear();
        }
        project::boards::tell(st, b);
        Ok(start.filter(|_| !off))
    })?;
    if let Some(step) = start.filter(|_| !quiet) {
        return match launch(s, home, id, &step, busy) {
            Ok(()) => { hurry(); Ok(()) }
            Err(f) => trouble(s, id, &f),
        };
    }
    let b = s.lock().unwrap().board(id)?;
    if !b.desk.is_empty() && b.live() == 0 && (b.finished() || !b.on()) && !quiet {
        if let Ok(cli) = Cli::find() {
            cli.close_desk(&b.desk);
        }
        change(s, id, |_, b| { b.desk.clear(); Ok(()) })?;
    }
    Ok(())
}
/// Kinlink's own terminal in Orca, and this board's Run bound to it.
fn stand(s: &Shared, cli: &Cli, id: &str) -> std::result::Result<Board, Fail> {
    let load = || s.lock().unwrap().board(id).map_err(|_| Fail::Odd);
    let keep = |f: &dyn Fn(&mut Board)| change(s, id, |_, b| { f(b); Ok(()) }).map_err(|_| Fail::Odd);
    let mut b = load()?;
    if b.desk.is_empty() {
        let kl = orca::kl().ok_or(Fail::Odd)?;
        let desk = cli.open_desk(&b.place, &kl)?;
        keep(&|b| b.desk = desk.clone())?;
        if !b.run.is_empty() {
            cli.take_run(&desk, &b.run)?;
        }
        b = load()?;
    }
    if b.run.is_empty() {
        let run = cli.open_run(&b.desk, &b.id)?;
        keep(&|b| b.run = run.clone())?;
        b = load()?;
    }
    Ok(b)
}
struct Mark(String);
impl Drop for Mark {
    fn drop(&mut self) {
        STARTS.lock().unwrap().remove(&self.0);
    }
}
fn launch(s: &Shared, home: &Path, id: &str, step: &str, busy: usize) -> std::result::Result<(), Fail> {
    let cli = Cli::find()?;
    cli.ready()?;
    let b = stand(s, &cli, id)?;
    if !cli.places()?.iter().any(|p| p.id == b.place.id && p.path == b.place.path) {
        let gone = |b: &mut Board| { let s = b.step(step)?; (s.now, s.why, s.ended) = (Now::Failed, "place_gone".into(), now()); Ok(()) };
        return change(s, id, |_, b| gone(b)).map_err(|_| Fail::Odd);
    }
    // The allowance as it is now, not as it was when the owner last looked.
    if b.steps.iter().any(|s| s.id == step && s.agent == "codex") {
        usage::renew(home);
    }
    let used = pools(home);
    STARTS.lock().unwrap().insert(step.into());
    let _mark = Mark(step.into());
    let ready = change(s, id, |_, b| {
        // Between the choice and now the owner may have paused the board or opened it again. The digest covers every word.
        if b.next(busy, |agent| used_up(&used, agent, now())).as_deref() != Some(step) {
            return Ok(None);
        }
        let n = b.steps.iter().position(|s| s.id == step).unwrap_or(0);
        let s = &mut b.steps[n];
        (s.now, s.since, s.ended, s.cancel) = (Now::Starting, now(), 0, false);
        for t in [&mut s.why, &mut s.said, &mut s.report, &mut s.dispatch] { t.clear() }
        b.trouble.clear();
        Ok(Some((b.clone(), n)))
    }).map_err(|_| Fail::Odd)?;
    let Some((b, n)) = ready else { return Ok(()) };
    let said = cli.start(&b, &b.steps[n], n + 1);
    // Orca can say no and have a worker all the same. It counts as refused only when the Run shows nothing new.
    let known = |d: &String| b.steps.iter().any(|s| s.dispatch == *d || s.before.contains(d));
    let nothing = matches!(said, Err(Fail::Refused(_))) && cli.rows(&b.run).is_ok_and(|rows| rows.iter().all(|r| known(&r.dispatch)));
    let mut stop = None;
    let back = change(s, id, |_, b| {
        let own = b.run.clone();
        let s = b.step(step)?;
        Ok(match said {
            Ok(new) if new.run.as_ref().is_none_or(|r| *r == own) => {
                (s.now, s.dispatch) = (Now::Running, new.dispatch.clone());
                if s.cancel { stop = Some(new.dispatch) }
                None
            }
            Err(Fail::Refused(words)) => {
                s.said = words;
                (s.now, s.why, s.ended) = if nothing { (Now::Failed, "refused".into(), now()) } else { (Now::Unclear, "start_unclear".into(), 0) };
                None
            }
            // These come before anything is started.
            Err(f @ (Fail::NoDesk | Fail::Missing | Fail::Old)) => { s.now = Now::Waiting; Some(f) }
            _ => { (s.now, s.why) = (Now::Unclear, "start_unclear".into()); None }
        })
    }).map_err(|_| Fail::Odd)?;
    if let Some(dispatch) = stop {
        halt(s, &cli, id, step, &dispatch).map_err(|_| Fail::Odd)?;
    }
    back.map_or(Ok(()), Err)
}
/// Stops one worker that this board started, by its ID, after Orca has shown it in this board's own Run.
fn halt(s: &Shared, cli: &Cli, id: &str, step: &str, dispatch: &str) -> Result<()> {
    let run = s.lock().unwrap().board(id)?.run;
    let there = cli.rows(&run).map(|r| r.iter().any(|r| r.dispatch == dispatch && r.outcome == "in_progress"));
    let done = match there {
        Ok(false) => return Ok(()),
        Ok(true) => cli.stop(dispatch),
        Err(f) => Err(f),
    };
    change(s, id, |_, b| {
        let s = b.step(step)?;
        if s.dispatch == dispatch && s.now.live() {
            s.ask = None;
            (s.now, s.why, s.ended) = if done.is_ok() { (Now::Stopped, "by_you".into(), now()) } else { (Now::Unclear, "stop_unclear".into(), 0) };
        }
        Ok(())
    })
}
fn view(s: &State, b: &Board) -> Result<Value> {
    let mut v = b.view()?;
    project::boards::results(s, b, &mut v);
    Ok(v)
}
/// Which agent, model and effort fit a step: the owner's routing table, then what is left of the allowance.
fn suggest(home: &Path, class: &str, title: &str, agents: &[String]) -> Result<Value> {
    let has = |words: &[&str]| { let t = title.to_lowercase(); words.iter().any(|w| t.contains(w)) };
    let class = match class {
        "auto" if has(&["security", "threat", "permission", "أمان", "أمني"]) => "security",
        "auto" if has(&["review", "check", "test", "مراجعة", "اختبار"]) => "review",
        "auto" if has(&["design", "screen", "page", "button", "style", "تصميم", "واجهة", "صفحة"]) => "ui",
        "auto" if has(&["architecture", "structure", "plan ", "بنية", "هيكل"]) => "architecture",
        "auto" if has(&["typo", "rename", "spelling", "إملائ"]) => "trivial",
        "auto" => "everyday",
        c => c,
    };
    // The author of a review's subject isn't known here. Saying the other one keeps the table's own first choice.
    let v = quota::report(home, &[class.into(), if class == "review" { "codex".into() } else { String::new() }])?;
    let (a, t) = (&v["advice"], now());
    let first = a["pool"].as_str().unwrap_or_default();
    let fits = |id: &str| agents.iter().any(|x| x == id) && used_up(&v["pools"], id, t).is_none();
    let tight = matches!(a["action"].as_str(), Some("stop_pool" | "blocked_step_down"));
    let other = ["claude", "codex"].into_iter().chain(agents.iter().map(String::as_str)).find(|id| *id != first && fits(id));
    let (agent, model, effort, why) = if fits(first) && !(tight && other.is_some()) {
        (first, a["model"].as_str().unwrap_or_default(), a["effort"].as_str().unwrap_or_default(), if tight { "tight" } else { "table" })
    } else if let Some(o) = other {
        (o, "", "", if agents.iter().any(|x| x == first) { "allowance" } else { "table_missing" })
    } else {
        (agents.first().map_or("", String::as_str), "", "", "allowance")
    };
    Ok(json!({"class":class,"agent":agent,"model":model,"effort":effort,"why":why,"until":used_up(&v["pools"], agent, t).flatten()}))
}
fn command(s: &Shared, home: &Path, a: &[&str]) -> Result<Value> {
    let seen = |id: &str| { let st = s.lock().unwrap(); view(&st, &st.board(id)?) };
    match a {
        ["list"] => {
            let st = s.lock().unwrap();
            let count = |b: &Board, n: Now| b.steps.iter().filter(|s| s.now == n).count();
            Ok(json!(st.boards()?.iter().map(|b| json!({"id":b.id,"name":review::coded(&b.name),"on":b.on(),"paused":b.paused,"project":b.project,"made":b.made,"steps":b.steps.len(),
                "done":count(b, Now::Done),"running":count(b, Now::Running)+count(b, Now::Starting),"asks":count(b, Now::Asks),"ready":count(b, Now::Ready),
                "failed":count(b, Now::Failed)+count(b, Now::Unclear)})).collect::<Vec<_>>()))
        }
        ["view", id] => seen(id),
        ["draft", "own", name] => {
            ensure!(words(name, 120, false), Reason::BadText);
            let st = s.lock().unwrap();
            view(&st, &st.draft(name, "", vec![])?)
        }
        ["draft", "project", project] => {
            let st = s.lock().unwrap();
            let (goal, steps) = project::boards::steps(&st, project)?;
            // One board for a project at a time, or two workers could get the same task. A draft takes new tasks in.
            if let Some(mut b) = st.boards()?.into_iter().find(|b| b.project == *project && !b.finished()) {
                if !b.on() {
                    for s in &steps {
                        if b.steps.len() < STEPS && !b.steps.iter().any(|o| o.task == s.task) {
                            let deps = s.deps.iter().filter_map(|d| b.steps.iter().position(|o| o.task == steps[*d].task)).collect();
                            b.steps.push(Step { deps, ..s.clone() });
                        }
                    }
                    st.keep(&b)?;
                }
                return view(&st, &b);
            }
            view(&st, &st.draft(&goal, project, steps)?)
        }
        // Agreed steps of a majlis. They are partly a friend's words, so they fill a draft and nothing more.
        ["draft", "steps", raw] => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Agreed { name: String, about: String, steps: Vec<String> }
            let v: Agreed = outside::text(raw)?;
            ensure!((1..=STEPS).contains(&v.steps.len()) && v.about.len() <= 4096);
            let steps = v.steps.iter().map(|t| draft_step(t, &v.about)).collect::<Result<Vec<_>>>()?;
            let st = s.lock().unwrap();
            view(&st, &st.draft(&v.name, "", steps)?)
        }
        ["save", id, raw] => { change(s, id, |_, b| b.write(raw))?; seen(id) }
        ["approve", id, digest] => { change(s, id, |_, b| b.approve(digest))?; hurry(); seen(id) }
        ["reopen", id] => {
            change(s, id, |_, b| {
                ensure!(b.live() == 0, "a worker is running");
                b.approved.clear();
                // A click on Start was for the board as it was approved then.
                b.steps.iter_mut().for_each(|s| (s.go, s.force) = (false, false));
                Ok(())
            })?;
            seen(id)
        }
        ["pause" | "resume", id] => { change(s, id, |_, b| { b.paused = a[0] == "pause"; Ok(()) })?; hurry(); seen(id) }
        ["start" | "force", id, step] => {
            change(s, id, |_, b| {
                ensure!(b.on());
                let s = b.step(step)?;
                ensure!(s.orca && !s.friend && s.now.open());
                s.go = true;
                s.force |= a[0] == "force";
                Ok(())
            })?;
            hurry();
            seen(id)
        }
        ["again", id, step] => {
            change(s, id, |_, b| {
                ensure!(b.on());
                let s = b.step(step)?;
                ensure!(s.orca && matches!(s.now, Now::Failed | Now::Stopped));
                if !s.dispatch.is_empty() { s.before.push(std::mem::take(&mut s.dispatch)) }
                (s.now, s.go, s.until, s.ask) = (Now::Waiting, true, None, None);
                for t in [&mut s.why, &mut s.said, &mut s.report] { t.clear() }
                Ok(())
            })?;
            hurry();
            seen(id)
        }
        // The owner looked in Orca: this worker isn't there any more.
        ["ended", id, step] => {
            change(s, id, |_, b| {
                let s = b.step(step)?;
                ensure!(s.now == Now::Unclear);
                (s.now, s.why, s.ended) = (Now::Stopped, "by_you".into(), now());
                Ok(())
            })?;
            seen(id)
        }
        ["stop", id, step] => {
            let dispatch = change(s, id, |_, b| {
                let s = b.step(step)?;
                ensure!(s.orca && !s.friend && s.now.live());
                s.cancel = s.now == Now::Starting;
                Ok(s.dispatch.clone())
            })?;
            if !dispatch.is_empty() {
                match Cli::find() {
                    Ok(cli) => halt(s, &cli, id, step, &dispatch)?,
                    Err(f) => trouble(s, id, &f)?,
                }
            }
            hurry();
            seen(id)
        }
        ["answer", id, step, question, text] => {
            ensure!(words(text, 4000, true), Reason::BadText);
            {
                let mut b = s.lock().unwrap().board(id)?;
                ensure!(b.step(step)?.ask.as_ref().is_some_and(|q| q.id == *question), "another question by now");
            }
            let sent = Cli::find().and_then(|cli| {
                let b = stand(s, &cli, id)?;
                match cli.answer(&b.desk, &b.run, question, text) {
                    // The terminal is gone, so nothing was sent. A new one takes over the Run.
                    Err(Fail::NoDesk) => {
                        trouble(s, id, &Fail::NoDesk).map_err(|_| Fail::Odd)?;
                        let b = stand(s, &cli, id)?;
                        cli.answer(&b.desk, &b.run, question, text)
                    }
                    said => said,
                }
            });
            match sent {
                Ok(()) => change(s, id, |_, b| {
                    let s = b.step(step)?;
                    s.answered.push(question.to_string());
                    (s.now, s.ask) = (Now::Running, None);
                    Ok(())
                })?,
                Err(f) => trouble(s, id, &f)?,
            }
            hurry();
            seen(id)
        }
        ["tick", id, step, how @ ("done" | "open")] => {
            change(s, id, |_, b| {
                ensure!(b.on());
                let i = b.steps.iter().position(|s| s.id == *step).ok_or(anyhow!("no such step"))?;
                let me = &b.steps[i];
                ensure!(!(me.friend && !me.task.is_empty()), "their own project says when it is done");
                if *how == "done" {
                    ensure!(!me.now.live() && me.deps.iter().all(|d| b.steps[*d].now == Now::Done));
                    (b.steps[i].now, b.steps[i].ended) = (Now::Done, now());
                } else {
                    let used = b.steps.iter().any(|s| s.deps.contains(&i) && (s.now.live() || s.now == Now::Done));
                    ensure!(me.now == Now::Done && !me.orca && !used);
                    b.steps[i].now = Now::Waiting;
                }
                b.steps[i].why.clear();
                b.next(0, |_| None);
                Ok(())
            })?;
            hurry();
            seen(id)
        }
        // The one way a result leaves this PC: the words the owner sees and sends.
        ["share", id, step, text] => {
            ensure!(words(text, 1600, true), Reason::BadText);
            change(s, id, |st, b| {
                let project = b.project.clone();
                let s = b.step(step)?;
                ensure!(!project.is_empty() && !s.task.is_empty() && !s.friend && s.now == Now::Done);
                project::boards::share(st, &project, &s.task, text)?;
                s.shared = true;
                Ok(())
            })?;
            seen(id)
        }
        ["delete", id] => {
            let st = s.lock().unwrap();
            let b = st.board(id)?;
            ensure!(b.live() == 0, "a worker is running");
            st.store.db.execute("DELETE FROM boards WHERE id=?", [id])?;
            drop(st);
            if !b.desk.is_empty() && let Ok(cli) = Cli::find() {
                cli.close_desk(&b.desk);
            }
            Ok(json!(true))
        }
        ["orca"] => {
            let c = link::choice(home);
            let look = || { let cli = Cli::find()?; let version = cli.ready()?; Ok((version, cli.agents()?)) };
            Ok(match look() {
                Ok((version, agents)) => json!({"works":c.works,"tell":c.tell,"agents_told":c.agents,"state":"ready","version":version,
                    "agents":agents.iter().map(|(id, name)| json!({"id":id,"name":name})).collect::<Vec<_>>()}),
                Err::<_, Fail>(f) => json!({"works":c.works,"tell":c.tell,"agents_told":c.agents,"state":f.word(),"agents":[]}),
            })
        }
        ["choice"] => { let c = link::choice(home); Ok(json!({"works":c.works,"found":Cli::find().is_ok()})) }
        ["works", how @ ("yes" | "later" | "no")] => { link::set(home, |c| { c.works = how.to_string(); if *how != "yes" { c.tell = false } })?; Ok(json!(true)) }
        // Only names of known kinds of agents, only what Orca has right now, only by the owner's click.
        ["tell", how @ ("on" | "off")] => {
            let agents = if *how == "on" { Cli::find().and_then(|c| c.agents()).map_err(|_| anyhow!("orca"))? } else { vec![] };
            link::set(home, |c| {
                c.tell = *how == "on" && c.works == "yes";
                c.agents = agents.into_iter().map(|a| a.0).filter(|a| orca::KINDS.contains(&a.as_str())).collect();
            })?;
            Ok(json!(true))
        }
        ["places"] => Ok(Cli::find().and_then(|c| c.places()).map_or_else(|f| json!({"state":f.word(),"places":[]}), |p| {
            let mut v = json!({"state":"ready","places":p});
            review::code_all(&mut v);
            v
        })),
        ["models", agent] => Ok(Cli::find().and_then(|c| c.models(agent)).map_or_else(|f| json!({"state":f.word(),"models":[]}), |m| json!({"state":"ready","models":m}))),
        ["suggest", class, title, agents] => {
            let agents: Vec<String> = outside::text(agents)?;
            ensure!(agents.len() <= 40 && agents.iter().all(|a| name(a, 32)));
            suggest(home, class, title, &agents)
        }
        ["connect", who, how] => link::connect(home, who, how),
        _ => bail!("unknown board command"),
    }
}
/// A step out of words that aren't the owner's alone.
pub(crate) fn draft_step(title: &str, about: &str) -> Result<Step> {
    let mut title = review::coded(title).replace(|c: char| c.is_control(), " ");
    while title.len() > 120 { title.pop(); }
    ensure!(!title.trim().is_empty(), Reason::BadText);
    let mut about = review::coded(about);
    about.retain(|c| !c.is_control() || c == '\n');
    let end = "When you finish, say what you changed and how you checked it.";
    while title.len() + about.len() + end.len() + 8 > TEXT { about.pop(); }
    let text = [title.as_str(), about.trim(), end].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n");
    Ok(Step { id: key("s"), title: title.trim().into(), text, theirs: true, ..Default::default() })
}
/// One step whose exact words the owner approved in a majlis.
pub fn from_spec(home: &Path, spec: &str) -> Result<Value> {
    let title: String = review::coded(spec.lines().find(|l| !l.trim().is_empty()).unwrap_or_default()).trim_start_matches(['#', ' ']).chars().filter(|c| !c.is_control()).take(60).collect();
    let step = Step { id: key("s"), title: if title.is_empty() { "Step 1".into() } else { title.clone() }, text: spec.into(), theirs: true, ..Default::default() };
    ensure!(words(spec, TEXT, true), Reason::BadText);
    let s = majlis::lookup(home)?;
    let st = s.lock().unwrap();
    view(&st, &st.draft(&title, "", vec![step])?)
}
/// The window's commands. No other way leads here: not the pipe, not MCP, not a friend.
pub async fn window(home: &Path, args: &[String]) -> Result<Value> {
    let (s, home, args) = (majlis::lookup(home)?, home.to_owned(), args.to_vec());
    tokio::task::spawn_blocking(move || command(&s, &home, &args.iter().map(String::as_str).collect::<Vec<_>>())).await?
}
