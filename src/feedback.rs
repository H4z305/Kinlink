//! Feedback button: a tester's bug report or idea travels to a paired friend (the owner) as a
//! privacy-scrubbed item that is held for preview first. The receiver stores plain text only.
use super::*;
use regex::Regex;

pub(crate) const TEXT: usize = 4000;
/// Base64 characters. Keeps a whole envelope under the 64 KiB frame cap.
pub(crate) const SHOT: usize = 52000;
const HOLD: u64 = 600;

#[derive(Default)]
pub(crate) struct Hold {
    drafts: HashMap<String, Draft>,
    /// Drafts the phone released; the daemon tick sends them.
    pub(crate) outbox: Vec<String>,
}
struct Draft {
    peer: String,
    text: String,
    shot: Option<String>,
    at: u64,
}

fn rules() -> &'static [(&'static str, Regex)] {
    static RULES: std::sync::OnceLock<Vec<(&str, Regex)>> = std::sync::OnceLock::new();
    RULES.get_or_init(|| {
        [
            ("invite", r"kinlink://invite/[0-9A-Za-z]+"),
            ("token", r"\b\d{6,}:[A-Za-z0-9_-]{20,}\b"),
            ("key", r"\b(?:sk|ghp|gho|xox[a-z])[-_][A-Za-z0-9_-]{16,}"),
            ("email", r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+"),
            ("url", r"(?i)\bhttps?://\S+"),
            (
                "path",
                r"(?i)\b[a-z]:\\[^\s]*|\\\\[^\s]+|(?:/home|/Users|/root)/[^\s]*",
            ),
            ("address", r"\b\d{1,3}(?:\.\d{1,3}){3}\b"),
            ("id", r"(?i)\b[0-9a-f]{24,}\b"),
        ]
        .into_iter()
        .map(|(k, r)| (k, Regex::new(r).unwrap()))
        .collect()
    })
}
/// Removes direction controls and personal markers. Returns the clean text and what kinds were removed.
pub(crate) fn scrub(input: &str) -> (String, Vec<&'static str>) {
    let mut out: String = input.chars().filter(|c| !review::smuggled(*c)).collect();
    let mut hit = vec![];
    for (label, re) in rules() {
        if re.is_match(&out) {
            hit.push(*label);
            out = re.replace_all(&out, "[removed]").into_owned();
        }
    }
    let out = out
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n");
    let mut out = out.trim().to_owned();
    out.truncate(out.floor_char_boundary(TEXT));
    (out, hit)
}
/// A bare structural check of a base64 PNG: signature, sane IHDR and a chunk walk that reaches IEND.
/// Nothing is decoded here, while a friend waits and holds the state. That happens when the owner asks to see it.
pub(crate) fn check_png(b64: &str) -> Result<usize> {
    ensure!(
        b64.len() <= SHOT && b64.len().is_multiple_of(4),
        "picture too large"
    );
    let raw = b64_decode(b64)?;
    ensure!(
        raw.len() > 40 && raw[..8] == [0x89, b'P', b'N', b'G', 13, 10, 26, 10],
        "not a PNG"
    );
    let (mut at, mut ihdr) = (8usize, false);
    loop {
        ensure!(at + 12 <= raw.len(), "truncated PNG");
        let len = u32::from_be_bytes(raw[at..at + 4].try_into()?) as usize;
        let kind = &raw[at + 4..at + 8];
        ensure!(len <= raw.len() && at + 12 + len <= raw.len(), "bad chunk");
        match kind {
            b"IHDR" => {
                ensure!(at == 8 && len == 13, "bad header");
                let w = u32::from_be_bytes(raw[at + 8..at + 12].try_into()?);
                let h = u32::from_be_bytes(raw[at + 12..at + 16].try_into()?);
                ensure!(
                    (1..=1600).contains(&w) && (1..=1200).contains(&h),
                    "picture size"
                );
                ihdr = true;
            }
            b"IDAT" | b"PLTE" | b"tRNS" | b"gAMA" | b"sRGB" | b"pHYs" => ensure!(ihdr),
            b"IEND" => {
                ensure!(ihdr && at + 12 == raw.len(), "trailing data");
                return Ok(raw.len());
            }
            _ => bail!("unexpected chunk"),
        }
        at += 12 + len;
    }
}
fn b64_decode(s: &str) -> Result<Vec<u8>> {
    let val = |c: u8| -> Result<u32> {
        Ok(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => bail!("bad base64"),
        } as u32)
    };
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    for q in b.chunks(4) {
        let pad = q.iter().filter(|c| **c == b'=').count();
        ensure!(
            q.len() == 4 && pad <= 2 && q[..4 - pad].iter().all(|c| *c != b'='),
            "bad base64"
        );
        let n = q[..4 - pad]
            .iter()
            .try_fold(0u32, |n, c| Ok::<_, anyhow::Error>(n << 6 | val(*c)?))?
            << (6 * pad);
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
    }
    Ok(out)
}

