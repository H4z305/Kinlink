use super::*;
#[test]
fn choices_meet_only_when_equal() {
    let own = |u: &str| Via::Own(u.into());
    let lan = Via::Lan(vec![Ipv4Addr::new(10, 0, 0, 2)]);
    assert!(Via::Public.meets(&Via::Public) && lan.meets(&Via::Lan(vec![])));
    assert!(own("https://relay.example.org").meets(&own("https://relay.example.org/")));
    for (a, b) in [
        (own("https://relay.example.org/"), own("https://other.example.org/")),
        (Via::Public, own("https://relay.example.org/")),
        (Via::Public, lan.clone()),
        (lan.clone(), own("https://relay.example.org/")),
    ] {
        assert!(!a.meets(&b) && !b.meets(&a));
    }
}
#[test]
fn an_invite_cannot_name_a_public_address() {
    assert!(Via::Lan(vec![Ipv4Addr::new(10, 0, 0, 2)]).validate().is_ok());
    assert!(Via::Lan(vec![Ipv4Addr::new(203, 0, 113, 9)]).validate().is_err());
    assert!(Via::Lan(vec![Ipv4Addr::new(10, 0, 0, 2); 5]).validate().is_err());
    for bad in ["http://relay.example.org/", "https://u:p@relay.example.org/", "https://relay.example.org/?q", "file:///c:/x"] {
        assert!(Via::Own(bad.into()).validate().is_err(), "{bad}");
    }
    assert!(!local_ip(&"2001:db8::1".parse().unwrap()));
}

