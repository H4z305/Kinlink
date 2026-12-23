use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const SECRET: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCD";
/// A relay that gives one fixed answer, or none. Every request it saw comes back.
async fn relay(answer: Option<&'static str>) -> (String, Arc<Mutex<Vec<String>>>) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", l.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    tokio::spawn(async move {
        let mut open = vec![];
        while let Ok((mut c, _)) = l.accept().await {
            let mut buf = vec![0; 4096];
            let n = c.read(&mut buf).await.unwrap_or(0);
            log.lock().unwrap().push(String::from_utf8_lossy(&buf[..n]).into_owned());
            match answer {
                Some(a) => drop(c.write_all(a.as_bytes()).await),
                None => open.push(c),
            }
        }
    });
    (url, seen)
}
fn peer(alias: &str) -> Peer {
    serde_json::from_value(json!({"alias":alias,"trust":"stranger","epoch":"e","revoked":false,"port":0,"commit":"c"})).unwrap()
}
#[tokio::test(flavor = "multi_thread")]
async fn only_the_tested_relay_gets_the_secret_and_only_paired_friends_get_in() {
    let home = std::env::temp_dir().join(format!("kinlink-host-{}", hex::encode(&random()[..8])));
    init(&home).unwrap();
    let dir = home.clone();
    let task = tokio::spawn(async move { run(&dir, false, false).await });
    while owned(&home).is_err() {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let s = owned(&home).unwrap();
    let ask = |w: Vec<String>| {
        let home = home.clone();
        async move { window(&home, &w.iter().map(String::as_str).collect::<Vec<_>>()).await }
    };
    let words = |w: &[&str]| w.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let sealed = home.join(FILE);

    // Relays that refuse, lie, send us elsewhere or never answer: each is named, and nothing is stored.
    let (elsewhere, followed) = relay(Some("HTTP/1.1 204 No Content\r\n\r\n")).await;
    let away: &'static str = format!("HTTP/1.1 307 Temporary Redirect\r\nLocation: {elsewhere}\r\nContent-Length: 0\r\n\r\n").leak();
    for (answer, why) in [
        (Some("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"), "secret"),
        (Some("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"), "odd"),
        (Some(away), "odd"),
        (Some("nonsense\r\n\r\n"), "silent"),
        (None, "silent"),
    ] {
        let (url, _) = relay(answer).await;
        let v = ask(words(&["save", &url, SECRET])).await.unwrap();
        assert_eq!(v, json!({"ok":false,"why":why}));
        assert!(!sealed.exists());
    }
    assert!(followed.lock().unwrap().is_empty(), "a redirect never carries the secret on");
    for (url, secret, why) in [
        ("http://relay.example.org/", SECRET, "address"),
        ("http://10.0.0.2/", SECRET, "address"),
        ("https://relay.example.org/path", SECRET, "address"),
        ("https://relay.example.org/", "short", "short"),
        ("https://relay.example.org/", "0123456789abcdef 0123456789abcdef\r\nX: y", "short"),
    ] {
        assert_eq!(ask(words(&["save", url, secret])).await.unwrap()["why"], why, "{url}");
    }

    let (url, seen) = relay(Some("HTTP/1.1 204 No Content\r\n\r\n")).await;
    let saved = ask(words(&["save", &url, SECRET])).await.unwrap();
    assert_eq!(saved, json!({"ok":true}));
    let me = s.lock().unwrap().id.clone();
    let first = seen.lock().unwrap()[0].to_lowercase();
    assert!(first.starts_with(&format!("put /admin/{me} ")) && first.contains(&format!("authorization: bearer {}", SECRET.to_lowercase())));
    let raw = fs::read_to_string(&sealed).unwrap();
    assert!(!raw.contains(SECRET) && !raw.contains(&hex::encode(SECRET)), "stored sealed");
    assert_eq!(load::<Hosted>(&home, FILE).unwrap().secret, SECRET);

    let (friend, gone, stranger) = ("a1".repeat(32), "b2".repeat(32), "c3".repeat(32));
    {
        let mut st = s.lock().unwrap();
        st.peers.insert(friend.clone(), peer("sam"));
        st.peers.insert(gone.clone(), Peer { revoked: true, ..peer("old") });
    }
    // The secret belongs to this relay. While another one is in use, no list is touched.
    assert_eq!(ask(words(&["state"])).await.unwrap()["hosting"], false);
    fs::write(home.join("pending-relay"), "https://other.example.org/").unwrap();
    assert!(ask(words(&["allow", &friend])).await.is_err());
    fs::write(home.join("pending-relay"), &url).unwrap();
    let state = ask(words(&["state"])).await.unwrap();
    assert_eq!((&state["hosting"], &state["url"]), (&json!(true), &json!(url)));

    assert!(ask(words(&["allow", &stranger])).await.is_err() && ask(words(&["allow", &gone])).await.is_err());
    assert_eq!(seen.lock().unwrap().len(), 1, "neither reached the relay");
    assert_eq!(ask(words(&["allow", &friend])).await.unwrap()["ok"], true);
    assert_eq!(ask(words(&["remove", &gone])).await.unwrap()["ok"], true);
    let log = seen.lock().unwrap().clone();
    assert!(log[1].starts_with(&format!("PUT /admin/{friend} ")) && log[2].starts_with(&format!("DELETE /admin/{gone} ")));

    // Not from the pipe, and not even through the window's general commands.
    for w in [vec!["host", "state"], vec!["host", "allow", friend.as_str()], vec!["host", "save", url.as_str(), SECRET]] {
        let w: Vec<String> = w.iter().map(|x| x.to_string()).collect();
        assert!(desktop(&home, w.clone()).await.is_err());
        assert_eq!(ipc::call(&home, w).await.unwrap_err().to_string(), "window only");
    }
    let history = s.lock().unwrap().store.log().unwrap().to_string();
    assert!(!history.contains(SECRET), "never in the history");
    assert_eq!(ask(words(&["forget"])).await.unwrap()["ok"], true);
    assert!(!sealed.exists() && ask(words(&["allow", &friend])).await.is_err());
    s.lock().unwrap().stop.notify_one();
    drop(s);
    task.await.unwrap().unwrap();
    fs::remove_dir_all(home).unwrap();
}

struct Pc {
    home: PathBuf,
    task: tokio::task::JoinHandle<Result<()>>,
}
async fn pc() -> Pc {
    let home = std::env::temp_dir().join(format!("kinlink-host-{}", hex::encode(&random()[..8])));
    init(&home).unwrap();
    let dir = home.clone();
    let task = tokio::spawn(async move { run(&dir, false, false).await });
    while owned(&home).is_err() {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Pc { home, task }
}
impl Pc {
    async fn ask(&self, words: &[&str]) -> Result<Value> {
        desktop(&self.home, words.iter().map(|w| w.to_string()).collect()).await
    }
}
/// The real Worker code in Miniflare, started by scripts/verify-v1-public.ps1. The host invites, as in the guide.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/two.mjs"]
async fn a_friend_gets_in_only_after_the_hosts_click() {
    let (url, secret) = (std::env::var("KINLINK_TEST_RELAY").unwrap(), std::env::var("KINLINK_TEST_RELAY_SECRET").unwrap());
    let (host, guest) = (pc().await, pc().await);
    assert_eq!(window(&host.home, &["save", &url, SECRET]).await.unwrap()["why"], "secret");
    assert_eq!(window(&host.home, &["save", &url, &secret]).await.unwrap()["ok"], true);
    host.ask(&["relay", "later", &url]).await.unwrap();
    let invite = host.ask(&["invite"]).await.unwrap()["invite"].as_str().unwrap().to_owned();
    // The guest has typed nothing: the invite names the relay, and it is used only once approved.
    let seen = guest.ask(&["via", &invite]).await.unwrap();
    assert_eq!((&seen["match"], &seen["theirs"]["url"]), (&json!(false), &json!(url)));
    assert_eq!(guest.ask(&["status"]).await.unwrap()["relay"], "disabled");
    guest.ask(&["relay", "later", &url]).await.unwrap();
    let response = guest.ask(&["redeem", &invite]).await.unwrap();
    let receipt = host.ask(&["redeem", response["response"].as_str().unwrap()]).await.unwrap();
    let id = receipt["id"].as_str().unwrap();
    assert!(window(&host.home, &["allow", id]).await.is_err(), "not before the digits were compared");
    let shown = guest.ask(&["reveal", receipt["receipt"].as_str().unwrap()]).await.unwrap();
    guest.ask(&["accept", shown["sas"].as_str().unwrap(), "host"]).await.unwrap();
    host.ask(&["accept", receipt["sas"].as_str().unwrap(), "guest"]).await.unwrap();
    for pc in [&host, &guest] {
        pc.ask(&["relay", "private", &url]).await.unwrap();
    }
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    assert!(guest.ask(&["ping", "host"]).await.is_err(), "the relay does not know the guest yet");
    assert_eq!(window(&host.home, &["allow", id]).await.unwrap()["ok"], true);
    // The guest does nothing more. Kinlink keeps knocking at the relay and gets in.
    let mut met = false;
    for _ in 0..3 {
        met = guest.ask(&["ping", "host"]).await.is_ok();
        if met {
            break;
        }
    }
    assert!(met, "connected after the host's click");
    host.ask(&["revoke", "guest"]).await.unwrap();
    assert_eq!(window(&host.home, &["remove", id]).await.unwrap()["ok"], true);
    for pc in [host, guest] {
        owned(&pc.home).unwrap().lock().unwrap().stop.notify_one();
        pc.task.await.unwrap().unwrap();
        let _ = fs::remove_dir_all(pc.home);
    }
}
