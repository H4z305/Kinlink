use anyhow::{Result, anyhow, ensure};
use serde_json::{Value, json};
use std::{future::Future, time::Duration};

pub mod cloudflare;
pub mod outside;

pub trait Notifier: Sync {
    fn deliver(
        &self,
        owner: i64,
        text: String,
        buttons: Option<String>,
    ) -> impl Future<Output = Result<i64>> + Send;
    fn receive(&self, offset: i64) -> impl Future<Output = Result<Vec<Value>>> + Send;
    fn retract(&self, owner: i64, message: i64) -> impl Future<Output = Result<()>> + Send;
    /// Voice-note bytes for a Telegram file id, at most `cap` bytes. Adapters without files refuse.
    fn download(&self, _file_id: &str, _cap: usize) -> impl Future<Output = Result<Vec<u8>>> + Send {
        async { Err(anyhow!("downloads unsupported")) }
    }
}
pub struct Telegram {
    client: reqwest::Client,
    url: String,
    files: String,
}
impl Telegram {
    pub fn new(token: &str) -> Result<Self> {
        let mut base = String::from("https://api.telegram.org");
        // Only synthetic tokens with an invalid Telegram prefix can select the test transport.
        if cfg!(debug_assertions) && token.starts_with("fixture:") {
            let port = token
                .split(':')
                .nth(1)
                .and_then(|p| p.parse::<u16>().ok())
                .ok_or(anyhow!("invalid fixture"))?;
            base = format!("http://127.0.0.1:{port}");
        } else {
            ensure!(
                token.split_once(':').is_some_and(|(id, key)| !id.is_empty()
                    && id.bytes().all(|c| c.is_ascii_digit())
                    && key.len() >= 20
                    && key
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))),
                "invalid token"
            );
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| anyhow!("Telegram unavailable"))?;
        Ok(Self {
            client,
            url: format!("{base}/bot{token}/"),
            files: format!("{base}/file/bot{token}/"),
        })
    }
    async fn api(&self, method: &str, data: Value) -> Result<Value> {
        let fail = || anyhow!("Telegram request failed");
        let mut answer = self
            .client
            .post(format!("{}{method}", self.url))
            .json(&data)
            .send()
            .await
            .map_err(|_| fail())?
            .error_for_status()
            .map_err(|_| fail())?;
        let mut bytes = Vec::new();
        while let Some(chunk) = answer.chunk().await.map_err(|_| fail())? {
            ensure!(bytes.len() + chunk.len() <= 8 << 20, "Telegram request failed");
            bytes.extend_from_slice(&chunk);
        }
        let mut v: Value = outside::json(&bytes).map_err(|_| fail())?;
        ensure!(v["ok"] == true, "Telegram rejected request");
        Ok(v["result"].take())
    }
    pub async fn name(&self) -> Result<String> {
        let v = self.api("getMe", json!({})).await?;
        let name = v["username"].as_str().unwrap_or_default();
        ensure!(
            v["is_bot"] == true
                && (5..=32).contains(&name.len())
                && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
            "invalid bot"
        );
        Ok(name.into())
    }
    pub async fn inline(&self, query: &str, results: Vec<Value>) -> Result<()> {
        self.api(
            "answerInlineQuery",
            json!({"inline_query_id":query,"results":results,"cache_time":0,"is_personal":true}),
        )
        .await?;
        Ok(())
    }
    pub async fn acknowledge(&self, id: &str) -> Result<()> {
        self.api("answerCallbackQuery", json!({"callback_query_id":id}))
            .await?;
        Ok(())
    }
}
/// What a relay said to a change of its list.
pub enum RelayAnswer {
    Done,
    WrongSecret,
    Full,
    /// No answer in time, or no connection.
    Silent,
    /// Anything a Kinlink relay would not say, a redirect included.
    Unexpected,
}
/// Allows or removes one device ID on the owner's own relay. The secret goes to exactly this address: no proxy and
/// no redirect. The body of the answer is never read.
pub async fn relay_admin(base: &str, secret: &str, id: &str, allow: bool) -> RelayAnswer {
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return RelayAnswer::Silent;
    };
    let url = format!("{}/admin/{id}", base.trim_end_matches('/'));
    let call = if allow { client.put(url) } else { client.delete(url) };
    match call.bearer_auth(secret).send().await.map(|r| r.status().as_u16()) {
        Ok(204) => RelayAnswer::Done,
        Ok(403) => RelayAnswer::WrongSecret,
        Ok(409) => RelayAnswer::Full,
        Ok(_) => RelayAnswer::Unexpected,
        Err(_) => RelayAnswer::Silent,
    }
}
/// True when `url` answers HTTP at all (any status below 500) within six seconds.
pub async fn reachable(url: &str) -> bool {
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6))
        .build()
    else {
        return false;
    };
    client
        .get(url)
        .send()
        .await
        .is_ok_and(|r| r.status().as_u16() < 500)
}
impl Notifier for Telegram {
    async fn receive(&self, offset: i64) -> Result<Vec<Value>> {
        let v=self.api("getUpdates",json!({"offset":offset,"timeout":4,"allowed_updates":["message","callback_query","inline_query","channel_post"]})).await?;
        serde_json::from_value(v).map_err(|_| anyhow!("invalid updates"))
    }
    async fn deliver(&self, owner: i64, text: String, buttons: Option<String>) -> Result<i64> {
        let mut data =
            json!({"chat_id":owner,"text":text,"link_preview_options":{"is_disabled":true}});
        if let Some(key) = buttons {
            let button = |text: &str, action: &str, k: &str| json!({"text":text,"callback_data":format!("{action}:{k}")});
            if let Some(k) = key.strip_prefix("away:") {
                data["reply_markup"] = json!({"inline_keyboard":[[button("Coming now","now",k),button("Back at…","back",k),button("Not today","no",k)]]});
            } else if let Some(k) = key.strip_prefix("fb:") {
                data["reply_markup"] = json!({"inline_keyboard":[[{"text":"Send","callback_data":format!("fs:{k}")},{"text":"Discard","callback_data":format!("fx:{k}")}]]});
            } else if let Some(k) = key.strip_prefix("vd:") {
                data["reply_markup"] = json!({"inline_keyboard":[[{"text":"Send","callback_data":format!("vs:{k}")},{"text":"Discard","callback_data":format!("vx:{k}")}]]});
            } else if let Some(k) = key.strip_prefix("time:") {
                data["reply_markup"] = json!({"inline_keyboard":[[button("30 min","30",k),button("1 h","60",k)],[button("Tonight","tonight",k),button("Tomorrow","tomorrow",k)]]});
            } else {
                data["reply_markup"] = json!({"inline_keyboard":[[{"text":"Accept","callback_data":format!("a:{key}")},{"text":"Deny","callback_data":format!("d:{key}")}]]})
            }
        }
        self.api("sendMessage", data).await?["message_id"]
            .as_i64()
            .ok_or(anyhow!("invalid receipt"))
    }
    async fn download(&self, file_id: &str, cap: usize) -> Result<Vec<u8>> {
        let fail = || anyhow!("Telegram download failed");
        let info = self.api("getFile", json!({"file_id":file_id})).await?;
        let path = info["file_path"].as_str().ok_or_else(fail)?;
        ensure!(
            path.len() <= 200 && path.bytes().all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c)) && !path.contains(".."),
            "invalid file path"
        );
        let mut resp = self.client.get(format!("{}{path}", self.files)).send().await.map_err(|_| fail())?.error_for_status().map_err(|_| fail())?;
        ensure!(resp.content_length().is_none_or(|n| n as usize <= cap), "audio too large");
        let mut out = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|_| fail())? {
            ensure!(out.len() + chunk.len() <= cap, "audio too large");
            out.extend_from_slice(&chunk);
        }
        Ok(out)
    }
    async fn retract(&self, owner: i64, message: i64) -> Result<()> {
        self.api(
            "editMessageReplyMarkup",
            json!({"chat_id":owner,"message_id":message,"reply_markup":{"inline_keyboard":[]}}),
        )
        .await?;
        Ok(())
    }
}

