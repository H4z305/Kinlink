use super::*;
use regex::Regex;
use std::{collections::BTreeSet, fs};

fn excluded(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if name.starts_with('.')
        || [
            "secret",
            "token",
            "password",
            "credential",
            "private",
            "id_rsa",
            "id_ed25519",
            "key",
            "auth",
            "vault",
            ".env",
            "cookie",
            "passwd",
            "passphrase",
            ".pem",
            "id_ecdsa",
            "id_dsa",
            ".pfx",
            "mnemonic",
            "recovery-code",
        ]
        .iter()
        .any(|s| name.contains(s))
    {
        return true;
    }
    let Ok(m) = path.symlink_metadata() else {
        return true;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x406 != 0 {
            return true;
        }
    }
    m.is_symlink()
}
fn scan(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let p = entry?.path();
        if excluded(&p) {
            continue;
        }
        if p.is_dir() {
            scan(&p, files)?
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"))
            && p.is_file()
            && p.metadata()?.len() <= 24576
        {
            files.push(p)
        }
    }
    Ok(())
}
fn metadata(text: &str) -> (&str, &str) {
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .peekable();
    let mut name = None;
    let mut desc = None;
    if lines.peek() == Some(&"---") {
        lines.next();
        for line in lines.by_ref().take_while(|l| *l != "---") {
            if let Some(v) = line.strip_prefix("name:") {
                name = Some(v)
            }
            if let Some(v) = line.strip_prefix("description:") {
                desc = Some(v)
            }
        }
    }
    if name.is_none() && lines.peek().is_some_and(|l| l.starts_with('#')) {
        name = lines.next().map(|l| l.trim_start_matches('#'))
    }
    let title = name.unwrap_or("Markdown skill").trim();
    (title, desc.or_else(|| lines.next()).unwrap_or(title).trim())
}
pub async fn run(home: &Path, args: &[String]) -> Result<Value> {
    ensure!(
        matches!(args.len(), 2 | 4)
            && args[0] == "--from"
            && (args.len() == 2 || args[2] == "--accept"),
        "expected --from DIR [--accept id,id]"
    );
    let dir = Path::new(&args[1]);
    ensure!(dir.is_dir() && !excluded(dir), "invalid folder");
    let mut files = vec![];
    scan(dir, &mut files)?;
    files.sort();
    let patterns = [
        ("email", r"(?i)[\w.+-]+@[\w.-]+"),
        ("path", r"(?i)(?:[a-z]:[\\/]|\\\\|~/|/)[^\r\n]*"),
        (
            "token",
            r"(?i)(?:(?:authorization:\s*bearer|api[_ -]?key|secret|password|token|bearer|authorization|key)\s*[:=]?\s*\S+|(?:sk-|gh[pousr]_|github_pat_|AKIA|xox[baprs]-|eyJ)\S+|[a-z0-9_-]{28,})",
        ),
        (
            "username",
            r"(?i)(?:@[\w.-]+|(?:user(?:name)?|owner|login)\s*[:=]\s*\S+|[\w.-]+\\[\w.-]+)",
        ),
        (
            "host",
            r"(?i)(?:\b(?:host(?:name)?|server|machine)\s*[:=]\s*\S+|(?:[\w-]+\.)+[\w-]+|localhost|(?:[a-f0-9]{0,4}:){2,}[a-f0-9:]+)",
        ),
        ("phone", r"\+?\d[\d ().-]{5,}\d"),
    ];
    let mut rules = patterns
        .iter()
        .map(|(k, r)| (*k, Regex::new(r).unwrap()))
        .collect::<Vec<_>>();
    for (label, var) in [("username", "USERNAME"), ("host", "COMPUTERNAME")] {
        if let Ok(user) = std::env::var(var)
            && !user.is_empty()
        {
            rules.push((
                label,
                Regex::new(&format!(r"(?i)\b{}\b", regex::escape(&user)))?,
            ))
        }
    }
    let mut suggestions = std::collections::BTreeMap::new();
    for file in files {
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        let (name, desc) = metadata(&text);
        let mut scrubbed = BTreeSet::new();
        let mut clean = |v: &str| {
            let mut out = v
                .replace(|c| !matches!(c, '\t' | '\r' | '\n') && review::hidden(c), "")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            for (label, re) in &rules {
                if re.is_match(v) || re.is_match(&out) {
                    scrubbed.insert(*label);
                    out = re.replace_all(&out, "[removed]").into_owned()
                }
            }
            out
        };
        let name = clean(name);
        let description = clean(desc);
        let mut listing = format!("{name} - {description}");
        listing.truncate(listing.floor_char_boundary(192));
        let id = format!("skill-{}", &blake3::hash(listing.as_bytes()).to_hex()[..24]);
        suggestions.insert(
            id.clone(),
            json!({
            "id":id,"name":name,"description":description,
            "listing":listing,"level":"friend","scrubbed":scrubbed
            }),
        );
    }
    let mut published = vec![];
    if let Some(ids) = args.get(3) {
        let selected = ids.split(',').map(str::trim).collect::<BTreeSet<_>>();
        ensure!(
            selected.iter().all(|id| suggestions.contains_key(*id)),
            "unknown or changed suggestion"
        );
        for id in selected {
            let item = ipc::call(
                home,
                vec![
                    "shelf".into(),
                    "add".into(),
                    id.into(),
                    "listing".into(),
                    "friend".into(),
                    suggestions[id]["listing"].as_str().unwrap().into(),
                ],
            )
            .await?;
            ipc::call(
                home,
                vec![
                    "shelf".into(),
                    "publish".into(),
                    id.into(),
                    item["preview"]["version"].to_string(),
                ],
            )
            .await?;
            published.push(id);
        }
    }
    Ok(json!({"suggestions":suggestions.into_values().collect::<Vec<_>>(),"published":published}))
}
