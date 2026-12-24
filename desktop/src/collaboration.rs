use super::*;
use kinlink_core::sandbox::Session;
use std::{
    sync::{
        Arc, LazyLock, Mutex as Lock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
use windows::{
    Security::Credentials::UI::{
        UserConsentVerificationResult as Verification, UserConsentVerifier as Hello,
        UserConsentVerifierAvailability as Availability,
    },
    Win32::{
        Foundation::{HANDLE, HWND},
        System::{StationsAndDesktops::*, WinRT::IUserConsentVerifierInterop},
    },
};
static SESSION: LazyLock<Lock<Session>> = LazyLock::new(Default::default);
static CANCEL: Lock<Option<Arc<AtomicBool>>> = Lock::new(None);
// Display only: when the current presence lease runs out and why it last ended.
static UNTIL: Lock<Option<std::time::Instant>> = Lock::new(None);
static AWAY: Lock<&str> = Lock::new("");
fn away(why: &'static str) {
    if CANCEL.lock().unwrap().is_some() {
        *AWAY.lock().unwrap() = why;
    }
}
fn unlocked() -> bool {
    unsafe {
        let Ok(d) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) else {
            return false;
        };
        let mut name = [0u16; 64];
        let ok = GetUserObjectInformationW(
            HANDLE(d.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            128,
            None,
        )
        .is_ok();
        let _ = CloseDesktop(d);
        ok && String::from_utf16_lossy(&name)
            .trim_end_matches('\0')
            .eq_ignore_ascii_case("default")
    }
}
fn revoke() {
    if let Some(flag) = CANCEL.lock().unwrap().take() {
        flag.store(true, Ordering::SeqCst);
    }
}
use std::sync::atomic::AtomicU32;
static IDLE: AtomicU32 = AtomicU32::new(10);
#[cfg(feature = "ui-test")]
pub(super) static TEST_IDLE: AtomicBool = AtomicBool::new(false);
/// Stands in for Windows Hello, in the ui-test binary only.
#[cfg(feature = "ui-test")]
pub(super) fn test_present() {
    *CANCEL.lock().unwrap() = Some(Arc::new(AtomicBool::new(false)));
    *UNTIL.lock().unwrap() = Some(std::time::Instant::now() + Duration::from_secs(600));
    *AWAY.lock().unwrap() = "";
}
fn idle() -> bool {
    #[cfg(feature = "ui-test")]
    if TEST_IDLE.load(Ordering::SeqCst) {
        return true;
    }
    use windows::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        !GetLastInputInfo(&mut info).as_bool()
            || kinlink_core::sandbox::idle_expired(
                GetTickCount(),
                info.dwTime,
                IDLE.load(Ordering::Relaxed),
            )
    }
}
// Seconds since the last keyboard or mouse input, for the idle countdown in the window.
fn quiet() -> u32 {
    use windows::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut info).as_bool() {
            GetTickCount().wrapping_sub(info.dwTime) / 1000
        } else {
            u32::MAX
        }
    }
}
pub(super) fn presence() -> Value {
    let live = CANCEL
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|flag| !flag.load(Ordering::SeqCst));
    let left = UNTIL
        .lock()
        .unwrap()
        .map_or(0, |until| until.saturating_duration_since(std::time::Instant::now()).as_secs());
    let active = live && left > 0;
    let why = *AWAY.lock().unwrap();
    let reason = match (active, UNTIL.lock().unwrap().is_some()) {
        (true, _) | (false, false) => "",
        _ if !why.is_empty() => why,
        _ if left == 0 => "time",
        _ => "ended",
    };
    json!({"active":active,"left":if active {left} else {0},"idle":IDLE.load(Ordering::Relaxed),"quiet":quiet(),"away":reason})
}
/// Sleep, lock and idle can only end presence. Nothing here can start it: that needs `authenticate`.
fn watch(slept: bool, unlocked: bool, idle: bool) {
    let why = match (slept, unlocked, idle) {
        (true, _, _) => "gap",
        (_, false, _) => "locked",
        (_, _, true) => "idle",
        _ => return,
    };
    away(why);
    revoke();
}
pub fn monitor(home: &Path) {
    if let Some(minutes @ 1..=120) = load_json(home, "idle.json").as_u64() {
        IDLE.store(minutes as u32, Ordering::Relaxed);
    }

    thread::spawn(|| {
        let mut last = std::time::SystemTime::now();
        loop {
            thread::sleep(Duration::from_millis(300));
            if CANCEL.lock().unwrap().is_some() {
                let slept = last.elapsed().map_or(true, |d| d > Duration::from_secs(3));
                watch(slept, unlocked(), idle());
            }
            last = std::time::SystemTime::now();
            if let Ok(mut session) = SESSION.try_lock() {
                let _ = session.expire();
            }
        }
    });
}
fn authenticate(hwnd: isize, phrase: &str) -> Result<()> {
    match Hello::CheckAvailabilityAsync()?.join()? {
        Availability::Available => {
            let api: IUserConsentVerifierInterop = windows::core::factory::<Hello, _>()?;
            let op: windows_future::IAsyncOperation<Verification> = unsafe {
                api.RequestVerificationForWindowAsync(
                    HWND(hwnd as _),
                    &"Kinlink sandbox presence".into(),
                )?
            };
            ensure!(
                op.join()? == Verification::Verified,
                "authentication failed"
            );
        }
        Availability::DeviceNotPresent | Availability::NotConfiguredForUser => {
            ensure!(phrase == "I'm at my PC")
        }
        _ => bail!("Windows Hello unavailable or busy"),
    }
    ensure!(unlocked());
    Ok(())
}
pub fn request(hwnd: isize, home: &Path, args: Vec<String>) -> Result<Value> {
    let a = args.iter().map(String::as_str).collect::<Vec<_>>();
    if matches!(a.as_slice(), ["sandbox", "destroy"]) {
        away("ended");
        revoke();
    }
    if !unlocked() {
        away("locked");
        revoke();
    } else if idle() {
        away("idle");
        revoke();
    }
    // Read-only, and answered without waiting for a running guest command.
    if matches!(a.as_slice(), ["sandbox", "presence"]) {
        return Ok(presence());
    }
    let mut s = SESSION.lock().map_err(|_| anyhow::anyhow!("closed"))?;
    s.expire()?;
    match &a[1..] {
        ["idle"] => Ok(json!(IDLE.load(Ordering::Relaxed))),
        ["idle", raw] => {
            let minutes = raw.parse::<u32>()?;
            ensure!((1..=120).contains(&minutes));
            save_json(home, "idle.json", &json!(minutes))?;
            IDLE.store(minutes, Ordering::Relaxed);
            Ok(json!(true))
        }
        // The step as it was approved, once. It fills a draft on a board, where the owner picks the agent and approves again.
        ["joint", nonce, "orca", token] => {
            s.bind_majlis(kinlink_core::majlis::permit(home, nonce)?)?;
            kinlink_core::board::from_spec(home, &s.take_orca_spec(token)?.0)
        }
        ["joint", nonce, op, value] => {
            let count = s.bind_majlis(kinlink_core::majlis::permit(home, nonce)?)?;
            match *op {
                "review" => s.review_spec(value),
                "github" => s.joint_github(home,nonce,value),
                "approve" => {
                    let archive=kinlink_core::majlis::project_archive(home,nonce)?;
                    let result=s.approve_spec(value)?;
                    if let Some((id,keep))=archive{s.archive_step(home,&id,keep)?;}
                    Ok(result)
                }
                "resume" => {
                    let (id,_)=kinlink_core::majlis::project_archive(home,nonce)?.ok_or(anyhow::anyhow!("project"))?;
                    s.resume_project(home,&id)?;
                    Ok(json!(true))
                },
                "count" => Ok(json!(count)),
                "rollback" => {
                    s.rollback(value.parse()?)?;
                    Ok(json!(true))
                }
                _ => bail!("unknown operation"),
            }
        }
        ["start", minutes, phrase] => {
            authenticate(hwnd, phrase)?;
            let minutes = minutes.parse()?;
            *CANCEL.lock().unwrap() = Some(s.authenticate(minutes)?);
            *UNTIL.lock().unwrap() = Some(
                std::time::Instant::now() + Duration::from_secs(60 * u64::from(minutes)),
            );
            *AWAY.lock().unwrap() = "";
            Ok(json!(true))
        }
        ["pull", raw] => s.pull(raw),
        ["approve", id] => {
            s.approve_pull(id)?;
            Ok(json!(true))
        }
        ["run", cmd] => Ok(json!(s.command(cmd)?)),
        ["effect"] => s.preview_effect(),
        ["allow" | "deny", id] => {
            s.decide_effect(id, a[1] == "allow")?;
            Ok(json!(true))
        }
        ["copy", src] => s.boundary("copy-out", src, Path::new(&workspace_root(home)?)),
        ["export", id] => {
            s.approve_copy(id, Path::new(&workspace_root(home)?))?;
            Ok(json!(true))
        }
        ["destroy"] | ["keep"] => Ok(json!(s.finish(a[1] == "keep")?)),
        _ => bail!("unsupported boundary"),
    }
}
#[test]
fn idle_lock_and_sleep_only_end_presence() {
    let active = || presence()["active"] == true;
    // Present input, unlocked, awake: still not enough to start.
    watch(false, true, false);
    assert!(!active() && CANCEL.lock().unwrap().is_none());
    for (slept, unlocked, idle, why) in [(true, true, false, "gap"), (false, false, false, "locked"), (false, true, true, "idle")] {
        let flag = Arc::new(AtomicBool::new(false));
        *CANCEL.lock().unwrap() = Some(flag.clone());
        *UNTIL.lock().unwrap() = Some(std::time::Instant::now() + Duration::from_secs(600));
        *AWAY.lock().unwrap() = "";
        watch(false, true, false);
        assert!(active(), "a present owner stays present");
        watch(slept, unlocked, idle);
        assert!(!active() && flag.load(Ordering::SeqCst) && presence()["away"] == why);
        // Coming back does not resume it.
        watch(false, true, false);
        assert!(!active() && CANCEL.lock().unwrap().is_none());
    }
    println!("PASS presence: idle, lock and sleep each end it; activity, unlock and wake never start it");
}
pub fn shutdown() {
    revoke();
    if let Ok(mut s) = SESSION.lock() {
        let _ = s.finish(false);
    }
}
