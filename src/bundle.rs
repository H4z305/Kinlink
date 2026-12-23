//! Portable builder recipes. Never extract paths from an imported archive.
//! The host wizard receives only validated answers. Foreign files can enter
//! the desktop sandbox review individually and have no host install route.
use super::*;
use kinlink_onboard as builder;
use std::{collections::BTreeMap, fs, io::Read, sync::OnceLock};

const MAX: usize = 24 * 1024;
const MAX_FILES: usize = 128;
const FILE_MAX: usize = 16 * 1024;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    version: u32,
    answers: Value,
    #[serde(default)]
    files: BTreeMap<String, String>,
    digest: String,
}

pub(super) struct Review {
    token: String,
    answers: Value,
    allowed: BTreeMap<String, String>,
    pending: BTreeMap<String, (String, String)>,
    peer: Option<(String, String)>,
    expires: u64,
}

fn suspect(s: &str) -> bool {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    builder::looks_secret(s) || RE.get_or_init(||regex::Regex::new(
        r#"(?i)(-----BEGIN [^-\r\n]*PRIVATE KEY|bearer\s+\S{6,}|(?:token|api[_ -]?key|password|secret|private[_ -]?key|authorization|credential|access[_ -]?key)["']?\s*[:=]\s*["']?[^\s"',}]{3,}|[0-9]{6,}:[a-z0-9_-]{25,}|eyJ[a-z0-9_-]{12,}\.[a-z0-9_-]+\.|(?:gh[pousr]_|github_pat_|sk-|xox[baprs]-|AIza)[a-z0-9_-]{8,})"#).unwrap()).is_match(s)
}
fn invisible(c: char) -> bool {
    !matches!(c, '\n' | '\r' | '\t') && review::hidden(c)
}
pub(super) fn label(s: &str) -> Result<String> {
    ensure!(!s.chars().any(invisible) && !suspect(s), "unsafe label");
    builder::clean_text(s, 48)
}
fn show(s: &str) -> String {
    s.chars()
        .map(|c| {
            if invisible(c) {
                format!("[U+{:04X}]", c as u32)
            } else {
                c.to_string()
            }
        })
        .collect()
}
fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 240
        && path.split('/').all(|part| {
            let stem = part.split('.').next().unwrap_or("").to_ascii_lowercase();
            !part.is_empty()
                && !part.ends_with(['.', ' '])
                && !part.starts_with(' ')
                && !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
                && !(stem.len() == 4
                    && stem.ends_with(|c: char| c.is_ascii_digit())
                    && (stem.starts_with("com") || stem.starts_with("lpt")))
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._- @+".contains(&b))
        })
}
fn flags(path: &str, text: &str) -> Vec<&'static str> {
    let p = path.to_ascii_lowercase();
    let s = text.to_ascii_lowercase();
    let mut flags = vec![];
    if !safe_path(path) {
        flags.push("path")
    }
    if path.chars().chain(text.chars()).any(invisible) {
        flags.push("unicode")
    }
    if p.contains("hook") || s.contains("\"hooks\"") {
        flags.push("hook")
    }
    if p.contains("mcp") || s.contains("mcpservers") || s.contains("mcp_servers") {
        flags.push("mcp")
    }
    if p.contains("settings")
        || [
            "permissions",
            "allowall",
            "bypasspermissions",
            "dangerously",
            "\"allow\"",
            "approval_policy",
            "sandbox_mode",
        ]
        .iter()
        .any(|w| s.contains(w))
    {
        flags.push("permissions")
    }
    if p.ends_with("makefile")
        || p.ends_with("package.json")
        || p.contains("workflows/")
        || p.ends_with(".envrc")
        || matches!(
            p.rsplit('.').next(),
            Some(
                "sh" | "bash"
                    | "cmd"
                    | "ps1"
                    | "bat"
                    | "exe"
                    | "vbs"
                    | "py"
                    | "js"
                    | "ts"
                    | "cjs"
                    | "mjs"
                    | "rb"
                    | "pl"
                    | "com"
                    | "scr"
            )
        )
        || s.trim_start().starts_with("#!")
        || [
            "\"scripts\"",
            "powershell ",
            "cmd.exe",
            "<script",
            "curl ",
            "bash ",
        ]
        .iter()
        .any(|w| s.contains(w))
    {
        flags.push("script")
    }
    if matches!(
        p.rsplit('/').next(),
        Some("agents.md" | "claude.md" | "gemini.md" | "skill.md")
    ) {
        flags.push("instructions")
    }
    flags
}

