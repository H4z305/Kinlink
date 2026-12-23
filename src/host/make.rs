//! "Make my relay": puts the relay that Kinlink carries on the owner's own Cloudflare account, updates it and removes it.
//! Only the window starts this, with a token the owner pasted for this one job. The token lives in the running
//! function and nowhere else, so it is gone when the function ends, however it ends.
//!
//! What Kinlink made is written down before it is made: a random name and a random mark that is put on the Worker as a
//! tag. A Worker counts as ours only with that name, that mark and, once known, the ID Cloudflare gave it. Making,
//! updating and trying again after a stop are the same steps, and each may run twice.
use super::*;
use kinlink_notifier::cloudflare::{Account, Api, Fault, Script, Upload};
use std::time::{Duration, Instant};
use tokio::{sync::oneshot, time::sleep};

pub use kinlink_notifier::cloudflare::Token;

const MADE: &str = "secrets/relay-made.dpapi";
/// The relay itself, built from relay-worker/index.ts by relay-worker/bundle.mjs.
const CODE: &str = include_str!("../../relay-worker/relay.js");
/// These three match relay-worker/wrangler.toml, and a test compares them.
const COMPATIBILITY: &str = "2026-10-01";
const STORAGE: (&str, &str) = ("v1", "Room");

/// Cloudflare's page for a new token, with the two permissions already chosen: change Workers, and see which accounts
/// there are. The owner still reads and confirms it there.
pub const TOKEN_PAGE: &str = "https://dash.cloudflare.com/profile/api-tokens?permissionGroupKeys=%5B%7B%22key%22%3A%22workers_scripts%22%2C%22type%22%3A%22edit%22%7D%2C%7B%22key%22%3A%22account_settings%22%2C%22type%22%3A%22read%22%7D%5D&accountId=*&zoneId=all&name=Kinlink%20relay%20(delete%20after%20use)";
/// Where the owner deletes it again.
pub const TOKEN_LIST: &str = "https://dash.cloudflare.com/profile/api-tokens";

#[derive(Serialize, Deserialize, Clone)]
struct Made {
    account: String,
    name: String,
    mark: String,
    secret: String,
    /// From here on a Worker of ours may exist, even if no answer ever came.
    sent: bool,
    worker: Option<String>,
    url: Option<String>,
    /// The version that is there now, once it has its address. What is left then needs no token.
    code: Option<String>,
    /// It has answered, and this PC was allowed on it.
    ready: bool,
}
impl Made {
    fn new(account: &str) -> Self {
        Self {
            account: account.into(),
            name: format!("kinlink-relay-{}", hex::encode(&random()[..4])),
            mark: format!("kinlink-{}", hex::encode(&random()[..16])),
            secret: hex::encode(random()),
            sent: false,
            worker: None,
            url: None,
            code: None,
            ready: false,
        }
    }
    fn is(&self, w: &Script) -> bool {
        w.tags.contains(&self.mark) && self.worker.as_ref().is_none_or(|id| *id == w.id)
    }
}
fn version() -> String {
    blake3::hash(format!("{COMPATIBILITY}\n{}", CODE.replace("\r\n", "\n")).as_bytes()).to_hex()[..16].to_owned()
}
/// For the page: never the name of the account, the mark or the secret.
pub(super) fn view(home: &Path) -> Value {
    load::<Made>(home, MADE).filter(|m| m.sent).map_or(Value::Null, |m| {
        let old = m.code.as_ref().is_some_and(|c| *c != version());
        json!({"url":m.url,"ready":m.ready,"waiting":!m.ready && m.code.is_some(),"old":old})
    })
}
/// Also forgets the secret kept for the same relay, but never that of another one.
pub(super) fn forget(home: &Path) -> Result<()> {
    let url = load::<Made>(home, MADE).and_then(|m| m.url);
    if url.is_some() && load::<Hosted>(home, FILE).map(|h| h.url) == url {
        super::forget(home, FILE)?;
    }
    super::forget(home, MADE)
}

