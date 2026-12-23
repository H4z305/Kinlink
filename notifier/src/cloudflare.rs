//! The few Cloudflare calls behind "Make my relay". They go to api.cloudflare.com only: no proxy, no redirect. What
//! Cloudflare writes in an answer is never passed on. Only numbers, and names that fit a strict pattern, leave this file.
use reqwest::{Method, header};
use serde_json::{Value, json};
use std::time::Duration;
use zeroize::Zeroizing;

/// Cloudflare names accounts, Workers and tokens in lists. More than this is not an answer to our question.
const ANSWER_MAX: usize = 8 * 1024 * 1024;
const VERIFY: &str = "/user/tokens/verify";

/// The owner's API token. It has no Debug, no Clone and no way out of this file, and its memory is overwritten when
/// it is dropped. The HTTP library makes short-lived copies of its own, which are freed but not overwritten.
pub struct Token(Zeroizing<String>);
impl Token {
    pub fn new(typed: String) -> Self {
        Self(Zeroizing::new(typed))
    }
    /// Told apart before anything is sent: the Global API Key opens the whole account and is never used.
    fn check(&self) -> Result<&str, Fault> {
        let t = self.0.trim();
        let old_key = (37..=45).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if t.starts_with("cfk_") || old_key {
            return Err(Fault::Key);
        }
        let fits = (30..=200).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b));
        if fits { Ok(t) } else { Err(Fault::Token) }
    }
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Fault {
    /// No connection, or no answer in time.
    Offline,
    /// Not a token, or one that Cloudflare does not know.
    Token,
    /// The Global API Key instead of a token.
    Key,
    /// A real token without a permission this needs.
    Rights,
    /// Too many requests. Cloudflare then blocks for up to five minutes.
    Rate,
    /// The account's e-mail address is not confirmed yet.
    Email,
    /// Cloudflare refused, with its own error number.
    Refused(u64),
    /// Cloudflare has a problem of its own.
    Down,
    /// Not an answer Cloudflare's documentation describes.
    Odd,
}
pub struct Account {
    pub id: String,
    pub name: String,
}
/// One Worker in the account, as far as it matters for telling ours from others.
pub struct Script {
    /// Given by Cloudflare once and never changed. A Worker that is deleted and made again has another one.
    pub id: String,
    pub tags: Vec<String>,
    pub migration: Option<String>,
}
pub struct Upload<'a> {
    pub name: &'a str,
    pub code: &'a str,
    pub compatibility: &'a str,
    pub secret: &'a str,
    pub tags: &'a [&'a str],
    /// The storage step of a Worker that does not have its storage yet: its tag and class.
    pub storage: Option<(&'a str, &'a str)>,
}
pub fn hex_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
/// One part of a host name. It ends up in the address that later gets the admin secret.
pub fn label(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}
/// A debug build never talks to Cloudflare: it uses a stand-in on this PC, or nothing.
fn base() -> Result<String, Fault> {
    if !cfg!(debug_assertions) {
        return Ok("https://api.cloudflare.com/client/v4".into());
    }
    let port = std::env::var("KINLINK_TEST_CLOUDFLARE").ok().and_then(|p| p.parse::<u16>().ok()).ok_or(Fault::Offline)?;
    Ok(format!("http://127.0.0.1:{port}/client/v4"))
}
pub struct Api {
    client: reqwest::Client,
    base: String,
    token: Token,
}
impl Api {
    /// Takes the token and asks Cloudflare whether it works at all.
    pub async fn open(token: Token) -> Result<Self, Fault> {
        token.check()?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("Kinlink")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|_| Fault::Offline)?;
        let api = Self { client, base: base()?, token };
        match api.get(VERIFY).await {
            Ok(v) if v["status"] == "active" => Ok(api),
            Ok(_) | Err(Fault::Rights | Fault::Refused(_)) => Err(Fault::Token),
            Err(e) => Err(e),
        }
    }
    async fn send(&self, method: Method, path: &str, body: Option<(String, Vec<u8>)>) -> Result<Value, Fault> {
        let bearer = Zeroizing::new(format!("Bearer {}", self.token.check()?));
        let mut auth = header::HeaderValue::from_str(&bearer).map_err(|_| Fault::Token)?;
        auth.set_sensitive(true);
        let quiet = method == Method::DELETE;
        let mut call = self.client.request(method, format!("{}{path}", self.base)).header(header::AUTHORIZATION, auth);
        if let Some((kind, bytes)) = body {
            call = call.header(header::CONTENT_TYPE, kind).body(bytes);
        }
        let mut res = call.send().await.map_err(|_| Fault::Offline)?;
        let status = res.status().as_u16();
        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|_| Fault::Offline)? {
            if bytes.len() + chunk.len() > ANSWER_MAX {
                return Err(Fault::Odd);
            }
            bytes.extend_from_slice(&chunk);
        }
        // Once the token has been found good, "not allowed" is about its permissions.
        judge(status, &bytes, quiet).map_err(|e| if e == Fault::Token && path != VERIFY { Fault::Rights } else { e })
    }
    async fn get(&self, path: &str) -> Result<Value, Fault> {
        self.send(Method::GET, path, None).await
    }
    async fn json(&self, method: Method, path: &str, body: Value) -> Result<Value, Fault> {
        self.send(method, path, Some(("application/json".into(), body.to_string().into_bytes()))).await
    }
    /// The accounts this token may see. It sees none when it lacks the right to.
    pub async fn accounts(&self) -> Result<Vec<Account>, Fault> {
        let v = self.get("/accounts?per_page=50").await?;
        let list = v.as_array().ok_or(Fault::Odd)?;
        list.iter()
            .take(50)
            .map(|a| {
                let id = a["id"].as_str().filter(|s| hex_id(s)).ok_or(Fault::Odd)?;
                let name = a["name"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(100).collect();
                Ok(Account { id: id.into(), name })
            })
            .collect()
    }
    /// True when the token can also do things no relay needs. Two harmless questions that the right token may not ask:
    /// the owner's other tokens, and stored data, which Cloudflare's ready-made Workers token includes.
    pub async fn too_strong(&self, account: &str) -> bool {
        for path in ["/user/tokens?per_page=5".to_owned(), format!("/accounts/{account}/storage/kv/namespaces?per_page=5")] {
            if self.get(&path).await.is_ok() {
                return true;
            }
        }
        false
    }
    /// The account's name on workers.dev, if it has one.
    pub async fn subdomain(&self, account: &str) -> Result<Option<String>, Fault> {
        match self.get(&format!("/accounts/{account}/workers/subdomain")).await {
            // 10007 is "not found". Any other trouble must not lead to a second name.
            Err(Fault::Refused(10007)) => Ok(None),
            Err(e) => Err(e),
            Ok(v) => match v["subdomain"].as_str() {
                None | Some("") => Ok(None),
                Some(s) if label(s) => Ok(Some(s.into())),
                Some(_) => Err(Fault::Odd),
            },
        }
    }
    /// Takes a name for an account that has none. False when someone else has it.
    pub async fn take_subdomain(&self, account: &str, name: &str) -> Result<bool, Fault> {
        match self.json(Method::PUT, &format!("/accounts/{account}/workers/subdomain"), json!({"subdomain":name})).await {
            Ok(v) if v["subdomain"] == name => Ok(true),
            Ok(_) => Err(Fault::Odd),
            Err(Fault::Refused(10031)) => Ok(false),
            Err(e) => Err(e),
        }
    }
    pub async fn script(&self, account: &str, name: &str) -> Result<Option<Script>, Fault> {
        let v = self.get(&format!("/accounts/{account}/workers/scripts")).await?;
        let Some(w) = v.as_array().ok_or(Fault::Odd)?.iter().find(|w| w["id"] == name) else {
            return Ok(None);
        };
        Ok(Some(Script {
            id: w["tag"].as_str().filter(|s| hex_id(s)).ok_or(Fault::Odd)?.into(),
            tags: w["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect(),
            migration: w["migration_tag"].as_str().filter(|s| !s.is_empty()).map(String::from),
        }))
    }
    /// Code, storage, secret and tags in one request: it all arrives, or nothing does. It replaces a Worker of the same
    /// name, so the caller must know that there is none, or that it is ours.
    pub async fn upload(&self, account: &str, u: &Upload<'_>) -> Result<(), Fault> {
        let mut meta = json!({
            "main_module":"relay.js",
            "compatibility_date":u.compatibility,
            "bindings":[
                {"type":"durable_object_namespace","name":"ROOM","class_name":"Room"},
                {"type":"secret_text","name":"ADMIN_SECRET","text":u.secret},
            ],
            "tags":u.tags,
            // Cloudflare can log every request with its address. A relay has no use for that.
            "observability":{"enabled":false},
        });
        if let Some((tag, class)) = u.storage {
            meta["migrations"] = json!({"new_tag":tag,"new_sqlite_classes":[class]});
        }
        let edge = "kinlink-relay-upload-7d1f0c52b6";
        if u.code.contains(edge) {
            return Err(Fault::Odd);
        }
        let body = format!(
            "--{edge}\r\nContent-Disposition: form-data; name=\"metadata\"\r\nContent-Type: application/json\r\n\r\n{meta}\r\n\
             --{edge}\r\nContent-Disposition: form-data; name=\"relay.js\"; filename=\"relay.js\"\r\nContent-Type: application/javascript+module\r\n\r\n{}\r\n--{edge}--\r\n",
            u.code
        );
        let kind = format!("multipart/form-data; boundary={edge}");
        self.send(Method::PUT, &format!("/accounts/{account}/workers/scripts/{}", u.name), Some((kind, body.into_bytes()))).await?;
        Ok(())
    }
    /// Gives the Worker its workers.dev address, without the extra addresses for old versions.
    pub async fn publish(&self, account: &str, name: &str) -> Result<(), Fault> {
        let body = json!({"enabled":true,"previews_enabled":false});
        let v = self.json(Method::POST, &format!("/accounts/{account}/workers/scripts/{name}/subdomain"), body).await?;
        if v["enabled"] == true { Ok(()) } else { Err(Fault::Odd) }
    }
    /// Without "force": Cloudflare refuses when another Worker of the owner still needs this one.
    pub async fn delete(&self, account: &str, name: &str) -> Result<(), Fault> {
        match self.send(Method::DELETE, &format!("/accounts/{account}/workers/scripts/{name}"), None).await {
            Ok(_) | Err(Fault::Refused(10007)) => Ok(()),
            Err(e) => Err(e),
        }
    }
}
/// What an answer means. `quiet`: this call may succeed without a word.
fn judge(status: u16, bytes: &[u8], quiet: bool) -> Result<Value, Fault> {
    let ok = (200..300).contains(&status);
    if ok && quiet && bytes.is_empty() {
        return Ok(Value::Null);
    }
    let mut v: Value = crate::outside::json(bytes).unwrap_or(Value::Null);
    if ok {
        return if v["success"] == true { Ok(v["result"].take()) } else { Err(Fault::Odd) };
    }
    let first = &v["errors"][0];
    let code = first["code"].as_u64().unwrap_or(0);
    if code == 10034 || first["message"].as_str().is_some_and(|m| m.contains("email_verification_required")) {
        return Err(Fault::Email);
    }
    Err(match status {
        429 => Fault::Rate,
        401 => Fault::Token,
        403 => Fault::Rights,
        400..=499 if code == 10000 => Fault::Rights,
        500.. => Fault::Down,
        400..=499 if v["success"] == false && code > 0 => Fault::Refused(code),
        _ => Fault::Odd,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokens_are_told_from_other_things() {
        let said = |s: &str| Token::new(s.into()).check().err();
        assert_eq!(said(&format!(" cfut_{}\r\n", "aB3_".repeat(12))), None);
        assert_eq!(said(&"aB3-".repeat(10)), None);
        for key in [format!("cfk_{}", "a1".repeat(24)), "0123456789abcdef0123456789abcdef01234".into()] {
            assert_eq!(said(&key), Some(Fault::Key));
        }
        for bad in ["", "hello", "https://dash.cloudflare.com/profile/api-tokens", &"a b".repeat(20), &"x".repeat(500), &format!("cfut_{}\r\nX: y", "aB3_".repeat(12))] {
            assert_eq!(said(bad), Some(Fault::Token), "{bad}");
        }
    }
    #[test]
    fn only_documented_answers_count() {
        let yes = |s: &str| judge(200, s.as_bytes(), false);
        assert_eq!(yes(r#"{"success":true,"errors":[],"result":{"a":1}}"#), Ok(json!({"a":1})));
        for bad in ["", "ok", "[]", r#"{"result":{"a":1}}"#, r#"{"success":"true"}"#, r#"{"success":false}"#, "<html>"] {
            assert_eq!(yes(bad), Err(Fault::Odd), "{bad}");
        }
        assert_eq!(judge(200, b"", true), Ok(Value::Null));
        assert_eq!(judge(302, b"", true), Err(Fault::Odd));
        let no = |status, code| judge(status, json!({"success":false,"errors":[{"code":code,"message":"x"}]}).to_string().as_bytes(), false);
        for (status, code, want) in [
            (401, 1000, Fault::Token),
            (403, 10000, Fault::Rights),
            (403, 10034, Fault::Email),
            (404, 10007, Fault::Refused(10007)),
            (429, 971, Fault::Rate),
            (503, 0, Fault::Down),
            (404, 0, Fault::Odd),
        ] {
            assert_eq!(no(status, code), Err(want), "{status} {code}");
        }
    }
    #[test]
    fn names_cannot_lead_elsewhere() {
        for ok in ["kinlink-a1b2c3d4", "a", "0"] {
            assert!(label(ok));
        }
        for bad in ["", "-a", "a-", "a.b", "evil.example/", "A", "a_b", "a@b", "ä", &"a".repeat(64)] {
            assert!(!label(bad), "{bad}");
        }
        assert!(hex_id(&"0a".repeat(16)) && !hex_id("../../user") && !hex_id(&"0g".repeat(16)));
    }
}
