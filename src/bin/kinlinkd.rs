#[tokio::main]
async fn main() -> anyhow::Result<()> {
    kinlink_core::media::probe_child();
    let (home, mut args) = kinlink_core::args()?;
    #[cfg(all(debug_assertions, windows))]
    if args.iter().any(|a| a == "--dev-owner") {
        // In the window this runs beside the service.
        kinlink_core::board::monitor(&home);
    }
    if cfg!(debug_assertions) {
        args.retain(|a| a != "--dev-owner");
    }
    // The test friend's restricted red-team mode. The flag is read inside the core, and only a build
    // with the redteam-friend feature acts on it.
    if cfg!(feature = "redteam-friend") {
        args.retain(|a| a != "--redteam-friend");
    }
    let n0 = args == ["--allow-n0"];
    let unpaired = args == ["--unpaired-relay"];
    anyhow::ensure!(args.is_empty() || n0 || unpaired, "unknown flag");
    if std::env::var_os("KINLINK_TEST_TRACE").is_some() {
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(std::io::stderr)
            .with_env_filter("iroh=debug,noq_proto=debug")
            .init();
    }
    kinlink_core::run(&home, n0, unpaired).await
}