/// How far the one running job is. The page asks for it.
#[derive(Default)]
pub struct Progress {
    step: Option<&'static str>,
    accounts: Vec<Account>,
    choose: Option<oneshot::Sender<String>>,
}
impl Progress {
    pub(super) fn running(&self) -> bool {
        self.step.is_some()
    }
    pub(super) fn view(&self) -> Value {
        let accounts: Vec<_> = self.accounts.iter().map(|a| json!({"id":a.id,"name":a.name})).collect();
        self.step.map_or(Value::Null, |step| json!({"step":step,"accounts":accounts}))
    }
    pub(super) fn pick(&mut self, account: &str) -> bool {
        self.choose.take().is_some_and(|c| c.send(account.into()).is_ok())
    }
}
/// Why it stopped. The page has a sentence for each word, and nothing else leaves this file.
struct Stop(&'static str, u64);
type Job<T> = std::result::Result<T, Stop>;
impl From<Fault> for Stop {
    fn from(f: Fault) -> Self {
        match f {
            Fault::Offline => Self("offline", 0),
            Fault::Token => Self("token", 0),
            Fault::Key => Self("key", 0),
            Fault::Rights => Self("rights", 0),
            Fault::Rate => Self("rate", 0),
            Fault::Email => Self("email", 0),
            Fault::Down => Self("down", 0),
            Fault::Odd => Self("odd-cloudflare", 0),
            Fault::Refused(n) => Self("refused", n),
        }
    }
}
/// The rest is this PC: a full disk, a locked file, a service that is ending.
impl From<anyhow::Error> for Stop {
    fn from(_: anyhow::Error) -> Self {
        Self("local", 0)
    }
}
pub enum Task {
    /// Makes it, updates it, or goes on where a stop left off.
    Make(Token),
    /// The part after Cloudflare is done: wait for the address, allow this PC, switch it on.
    Finish,
    Remove(Token),
}
struct Run<'a> {
    home: &'a Path,
    s: Shared,
    wide: bool,
}
/// However the job ends, the next one can start.
impl Drop for Run<'_> {
    fn drop(&mut self) {
        self.s.lock().unwrap().making = Default::default();
    }
}
pub async fn window(home: &Path, task: Task) -> Result<Value> {
    let s = owned(home)?;
    {
        let mut st = s.lock().unwrap();
        if st.making.running() {
            return Ok(json!({"ok":false,"why":"busy"}));
        }
        st.making.step = Some("token");
    }
    let mut run = Run { home, s, wide: false };
    let what = if matches!(task, Task::Remove(_)) { "relay removed" } else { "relay made" };
    let end = match task {
        Task::Make(token) => run.make(token).await,
        Task::Finish => run.finish().await,
        Task::Remove(token) => run.remove(token).await,
    };
    let v = match end {
        Ok(()) => json!({"ok":true,"wide":run.wide}),
        Err(Stop(why, code)) => json!({"ok":false,"why":why,"code":code,"wide":run.wide}),
    };
    run.s.lock().unwrap().store.record(what, &v)?;
    Ok(v)
}
impl Run<'_> {
    fn step(&self, name: &'static str) {
        self.s.lock().unwrap().making.step = Some(name);
    }
    fn keep(&self, m: &Made) -> Job<()> {
        Ok(save(self.home, MADE, m)?)
    }
    /// The account to work in. A relay that may exist already ties the job to its own account.
    async fn account(&mut self, api: &Api, kept: Option<&Made>) -> Job<String> {
        self.step("account");
        let mut list = api.accounts().await?;
        if let Some(m) = kept.filter(|m| m.sent) {
            return if list.iter().any(|a| a.id == m.account) { Ok(m.account.clone()) } else { Err(Stop("account", 0)) };
        }
        match list.len() {
            0 => Err(Stop("rights", 0)),
            1 => Ok(list.remove(0).id),
            _ => {
                let ids: Vec<_> = list.iter().map(|a| a.id.clone()).collect();
                let (choose, chosen) = oneshot::channel();
                {
                    let mut st = self.s.lock().unwrap();
                    st.making.step = Some("pick");
                    st.making.accounts = list;
                    st.making.choose = Some(choose);
                }
                // The token waits with the question, but not for ever.
                let answer = tokio::time::timeout(Duration::from_secs(180), chosen).await;
                self.s.lock().unwrap().making.accounts.clear();
                let id = answer.ok().and_then(|a| a.ok()).ok_or(Stop("cancelled", 0))?;
                if ids.contains(&id) { Ok(id) } else { Err(Stop("cancelled", 0)) }
            }
        }
    }
    async fn make(&mut self, token: Token) -> Job<()> {
        let kept: Option<Made> = load(self.home, MADE);
        let api = Api::open(token).await?;
        let account = self.account(&api, kept.as_ref()).await?;
        self.wide = api.too_strong(&account).await;
        let mut m = kept.filter(|m| m.account == account).unwrap_or_else(|| Made::new(&account));

        self.step("address");
        let (sub, fresh) = match api.subdomain(&account).await? {
            Some(s) => (s, false),
            None => (self.new_subdomain(&api, &account).await?, true),
        };

        self.step("upload");
        let mut found = api.script(&account, &m.name).await?;
        while let Some(w) = &found {
            if m.is(w) {
                break;
            }
            // Someone else's. Before we ever sent anything another name does; afterwards the owner should look.
            if m.sent {
                return Err(Stop("foreign", 0));
            }
            m = Made::new(&account);
            found = api.script(&account, &m.name).await?;
        }
        let storage = match found.as_ref().and_then(|w| w.migration.as_deref()) {
            None => Some(STORAGE),
            Some(tag) if tag == STORAGE.0 => None,
            Some(_) => return Err(Stop("newer", 0)),
        };
        if found.is_none() {
            // Deleted at Cloudflare since: this is a new Worker with an empty list.
            m.worker = None;
            m.ready = false;
        }
        m.sent = true;
        m.code = None;
        m.url = Some(relay_address(&m.name, &sub));
        self.keep(&m)?;
        api.upload(
            &account,
            &Upload { name: &m.name, code: CODE, compatibility: COMPATIBILITY, secret: &m.secret, tags: &["kinlink-relay", &m.mark], storage },
        )
        .await?;
        // A new Worker can take a moment to be listed. Its mark is proof enough until its ID is known.
        if let Ok(Some(w)) = api.script(&account, &m.name).await
            && m.is(&w)
        {
            m.worker = Some(w.id);
        }
        api.publish(&account, &m.name).await?;
        m.code = Some(version());
        self.keep(&m)?;
        drop(api); // the token's work is done
        if fresh {
            // Asking for a brand-new name too early makes Windows remember that it does not exist.
            self.step("wait");
            sleep(Duration::from_secs(if cfg!(debug_assertions) { 0 } else { 15 })).await;
        }
        self.finish().await
    }
    async fn new_subdomain(&self, api: &Api, account: &str) -> Job<String> {
        for _ in 0..4 {
            let name = format!("kinlink-{}", hex::encode(&random()[..5]));
            if api.take_subdomain(account, &name).await? {
                return Ok(name);
            }
        }
        Err(Stop("name", 0))
    }
    async fn finish(&mut self) -> Job<()> {
        let mut m: Made = load(self.home, MADE).ok_or(Stop("gone", 0))?;
        let url = m.url.clone().filter(|_| m.code.is_some()).ok_or(Stop("gone", 0))?;
        self.step("wait");
        let me = self.s.lock().unwrap().id.clone();
        let patience = Duration::from_secs(if cfg!(debug_assertions) { 6 } else { 120 });
        let start = Instant::now();
        // The first real use: it proves the address and the secret, and allows this PC.
        while !matches!(kinlink_notifier::relay_admin(&url, &m.secret, &me, true).await, RelayAnswer::Done) {
            if start.elapsed() > patience {
                return Err(Stop("slow", 0));
            }
            sleep(Duration::from_secs(if cfg!(debug_assertions) { 1 } else { 4 })).await;
        }
        let target = reach::Via::Own(url.clone());
        let in_use = self.s.lock().unwrap().via().is_some_and(|v| v.meets(&target));
        if !(m.ready && in_use) {
            self.step("test");
            self.connect(&url).await?;
        }
        let hosted = Hosted { url: url.clone(), secret: m.secret.clone() };
        // An update leaves the owner's choice alone. Only a relay that was just made is switched on.
        if !m.ready {
            self.step("on");
            let paired = self.s.lock().unwrap().peers.values().any(Peer::real);
            settings::restart(&self.s, &["relay".into(), if paired { "private" } else { "later" }.into(), url]).await?;
            m.ready = true;
        }
        // Last, because it takes the place of the secret of a relay set up by hand.
        save(self.home, FILE, &hosted)?;
        self.keep(&m)
    }
    /// Connects through the relay as this PC will, on a connection of its own.
    async fn connect(&self, url: &str) -> Job<()> {
        let mut cfg = self.s.lock().unwrap().config.clone();
        cfg.relay = format!("self_hosted({url})");
        let key = SecretKey::from_bytes(&storage::key(self.home, "identity.key")?);
        let ep = wire::bind(&cfg, key, false).await?;
        let patience = Duration::from_secs(if cfg!(debug_assertions) { 10 } else { 40 });
        let there = tokio::time::timeout(patience, ep.online()).await.is_ok();
        ep.close().await;
        if there { Ok(()) } else { Err(Stop("slow", 0)) }
    }
    async fn remove(&mut self, token: Token) -> Job<()> {
        let m: Made = load(self.home, MADE).ok_or(Stop("gone", 0))?;
        let api = Api::open(token).await?;
        let account = self.account(&api, Some(&m)).await?;
        self.wide = api.too_strong(&account).await;
        self.step("remove");
        match api.script(&account, &m.name).await? {
            Some(w) if m.is(&w) => api.delete(&account, &m.name).await?,
            Some(_) => return Err(Stop("foreign", 0)),
            // Deleted there already, or the list is not complete. Only the owner can tell.
            None => return Err(Stop("unlisted", 0)),
        }
        drop(api);
        Ok(gone(self.home, &self.s).await?)
    }
}
/// The relay no longer exists: stops using it and forgets it.
pub(super) async fn gone(home: &Path, s: &Shared) -> Result<()> {
    let url = load::<Made>(home, MADE).and_then(|m| m.url).unwrap_or_default();
    let target = reach::Via::Own(url);
    if s.lock().unwrap().via().is_some_and(|v| v.meets(&target)) {
        settings::restart(s, &["relay".into(), "disabled".into()]).await?;
    }
    forget(home)
}
/// Both parts are single labels by now, so this can only be a host under workers.dev. A debug build has its stand-in.
fn relay_address(name: &str, subdomain: &str) -> String {
    if cfg!(debug_assertions) {
        return std::env::var("KINLINK_TEST_MADE_RELAY").unwrap_or_else(|_| "http://127.0.0.1:9/".into());
    }
    format!("https://{name}.{subdomain}.workers.dev/")
}
#[cfg(test)]
mod tests;
