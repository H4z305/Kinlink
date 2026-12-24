use super::*;
use std::collections::{BTreeMap, HashSet};

impl State {
    /// Real friends for a real question. A practice question reaches the practice friend and nobody else.
    fn audience(&self, practice: bool) -> BTreeMap<String, String> {
        self.peers
            .iter()
            .filter(|(_, p)| !p.revoked && p.practice == practice)
            .map(|(id, p)| (id.clone(), p.epoch.clone()))
            .collect()
    }
    pub(crate) fn circle(&mut self, caller: &str, q: &str) -> Result<Value> {
        self.ask_circle(caller, q, false)
    }
    pub(crate) fn ask_circle(&mut self, caller: &str, q: &str, practice: bool) -> Result<Value> {
        ensure!(
            !q.trim().is_empty() && q.len() <= 512 && !q.chars().any(char::is_control),
            "invalid query"
        );
        self.inbox.expire();
        let mut body = json!({"kind":"circle","query":q,"recipients":self.audience(practice)});
        if practice {
            body["practice"] = json!(true);
        }
        if let Some(i) = self
            .inbox
            .results
            .iter()
            .position(|(d, _)| d.caller == caller && d.body == body)
        {
            return Ok(self.inbox.results.swap_remove(i).1);
        }
        let held = self
            .inbox
            .hold(caller, "circle".into(), String::new(), body)?;
        Ok(held)
    }
}
fn charge(inbox: &mut Inbox, key: String, limit: usize) -> bool {
    let times = inbox.rates.entry(key).or_default();
    times.retain(|t| t.elapsed() < Duration::from_secs(60));
    if times.len() >= limit {
        return false;
    }
    times.push(Instant::now());
    true
}
pub(super) async fn send(ep: &Endpoint, s: &Shared, d: Draft) -> Result<Value> {
    let mut tasks = tokio::task::JoinSet::new();
    let mut limited = vec![];
    let query = d.body["query"].as_str().unwrap();
    let practice = d.body["practice"] == true;
    let cache = {
        let mut st = s.lock().unwrap();
        let audience = st.audience(practice);
        ensure!(
            json!(audience) == d.body["recipients"],
            "circle changed, preview again"
        );
        ensure!(
            charge(&mut st.inbox, "global".into(), 6),
            "circle rate limited"
        );
        st.store.record("circle ask", &d.body)?;
        for (id, epoch) in audience {
            if !charge(&mut st.inbox, id.clone(), 4) {
                limited.push(st.peers[&id].alias.clone());
                continue;
            }
            let (ep, s, q) = (ep.clone(), s.clone(), query.to_owned());
            tasks.spawn(async move {
                let args = ["query".into(), id.clone(), q];
                let result = tokio::time::timeout(
                    // The first contact over a relay on another continent takes a few seconds.
                    Duration::from_secs(12),
                    wire::dial_epoch(&ep, &s, &args, Some(&epoch)),
                )
                .await;
                (id, result)
            });
        }
        d.caller != "owner"
    };
    let mut offline = vec![];
    let mut why = serde_json::Map::new();
    let mut hits = vec![];
    while let Some(done) = tasks.join_next().await {
        let (id, response) = done?;
        let st = s.lock().unwrap();
        // The tour may have ended while its question was on the way.
        let Some(p) = st.peers.get(&id) else {
            offline.push(practice::ALIAS.into());
            continue;
        };
        ensure!(
            !p.revoked && d.body["recipients"][&id] == p.epoch,
            "expired pairing"
        );
        if let Ok(Ok(reply)) = response {
            for hit in serde_json::from_value::<Vec<shelf::Hit>>(reply["items"].clone())? {
                hits.push((p.trust, p.alias.clone(), hit));
            }
        } else {
            let reason = response.map_or(Reason::Timeout, |r| r.err().map_or(Reason::Unknown, |e| reason::of(&e)));
            why.insert(p.alias.clone(), json!(reason.code()));
            offline.push(p.alias.clone())
        }
    }
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| {
                b.2.score
                    .unwrap_or_default()
                    .total_cmp(&a.2.score.unwrap_or_default())
            })
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.id.cmp(&b.2.id))
    });
    offline.sort();
    limited.sort();
    let mut seen = HashSet::new();
    let items = hits
        .into_iter()
        .filter(|(_, _, h)| seen.insert((h.id.clone(), h.description.clone())))
        .map(|(trust, peer, h)| {
            json!({
            "peer":peer,"trust":trust,"id":h.id,"description":h.description,"score":h.score
            })
        })
        .collect::<Vec<_>>();
    let result = json!({"items":items,"offline":offline,"why":why,"limited":limited});
    let mut st = s.lock().unwrap();
    ensure!(
        json!(st.audience(practice)) == d.body["recipients"],
        "circle changed"
    );
    st.store.record("circle results", &result)?;
    if cache {
        st.inbox.results.push((d, agent_items(&result)))
    }
    Ok(result)
}

/// A-M10. The tour may end while its question is on the way. That must not take the service with it.
#[cfg(test)]
#[tokio::test(flavor = "multi_thread")]
async fn hardening_a_m10_ending_the_tour_during_a_question_harms_nothing() -> Result<()> {
    let (home, mut st) = telegram::tests::fixture()?;
    let id = SecretKey::from_bytes(&random()).public().to_string();
    let mut p = st.peers.remove("peer").unwrap();
    p.practice = true;
    st.peers.insert(id.clone(), p);
    let ep = wire::loopback(SecretKey::from_bytes(&random())).await?;
    st.practice = Some((id.clone(), ep.clone()));
    let held = st.ask_circle("owner", "lint", true)?["held"].as_str().unwrap().to_owned();
    let s: Shared = Arc::new(Mutex::new(st));
    let (e, t) = (ep.clone(), s.clone());
    let question = tokio::spawn(async move { release(&e, &t, &held).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    s.lock().unwrap().peers.remove(&id); // as practice::end does
    // The owner may be told that the circle changed. What counts is that nothing panicked.
    let _ = question.await.expect("no panic");
    assert!(s.lock().is_ok(), "the state is still usable");
    ep.close().await;
    drop(s);
    std::fs::remove_dir_all(home)?;
    Ok(())
}
