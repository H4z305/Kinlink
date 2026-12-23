use super::*;
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    thread,
};

const IMAGE_SHA256: &str = "84105d6371d33f9b128fce2429926dd5892c64d0fff11be87d4e7211e3d1ecbe";
fn wsl() -> Command {
    let mut c = Command::new(r"C:\Windows\System32\wsl.exe");
    c.creation_flags(0x08000000)
        .env_remove("WSLENV")
        .current_dir(r"C:\Windows\System32")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c
}
pub struct Wsl {
    name: String,
    owned: bool,
    staged: bool,
}
impl Wsl {
    pub fn create() -> Result<Self> {
        let exe = std::env::current_exe()?;
        // Cargo decides how deep test binaries sit, so tests look upwards. The digest below still decides.
        let image = exe
            .ancestors()
            .skip(1)
            .take(if cfg!(test) { 6 } else { 1 })
            .map(|dir| dir.join("kinlink-box.tar"))
            .find(|path| path.is_file())
            .ok_or_else(|| anyhow!("sandbox image not found"))?;
        use std::os::windows::fs::OpenOptionsExt;
        let mut handle = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&image)?;
        let mut bytes = Vec::new();
        Read::by_ref(&mut handle)
            .take(32 << 20)
            .read_to_end(&mut bytes)?;
        ensure!(
            handle.metadata()?.len() == bytes.len() as u64
                && hex::encode(ring::digest::digest(&ring::digest::SHA256, &bytes)) == IMAGE_SHA256,
            "unverified image"
        );
        Self::import(&image, false)
    }
    fn import(image: &Path, staged: bool) -> Result<Self> {
        let name = format!("Kinlink-{}", nonce()?);
        let dir = std::env::temp_dir().join(&name);
        std::fs::create_dir(&dir)?;
        let ok = wsl()
            .args(["--import", &name])
            .arg(&dir)
            .arg(image)
            .args(["--version", "2"])
            .status()?;
        if !ok.success() {
            let _ = std::fs::remove_dir(dir);
            bail!("WSL2 import failed")
        }
        Ok(Self {
            name,
            owned: true,
            staged,
        })
    }
    fn stop(&self) -> Result<()> {
        ensure!(
            wsl().args(["--terminate", &self.name]).status()?.success(),
            "terminate failed"
        );
        Ok(())
    }
}
impl Provider for Wsl {
    fn run(&mut self, files: &Tree, command: &str, read: &str, lease: &Lease) -> Result<String> {
        lease.check()?;
        let input = serde_json::to_vec(
            &json!({"files":(!self.staged).then_some(files),"command":command,"read":read}),
        )?;
        ensure!(input.len() < 2 << 20);
        let mut child = wsl()
            .args([
                "-d", &self.name, "-u", "root", "--cd", "/", "--exec", "/guard",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().unwrap();
        let writer = thread::spawn(move || stdin.write_all(&input));
        let stdout = child.stdout.take().unwrap();
        let reader = thread::spawn(move || {
            let mut data = Vec::new();
            stdout.take(65537).read_to_end(&mut data).map(|_| data)
        });
        let started = Instant::now();
        let result = (|| {
            loop {
                lease.check()?;
                ensure!(started.elapsed() < Duration::from_secs(90), "timeout");
                if let Some(status) = child.try_wait()? {
                    ensure!(status.success(), "guest denied or failed");
                    break;
                }
                thread::sleep(Duration::from_millis(75));
            }
            writer.join().map_err(|_| anyhow!("input"))??;
            let bytes = reader.join().map_err(|_| anyhow!("output"))??;
            ensure!(bytes.len() <= 65536);
            lease.check()?;
            Ok(String::from_utf8(bytes)?)
        })();
        if result.is_err() {
            let _ = child.kill();
            let _ = self.stop();
            let _ = child.wait();
        }
        self.staged = true;
        result
    }
    fn close(&mut self, keep: bool) -> Result<String> {
        if self.owned {
            if keep {
                self.stop()?
            } else {
                ensure!(
                    wsl().args(["--unregister", &self.name]).status()?.success(),
                    "unregister failed"
                )
            }
            self.owned = false;
        }
        Ok(self.name.clone())
    }
}
impl Drop for Wsl {
    fn drop(&mut self) {
        let _ = self.close(false);
    }
}

// WSL needs a tar path during transfer. Between operations keep only
// DPAPI-protected checkpoints, with an in-memory digest for this exact export.
struct Transfer(std::path::PathBuf);
impl Transfer {
    fn new(ext: &str) -> Result<Self> {
        Ok(Self(
            std::env::temp_dir().join(format!("kl-{}.{ext}", nonce()?)),
        ))
    }
}
impl Drop for Transfer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
pub(super) struct Snapshot {
    sealed: Transfer,
    digest: blake3::Hash,
}
impl Snapshot {
    pub(super) fn restore(&self) -> Result<Wsl> {
        use std::os::windows::fs::OpenOptionsExt;
        let mut data = vec![];
        std::fs::File::open(&self.sealed.0)?
            .take(65 << 20)
            .read_to_end(&mut data)?;
        let bytes = crate::storage::protect(&data, false)?;
        ensure!(blake3::hash(&bytes) == self.digest);
        let image = Transfer::new("tar")?;
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .share_mode(1)
            .open(&image.0)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        let handle = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&image.0)?;
        let mut hash = blake3::Hasher::new();
        hash.update_reader(handle.try_clone()?)?;
        ensure!(hash.finalize() == self.digest);
        Wsl::import(&image.0, true)
    }
}
impl Wsl {
    pub(super) fn checkpoint(&self) -> Result<Snapshot> {
        self.stop()?;
        let image = Transfer::new("tar")?;
        ensure!(
            wsl()
                .args(["--export", &self.name])
                .arg(&image.0)
                .status()?
                .success()
        );
        let mut bytes = vec![];
        std::fs::File::open(&image.0)?
            .take((64 << 20) + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 64 << 20);
        drop(image);
        let sealed = Transfer::new("checkpoint")?;
        std::fs::File::create_new(&sealed.0)?.write_all(&crate::storage::protect(&bytes, true)?)?;
        Ok(Snapshot {
            sealed,
            digest: blake3::hash(&bytes),
        })
    }
}

impl Snapshot {
    pub(super) fn save(&self, home: &Path, id: &str, keep: usize) -> Result<()> {
        ensure!((1..=8).contains(&keep));
        let dir = archive_dir(home, id)?;
        std::fs::create_dir_all(&dir)?;
        let name = format!(
            "{:032}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos(),
            nonce()?
        );
        let data = std::fs::read(&self.sealed.0)?;
        ensure!(data.len() <= 65 << 20);
        let meta = crate::storage::protect(
            &serde_json::to_vec(&json!([id, name, self.digest.to_hex().as_str()]))?,
            true,
        )?;
        let tmp = Transfer(dir.join(format!("{name}.part")));
        let mut f = std::fs::File::create_new(&tmp.0)?;
        f.write_all(&(meta.len() as u32).to_le_bytes())?;
        f.write_all(&meta)?;
        f.write_all(&data)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp.0, dir.join(format!("{name}.klcp")))?;
        for old in archives(&dir)?.into_iter().skip(keep) {
            std::fs::remove_file(old)?;
        }
        Ok(())
    }
    pub(super) fn latest(home: &Path, id: &str) -> Result<Self> {
        let path = archives(&archive_dir(home, id)?)?
            .into_iter()
            .next()
            .ok_or(anyhow!("no archive"))?;
        let mut f = std::fs::File::open(&path)?;
        ensure!(f.metadata()?.len() <= 66 << 20);
        let mut len = [0; 4];
        f.read_exact(&mut len)?;
        let size = u32::from_le_bytes(len) as usize;
        ensure!(size <= 4096);
        let mut meta = vec![0; size];
        f.read_exact(&mut meta)?;
        let (project, name, hex): (String, String, String) =
            crate::outside::json(&crate::storage::protect(&meta, false)?)?;
        ensure!(project == id && path.file_stem().and_then(|v| v.to_str()) == Some(&name));
        let sealed = Transfer::new("checkpoint")?;
        std::io::copy(&mut f, &mut std::fs::File::create_new(&sealed.0)?)?;
        Ok(Self {
            sealed,
            digest: blake3::Hash::from_hex(hex)?,
        })
    }
}
fn archive_dir(home: &Path, id: &str) -> Result<std::path::PathBuf> {
    ensure!(id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()));
    Ok(home.join("checkpoints").join(id))
}
fn archives(dir: &Path) -> Result<Vec<std::path::PathBuf>> {
    let mut files = vec![];
    for item in std::fs::read_dir(dir)? {
        let item = item?;
        if item.file_type()?.is_file() && item.path().extension().is_some_and(|x| x == "klcp") {
            files.push(item.path());
        }
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    Ok(files)
}
