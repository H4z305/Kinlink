//! V1-5 voice-note pings. The owner sends a voice note to their own Kinlink bot; the daemon downloads it,
//! transcribes it on this PC with a local whisper.cpp server, deletes the audio, and holds the text as a
//! draft. Only text leaves, only after approval. There is no cloud path: the transcriber address must be
//! a literal loopback address, and with no local transcriber the feature says so and does nothing.
use super::*;
use kinlink_notifier::{Notifier, loopback_url, whisper_banner, whisper_transcribe};
use std::{fs, sync::Arc, time::Duration};

pub(crate) const MAX_TEXT: usize = 1500;
const MAX_AUDIO: usize = 1 << 20;
const MAX_SECONDS: u64 = 120;
const HOLD: u64 = 600;
const CONFIG: &str = "voice.json";
const DOCS: &str = "docs/voice-setup.md";

#[derive(Default)]
pub(crate) struct Voice {
    drafts: Vec<Transcript>,
    held: HashMap<String, Held>,
    /// Drafts the phone released; the daemon tick sends them.
    pub(crate) outbox: Vec<String>,
    discovery: Arc<tokio::sync::Mutex<()>>,
    detected: Option<(u64, Option<String>)>,
}
struct Transcript {
    id: String,
    text: String,
    lang: &'static str,
    at: u64,
    seconds: u64,
    removed: Vec<&'static str>,
    audio: Option<std::path::PathBuf>,
}
struct Held {
    phone: bool,
    peer: String,
    epoch: String,
    text: String,
    at: u64,
    draft: String,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    /// Loopback address of a whisper.cpp server, or empty to look for one.
    url: String,
    /// Keep the audio file after transcription. Off unless the owner turns it on.
    keep: bool,
}
fn settings(home: &Path) -> Settings {
    fs::read(home.join(CONFIG)).ok().and_then(|b| outside::json(&b).ok()).unwrap_or_default()
}
/// Direction marks, controls and invisibles out; whitespace collapsed; length capped.
pub(crate) fn clean(text: &str) -> String {
    media::plain(text, MAX_TEXT)
}
fn script(text: &str) -> &'static str {
    let (ar, latin) = text.chars().fold((0, 0), |(a, l), c| match c {
        '\u{0600}'..='\u{06ff}' | '\u{0750}'..='\u{077f}' => (a + 1, l),
        c if c.is_alphabetic() => (a, l + 1),
        _ => (a, l),
    });
    if ar > latin { "ar" } else { "en" }
}
fn binaries() -> Vec<String> {
    let mut found = vec![];
    for dir in std::env::var_os("PATH").iter().flat_map(std::env::split_paths) {
        for name in ["whisper-server", "whisper-cli", "whisper-cpp"] {
            for ext in ["", ".exe"] {
                let p = dir.join(format!("{name}{ext}"));
                if p.is_file() {
                    found.push(p.to_string_lossy().into_owned());
                }
            }
        }
    }
    found.truncate(6);
    found
}
/// For the setup guide: which of the three parts this PC already has, and the exact command for them.
/// Looks at file names in PATH folders and next to the server. Runs nothing and installs nothing.
fn guide(path: &std::ffi::OsStr, profile: &Path) -> Value {
    let on_path = |name: &str| {
        std::env::split_paths(path)
            .flat_map(|d| [d.join(format!("{name}.exe")), d.join(name)])
            .find(|p| p.is_absolute() && p.is_file())
    };
    let server = on_path("whisper-server");
    let mut places = vec![profile.join("models"), profile.join("whisper.cpp").join("models")];
    for up in server.iter().flat_map(|s| s.ancestors().skip(1).take(3)) {
        places.extend([up.to_path_buf(), up.join("models")]);
    }
    let mut models: Vec<_> = places
        .iter()
        .filter_map(|d| fs::read_dir(d).ok())
        .flat_map(|d| d.take(500).flatten())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("ggml-") && n.ends_with(".bin")) && p.is_file()
        })
        .collect();
    // Names with ".en" understand English only. Among the rest prefer a good balance of speed and accuracy.
    let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    models.sort_by_key(|p| {
        let n = name(p);
        let rank = ["ggml-small", "ggml-medium", "ggml-large-v3-turbo", "ggml-large", "ggml-base", "ggml-tiny"];
        (n.contains(".en"), rank.iter().position(|r| n.starts_with(r)).unwrap_or(9), n)
    });
    let model = models.first().filter(|p| !name(p).contains(".en"));
    // Single quotes keep $ and spaces literal in PowerShell.
    let quoted = |p: &PathBuf| format!("'{}'", p.to_string_lossy().replace('\'', "''"));
    json!({
        "server":server,"ffmpeg":on_path("ffmpeg"),"model":model,
        "englishOnly":model.is_none() && !models.is_empty(),
        "command":server.as_ref().zip(model).map(|(s, m)| format!("& {} -m {} --convert --port 8178", quoted(s), quoted(m))),
    })
}
/// Finds a loopback whisper.cpp server whose front page says so. Never contacts anything off this PC.
async fn find(s: &Shared, home: &Path) -> Option<String> {
    // Share one banner probe between status polls and incoming notes.
    let discovery = s.lock().unwrap().voice.discovery.clone();
    let _probe = discovery.lock().await;
    if let Some((at, url)) = &s.lock().unwrap().voice.detected
        && now() < at + 20
    {
        return url.clone();
    }
    let configured = settings(home).url;
    let candidates = if !configured.is_empty() {
        vec![configured.clone()]
    } else if let Ok(url) = std::env::var("KINLINK_WHISPER_URL") {
        vec![url]
    } else {
        vec!["http://127.0.0.1:8080".to_string(), "http://127.0.0.1:8178".to_string()]
    };
    let mut found = None;
    let jobs: Vec<_> = candidates.into_iter().filter_map(|c| loopback_url(&c).ok())
        .map(|base| (base.clone(), tokio::spawn(async move { listens(&base).await && whisper_banner(&base).await }))).collect();
    for (base, job) in jobs {
        if job.await.unwrap_or(false) && found.is_none() {
            found = Some(base);
        }
    }
    let mut st = s.lock().unwrap();
    if settings(home).url != configured {
        return None;
    }
    st.voice.detected = Some((now(), found.clone()));
    found
}
/// Windows takes two seconds to say that a port of this PC is closed. A server here answers at once, or it isn't there.
async fn listens(base: &str) -> bool {
    let at = url::Url::parse(base).ok().and_then(|u| Some((u.host_str()?.trim_matches(['[', ']']).to_owned(), u.port_or_known_default()?)));
    let Some(at) = at else { return false };
    matches!(tokio::time::timeout(std::time::Duration::from_millis(400), tokio::net::TcpStream::connect(at)).await, Ok(Ok(_)))
}
async fn status(s: &Shared) -> Result<Value> {
    let home = s.lock().unwrap().home.clone();
    let url = find(s, &home).await;
    let st = s.lock().unwrap();
    let cfg = settings(&home);
    Ok(json!({
        "whisper":{"ready":url.is_some(),"url":url,"configured":cfg.url,"binaries":binaries(),"docs":DOCS},
        "guide":guide(
            &std::env::var_os("PATH").unwrap_or_default(),
            Path::new(&std::env::var_os("USERPROFILE").unwrap_or_default()),
        ),
        "keep":cfg.keep,
        "telegram":st.phone.owner_linked(),
        "drafts":st.voice.drafts.iter().map(|d| json!({"id":d.id,"text":d.text,"lang":d.lang,"at":d.at,"seconds":d.seconds,"removed":d.removed,"kept":d.audio.is_some()})).collect::<Vec<_>>(),
        "held":st.voice.held.iter().map(|(t,h)| json!({"token":t,"to":st.peers.get(&h.peer).map(|p| p.alias.clone()),"text":h.text,"at":h.at})).collect::<Vec<_>>(),
    }))
}
/// Deletes the downloaded audio on every exit path unless the owner chose to keep it.
struct Audio(Option<std::path::PathBuf>);
impl Audio {
    fn keep(&mut self, home: &Path) -> Option<std::path::PathBuf> {
        let from = self.0.clone()?;
        let dir = home.join("voice").join("kept");
        fs::create_dir_all(&dir).ok()?;
        let to = dir.join(from.file_name()?);
        // A scanner can hold a fresh file for a moment and block the rename; copy instead, and the guard
        // still deletes the original. If neither works the audio is simply not kept.
        if fs::rename(&from, &to).is_ok() {
            self.0 = None;
            return Some(to);
        }
        fs::copy(&from, &to).ok().map(|_| to)
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_file(p);
        }
    }
}
/// Called by the Telegram loop for a voice message already checked as coming from the locked owner.
pub(crate) async fn ingest<N: Notifier + Send + 'static>(s: Shared, bot: Arc<N>, file_id: String, seconds: u64) {
    let home = s.lock().unwrap().home.clone();
    let note = |t: &str| s.lock().unwrap().phone.note(t.into(), None);
    let Ok(bytes) = bot.download(&file_id, MAX_AUDIO).await else {
        return note("Voice note could not be downloaded.");
    };
    if bytes.is_empty() {
        return note("Voice note was empty.");
    }
    let _ = fs::create_dir_all(home.join("voice"));
    let path = home.join("voice").join(format!("{}.ogg", hex::encode(&random()[..12])));
    let mut audio = Audio(None);
    if fs::write(&path, &bytes).is_err() {
        let _ = fs::remove_file(&path);
        return note("Voice note could not be processed.");
    }
    audio.0 = Some(path.clone());
    drop(bytes);
    let Some(url) = find(&s, &home).await else {
        // No local transcriber: do nothing with the audio. It is deleted by the guard, never uploaded.
        return note("Voice note not processed: no local transcriber found. Open Kinlink on your PC for setup.");
    };
    let text = match fs::read(&path) {
        Ok(a) => whisper_transcribe(&url, a).await,
        Err(e) => Err(e.into()),
    };
    let text = match text.map(|t| clean(&t)) {
        Ok(t) if !(t.is_empty() || t.starts_with('[') && t.ends_with(']') || t.starts_with('(') && t.ends_with(')')) => t,
        _ => return note("Voice note could not be transcribed."),
    };
    let kept = if settings(&home).keep { audio.keep(&home) } else { None };
    drop(audio);
    let (text, removed) = feedback::scrub(&text);
    let mut st = s.lock().unwrap();
    let lang = script(&text);
    let id = hex::encode(&random()[..8]);
    st.voice.drafts.insert(0, Transcript { id, text, lang, at: now(), seconds, removed, audio: kept });
    let keep = st.voice.drafts.len().min(8);
    for old in st.voice.drafts.split_off(keep) {
        st.voice.held.retain(|_, h| h.draft != old.id);
        if let Some(p) = old.audio {
            let _ = fs::remove_file(p);
        }
    }
    let _ = st.store.record("voice note transcribed", json!({"lang":lang}));
    st.phone.note("Voice note transcribed. Open Kinlink on your PC to choose a friend.".into(), None);
}
impl State {
    /// Telegram voice message from the locked owner in their private chat. Returns the file to fetch, if acceptable.
    pub(crate) fn voice_offer(&mut self, msg: &Value) -> Option<(String, u64)> {
        let owner = self.phone.owner_id()?;
        let v = &msg["voice"];
        let id = v["file_id"].as_str()?;
        if msg["from"]["id"] != owner || msg["chat"]["type"] != "private" || msg["chat"]["id"] != owner {
            return None;
        }
        let seconds = v["duration"].as_u64().unwrap_or(0);
        if seconds == 0
            || seconds > MAX_SECONDS
            || v["file_size"].as_u64().is_none_or(|n| n == 0 || n as usize > MAX_AUDIO)
            || id.len() > 200
            || !id.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        {
            self.phone.note("Voice note not accepted: keep it under 2 minutes and 1 MB.".into(), None);
            return None;
        }
        if !self.charge("voice".into(), 6) {
            self.phone.note("Too many voice notes. Wait a minute.".into(), None);
            return None;
        }
        Some((id.to_string(), seconds))
    }
    pub(crate) fn phone_voice_choice(&mut self, token: &str, send: bool) -> bool {
        let Some(h) = self.voice.held.get(token) else { return false };
        if !h.phone { return false; }
        if !send {
            self.voice.held.remove(token);
            return true;
        }
        let (peer, epoch, fresh) = (h.peer.clone(), h.epoch.clone(), now() < h.at + HOLD);
        // The phone may send only where the phone already may answer this friend: a ping is waiting for a reply.
        if self.voice.outbox.iter().any(|t| t == token) || !fresh
            || !self.peers.get(&peer).is_some_and(|p| !p.revoked && p.trust >= Trust::Friend && p.epoch == epoch)
            || !self.phone_may_reply(&peer)
            || self.store.phone_accept(now() / 86400, self.config.settings.cap).is_err()
        {
            return false;
        }
        self.voice.outbox.push(token.into());
        true
    }
}
/// Sends a held draft once. Shared by the window's Send and the phone's approved Send.
pub(crate) async fn send(ep: &Endpoint, s: &Shared, token: &str) -> Result<Value> {
    let (peer, epoch, text, draft) = {
        let mut st = s.lock().unwrap();
        let h = st.voice.held.remove(token).ok_or(anyhow!("preview first"))?;
        ensure!(now() < h.at + HOLD, "draft expired");
        ensure!(st.peers.get(&h.peer).is_some_and(|p| !p.revoked && p.trust >= Trust::Friend), "friend no longer available");
        (h.peer, h.epoch, h.text, h.draft)
    };
    wire::dial_epoch(ep, s, &["say".into(), peer.clone(), text, ][..], Some(&epoch)).await?;
    let mut st = s.lock().unwrap();
    st.store.record("voice message sent", &peer)?;
    if let Some(i) = st.voice.drafts.iter().position(|d| d.id == draft)
        && let Some(p) = st.voice.drafts.remove(i).audio
    {
        let _ = fs::remove_file(p);
    }
    Ok(json!({"sent":true,"to":st.peers[&peer].alias}))
}
impl State {
    pub(crate) fn receive_say(&mut self, id: &str, text: &str) -> Result<()> {
        ensure!(self.peers[id].trust >= Trust::Friend, "voice needs friend level");
        ensure!(self.charge(format!("say:{id}"), 4), "voice rate");
        let text = clean(text);
        ensure!(!text.is_empty(), "empty message");
        self.store.say_add(id, &text)?;
        let note = format!("New voice message from {}. Open Kinlink on your PC.", self.peers[id].alias);
        self.news(note);
        Ok(())
    }
}
pub(crate) async fn exec(ep: &Endpoint, s: &Shared, a: &[&str]) -> Result<Value> {
    match a {
        ["status"] => status(s).await,
        ["config", url, keep @ ("0" | "1")] => {
            let url = if url.is_empty() { String::new() } else { loopback_url(url)? };
            let mut st = s.lock().unwrap();
            let changed = settings(&st.home).url != url;
            fs::write(st.home.join(CONFIG), serde_json::to_vec(&Settings { url, keep: *keep == "1" })?)?;
            if changed {
                st.voice.detected = None;
            }
            Ok(json!(true))
        }
        ["pick", id, peer, text] => {
            let mut st = s.lock().unwrap();
            ensure!(st.voice.drafts.iter().any(|d| d.id == *id), "unknown voice note");
            let peer = st.resolve(peer)?;
            ensure!(st.peers[&peer].trust >= Trust::Friend, "voice replies need a friend");
            let text = clean(text);
            ensure!(!text.is_empty(), "nothing to send");
            let now_t = now();
            st.voice.held.retain(|_, h| h.draft != *id && now_t < h.at + HOLD);
            ensure!(st.voice.held.len() < 4, "too many drafts");
            let token = hex::encode(&random()[..16]);
            let alias = st.peers[&peer].alias.clone();
            let phone = st.phone_may_reply(&peer);
            if phone {
                // Owner's own words, shown on the owner's own phone; the friend's name is the only other field.
                st.phone.note(format!("Send this voice reply to {alias}?\n\n{text}"), Some(format!("vd:{token}")));
            }
            let epoch = st.peers[&peer].epoch.clone();
            st.voice.held.insert(token.clone(), Held { phone, peer, epoch, text: text.clone(), at: now_t, draft: id.to_string() });
            Ok(json!({"token":token,"to":alias,"text":text,"phone":phone}))
        }
        ["send", token] => send(ep, s, token).await,
        ["discard", id] => {
            let mut st = s.lock().unwrap();
            if st.voice.held.remove(*id).is_some() {
                return Ok(json!(true));
            }
            let i = st.voice.drafts.iter().position(|d| d.id == *id).ok_or(anyhow!("unknown draft"))?;
            st.voice.held.retain(|_, h| h.draft != *id);
            if let Some(p) = st.voice.drafts.remove(i).audio {
                let _ = fs::remove_file(p);
            }
            Ok(json!(true))
        }
        ["inbox"] => {
            let st = s.lock().unwrap();
            let mut rows = st.store.say_list()?;
            for r in rows.as_array_mut().unwrap() {
                r["from"] = json!(st.peers.get(r["peer"].as_str().unwrap_or_default()).map_or(String::new(), |p| p.alias.clone()));
            }
            Ok(rows)
        }
        ["inbox-delete", k] => {
            s.lock().unwrap().store.say_del(k.parse()?)?;
            Ok(json!(true))
        }
        _ => bail!("invalid voice command"),
    }
}
/// Drains phone-approved sends. Called from the daemon tick.
pub(crate) fn drain(st: &mut State, ep: &Endpoint, state: &Shared) {
    for token in std::mem::take(&mut st.voice.outbox) {
        let (ep, s) = (ep.clone(), state.clone());
        tokio::spawn(async move {
            let ok = tokio::time::timeout(Duration::from_secs(25), send(&ep, &s, &token)).await.is_ok_and(|r| r.is_ok());
            let note = if ok { "Voice reply sent." } else { "Voice reply not sent. Open Kinlink on your PC." };
            s.lock().unwrap().phone.note(note.into(), None);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_guide_reports_what_is_there() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (bin, profile) = (dir.path().join("it's $here"), dir.path().join("me"));
        fs::create_dir_all(bin.join("models"))?;
        fs::create_dir_all(profile.join("models"))?;
        let see = || guide(bin.as_os_str(), &profile);
        let v = see();
        assert!(["server", "ffmpeg", "model", "command"].iter().all(|k| v[k].is_null()));
        fs::write(bin.join("whisper-server.exe"), "")?;
        fs::write(bin.join("models").join("ggml-small.en.bin"), "")?;
        let v = see();
        assert!(v["server"].is_string() && v["model"].is_null() && v["englishOnly"] == true && v["command"].is_null());
        fs::write(profile.join("models").join("ggml-medium.bin"), "")?;
        fs::write(bin.join("models").join("ggml-small.bin"), "")?;
        fs::write(bin.join("ffmpeg.exe"), "")?;
        let v = see();
        assert!(v["ffmpeg"].is_string() && v["englishOnly"] == false);
        let cmd = v["command"].as_str().unwrap();
        assert!(cmd.contains("it''s $here") && cmd.contains("ggml-small.bin") && cmd.ends_with("' --convert --port 8178"), "{cmd}");
        println!("PASS transcriber guide: finds server, model and ffmpeg, warns on English-only models, runs nothing");
        Ok(())
    }
    #[test]
    fn transcripts_are_plain_bounded_text() {
        assert_eq!(clean("pay \u{202e}now\u{200b}\u{0007}  please\n\n ok"), "pay now please ok");
        assert_eq!(clean(&"a".repeat(5000)).chars().count(), MAX_TEXT);
        assert_eq!(script("سأكون في المكتبة at six"), "ar");
        assert_eq!(script("see you at six"), "en");
    }
    /// The page waits for this. It took over four seconds with both usual ports closed.
    #[tokio::test]
    async fn nobody_waits_long_for_a_server_that_is_not_there() {
        let begun = std::time::Instant::now();
        assert!(!listens("http://127.0.0.1:9").await && !listens("nonsense").await);
        assert!(begun.elapsed() < std::time::Duration::from_secs(1));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        assert!(listens(&format!("http://{}", l.local_addr().unwrap())).await);
    }
}