fn profile(path: &Path) -> Result<Value> {
    builder::check_path(path)?;
    ensure!(path.is_file(), "missing workspace profile");
    let mut data = String::new();
    fs::File::open(path)?
        .take(1048577)
        .read_to_string(&mut data)?;
    ensure!(data.len() <= 1048576, "profile too large");
    let v: Value = outside::text(data.trim_start_matches('\u{feff}'))?;
    ensure!(
        !suspect(&v.to_string()),
        "possible secret in workspace settings"
    );
    Ok(v)
}
fn digest(answers: &Value, files: &BTreeMap<String, String>) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(&(1, answers, files))?)
        .to_hex()
        .to_string())
}

pub(super) fn encode(home: &Path) -> Result<String> {
    let state = profile(&home.join("workspace.json"))?;
    ensure!(
        state["mode"] == "create" && state["rolledBack"] != true,
        "generated workspace required"
    );
    let mut a = state["plan"]["answers"].clone();
    let root = Path::new(state["root"].as_str().ok_or(anyhow!("missing workspace"))?);
    ensure!(a["root"] == state["root"], "workspace changed");
    let actual = profile(&root.join(".kinlink/profile.json"))?;
    ensure!(actual["answers"] == a, "workspace settings changed");
    a.as_object_mut()
        .ok_or(anyhow!("missing answers"))?
        .remove("root");
    let view = builder::portable(a)?;
    let answers = &view["answers"];
    let files = BTreeMap::new();
    let raw = json!({"version":1,"answers":answers,"files":files,"digest":digest(answers,&files)?})
        .to_string();
    inspect(&raw)?;
    Ok(raw)
}

