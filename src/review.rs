use super::*;
use shelf::{Item, Kind};
use std::{fs, io::Write};

#[derive(Default)]
pub struct Reviews {
    pub(super) card: Option<(String, u64, Value)>,
    pub(super) template: Option<bundle::Review>,
    skill: Option<(String, String)>,
}
pub(super) fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = fs::File::create_new(path)?;
    file.write_all(data)?;
    file.sync_all()?;
    Ok(())
}
pub(super) use kinlink_onboard::hidden;
#[cfg(test)]
pub(super) use kinlink_onboard::HIDDEN;
/// Hidden, and without a use in ordinary writing. Emoji and Persian need joiners and U+FE0F, so those may stay in text
/// that people send each other.
pub(super) fn smuggled(c: char) -> bool {
    hidden(c) && !matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe0f}')
}
fn code(c: char) -> String {
    format!("[U+{:04X}]", c as u32)
}
/// Text of a friend with every smuggled character as its code.
pub(super) fn coded(s: &str) -> String {
    s.chars().map(|c| if smuggled(c) { code(c) } else { c.into() }).collect()
}
/// The same for every text in an answer.
pub(super) fn code_all(v: &mut Value) {
    match v {
        Value::String(s) if s.contains(smuggled) => *s = coded(s),
        Value::Array(a) => a.iter_mut().for_each(code_all),
        Value::Object(o) => o.values_mut().for_each(code_all),
        _ => {}
    }
}
fn scan(s: &str) -> String {
    let mut out = String::new();
    for line in s.split_inclusive('\n') {
        let lower = line.to_lowercase();
        let mut flags = vec![];
        if lower.split(|c: char| !c.is_alphanumeric()).any(|w| {
            matches!(
                w,
                "run"
                    | "exec"
                    | "tool"
                    | "tools"
                    | "shell"
                    | "bash"
                    | "sh"
                    | "cmd"
                    | "powershell"
                    | "pwsh"
                    | "curl"
                    | "wget"
                    | "sudo"
                    | "invoke"
                    | "execute"
                    | "python"
                    | "node"
                    | "mcp"
            )
        }) || lower.contains("$(")
            || lower.contains("#!")
        {
            flags.push("shell/tool")
        }
        if lower.contains("://") || lower.contains("www.") || lower.contains("data:") {
            flags.push("URL")
        }
        if line
            .split(|c: char| !(c.is_ascii_alphanumeric() || "+/=_-".contains(c)))
            .any(|x| x.len() >= 24)
        {
            flags.push("encoded")
        }
        if line.chars().any(hidden) {
            flags.push("hidden/bidi")
        }
        if !flags.is_empty() {
            out.push_str(&format!("[{}] ", flags.join(", ")))
        }
        for c in line.chars() {
            if hidden(c) {
                out.push_str(&code(c))
            } else {
                out.push(c)
            }
        }
    }
    out
}
fn public(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 192
        && s.chars()
            .all(|c| c.is_alphanumeric() || " ,.-_+()".contains(c))
        && s.chars().filter(|c| c.is_numeric()).count() < 7
        && !s.split_whitespace().any(|w| {
            w.split_once('.')
                .is_some_and(|(l, r)| !l.is_empty() && r.starts_with(char::is_alphabetic))
        })
}
impl State {
    pub fn card(&mut self, a: &[String]) -> Result<Value> {
        if a.len() == 3 && a[0] == "export" {
            let (token, epoch, mut data) = self
                .reviews
                .card
                .take()
                .ok_or(anyhow!("preview required"))?;
            ensure!(
                token == a[1] && epoch == self.shelf.epoch,
                "preview required"
            );
            let dest = Path::new(&a[2]);
            ensure!(
                dest.is_absolute() && dest.is_dir(),
                "choose an existing folder"
            );
            ensure!(
                !dest.join("card.json").try_exists()? && !dest.join("card.html").try_exists()?,
                "choose a fresh folder"
            );
            let invite = self.invite()?;
            let link = format!("kinlink://invite/{}", invite["invite"].as_str().unwrap());
            data["invite"] = json!(link);
            let html = format!(
                r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Kinlink Card</title><style>body{{font:18px system-ui;max-width:38rem;margin:8vh auto;padding:2rem;color:#143941;background:#eff8f6}}a{{color:#146658}}small{{display:block;overflow-wrap:anywhere}}</style><main><b>KINLINK</b><h1>{}</h1><p>AI tools &middot; {}</p><p>Open to help with {}</p><p>Time zone &middot; {}</p><h2>Public shelf</h2><ul>{}</ul><a href="{link}">Pair with me</a><small>Copy into kl redeem<br>{link}</small></main></html>"#,
                data["display"].as_str().unwrap(),
                data["ais"].as_str().unwrap(),
                data["help"].as_str().unwrap(),
                data["timezone"].as_str().unwrap(),
                data["shelf"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|i| format!("<li>{}</li>", i.as_str().unwrap()))
                    .collect::<String>()
            );
            self.store.record("card export", epoch)?;
            write_new(&dest.join("card.json"), &serde_json::to_vec_pretty(&data)?)?;
            write_new(&dest.join("card.html"), html.as_bytes())?;
            return Ok(json!({"exported":true}));
        }
        ensure!(
            a.len() == 4 && a.iter().all(|s| public(s)),
            "provide public display, AIs, help topics and timezone"
        );
        let shelf: Vec<_> = self
            .shelf
            .visible(Trust::Stranger)
            .map(|i| &i.description)
            .filter(|d| public(d))
            .take(6)
            .collect();
        let data = json!({"display":a[0],"ais":a[1],"help":a[2],"timezone":a[3],"shelf":shelf});
        let token = hex::encode(random());
        self.reviews.card = Some((token.clone(), self.shelf.epoch, data.clone()));
        Ok(
            json!({"preview":data,"confirm":token,"notice":"Check for personal information. Export adds a fresh single-use invite."}),
        )
    }
    pub fn adopt(&mut self, peer: &str, item: &Item, args: &[String]) -> Result<Value> {
        ensure!(item.kind == Kind::Skill, "skill required");
        let pin = json!({"peer":peer,"item":item.id,"version":item.version,"digest":item.digest});
        let binding = blake3::hash(&serde_json::to_vec(&(&pin, item))?)
            .to_hex()
            .to_string();
        // The practice friend's skill is only ever read, and goes when the practice friend goes.
        let practice = self.peers.get(peer).is_some_and(|p| p.practice);
        ensure!(!practice || args.is_empty(), "practice skill");
        if args.is_empty() {
            let base = if practice { self.home.join(practice::FOLDER) } else { self.home.clone() };
            let folder = base.join("quarantine");
            fs::create_dir_all(&folder)?;
            let token = hex::encode(random());
            let snapshot = folder.join(format!("{token}.sealed"));
            write_new(
                &snapshot,
                &self
                    .store
                    .seal("quarantine", &json!({"pin":pin,"text":item.body}))?,
            )?;
            self.store.record("quarantined", &pin)?;
            self.reviews.skill = Some((token.clone(), binding));
            return Ok(
                json!({"warning":"this text will direct an agent that can run commands","pin":pin,"review":scan(&item.body),"confirm":token}),
            );
        }
        let approved = self.reviews.skill.take();
        ensure!(
            approved == Some((args[1].clone(), binding)),
            "review required for this version"
        );
        let dest = Path::new(&args[2]);
        ensure!(
            dest.is_absolute() && dest.is_dir(),
            "choose an existing folder"
        );
        ensure!(
            !dest.join("SKILL.md").try_exists()?,
            "choose a fresh folder"
        );
        self.store.record("install approved", &pin)?;
        write_new(
            &dest.join("kinlink-pin.json"),
            &serde_json::to_vec_pretty(&pin)?,
        )?;
        write_new(&dest.join("SKILL.md"), item.body.as_bytes())?;
        Ok(json!({"installed":pin}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_filter() {
        for s in [
            "a@invalid.test",
            "C:\\fixture",
            "/tmp/fixture",
            "<script>",
            "555 555 5555",
            "name\u{202e}",
        ] {
            assert!(!public(s))
        }
    }
    #[test]
    fn review_controls() {
        assert_eq!(scan("a\u{202e}b\n"), "[hidden/bidi] a[U+202E]b\n");
    }
}
