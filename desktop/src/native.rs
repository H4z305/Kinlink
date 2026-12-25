//! Windows-only helpers: the "Start with Windows" entry and a capture of this window alone.
// Style only: Rust 1.100 suggests as_chunks for every fixed-size chunk. The media and capture code stays as reviewed.
#![allow(clippy::chunks_exact_to_as_chunks)]
use anyhow::{Result, bail, ensure};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, RECT},
    Graphics::Gdi::*,
    Storage::Xps::PrintWindow,
    System::Registry::*,
    UI::WindowsAndMessaging::GetWindowRect,
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
/// Release builds use the real Run key. Debug builds never touch it: they need KINLINK_RUN_KEY
/// naming a throwaway key under Software\KinlinkTest\.
fn run_key() -> Result<Option<String>> {
    if !cfg!(debug_assertions) {
        return Ok(Some(RUN.into()));
    }
    match std::env::var("KINLINK_RUN_KEY") {
        Ok(k) => {
            ensure!(k.starts_with(r"Software\KinlinkTest\") && k.len() < 200, "test key only");
            Ok(Some(k))
        }
        Err(_) => Ok(None),
    }
}
/// The build number Windows shows in winver, for a feedback text the owner reads before sending. Digits only.
pub fn windows_build() -> String {
    let (key, name) = (wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), wide("CurrentBuildNumber"));
    let mut raw = [0u16; 16];
    let mut size = size_of_val(&raw) as u32;
    // SAFETY: size is the length of the buffer in bytes, and Windows ends the text with a zero.
    let rc = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), raw.as_mut_ptr().cast(), &mut size)
    };
    let text = String::from_utf16_lossy(&raw);
    if rc == 0 { text.chars().take_while(char::is_ascii_digit).collect() } else { String::new() }
}
/// Turns the Windows Run entry on or off. Writes the current exe plus --background; never a task.
pub fn set_autostart(on: bool) -> Result<()> {
    let Some(key) = run_key()? else {
        ensure!(!on, "start with Windows is disabled in debug builds");
        return Ok(());
    };
    let (sub, name) = (wide(&key), wide("Kinlink"));
    // SAFETY: plain registry calls on buffers that outlive them; the handle is closed.
    unsafe {
        let mut h: HKEY = null_mut();
        ensure!(
            RegCreateKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, null(), 0, KEY_SET_VALUE, null(), &mut h, null_mut()) == 0,
            "registry"
        );
        let rc = if on {
            let cmd = wide(&format!("\"{}\" --background", std::env::current_exe()?.display()));
            RegSetValueExW(h, name.as_ptr(), 0, REG_SZ, cmd.as_ptr().cast(), (cmd.len() * 2) as u32)
        } else {
            match RegDeleteValueW(h, name.as_ptr()) {
                ERROR_FILE_NOT_FOUND => 0,
                other => other,
            }
        };
        RegCloseKey(h);
        ensure!(rc == 0, "registry");
    }
    Ok(())
}

/// The standard Windows folder picker, owned by this window. Returns the folder the owner chose,
/// or null when they cancel. It reads nothing in the folder; starting a worker checks it again.
pub fn pick_folder(hwnd: isize) -> Result<serde_json::Value> {
    // A fresh thread, so the dialog gets its own single-threaded COM apartment.
    std::thread::spawn(move || {
        use windows::Win32::{Foundation::HWND, System::Com::*, UI::Shell::*};
        // SAFETY: COM is initialised and released on this thread only; the returned string is
        // copied before its buffer is freed exactly once.
        unsafe {
            let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let picked = (|| -> Result<serde_json::Value> {
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetOptions(
                    d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR,
                )?;
                if let Err(e) = d.Show(Some(HWND(hwnd as *mut core::ffi::c_void))) {
                    // HRESULT_FROM_WIN32(ERROR_CANCELLED): the owner closed the picker.
                    ensure!(e.code().0 as u32 == 0x8007_04C7, "folder picker");
                    return Ok(serde_json::Value::Null);
                }
                let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = name.to_string();
                CoTaskMemFree(Some(name.0 as *const core::ffi::c_void));
                Ok(serde_json::json!(path?))
            })();
            if init.is_ok() {
                CoUninitialize();
            }
            picked
        }
    })
    .join()
    .map_err(|_| anyhow::anyhow!("folder picker"))?
}

