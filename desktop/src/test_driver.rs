//! Only in the ui-test binary, which is never shipped. While the window rests nothing can ask the page how
//! things are, so the resting test talks to the process itself: one JSON request per file, one answer back.
use super::*;

/// Requests the page has made. A paused page makes none.
pub(super) static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

async fn answer(args: &[String]) -> Result<Value> {
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    Ok(match words.as_slice() {
        ["state"] => json!({"resting":window::resting(),"calls":CALLS.load(std::sync::atomic::Ordering::SeqCst),"presence":collaboration::presence()}),
        ["presence"] => {
            collaboration::test_present();
            json!(true)
        }
        ["idle", on] => {
            collaboration::TEST_IDLE.store(*on == "1", std::sync::atomic::Ordering::SeqCst);
            json!(true)
        }
        // A second daemon in this process plays the friend in a majlis, which only an owner's window can accept.
        ["run", home] => {
            let home = PathBuf::from(home);
            tokio::spawn(async move { kinlink_core::run(&home, false, false).await });
            json!(true)
        }
        ["majlis", home, ..] => kinlink_core::majlis::window(Path::new(home), &args[2..]).await?,
        _ => bail!("unknown"),
    })
}
pub(super) fn start() {
    let Some(dir) = std::env::var_os("KINLINK_TEST_DRIVER").map(PathBuf::from) else { return };
    tauri::async_runtime::spawn(async move {
        let mut n = 0u32;
        loop {
            let ask = dir.join(format!("{n}.ask"));
            while !ask.is_file() {
                tokio::time::sleep(Duration::from_millis(40)).await;
            }
            let args: Vec<String> = fs::read(&ask).ok().and_then(|b| kinlink_core::outside::json(&b).ok()).unwrap_or_default();
            let v = answer(&args).await.map_or_else(|e| json!({"Err":e.to_string()}), |v| json!({"Ok":v}));
            let part = dir.join(format!("{n}.part"));
            let _ = fs::write(&part, v.to_string()).and_then(|()| fs::rename(part, dir.join(format!("{n}.answer"))));
            n += 1;
        }
    });
}
