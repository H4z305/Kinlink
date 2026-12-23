use super::*;
use std::path::Component;

pub fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.is_symlink()
    }
}
fn hidden(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 2 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = m;
        false
    }
}
pub fn excluded(s: &str) -> bool {
    let n = s.to_lowercase();
    n.starts_with('.')
        || matches!(
            n.as_str(),
            "documents"
                | "my documents"
                | "pictures"
                | "desktop"
                | "downloads"
                | "videos"
                | "music"
                | "photos"
                | "appdata"
                | "library"
                | "mail"
                | "history"
                | "cache"
                | "node_modules"
                | "target"
                | "vendor"
                | "credentials"
                | "keys"
                | "private"
                | "notes"
                | "secrets"
                | "user data"
                | "profiles"
                | "brave"
                | "opera"
                | "edge"
                | "icloud drive"
                | "google drive"
                | "dropbox"
                | "mozilla"
                | "chrome"
                | "firefox"
                | "chromium"
                | "aws"
                | "ssh"
        )
        || [
            "onedrive",
            "vault",
            "keychain",
            "password",
            "credential",
            "browser",
        ]
        .iter()
        .any(|w| n.contains(w))
}
pub fn check(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute() && path.parent().is_some(),
        "choose an absolute local folder"
    );
    let raw = path.to_str().ok_or(anyhow!("invalid path"))?;
    ensure!(
        !raw.starts_with(['\\'])
            && !raw.starts_with("//")
            && !raw.split(['\\', '/']).any(|s| s == "." || s == ".."),
        "ambiguous path"
    );
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        let bytes = raw.as_bytes();
        ensure!(
            bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && !raw[2..].contains(':'),
            "local drive required"
        );
        let drive = [bytes[0] as u16, 58, 92, 0];
        // A NUL-terminated drive root, never a UNC or verbatim path.
        ensure!(
            unsafe { GetDriveTypeW(drive.as_ptr()) } == 3,
            "fixed local drive required"
        );
    }
    for key in ["USERPROFILE", "HOME"] {
        if let Some(home) = std::env::var_os(key) {
            ensure!(
                !raw.trim_end_matches(['\\', '/'])
                    .replace('\\', "/")
                    .eq_ignore_ascii_case(&home.to_string_lossy().replace('\\', "/")),
                "home-wide access refused"
            );
        }
    }
    let mut p = PathBuf::new();
    for c in path.components() {
        p.push(c);
        if let Component::Normal(name) = c {
            let n = name.to_str().ok_or(anyhow!("invalid name"))?;
            ensure!(
                !n.ends_with([' ', '.']) && !n.contains('~'),
                "ambiguous component"
            );
            match fs::symlink_metadata(&p) {
                Ok(m) => ensure!(!linked(&m), "redirected path refused"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}
fn scan_root(root: &Path) -> Result<()> {
    // Refuse private ancestors before accessing metadata. A temporary fixture may live in AppData/Local/Temp.
    let temp = std::env::temp_dir();
    let relative = root.strip_prefix(&temp).unwrap_or(root);
    ensure!(
        !relative.as_os_str().is_empty()
            && !relative
                .components()
                .any(|c| matches!(c,Component::Normal(n) if excluded(&n.to_string_lossy()))),
        "excluded root"
    );
    check(root)?;
    ensure!(
        root.is_dir() && !hidden(&fs::symlink_metadata(root)?),
        "visible directory required"
    );
    Ok(())
}
const TOOLS: [&str; 5] = ["claude", "codex", "orca", "gemini", "copilot"];
pub fn scan(root: &Path, path_tools: bool) -> Result<Value> {
    scan_root(root)?;
    let mut found = vec![];
    let mut remaining = 500usize;
    let mut dirs = vec![(root.to_owned(), 0)];
    while let Some((dir, depth)) = dirs.pop() {
        if remaining == 0 {
            break;
        }
        if check(&dir).is_err() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.take(remaining) {
            remaining -= 1;
            let Ok(e) = entry else { break };
            let Ok(n) = e.file_name().into_string() else {
                continue;
            };
            if excluded(&n) || n.ends_with([' ', '.']) || n.contains('~') {
                continue;
            }
            let Ok(m) = fs::symlink_metadata(e.path()) else {
                break;
            };
            if linked(&m) || hidden(&m) {
                continue;
            }
            let reason = if m.is_dir() && depth == 0 {
                dirs.push((e.path(), 1));
                "project candidate"
            } else if m.is_file()
                && matches!(
                    n.as_str(),
                    "Cargo.toml" | "package.json" | "AGENTS.md" | "CLAUDE.md" | "pyproject.toml"
                )
            {
                "project marker"
            } else {
                continue;
            };
            found.push(
                json!({"path":e.path().strip_prefix(root)?,"reason":reason,"selected":false}),
            );
        }
    }
    if path_tools {
        for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).take(100) {
            if remaining == 0 {
                break;
            }
            if scan_root(&dir).is_err() {
                continue;
            }
            for tool in TOOLS {
                for suffix in ["", ".exe", ".cmd", ".bat", ".ps1"] {
                    if remaining == 0 {
                        break;
                    }
                    remaining -= 1;
                    let file = dir.join(format!("{tool}{suffix}"));
                    if fs::symlink_metadata(&file)
                        .is_ok_and(|m| m.is_file() && !linked(&m) && !hidden(&m))
                    {
                        found.push(json!({"path":file,"tool":tool,"subscription":"unknown","reason":"PATH name only","selected":false}));
                        break;
                    }
                }
            }
        }
    }
    Ok(json!({"schemaVersion":1,"findings":found,"limitReached":remaining==0}))
}
