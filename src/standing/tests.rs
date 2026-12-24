//! Two services on this PC, each with its own profile. What the owner of one of them is told, and what gets through.
use super::*;
use majlis::tests::paired;
use std::path::PathBuf;

async fn on(home: &Path, words: &[&str]) -> Result<Value> {
    majlis::window(home, &words.iter().map(|w| w.to_string()).collect::<Vec<_>>()).await
}
async fn ask(home: &Path, words: &[&str]) -> Result<Value> {
    desktop(home, words.iter().map(|w| w.to_string()).collect()).await
}
fn why(r: Result<Value>) -> &'static str {
    crate::reason::code(&r.expect_err("must be refused"))
}
fn folder() -> PathBuf {
    let root = std::env::temp_dir().join(format!("kinlink-standing-{}", hex::encode(&random()[..8])));
    std::fs::create_dir(&root).unwrap();
    root
}
fn trust(s: &Shared, level: &str) {
    s.lock().unwrap().local(&["trust".into(), "other".into(), level.into()]).unwrap();
}
async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..240 {
        if ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never happened: {what}");
}
async fn stop(home: &Path, task: tokio::task::JoinHandle<Result<()>>) {
    let s = majlis::lookup(home).unwrap();
    s.lock().unwrap().stop.notify_one();
    drop(s);
    task.await.unwrap().unwrap();
}
async fn start(home: &Path) -> tokio::task::JoinHandle<Result<()>> {
    let dir = home.to_owned();
    let task = tokio::spawn(async move { run(&dir, false, false).await });
    for _ in 0..200 {
        if ask(home, &["status"]).await.is_ok() {
            return task;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("service did not start");
}
const OFFER: [&str; 5] = ["offer", "other", "docs@1", "خطة الدليل", ""];

#[tokio::test(flavor = "multi_thread")]
async fn trust_on_one_side_is_named_and_can_be_asked_for() -> Result<()> {
    let root = folder();
    let (a, b, _, _, sa, sb, da, db) = paired(&root).await?;
    // They haven't trusted me.
    trust(&sb, "friend");
    assert_eq!(why(on(&a, &OFFER).await), "not_trusted_by_friend");
    assert!(on(&a, &["view"]).await?["session"].is_null(), "nothing is left open");
    let look = ask(&a, &["look", "other"]).await?;
    assert_eq!((&look["online"], &look["look"]["trusts"], &look["look"]["old"]), (&json!(true), &json!(false), &json!(false)));
    // I ask. Nothing changes until they say so.
    ask(&a, &["ask-trust", "other"]).await?;
    ask(&a, &["ask-trust", "other"]).await?;
    let seen = ask(&b, &["friends"]).await?;
    assert_eq!((&seen[0]["asked"], &seen[0]["trust"]), (&json!(true), &json!("friend")));
    // "Not now" is quiet for a day, and the friend can't tell.
    ask(&b, &["trust-later", "other"]).await?;
    ask(&a, &["ask-trust", "other"]).await?;
    assert_eq!(ask(&b, &["friends"]).await?[0]["asked"], false);
    trust(&sb, "trusted");
    assert_eq!(ask(&a, &["look", "other"]).await?["look"]["trusts"], true);
    // I haven't trusted them.
    trust(&sa, "friend");
    assert_eq!(why(on(&a, &OFFER).await), "not_trusted_by_me");
    trust(&sa, "trusted");
    assert_eq!(on(&a, &OFFER).await?, json!({"waiting":null}));
    let n = on(&b, &["view"]).await?["session"]["grant"]["nonce"].as_str().unwrap().to_owned();
    // Changing the shelf or trust used to drop an open invitation without a word.
    trust(&sb, "friend");
    assert_eq!(on(&b, &["view"]).await?["session"], Value::Null, "still ends when trust goes");
    trust(&sb, "trusted");
    on(&a, &["end", &n]).await?;
    on(&a, &OFFER).await?;
    sb.lock().unwrap().local(&["shelf", "add", "one", "listing", "friend", "A guide"].map(String::from))?;
    sa.lock().unwrap().local(&["shelf", "add", "one", "listing", "friend", "A guide"].map(String::from))?;
    let n = on(&b, &["view"]).await?["session"]["grant"]["nonce"].as_str().expect("kept").to_owned();
    on(&b, &["accept", &n]).await?;
    assert_eq!(on(&a, &["view"]).await?["session"]["active"], true);
    println!("PASS trust on one side: named on both sides, asked for, decided by them, invitations outlive a shelf change");
    da.abort();
    db.abort();
    Ok(())
}
#[tokio::test(flavor = "multi_thread")]
async fn an_invitation_waits_for_a_friend_who_is_away() -> Result<()> {
    let root = folder();
    let (a, b, aid, _, sa, sb, da, db) = paired(&root).await?;
    drop(sb);
    stop(&b, db).await;
    let sent = on(&a, &OFFER).await?;
    assert_eq!(sent["waiting"], "offline");
    let v = on(&a, &["view"]).await?["session"].clone();
    assert_eq!((&v["waiting"], &v["active"]), (&json!({"why":"offline","trying":true}), &json!(false)));
    assert_eq!(why(ask(&a, &["ping", "other"]).await), "offline");
    assert_eq!(ask(&a, &["friends"]).await?[0]["online"], false);
    let n = v["grant"]["nonce"].as_str().unwrap().to_owned();
    let db = start(&b).await;
    let sb = majlis::lookup(&b)?;
    until("the invitation arrives", || majlis::invited(&sb.lock().unwrap())).await;
    until("the owner sees that it arrived", || sa.lock().unwrap().joint_waiting().is_none()).await;
    on(&b, &["accept", &n]).await?;
    assert_eq!(on(&a, &["view"]).await?["session"]["active"], true);
    on(&a, &["end", &n]).await?;
    // Cancelled while they are away: here at once, there as soon as they are back.
    on(&a, &OFFER).await?;
    let n = on(&a, &["view"]).await?["session"]["grant"]["nonce"].as_str().unwrap().to_owned();
    let copy = sb.lock().unwrap().joint_copy();
    drop(sb);
    stop(&b, db).await;
    let t = Instant::now();
    on(&a, &["end", &n]).await?;
    assert!(t.elapsed() < Duration::from_secs(5), "the owner doesn't wait");
    assert!(on(&a, &["view"]).await?["session"].is_null());
    let db = start(&b).await;
    let sb = majlis::lookup(&b)?;
    // The word about the cancelling is on its way and finds nothing yet, because a restart forgets invitations.
    ask(&b, &["look", "other"]).await?;
    until("they are told", || sa.lock().unwrap().joint_endings() == 0).await;
    // Now as if their program had kept running, only out of reach.
    sb.lock().unwrap().joint_put(copy.clone());
    sa.lock().unwrap().joint_untold(copy);
    assert!(majlis::invited(&sb.lock().unwrap()), "left over from before");
    // Any sign of life brings the news along.
    ask(&b, &["look", "other"]).await?;
    until("the leftover goes", || !majlis::invited(&sb.lock().unwrap())).await;
    // One that never left needs no word, and nothing goes out later.
    drop(sb);
    stop(&b, db).await;
    on(&a, &OFFER).await?;
    let n = on(&a, &["view"]).await?["session"]["grant"]["nonce"].as_str().unwrap().to_owned();
    until("the first try is over", || !sa.lock().unwrap().joint_busy()).await;
    on(&a, &["end", &n]).await?;
    assert_eq!(sa.lock().unwrap().joint_endings(), 0);
    let _ = aid;
    println!("PASS an invitation waits, arrives, can be cancelled while they are away, and leaves nothing behind");
    da.abort();
    Ok(())
}
#[tokio::test(flavor = "multi_thread")]
async fn leftovers_and_crossing_invitations() -> Result<()> {
    let root = folder();
    let (a, b, aid, bid, sa, sb, da, db) = paired(&root).await?;
    on(&a, &OFFER).await?;
    let first = on(&b, &["view"]).await?["session"]["grant"]["nonce"].clone();
    // A's program ends without a word, or the word is lost. Their next invitation takes the place of the old one.
    sa.lock().unwrap().joint_drop();
    on(&a, &OFFER).await?;
    let second = on(&b, &["view"]).await?["session"]["grant"]["nonce"].clone();
    assert!(second.is_string() && second != first);
    // The same invitation twice is one, in case the answer to the first copy got lost.
    let copy = sa.lock().unwrap().joint_offer();
    majlis::receive(&mut sb.lock().unwrap(), &aid, &copy)?;
    // B has it open, so B can't start another, and says so to its owner.
    assert_eq!(why(on(&b, &OFFER).await), "session_open");
    on(&b, &["end", second.as_str().unwrap()]).await?;
    until("A hears that B declined", || sa.lock().unwrap().joint_empty()).await;
    assert!(majlis::receive(&mut sb.lock().unwrap(), &aid, &copy).is_err(), "a used invitation is never taken again");
    // Both at once: the smaller ID wins on both PCs.
    let (small, small_home, large, large_home) = if aid < bid { (&sa, &a, &sb, &b) } else { (&sb, &b, &sa, &a) };
    small.lock().unwrap().rates.clear();
    large.lock().unwrap().rates.clear();
    small.lock().unwrap().joint_open("other", "docs@1", "one")?;
    large.lock().unwrap().joint_open("other", "docs@1", "two")?;
    let theirs = large.lock().unwrap().joint_offer();
    let (small_id, large_id) = if aid < bid { (&aid, &bid) } else { (&bid, &aid) };
    let no = majlis::receive(&mut small.lock().unwrap(), large_id, &theirs).unwrap_err();
    assert_eq!(crate::reason::code(&no), "session_open");
    let mine = small.lock().unwrap().joint_offer();
    majlis::receive(&mut large.lock().unwrap(), small_id, &mine)?;
    assert_eq!(on(large_home, &["view"]).await?["session"]["grant"]["scope"], "one");
    let n = on(small_home, &["view"]).await?["session"]["grant"]["nonce"].as_str().unwrap().to_owned();
    on(large_home, &["accept", &n]).await?;
    assert_eq!(on(small_home, &["view"]).await?["session"]["active"], true);
    // A running majlis is never replaced.
    let live = large.lock().unwrap().joint_offer();
    assert!(majlis::receive(&mut small.lock().unwrap(), large_id, &live).is_err());
    assert_eq!(on(small_home, &["view"]).await?["session"]["active"], true);
    println!("PASS leftovers are replaced, copies are one, crossing invitations settle, a running majlis stays");
    da.abort();
    db.abort();
    Ok(())
}
#[tokio::test(flavor = "multi_thread")]
async fn every_other_reason() -> Result<()> {
    let root = folder();
    let (a, b, aid, bid, sa, sb, da, db) = paired(&root).await?;
    let hidden = ["offer", "other", "docs@1", "plan\u{202e}", ""];
    assert_eq!(why(on(&a, &hidden).await), "bad_text");
    // The steps of "Test connection".
    let v = ask(&a, &["test", "other"]).await?;
    assert_eq!((&v["why"], v["steps"].as_array().unwrap().iter().all(|s| s["ok"] == true)), (&Value::Null, true), "{v}");
    assert!(v["steps"][1]["ms"].is_u64(), "{v}");
    // Their pause and mine.
    ask(&b, &["social", "pause", "other"]).await?;
    assert_eq!(why(on(&a, &OFFER).await), "paused");
    assert_eq!(ask(&a, &["look", "other"]).await?["look"]["why"], "paused");
    assert_eq!(ask(&a, &["friends"]).await?[0]["look"]["why"], "paused");
    ask(&b, &["resume", &aid]).await?;
    ask(&a, &["social", "pause", "other"]).await?;
    assert_eq!(why(ask(&a, &["fetch", "other", "x"]).await), "paused");
    ask(&a, &["resume", &bid]).await?;
    // An item that isn't there is no reason of its own.
    assert_eq!(why(ask(&a, &["fetch", "other", "nothing"]).await), "unknown");
    // The same message on a second connection.
    let heard = sb.lock().unwrap().heard.len();
    assert!(heard > 0);
    // They unpair. They say nothing, and this PC works it out.
    ask(&b, &["revoke", "other"]).await?;
    assert_eq!(why(ask(&a, &["ping", "other"]).await), "unpaired");
    let v = ask(&a, &["test", "other"]).await?;
    assert_eq!((&v["why"], &v["steps"][0]), (&json!("unpaired"), &json!({"step":"friend","ok":false,"ms":null})));
    let _ = sa;
    println!("PASS hidden text, pause on either side, unpaired and unknown are told apart");
    da.abort();
    db.abort();
    Ok(())
}
