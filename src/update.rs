//! Signed updates. A manifest names one installer by file name, SHA-256 and size and is signed with
//! the Kinlink update key (Ed25519). The client checks the signature, then that the version is newer
//! than both the installed one and the highest version it has ever verified (no downgrade, no replay
//! of an old signed manifest), then that the downloaded installer matches the signed hash. Nothing
//! is installed here: the window asks the owner to click "Install update".
use super::*;
use ring::{digest, signature};
use std::{fs, process::Command};

/// Version of this build. The release script sets KINLINK_VERSION.
pub const VERSION: &str = match option_env!("KINLINK_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// Public half of the Kinlink update key (the private half stays in %USERPROFILE%\.kinlink-release).
/// Test builds of the installer may embed a throwaway key (KINLINK_PUBKEY_OVERRIDE at build time);
/// release builds never set it.
pub const PUBKEY: &str = match option_env!("KINLINK_PUBKEY_OVERRIDE") {
    Some(k) => k,
    None => "0bb2e08c95868ecfab941716fb3a5630fb4b1aca6d5ea5f6027cd5617448b2c6",
};
const MANIFEST_MAX: usize = 16 * 1024;
const INSTALLER_MAX: u64 = 200 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub v: u8,
    pub version: String,
    pub file: String,
    pub sha256: String,
    pub size: u64,
    pub notes: String,
    pub sig: String,
}
pub fn message(m: &Manifest) -> Vec<u8> {
    format!(
        "kinlink/1 update\n{}\n{}\n{}\n{}\n{}",
        m.version, m.file, m.sha256, m.size, m.notes
    )
    .into_bytes()
}
fn key() -> Result<Vec<u8>> {
    // Debug builds may swap in a throwaway test key. Release builds never read the environment.
    let hexed = if cfg!(debug_assertions) {
        std::env::var("KINLINK_UPDATE_PUBKEY").unwrap_or_else(|_| PUBKEY.into())
    } else {
        PUBKEY.into()
    };
    let k = hex::decode(hexed)?;
    ensure!(k.len() == 32, "no update key in this build");
    Ok(k)
}
pub fn version(v: &str) -> Result<[u64; 3]> {
    let p: Vec<&str> = v.split('.').collect();
    ensure!(
        p.len() == 3
            && p.iter()
                .all(|x| !x.is_empty() && x.len() <= 6 && x.bytes().all(|b| b.is_ascii_digit())),
        "bad version"
    );
    Ok([p[0].parse()?, p[1].parse()?, p[2].parse()?])
}
/// Syntax and signature only.
pub fn verify(raw: &[u8]) -> Result<Manifest> {
    ensure!(raw.len() <= MANIFEST_MAX, "manifest too large");
    let m: Manifest = outside::json(raw)?;
    ensure!(
        m.v == 1 && m.notes.len() <= 600 && !m.notes.chars().any(char::is_control),
        "bad manifest"
    );
    version(&m.version)?;
    ensure!(
        m.file.len() <= 80
            && m.file.ends_with(".exe")
            && m.file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            && !m.file.contains(".."),
        "bad file name"
    );
    ensure!(
        m.sha256.len() == 64
            && hex::decode(&m.sha256).is_ok()
            && m.size > 0
            && m.size <= INSTALLER_MAX,
        "bad hash"
    );
    signature::UnparsedPublicKey::new(&signature::ED25519, key()?)
        .verify(&message(&m), &hex::decode(&m.sig)?)
        .map_err(|_| anyhow!("bad signature"))?;
    Ok(m)
}
/// The offered version must beat the installed one and the highest ever verified.
pub fn judge(m: &Manifest, installed: &str, highest: &str) -> Result<bool> {
    let offered = version(&m.version)?;
    ensure!(offered >= version(highest)?, "downgrade refused");
    Ok(offered > version(installed)?)
}

