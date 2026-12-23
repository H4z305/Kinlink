use super::*;
#[derive(Serialize, Deserialize)]
pub(super) struct Options {
    cap: usize,
    ask: bool,
    ping: bool,
    pub keep: usize,
    spent: usize,
    requests: Vec<String>,
    online: Value,
    seen_at: u64,
    #[serde(default)]
    building_until: u64,
    /// Send this project's friend the owner's usual hours, time zone and "working now". Off until chosen.
    #[serde(default)]
    hours: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            cap: 4,
            ask: true,
            ping: false,
            keep: 3,
            spent: 0,
            requests: vec![],
            online: Value::Null,
            seen_at: 0,
            building_until: 0,
            hours: false,
        }
    }
}
pub(super) fn options(s: &State, id: &str) -> Result<Options> {
    let row = s
        .store
        .db
        .query_row("SELECT body FROM project_options WHERE id=?", [id], |r| {
            r.get(0)
        })
        .optional()?;
    match row {
        None => Ok(Options::default()),
        Some(bytes) => s.store.read(&format!("options/{id}"), bytes),
    }
}
fn save(s: &State, id: &str, o: &Options) -> Result<()> {
    s.store.db.execute(
        "INSERT OR REPLACE INTO project_options VALUES(?,?)",
        params![id, s.store.seal(&format!("options/{id}"), o)?],
    )?;
    Ok(())
}
pub(super) fn configure(s: &State, id: &str, raw: &str) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Settings {
        cap: usize,
        ask: bool,
        ping: bool,
        keep: usize,
        #[serde(default)]
        hours: bool,
    }
    let v: Settings = outside::text(raw)?;
    ensure!(v.cap <= 100 && (1..=8).contains(&v.keep));
    let mut o = options(s, id)?;
    o.cap = v.cap;
    o.ask = v.ask;
    o.ping = v.ping;
    o.keep = v.keep;
    o.hours = v.hours;
    save(s, id, &o)
}
pub(super) fn mark_active(s: &State, id: &str, active: bool) -> Result<()> {
    let mut o = options(s, id)?;
    o.building_until = if active { now() + 90 } else { 0 };
    save(s, id, &o)
}
pub(super) fn presence(s: &State, id: &str) -> Value {
    if accepted(s, id).is_err() {
        return Value::Null;
    }
    // Any friend may ask whether the owner is available. The rest is for a friend the owner chose to show it.
    // 0.6.1 reads the same fields, so they are empty rather than missing.
    let o = options(s, id).unwrap_or_default();
    let available = s.availability().0 == settings::Presence::Available;
    if !o.hours {
        return json!({"building":false,"available":available,"start":"","end":"","zone":""});
    }
    let a = &s.config.settings;
    json!({"building":o.building_until>now(),"available":available,"start":a.quiet_end,"end":a.quiet_start,"zone":chrono::Local::now().format("%:z").to_string()})
}
pub(super) fn received(s: &mut State, b: &Board, p: &Packet) -> Result<()> {
    if b.n == 0 {
        return Ok(());
    }
    let mut o = options(s, &b.id)?;
    if p.presence["available"].is_boolean()
        && p.presence["building"].is_boolean()
        && ["start", "end", "zone"].iter().all(|k| {
            p.presence[*k].as_str().is_some_and(|v| {
                v.len() <= 8 && v.bytes().all(|c| c.is_ascii_digit() || b":+-".contains(&c))
            })
        })
    {
        o.online = p.presence.clone();
        o.seen_at = now();
    }
    save(s, &b.id, &o)?;
    if o.ping
        && p.event.as_ref().is_some_and(|ev| {
            matches!(ev.entry.action, Action::Baton { .. })
                && b.batons
                    .last()
                    .is_some_and(|v| v["id"] == hash(&serde_json::to_vec(ev).unwrap_or_default()))
        })
        && s.config.settings.notify
        && s.peers[&b.peer(&s.id)?].snoozed_until <= now()
    {
        s.news("Kinlink · The baton is yours · الدور عليك".into());
    }
    Ok(())
}
fn pending(b: &Board, me: &str, o: &Options) -> Vec<String> {
    b.chat
        .iter()
        .filter(|m| {
            let tag = if m["actor"] == me {
                "@my-ai"
            } else {
                "@friend-ai"
            };
            m["reply"].is_null()
                && m["text"]
                    .as_str()
                    .unwrap()
                    .split_whitespace()
                    .any(|x| x == tag)
                && !o.requests.iter().any(|x| m["id"] == *x)
        })
        .map(|m| m["id"].as_str().unwrap().to_owned())
        .collect()
}
pub(super) fn decorate(s: &State, b: &Board, v: &mut Value) -> Result<()> {
    let o = options(s, &b.id)?;
    v["budget"] = json!({"cap":o.cap,"ask":o.ask,"ping":o.ping,"keep":o.keep,"hours":o.hours,"spent":o.spent,"pending":pending(b,&s.id,&o)});
    v["presence"] = json!({"me":presence(s,&b.id),"peer":o.online,"recent":now().saturating_sub(o.seen_at)<180});
    Ok(())
}
pub(super) async fn answer(
    state: &Shared,
    id: &str,
    head: &str,
    message: &str,
    mode: &str,
) -> Result<Value> {
    let (job, actor) = {
        let mut s = state.lock().unwrap();
        let b = load(&s, id)?;
        check(&s, &b, &b.peer(&s.id)?)?;
        accepted(&s, id)?;
        ensure!(b.head == head && b.status == "active");
        let mut o = options(&s, id)?;
        ensure!(o.spent < o.cap, "project budget exhausted");
        let baton = mode == "baton";
        if !baton {
            if mode == "assess" {
                ensure!(
                    b.ideas.iter().any(|i| i["id"] == message)
                        && !o.requests.iter().any(|m| m == message)
                );
            } else {
                ensure!(mode == "confirm" || mode == "auto" && !o.ask);
                ensure!(pending(&b, &s.id, &o).iter().any(|m| m == message));
            }
            o.requests.push(message.to_owned());
        }
        let board = b
            .tasks
            .iter()
            .map(|t| json!([t.title, t.status, t.area, t.deps, t.owner == s.id]))
            .collect::<Vec<_>>();
        let question = b
            .chat
            .iter()
            .chain(b.ideas.iter())
            .find(|m| m["id"] == message)
            .map(|m| &m["text"]);
        let mut input = json!({"goal":b.goal,"plan":b.spec,"board":board,"ideas":b.ideas.iter().rev().take(5).map(|v|&v["text"]).collect::<Vec<_>>(),"question":question,
        "context":if baton{"Write a short baton Proposal: done, half-done, next and open questions."}else{"Assess plan fit, affected tasks, effort and quota estimate, risks. Return a Proposal only."}});
        review::code_all(&mut input);
        let job = majlis::planner::project_job(&mut s, input)?;
        o.spent += 1;
        save(&s, id, &o)?;
        (job, s.id.clone())
    };
    let card = tokio::task::spawn_blocking(move || job.infer()).await??;
    let text = match card {
        majlis::planner::Card::Proposal {
            title,
            steps,
            rationale,
            risk,
            ..
        } => format!("{title}\n{rationale}\n{}\nRisk · {risk}", steps.join("\n")),
        majlis::planner::Card::Question { text, .. } => text,
    };
    ensure!(clean(&text, 2048) && !text.contains(review::smuggled));
    let s = state.lock().unwrap();
    let b = load(&s, id)?;
    check(&s, &b, &b.peer(&s.id)?)?;
    ensure!(b.head == head && b.status == "active");
    if mode == "baton" {
        return Ok(json!(text));
    }
    let action = Action::Reply {
        message: message.into(),
        text,
    };
    let ev = Entry {
        id: id.into(),
        creator: b.creator.clone(),
        guest: b.guest.clone(),
        epoch: b.epoch.clone(),
        actor,
        prev: b.head.clone(),
        at: now(),
        context: Some(b.context(&action)?),
        action,
    }
    .sign(&s.sign)?;
    view(&s, &commit(&s, &b, &ev)?)
}
