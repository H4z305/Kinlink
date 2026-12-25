use super::{engine::{change, tick, used_up}, *};
use std::sync::MutexGuard;

/// A profile of its own, and a folder with the stand-in for Orca. One at a time: the folder is named by the environment.
pub(crate) struct World {
    pub home: PathBuf,
    pub s: Shared,
    tools: tempfile::TempDir,
    _one: MutexGuard<'static, ()>,
}
static ONE: Mutex<()> = Mutex::new(());
impl World {
    pub fn new() -> Self {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (home, st) = telegram::tests::fixture().unwrap();
        let tools = tempfile::Builder::new().prefix("kinlink-fake-").tempdir().unwrap();
        // Where Cargo puts a test below the build folder changes from version to version.
        let built = std::env::current_exe().unwrap().ancestors().skip(1).map(|d| d.join("fake-orca.exe")).find(|p| p.is_file())
            .expect("run `cargo build -p fake-orca` first");
        for n in ["orca.exe", "claude.exe", "codex.exe", "kl.exe"] {
            std::fs::copy(&built, tools.path().join(n)).unwrap();
        }
        // SAFETY: only these tests read it, and they run one after another.
        unsafe { std::env::set_var("KINLINK_TEST_TOOLS", tools.path()) };
        let s = Arc::new(Mutex::new(st));
        owners().lock().unwrap().insert(home.clone(), Arc::downgrade(&s));
        link::set(&home, |c| c.works = "yes".into()).unwrap();
        Self { home, s, tools, _one: one }
    }
    fn mode(&self, m: &str) {
        std::fs::write(self.tools.path().join("mode.txt"), m).unwrap();
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.tools.path().join("calls.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    pub fn starts(&self) -> Vec<Value> {
        self.calls().into_iter().filter(|c| c["args"][1] == "worker-start").collect()
    }
    pub fn say(&self, a: &[&str]) -> Result<Value> {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(window(&self.home, &a.iter().map(|s| s.to_string()).collect::<Vec<_>>()))
    }
    pub fn tick(&self, id: &str) {
        change(&self.s, id, |_, b| { b.again = 0; Ok(()) }).unwrap();
        tick(&self.s, &self.home, id, 0).unwrap();
    }
    pub fn place(&self) -> Value {
        json!({"id":"folder:11111111-2222-3333-4444-555555555555","path":self.tools.path().to_string_lossy().replace('\\', "/"),"name":"Garden"})
    }
    /// An approved board of these steps, as (text, deps).
    fn board(&self, steps: &[(&str, &[usize])]) -> String {
        let id = self.say(&["draft", "own", "Garden work"]).unwrap()["id"].as_str().unwrap().to_string();
        let steps: Vec<_> = steps.iter().enumerate().map(|(i, (text, deps))| json!({"title":format!("Step {i}"),"text":text,"deps":deps,"orca":true,"agent":"claude","model":"claude-opus-5-6","effort":"high"})).collect();
        let v = self.say(&["save", &id, &json!({"name":"Garden work","place":self.place(),"limit":2,"steps":steps}).to_string()]).unwrap();
        self.say(&["approve", &id, v["digest"].as_str().unwrap()]).unwrap();
        id
    }
    fn now(&self, id: &str) -> Vec<String> {
        self.say(&["view", id]).unwrap()["steps"].as_array().unwrap().iter().map(|s| s["now"].as_str().unwrap().into()).collect()
    }
    pub fn step(&self, id: &str, i: usize) -> Value {
        self.say(&["view", id]).unwrap()["steps"][i].clone()
    }
}
impl Drop for World {
    fn drop(&mut self) {
        owners().lock().unwrap().remove(&self.home);
        let _ = std::fs::remove_dir_all(&self.home);
    }
}
fn plain(n: usize) -> Board {
    let mut b = Board { id: "b1".into(), name: "x".into(), limit: 2, place: Place { id: "folder:1".into(), path: "C:/x".into(), name: "x".into() }, ..Default::default() };
    b.steps = (0..n).map(|i| Step { id: format!("s{i}"), title: format!("t{i}"), text: "do".into(), orca: true, agent: "claude".into(), ..Default::default() }).collect();
    b
}
fn on(mut b: Board) -> Board {
    let d = b.digest().unwrap();
    b.approve(&d).unwrap();
    b
}
#[test]
fn an_approval_covers_every_word_and_nothing_starts_without_it() {
    let mut b = plain(2);
    assert_eq!(b.next(0, |_| None), None);
    let d = b.digest().unwrap();
    assert!(b.approve("").is_err() && b.approve(&"0".repeat(64)).is_err());
    let edits: [fn(&mut Board); 12] = [
        |b| b.steps[0].text.push('.'), |b| b.steps[0].title.push('.'), |b| b.steps[1].deps.push(0), |b| b.steps[0].agent = "codex".into(),
        |b| b.steps[0].model = "m".into(), |b| b.steps[0].effort = "high".into(), |b| b.steps[0].friend = true, |b| b.steps[0].orca = false,
        |b| b.place.path.push('y'), |b| b.limit = 4, |b| b.project = "p".into(), |b| b.steps.swap(0, 1),
    ];
    for edit in edits {
        let mut other = b.clone();
        edit(&mut other);
        assert!(other.approve(&d).is_err());
        // Changed behind an approval, for example in the file: it stays where it is.
        let mut other = on(b.clone());
        edit(&mut other);
        assert_eq!(other.next(0, |_| None), None);
    }
    assert_eq!(on(b).next(0, |_| None).as_deref(), Some("s0"));
}
#[test]
fn order_limits_pause_and_allowance() {
    let mut b = plain(4);
    b.steps[3].deps = vec![0, 1];
    let mut b = on(b);
    assert_eq!(b.next(4, |_| None), None, "four at most over all boards");
    assert_eq!(b.next(0, |_| None).as_deref(), Some("s0"));
    b.steps[0].now = Now::Running;
    assert_eq!(b.next(0, |_| None).as_deref(), Some("s1"));
    b.steps[1].now = Now::Unclear;
    assert_eq!((b.next(0, |_| None), b.steps[2].why.as_str(), b.steps[3].why.as_str()), (None, "limit", "inputs"), "one that may run keeps its place");
    b.steps[0].now = Now::Done;
    b.steps[1].now = Now::Failed;
    b.steps[2].now = Now::Done;
    assert_eq!((b.next(0, |_| None), b.steps[3].now), (None, Now::Waiting), "a failed step opens nothing");
    b.steps[1].now = Now::Done;
    assert_eq!((b.next(0, |_| Some(Some(99))), b.steps[3].now, b.steps[3].until), (None, Now::Held, Some(99)));
    b.paused = true;
    assert_eq!((b.next(0, |_| None), b.steps[3].why.as_str()), (None, "paused"));
    b.paused = false;
    b.steps[3].force = true;
    assert_eq!(b.next(0, |_| Some(None)).as_deref(), Some("s3"));
    let pools = json!({"codex":{"5h":{"used":97.0,"reset":500,"band":"UNKNOWN"},"7d":{"used":95.0,"reset":900,"band":"CRITICAL"}},"claude":{"5h":{"used":94.0,"reset":500,"band":"RED"},"7d":{"used":null}}});
    assert_eq!((used_up(&pools, "codex", 100), used_up(&pools, "claude", 100), used_up(&pools, "gemini", 100)), (Some(Some(900)), None, None));
    assert_eq!(used_up(&json!({"codex":{"5h":{"used":97.0,"reset":500,"band":"UNKNOWN"}}}), "codex", 501), None, "over at the reset");
}
#[test]
fn a_draft_takes_only_what_can_be_shown_and_passed_on() {
    let w = World::new();
    let id = w.say(&["draft", "own", "حديقة 1"]).unwrap()["id"].as_str().unwrap().to_string();
    let save = |step: Value| { w.say(&["save", &id, &json!({"name":"n","place":w.place(),"limit":2,"steps":[{"title":"a","text":"b"}, step]}).to_string()]) };
    assert!(save(json!({"title":"نص عربي","text":"سطر\nسطر","deps":[0],"orca":true,"agent":"claude","model":"claude-opus-5-6","effort":"high"})).is_ok());
    for bad in [
        json!({"title":"a","text":"x\u{202e}y"}), json!({"title":"a\nb","text":"x"}), json!({"title":"a","text":" "}), json!({"title":"a","text":"x".repeat(8193)}),
        json!({"title":"a","text":"x","deps":[1]}), json!({"title":"a","text":"x","deps":[7]}), json!({"title":"a","text":"x","orca":true}),
        json!({"title":"a","text":"x","orca":true,"agent":"--pairing-code"}), json!({"title":"a","text":"x","orca":true,"agent":"claude","model":"--from"}),
        json!({"title":"a","text":"x","orca":true,"agent":"claude","model":"a b"}), json!({"title":"a","text":"x","orca":true,"agent":"claude","effort":"high"}),
        json!({"title":"a","text":"x","orca":true,"agent":"claude","model":"m","effort":"--x"}), json!({"title":"a","text":"x","now":"done"}), json!({"title":"a","text":"x","id":"s1"}),
    ] {
        assert!(save(bad.clone()).is_err(), "{bad}");
    }
    for place in [json!({"id":"--all","path":"C:/x","name":""}), json!({"id":"folder:1","path":"x","name":""}), json!({"id":"active","path":"C:/x","name":""})] {
        assert!(w.say(&["save", &id, &json!({"name":"n","place":place,"limit":2,"steps":[]}).to_string()]).is_err());
    }
    assert!(w.calls().is_empty());
}
#[test]
fn a_board_runs_in_order_and_two_at_a_time() {
    let w = World::new();
    let texts = ["-- first \"quoted\" $(calc) %PATH%\nسطر ثانٍ", "second", "third"];
    let id = w.board(&[(texts[0], &[]), (texts[1], &[]), (texts[2], &[0, 1])]);
    w.tick(&id);
    w.tick(&id);
    assert_eq!(w.starts().len(), 2, "both that wait for nothing");
    assert_eq!(w.now(&id)[2], "waiting");
    for _ in 0..8 { w.tick(&id) }
    assert_eq!(w.now(&id), ["done", "done", "done"]);
    assert_eq!(w.step(&id, 1)["report"], "Did it: second");
    let starts = w.starts();
    // Exactly the approved words, through a file, and no word of theirs in the command itself.
    assert_eq!(starts.iter().map(|c| c["text"].as_str().unwrap()).collect::<Vec<_>>(), texts);
    assert!(starts.iter().all(|c| !c["args"].to_string().contains("first") && c["args"].to_string().contains("\"--model\",\"claude-opus-5-6\",\"--effort\",\"high\"")));
    let calls = w.calls();
    assert!(calls.iter().all(|c| c["leaks"] == json!([]) && !c["args"].to_string().contains("pairing")));
    let count = |what: &str| calls.iter().filter(|c| c["args"].as_array().unwrap().iter().any(|a| a == what)).count();
    assert_eq!((count("run-create"), count("create"), count("close")), (1, 1, 1), "one Run, and one terminal that is closed again");
    let quiet = calls.len();
    let bytes = || w.s.lock().unwrap().store.db.query_row("SELECT body FROM boards", [], |r| r.get::<_, Vec<u8>>(0)).unwrap();
    // Sealing uses a new nonce each time, so equal bytes mean that nothing was written.
    let was = bytes();
    tick(&w.s, &w.home, &id, 0).unwrap();
    assert_eq!(bytes(), was);
    w.tick(&id);
    assert_eq!(w.calls().len(), quiet, "a finished board asks Orca nothing");
}
#[test]
fn a_question_is_answered_from_the_board() {
    let w = World::new();
    let id = w.board(&[("[ask] paint it", &[])]);
    w.tick(&id);
    w.tick(&id);
    let s = w.step(&id, 0);
    let (step, q) = (s["id"].as_str().unwrap(), s["ask"]["id"].as_str().unwrap());
    assert_eq!((s["now"].as_str().unwrap(), s["ask"]["text"].as_str().unwrap()), ("asks", "Which colour? [U+202E]evil"));
    assert!(w.say(&["answer", &id, step, "msg_000000000000", "Green"]).is_err() && w.say(&["answer", &id, step, q, "a\u{200b}b"]).is_err());
    // The owner closed Kinlink's tab in Orca in the meantime.
    let file = w.tools.path().join("fake.json");
    let mut fake: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    fake["terms"] = json!([]);
    std::fs::write(&file, fake.to_string()).unwrap();
    assert_eq!(w.say(&["answer", &id, step, q, "أخضر\n--now"]).unwrap()["steps"][0]["now"], "running");
    assert_eq!(w.calls().iter().rfind(|c| c["args"][1] == "reply").unwrap()["text"], "أخضر\n--now");
    for _ in 0..3 { w.tick(&id) }
    assert_eq!(w.now(&id), ["done"]);
}
#[test]
fn failures_say_why_and_can_be_tried_again() {
    let w = World::new();
    let id = w.board(&[("[fail] a", &[]), ("[refuse] b", &[]), ("[quota] c", &[]), ("d", &[0])]);
    for _ in 0..6 { w.tick(&id) }
    let s = |i| w.step(&id, i);
    assert_eq!((s(0)["why"].clone(), s(0)["said"].clone()), (json!("reported"), json!("I couldn't reach the repo")));
    assert_eq!((s(1)["now"].clone(), s(1)["why"].clone(), s(1)["said"].clone()), (json!("failed"), json!("refused"), json!("This agent is turned off in Settings [U+202E].")));
    assert_eq!((s(2)["now"].clone(), s(2)["why"].clone(), s(2)["until"].clone()), (json!("failed"), json!("quota"), json!(4102444800u64)));
    assert_eq!(s(3)["now"], "waiting");
    let n = w.starts().len();
    for _ in 0..3 { w.tick(&id) }
    assert_eq!(w.starts().len(), n, "nothing is tried again by itself");
    w.say(&["again", &id, s(0)["id"].as_str().unwrap()]).unwrap();
    w.tick(&id);
    assert_eq!((w.starts().len(), s(0)["now"].clone()), (n + 1, json!("running")));
    // The owner did it by hand instead.
    for _ in 0..2 { w.tick(&id) }
    w.say(&["tick", &id, s(0)["id"].as_str().unwrap(), "done"]).unwrap();
    w.tick(&id);
    assert_eq!(s(3)["now"], "running");
}
#[test]
fn a_restart_and_a_lost_answer_never_start_a_step_twice() {
    let w = World::new();
    w.mode("lost-start");
    let id = w.board(&[("[stay] a", &[])]);
    w.tick(&id);
    assert_eq!((w.step(&id, 0)["now"].clone(), w.step(&id, 0)["why"].clone()), (json!("unclear"), json!("start_unclear")));
    w.mode("");
    // Another process would find it saved like this.
    change(&w.s, &id, |_, b| { b.steps[0].now = Now::Starting; Ok(()) }).unwrap();
    w.tick(&id);
    assert_eq!((w.now(&id), w.starts().len()), (vec!["running".into()], 1), "the one unknown worker of this Run is this step's");
    // Never seen at all: after a while it counts as not started, and the owner decides.
    let id = w.board(&[("[stay] b", &[])]);
    w.tick(&id);
    change(&w.s, &id, |_, b| { let s = &mut b.steps[0]; s.before.push(std::mem::take(&mut s.dispatch)); s.now = Now::Starting; s.since = now() - 400; Ok(()) }).unwrap();
    w.tick(&id);
    assert_eq!((w.step(&id, 0)["why"].clone(), w.starts().len()), (json!("not_started"), 2));
}
#[test]
fn an_error_from_orca_is_believed_only_when_no_worker_is_there() {
    let w = World::new();
    w.mode("start-unknown");
    let id = w.board(&[("[stay] a", &[])]);
    for _ in 0..3 { w.tick(&id) }
    assert_eq!((w.now(&id), w.starts().len()), (vec!["running".into()], 1), "it said no and has a worker");
    w.mode("start-failed");
    let id = w.board(&[("[stay] b", &[])]);
    for _ in 0..3 { w.tick(&id) }
    let s = w.step(&id, 0);
    assert_eq!((s["now"].clone(), s["why"].clone(), s["said"].clone(), w.starts().len()), (json!("failed"), json!("ended"), json!("agent_readiness: the agent never got ready"), 2));
    w.mode("");
    w.say(&["again", &id, s["id"].as_str().unwrap()]).unwrap();
    for _ in 0..2 { w.tick(&id) }
    assert_eq!((w.now(&id), w.starts().len()), (vec!["running".into()], 3), "the failed one is remembered, not taken for the new one");
}
#[test]
fn it_stops_only_its_own_workers() {
    let w = World::new();
    let (one, two) = (w.board(&[("[stay] a", &[]), ("[stay] b", &[])]), w.board(&[("[stay] c", &[])]));
    for id in [&one, &one, &two] { w.tick(id) }
    let raw = |id: &str| w.s.lock().unwrap().board(id).unwrap();
    let (mine, other) = (raw(&one).steps[0].dispatch.clone(), raw(&two).steps[0].dispatch.clone());
    // Another board's worker, written into this one: Orca doesn't show it in this Run, so it isn't touched.
    change(&w.s, &one, |_, b| { b.steps[1].dispatch = other.clone(); Ok(()) }).unwrap();
    w.say(&["stop", &one, &raw(&one).steps[1].id]).unwrap();
    assert!(!w.calls().iter().any(|c| c["args"][1] == "worker-stop"));
    w.say(&["stop", &one, &raw(&one).steps[0].id]).unwrap();
    let stops: Vec<_> = w.calls().into_iter().filter(|c| c["args"][1] == "worker-stop").collect();
    assert!(stops.len() == 1 && stops[0]["args"].as_array().unwrap().contains(&json!(mine)));
    assert_eq!((w.step(&one, 0)["now"].clone(), w.now(&two)), (json!("stopped"), vec!["running".into()]));
    w.mode("stop-unknown");
    w.say(&["stop", &two, &raw(&two).steps[0].id]).unwrap();
    assert_eq!(w.step(&two, 0)["why"], "stop_unclear");
    assert!(w.say(&["delete", &two]).is_err(), "one that may still run is kept in sight");
}
#[test]
fn an_orca_that_is_missing_closed_old_slow_or_strange() {
    let w = World::new();
    for (mode, word) in [("closed", "orca_closed"), ("old", "orca_old"), ("odd", "orca_odd"), ("deep", "orca_odd"), ("big", "orca_odd"), ("slow", "orca_slow")] {
        w.mode(mode);
        assert_eq!(w.say(&["orca"]).unwrap()["state"], word, "{mode}");
    }
    w.mode("closed");
    let id = w.board(&[("a", &[])]);
    w.tick(&id);
    assert_eq!((w.now(&id), w.say(&["view", &id]).unwrap()["trouble"].clone()), (vec!["waiting".into()], json!("orca_closed")));
    assert!(w.starts().is_empty());
    w.mode("hostile");
    let agents = w.say(&["orca"]).unwrap()["agents"].clone();
    assert_eq!(agents, json!([{"id":"claude","name":"Cl[U+202E]aude[U+200B]"}]));
    for _ in 0..4 { w.tick(&id) }
    assert_eq!(w.now(&id), ["done"]);
    std::fs::remove_file(w.tools.path().join("orca.exe")).unwrap();
    assert_eq!(w.say(&["orca"]).unwrap()["state"], "orca_missing");
    // "No" to Orca: nothing starts there any more.
    std::fs::copy(w.tools.path().join("kl.exe"), w.tools.path().join("orca.exe")).unwrap();
    w.say(&["works", "no"]).unwrap();
    let n = w.starts().len();
    let id = w.board(&[("a", &[])]);
    w.tick(&id);
    assert_eq!((w.starts().len(), w.say(&["view", &id]).unwrap()["trouble"].clone()), (n, json!("orca_off")));
}
#[test]
fn a_board_works_without_orca() {
    let w = World::new();
    std::fs::remove_file(w.tools.path().join("orca.exe")).unwrap();
    w.say(&["works", "no"]).unwrap();
    let id = w.say(&["draft", "own", "By hand"]).unwrap()["id"].as_str().unwrap().to_string();
    let v = w.say(&["save", &id, &json!({"name":"By hand","limit":2,"steps":[{"title":"a","text":"a"},{"title":"b","text":"b","friend":true},{"title":"c","text":"c","deps":[0,1]}]}).to_string()]).unwrap();
    let v = w.say(&["approve", &id, v["digest"].as_str().unwrap()]).unwrap();
    let ids: Vec<_> = v["steps"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
    w.tick(&id);
    assert_eq!(w.now(&id), ["ready", "waiting", "waiting"]);
    assert!(w.say(&["tick", &id, &ids[2], "done"]).is_err(), "its inputs come first");
    for i in [0, 1, 2] { w.say(&["tick", &id, &ids[i], "done"]).unwrap(); }
    assert!(w.say(&["tick", &id, &ids[0], "open"]).is_err());
    w.say(&["tick", &id, &ids[2], "open"]).unwrap();
    assert_eq!(w.now(&id), ["done", "done", "ready"]);
    assert!(w.calls().is_empty());
}
#[test]
fn kinlink_joins_the_agents_and_leaves_again() {
    let w = World::new();
    for who in ["claude", "codex"] {
        let v = w.say(&["connect", who, "look"]).unwrap();
        assert!(v["state"] == "absent" && v["add"].as_str().unwrap().contains(" kinlink -- ") && v["add"].as_str().unwrap().contains(&format!("mcp {who}")));
        assert_eq!(w.say(&["connect", who, "remove"]).unwrap()["ok"], false);
        assert_eq!(w.say(&["connect", who, "add"]).unwrap()["state"], "ours");
        assert_eq!(w.say(&["connect", who, "remove"]).unwrap()["state"], "absent");
        // An entry of that name that someone else made stays as it is.
        std::fs::write(w.tools.path().join(format!("mcp-{who}.txt")), "something else").unwrap();
        for how in ["add", "remove"] {
            let v = w.say(&["connect", who, how]).unwrap();
            assert!(v["state"] == "other" && v["ok"] == false);
        }
    }
    assert!(w.say(&["connect", "gemini", "add"]).is_err());
    assert_eq!(link::lines(&w.home, "claude").0[..6], ["mcp", "add", "--transport", "stdio", "--scope", "user"]);
}
#[test]
fn friends_hear_of_it_only_when_the_owner_says_so() {
    let w = World::new();
    let ask = |trust, new| { let mut s = w.s.lock().unwrap(); s.peers.get_mut("peer").unwrap().trust = trust; s.told("peer", new) };
    assert_eq!(ask(Trust::Trusted, true), None);
    w.say(&["tell", "on"]).unwrap();
    let kinds = Some(vec!["claude".to_string(), "codex".into()]);
    assert_eq!((ask(Trust::Trusted, true), ask(Trust::Friend, true)), (kinds.clone(), kinds), "and not the agent with a private name");
    assert_eq!((ask(Trust::Stranger, true), ask(Trust::Trusted, false)), (None, None), "no stranger, and nobody whose Kinlink doesn't know the field");
    w.say(&["works", "later"]).unwrap();
    assert_eq!(ask(Trust::Trusted, true), None);
    // What a friend says is cut down to names Kinlink knows.
    let mut s = w.s.lock().unwrap();
    s.heard_of_tools("peer", Some(vec!["claude".into(), "<b>C:\\x</b>".into(), "claude".into()]));
    assert_eq!(s.looks["peer"].view()["works"], json!(["claude"]));
    s.heard_of_tools("peer", None);
    assert_eq!(s.looks["peer"].view()["works"], Value::Null);
}
/// What "My projects" asks Orca: names and folders on this PC, and nothing that isn't one.
#[test]
fn orca_gives_only_names_and_folders_of_this_pc() {
    let w = World::new();
    let all = orca::orca_folders().unwrap();
    assert_eq!(all.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["Garden", "Notes · spring"], "{all:?}");
    assert!(all.iter().all(|(_, p)| Path::new(p).is_absolute() && !p.contains('/')));
    assert_eq!((orca::open_in_orca(&all[1].1), orca::open_in_orca(&all[0].1), orca::open_in_orca("C:\\nowhere")), ("open", "sidebar", "unknown"));
    assert_eq!(orca::add_to_orca(&all[0].1), "added");
    let calls: Vec<String> = w.calls().iter().map(|c| c.to_string()).collect();
    assert!(calls.iter().any(|c| c.contains("activate") && c.contains("id:repo-1::")), "{calls:?}");
}
