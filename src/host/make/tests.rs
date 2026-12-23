//! Making a relay against relay-worker/cloudflare-stub.mjs, started by scripts/verify-v1-relay.ps1. The relay is the real
//! one, in the Workers runtime on this PC. Debug builds never reach Cloudflare itself.
use super::*;

const TOKEN: &str = "cfut_STUBCANARY_a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6";

/// One plain HTTP call to the stand-in. It closes the connection after each answer.
async fn stub(method: &str, path: &str, body: &Value) -> Value {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port: u16 = std::env::var("KINLINK_TEST_CLOUDFLARE").unwrap().parse().unwrap();
    let mut c = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let body = body.to_string();
    let head = format!("{method} /stub/{path} HTTP/1.0\r\nContent-Length: {}\r\n\r\n{body}", body.len());
    c.write_all(head.as_bytes()).await.unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).await.unwrap();
    serde_json::from_str(out.split_once("\r\n\r\n").unwrap().1).unwrap()
}
async fn set(v: Value) {
    assert_eq!(stub("POST", "set", &v).await, true);
}
async fn state() -> Value {
    stub("GET", "state", &json!({})).await
}
async fn fresh() {
    assert_eq!(stub("POST", "reset", &json!({})).await, true);
    set(json!({"token":TOKEN})).await;
}
struct Pc {
    home: PathBuf,
    task: tokio::task::JoinHandle<Result<()>>,
}
impl Pc {
    async fn new() -> Self {
        let home = std::env::temp_dir().join(format!("kinlink-make-{}", hex::encode(&random()[..8])));
        init(&home).unwrap();
        let task = Self::start(&home).await;
        Self { home, task }
    }
    async fn start(home: &Path) -> tokio::task::JoinHandle<Result<()>> {
        let dir = home.to_owned();
        let task = tokio::spawn(async move { run(&dir, false, false).await });
        while owned(home).is_err() {
            sleep(Duration::from_millis(50)).await;
        }
        task
    }
    async fn make(&self) -> Value {
        window(&self.home, Task::Make(Token::new(TOKEN.into()))).await.unwrap()
    }
    async fn remove(&self) -> Value {
        window(&self.home, Task::Remove(Token::new(TOKEN.into()))).await.unwrap()
    }
    async fn view(&self) -> Value {
        super::super::window(&self.home, &["state"]).await.unwrap()
    }
    fn made(&self) -> Made {
        load(&self.home, MADE).unwrap()
    }
    /// Ends the service and looks for the token in every file and in the history.
    async fn end(self) {
        let s = owned(&self.home).unwrap();
        let log = s.lock().unwrap().store.log().unwrap().to_string();
        assert!(log.contains("relay made") && !log.contains("STUBCANARY"), "the history names the job, never the token");
        s.lock().unwrap().stop.notify_one();
        drop(s);
        self.task.await.unwrap().unwrap();
        let mut dirs = vec![self.home.clone()];
        while let Some(d) = dirs.pop() {
            for e in fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
                if e.is_dir() {
                    dirs.push(e);
                } else {
                    let bytes = fs::read(&e).unwrap();
                    let opened = hex::decode(&bytes).ok().and_then(|b| storage::protect(&b, false).ok()).unwrap_or_default();
                    for b in [bytes, opened] {
                        assert!(!b.windows(10).any(|w| w == b"STUBCANARY"), "token in {}", e.display());
                    }
                }
            }
        }
        let _ = fs::remove_dir_all(self.home);
    }
}
fn why(v: &Value) -> &str {
    assert_eq!(v["ok"], false, "{v}");
    v["why"].as_str().unwrap()
}