impl State {
    fn active_peers(&self) -> Vec<String> {
        self.peers
            .iter()
            .filter(|(_, p)| p.real())
            .map(|(i, _)| i.clone())
            .collect()
    }
    /// The friend feedback goes to: the one named, else the saved choice, else the only active friend.
    /// Beta builds pin it to the developer's endpoint (KINLINK_FEEDBACK_TO at build time): always them, never anyone else.
    fn feedback_target(&self, name: &str) -> Result<String> {
        self.feedback_peer(option_env!("KINLINK_FEEDBACK_TO"), name)
    }
    fn feedback_peer(&self, pin: Option<&str>, name: &str) -> Result<String> {
        if let Some(dev) = pin.filter(|d| !d.is_empty()) {
            ensure!(
                self.peers.get(dev).is_some_and(|p| !p.revoked),
                "feedback goes to the Kinlink developer: pair with them first"
            );
            return Ok(dev.to_string());
        }
        if !name.is_empty() {
            return self.resolve(name);
        }
        if !self.config.settings.feedback_to.is_empty() {
            return self.resolve(&self.config.settings.feedback_to);
        }
        match self.active_peers().as_slice() {
            [only] => Ok(only.clone()),
            _ => bail!("choose a recipient"),
        }
    }
    fn hold_feedback(
        &mut self,
        name: &str,
        raw: &str,
        shot: Option<&str>,
    ) -> Result<(String, Value)> {
        ensure!(self.charge("fbdraft".into(), 6), "slow down");
        let peer = self.feedback_target(name)?;
        let (text, removed) = scrub(raw);
        ensure!(
            text.chars().any(|c| !c.is_whitespace()),
            "write something first"
        );
        let shot_bytes = match shot {
            Some(s) => Some(check_png(s)?),
            None => None,
        };
        self.fb.drafts.retain(|_, d| now() < d.at + HOLD);
        ensure!(self.fb.drafts.len() < 8, "too many drafts");
        let id = hex::encode(&random()[..16]);
        let view = json!({"id":id,"to":self.peers[&peer].alias,"toId":peer,"text":text,"removed":removed,
            "shot":shot.map(media::rebuilt).transpose()?,"shotBytes":shot_bytes});
        self.fb.drafts.insert(
            id.clone(),
            Draft {
                peer,
                text,
                shot: shot.map(String::from),
                at: now(),
            },
        );
        Ok((id, view))
    }
    /// Telegram `/feedback text`: scrub, hold, and show the exact text with Send and Discard buttons.
    pub(crate) fn phone_feedback(&mut self, raw: &str) {
        match self.hold_feedback("", raw, None) {
            Ok((id, v)) => {
                let text = format!(
                    "Send this feedback to {}?\n\n{}",
                    v["to"].as_str().unwrap_or_default(),
                    v["text"].as_str().unwrap_or_default()
                );
                self.phone.note(text, Some(format!("fb:{id}")));
            }
            Err(_) => self.phone.note(
                "Feedback not held. Choose who gets it in the Feedback page, then try again."
                    .into(),
                None,
            ),
        }
    }
    pub(crate) fn phone_feedback_choice(&mut self, id: &str, send: bool) -> bool {
        if send {
            // Like every other release from the phone, it counts toward the owner's daily limit.
            let fresh = self.fb.drafts.contains_key(id) && !self.fb.outbox.iter().any(|o| o == id);
            if !fresh || self.store.phone_accept(now() / 86400, self.config.settings.cap).is_err() {
                return false;
            }
            self.fb.outbox.push(id.into());
            return true;
        }
        self.fb.drafts.remove(id).is_some()
    }
    pub(crate) fn feedback(&mut self, a: &[String]) -> Result<Value> {
        match a.get(1).map(String::as_str) {
            Some("draft") if a.len() == 5 => {
                ensure!(a[2].len() <= 64 && a[3].len() <= 16 * TEXT, "too long");
                Ok(self
                    .hold_feedback(&a[2], &a[3], (!a[4].is_empty()).then_some(a[4].as_str()))?
                    .1)
            }
            Some("discard") if a.len() == 3 => {
                ensure!(self.fb.drafts.remove(&a[2]).is_some(), "unknown draft");
                Ok(json!(true))
            }
            Some("inbox") if a.len() == 2 => self.store.feedback_list(),
            Some("shot") if a.len() == 3 => {
                let raw = self.store.feedback_shot(a[2].parse()?)?;
                Ok(json!(media::rebuilt(raw.as_str().ok_or(anyhow!("no picture"))?)?))
            }
            Some("read") if a.len() == 3 => self.store.feedback_mark(a[2].parse()?, false),
            Some("delete") if a.len() == 3 => self.store.feedback_mark(a[2].parse()?, true),
            _ => bail!("bad feedback command"),
        }
    }
    /// Receiving side, called from the wall after trust and rate checks.
    pub(crate) fn receive_feedback(
        &mut self,
        id: &str,
        text: &str,
        shot: Option<&str>,
    ) -> Result<()> {
        ensure!(
            self.peers[id].trust >= Trust::Friend,
            "feedback needs friend level"
        );
        ensure!(self.charge(format!("fb:{id}"), 3), "feedback rate");
        let (text, _) = scrub(text);
        ensure!(!text.is_empty(), "empty feedback");
        if let Some(s) = shot {
            check_png(s)?;
        }
        self.store.feedback_add(id, &text, shot)?;
        self.news(format!(
            "New feedback from {}. Open Kinlink on your PC.",
            self.peers[id].alias
        ));
        Ok(())
    }
}
/// Releases a held draft once, to the recipient chosen when it was held.
pub(crate) async fn send(ep: &Endpoint, s: &Shared, id: &str) -> Result<Value> {
    let (peer, text, shot) = {
        let mut st = s.lock().unwrap();
        let d = st.fb.drafts.remove(id).ok_or(anyhow!("unknown draft"))?;
        ensure!(now() < d.at + HOLD, "draft expired");
        ensure!(st.charge(format!("fbsend:{}", d.peer), 3), "slow down");
        (d.peer, d.text, d.shot)
    };
    let args = [
        "feedback".into(),
        peer.clone(),
        text,
        shot.unwrap_or_default(),
    ];
    wire::dial(ep, s, &args).await?;
    let st = s.lock().unwrap();
    st.store.record("feedback sent", &peer)?;
    Ok(json!({"sent":true,"to":st.peers[&peer].alias}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scrub_removes_personal_markers_and_direction_controls() {
        let raw = "Crash at C:\\Users\\Someone\\notes.txt, mail me a@b.example, token 123456789:ABCDEFGHIJKLMNOPQRSTUVWXYZ0123 \u{202e}evil http://x.invalid/p 192.168.1.5 kinlink://invite/abcd1234";
        let (clean, hit) = scrub(raw);
        for bad in [
            "Users",
            "a@b.example",
            "ABCDEFGH",
            "\u{202e}",
            "x.invalid",
            "192.168",
            "abcd1234",
        ] {
            assert!(!clean.contains(bad), "{bad} in {clean}");
        }
        assert!(
            ["path", "email", "token", "url", "address", "invite"]
                .iter()
                .all(|k| hit.contains(k))
        );
        assert!(clean.contains("Crash at"));
    }
    #[test]
    fn build_time_pin_wins_and_never_falls_back() -> Result<()> {
        let (home, mut st) = telegram::tests::fixture()?;
        st.config.settings.feedback_to = "Bob".into();
        assert_eq!(st.feedback_peer(None, "")?, "peer");
        assert_eq!(st.feedback_peer(Some(""), "")?, "peer");
        // Pinned to someone who isn't paired: refused, whoever else is named or saved.
        for name in ["", "Bob", "peer"] {
            assert!(st.feedback_peer(Some("dev"), name).is_err());
        }
        let mut dev = st.peers["peer"].clone();
        dev.alias = "Dev".into();
        st.peers.insert("dev".into(), dev);
        for name in ["", "Bob", "peer"] {
            assert_eq!(st.feedback_peer(Some("dev"), name)?, "dev");
        }
        st.peers.get_mut("dev").unwrap().revoked = true;
        assert!(st.feedback_peer(Some("dev"), "Bob").is_err());
        drop(st);
        std::fs::remove_dir_all(home)?;
        println!("PASS feedback pin: only the pinned peer, never a fallback");
        Ok(())
    }
    #[test]
    fn png_check_is_structural() {
        // 1x1 PNG
        let ok = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/q842iQAAAABJRU5ErkJggg==";
        assert!(check_png(ok).is_ok());
        assert!(check_png("AAAA").is_err());
        let bad = ok.replacen("SUhEUg", "SUhFUg", 1);
        assert!(check_png(&bad).is_err());
    }
}
