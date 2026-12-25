use super::*;
use chrono::{Local, Timelike};
use std::fs;

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Presence {
    #[default]
    Available,
    Busy,
    Away,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    #[serde(default)]
    pub social: social::Preferences,
    #[serde(default = "routine_days")]
    pub routine_days: u64,
    pub status: Presence,
    #[serde(default)]
    pub status_label: String,
    pub back: String,
    pub notify: bool,
    pub digest: bool,
    pub rate: u32,
    pub quiet_start: String,
    pub quiet_end: String,
    pub cap: u32,
    pub tray: bool,
    pub hide: bool,
    /// Start Kinlink with Windows. Off unless the owner turns it on in Settings.
    #[serde(default)]
    pub autostart: bool,
    /// Friend that receives feedback from the Feedback page and from Telegram.
    #[serde(default)]
    pub feedback_to: String,
    /// "Show Kinlink in Elauncher". Off means `tile` gives status and a count, no names.
    #[serde(default)]
    pub elauncher: bool,
    #[serde(default)]
    pub prayer: prayer::Prayer,
    /// Local .ics file for busy times, or empty.
    #[serde(default)]
    pub calendar: String,
}
fn routine_days() -> u64 {
    7
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            social: Default::default(),
            routine_days: routine_days(),
            status: Presence::Available,
            status_label: String::new(),
            back: String::new(),
            notify: true,
            digest: false,
            rate: 3,
            quiet_start: String::new(),
            quiet_end: String::new(),
            cap: 10,
            tray: true,
            hide: true,
            autostart: false,
            feedback_to: String::new(),
            elauncher: false,
            prayer: Default::default(),
            calendar: String::new(),
        }
    }
}
pub(super) fn clock(s: &str) -> Result<()> {
    ensure!(
        s.len() == 5
            && s.as_bytes()[2] == b':'
            && s.bytes()
                .enumerate()
                .all(|(i, b)| i == 2 || b.is_ascii_digit())
            && &s[..2] < "24"
            && &s[3..] < "60",
        "expected HH:MM"
    );
    Ok(())
}
pub(super) fn preset(s: &str) -> Result<String> {
    let t = Local::now();
    Ok(match s {
        "30" | "60" => (t + chrono::Duration::minutes(s.parse()?))
            .format("%H:%M")
            .to_string(),
        "tonight" => {
            if t.hour() < 21 {
                "21:00".into()
            } else {
                "23:59".into()
            }
        }
        "tomorrow" => "09:00".into(),
        "" => String::new(),
        _ => {
            clock(s)?;
            s.into()
        }
    })
}
impl Settings {
    pub fn quiet(&self) -> bool {
        let (a, b) = (&self.quiet_start, &self.quiet_end);
        let t = Local::now().format("%H:%M").to_string();
        if a > b {
            &t >= a || &t < b
        } else {
            &t >= a && &t < b
        }
    }
    pub(super) fn validate(&self) -> Result<()> {
        if !self.status_label.is_empty() {
            ensure!(self.status == Presence::Busy && bundle::label(&self.status_label)? == self.status_label);
        }
        ensure!(self.social.volume <= 100);
        ensure!((1..=3650).contains(&self.routine_days));
        ensure!((1..=60).contains(&self.rate) && self.cap <= 100);
        ensure!(self.feedback_to.len() <= 64);
        self.prayer.validate()?;
        if !self.calendar.is_empty() {
            calendar::path(&self.calendar)?;
        }
        if !self.back.is_empty() {
            ensure!(self.status != Presence::Available);
            clock(&self.back)?
        }
        if !self.quiet_start.is_empty() || !self.quiet_end.is_empty() {
            clock(&self.quiet_start)?;
            clock(&self.quiet_end)?;
            ensure!(self.quiet_start != self.quiet_end)
        }
        Ok(())
    }
}
impl State {
    /// What friends and the tile see now. The owner's own choice always wins. While they are Available, a
    /// prayer window shows as Away and a calendar event as Busy, back at the first moment free of both.
    /// Only the word and the time leave this function, never the reason.
    pub(super) fn availability(&self) -> (Presence, String) {
        let s = &self.config.settings;
        if s.status != Presence::Available {
            return (s.status, s.back.clone());
        }
        let t = now();
        let status = match (s.prayer.held(t), self.calendar.busy(t)) {
            (Some(_), _) => Presence::Away,
            (None, Some(_)) => Presence::Busy,
            (None, None) => return (Presence::Available, String::new()),
        };
        let mut end = t;
        while let Some(next) = s.prayer.held(end).max(self.calendar.busy(end))
            && end < t + 86400
        {
            end = next;
        }
        // A clock time says nothing useful a day or more ahead. The exact minute of a prayer would name the city, so
        // it is rounded up to the next quarter of an hour, which also means nobody is early.
        let back = chrono::DateTime::from_timestamp(end.div_ceil(900) as i64 * 900, 0)
            .filter(|_| end < t + 86400)
            .map_or(String::new(), |t| t.with_timezone(&Local).format("%H:%M").to_string());
        (status, back)
    }
    fn persist(&mut self, next: Config) -> Result<()> {
        let tmp = self.home.join("settings.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&next)?)?;
        fs::rename(tmp, self.home.join("config.json"))?;
        self.config = next;
        Ok(())
    }
    pub fn presence(&mut self, status: Presence, back: String) -> Result<()> {
        let mut next = self.config.clone();
        next.settings.status = status;
        next.settings.status_label.clear();
        next.settings.back = back;
        next.settings.validate()?;
        self.persist(next)
    }
    pub fn settings(&mut self, a: &[String]) -> Result<Value> {
        match a[0].as_str() {
            "availability" if (2..=3).contains(&a.len()) => self.presence(
                serde_json::from_value(json!(a[1]))?,
                preset(a.get(2).map_or("", String::as_str))?,
            )?,
            "availability" if a.len() == 1 => {}
            "settings" if a.len() == 3 => {
                let mut next = self.config.clone();
                next.settings = outside::text(&a[1])?;
                next.settings.validate()?;
                let days: u64 = a[2].parse()?;
                ensure!((1..=3650).contains(&days));
                next.retention_seconds = days * 86400;
                self.persist(next)?;
                self.store.ttl = self.config.retention_seconds;
                self.store.routine_ttl = self.config.settings.routine_days * 86400;
                self.store.purge()?;
            }
            "settings" if a.len() == 1 => {}
            _ => bail!("bad settings"),
        }
        let (status, back) = self.availability();
        Ok(
            json!({"now":{"status":status,"back":back},"calendar":self.calendar.view(),"prefs":self.config.settings,"days":self.config.retention_seconds.div_ceil(86400),"relay":self.config.relay,"home":self.home}),
        )
    }
}
/// Plain HTTP is accepted only for a private-LAN or loopback IP literal, such as a home relay.
fn lan_http(u: &url::Url) -> bool {
    use url::Host;
    u.scheme() == "http"
        && match u.host() {
            Some(Host::Ipv4(a)) => a.is_private() || a.is_loopback(),
            Some(Host::Ipv6(a)) => a.is_loopback(),
            _ => false,
        }
}
/// A relay address the owner may use: HTTPS without credentials, query or fragment, or plain HTTP inside the LAN.
pub(super) fn relay_url(v: &str) -> Result<url::Url> {
    let u = url::Url::parse(v)?;
    ensure!(
        (v.starts_with("https://") || lan_http(&u))
            && u.has_host()
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
            && !v.contains('@')
            && v.len() <= 2048,
        "invalid relay"
    );
    Ok(u)
}
/// The page's words for a choice, as config.json has it, and an own relay that has to wait.
pub(super) fn wanted(args: &[String]) -> Result<(String, Option<String>)> {
    Ok(match args {
        [m] if m == "disabled" || m == "lan" => (m.clone(), None),
        // An own relay chosen before the first pairing waits, as it does when chosen during setup.
        [m, v] if m == "later" => ("disabled".into(), Some(relay_url(v)?.to_string())),
        [m, c] if m == "n0" && c == "opt-in" => (m.clone(), None),
        [m, v] if m == "private" => (format!("self_hosted({})", relay_url(v)?), None),
        _ => bail!("invalid relay"),
    })
}
/// The owner's own choice, made in Settings or by "Make my relay". It stays, whatever becomes of an open pairing.
pub(super) async fn restart(s: &Shared, args: &[String]) -> Result<Value> {
    let (relay, pending) = wanted(&args[1..])?;
    ensure!(!relay.starts_with("self_hosted(") || s.lock().unwrap().peers.values().any(Peer::real), "pair first");
    let ready = pending.is_none();
    switch(s, relay.clone(), pending).await?;
    s.lock().unwrap().keep_choice()?;
    Ok(json!({"relay":relay,"ready":ready}))
}
/// Moves this PC to `relay`, in the words of config.json. `pending` is an own relay that waits for the first pairing.
pub(super) async fn switch(s: &Shared, relay: String, pending: Option<String>) -> Result<()> {
    let (mut cfg, home, old) = {
        let st = s.lock().unwrap();
        (st.config.clone(), st.home.clone(), st.config.relay.clone())
    };
    cfg.relay = relay;
    if old != cfg.relay {
        let key = SecretKey::from_bytes(&storage::key(&home, "identity.key")?);
        let ep = match wire::bind(&cfg, key.clone(), true).await {
            // The port may still be in use, also by the connection that is about to end. Any other one does as well.
            Err(_) if cfg.port != 0 => {
                cfg.port = 0;
                wire::bind(&cfg, key, true).await?
            }
            ep => ep?,
        };
        let previous = {
            let mut st = s.lock().unwrap();
            ensure!(st.config.relay == old);
            let mut next = st.config.clone();
            next.relay = cfg.relay.clone();
            if next.relay == "n0" {
                fs::write(home.join("desktop-n0-consent"), b"opt-in")?;
            }
            if matches!(next.relay.as_str(), "disabled" | "lan") {
                next.port = ep.bound_sockets()[0].port();
            }
            st.persist(next)?;
            st.links.clear();
            st.endpoints.as_ref().unwrap().send_replace(ep)
        };
        previous.close().await;
    }
    reach::set_pending(&home, pending.as_deref())
}
#[cfg(test)]
mod tests {
    use super::lan_http;
    #[test]
    fn plain_http_only_for_private_ips() {
        for ok in [
            "http://10.0.0.1:33440/",
            "http://10.0.0.2/",
            "http://127.0.0.1:1/",
        ] {
            assert!(lan_http(&url::Url::parse(ok).unwrap()), "{ok}");
        }
        for bad in [
            "http://8.8.8.8/",
            "http://relay.example.com/",
            "http://localhost/",
            "https://10.0.0.1/",
            "http://[2001:db8::1]/",
        ] {
            assert!(!lan_http(&url::Url::parse(bad).unwrap()), "{bad}");
        }
    }
}