pub type Filter = (&'static str, &'static str);
pub const MEDIA: Filter = ("Pictures and PDFs", "*.png;*.jpg;*.jpeg;*.webp;*.pdf");
pub const PROGRAMS: Filter = ("Programs", "*.exe;*.cmd");
pub const CALENDAR: Filter = ("Calendar files", "*.ics");
/// The standard Windows file picker for one file. Returns the path, or null on cancel.
/// Nothing is read here; the daemon checks size and type itself.
pub fn pick_file(hwnd: isize, (name, spec): Filter) -> Result<serde_json::Value> {
    std::thread::spawn(move || {
        use windows::{Win32::{Foundation::HWND, System::Com::*, UI::Shell::{Common::COMDLG_FILTERSPEC, *}}, core::{HSTRING, PCWSTR, w}};
        let (name, spec) = (HSTRING::from(name), HSTRING::from(spec));
        // SAFETY: COM is initialised and released on this thread only; the returned string is
        // copied before its buffer is freed exactly once.
        unsafe {
            let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let picked = (|| -> Result<serde_json::Value> {
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_NOCHANGEDIR)?;
                d.SetFileTypes(&[
                    COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) },
                    COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
                ])?;
                if let Err(e) = d.Show(Some(HWND(hwnd as *mut core::ffi::c_void))) {
                    ensure!(e.code().0 as u32 == 0x8007_04C7, "file picker");
                    return Ok(serde_json::Value::Null);
                }
                let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = name.to_string();
                CoTaskMemFree(Some(name.0 as *const core::ffi::c_void));
                Ok(serde_json::json!(path?))
            })();
            if init.is_ok() {
                CoUninitialize();
            }
            picked
        }
    })
    .join()
    .map_err(|_| anyhow::anyhow!("file picker"))?
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn base64(d: &[u8]) -> String {
    d.chunks(3)
        .flat_map(|c| {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            (0..4).map(move |i| if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        })
        .collect()
}
fn png(rgb: &[u8], w: u32, h: u32) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::High);
    e.write_header()?.write_image_data(rgb)?;
    Ok(out)
}
/// Box-averages `src` (RGB, sw x sh) down to width `tw`.
fn shrink(src: &[u8], sw: u32, sh: u32, tw: u32) -> (Vec<u8>, u32) {
    let th = (sh * tw / sw).max(1);
    let mut out = Vec::with_capacity((tw * th * 3) as usize);
    for y in 0..th {
        let (y0, y1) = (y * sh / th, ((y + 1) * sh / th).max(y * sh / th + 1));
        for x in 0..tw {
            let (x0, x1) = (x * sw / tw, ((x + 1) * sw / tw).max(x * sw / tw + 1));
            let mut sum = [0u32; 3];
            for yy in y0..y1.min(sh) {
                for xx in x0..x1.min(sw) {
                    let i = ((yy * sw + xx) * 3) as usize;
                    (0..3).for_each(|c| sum[c] += src[i + c] as u32);
                }
            }
            let n = ((y1.min(sh) - y0) * (x1.min(sw) - x0)).max(1);
            out.extend(sum.iter().map(|s| (s / n) as u8));
        }
    }
    (out, th)
}
/// A picture of this window only (never the screen), as base64 PNG no larger than `max` characters.
/// Fails rather than returning a blank picture.
pub fn capture(hwnd: isize, max: usize) -> Result<serde_json::Value> {
    let hwnd = hwnd as *mut core::ffi::c_void;
    let (w, h, bgra) = unsafe {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        ensure!(GetWindowRect(hwnd, &mut r) != 0, "window");
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        ensure!((200..=4000).contains(&w) && (200..=4000).contains(&h), "window size");
        let wdc = GetWindowDC(hwnd);
        ensure!(!wdc.is_null(), "device context");
        let mem = CreateCompatibleDC(wdc);
        let bmp = CreateCompatibleBitmap(wdc, w, h);
        let old = SelectObject(mem, bmp);
        let printed = PrintWindow(hwnd, mem, 2);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let rows = GetDIBits(mem, bmp, 0, h as u32, buf.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(hwnd, wdc);
        ensure!(printed != 0 && rows == h, "capture failed");
        (w as u32, h as u32, buf)
    };
    let rgb: Vec<u8> = bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
    // Blank guard: a window with content has many different colours.
    let mut seen = std::collections::HashSet::new();
    rgb.chunks_exact(3).step_by(97).for_each(|p| {
        seen.insert([p[0], p[1], p[2]]);
    });
    ensure!(seen.len() > 6, "the window picture was blank");
    for tw in [720u32, 600, 480, 380, 300, 240] {
        let (small, th) = shrink(&rgb, w, h, tw.min(w));
        let bytes = png(&small, tw.min(w), th)?;
        let text = base64(&bytes);
        if text.len() <= max {
            return Ok(serde_json::json!({"shot":text,"bytes":bytes.len(),"width":tw.min(w),"height":th}));
        }
    }
    bail!("the window picture is too detailed to send")
}
