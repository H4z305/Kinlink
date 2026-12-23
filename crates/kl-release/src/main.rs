//! kl-release keygen --dir DIR            create DIR/update.key (PKCS#8, hex) and DIR/update.pub; prints the public key
//! kl-release sign --key FILE --installer EXE --version X.Y.Z --notes TEXT --out latest.json
//! The private key is read from the file and never printed. Keygen refuses to overwrite a key.
use anyhow::{Result, bail, ensure};
use ring::{
    digest, rand,
    signature::{self, KeyPair},
};
use std::{fs, path::PathBuf};

fn arg(a: &[String], name: &str) -> Result<String> {
    a.iter()
        .position(|x| x == name)
        .and_then(|i| a.get(i + 1))
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("missing {name}"))
}
fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("keygen") => {
            let dir = PathBuf::from(arg(&a, "--dir")?);
            fs::create_dir_all(&dir)?;
            let key = dir.join("update.key");
            ensure!(
                !key.exists(),
                "a key already exists there; refusing to overwrite"
            );
            let pkcs8 = signature::Ed25519KeyPair::generate_pkcs8(&rand::SystemRandom::new())
                .map_err(|_| anyhow::anyhow!("entropy"))?;
            let pair = signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
                .map_err(|_| anyhow::anyhow!("key"))?;
            let public = hex::encode(pair.public_key().as_ref());
            fs::File::create_new(&key).and_then(|mut f| {
                std::io::Write::write_all(&mut f, hex::encode(pkcs8.as_ref()).as_bytes())
            })?;
            fs::write(dir.join("update.pub"), &public)?;
            println!("{public}");
        }
        Some("sign") => {
            let pkcs8 = hex::decode(fs::read_to_string(arg(&a, "--key")?)?.trim())?;
            let pair = signature::Ed25519KeyPair::from_pkcs8(&pkcs8)
                .map_err(|_| anyhow::anyhow!("unreadable key"))?;
            let installer = PathBuf::from(arg(&a, "--installer")?);
            let bytes = fs::read(&installer)?;
            let (version, notes) = (arg(&a, "--version")?, arg(&a, "--notes")?);
            let file = installer
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or_default()
                .to_owned();
            let sha = hex::encode(digest::digest(&digest::SHA256, &bytes));
            let msg = format!(
                "kinlink/1 update\n{version}\n{file}\n{sha}\n{}\n{notes}",
                bytes.len()
            );
            let sig = hex::encode(pair.sign(msg.as_bytes()).as_ref());
            let manifest = serde_json::json!({"v":1,"version":version,"file":file,"sha256":sha,"size":bytes.len(),"notes":notes,"sig":sig});
            fs::write(arg(&a, "--out")?, serde_json::to_vec_pretty(&manifest)?)?;
            println!("signed {file} {version}");
        }
        _ => bail!("usage: kl-release keygen|sign"),
    }
    Ok(())
}
