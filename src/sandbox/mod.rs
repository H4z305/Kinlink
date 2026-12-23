//! Windows desktop only. No IPC, MCP, daemon or Telegram route.
use anyhow::{Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
#[cfg(test)]
pub(crate) static TEST_GUEST_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
mod github;
#[cfg(test)]
mod github_test;
pub fn sha256(text: &str) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, text.as_bytes()))
}
mod effect;
mod wsl;
pub use effect::Effect;
use wsl::Wsl;
fn nonce() -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|_| anyhow!("random"))?;
    Ok(hex::encode(b))
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    text: String,
    #[serde(default)]
    executable: bool,
}
type Tree = BTreeMap<String, Entry>;
pub trait Provider {
    fn run(&mut self, files: &Tree, command: &str, read: &str, lease: &Lease) -> Result<String>;
    fn close(&mut self, keep: bool) -> Result<String>;
}
pub struct Lease {
    until: Instant,
    revoked: Arc<AtomicBool>,
    joint: Option<Arc<AtomicBool>>,
}
impl Lease {
    fn check(&self) -> Result<()> {
        ensure!(
            !self
                .joint
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::SeqCst))
                && !self.revoked.load(Ordering::SeqCst)
                && Instant::now() < self.until,
            "presence expired"
        );
        Ok(())
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.revoked.store(true, Ordering::SeqCst)
    }
}
fn valid(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 240
        && p.split('/').all(|s| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._- @+".contains(&c))
        })
}
fn sensitive(p: &str) -> bool {
    p.to_ascii_lowercase().split('/').any(|s| {
        matches!(
            s,
            "claude.md"
                | "agents.md"
                | "gemini.md"
                | ".claude"
                | ".mcp.json"
                | ".codex"
                | ".gemini"
                | "package.json"
                | "makefile"
                | "gnumakefile"
                | ".envrc"
                | ".vscode"
                | ".git"
                | ".githooks"
                | ".husky"
                | ".github"
                | ".gitlab-ci.yml"
                | ".circleci"
                | "jenkinsfile"
                | "azure-pipelines.yml"
                | "bitbucket-pipelines.yml"
                | "fixtures"
                | "hooks"
        ) || s.ends_with(".sh")
    })
}
#[derive(Default)]
pub struct Session {
    snapshots: Vec<wsl::Snapshot>,
    spec: Option<(String, String, String)>,
    github: github::Link,
    lease: Option<Lease>,
    reviewed: Tree,
    pending: Option<(String, Tree)>,
    provider: Option<Wsl>,
    proposal: Option<effect::Proposal>,
    copy: Option<(String, std::path::PathBuf, String)>,
}
impl Session {
    pub fn authenticate(&mut self, minutes: u32) -> Result<Arc<AtomicBool>> {
        ensure!((1..=120).contains(&minutes));
        self.finish(false)?;
        let revoked = Arc::new(AtomicBool::new(false));
        self.lease = Some(Lease {
            until: Instant::now() + Duration::from_secs(60 * minutes as u64),
            revoked: revoked.clone(),
            joint: None,
        });
        Ok(revoked)
    }
    fn active(&self) -> Result<&Lease> {
        let lease = self.lease.as_ref().ok_or(anyhow!("no presence"))?;
        lease.check()?;
        Ok(lease)
    }
    pub fn expire(&mut self) -> Result<()> {
        if self.lease.is_some() && self.active().is_err() {
            self.finish(false)?;
        }
        Ok(())
    }
    fn invalidate(&mut self) -> Result<String> {
        self.github = Default::default();
        self.snapshots.clear();
        self.spec = None;
        self.pending = None;
        self.proposal = None;
        self.copy = None;
        let result = self.close_box(false);
        if result.is_err() {
            self.lease = None;
        }
        result
    }
    fn close_box(&mut self, keep: bool) -> Result<String> {
        let name = match self.provider.as_mut() {
            Some(p) => p.close(keep)?,
            None => String::new(),
        };
        self.provider = None;
        Ok(name)
    }
    pub fn finish(&mut self, keep: bool) -> Result<String> {
        ensure!(!keep || self.active()?.joint.is_none());
        self.lease = None;
        self.pending = None;
        self.proposal = None;
        self.copy = None;
        self.reviewed.clear();
        self.github = Default::default();
        self.snapshots.clear();
        self.spec = None;
        self.close_box(keep)
    }
    pub fn pull(&mut self, raw: &str) -> Result<Value> {
        self.invalidate()?;
        self.active()?;
        ensure!(raw.len() <= 256 * 1024);
        let tree: Tree = crate::outside::text(raw)?;
        ensure!(tree.len() <= 512 && tree.keys().all(|p| valid(p)));
        let mut changes = Vec::new();
        for name in self
            .reviewed
            .keys()
            .chain(tree.keys())
            .collect::<BTreeSet<_>>()
        {
            let old = self.reviewed.get(name);
            let new = tree.get(name);
            if old != new {
                changes.push(json!({"path":name,"entry":sensitive(name)||old.is_some_and(|e|e.executable)||new.is_some_and(|e|e.executable),"-":old,"+":new}));
            }
        }
        let token = nonce()?;
        let result = json!({"review":token,"digest":blake3::hash(&serde_json::to_vec(&tree)?).to_hex().as_str(),"changes":changes});
        self.pending = Some((token, tree));
        Ok(result)
    }
    pub fn approve_pull(&mut self, id: &str) -> Result<()> {
        self.active()?;
        let (expected, tree) = self.pending.take().ok_or(anyhow!("no review"))?;
        ensure!(expected == id);
        let p = Wsl::create()?;
        self.active()?;
        self.provider = Some(p);
        self.reviewed = tree;
        Ok(())
    }
    fn guest(&mut self, cmd: &str, read: &str) -> Result<String> {
        self.proposal = None;
        self.copy = None;
        self.active()?;
        ensure!(cmd.len() <= 16384 && !cmd.contains('\0'));
        let p = self.provider.as_mut().ok_or(anyhow!("review required"))?;
        #[cfg(test)]
        TEST_GUEST_CALLS.fetch_add(1, Ordering::SeqCst);
        p.run(&self.reviewed, cmd, read, self.lease.as_ref().unwrap())
    }
    pub fn command(&mut self, cmd: &str) -> Result<String> {
        ensure!(self.active()?.joint.is_none());
        self.guest(cmd, "")
    }
    pub fn bind_majlis(&mut self, stop: Arc<AtomicBool>) -> Result<usize> {
        self.active()?;
        ensure!(!stop.load(Ordering::SeqCst));
        let joint = &mut self.lease.as_mut().unwrap().joint;
        if let Some(old) = joint {
            ensure!(Arc::ptr_eq(&stop, old));
        } else {
            *joint = Some(stop);
        }
        Ok(self.snapshots.len())
    }
    pub fn review_spec(&mut self, cmd: &str) -> Result<Value> {
        ensure!(self.active()?.joint.is_some() && self.provider.is_some() && !cmd.trim().is_empty() && cmd.len()<=4096 && !cmd.contains(|c:char|c=='\n'||crate::review::hidden(c)));
        let token = nonce()?;
        let hash = sha256(cmd);
        self.spec = Some((token.clone(), cmd.to_owned(), hash.clone()));
        Ok(json!({"token":token,"spec":cmd,"hash":hash}))
    }
    /// Consume the exact owner-reviewed bytes under a live joint lease.
    pub fn take_orca_spec(&mut self, token: &str) -> Result<(String, String)> {
        let (key, cmd, hash) = self.spec.take().ok_or(anyhow!("review first"))?;
        ensure!(self.active()?.joint.is_some() && sha256(&cmd) == hash && key == token);
        Ok((cmd, hash))
    }
    pub fn approve_spec(&mut self, token: &str) -> Result<Value> {
        let (key, cmd, hash) = self.spec.take().ok_or(anyhow!("review first"))?;
        ensure!(
            self.active()?.joint.is_some()
                && sha256(&cmd) == hash
                && key == token
                && self.snapshots.len() < 32
        );
        let result = (|| {
            let output = self.guest(&cmd, "")?;
            let snap = self.provider.as_ref().unwrap().checkpoint()?;
            self.active()?;
            self.snapshots.push(snap);
            Ok(json!({"hash":hash,"output":output,"checkpoint":self.snapshots.len()}))
        })();
        if result.is_err() {
            self.close_box(false)?;
        }
        result
    }
    pub fn archive_step(&self,home:&Path,id:&str,keep:usize)->Result<()>{
        ensure!(self.lease.as_ref().is_some_and(|l|l.joint.is_some()&&l.check().is_ok()));
        self.snapshots.last().ok_or(anyhow!("missing step"))?.save(home,id,keep)
    }
    pub fn resume_project(&mut self,home:&Path,id:&str)->Result<()>{
        ensure!(self.active()?.joint.is_some()&&self.snapshots.is_empty()&&self.provider.is_some());
        let snap=wsl::Snapshot::latest(home,id)?;
        let restored=snap.restore()?;
        self.active()?;
        self.close_box(false)?;
        self.provider=Some(restored);
        self.spec=None; self.proposal=None; self.copy=None;
        self.snapshots.push(snap);
        Ok(())
    }
    pub fn rollback(&mut self, index: usize) -> Result<()> {
        ensure!(self.active()?.joint.is_some() && (1..=self.snapshots.len()).contains(&index));
        self.spec = None;
        self.proposal = None;
        self.copy = None;
        let restored = self.snapshots[index - 1].restore()?;
        self.active()?;
        self.close_box(false)?;
        self.provider = Some(restored);
        Ok(())
    }
    // Other effects have no host adapter yet. Never return reusable capabilities.
    pub fn boundary(&mut self, kind: &str, source: &str, root: &Path) -> Result<Value> {
        self.proposal = None;
        self.copy = None;
        ensure!(
            kind == "copy-out" && valid(source),
            "push, PR, credentials, external delete and egress disabled"
        );
        let body = self.guest("", source)?;
        let id = nonce()?;
        let path = root.join(format!("kinlink-{id}.txt"));
        let result = json!({"approve":id,"destination":path,"-":null,"+":body});
        self.copy = Some((id, path, body));
        Ok(result)
    }
    pub fn approve_copy(&mut self, id: &str, root: &Path) -> Result<()> {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use std::{fs::OpenOptions, io::Write};
        let (expected, path, body) = self.copy.take().ok_or(anyhow!("no preview"))?;
        ensure!(expected == id && path.parent() == Some(root) && root.is_absolute());
        let mut handles = Vec::new();
        ensure!(
            matches!(root.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        );
        for parent in root
            .ancestors()
            .filter(|p| p.parent().is_some())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            let h = OpenOptions::new()
                .read(true)
                .share_mode(1)
                .custom_flags(0x02200000)
                .open(parent)?;
            ensure!(h.metadata()?.file_attributes() & 0x400 == 0);
            handles.push(h);
        }
        self.active()?;
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(path)?;
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
        Ok(())
    }
}
pub const CLAUDE_ARGS: &[&str] = &[
    "--bare",
    "--setting-sources",
    "user",
    "--settings",
    "/clean/settings.json",
    "--strict-mcp-config",
    "--mcp-config",
    "/clean/mcp.json",
];
/// Fixed policies only. A policy is never authority to launch an unverified driver.
pub fn driver_policy(driver: &str) -> Result<(&'static str, &'static [&'static str])> {
    match driver {
        "fixture" => Ok(("/bin/sh", &["fixture.sh"])),
        "claude" => Ok(("claude", CLAUDE_ARGS)),
        "codex" => Ok((
            "codex",
            &[
                "exec",
                "--ephemeral",
                "--ignore-user-config",
                "--ignore-rules",
            ],
        )),
        "gemini" => Ok(("/bin/env", &["GEMINI_CLI_HOME=/clean", "gemini"])),
        _ => bail!("unknown driver"),
    }
}
impl Session {
    pub fn launch_agent(&mut self, driver: &str) -> Result<String> {
        let (program, args) = driver_policy(driver)?;
        ensure!(driver == "fixture", "driver config isolation unverified");
        // No caller-controlled string reaches the shell from this route.
        self.command(&format!("{program} {}", args.join(" ")))
    }
}
#[cfg(test)]
mod tests;

pub fn idle_expired(tick: u32, last: u32, minutes: u32) -> bool {
    tick.wrapping_sub(last) >= minutes.saturating_mul(60000)
}
