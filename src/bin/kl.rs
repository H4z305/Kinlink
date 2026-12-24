#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    kinlink_core::media::probe_child();
    let mut direct = std::env::args().skip(1);
    if direct.next().as_deref() == Some("onboard") {
        return onboard(&direct.collect::<Vec<_>>());
    }
    if std::env::args().nth(1).as_deref() == Some("media-check") {
        return media_check(&std::env::args().skip(2).collect::<Vec<_>>());
    }
    // Fills the one terminal Kinlink opens in Orca, and takes no command there.
    #[cfg(windows)]
    if std::env::args().skip(1).eq(["orca-desk".to_string()]) {
        kinlink_core::board::desk();
        return Ok(());
    }
    let (home, mut args) = kinlink_core::args()?;
    // Run by Claude Code for its status line. Never a reason for that line to fail.
    if args == ["claude-usage"] || args == ["claude-usage", "--pass"] {
        kinlink_core::usage::status_line(&home, args.len() == 2);
        return Ok(());
    }
    // The uninstaller's: takes Kinlink out of Claude Code's status line again.
    if args == ["claude-usage", "--off"] {
        return kinlink_core::usage::claude_off();
    }
    if args.len() == 2 && args[0] == "mcp" {
        return kinlink_core::mcp::serve(&home, &args[1]).await;
    }
    if args == ["--stdin"] {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        args = kinlink_core::outside::text(line.trim_start_matches('\u{feff}'))?;
    }
    if args.first().is_some_and(|s| s == "onboard") {
        return onboard(&args[1..]);
    }
    if args.len() == 7 && args[0] == "shelf" && args[1] == "add" {
        let path = std::path::Path::new(&args[6]);
        anyhow::ensure!(
            matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("md" | "txt")
            ),
            "text files only"
        );
        anyhow::ensure!(
            path.is_file() && path.metadata()?.len() <= 24576,
            "invalid file"
        );
        args[6] = std::fs::read_to_string(path)?;
    }
    let value = if args.len() > 1 && args[0] == "telegram" {
        anyhow::ensure!(
            cfg!(debug_assertions)
                && kinlink_core::ipc::call(&home, vec!["dev-owner".into()])
                    .await
                    .is_ok(),
            "window only"
        );
        kinlink_core::telegram::cli(&home, &args[1..]).await?
    } else if args == ["init"] {
        kinlink_core::init(&home)?
    } else if args.starts_with(&["shelf".into(), "suggest".into()]) {
        kinlink_core::suggest::run(&home, &args[2..]).await?
    } else if args.len() == 3 && args[0] == "update" && args[1] == "check" {
        // Read-only: sets the feed for this profile, verifies the signed manifest, installs nothing.
        kinlink_core::update::set_feed(&home, &args[2])?;
        kinlink_core::update::check(&home, kinlink_core::update::VERSION).await?
    } else if args.first().is_some_and(|s| s == "doctor") {
        kinlink_core::doctor::run(&home, &args[1..])?
    } else {
        kinlink_core::ipc::call(&home, args).await?
    };
    println!("{value}");
    Ok(())
}
fn onboard(args: &[String]) -> anyhow::Result<()> {
    match kinlink_onboard::run(args) {
        Ok(value) => println!("{value}"),
        Err(e) => {
            println!("{}", serde_json::json!({"error":e.to_string()}));
            anyhow::bail!("onboard failed")
        }
    }
    Ok(())
}

/// `kl media-check FILE [OUTDIR]`: runs one file through the same pipeline the window uses and prints the
/// verdict as JSON. No daemon, no network. With OUTDIR it also writes the exact PNGs the window would get.
fn media_check(args: &[String]) -> anyhow::Result<()> {
    use kinlink_core::media;
    anyhow::ensure!(!args.is_empty() && args.len() <= 2, "usage: kl media-check FILE [OUTDIR]");
    let bytes = {
        use std::io::Read;
        let mut v = Vec::new();
        std::fs::File::open(&args[0])?.take(media::MAX_BYTES as u64 + 2).read_to_end(&mut v)?;
        v
    };
    let kind = media::sniff(&bytes);
    let out = if kind == Some(media::Kind::Pdf) {
        let c = media::pdf_card(&bytes)?;
        serde_json::json!({"ok":true,"kind":"pdf","pages":c.pages,"title":c.title,"flags":c.flags,"size":c.size,"sha256":c.sha256})
    } else {
        match media::sanitize(&bytes) {
            Ok(c) => {
                let sent = media::clean_for_send(&bytes)?;
                if let Some(dir) = args.get(1) {
                    std::fs::create_dir_all(dir)?;
                    std::fs::write(std::path::Path::new(dir).join("display.png"), &c.display)?;
                    std::fs::write(std::path::Path::new(dir).join("thumb.png"), &c.thumb)?;
                    std::fs::write(std::path::Path::new(dir).join("send.png"), &sent.0)?;
                }
                serde_json::json!({"ok":true,"kind":"image","from":c.from,"w":c.w,"h":c.h,"removed":c.removed,"displayBytes":c.display.len(),"thumbBytes":c.thumb.len(),"sendBytes":sent.0.len(),"sha256":c.sha256})
            }
            Err(e) => serde_json::json!({"ok":false,"error":e.to_string()}),
        }
    };
    println!("{out}");
    Ok(())
}
