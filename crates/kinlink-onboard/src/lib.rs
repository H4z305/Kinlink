use anyhow::{Result, anyhow, bail, ensure};
use kinlink_notifier::outside;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
mod health;
/// Folders that no search opens.
pub fn excluded(name: &str) -> bool { local::excluded(name) }
mod local;
mod plan;
pub use plan::portable;
pub fn clean_text(text: &str, max: usize) -> Result<String> { plan::clean_text(text,max) }
pub fn looks_secret(text: &str) -> bool { health::looks_secret(text) }
pub use local::check as check_path;

/// Every character that shows nothing or changes how others are shown: Unicode's default-ignorable ones, direction
/// marks, line and paragraph separators, and blanks that are not spaces. The pages use the same list, in
/// `desktop/ui/kit.js`, and a test compares the two.
pub const HIDDEN: &[(u32, u32)] = &[
    (0x00, 0x09), (0x0b, 0x1f), (0x7f, 0x9f), (0xad, 0xad), (0x34f, 0x34f), (0x61c, 0x61c), (0x115f, 0x1160), (0x17b4, 0x17b5),
    (0x180b, 0x180f), (0x200b, 0x200f), (0x2028, 0x202e), (0x2060, 0x206f), (0x2800, 0x2800), (0x3164, 0x3164), (0xfe00, 0xfe0f),
    (0xfeff, 0xfeff), (0xffa0, 0xffa0), (0xfff0, 0xfffb), (0x1bca0, 0x1bca3), (0x1d173, 0x1d17a), (0xe0000, 0xe0fff),
];
pub fn hidden(c: char) -> bool {
    HIDDEN.iter().any(|&(a, b)| (a..=b).contains(&(c as u32)))
}

fn questions() -> Result<Value> {
    outside::text(include_str!("../data/questions.json"))
}
fn input(p: &str) -> Result<Value> {
    let mut raw = String::new();
    if p == "-" {
        std::io::stdin().take(1048577).read_to_string(&mut raw)?;
    } else {
        fs::File::open(p)?.take(1048577).read_to_string(&mut raw)?;
    }
    ensure!(raw.len() <= 1048576, "input too large");
    outside::text(raw.trim_start_matches('\u{feff}'))
}
pub fn run(args: &[String]) -> Result<Value> {
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    match words.as_slice() {
        ["questions"] => questions(),
        ["scan", "--path", p, "--confirm"] => local::scan(Path::new(p), false),
        ["scan", "--path", p, "--path-tools", "--confirm"] => local::scan(Path::new(p), true),
        ["plan", "--answers", p] => plan::preview(input(p)?),
        ["preview", "--plan", p] => plan::verify(input(p)?),
        ["apply", "--plan", p, "--confirm"] => plan::apply(input(p)?),
        ["rollback", "--plan", p, "--confirm"] => plan::undo(input(p)?),
        ["health", "--path", p] => health::run(Path::new(p), false),
        ["health", "--path", p, "--fix", "--confirm"] => health::run(Path::new(p), true),
        _ => bail!("invalid onboard command or missing --confirm"),
    }
}
fn create(path: &Path, content: &str) -> Result<()> {
    local::check(path)?;
    let mut file = fs::File::create_new(path)?;
    if let Err(error) = file
        .write_all(content.as_bytes())
        .and_then(|()| file.sync_all())
    {
        drop(file);
        // Preserve unexpected replacements, including concurrent owner edits.
        if local::check(path).is_ok()
            && fs::read(path).is_ok_and(|bytes| content.as_bytes().starts_with(&bytes))
        {
            let _ = fs::remove_file(path);
        }
        return Err(error.into());
    }
    Ok(())
}
fn hash(s: &str) -> String {
    blake3::hash(s.as_bytes()).to_hex().to_string()
}