pub(super) fn inspect(raw: &str) -> Result<Value> {
    ensure!(raw.len() <= MAX, "24 KiB limit");
    let r: Recipe = outside::text(raw)?;
    ensure!(
        r.version == 1 && r.files.len() <= MAX_FILES,
        "unsupported format or too many files"
    );
    let hash = digest(&r.answers, &r.files)?;
    let valid = hash == r.digest;
    let answers = r.answers.to_string();
    ensure!(
        !suspect(&answers) && !answers.chars().any(invisible),
        "unsafe settings"
    );
    for key in ["aiText", "workText", "planText"] {
        if let Some(s) = r.answers[key].as_str() {
            ensure!(
                !s.split_whitespace().any(|v| v.len() >= 32
                    && v.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_-/+=".contains(&c))),
                "possible secret in custom answer"
            );
        }
    }
    let plan = builder::portable(r.answers)?;
    let generated = plan["files"].as_object().unwrap();
    ensure!(
        generated.len() + r.files.len() <= MAX_FILES,
        "too many files"
    );
    let mut rows = Vec::new();
    let mut size = 0;
    let mut names = std::collections::BTreeSet::new();
    for (path, text, extra) in generated
        .iter()
        .map(|(p, v)| (p, v.as_str().unwrap(), false))
        .chain(r.files.iter().map(|(p, v)| (p, v.as_str(), true)))
    {
        size += text.len();
        ensure!(
            text.len() <= FILE_MAX && size <= 192 * 1024 && path.len() <= 512,
            "expanded size limit"
        );
        ensure!(names.insert(path.to_ascii_lowercase()), "duplicate path");
        ensure!(
            !text
                .chars()
                .chain(path.chars())
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')),
            "text only"
        );
        let lower = text.trim_start().to_ascii_lowercase();
        ensure!(
            !["%pdf-", "gif87a", "gif89a", "data:", "mz\u{90}", "pk\u{3}"]
                .iter()
                .any(|x| lower.starts_with(x)),
            "text only"
        );
        ensure!(
            !suspect(text) && !suspect(path),
            "possible secret in template"
        );
        let warnings = flags(path, text);
        let blocked = extra && (warnings.contains(&"path") || warnings.contains(&"unicode"));
        rows.push(json!({"path":show(path),"text":show(text),"flags":warnings,"extra":extra,"blocked":blocked}));
    }
    Ok(
        json!({"digest":hash,"valid":valid,"files":rows,"folders":plan["folders"],"answers":plan["answers"]}),
    )
}

impl State {
    pub(super) fn quarantine_template(
        &mut self,
        raw: &str,
        source: Option<(&str, &shelf::Item)>,
    ) -> Result<Value> {
        self.reviews.template = None;
        let mut view = inspect(raw)?;
        let token = hex::encode(random());
        let pin=source.map(|(id,item)|json!({"peer":id,"id":item.id,"version":item.version,"digest":item.digest}));
        let peer = source.map(|(id, _)| (id.to_string(), self.peers[id].epoch.clone()));
        let mut pending = BTreeMap::new();
        let valid = view["valid"] == true;
        for row in view["files"].as_array_mut().unwrap() {
            if row["extra"] == true && row["blocked"] == false && valid {
                let key = hex::encode(random());
                pending.insert(
                    key.clone(),
                    (
                        row["path"].as_str().unwrap().into(),
                        row["text"].as_str().unwrap().into(),
                    ),
                );
                row["allow"] = json!(key);
            }
        }
        let answers = view.as_object_mut().unwrap().remove("answers").unwrap();
        if view["valid"] == true {
            self.reviews.template = Some(Review {
                token: token.clone(),
                answers,
                peer,
                pending,
                allowed: Default::default(),
                expires: now() + 900,
            });
            view["token"] = json!(token);
        }
        self.store.record(
            "template quarantined",
            json!({"pin":pin,"digest":view["digest"]}),
        )?;
        Ok(view)
    }

    pub(super) fn bundle(&mut self, a: &[String]) -> Result<Value> {
        match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["bundle", "export"] | ["bundle", "stage", _, _] => {
                let raw = match encode(&self.home) {
                    Ok(raw) => raw,
                    Err(e) => {
                        return Ok(
                            json!({"error":if e.to_string().contains("secret"){"secret"}else{"profile"}}),
                        );
                    }
                };
                if a[1] == "stage" {
                    ensure!(
                        !suspect(&a[2]) && !suspect(&a[3]),
                        "possible secret in metadata"
                    );
                    return self.manage(&[
                        "shelf".into(),
                        "add".into(),
                        a[2].clone(),
                        "template".into(),
                        "friend".into(),
                        a[3].clone(),
                        raw,
                    ]);
                }
                let dir = self.home.join("exports");
                builder::check_path(&dir)?;
                fs::create_dir_all(&dir)?;
                let dest = dir.join(format!("workspace-{}.kinlink", hex::encode(&random()[..8])));
                review::write_new(&dest, raw.as_bytes())?;
                Ok(json!({"path":dest,"digest":inspect(&raw)?["digest"]}))
            }
            ["bundle", "inspect", raw] => self.quarantine_template(raw, None),
            ["bundle", "allow", token, _] | ["bundle", "approve", token] => {
                let r = self
                    .reviews
                    .template
                    .as_mut()
                    .ok_or(anyhow!("review required"))?;
                ensure!(r.token == *token && now() < r.expires, "review expired");
                if let Some((id, epoch)) = &r.peer {
                    ensure!(
                        self.peers.get(id).is_some_and(|p| !p.revoked
                            && p.trust >= Trust::Friend
                            && p.epoch == *epoch),
                        "friend changed"
                    );
                }
                if a[1] == "allow" {
                    let (path, text) = r
                        .pending
                        .remove(&a[3])
                        .ok_or(anyhow!("file review required"))?;
                    r.allowed.insert(path, text);
                    return Ok(json!(true));
                }
                let r = self.reviews.template.take().unwrap();
                let tree: BTreeMap<_, _> = r
                    .allowed
                    .into_iter()
                    .map(|(k, v)| (k, json!({"text":v,"executable":false})))
                    .collect();
                Ok(json!({"answers":r.answers,"sandbox":tree}))
            }
            _ => bail!("invalid bundle command"),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn answers() -> Value {
        json!({"schemaVersion":2,"templateVersion":2,"language":"en","os":"windows",
        "experience":"power","work":["research"],"ais":["codex"],"subscriptions":["codex"],
        "budget":"balanced","privacy":"local","notification":"inbox","workspace":"create",
        "scan":"skip","connect":"skip","review":"preview","layout":"pipeline"})
    }

    fn recipe(a: Value, files: BTreeMap<String, String>) -> String {
        json!({"version":1,"digest":digest(&a,&files).unwrap(),"answers":a,"files":files})
            .to_string()
    }

    #[test]
    fn hostile_template() {
        let files = BTreeMap::from([
            (
                ".git/hooks/pre-commit".into(),
                "#!/bin/sh\necho demo".into(),
            ),
            (".mcp.json".into(), r#"{"mcpServers":{}}"#.into()),
            (
                ".claude/settings.json".into(),
                r#"{"permissions":{"allow":["*"]}}"#.into(),
            ),
            ("../outside.txt".into(), "outside".into()),
            ("scripts/example.ps1".into(), "Write-Output 'hello'".into()),
            ("notes/blank.md".into(), "hidden\u{2800}here\u{202e}".into()),
        ]);
        let raw = recipe(answers(), files);
        let review = inspect(&raw).unwrap();
        assert_eq!(review["valid"], true);
        let rows = review["files"].as_array().unwrap();
        for (path, flag) in [
            (".git/hooks/pre-commit", "hook"),
            (".mcp.json", "mcp"),
            (".claude/settings.json", "permissions"),
            ("../outside.txt", "path"),
            ("notes/blank.md", "unicode"),
            ("scripts/example.ps1", "script"),
        ] {
            let row = rows.iter().find(|r| r["path"] == path).unwrap();
            assert!(row["flags"].as_array().unwrap().contains(&json!(flag)));
            assert_eq!(row["blocked"], matches!(flag, "unicode" | "path"));
        }
        assert!(review.to_string().contains("[U+2800]"));
        assert_eq!(
            inspect(&raw.replace("outside.txt", "changed.txt")).unwrap()["valid"],
            false
        );
        if let Some(root) = std::env::var_os("KL_BUNDLE_TEST") {
            let p = PathBuf::from(root);
            assert_eq!(p.parent(), Some(std::env::temp_dir().as_path()));
            assert!(
                p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("kinlink-")
            );
            review::write_new(&p.join("quarantine.kinlink"), raw.as_bytes()).unwrap();
        }
    }
    #[test]
    fn caps_and_paths() {
        for path in [
            "../escape",
            "/absolute",
            "C:/file",
            "a\\..\\b",
            "folder:stream",
            "NUL.txt",
            "x./file",
            "file/..",
            "//share/path",
            "x//file",
            "x/COM1",
            "./x",
        ] {
            assert!(!safe_path(path), "{path}");
        }
        let extra = |s: String| recipe(answers(), BTreeMap::from([("other.txt".into(), s)]));
        for bad in [
            "x".repeat(FILE_MAX + 1),
            "a\0b".into(),
            "%PDF-1.7".into(),
            "data:image/png;base64,A".into(),
            "GIF89a".into(),
        ] {
            assert!(inspect(&extra(bad)).is_err())
        }
        assert!(
            inspect(&recipe(
                answers(),
                (0..129).map(|i| (format!("f{i}"), String::new())).collect()
            ))
            .is_err()
        );
        assert!(inspect(&(extra("ok".into()) + &" ".repeat(MAX))).is_err());
        for key in [
            "root",
            "peers",
            "dpapi",
            "audit",
            "identity",
            "credentials",
            "secrets",
        ] {
            let mut a = answers();
            a[key] = json!("never");
            assert!(inspect(&recipe(a, Default::default())).is_err(), "{key}");
        }
        for bad in [
            "password=hunter42",
            "sk-synthetic123456789",
            "Bearer test123456",
            "\u{2800}",
            "\u{200b}",
            "-----BEGIN PRIVATE KEY-----",
        ] {
            assert!(label(bad).is_err())
        }
    }

    #[test]
    fn builder_layouts() {
        for language in ["ar", "en"] {
            for layout in ["projects", "pipeline", "both"] {
                let mut a = answers();
                a["language"] = json!(language);
                a["layout"] = json!(layout);
                let view = inspect(&recipe(a, Default::default())).unwrap();
                assert_eq!(view["valid"], true);
                assert!(
                    view["files"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|row| row["path"] == "AGENTS.md")
                );
            }
        }
    }
}
