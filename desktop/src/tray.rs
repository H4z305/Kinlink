use super::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use tauri::{AppHandle, image::Image, menu::MenuBuilder, tray::TrayIconBuilder};
#[derive(Default)]
pub(super) struct Flags {
    arabic: AtomicBool,
    visible: AtomicBool,
    hide: AtomicBool,
    accent: AtomicBool,
}
impl Flags {
    pub fn hide(&self) -> bool {
        self.visible.load(Relaxed) && self.hide.load(Relaxed)
    }
    pub fn state(&self, ar: bool) -> Value {
        self.arabic.store(ar, Relaxed);
        json!({"enabled":self.visible.load(Relaxed),"close":self.hide(),"accent":self.accent.load(Relaxed)})
    }
}
fn icon(active: bool) -> Image<'static> {
    let mut pixels = vec![];
    for y in 0..32i32 {
        for x in 0..32i32 {
            let dx = x - 16;
            let dy = y - 16;
            let color = if dx * dx + dy * dy > 225 {
                [0, 0, 0, 0]
            } else if (8..12).contains(&x) && (7..25).contains(&y)
                || (12..24).contains(&x) && (x - 12 - dy.abs()).abs() <= 2
            {
                [255, 255, 255, 255]
            } else if active {
                [0, 162, 123, 255]
            } else {
                [92, 105, 112, 255]
            };
            pixels.extend(color);
        }
    }
    Image::new_owned(pixels, 32, 32)
}
fn menu(app: &AppHandle, ar: bool) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let mut m = MenuBuilder::new(app);
    for (id, en, arabic) in [
        ("available", "Available", "متاح"),
        ("busy", "Busy", "مشغول"),
        ("away", "Away", "غائب"),
        ("30", "Back in 30 min", "أعود بعد 30 دقيقة"),
        ("60", "Back in 1 hour", "أعود بعد ساعة"),
        ("tonight", "Back tonight · 21:00", "أعود الليلة · 21:00"),
        ("tomorrow", "Back tomorrow · 09:00", "أعود غدًا · 09:00"),
        ("inbox", "Open inbox", "فتح الطلبات"),
        ("open", "Open Kinlink", "فتح Kinlink"),
        ("quit", "Quit", "إنهاء"),
    ] {
        if matches!(id, "inbox" | "quit") {
            m = m.separator();
        }
        if id == "tonight" && chrono::Local::now().format("%H").to_string().as_str() >= "21" {
            continue;
        }
        m = m.text(id, if ar { arabic } else { en });
    }
    m.build()
}
pub(super) fn front(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    let w = app.get_webview_window("main")?;
    window::wake(&w);
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
    Some(w)
}
fn choose(app: &AppHandle, id: &str) {
    match id {
        "quit" => app.exit(0),
        "inbox" | "open" => {
            if let Some(w) = front(app)
                && id == "inbox"
            {
                let _ = w.eval("show(3)");
            }
        }
        _ => {
            let home = app.state::<Profile>().home.clone();
            let id = id.to_string();
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let args = if matches!(id.as_str(), "available" | "busy" | "away") {
                    vec!["availability", id.as_str()]
                } else {
                    vec!["availability", "away", id.as_str()]
                };
                if call(&home, &args).await.is_ok()
                    && let Some(w) = app.get_webview_window("main")
                {
                    // An open Settings page must show the new status, or saving it later would undo the choice.
                    window::wake(&w);
                    let _ = w.eval("if(page===6) show(6)");
                }
            });
        }
    }
}
pub(super) fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let profile = app.state::<Profile>();
        let f = &profile.tray;
        let mut tray = None;
        let mut last = None;
        loop {
            tokio::time::sleep(Duration::from_millis(650)).await;
            let Ok(data) = call(&profile.home, &["settings"]).await else {
                continue;
            };
            let prefs = &data["prefs"];
            let enabled = prefs["tray"] == true;
            f.hide.store(prefs["hide"] == true, Relaxed);
            if !enabled && tray.is_none() {
                continue;
            }
            let ar = f.arabic.load(Relaxed);
            let accent = if enabled {
                let Ok(phone) = call(&profile.home, &["telegram", "status"]).await else {
                    continue;
                };
                let Ok(drafts) = call(&profile.home, &["preview"]).await else {
                    continue;
                };
                phone["pending"].as_array().is_some_and(|v| !v.is_empty())
                    || drafts.as_array().is_some_and(|v| !v.is_empty())
            } else {
                false
            };
            let key = (
                ar,
                enabled,
                accent,
                chrono::Local::now().format("%H").to_string(),
            );
            if last.as_ref() == Some(&key) {
                continue;
            }
            let Ok(menu) = menu(&app, ar) else { continue };
            if tray.is_none() {
                let Ok(created) = TrayIconBuilder::new()
                    .tooltip("Kinlink")
                    .icon(icon(accent))
                    .menu(&menu)
                    .show_menu_on_left_click(true)
                    .on_menu_event(|app, event| choose(app, event.id.as_ref()))
                    .build(&app)
                else {
                    continue;
                };
                tray = Some(created);
            }
            let t = tray.as_ref().unwrap();
            if t.set_menu(Some(menu)).is_err()
                || t.set_icon(Some(icon(accent))).is_err()
                || t.set_visible(enabled).is_err()
            {
                continue;
            }
            if !enabled && let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
            }
            f.visible.store(enabled, Relaxed);
            f.accent.store(accent, Relaxed);
            last = Some(key);
        }
    });
}