#[test]
fn a_relay_inside_a_private_network_is_pointed_out() {
    for url in ["https://127.0.0.1/", "https://10.0.0.2/", "http://10.0.0.2:3340/", "https://[::1]/", "https://[fd00::1]/", "https://[::ffff:10.0.0.2]/",
        "https://localhost/", "https://router/", "https://nas.local/", "https://x.home.arpa./", "https://2130706433/"] {
        assert!(inside(url), "{url}");
    }
    for url in ["https://relay.example.org/", "https://kinlink-relay.example.workers.dev/", "https://203.0.113.9/"] {
        assert!(!inside(url), "{url}");
    }
}
struct Pc {
    home: PathBuf,
    task: tokio::task::JoinHandle<Result<()>>,
}
impl Pc {
    async fn on(relay: &str) -> Self {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let home = std::env::temp_dir().join(format!("kinlink-reach-{}", hex::encode(&random()[..8])));
        init(&home).unwrap();
        let mut cfg = storage::defaults();
        cfg.relay = relay.into();
        std::fs::write(home.join("config.json"), serde_json::to_vec(&cfg).unwrap()).unwrap();
        let task = Self::start(&home).await;
        Self { home, task }
    }
    async fn start(home: &Path) -> tokio::task::JoinHandle<Result<()>> {
        let dir = home.to_owned();
        let task = tokio::spawn(async move { run(&dir, true, false).await });
        // A busy PC may take its time. A service that ends says why.
        for _ in 0..400 {
            if desktop(home, vec!["status".into()]).await.is_ok() {
                return task;
            }
            if task.is_finished() {
                panic!("service ended: {:?}", task.await);
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("service did not start");
    }
    async fn ask(&self, words: &[&str]) -> Result<Value> {
        desktop(&self.home, words.iter().map(|w| w.to_string()).collect()).await
    }
    fn state(&self) -> Shared {
        owners().lock().unwrap()[&self.home].upgrade().unwrap()
    }
    async fn end(self) {
        self.state().lock().unwrap().stop.notify_one();
        self.task.await.unwrap().unwrap();
        std::fs::remove_dir_all(self.home).unwrap();
    }
}
fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_else(|| panic!("{key} in {v}")).to_owned()
}
async fn pair_up(a: &Pc, b: &Pc) {
    let invite = text(&a.ask(&["invite"]).await.unwrap(), "invite");
    let reply = b.ask(&["redeem", &invite]).await.unwrap();
    let receipt = a.ask(&["redeem", &text(&reply, "response")]).await.unwrap();
    let shown = b.ask(&["reveal", &text(&receipt, "receipt")]).await.unwrap();
    b.ask(&["accept", &text(&shown, "sas"), "a"]).await.unwrap();
    a.ask(&["accept", &text(&receipt, "sas"), "b"]).await.unwrap();
}
/// SAFETY: every test here sets the same values, before anything reads them.
fn stand_ins() {
    unsafe {
        std::env::set_var("KINLINK_TEST_LAN_IP", "127.0.0.1");
        std::env::set_var("KINLINK_TEST_PUBLIC_RELAYS", "http://127.0.0.1:9/");
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn same_network_connects_directly_and_follows_a_new_address() {
    stand_ins();
    let (a, b) = (Pc::on("lan").await, Pc::on("lan").await);
    let invite = text(&a.ask(&["invite"]).await.unwrap(), "invite");
    let seen = b.ask(&["via", &invite]).await.unwrap();
    assert_eq!((&seen["match"], &seen["theirs"]["kind"]), (&json!(true), &json!("lan")));
    pair_up(&a, &b).await;
    let pong = a.ask(&["ping", "b"]).await.unwrap();
    assert_eq!(pong, json!({"kind":"pong","relay":false}));
    // B's address and port change. A cannot know until B calls, and then A follows.
    let Pc { home, task } = b;
    owners().lock().unwrap()[&home].upgrade().unwrap().lock().unwrap().stop.notify_one();
    task.await.unwrap().unwrap();
    let mut cfg: Value = serde_json::from_slice(&std::fs::read(home.join("config.json")).unwrap()).unwrap();
    let old = cfg["port"].clone();
    cfg["port"] = json!(0);
    std::fs::write(home.join("config.json"), cfg.to_string()).unwrap();
    let task = Pc::start(&home).await;
    let b = Pc { home, task };
    b.ask(&["ping", "a"]).await.unwrap();
    let peers = a.ask(&["peers"]).await.unwrap();
    let port = &peers.as_object().unwrap().values().next().unwrap()["port"];
    assert_eq!(port, &b.ask(&["status"]).await.unwrap()["port"]);
    assert_ne!(port, &old);
    a.ask(&["ping", "b"]).await.unwrap();
    a.end().await;
    b.end().await;
}
#[tokio::test(flavor = "multi_thread")]
async fn different_choices_say_so_before_and_after_pairing() {
    stand_ins();
    let (a, b, c) = (Pc::on("lan").await, Pc::on("n0").await, Pc::on("disabled").await);
    let invite = text(&a.ask(&["invite"]).await.unwrap(), "invite");
    let seen = b.ask(&["via", &format!("kinlink://invite/{invite}")]).await.unwrap();
    assert_eq!(seen, json!({"mine":{"kind":"public","url":null,"local":false},"theirs":{"kind":"lan","url":null,"local":false},"match":false}));
    // Reading a code uses nothing up, and a PC without a choice is told too.
    assert_eq!(c.ask(&["via", &invite]).await.unwrap()["match"], false);
    let none = text(&c.ask(&["invite"]).await.unwrap(), "invite");
    assert_eq!(b.ask(&["via", &none]).await.unwrap()["match"], Value::Null);
    assert!(!String::from_utf8(hex::decode(&none).unwrap()).unwrap().contains("via"), "0.6.1 can read it");
    c.ask(&["relay", "later", "https://relay.example.org/"]).await.unwrap();
    assert!(c.ask(&["relay", "later", "http://relay.example.org/"]).await.is_err());
    let own = text(&c.ask(&["invite"]).await.unwrap(), "invite");
    assert_eq!(b.ask(&["via", &own]).await.unwrap()["theirs"], json!({"kind":"own","url":"https://relay.example.org/","local":false}));
    // They pair regardless. A ping then names the cause instead of running into a timeout.
    pair_up(&a, &b).await;
    let friends = a.ask(&["friends"]).await.unwrap();
    assert_eq!((&friends[0]["reach"], &friends[0]["via"]), (&json!(false), &json!("public")));
    for (pc, name) in [(&a, "b"), (&b, "a")] {
        let started = std::time::Instant::now();
        let why = pc.ask(&["ping", name]).await.unwrap_err().to_string();
        assert!(why.contains("connect in different ways"), "{why}");
        assert!(started.elapsed().as_secs() < 10);
    }
    // Once B switches, B's first call mends both records.
    b.ask(&["relay", "lan"]).await.unwrap();
    assert!(a.ask(&["ping", "b"]).await.is_err(), "A has no address for B yet");
    let id = a.ask(&["status"]).await.unwrap()["id"].as_str().unwrap().to_owned();
    assert_eq!(b.ask(&["friends"]).await.unwrap()[0]["reach"], true, "A said same network in the invite");
    b.ask(&["ping", &id]).await.unwrap();
    a.ask(&["ping", "b"]).await.unwrap();
    assert_eq!(a.ask(&["friends"]).await.unwrap()[0]["reach"], true);
    for pc in [a, b, c] {
        pc.end().await;
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn profiles_and_codes_from_0_6_1_still_work() {
    let old = r#"{"settings":{"status":"available","back":"","notify":true,"digest":false,"rate":3,"quiet_start":"","quiet_end":"","cap":10,"tray":true,"hide":true},"port":0,"relay":"self_hosted(https://relay.example.org/)","retention_seconds":7776000,"invite_seconds":600}"#;
    assert!(serde_json::from_str::<Config>(old).is_ok());
    let peer: Peer = serde_json::from_str(r#"{"alias":"sam","trust":"friend","epoch":"e","revoked":false,"port":0,"commit":"c"}"#).unwrap();
    assert!(peer.via.is_none() && !peer.practice);
    let kept = serde_json::to_value(&peer).unwrap();
    assert!(kept.get("via").is_none() && kept.get("practice").is_none(), "0.6.1 can read it back");
}
/// A stranger, an old response and a second guest get silence. The holder of the invite gets the same answer twice at most.
#[tokio::test(flavor = "multi_thread")]
async fn knock_answers_only_the_holder_of_an_open_invite() {
    stand_ins();
    let (a, b, c) = (Pc::on("lan").await, Pc::on("lan").await, Pc::on("lan").await);
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let (b_id, c_id) = (id(b.ask(&["status"]).await.unwrap()), id(c.ask(&["status"]).await.unwrap()));
    let invite = text(&a.ask(&["invite"]).await.unwrap(), "invite");
    let response = text(&b.ask(&["redeem", &invite]).await.unwrap(), "response");
    let knocked = |who: &str, what: &str| a.state().lock().unwrap().knocked(who, what);
    let stage = async || a.ask(&["pairing"]).await.unwrap()["stage"].clone();
    // Someone else's connection with B's words, an invite in place of a response, and nonsense use nothing up.
    for (who, what) in [(&c_id, response.as_str()), (&b_id, invite.as_str()), (&b_id, "7b22"), (&b_id, "")] {
        assert!(knocked(who, what).is_err());
    }
    let mut other: Value = serde_json::from_slice(&hex::decode(&response).unwrap()).unwrap();
    other["Redeem"]["epoch"] = json!("ab".repeat(32));
    assert!(knocked(&b_id, &hex::encode(other.to_string())).is_err());
    assert_eq!(stage().await, "invited", "the invite is still good");
    assert!(!a.ask(&["log"]).await.unwrap().to_string().contains("ALERT"), "a stranger can't write alarms");
    // The answer got lost on its way: B asks again and hears the same.
    let first = knocked(&b_id, &response).unwrap();
    assert_eq!((knocked(&b_id, &response).unwrap(), stage().await), (first, json!("compare")));
    let shown = b.ask(&["knock"]).await.unwrap();
    assert_eq!(shown["sas"], a.ask(&["pairing"]).await.unwrap()["sas"]);
    c.ask(&["redeem", &invite]).await.unwrap();
    assert!(c.ask(&["knock"]).await.is_err(), "used up");
    // Nobody is a friend before the owner accepts.
    assert_eq!(a.ask(&["friends"]).await.unwrap(), json!([]));
    a.ask(&["reject"]).await.unwrap();
    assert!(knocked(&b_id, &response).is_err());
    for pc in [a, b, c] {
        pc.end().await;
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn switch_codes_count_only_from_a_friend_and_for_a_while() {
    stand_ins();
    let (a, b) = (Pc::on("lan").await, Pc::on("lan").await);
    pair_up(&a, &b).await;
    let sign = |at: u64, via: Value| {
        let s = a.state();
        let s = s.lock().unwrap();
        let body = json!({"via":via,"port":0,"at":at}).to_string();
        let sig = s.sign.sign(&[&b"kinlink/1 switch\0"[..], body.as_bytes()].concat()).to_bytes();
        use base64::Engine;
        format!("kinlink-switch:{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([&sig[..], body.as_bytes()].concat()))
    };
    let own = json!({"own":"https://relay.example.org/"});
    for good in [sign(now(), json!("public")), sign(now() - 29 * 86400, own.clone())] {
        assert_eq!(b.ask(&["switch", "read", &good]).await.unwrap()["alias"], "a");
    }
    for (bad, why) in [
        (sign(now() - 31 * 86400, own), "too old"),
        (sign(now() + 3 * 86400, json!("public")), "from the future"),
        (sign(now(), json!({"own":"https://sam:x@relay.example.org/"})), "a password in it"),
        (sign(now(), json!({"lan":["203.0.113.9"]})), "a public address"),
        (sign(now(), json!("public")).replace("switch:", "switch:A"), "changed"),
    ] {
        assert_eq!(b.ask(&["switch", "use", &bad]).await.unwrap_err().to_string(), "bad_code", "{why}");
    }
    assert_eq!(b.ask(&["status"]).await.unwrap()["relay"], "lan", "nothing changed");
    let code = sign(now(), json!("public"));
    b.ask(&["revoke", "a"]).await.unwrap();
    assert!(b.ask(&["switch", "read", &code]).await.is_err(), "no friend any more");
    a.end().await;
    b.end().await;
}
