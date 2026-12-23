use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};

#[derive(Default)]
pub(super) struct Link {
    repo: String,
    account: String,
    branch: String,
    head: String,
    held: Option<(String, Request)>,
}
#[derive(Serialize)]
struct Request {
    args: Vec<String>,
    input: Value,
    #[serde(skip)]
    base_head: Option<String>,
}

fn gh(args: &[String], input: &Value) -> Result<Vec<u8>> {
    let exe = std::env::split_paths(&std::env::var_os("PATH").ok_or(anyhow!("PATH"))?)
        .filter(|d| d.is_absolute())
        .map(|d| d.join("gh.exe"))
        .find(|p| p.is_file())
        .ok_or(anyhow!("gh missing"))?;
    #[cfg(test)]
    ensure!(exe == std::path::PathBuf::from(std::env::var("KL_GH_FIXTURE")?).join("gh.exe"));
    let mut child = Command::new(exe)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_HOST", "github.com")
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_DEBUG")
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // Drain concurrently so a stalled CLI cannot hold the sandbox lock indefinitely.
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let payload = if input.is_null() {
        Vec::new()
    } else {
        serde_json::to_vec(input)?
    };
    let io = std::thread::spawn(move || -> std::io::Result<Vec<u8>> {
        stdin.write_all(&payload)?;
        drop(stdin);
        let mut out = Vec::new();
        stdout.take(1048577).read_to_end(&mut out)?;
        Ok(out)
    });
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success());
            break;
        }
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("gh timeout");
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let out = io.join().map_err(|_| anyhow!("gh output"))??;
    ensure!(out.len() <= 1048576);
    Ok(out)
}
fn auth() -> Result<String> {
    gh(
        &[
            "auth".into(),
            "status".into(),
            "--hostname".into(),
            "github.com".into(),
        ],
        &Value::Null,
    )?;
    let account: Value =
        crate::outside::json(&gh(&["api".into(), "user".into()], &Value::Null)?)?;
    let login = string(&account["login"])?;
    ensure!(ident(login));
    Ok(login.into())
}
fn get(repo: &str, path: &str) -> Result<Value> {
    crate::outside::json(&gh(&["api".into(), format!("repos/{repo}/{path}")], &Value::Null)?)
}
fn string(v: &Value) -> Result<&str> {
    v.as_str().ok_or(anyhow!("expected text"))
}
fn ident(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with(['-', '.'])
        && !s.ends_with(['.', '/'])
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn oid(v: &Value) -> Result<&str> {
    let s = string(v)?;
    ensure!(s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    Ok(s)
}
fn head(repo: &str, branch: &str) -> Result<String> {
    let reference = get(repo, &format!("git/ref/heads/{branch}"))?;
    ensure!(
        reference["ref"] == format!("refs/heads/{branch}")
            && reference["object"]["type"] == "commit"
    );
    Ok(oid(&reference["object"]["sha"])?.to_owned())
}
fn snapshot(repo: &str, sha: &str, lease: &Lease) -> Result<Tree> {
    let commit = get(repo, &format!("git/commits/{sha}"))?;
    let tree_sha = oid(&commit["tree"]["sha"])?;
    let v = get(repo, &format!("git/trees/{tree_sha}?recursive=1"))?;
    ensure!(v["truncated"] == false);
    let mut tree = Tree::new();
    let mut left = 262144usize;
    let entries = v["tree"].as_array().ok_or(anyhow!("tree"))?;
    ensure!(entries.len() <= 512);
    let start = Instant::now();
    for e in entries {
        lease.check()?;
        ensure!(start.elapsed() < Duration::from_secs(120));
        let path = string(&e["path"])?;
        ensure!(valid(path));
        if e["type"] == "tree" {
            continue;
        }
        ensure!(e["type"] == "blob" && matches!(string(&e["mode"])?, "100644" | "100755"));
        let size = e["size"].as_u64().ok_or(anyhow!("size"))? as usize;
        ensure!(size <= left);
        left -= size;
        let blob = get(repo, &format!("git/blobs/{}", oid(&e["sha"])?))?;
        ensure!(blob["encoding"] == "base64");
        let text = String::from_utf8(
            STANDARD.decode(string(&blob["content"])?.replace(['\r', '\n'], ""))?,
        )?;
        ensure!(text.len() == size && !text.contains('\0'));
        ensure!(
            tree.insert(
                path.into(),
                Entry {
                    text,
                    executable: e["mode"] == "100755"
                }
            )
            .is_none()
        );
    }
    Ok(tree)
}
fn compose(v: &Value) -> Result<(String, String, bool)> {
    let credits = regex::Regex::new(
        r"(?i)co[- ]?authored[- ]?by\s*:|generated\s+(?:with|by)|(?:made|built|drafted|edited|coded|authored)\s+(?:by|with)\s+(?:ai|claude|codex|chatgpt|copilot|gemini)|(?:ai|claude|codex|chatgpt|copilot|gemini)\s+(?:assistance|credit|contribution)|تم (?:الإنشاء|التوليد) (?:باستخدام|بواسطة)|(?:written|created|assisted|powered) by (?:ai|claude|codex|chatgpt|copilot)|ai[- ](?:credits?|generated|assisted)|🤖",
    )?;
    let clean = |s: &str| {
        s.split_inclusive('\n')
            .filter(|l| !credits.is_match(l))
            .collect::<String>()
    };
    let title = string(&v["title"])?;
    let body = string(&v["body"])?;
    let peer = string(&v["friend"])?;
    ensure!(
        title.len() <= 200 && !title.contains(['\r', '\n']) && body.len() + peer.len() <= 16384
    );
    ensure!([title,body,peer].iter().all(|s| !s.contains(crate::review::smuggled)));
    let mut result = clean(body);
    if !peer.is_empty() {
        let escaped = clean(peer)
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('@', "&#64;");
        result.push_str(&format!("\n\nFrom friend (quoted):\n<pre>{escaped}</pre>"));
    }
    Ok((
        clean(title),
        result,
        credits.is_match(title) || credits.is_match(body) || credits.is_match(peer),
    ))
}
impl Session {
    pub fn joint_github(&mut self, home:&Path, nonce:&str, raw:&str)->Result<Value>{
        let v:Value=crate::outside::text(raw)?;
        if v["op"]=="approve" && self.github.held.as_ref().is_some_and(|(_,req)|req.input["content"].is_string()) {
            let link=&self.github;
            let path=Path::new(v["clone"].as_str().unwrap_or_default());
            crate::majlis::push_guard(home,nonce,&link.repo,&link.branch,&link.head,path)?;
        }
        self.github(raw)
    }
    pub fn github(&mut self, raw: &str) -> Result<Value> {
        ensure!(self.active()?.joint.is_some() && raw.len() <= 65536);
        let held = self.github.held.take();
        let mut v: Value = crate::outside::text(raw)?;
        let action = string(&v["op"])?.to_owned();
        let op = action.as_str();
        if op == "cancel" {
            ensure!(held.is_some_and(|(token, _)| v["token"] == token));
            return Ok(json!(true));
        }
        if op == "auth" {
            return Ok(json!(auth()?));
        }
        if op == "pull" {
            self.invalidate()?;
            let repo = string(&v["repo"])?;
            let branch = string(&v["branch"])?;
            ensure!(
                repo.split('/').count() == 2
                    && repo.split('/').all(ident)
                    && branch.len() <= 150
                    && branch.split('/').all(ident)
            );
            let account = auth()?;
            let sha = head(repo, branch)?;
            let tree = snapshot(repo, &sha, self.active()?)?;
            let mut review = self.pull(&serde_json::to_string(&tree)?)?;
            self.github = Link {
                account,
                repo: repo.into(),
                branch: branch.into(),
                head: sha.clone(),
                held: None,
            };
            review["count"] = json!(tree.len());
            review["head"] = json!(sha);
            return Ok(review);
        }
        ensure!(self.provider.is_some());
        if op == "push" && v["sandbox"] == true {
            let path = string(&v["path"])?;
            ensure!(valid(path) && path.split('/').all(ident) && !self.reviewed.contains_key(path));
            v["body"] = json!(self.guest("", path)?);
        }
        let Link {
            account,
            repo,
            branch,
            head: sha,
            ..
        } = &self.github;
        ensure!(!repo.is_empty());
        if op == "approve" {
            let (token, req) = held.ok_or(anyhow!("preview first"))?;
            ensure!(string(&v["token"])? == token);
            ensure!(auth()? == *account);
            if let Some(base) = req.base_head.as_ref() {
                ensure!(head(repo, string(&req.input["base"])?)? == *base);
            }
            ensure!(head(repo, branch)? == *sha);
            self.active()?;
            gh(&req.args, &req.input)?;
            return Ok(json!(true));
        }
        let (title, body, warn) = compose(&v)?;
        if warn
            && ((op != "comment" && title.trim().is_empty())
                || (matches!(op, "push" | "comment") && body.trim().is_empty()))
        {
            return Ok(json!({"blocked":true,"warn":true}));
        }
        ensure!(op == "comment" || !title.trim().is_empty());
        let mut base_head = None;
        let (method, path, input, diff) = match op {
            "issue" => (
                "POST",
                "issues".into(),
                json!({"title":title,"body":body}),
                json!([]),
            ),
            "comment" => {
                let n = string(&v["number"])?.parse::<u32>()?;
                ensure!(n > 0 && !body.trim().is_empty());
                (
                    "POST",
                    format!("issues/{n}/comments"),
                    json!({"body":body}),
                    json!([]),
                )
            }
            "pr" => {
                let base = string(&v["base"])?;
                ensure!(base.split('/').all(ident) && base != branch);
                let base_sha = head(repo, base)?;
                let compare = get(repo, &format!("compare/{base_sha}...{sha}"))?;
                base_head = Some(base_sha);
                let files = compare["files"].as_array().ok_or(anyhow!("diff"))?;
                ensure!(files.len() < 300);
                let summary = files
                    .iter()
                    .map(|f| json!([f["filename"], f["status"], f["additions"], f["deletions"]]))
                    .collect::<Vec<_>>();
                (
                    "POST",
                    "pulls".into(),
                    json!({"title":title,"body":body,"head":branch,"base":base}),
                    json!(summary),
                )
            }
            "push" => {
                let file = string(&v["path"])?;
                ensure!(
                    valid(file)
                        && file.split('/').all(ident)
                        && !self.reviewed.contains_key(file)
                        && !body.is_empty()
                        && v["friend"] == ""
                );
                (
                    "PUT",
                    format!("contents/{file}"),
                    json!({"message":title,"branch":branch,"content":STANDARD.encode(&body)}),
                    json!([[file, "added", body.lines().count(), 0]]),
                )
            }
            _ => bail!("unknown action"),
        };
        let request = Request {
            base_head,
            args: vec![
                "api".into(),
                format!("repos/{repo}/{path}"),
                "--method".into(),
                method.into(),
                "--input".into(),
                "-".into(),
            ],
            input,
        };
        let token = nonce()?;
        let view = json!({"account":account,"op":op,"repo":repo,"branch":branch,"head":sha,"token":token,"warn":warn,"title":if op=="comment"{""}else{&title},"body":body,"diff":diff,"request":request});
        self.github.held = Some((token, request));
        Ok(view)
    }
}