/// A whisper.cpp-compatible server must live on this PC: a literal loopback address, nothing else.
pub fn loopback_url(url: &str) -> Result<String> {
    let rest = url.strip_prefix("http://").ok_or(anyhow!("local http only"))?;
    let (host, tail) = rest.split_once('/').map_or((rest, ""), |(h, t)| (h, t));
    let (name, port) = if let Some(v6) = host.strip_prefix("[::1]:") { ("[::1]", v6) } else { host.split_once(':').ok_or(anyhow!("port required"))? };
    let name = match name {
        "127.0.0.1" | "[::1]" => name,
        "localhost" => "127.0.0.1",
        _ => return Err(anyhow!("loopback only")),
    };
    ensure!(!port.is_empty() && port.len() <= 5 && port.bytes().all(|c| c.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p > 0), "invalid port");
    ensure!(tail.is_empty(), "no path");
    Ok(format!("http://{name}:{port}"))
}
// Share loopback connections between discovery and inference. Each request
// keeps its own deadline, and a failed client build can be retried later.
fn local_client() -> Result<reqwest::Client> {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .pool_idle_timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| anyhow!("client unavailable"))?;
    Ok(CLIENT.get_or_init(|| client).clone())
}
/// True when a loopback server's front page identifies itself as whisper.cpp.
pub async fn whisper_banner(base: &str) -> bool {
    let Ok(base) = loopback_url(base) else { return false };
    let Ok(client) = local_client() else { return false };
    let Ok(mut resp) = client.get(&base).timeout(Duration::from_secs(2)).send().await else { return false };
    let mut seen = Vec::new();
    while seen.len() < 8192 {
        match resp.chunk().await {
            Ok(Some(c)) => seen.extend_from_slice(&c),
            _ => break,
        }
    }
    let text = String::from_utf8_lossy(&seen).to_lowercase();
    text.contains("whisper") && text.contains("/inference")
}
/// Sends audio to a loopback whisper.cpp server (`/inference`) and returns the text. Never leaves this PC.
pub async fn whisper_transcribe(base: &str, audio: Vec<u8>) -> Result<String> {
    let base = loopback_url(base)?;
    let boundary = format!("kl{:016x}", audio.len() as u64 ^ 0x6b6c_5f76_6f69_6365);
    let mut body = Vec::with_capacity(audio.len() + 512);
    let mut field = |name: &str, value: &str| {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
    };
    field("response_format", "json");
    field("temperature", "0.0");
    field("language", "auto");
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"voice.ogg\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
    body.extend_from_slice(&audio);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let client = local_client()?;
    let mut resp = client
        .post(format!("{base}/inference"))
        .timeout(Duration::from_secs(180))
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .body(body)
        .send()
        .await
        .map_err(|_| anyhow!("transcriber unreachable"))?;
    ensure!(resp.status().is_success(), "transcriber refused");
    ensure!(resp.content_length().is_none_or(|n| n <= 262144), "transcript too large");
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| anyhow!("transcriber failed"))? {
        ensure!(bytes.len() + chunk.len() <= 262144, "transcript too large");
        bytes.extend_from_slice(&chunk);
    }
    let v: Value = outside::json(&bytes).map_err(|_| anyhow!("invalid transcript"))?;
    Ok(v["text"].as_str().ok_or(anyhow!("invalid transcript"))?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::loopback_url;
    #[test]
    fn only_this_pc_is_a_transcriber() {
        for ok in ["http://127.0.0.1:8178", "http://localhost:9000", "http://[::1]:8080"] {
            assert!(loopback_url(ok).is_ok(), "{ok}");
        }
        assert_eq!(loopback_url("http://localhost:9000").unwrap(), "http://127.0.0.1:9000");
        for bad in [
            "http://example.com:80", "http://192.168.1.5:8080", "http://10.0.0.1:80", "https://127.0.0.1:8080", "http://127.0.0.1",
            "http://127.0.0.1:0", "http://127.0.0.1:99999", "http://127.0.0.1:80/x", "http://user@127.0.0.1:80", "http://127.0.0.1.evil.test:80",
            "http://0.0.0.0:80", "http://[::2]:80", "ftp://127.0.0.1:21", "",
        ] {
            assert!(loopback_url(bad).is_err(), "{bad}");
        }
    }
}
