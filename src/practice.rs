//! The practice friend of the first-friend tour: a second, throwaway Kinlink that this process runs on
//! this PC. It is the real service with its own identity, reachable over loopback only, holding demo text.
//! The owner's profile gives it nothing: it stays a stranger, can only be dialed, and is left out of every
//! list, count and question. Its folder sits inside the profile, so it has the same owner-only access, and
//! both sides are wiped at the end or, after a crash, before the next start.
use super::*;
use std::time::Duration;
use tokio::task::JoinHandle;

pub(crate) const FOLDER: &str = "practice";
pub const ALIAS: &str = "Practice-friend";
/// Id, kind, lowest trust, description, text. All of it is demo content.
const SHELF: [(&str, &str, &str, &str, &str); 4] = [
    ("welcome", "listing", "stranger", "Welcome from the practice friend. Ping me and search my shelf.", ""),
    ("lint-tips", "work", "friend", "Lint checks for a small project: formatter, warnings, commit messages", include_str!("practice/lint-tips.md")),
    ("tidy-notes", "skill", "friend", "Tidy notes skill: turns pasted meeting notes into five bullets", include_str!("practice/tidy-notes.md")),
    ("team-playbook", "work", "trusted", "Team playbook for trusted friends only", include_str!("practice/team-playbook.md")),
];
struct Friend {
    owner: PathBuf,
    task: JoinHandle<()>,
}
static FRIEND: tokio::sync::Mutex<Option<Friend>> = tokio::sync::Mutex::const_new(None);

async fn ask(home: &Path, words: &[&str]) -> Result<Value> {
    desktop(&home.join(FOLDER), words.iter().map(|w| w.to_string()).collect()).await
}
/// Called before the profile opens for business, so nothing of an interrupted tour is ever active.
pub(crate) fn sweep(home: &Path, store: &storage::Store) -> Result<()> {
    let peers = store.peers()?;
    for id in peers.iter().filter(|(_, p)| p.practice).map(|(id, _)| id) {
        store.forget(id)?;
    }
    clear(home);
    Ok(())
}
/// Deletes the files of an interrupted tour. Nothing uses them any more, but Windows can hold a file for a moment
/// after a crash, so the service asks again every second until they are gone. False while something is left.
/// Never touches the folder of a practice friend that is running.
pub(crate) fn clear(home: &Path) -> bool {
    let folder = home.join(FOLDER);
    let running = FRIEND.try_lock().map_or(true, |f| f.as_ref().is_some_and(|f| f.owner == home));
    !running && (!folder.exists() || std::fs::remove_dir_all(&folder).is_ok())
}
/// Owner window only. The daemon's pipe has no way to reach this.
pub async fn window(home: &Path, words: &[&str]) -> Result<Value> {
    match words {
        ["start"] => start(home).await,
        ["end"] => end(home).await,
        ["redeem", code] => ask(home, &["redeem", code]).await,
        // Its own service compares the digits with its own. Nothing here decides for it.
        ["accept", sas] => {
            ask(home, &["accept", sas, "you"]).await?;
            ask(home, &["trust", "you", "friend"]).await
        }
        ["ask", question] => {
            let s = owned(home)?;
            let mut st = s.lock().unwrap();
            ensure!(st.practice.is_some(), "no practice friend");
            st.ask_circle("owner", question, true)
        }
        _ => bail!("unsupported"),
    }
}
async fn start(home: &Path) -> Result<Value> {
    end(home).await?;
    let owner = owned(home)?;
    let folder = home.join(FOLDER);
    let mut friend = FRIEND.lock().await;
    let id = init(&folder)?["id"].as_str().ok_or(anyhow!("id"))?.to_owned();
    let dir = folder.clone();
    let task = tokio::spawn(async move {
        let _ = run(&dir, false, false).await;
    });
    *friend = Some(Friend { owner: home.into(), task });
    drop(friend);
    let ready = async {
        for _ in 0..100 {
            if ask(home, &["status"]).await.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        for (id, kind, level, about, text) in SHELF {
            let mut words = vec!["shelf", "add", id, kind, level, about];
            if !text.is_empty() {
                words.push(text);
            }
            let staged = ask(home, &words).await?;
            let version = staged["preview"]["version"].to_string();
            ask(home, &["shelf", "publish", id, &version]).await?;
        }
        let key = owner.lock().unwrap().sign.clone();
        let ep = wire::loopback(key).await?;
        owner.lock().unwrap().practice = Some((id, ep));
        ask(home, &["invite"]).await
    }
    .await;
    if ready.is_err() {
        end(home).await?;
    }
    ready
}
/// Stops the practice friend and removes it from this PC and from the owner's profile.
pub async fn end(home: &Path) -> Result<Value> {
    let mut friend = FRIEND.lock().await;
    if friend.as_ref().is_some_and(|f| f.owner != home) {
        return Ok(json!(true));
    }
    let folder = home.join(FOLDER);
    if let Some(mut f) = friend.take() {
        if let Ok(s) = owned(&folder) {
            s.lock().unwrap().stop.notify_one();
        }
        if tokio::time::timeout(Duration::from_secs(4), &mut f.task).await.is_err() {
            f.task.abort();
        }
    }
    if let Ok(s) = owned(home) {
        let ep = {
            let mut st = s.lock().unwrap();
            let ids: Vec<_> = st.peers.iter().filter(|(_, p)| p.practice).map(|(id, _)| id.clone()).collect();
            for id in ids {
                st.links.retain(|_, c| c.remote_id().to_string() != id);
                st.store.forget(&id)?;
                st.peers.remove(&id);
            }
            st.practice.take()
        };
        if let Some((_, ep)) = ep {
            ep.close().await;
        }
    }
    // Windows keeps a folder while its database is open. The service has just closed it.
    for _ in 0..40 {
        if !folder.exists() || std::fs::remove_dir_all(&folder).is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    ensure!(!folder.exists(), "practice folder in use");
    Ok(json!(true))
}
#[cfg(test)]
mod tests;