#[test]
fn the_shipped_relay_matches_its_sources() {
    let toml = include_str!("../../../relay-worker/wrangler.toml");
    assert!(toml.contains(&format!("compatibility_date = \"{COMPATIBILITY}\"")));
    assert!(toml.contains(&format!("tag = \"{}\"\nnew_sqlite_classes = [\"{}\"]", STORAGE.0, STORAGE.1)) || toml.contains(&format!("tag = \"{}\"\r\nnew_sqlite_classes = [\"{}\"]", STORAGE.0, STORAGE.1)));
    assert_eq!(toml.matches("[[migrations]]").count(), 1);
    assert!(CODE.contains("iroh-relay-v3") && CODE.contains("ADMIN_SECRET"));
    let u = url::Url::parse(TOKEN_PAGE).unwrap();
    assert_eq!(u.host_str(), Some("dash.cloudflare.com"));
    let asked = u.query_pairs().find(|(k, _)| k == "permissionGroupKeys").unwrap().1;
    assert_eq!(serde_json::from_str::<Value>(&asked).unwrap(), json!([{"key":"workers_scripts","type":"edit"},{"key":"account_settings","type":"read"}]));
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/cloudflare-stub.mjs"]
async fn made_updated_and_removed() {
    fresh().await;
    let pc = Pc::new().await;
    assert_eq!(pc.view().await["made"], Value::Null);
    let said = pc.make().await;
    assert_eq!(said, json!({"ok":true,"wide":false}));
    let m = pc.made();
    let there = state().await;
    let w = &there["scripts"][&m.name];
    assert_eq!(w["tags"], json!(["kinlink-relay", m.mark]));
    assert_eq!((&w["published"], &w["previews"], &w["uploads"]), (&json!(true), &json!(false), &json!(1)));
    assert_eq!(w["meta"]["observability"], json!({"enabled":false}), "no request logs at Cloudflare");
    assert_eq!(m.worker.as_deref(), w["tag"].as_str());
    assert!(there["subdomain"].as_object().unwrap().values().all(|s| s.as_str().unwrap().starts_with("kinlink-")));
    let calls: Vec<_> = there["calls"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().replace(&m.name, "NAME")).collect();
    assert_eq!(
        calls,
        [
            "GET /user/tokens/verify",
            "GET /accounts",
            "GET /user/tokens",
            "GET storage/kv/namespaces",
            "GET subdomain",
            "PUT subdomain",
            "GET scripts",
            "PUT scripts/NAME",
            "GET scripts",
            "POST scripts/NAME/subdomain"
        ],
        "these calls and no others"
    );
    // This PC is allowed, the secret is kept, and it waits for the first friend as any own relay does.
    let url = m.url.clone().unwrap();
    let v = pc.view().await;
    assert_eq!((&v["hosting"], &v["url"], &v["job"]), (&json!(true), &json!(url), &Value::Null));
    assert_eq!(v["made"], json!({"url":url,"ready":true,"waiting":false,"old":false}));
    assert!(!v.to_string().contains(&m.secret) && !v.to_string().contains(&m.mark) && !v.to_string().contains(&m.account));
    assert_eq!(fs::read_to_string(pc.home.join("pending-relay")).unwrap(), url);

    // An update: the same Worker, its storage untouched, and the owner's present choice left alone.
    desktop(&pc.home, vec!["relay".into(), "disabled".into()]).await.unwrap();
    save(&pc.home, MADE, &Made { code: Some("older".into()), ..m.clone() }).unwrap();
    assert_eq!(pc.view().await["made"]["old"], true);
    assert_eq!(pc.make().await["ok"], true);
    let there = state().await;
    assert_eq!(there["scripts"].as_object().unwrap().len(), 1);
    let w = &there["scripts"][&m.name];
    assert_eq!((&w["uploads"], w["tag"].as_str()), (&json!(2), m.worker.as_deref()));
    assert_eq!(pc.view().await["made"]["old"], false);
    assert_eq!(pc.made().secret, m.secret);
    assert!(!pc.home.join("pending-relay").exists());

    // Removing takes this Worker only, and the choice with it.
    set(json!({"script":{"name":"my-shop"}})).await;
    desktop(&pc.home, vec!["relay".into(), "later".into(), url]).await.unwrap();
    assert_eq!(pc.remove().await["ok"], true);
    let left = state().await;
    assert_eq!(left["scripts"].as_object().unwrap().keys().collect::<Vec<_>>(), ["my-shop"]);
    let v = pc.view().await;
    assert_eq!((&v["hosting"], &v["url"], &v["made"]), (&json!(false), &Value::Null, &Value::Null));
    assert!(!pc.home.join("pending-relay").exists());
    assert_eq!(why(&pc.remove().await), "gone");
    pc.end().await;
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/cloudflare-stub.mjs"]
async fn wrong_tokens_and_rights() {
    fresh().await;
    let pc = Pc::new().await;
    for (typed, want) in [
        ("hello".to_owned(), "token"),
        (format!("cfk_{}", "a1".repeat(24)), "key"),
        (format!("cfut_{}", "z9".repeat(24)), "token"),
    ] {
        let v = window(&pc.home, Task::Make(Token::new(typed))).await.unwrap();
        assert_eq!(why(&v), want);
    }
    assert_eq!(state().await["calls"], json!(["GET /user/tokens/verify"]), "only something shaped like a token is sent");
    for (mood, want) in [
        (json!({"rights":["workers"]}), "rights"),
        (json!({"rights":["account"]}), "rights"),
        (json!({"rights":["account","workers"],"unverified":true}), "email"),
    ] {
        set(mood).await;
        assert_eq!(why(&pc.make().await), want);
        assert_eq!(state().await["scripts"], json!({}));
        assert_eq!(pc.view().await["made"], Value::Null, "nothing was made, so there is nothing to update or remove");
    }
    // Too many rights: it works, uses none of them, and says so.
    set(json!({"unverified":false,"rights":["account","workers","tokens","kv"]})).await;
    assert_eq!(pc.make().await, json!({"ok":true,"wide":true}));
    pc.end().await;
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/cloudflare-stub.mjs"]
async fn nothing_that_is_not_ours_is_touched() {
    fresh().await;
    let pc = Pc::new().await;
    // The owner has a workers.dev name and a hand-made relay. Both stay.
    set(json!({"home":"sams-place","script":{"name":"kinlink-relay","tags":["kinlink-relay"]}})).await;
    // And, as if by chance, a Worker with the very name we were about to use.
    let mut plan = Made::new(&"0a".repeat(16));
    plan.name = "kinlink-relay-0badcafe".into();
    save(&pc.home, MADE, &plan).unwrap();
    set(json!({"script":{"name":plan.name,"tags":["mine"]}})).await;
    let before = state().await;
    assert_eq!(pc.make().await["ok"], true);
    let after = state().await;
    let m = pc.made();
    assert_ne!(m.name, plan.name);
    for name in ["kinlink-relay", plan.name.as_str()] {
        assert_eq!(before["scripts"][name], after["scripts"][name]);
    }
    assert_eq!(after["subdomain"], json!({"0a".repeat(16):"sams-place"}));

    // Ours was deleted there, and another Worker now has its name: with other tags, or with our tag but another ID.
    for script in [json!({"name":m.name,"tags":["mine"]}), json!({"name":m.name,"tags":["kinlink-relay",m.mark]})] {
        set(json!({"unlist":m.name})).await;
        set(json!({"script":script})).await;
        let before = state().await["scripts"].clone();
        assert_eq!(why(&pc.make().await), "foreign");
        assert_eq!(why(&pc.remove().await), "foreign");
        assert_eq!(state().await["scripts"], before);
        assert!(pc.view().await["made"].is_object());
    }
    // Starting over forgets what was made, and leaves the secret of a relay set up by hand.
    let kept = fs::read(pc.home.join(MADE)).unwrap();
    for (url, stays) in [("https://by-hand.example.org/".to_owned(), true), (m.url.clone().unwrap(), false)] {
        fs::write(pc.home.join(MADE), &kept).unwrap();
        save(&pc.home, FILE, &Hosted { url, secret: "s".repeat(40) }).unwrap();
        super::super::window(&pc.home, &["forget", "made"]).await.unwrap();
        assert_eq!((pc.home.join(MADE).exists(), pc.home.join(FILE).exists()), (false, stays));
    }
    fs::write(pc.home.join(MADE), &kept).unwrap();
    // A newer Kinlink has changed its storage.
    set(json!({"unlist":m.name})).await;
    set(json!({"script":{"name":m.name,"tags":[m.mark],"tag":m.worker,"migration_tag":"v2"}})).await;
    assert_eq!(why(&pc.make().await), "newer");
    // Simply gone: an update makes it again.
    set(json!({"unlist":m.name})).await;
    assert_eq!(pc.make().await["ok"], true);
    assert_eq!((pc.made().name, pc.made().secret), (m.name.clone(), m.secret));
    pc.end().await;
}
/// "If it stops, nothing of yours is lost." A relay set up by hand, its secret and the present choice stay at every stop.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/cloudflare-stub.mjs"]
async fn hardening_c_a_stop_leaves_everything_as_it_was() {
    fresh().await;
    let pc = Pc::new().await;
    let mine = "https://by-hand.example.org/";
    desktop(&pc.home, vec!["relay".into(), "later".into(), mine.into()]).await.unwrap();
    save(&pc.home, FILE, &Hosted { url: mine.into(), secret: "s".repeat(40) }).unwrap();
    let kept = || ["identity.key", "history.key", "config.json", "pending-relay", FILE].map(|f| fs::read(pc.home.join(f)).unwrap());
    let before = kept();
    for (on, how) in [
        ("GET /user/tokens/verify", "drop"), ("GET /accounts", "drop"), ("GET subdomain", "drop"), ("PUT subdomain", "drop-after"),
        ("GET scripts", "drop"), ("PUT scripts", "drop"), ("PUT scripts", "drop-after"), ("POST scripts", "drop"), ("POST scripts", "lie"),
    ] {
        set(json!({"fail":{"on":on,"how":how,"result":{"enabled":true},"times":1}})).await;
        assert_eq!(pc.make().await["ok"], false, "{on} {how}");
        assert!(kept() == before, "changed by a stop at {on} {how}");
    }
    // Another choice is open at once, and so is the way back to the relay set up by hand.
    desktop(&pc.home, vec!["relay".into(), "disabled".into()]).await.unwrap();
    desktop(&pc.home, vec!["relay".into(), "later".into(), mine.into()]).await.unwrap();
    assert_eq!(pc.view().await["url"], mine);
    pc.end().await;
}
/// C4. A list without our Worker is no proof that it is gone. Kinlink keeps what it knows until the owner has looked.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/cloudflare-stub.mjs"]
async fn hardening_c4_a_relay_that_is_not_listed_is_not_forgotten() {
    fresh().await;
    let pc = Pc::new().await;
    assert_eq!(pc.make().await["ok"], true);
    let m = pc.made();
    set(json!({"fail":{"on":"GET scripts","how":"lie","result":[],"times":1}})).await;
    assert_eq!(why(&pc.remove().await), "unlisted");
    assert!(state().await["scripts"][&m.name].is_object(), "it is still there");
    let v = pc.view().await;
    assert_eq!((&v["hosting"], &v["made"]["url"]), (&json!(true), &json!(m.url)));
    // A complete list later: removed as usual.
    assert_eq!(pc.remove().await["ok"], true);
    assert_eq!(state().await["scripts"], json!({}));
    // Really gone, and the owner says so: forgotten, and no longer in use.
    assert_eq!(pc.make().await["ok"], true);
    set(json!({"unlist":pc.made().name})).await;
    assert_eq!(why(&pc.remove().await), "unlisted");
    super::super::window(&pc.home, &["forget", "gone"]).await.unwrap();
    let v = pc.view().await;
    assert_eq!((&v["hosting"], &v["url"], &v["made"]), (&json!(false), &Value::Null, &Value::Null));
    assert!(!pc.home.join("pending-relay").exists());
    pc.end().await;
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/cloudflare-stub.mjs"]
async fn every_stop_can_be_tried_again() {
    fresh().await;
    let pc = Pc::new().await;
    // Offline, refused for a while, or stopped before and after each change. Always one Worker in the end.
    for (on, how, want) in [
        ("GET /user/tokens/verify", json!("drop"), "offline"),
        ("GET /accounts", json!(429), "rate"),
        ("GET subdomain", json!(503), "down"),
        ("PUT subdomain", json!("drop-after"), "offline"),
        ("PUT scripts", json!("drop"), "offline"),
        ("PUT scripts", json!("drop-after"), "offline"),
        ("POST scripts", json!("drop"), "offline"),
        ("PUT scripts", json!(429), "rate"),
        ("POST scripts", json!(503), "down"),
    ] {
        set(json!({"fail":{"on":on,"how":how,"times":1}})).await;
        assert_eq!(why(&pc.make().await), want, "{on} {how}");
        assert_eq!(pc.view().await["hosting"], false);
        assert_eq!(pc.view().await["job"], Value::Null);
    }
    // The program is closed in the middle: what is written down is enough to go on.
    let Pc { home, task } = pc;
    owned(&home).unwrap().lock().unwrap().stop.notify_one();
    task.await.unwrap().unwrap();
    let task = Pc::start(&home).await;
    let pc = Pc { home, task };
    let name = pc.made().name;
    assert_eq!(pc.view().await["made"]["waiting"], false, "Cloudflare's part is not finished, so the token is needed again");
    assert_eq!(pc.make().await["ok"], true);
    let there = state().await;
    assert_eq!(there["scripts"].as_object().unwrap().keys().collect::<Vec<_>>(), [&name]);
    assert_eq!(there["subdomain"].as_object().unwrap().len(), 1);

    // A token for another account cannot reach the relay that exists.
    set(json!({"fail":{"on":"GET /accounts","how":"lie","result":[{"id":"0c".repeat(16),"name":"Other"}],"times":1}})).await;
    assert_eq!(why(&pc.make().await), "account");
    pc.end().await;
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/cloudflare-stub.mjs"]
async fn a_slow_address_needs_no_second_token() {
    fresh().await;
    let pc = Pc::new().await;
    // Published at Cloudflare, but the address does not answer yet.
    set(json!({"fail":{"on":"POST scripts","how":"lie","result":{"enabled":true},"times":1}})).await;
    assert_eq!(why(&pc.make().await), "slow");
    let v = pc.view().await;
    assert_eq!((&v["made"]["waiting"], &v["hosting"]), (&json!(true), &json!(false)));
    let m = pc.made();
    let calls = state().await["calls"].as_array().unwrap().len();
    assert_eq!(why(&window(&pc.home, Task::Finish).await.unwrap()), "slow");
    set(json!({"script":{"name":m.name,"published":true}})).await;
    assert_eq!(window(&pc.home, Task::Finish).await.unwrap()["ok"], true);
    assert_eq!(state().await["calls"].as_array().unwrap().len(), calls, "Cloudflare was not asked again");
    assert_eq!(pc.view().await["hosting"], true);
    pc.end().await;
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/cloudflare-stub.mjs"]
async fn wrong_and_hostile_answers() {
    fresh().await;
    let pc = Pc::new().await;
    for (on, how, result, want) in [
        ("GET /user/tokens/verify", "html", json!(null), "odd-cloudflare"),
        ("GET /user/tokens/verify", "redirect", json!(null), "odd-cloudflare"),
        ("GET /user/tokens/verify", "lie", json!({"status":"disabled"}), "token"),
        ("GET /accounts", "lie", json!({"id":"x"}), "odd-cloudflare"),
        ("GET /accounts", "lie", json!([{"id":"../../user/tokens","name":"x"}]), "odd-cloudflare"),
        ("GET subdomain", "lie", json!({"subdomain":"evil.example/"}), "odd-cloudflare"),
        ("GET subdomain", "lie", json!({"subdomain":"a@evil"}), "odd-cloudflare"),
        ("PUT subdomain", "lie", json!({"subdomain":"someone-else"}), "odd-cloudflare"),
        ("GET scripts", "huge", json!(null), "odd-cloudflare"),
        ("GET scripts", "lie", json!("none"), "odd-cloudflare"),
        ("PUT scripts", "html", json!(null), "odd-cloudflare"),
    ] {
        set(json!({"fail":{"on":on,"how":how,"result":result,"times":1}})).await;
        assert_eq!(why(&pc.make().await), want, "{on} {how} {result}");
    }
    assert!(!state().await["calls"].to_string().contains("stolen"), "no redirect is followed");
    // Every name we try is taken, then the third one is free.
    fresh().await;
    forget(&pc.home).unwrap();
    set(json!({"takenNames":9})).await;
    assert_eq!(why(&pc.make().await), "name");
    set(json!({"takenNames":2})).await;
    assert_eq!(pc.make().await["ok"], true);
    pc.end().await;
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs relay-worker/cloudflare-stub.mjs"]
async fn several_accounts_and_one_job_at_a_time() {
    fresh().await;
    set(json!({"accounts":2})).await;
    let pc = Pc::new().await;
    let wait = || async {
        for _ in 0..200 {
            let v = pc.view().await["job"].clone();
            if v["step"] == "pick" {
                return v;
            }
            sleep(Duration::from_millis(25)).await;
        }
        panic!("no question");
    };
    let pick = |id: &'static str| {
        let home = pc.home.clone();
        async move { super::super::window(&home, &["pick", id]).await.unwrap() }
    };
    let (said, ()) = tokio::join!(pc.make(), async {
        let v = wait().await;
        assert_eq!(v["accounts"].as_array().unwrap().len(), 2);
        assert_eq!(why(&pc.make().await), "busy");
        assert!(super::super::window(&pc.home, &["forget"]).await.is_err());
        assert_eq!(pick("").await, true);
        assert_eq!(pick("").await, false, "one answer only");
    });
    assert_eq!(why(&said), "cancelled");
    let (said, ()) = tokio::join!(pc.make(), async {
        wait().await;
        pick("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b").await;
    });
    assert_eq!(said["ok"], true);
    assert_eq!(pc.made().account, "0b".repeat(16));
    assert!(state().await["subdomain"]["0b".repeat(16)].is_string());
    // The account is known from now on, so nothing is asked again.
    assert_eq!(pc.make().await["ok"], true);
    pc.end().await;
}
