//! The adapter supplies an immutable, complete description and a one-use operation.
//! Neither the guest nor the webview can supply a handler, executable or shell.
use super::*;
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Effect {
    Push {
        destination: String,
        refspec: String,
        commit: String,
        diff: String,
    },
    CreatePr {
        destination: String,
        base: String,
        head: String,
        body: String,
        diff: String,
    },
    Credential {
        destination: String,
        scope: String,
        operation: String,
        max_spend: String,
    },
    Egress {
        destination: String,
        method: String,
        body: String,
    },
    ExternalDelete {
        path: String,
        old_digest: String,
        diff: String,
    },
}
type Apply = Box<dyn FnOnce(&Effect) -> Result<()> + Send>;
pub(super) struct Proposal {
    id: String,
    action: Effect,
    apply: Apply,
}
impl Session {
    /// Called only by a trusted host adapter. No effect is enabled by registration alone.
    pub fn propose(
        &mut self,
        action: Effect,
        apply: impl FnOnce(&Effect) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        self.active()?;
        ensure!(self.provider.is_some() && self.proposal.is_none());
        ensure!(serde_json::to_vec(&action)?.len() <= 65536);
        self.copy = None;
        self.proposal = Some(Proposal {
            id: nonce()?,
            action,
            apply: Box::new(apply),
        });
        Ok(())
    }
    pub fn preview_effect(&self) -> Result<Value> {
        self.active()?;
        let p = self
            .proposal
            .as_ref()
            .ok_or(anyhow!("no boundary action"))?;
        Ok(json!({"approve":p.id,"action":p.action}))
    }
    pub fn decide_effect(&mut self, id: &str, allow: bool) -> Result<()> {
        let p = self.proposal.take().ok_or(anyhow!("no boundary action"))?;
        self.active()?;
        ensure!(p.id == id && self.provider.is_some());
        if allow {
            (p.apply)(&p.action)?;
        }
        Ok(())
    }
}
