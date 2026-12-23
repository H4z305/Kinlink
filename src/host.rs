//! The owner's own relay: its admin secret, and who may use it. Only the window reaches this. There is no command for
//! the pipe, MCP, Telegram or a friend, and the secret never goes back to the page.
//! The secret is stored with the one address it was tested on, so no invite can make Kinlink send it elsewhere.
use super::*;
use kinlink_notifier::RelayAnswer;
use std::fs;

pub mod make;

const FILE: &str = "secrets/relay-admin.dpapi";

#[derive(Serialize, Deserialize)]
struct Hosted {
    url: String,
    secret: String,
}
/// HTTPS only: the secret travels in this request. Debug builds also take loopback, for the local Worker.
fn address(url: &str) -> Result<url::Url> {
    let u = settings::relay_url(url)?;
    let here = cfg!(debug_assertions)
        && match u.host() {
            Some(url::Host::Ipv4(a)) => a.is_loopback(),
            Some(url::Host::Ipv6(a)) => a.is_loopback(),
            _ => false,
        };
    ensure!((u.scheme() == "https" || here) && u.path() == "/", "invalid relay");
    Ok(u)
}
fn load<T: serde::de::DeserializeOwned>(home: &Path, file: &str) -> Option<T> {
    let sealed = hex::decode(fs::read(home.join(file)).ok()?).ok()?;
    outside::json(&storage::protect(&sealed, false).ok()?).ok()
}
fn save(home: &Path, file: &str, what: &impl Serialize) -> Result<()> {
    fs::create_dir_all(home.join("secrets"))?;
    let tmp = home.join("secrets").join(hex::encode(random()));
    fs::write(&tmp, hex::encode(storage::protect(&serde_json::to_vec(what)?, true)?))?;
    fs::rename(tmp, home.join(file))?;
    Ok(())
}
fn forget(home: &Path, file: &str) -> Result<()> {
    match fs::remove_file(home.join(file)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
fn reply(answer: RelayAnswer) -> Value {
    let why = match answer {
        RelayAnswer::Done => return json!({"ok":true}),
        RelayAnswer::WrongSecret => "secret",
        RelayAnswer::Full => "full",
        RelayAnswer::Silent => "silent",
        RelayAnswer::Unexpected => "odd",
    };
    json!({"ok":false,"why":why})
}
impl State {
    /// The hosted relay, if it is also the one this PC uses.
    fn hosts(&self) -> Option<Hosted> {
        let h: Hosted = load(&self.home, FILE)?;
        self.via()?.meets(&reach::Via::Own(h.url.clone())).then_some(h)
    }
}
pub async fn window(home: &Path, words: &[&str]) -> Result<Value> {
    let s = owned(home)?;
    match words {
        ["state"] => {
            let st = s.lock().unwrap();
            let kept: Option<Hosted> = load(home, FILE);
            Ok(json!({"hosting":st.hosts().is_some(),"url":kept.map(|h| h.url),"made":make::view(home),"job":st.making.view()}))
        }
        // The test is the first real use: it allows this PC. Nothing is stored unless the relay said yes.
        ["save", url, secret] => {
            let (Ok(url), secret) = (address(url), secret.trim()) else {
                return Ok(json!({"ok":false,"why":"address"}));
            };
            if !(32..=256).contains(&secret.len()) || !secret.bytes().all(|b| b.is_ascii_graphic()) {
                return Ok(json!({"ok":false,"why":"short"}));
            }
            let me = s.lock().unwrap().id.clone();
            let answer = kinlink_notifier::relay_admin(url.as_str(), secret, &me, true).await;
            if matches!(answer, RelayAnswer::Done) {
                save(home, FILE, &Hosted { url: url.into(), secret: secret.into() })?;
            }
            Ok(reply(answer))
        }
        ["forget"] => {
            ensure!(!s.lock().unwrap().making.running(), "busy");
            forget(home, FILE)?;
            Ok(json!({"ok":true}))
        }
        // Starting over with "Make my relay". The secret of another relay, set up by hand, stays.
        ["forget", "made"] => {
            ensure!(!s.lock().unwrap().making.running(), "busy");
            make::forget(home)?;
            Ok(json!({"ok":true}))
        }
        // The owner looked at Cloudflare, and the relay is not there any more.
        ["forget", "gone"] => {
            ensure!(!s.lock().unwrap().making.running(), "busy");
            make::gone(home, &s).await?;
            Ok(json!({"ok":true}))
        }
        // Which of several Cloudflare accounts to use. Nothing at all means none of them.
        ["pick", account] => Ok(json!(s.lock().unwrap().making.pick(account))),
        [action @ ("allow" | "remove"), id] => {
            let hosted = {
                let st = s.lock().unwrap();
                let peer = st.peers.get(*id).filter(|p| !p.practice).ok_or(anyhow!("unknown friend"))?;
                // Only someone whose digits were compared gets in. Anyone may be taken off.
                ensure!(*action == "remove" || !peer.revoked, "revoked");
                st.hosts().ok_or(anyhow!("not hosting this relay"))?
            };
            let answer = kinlink_notifier::relay_admin(&hosted.url, &hosted.secret, id, *action == "allow").await;
            s.lock().unwrap().store.record("relay list", json!({"action":action,"peer":id,"done":matches!(answer, RelayAnswer::Done)}))?;
            Ok(reply(answer))
        }
        _ => bail!("unsupported"),
    }
}
#[cfg(test)]
mod tests;
