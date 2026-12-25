use super::*;
use chrono::{Datelike, Duration, Local, NaiveDate, Weekday};
use std::{collections::BTreeMap, fs, io::Write};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Preferences {
    pub friday: bool,
    pub arabic: bool,
    pub ping: bool,
    pub approval: bool,
    pub majlis: bool,
    pub volume: u8,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            friday: false,
            arabic: false,
            ping: false,
            approval: false,
            majlis: false,
            volume: 35,
        }
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Count {
    count: u64,
    last: u64,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Totals {
    pings: u64,
    asks: u64,
    sessions: u64,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Session {
    at: u64,
    nonce: String,
    recap: bool,
    #[serde(default)]
    cards: Option<usize>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct History {
    paired: u64,
    pub changed: u64,
    seen: u64,
    ping: u64,
    asks: BTreeMap<String, Count>,
    shared: Vec<String>,
    sessions: Vec<Session>,
    weeks: BTreeMap<NaiveDate, Totals>,
}
fn friday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(((d.weekday().num_days_from_monday() + 3) % 7) as i64)
}
/// 0.9.0 came out on this day. It was the first to note when a new friend first answered.
const NOTED: u64 = 1_798_156_800;
impl History {
    pub fn paired() -> Self {
        Self {
            paired: now(),
            changed: now(),
            ..Default::default()
        }
    }
    /// Whether a message has ever gone each way with this friend, as far as this PC knows.
    pub fn met(&self) -> bool {
        self.seen > 0
    }
    /// The same for the page. None: this pairing is older than the note of the first contact, and the history says nothing,
    /// so nobody can tell whether it was ever finished.
    pub fn met_or_unknown(&self) -> Option<bool> {
        (self.met() || self.paired >= NOTED).then_some(self.met())
    }
    /// What the history holds from before 0.9.0: any count of theirs, or the last message that came in.
    pub fn recall(&mut self, last_in: Option<u64>) -> bool {
        let counted = self.ping.max(self.asks.values().map(|c| c.last).max().unwrap_or(0)).max(self.sessions.iter().map(|s| s.at).max().unwrap_or(0));
        self.seen = last_in.unwrap_or(0).max(counted);
        self.met()
    }
}
#[derive(Default)]
pub(super) struct Runtime {
    last: Option<Value>,
    sounds: Vec<(&'static str, String, u64)>,
    approvals: Vec<String>,
    /// Chimes a prayer window kept back; each kind plays once afterwards.
    held: Vec<&'static str>,
}
pub(super) enum Event<'a> {
    Seen,
    Ping,
    Ask(&'a str),
    Shared(Vec<String>),
    Ended(&'a str, usize),
    Started(&'a str),
    Recap(&'a str),
}
/// True while a chime is waiting for the window, which may be asleep. Takes nothing from the queue.
pub fn chime_waiting(home: &Path) -> bool {
    let Some(state) = owners().lock().unwrap().get(home).and_then(|w| w.upgrade()) else {
        return false;
    };
    let st = state.lock().unwrap();
    st.social.sounds.iter().any(|(kind, id, at)| fresh(*at) && st.audible(kind, id))
}
/// A chime that comes later than this would only confuse.
fn fresh(at: u64) -> bool {
    now().saturating_sub(at) < 4
}
impl State {
    pub(super) fn observe(&mut self, id: &str, event: Event<'_>) {
        let at = now();
        let Some(p) = self.peers.get_mut(id) else {
            return;
        };
        let h = &mut p.social;
        if matches!(event, Event::Seen) && at.saturating_sub(h.seen) < 60 {
            return;
        }
        h.seen = at;
        let week = friday(Local::now().date_naive());
        h.weeks
            .retain(|d, _| *d >= week - Duration::weeks(1) && *d <= week);
        let t = h.weeks.entry(week).or_default();
        let mut sound = None;
        match event {
            Event::Seen => {}
            Event::Ping => {
                h.ping = at;
                t.pings += 1;
                sound = Some("ping")
            }
            Event::Ask(k) => {
                h.asks
                    .retain(|key, _| self.shelf.fetch(key, Trust::Trusted).is_ok());
                let c = h.asks.entry(k.into()).or_default();
                c.count += 1;
                c.last = at;
                t.asks += 1;
            }
            Event::Shared(keys) => {
                for k in keys {
                    h.shared.retain(|x| x != &k);
                    h.shared.insert(0, k);
                    h.shared.truncate(32)
                }
            }
            Event::Started(nonce) => {
                t.sessions += 1;
                h.sessions.insert(
                    0,
                    Session {
                        at,
                        nonce: nonce.into(),
                        recap: false,
                        cards: None,
                    },
                );
                h.sessions.truncate(32);
                sound = Some("majlis")
            }
            Event::Ended(n, cards) => {
                if let Some(m) = h.sessions.iter_mut().find(|m| m.nonce == n) {
                    m.cards = Some(cards)
                }
            }
            Event::Recap(n) => {
                if let Some(m) = h.sessions.iter_mut().find(|m| m.nonce == n) {
                    m.recap = true
                }
            }
        }
        let _ = self.store.save(id, p);
        if let Some(kind) = sound {
            self.chime(kind, id)
        }
    }
    fn audible(&self, kind: &str, id: &str) -> bool {
        self.wanted(kind, id) && self.config.settings.prayer.held(now()).is_none()
    }
    /// Audible once no prayer window is in the way.
    fn wanted(&self, kind: &str, id: &str) -> bool {
        let v = &self.config.settings;
        let p = &v.social;
        v.notify
            && !v.digest
            && !v.quiet()
            && v.status == settings::Presence::Available
            && self.calendar.busy(now()).is_none()
            && p.volume > 0
            && (id.is_empty()
                || self
                    .peers
                    .get(id)
                    .is_some_and(|f| !f.revoked && f.snoozed_until <= now())
                    && !self.store.paused(id).unwrap_or(true))
            && match kind {
                "ping" => p.ping,
                "approval" => p.approval,
                "majlis" => p.majlis,
                _ => false,
            }
    }
    fn chime(&mut self, kind: &'static str, id: &str) {
        if self.audible(kind, id) {
            if self.social.sounds.len() < 8 {
                self.social.sounds.push((kind, id.into(), now()))
            }
        } else if self.wanted(kind, id) && !self.social.held.contains(&kind) {
            self.social.held.push(kind)
        }
    }
    pub(super) fn release_chimes(&mut self) {
        if !self.social.held.is_empty() && self.config.settings.prayer.held(now()).is_none() {
            for kind in std::mem::take(&mut self.social.held) {
                self.chime(kind, "")
            }
        }
    }
    pub(super) fn publish_needs(&mut self) {
        let mut needs = self.phone.needs(&self.peers);
        needs.extend(
            self.inbox
                .approval_ids()
                .map(|id| (id.clone(), String::new(), false)),
        );
        needs.sort();
        let mut approvals = vec![];
        let mut pings = vec![];
        for (id, peer, ping) in needs {
            if ping {
                pings.push(id)
            } else {
                if !self.social.approvals.contains(&id) {
                    self.chime("approval", &peer)
                }
                approvals.push(id)
            }
        }
        self.social.approvals = approvals;
        let v = json!({"event":"needs-you","approvals":self.social.approvals,"pings":pings});
        if self.social.last.as_ref() != Some(&v) && append(&self.home, &v).is_ok() {
            self.social.last = Some(v)
        }
    }
    pub(super) fn social_command(&mut self, a: &[String]) -> Result<Value> {
        let words = a.iter().map(String::as_str).collect::<Vec<_>>();
        match words.as_slice() {
            ["social", "sounds"] => {
                let events = std::mem::take(&mut self.social.sounds)
                    .into_iter()
                    .filter(|(k, id, t)| fresh(*t) && self.audible(k, id))
                    .map(|x| x.0)
                    .collect::<Vec<_>>();
                Ok(json!({"events":events,"volume":self.config.settings.social.volume}))
            }
            ["social", "pause", peer] => {
                let id = self.resolve(peer)?;
                self.store.manual_pause(&id)?;
                self.links.retain(|_, c| {
                    if c.remote_id().to_string() == id {
                        c.close(0u32.into(), b"paused");
                        false
                    } else {
                        true
                    }
                });
                Ok(json!(true))
            }
            ["social", "profile", peer] => {
                let id = self.resolve(peer)?;
                let p = &self.peers[&id];
                let items = self
                    .shelf
                    .visible(p.trust)
                    .map(|i| &i.id)
                    .collect::<Vec<_>>();
                Ok(json!({"history":p.social,"items":items}))
            }
            ["social", "item", key] => Ok(json!(
                self.peers
                    .values()
                    .filter(|p| !p.revoked)
                    .filter_map(|p| p
                        .social
                        .asks
                        .get(*key)
                        .map(|c| json!({"alias":p.alias,"count":c.count,"last":c.last})))
                    .collect::<Vec<_>>()
            )),
            ["social", "digest"] => {
                Ok(self.summary(friday(Local::now().date_naive()), &load(&self.home)))
            }
            _ => bail!("unsupported social command"),
        }
    }
    fn summary(&self, end: NaiveDate, report: &Report) -> Value {
        let start = end - Duration::weeks(1);
        let mut total = Totals::default();
        let mut friends = 0;
        let mut sessions = vec![];
        let in_week = |t: u64| {
            t > 0
                && chrono::DateTime::from_timestamp(t as i64, 0).is_some_and(|v| {
                    let d = v.with_timezone(&Local).date_naive();
                    d >= start && d < end
                })
        };
        for p in self.peers.values().filter(|p| p.real()) {
            let h = &p.social;
            if in_week(h.paired) {
                friends += 1
            }
            if let Some(w) = h.weeks.get(&start) {
                total.pings += w.pings;
                total.asks += w.asks;
                total.sessions += w.sessions
            }
            for s in h.sessions.iter().filter(|s| in_week(s.at)) {
                sessions.push(json!({"alias":p.alias,"session":s}))
            }
        }
        json!({"friday":end,"friends":friends,"total":total,"sessions":sessions,"health":report})
    }
}
const CAP: u64 = 65536;
fn append(home: &Path, v: &Value) -> Result<()> {
    let file = home.join("orca-inbox.jsonl");
    let mut line = serde_json::to_vec(v)?;
    line.push(b'\n');
    ensure!(line.len() as u64 <= CAP);
    if fs::metadata(&file).is_ok_and(|m| m.len() + line.len() as u64 > CAP) {
        fs::rename(&file, home.join("orca-inbox.1.jsonl"))?
    }
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?
        .write_all(&line)?;
    Ok(())
}
#[derive(Default, Serialize, Deserialize)]
struct Report {
    week: Option<NaiveDate>,
    score: Option<i64>,
    delta: Option<i64>,
    secrets: bool,
    sent: Option<NaiveDate>,
}
fn load(home: &Path) -> Report {
    fs::read(home.join("friday.json"))
        .ok()
        .and_then(|b| outside::json(&b).ok())
        .unwrap_or_default()
}
fn health(home: &Path) -> Result<(i64, bool)> {
    let workspace: Value = outside::json(&fs::read(home.join("workspace.json"))?)?;
    let path = workspace["root"].as_str().ok_or(anyhow!("no workspace"))?;
    ensure!(Path::new(path).is_absolute());
    let h = kinlink_onboard::run(&["health".into(), "--path".into(), path.into()])?;
    Ok((
        h["score"].as_i64().ok_or(anyhow!("no score"))?,
        h["categories"]["secrets"] == 0,
    ))
}
fn message(v: &Value, ar: bool) -> String {
    let t = &v["total"];
    let h = &v["health"];
    let labels = if ar {
        [
            "ملخص الجمعة",
            "أصدقاء جدد",
            "تنبيهات",
            "مجالس",
            "طلبات الرف",
            "صحة المساحة",
            "تغيّر الدرجة",
            "تحذير: أسرار محتملة",
        ]
    } else {
        [
            "Friday digest",
            "New friends",
            "Pings",
            "Majlis",
            "Shelf requests",
            "Workspace health",
            "Score change",
            "Warning: possible secrets",
        ]
    };
    let mut out = format!("{} {}", labels[0], v["friday"].as_str().unwrap_or(""));
    for (k, n) in labels[1..7].iter().zip([
        &v["friends"],
        &t["pings"],
        &t["sessions"],
        &t["asks"],
        &h["score"],
        &h["delta"],
    ]) {
        if let Some(n) = n.as_i64() {
            out.push_str(&format!("\n{k} {n}"))
        }
    }
    if h["secrets"] == true {
        out.push('\n');
        out.push_str(labels[7])
    }
    out
}
pub(super) async fn weekly(state: Shared) {
    loop {
        run_day(&state, Local::now().date_naive()).await;
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    }
}
async fn run_day(state: &Shared, day: NaiveDate) {
    let home = state.lock().unwrap().home.clone();
    let week = friday(day);
    let mut report = load(&home);
    let fresh = report.week != Some(week) || (report.score.is_none() && home.join("workspace.json").exists());
    if fresh {
        let dir = home.clone();
        let scan = tokio::task::spawn_blocking(move || health(&dir))
            .await
            .ok()
            .and_then(Result::ok);
        report.week = Some(week);
        report.delta = scan.zip(report.score).map(|((v, _), old)| v - old);
        report.score = scan.map(|x| x.0);
        report.secrets = scan.is_some_and(|x| x.1);
    }
    let text = {
        let st = state.lock().unwrap();
        let p = &st.config.settings;
        if day.weekday() == Weekday::Fri
            && p.social.friday
            && report.sent != Some(week)
            && !p.quiet()
            && p.prayer.held(now()).is_none()
        {
            report.sent = Some(week);
            Some(message(&st.summary(week, &report), p.social.arabic))
        } else {
            None
        }
    };
    if fresh || text.is_some() {
        let tmp = home.join("friday.tmp");
        if fs::write(&tmp, serde_json::to_vec(&report).unwrap())
            .and_then(|_| fs::rename(tmp, home.join("friday.json")))
            .is_ok()
            && let Some(text) = text
        {
            let _ = telegram::notify(&home, &text).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    #[test]
    fn social_inbox_and_sounds() -> Result<()> {
        let (home, mut st) = telegram::tests::fixture()?;
        let kinds = ["ping", "approval", "majlis"];
        for k in kinds {
            assert!(!st.audible(k, "peer"))
        }
        st.config.settings.social = Preferences {
            ping: true,
            approval: true,
            majlis: true,
            ..Default::default()
        };
        for k in kinds {
            assert!(st.audible(k, "peer"))
        }
        st.config.settings.status = settings::Presence::Busy;
        assert!(!st.audible("ping", "peer"));
        st.config.settings.status = settings::Presence::Available;
        let hour = Local::now().hour();
        st.config.settings.quiet_start = format!("{hour:02}:00");
        st.config.settings.quiet_end = format!("{:02}:00", (hour + 2) % 24);
        for k in kinds {
            assert!(!st.audible(k, "peer"))
        }
        st.config.settings.quiet_start.clear();
        st.config.settings.quiet_end.clear();
        // A prayer window mutes chimes and plays each kind once afterwards.
        st.config.settings.prayer = telegram::tests::praying();
        for k in ["ping", "ping", "majlis"] {
            assert!(!st.audible(k, "peer"));
            st.chime(k, "peer");
        }
        st.release_chimes();
        assert!(st.social.sounds.is_empty());
        st.config.settings.prayer.on = false;
        st.release_chimes();
        assert_eq!(st.social_command(&["social".into(), "sounds".into()])?["events"], json!(["ping", "majlis"]));
        st.chime("ping", "peer");
        st.peers.get_mut("peer").unwrap().snoozed_until = now() + 90;
        for k in kinds {
            assert!(!st.audible(k, "peer"))
        }
        assert_eq!(
            st.social_command(&["social".into(), "sounds".into()])?["events"],
            json!([])
        );
        st.peers.get_mut("peer").unwrap().snoozed_until = 0;
        st.peers.get_mut("peer").unwrap().alias = "X\n\"injected".into();
        st.queue("peer", "ping")?;
        let _gate = st.gate("peer", "hop", now() + 12)?;
        st.publish_needs();
        let path = home.join("orca-inbox.jsonl");
        let raw = fs::read_to_string(&path)?;
        assert!(!raw.contains("injected"));
        let v: Value = outside::text(&raw)?;
        for k in ["approvals", "pings"] {
            assert_eq!(v[k].as_array().unwrap().len(), 1)
        }
        assert_eq!(st.social.sounds[0].0, "approval");
        let bad = json!({"id":"line\n\"next\\tail","fill":"x".repeat(22000)});
        for _ in 0..6 {
            append(&home, &bad)?
        }
        for f in [path, home.join("orca-inbox.1.jsonl")] {
            assert!(fs::metadata(&f)?.len() <= CAP);
            for l in fs::read_to_string(f)?.lines() {
                assert_eq!(outside::text::<Value>(l)?, bad)
            }
        }
        assert!(append(&home, &json!("x".repeat(CAP as usize))).is_err());
        drop(st);
        fs::remove_dir_all(home)?;
        Ok(())
    }

    #[tokio::test]
    async fn social_friday_stub() -> Result<()> {
        let (home, mut st) = telegram::tests::fixture()?;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let token = format!("fixture:{}:weekly", listener.local_addr()?.port());
        let bytes = token
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        let dir = home.join("secrets");
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("telegram-bot-token.dpapi"),
            hex::encode(storage::protect(&bytes, true)?),
        )?;
        fs::write(
            dir.join("telegram-owner.json"),
            br#"{"owner_user_id":42,"owner_chat_id":42}"#,
        )?;
        let root = home.join("workspace");
        fs::create_dir_all(&root)?;
        fs::write(
            home.join("workspace.json"),
            serde_json::to_vec(&json!({"root":root}))?,
        )?;
        fs::write(root.join("notes.md"), "fixture")?;
        st.observe("peer", Event::Ping);
        st.observe("peer", Event::Started("session"));
        st.observe("peer", Event::Recap("session"));
        let state = Arc::new(Mutex::new(st));
        let day = friday(Local::now().date_naive()) + Duration::weeks(1);
        let before = day - Duration::days(1);
        run_day(&state, before).await;
        let old = load(&home);
        assert!(old.score.is_some());
        fs::write(root.join("notes.md"), "token = synthetic_fixture_only")?;
        run_day(&state, day).await;
        let report = load(&home);
        assert!(report.sent.is_none() && report.secrets && report.delta.is_some_and(|d| d < 0));
        {
            let mut s = state.lock().unwrap();
            assert!(!s.config.settings.social.friday);
            let v = s.summary(day, &report);
            assert_eq!(v["total"]["pings"], 1);
            assert_eq!(v["sessions"][0]["session"]["recap"], true);
            assert!(message(&v, false).contains("possible secrets"));
            s.config.settings.social.friday = true;
            s.config.settings.social.arabic = true;
        }
        let stub = tokio::spawn(async move {
            let (socket, _) = listener.accept().await?;
            let mut io = BufReader::new(socket);
            let mut size = 0;
            loop {
                let mut line = String::new();
                ensure!(io.read_line(&mut line).await? > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    size = n.trim().parse::<usize>()?;
                }
            }
            let mut body = vec![0; size];
            io.read_exact(&mut body).await?;
            let response = r#"{"ok":true,"result":{"message_id":1}}"#;
            io.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                    response.len()
                )
                .as_bytes(),
            )
            .await?;
            Ok::<Value, anyhow::Error>(outside::json(&body)?)
        });
        run_day(&state, day).await;
        let sent = tokio::time::timeout(std::time::Duration::from_secs(5), stub).await???;
        assert_eq!(sent["chat_id"], 42);
        let body = sent["text"].as_str().unwrap();
        assert!(
            body.contains("ملخص الجمعة")
                && body.contains("1")
                && !body.contains("Bob")
                && !body.contains("synthetic")
        );
        assert_eq!(load(&home).sent, Some(day));
        drop(state);
        fs::remove_dir_all(home)?;
        Ok(())
    }
    /// A friend from before 0.9.0 with real traffic was shown as "Never connected yet".
    #[test]
    fn contact_from_before_the_note_is_remembered() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().join("p");
        crate::init(&home)?;
        let store = storage::Store::open(&home, 90 * 86400)?;
        let old = |paired| History { paired, changed: paired, ..Default::default() };
        assert_eq!((old(NOTED - 5).met_or_unknown(), old(NOTED + 5).met_or_unknown()), (None, Some(false)));
        store.traffic("silent", "out request", json!({}))?;
        store.traffic("friend", "out request", json!({}))?;
        store.traffic("friend", "in reply", json!({}))?;
        assert_eq!(store.heard("silent")?, None, "what only went out proves nothing");
        let mut h = old(NOTED - 5);
        assert!(!h.recall(store.heard("silent")?) && h.recall(store.heard("friend")?) && h.met_or_unknown() == Some(true));
        let mut h = History { sessions: vec![Session { at: 7, ..Default::default() }], ..old(5) };
        assert!(h.recall(None));
        Ok(())
    }
}