enum Feed {
    File(PathBuf),
    Https(url::Url),
}
fn feed(s: &str) -> Result<Feed> {
    if let Some(rest) = s.strip_prefix("https://") {
        let u = url::Url::parse(s)?;
        ensure!(
            !rest.is_empty()
                && u.has_host()
                && u.username().is_empty()
                && u.password().is_none()
                && u.query().is_none()
                && u.fragment().is_none()
                && s.len() <= 2048,
            "bad feed URL"
        );
        return Ok(Feed::Https(u));
    }
    let path = match s.strip_prefix("file:///") {
        Some(p) => PathBuf::from(p.replace('/', "\\")),
        None => PathBuf::from(s),
    };
    ensure!(
        path.is_absolute() && s.len() <= 1024,
        "feed must be an https URL or an absolute file path"
    );
    Ok(Feed::File(path))
}
fn sibling(f: &Feed, name: &str) -> Result<Feed> {
    Ok(match f {
        Feed::File(p) => Feed::File(p.with_file_name(name)),
        Feed::Https(u) => Feed::Https(u.join(name)?),
    })
}
/// Copies the feed item to `dest`, never more than `max` bytes. HTTPS goes through the system curl:
/// https only, no credentials, redirects only to https, a hard size cap. GitHub answers a "latest" download
/// with two redirects (to the release, then to its file host), so three leave room for one more.
/// A slow line may take its time; one that stops sending for a minute is given up.
fn fetch(f: &Feed, dest: &Path, max: u64) -> Result<()> {
    match f {
        Feed::File(p) => {
            ensure!(
                p.is_file() && p.metadata()?.len() <= max,
                "feed item missing or too large"
            );
            fs::copy(p, dest)?;
        }
        Feed::Https(u) => {
            let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default())
                .join(r"System32\curl.exe");
            let mut cmd = Command::new(curl);
            // Tests serve the feed from this PC with a throwaway certificate. Release builds have no such door.
            #[cfg(debug_assertions)]
            if let Some(ca) = std::env::var_os("KINLINK_TEST_FEED_CA") {
                cmd.arg("--cacert").arg(ca).args(["--ssl-no-revoke", "--connect-to", "::127.0.0.1:"]);
            }
            let ok = cmd
                .args([
                    "--silent",
                    "--show-error",
                    "--fail",
                    "--location",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                ])
                .args([
                    "--max-redirs",
                    "3",
                    "--connect-timeout",
                    "20",
                    "--speed-limit",
                    "500",
                    "--speed-time",
                    "60",
                    "--max-time",
                    "3600",
                    "--max-filesize",
                    &max.to_string(),
                    "--output",
                ])
                .arg(dest)
                .arg(u.as_str())
                .stdin(std::process::Stdio::null())
                .status()?
                .success();
            // Older versions of curl only honour the size cap when the server announces a length.
            let fits = ok && dest.metadata().is_ok_and(|m| m.len() <= max);
            if !fits {
                let _ = fs::remove_file(dest);
            }
            ensure!(fits, "download failed");
        }
    }
    Ok(())
}
fn state_path(home: &Path) -> PathBuf {
    home.join("update.json")
}
/// A public build reads one feed, the one it was built with. A friends' build before it may have left another address
/// in the profile, and that one must not be asked again.
fn only_feed() -> Option<&'static str> {
    const PUBLIC: bool = set(option_env!("KINLINK_REPO_URL")) && !BETA;
    PUBLIC.then(|| option_env!("KINLINK_FEED_URL").unwrap_or_default())
}
fn state(home: &Path) -> Value {
    let stored = fs::read(state_path(home)).ok().and_then(|b| outside::json(&b).ok());
    settled(stored, only_feed(), option_env!("KINLINK_FEED_URL").unwrap_or_default())
}
pub(crate) fn settled(stored: Option<Value>, only: Option<&str>, built_in: &str) -> Value {
    let mut s = stored.filter(Value::is_object).unwrap_or_else(|| json!({"feed":built_in}));
    if let Some(feed) = only {
        s["feed"] = json!(feed);
    }
    s
}
fn save(home: &Path, v: &Value) -> Result<()> {
    let tmp = home.join("update.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    fs::rename(tmp, state_path(home))?;
    Ok(())
}
pub fn status(home: &Path) -> Value {
    let s = state(home);
    json!({"version":VERSION,"fixed":only_feed().is_some(),"feed":s["feed"].as_str().unwrap_or_default(),"highest":s["highest"],
        "auto":s["auto"] != false,"checkedAt":s["checkedAt"],"waiting":pending(home)})
}
pub fn set_auto(home: &Path, on: bool) -> Result<Value> {
    let mut s = state(home);
    s["auto"] = json!(on);
    save(home, &s)?;
    Ok(status(home))
}
/// The only thing Kinlink contacts by itself: once a day it reads the update feed, unless the owner turned that off.
/// `ready` is false until the owner has chosen how friends reach this PC. It never downloads or installs.
pub async fn daily(home: &Path, ready: bool) -> bool {
    let s = state(home);
    let due = s["checkedAt"].as_u64().is_none_or(|t| now().saturating_sub(t) >= 86400 || t > now());
    if !ready || s["auto"] == false || s["feed"].as_str().is_none_or(str::is_empty) || !due {
        return false;
    }
    // Written first, so a feed that is down is not asked again every hour.
    let mut next = s;
    next["checkedAt"] = json!(now());
    if save(home, &next).is_err() {
        return false;
    }
    let _ = check(home, VERSION).await;
    true
}
/// The newest version already verified against the update key, when it is newer than this build.
pub(crate) fn pending(home: &Path) -> Option<String> {
    let v = state(home)["highest"].as_str()?.to_owned();
    (version(&v).ok()? > version(VERSION).ok()?).then_some(v)
}
pub fn set_feed(home: &Path, value: &str) -> Result<Value> {
    ensure!(only_feed().is_none(), "this build has one feed");
    if !value.is_empty() {
        feed(value)?;
    }
    let mut s = state(home);
    s["feed"] = json!(value);
    save(home, &s)?;
    Ok(status(home))
}
/// Reads the manifest, verifies it and records the highest verified version.
/// Returns {"available":bool,...}; refusals come back as errors with a short reason.
pub async fn check(home: &Path, installed: &str) -> Result<Value> {
    let s = state(home);
    let f = feed(
        s["feed"]
            .as_str()
            .filter(|f| !f.is_empty())
            .ok_or(anyhow!("no update feed set"))?,
    )?;
    let raw = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
        let tmp =
            std::env::temp_dir().join(format!("kinlink-feed-{}", hex::encode(&random()[..8])));
        let r = fetch(&f, &tmp, MANIFEST_MAX as u64).and_then(|_| Ok(fs::read(&tmp)?));
        let _ = fs::remove_file(&tmp);
        r
    })
    .await??;
    let m = verify(&raw)?;
    let newer = judge(&m, installed, s["highest"].as_str().unwrap_or("0.0.0"))?;
    let mut next = s;
    next["highest"] = json!(m.version);
    save(home, &next)?;
    Ok(
        json!({"available":newer,"version":m.version,"notes":m.notes,"size":m.size,"current":installed}),
    )
}
/// Downloads the installer for the current feed manifest into `<home>/update/` and checks it
/// against the signed hash and size. Returns the installer path.
pub async fn download(home: &Path, installed: &str) -> Result<PathBuf> {
    let s = state(home);
    let f = feed(
        s["feed"]
            .as_str()
            .filter(|f| !f.is_empty())
            .ok_or(anyhow!("no update feed set"))?,
    )?;
    let dir = home.join("update");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    let (h, d) = (home.to_owned(), dir.clone());
    let installed = installed.to_owned();
    tokio::task::spawn_blocking(move || -> Result<PathBuf> {
        let tmp = d.join("manifest.json");
        fetch(&f, &tmp, MANIFEST_MAX as u64)?;
        let m = verify(&fs::read(&tmp)?)?;
        ensure!(
            judge(
                &m,
                &installed,
                state(&h)["highest"].as_str().unwrap_or("0.0.0")
            )?,
            "no newer version"
        );
        let target = d.join(&m.file);
        fetch(&sibling(&f, &m.file)?, &target, INSTALLER_MAX)?;
        let bytes = fs::read(&target)?;
        let ok = bytes.len() as u64 == m.size
            && hex::encode(digest::digest(&digest::SHA256, &bytes)) == m.sha256;
        if !ok {
            let _ = fs::remove_file(&target);
            bail!("installer does not match the signed hash");
        }
        Ok(target)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand,
        signature::{Ed25519KeyPair, KeyPair},
    };
    fn pair() -> &'static Ed25519KeyPair {
        static PAIR: std::sync::OnceLock<Ed25519KeyPair> = std::sync::OnceLock::new();
        PAIR.get_or_init(|| {
            let p = Ed25519KeyPair::from_pkcs8(
                Ed25519KeyPair::generate_pkcs8(&rand::SystemRandom::new())
                    .unwrap()
                    .as_ref(),
            )
            .unwrap();
            // SAFETY: set once, before any test reads it.
            unsafe {
                std::env::set_var(
                    "KINLINK_UPDATE_PUBKEY",
                    hex::encode(p.public_key().as_ref()),
                )
            };
            p
        })
    }
    fn manifest(pair: &Ed25519KeyPair, version: &str, file: &str, bytes: &[u8]) -> Manifest {
        let mut m = Manifest {
            v: 1,
            version: version.into(),
            file: file.into(),
            sha256: hex::encode(digest::digest(&digest::SHA256, bytes)),
            size: bytes.len() as u64,
            notes: "notes".into(),
            sig: String::new(),
        };
        m.sig = hex::encode(pair.sign(&message(&m)).as_ref());
        m
    }
    fn signed(pair: &Ed25519KeyPair, version: &str) -> Vec<u8> {
        serde_json::to_vec(&manifest(pair, version, "Kinlink-setup.exe", b"0123456789")).unwrap()
    }
    #[test]
    fn signature_version_and_downgrade_rules() {
        let pair = pair();
        let other = Ed25519KeyPair::from_pkcs8(
            Ed25519KeyPair::generate_pkcs8(&rand::SystemRandom::new())
                .unwrap()
                .as_ref(),
        )
        .unwrap();
        let good = verify(&signed(pair, "0.5.1")).unwrap();
        assert!(judge(&good, "0.5.0", "0.5.0").unwrap());
        assert!(
            !judge(&good, "0.5.1", "0.5.1").unwrap(),
            "same version is not an update"
        );
        assert!(
            judge(&good, "0.5.0", "0.6.0").is_err(),
            "older than the highest verified"
        );
        assert!(
            judge(&verify(&signed(pair, "0.4.9")).unwrap(), "0.5.0", "0.0.0").is_ok_and(|n| !n)
        );
        assert!(verify(&signed(&other, "0.5.1")).is_err(), "wrong key");
        let mut v: Value = outside::json(&signed(pair, "0.5.1")).unwrap();
        v["version"] = json!("9.9.9");
        assert!(
            verify(&serde_json::to_vec(&v).unwrap()).is_err(),
            "edited manifest"
        );
        v = outside::json(&signed(pair, "0.5.1")).unwrap();
        v["file"] = json!("..\\evil.exe");
        assert!(verify(&serde_json::to_vec(&v).unwrap()).is_err());
        assert!(
            version("1.2").is_err()
                && version("1.2.x").is_err()
                && version("10.0.1").unwrap() > version("9.9.9").unwrap() && version("0.10.0").unwrap() > version("0.9.0").unwrap()
        );
    }
    #[tokio::test]
    async fn the_daily_look_waits_for_a_choice_and_can_be_turned_off() {
        let home = std::env::temp_dir().join(format!("kinlink-daily-{}", hex::encode(&random()[..8])));
        fs::create_dir_all(&home).unwrap();
        assert!(!daily(&home, true).await, "no feed in this build, nothing to ask");
        set_feed(&home, home.join("latest.json").to_str().unwrap()).unwrap();
        assert!(!daily(&home, false).await, "no choice yet");
        set_auto(&home, false).unwrap();
        assert!(!daily(&home, true).await, "turned off");
        assert_eq!(set_auto(&home, true).unwrap()["auto"], true);
        assert!(daily(&home, true).await);
        assert!(!daily(&home, true).await, "once a day, also when the feed did not answer");
        fs::remove_dir_all(home).unwrap();
    }
    #[tokio::test]
    async fn download_checks_the_signed_hash_and_refuses_downgrades() {
        let pair = pair();
        let tmp = std::env::temp_dir().join(format!("kinlink-upd-{}", hex::encode(&random()[..8])));
        let (feed_dir, home) = (tmp.join("feed"), tmp.join("home"));
        fs::create_dir_all(&feed_dir).unwrap();
        fs::create_dir_all(&home).unwrap();
        let installer = b"pretend installer bytes";
        let write = |version: &str, bytes: &[u8], listed: &[u8]| {
            fs::write(feed_dir.join("Kinlink-setup.exe"), bytes).unwrap();
            let m = manifest(pair, version, "Kinlink-setup.exe", listed);
            fs::write(
                feed_dir.join("latest.json"),
                serde_json::to_vec(&m).unwrap(),
            )
            .unwrap();
        };
        set_feed(&home, feed_dir.join("latest.json").to_str().unwrap()).unwrap();
        write("0.5.1", installer, installer);
        assert_eq!(check(&home, "0.5.0").await.unwrap()["available"], true);
        let path = download(&home, "0.5.0").await.unwrap();
        assert_eq!(fs::read(&path).unwrap(), installer);
        write("0.5.1", b"pretend installer bytez", installer);
        assert!(
            download(&home, "0.5.0").await.is_err(),
            "tampered installer"
        );
        assert!(
            !home.join("update").join("Kinlink-setup.exe").exists(),
            "tampered file removed"
        );
        write("0.4.9", installer, installer);
        assert!(
            check(&home, "0.5.0").await.is_err(),
            "older than the highest verified version"
        );
        assert!(download(&home, "0.5.0").await.is_err());
        fs::remove_dir_all(tmp).unwrap();
    }
    /// GitHub's way of serving "latest", from a stub on this PC. scripts/verify-v1-public.ps1 starts it.
    #[tokio::test]
    #[ignore = "needs scripts/feed-stub.mjs"]
    async fn github_redirects_are_followed_within_limits() {
        let pair = pair();
        let dir = PathBuf::from(std::env::var("KINLINK_TEST_FEED_DIR").unwrap());
        let port = std::env::var("KINLINK_TEST_FEED_PORT").unwrap();
        let home = dir.join("home");
        fs::create_dir_all(&home).unwrap();
        let installer = b"pretend installer from the release page";
        fs::write(dir.join("Kinlink-9.0.0-setup.exe"), installer).unwrap();
        let m = manifest(pair, "9.0.0", "Kinlink-9.0.0-setup.exe", installer);
        fs::write(dir.join("latest.json"), serde_json::to_vec(&m).unwrap()).unwrap();
        let at = |path: &str| format!("https://github.example.test:{port}/{path}/latest.json");
        set_feed(&home, &at("good/releases/latest/download")).unwrap();
        assert_eq!(check(&home, "0.7.0").await.unwrap()["available"], true);
        assert_eq!(fs::read(download(&home, "0.7.0").await.unwrap()).unwrap(), installer);
        // Three redirects are the limit; a fourth, plain HTTP and an endless answer are refused.
        set_feed(&home, &at("loop/2")).unwrap();
        assert!(check(&home, "0.7.0").await.is_ok());
        for bad in ["loop/3", "plain", "big", "missing"] {
            set_feed(&home, &at(bad)).unwrap();
            assert_eq!(check(&home, "0.7.0").await.unwrap_err().to_string(), "download failed", "{bad}");
        }
        // Without the test certificate the same address is not trusted.
        let ca = std::env::var_os("KINLINK_TEST_FEED_CA").unwrap();
        // SAFETY: this ignored test runs alone.
        unsafe { std::env::remove_var("KINLINK_TEST_FEED_CA") };
        set_feed(&home, &at("good/releases/latest/download")).unwrap();
        assert!(check(&home, "0.7.0").await.is_err());
        unsafe { std::env::set_var("KINLINK_TEST_FEED_CA", ca) };
    }
    /// The manifest of 0.6.1, exactly as published to the friends' beta: 0.7.0 must stay readable by it, so the
    /// fields and the signed text cannot change.
    #[test]
    fn manifest_format_of_0_6_1_is_frozen() {
        let m = manifest(pair(), "0.7.0", "Kinlink-0.7.0-setup.exe", b"x");
        let v = serde_json::to_value(&m).unwrap();
        let keys: Vec<_> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys.iter().copied().collect::<std::collections::BTreeSet<_>>(), ["file", "notes", "sha256", "sig", "size", "v", "version"].into());
        assert_eq!(message(&m), format!("kinlink/1 update\n0.7.0\nKinlink-0.7.0-setup.exe\n{}\n1\nnotes", m.sha256).into_bytes());
        assert!(judge(&m, "0.6.1", "0.6.1").unwrap());
    }
}
