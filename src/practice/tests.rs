use super::*;
/// A profile of its own with its service running, as the window has it.
async fn owner(mode: &str) -> (PathBuf, JoinHandle<Result<()>>) {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let home = std::env::temp_dir().join(format!("kinlink-practice-{}", hex::encode(&random()[..8])));
    init(&home).unwrap();
    if mode != "disabled" {
        let mut cfg = storage::defaults();
        cfg.relay = mode.into();
        std::fs::write(home.join("config.json"), serde_json::to_vec(&cfg).unwrap()).unwrap();
    }
    (home.clone(), serve(&home).await)
}
async fn serve(home: &Path) -> JoinHandle<Result<()>> {
    let dir = home.to_owned();
    let task = tokio::spawn(async move { run(&dir, true, false).await });
    for _ in 0..100 {
        if owned(home).is_ok() {
            return task;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("service did not start");
}
async fn stop(home: &Path, task: JoinHandle<Result<()>>) {
    owned(home).unwrap().lock().unwrap().stop.notify_one();
    task.await.unwrap().unwrap();
}
async fn mine(home: &Path, words: &[&str]) -> Result<Value> {
    desktop(home, words.iter().map(|w| w.to_string()).collect()).await
}
fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_else(|| panic!("{key}")).to_owned()
}
/// Up to the point where both sides show digits.
async fn digits(home: &Path) -> (String, String) {
    let invite = text(&window(home, &["start"]).await.unwrap(), "invite");
    let ours = mine(home, &["redeem", &invite]).await.unwrap();
    let theirs = window(home, &["redeem", &text(&ours, "response")]).await.unwrap();
    let shown = mine(home, &["reveal", &text(&theirs, "receipt")]).await.unwrap();
    (text(&shown, "sas"), text(&theirs, "sas"))
}
// One test: the practice friend is a single thing in the process.
#[tokio::test(flavor = "multi_thread")]
async fn the_whole_tour_and_every_way_out() {
    // SAFETY: set before anything reads it. A closed port stands in for the public relays.
    unsafe { std::env::set_var("KINLINK_TEST_PUBLIC_RELAYS", "http://127.0.0.1:9/") };
    // Also with a relay choice, where the profile's own endpoint cannot reach this PC directly.
    for mode in ["disabled", "n0"] {
        let (home, task) = owner(mode).await;
        // Wrong digits: the friend itself refuses, and nobody is paired.
        let (ours, theirs) = digits(&home).await;
        assert_eq!(ours, theirs);
        let wrong = format!("{}{}", if ours.starts_with('0') { '1' } else { '0' }, &ours[1..]);
        let refused = window(&home, &["accept", &wrong]).await.unwrap_err().to_string();
        assert_eq!(refused, "SAS mismatch");
        assert!(window(&home, &["accept", &ours]).await.is_err(), "a refused exchange is over");
        mine(&home, &["reject"]).await.unwrap();

        let (ours, _) = digits(&home).await;
        window(&home, &["accept", &ours]).await.unwrap();
        mine(&home, &["accept", &ours, ALIAS]).await.unwrap();
        assert_eq!(mine(&home, &["ping", ALIAS]).await.unwrap()["kind"], "pong");
        let held = window(&home, &["ask", "lint"]).await.unwrap();
        let hits = mine(&home, &["release", &text(&held, "held")]).await.unwrap();
        assert_eq!(hits["items"][0]["id"], "lint-tips");
        assert!(mine(&home, &["fetch", ALIAS, "lint-tips"]).await.is_ok());
        assert!(mine(&home, &["fetch", ALIAS, "team-playbook"]).await.is_err(), "trusted only");
        let review = mine(&home, &["adopt", ALIAS, "tidy-notes"]).await.unwrap();
        assert!(text(&review, "review").contains('['));

        // It is not a friend: no list, no count, no promotion, no install, no question meant for people.
        assert_eq!(mine(&home, &["friends"]).await.unwrap(), json!([]));
        assert!(mine(&home, &["trust", ALIAS, "trusted"]).await.is_err());
        let id = owned(&home).unwrap().lock().unwrap().practice.as_ref().unwrap().0.clone();
        let tools = mine(&home, &["mcp-request", "claude", "list"]).await.unwrap().to_string();
        assert!(tools.contains("tools") && !tools.contains(&id), "AI tools are not offered the practice friend");
        let target = home.join("install");
        std::fs::create_dir(&target).unwrap();
        let install = ["adopt", ALIAS, "tidy-notes", "--confirm", &text(&review, "confirm"), target.to_str().unwrap()];
        assert!(mine(&home, &install).await.is_err() && std::fs::read_dir(&target).unwrap().next().is_none());
        assert!(mine(&home, &["relay", "private", "https://127.0.0.1:1/"]).await.is_err(), "still nobody paired");
        let general = mine(&home, &["circle", "ask", "lint"]).await.unwrap();
        let none = mine(&home, &["release", &text(&general, "held")]).await.unwrap();
        assert_eq!((&none["items"], &none["offline"]), (&json!([]), &json!([])));
        // Loopback only.
        let friend = owned(&home.join(FOLDER)).unwrap();
        let ep = friend.lock().unwrap().endpoints.as_ref().unwrap().borrow().clone();
        assert!(ep.bound_sockets().iter().all(|a| a.ip().is_loopback()));
        assert!(ep.addr().ip_addrs().all(|a| a.ip().is_loopback()) && ep.addr().relay_urls().next().is_none());
        drop((friend, ep));

        window(&home, &["end"]).await.unwrap();
        assert!(!home.join(FOLDER).exists() && !home.join("quarantine").exists());
        assert!(mine(&home, &["ping", ALIAS]).await.is_err());
        assert_eq!(mine(&home, &["peers"]).await.unwrap(), json!({}));

        // A crash in the middle: this process forgets the friend but the files and the pairing are left.
        let (ours, _) = digits(&home).await;
        window(&home, &["accept", &ours]).await.unwrap();
        mine(&home, &["accept", &ours, ALIAS]).await.unwrap();
        let dead = FRIEND.lock().await.take().unwrap();
        owned(&home.join(FOLDER)).unwrap().lock().unwrap().stop.notify_one();
        let _ = dead.task.await;
        stop(&home, task).await;
        assert!(home.join(FOLDER).join("identity.key").is_file(), "the crash left it behind");
        // Something still holds one of the files when Kinlink starts again. The pairing is gone at once all the
        // same, and the files go as soon as they are let go.
        #[cfg(windows)]
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new().read(true).share_mode(0).open(home.join(FOLDER).join("history.key")).unwrap()
        };
        let task = serve(&home).await;
        assert_eq!(mine(&home, &["peers"]).await.unwrap(), json!({}));
        #[cfg(windows)]
        {
            assert!(home.join(FOLDER).join("history.key").exists(), "held for this test");
            drop(held);
        }
        let started = std::time::Instant::now();
        while home.join(FOLDER).exists() {
            assert!(started.elapsed().as_secs() < 10, "the leftover was never removed");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        stop(&home, task).await;
        std::fs::remove_dir_all(&home).unwrap();
    }
}
