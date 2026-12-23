//! One window per profile, and a window that rests while nobody can see it.
//!
//! Resting pauses the page and hands its memory back to Windows. The daemon is a set of tasks in this same
//! process, not in the page, so connections, pings, Telegram, held notices and majlis leases carry on.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, TrySuspendCompletedHandler};
use windows::core::Interface;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0},
    System::Threading::*,
    UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
};

// ---- One window per profile ----

static CALL: AtomicIsize = AtomicIsize::new(0);
/// Takes this profile's window lock. False means another Kinlink already shows this profile; `forward` asks
/// it to come to the front. If that one is just closing, this one takes over instead of leaving no window.
pub(super) fn first(home: &Path, forward: bool) -> bool {
    let key = kinlink_core::ipc::window_key(home);
    let wide = |s: String| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (lock, call) = (wide(format!(r"Local\kinlink-{key}-window")), wide(format!(r"Local\kinlink-{key}-front")));
    // SAFETY: valid names and handles. Both handles stay open until the process ends, which releases the lock.
    unsafe {
        let lock = CreateMutexW(std::ptr::null(), 0, lock.as_ptr());
        let call = CreateEventW(std::ptr::null(), 0, 0, call.as_ptr());
        if lock.is_null() || call.is_null() {
            return true;
        }
        let mine = || matches!(WaitForSingleObject(lock, 0), WAIT_OBJECT_0 | WAIT_ABANDONED);
        if !mine() {
            if forward {
                // The person just started this process, so it may pass on the right to come to the front.
                AllowSetForegroundWindow(ASFW_ANY);
            }
            let mut heard = !forward;
            for _ in 0..40 {
                if heard {
                    return false;
                }
                SetEvent(call);
                std::thread::sleep(Duration::from_millis(60));
                if mine() {
                    ResetEvent(call);
                    CALL.store(call as isize, SeqCst);
                    return true;
                }
                // Still set means nobody took it.
                heard = WaitForSingleObject(call, 0) != WAIT_OBJECT_0;
            }
            return false;
        }
        CALL.store(call as isize, SeqCst);
    }
    true
}
/// Comes to the front when another start of this profile asks. At most 24 times a minute, like `--open`.
fn listen(app: AppHandle) {
    let call = CALL.load(SeqCst);
    if call == 0 {
        return;
    }
    std::thread::spawn(move || {
        // SAFETY: the handle stays open for the life of the process.
        while unsafe { WaitForSingleObject(call as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
            tray::front(&app);
            std::thread::sleep(Duration::from_millis(2500));
        }
    });
}

// ---- Resting ----

const TICK: Duration = Duration::from_millis(500);
/// Ticks out of sight before the page rests, and ticks it stays up to play a chime.
const REST_AFTER: u32 = 10;
const CHIME: u32 = 6;
static RESTING: AtomicBool = AtomicBool::new(false);
/// Requests from the page still being answered. The page never pauses under one.
static WORK: AtomicU32 = AtomicU32::new(0);
/// The page starts the daemon, so it may not pause before that has happened.
static STARTED: AtomicBool = AtomicBool::new(false);

pub(super) struct Work;
impl Work {
    pub fn begin() -> Self {
        WORK.fetch_add(1, SeqCst);
        Self
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        WORK.fetch_sub(1, SeqCst);
    }
}
pub(super) fn started() {
    STARTED.store(true, SeqCst);
}
pub(super) fn resting() -> bool {
    RESTING.load(SeqCst)
}
pub(super) fn seen(w: &WebviewWindow) -> bool {
    w.is_visible().unwrap_or(true) && !w.is_minimized().unwrap_or(false)
}
/// Runs on the main thread, in the order these are called, so the last of `rest` and `wake` wins.
fn page(w: &WebviewWindow, f: impl FnOnce(ICoreWebView2Controller) -> windows::core::Result<()> + Send + 'static) {
    let _ = w.with_webview(move |v| {
        let _ = f(v.controller());
    });
}
/// Brings the page back. Cheap when it isn't resting.
pub(super) fn wake(w: &WebviewWindow) {
    if resting() {
        page(w, |c| {
            RESTING.store(false, SeqCst);
            // SAFETY: called on the main thread with the live controller. Becoming visible resumes the page.
            unsafe {
                c.SetIsVisible(true)?;
                let _ = c.CoreWebView2()?.cast::<ICoreWebView2_3>()?.Resume();
            }
            Ok(())
        });
    }
}
/// Pauses the page, then hands its memory back once it has tidied up after itself.
async fn rest(w: &WebviewWindow) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let window = w.clone();
    page(w, move |c| {
        if seen(&window) || WORK.load(SeqCst) > 0 {
            return Ok(());
        }
        RESTING.store(true, SeqCst);
        // SAFETY: called on the main thread with the live controller and environment.
        unsafe {
            c.SetIsVisible(false)?;
            let core = c.CoreWebView2()?;
            let _ = tx.send(processes(&core).unwrap_or_default());
            core.cast::<ICoreWebView2_3>()?.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))))
        }
    });
    if let Ok(mut ids) = rx.await {
        tokio::time::sleep(Duration::from_millis(1000)).await;
        if resting() {
            ids.push(std::process::id());
            ids.into_iter().for_each(trim);
        }
    }
}
/// The browser processes of this window. Its data folder is its own, so they all belong to it.
unsafe fn processes(core: &ICoreWebView2) -> windows::core::Result<Vec<u32>> {
    let mut ids = vec![];
    // SAFETY: the caller is on the main thread; every out pointer is a live local.
    unsafe {
        let list = core.cast::<ICoreWebView2_2>()?.Environment()?.cast::<ICoreWebView2Environment8>()?.GetProcessInfos()?;
        let mut count = 0;
        list.Count(&mut count)?;
        for i in 0..count {
            let mut id = 0;
            list.GetValueAtIndex(i)?.ProcessId(&mut id)?;
            ids.push(id as u32);
        }
    }
    Ok(ids)
}
/// Gives a process's unused memory back to Windows. It keeps everything and reads it again when needed.
fn trim(id: u32) {
    // SAFETY: the handle is checked and closed; the two maximum values mean "as little as possible".
    unsafe {
        let h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if !h.is_null() {
            SetProcessWorkingSetSize(h, usize::MAX, usize::MAX);
            CloseHandle(h);
        }
    }
}
pub(super) fn start(app: AppHandle) {
    listen(app.clone());
    tauri::async_runtime::spawn(async move {
        let mut unseen = 0;
        loop {
            tokio::time::sleep(TICK).await;
            let Some(w) = app.get_webview_window("main") else { continue };
            if seen(&w) {
                wake(&w);
                unseen = 0;
            } else if resting() {
                // Chimes play in the page, so it wakes for one, still out of sight, and rests again.
                if kinlink_core::chime_waiting(&app.state::<Profile>().home) {
                    wake(&w);
                    unseen = REST_AFTER - CHIME;
                }
            } else if STARTED.load(SeqCst) {
                unseen += 1;
                if unseen >= REST_AFTER && WORK.load(SeqCst) == 0 {
                    rest(&w).await;
                }
            }
        }
    });
}
