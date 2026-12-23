//! `kl tile`: the read-only summary Elauncher shows. Its shape is a fixed contract: add fields, never change them.
//! Every program running as this user can ask for it, so names appear only after the owner turns on
//! "Show Kinlink in Elauncher", and nothing here ever carries ids, message text, goals, files or trust.
use super::*;

impl State {
    pub(super) fn tile(&mut self) -> Result<Value> {
        let (availability, back) = self.availability();
        self.inbox.expire();
        let mut items = vec![("approval", "decisions"); self.inbox.approval_ids().count()];
        let (pings, asks): (Vec<_>, Vec<_>) =
            self.phone.needs(&self.peers).into_iter().partition(|need| need.2);
        items.extend(asks.iter().map(|_| ("approval", "decisions")));
        if majlis::invited(self) {
            items.push(("approval", "majlis"));
        }
        if self.pair.waiting() {
            items.push(("pairing", "pairing"));
        }
        items.extend(pings.iter().map(|_| ("message", "decisions")));
        let [active, baton, news] = project::counts(self)?;
        items.extend(vec![("project", "projects"); news]);
        let feedback = self.store.feedback_list()?;
        let unread = feedback.as_array().into_iter().flatten().filter(|f| f["read"] == false);
        items.extend(unread.map(|_| ("feedback", "feedback")));
        let count = items.len();
        if !self.config.settings.elauncher {
            return Ok(json!({"v":1,"sharing":false,"availability":availability,"pending":{"count":count}}));
        }
        let mut online: Vec<_> = self
            .links
            .values()
            .filter(|c| c.close_reason().is_none())
            .filter_map(|c| self.peers.get(&c.remote_id().to_string()))
            .filter(|p| !p.revoked)
            .map(|p| p.alias.as_str())
            .collect();
        online.sort();
        online.dedup();
        Ok(json!({
            "v":1,"sharing":true,"availability":availability,"back":(!back.is_empty()).then_some(back),
            "friendsOnline":online.iter().take(8).map(|a| json!({"alias":a})).collect::<Vec<_>>(),
            "friendsTotal":self.peers.values().filter(|p| p.real()).count(),
            "pending":{"count":count,"items":items.iter().take(5).map(|(kind, screen)| json!({"kind":kind,"screen":screen})).collect::<Vec<_>>()},
            "projects":{"active":active,"batonMine":baton},
            "update":update::pending(&self.home),
        }))
    }
}
