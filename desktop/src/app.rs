use anyhow::{Result, bail, ensure};
use kinlink_core::{github, host, init, practice, telegram};
use serde_json::{Value, json};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use tokio::sync::Mutex;
mod workers;
mod native;
mod collaboration;
mod tray;
mod window;
#[cfg(feature = "ui-test")]
mod test_driver;
use tauri::Manager;
struct Profile {
    tray: tray::Flags,
    home: PathBuf,
    legacy: PathBuf,
    startup: Mutex<()>,
    /// The page `--open` asked for, until the first boot answer hands it to the window.
    open: std::sync::Mutex<Option<&'static str>>,
}
/// "Test my walls" needs a friend that runs the red-team engine, which no release build contains. Only a
/// friends' beta, whose developer runs such a friend, shows it.
const WALLS: bool = cfg!(debug_assertions) || kinlink_core::BETA;
const TOKEN: &str = "secrets/telegram-bot-token.dpapi";
const OWNER: &str = "secrets/telegram-owner.json";

fn open(url: &str) -> bool {
    // Test builds write the address down instead of opening the owner's browser.
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os("KINLINK_TEST_OPENED") {
        use std::io::Write;
        return fs::OpenOptions::new().create(true).append(true).open(file).is_ok_and(|mut f| writeln!(f, "{url}").is_ok());
    }
    let wide: Vec<_> = url.encode_utf16().chain([0]).collect();
    // OS protocol handler only. URLs are constructed here from fixed domains and validated components.
    unsafe {
        (windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        ) as isize)
            > 32
    }
}
/// The install folder when this copy was put there by the installer (it has an uninstaller beside it).
fn installed_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    dir.join("uninstall.exe").is_file().then_some(dir)
}
/// Downloads and verifies the update, then starts the installer silently. The caller exits the app.
async fn install_update(home: &Path) -> Result<Value> {
    use std::os::windows::process::CommandExt;
    let dir = installed_dir().ok_or(anyhow::anyhow!("not an installed copy"))?;
    let setup = kinlink_core::update::download(home, kinlink_core::update::VERSION).await?;
    let mut cmd = Command::new(setup);
    cmd.args(["/S", "/UPDATE"]);
    // Relaunch only the normal profile. A copy started with --home stays closed.
    if std::env::args_os().nth(1).is_none_or(|a| a != "--home") {
        cmd.arg("/R");
    }
    // Keep a test or side-by-side install's own Start Menu and uninstall entries.
    if let Ok(id) = fs::read_to_string(dir.join("install-id.txt")) {
        let id = id.trim();
        if !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) {
            cmd.arg(format!("/ID={id}"));
        }
    }
    // NSIS needs /D= last and unquoted.
    cmd.raw_arg(format!("/D={}", dir.display()))
        .creation_flags(0x08000000 | 0x00000008 | 0x00000200)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(json!({"launched":true}))
}
fn config(home: &Path) -> Result<Value> {
    kinlink_core::outside::json(&fs::read(home.join("config.json"))?)
}
fn relay(home: &Path, mode: &str) -> Result<()> {
    let mut c = config(home)?;
    c["relay"] = json!(mode);
    let tmp = home.join("config.desktop.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(&c)?)?;
    fs::rename(tmp, home.join("config.json"))?;
    Ok(())
}
fn hex_code(s: &str) -> bool {
    !s.is_empty() && s.len() <= 2048 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn digits(s: &str) -> bool {
    s.len() == 11
        && s.bytes().enumerate().all(|(i, b)| {
            if i == 5 {
                b == b' '
            } else {
                b.is_ascii_digit()
            }
        })
}
async fn call(home: &Path, args: &[&str]) -> Result<Value> {
    kinlink_core::desktop(home, args.iter().map(|s| s.to_string()).collect()).await
}
/// The onboarding engine: the same `kl onboard` CLI Elauncher uses. JSON goes over stdin, so no
/// answers or plans touch the disk before the owner confirms. Engine refusals come back as {"error": text}.
async fn onboard(words: Vec<String>, input: Option<String>) -> Result<Value> {
    tokio::task::spawn_blocking(move || {
        let mut child = Command::new(std::env::current_exe()?.with_file_name("kl.exe"))
            .creation_flags(0x08000000)
            .arg("onboard")
            .args(&words)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        let mut stdin = child.stdin.take().ok_or(anyhow::anyhow!("stdin"))?;
        if let Some(text) = input {
            std::io::Write::write_all(&mut stdin, text.as_bytes())?;
        }
        drop(stdin);
        let out = child.wait_with_output()?;
        let v: Value = kinlink_core::outside::json(&out.stdout)?;
        ensure!(out.status.success() || v.get("error").is_some(), "onboard");
        Ok(v)
    })
    .await?
}
const WIZARD: &str = "wizard.json";
const WORKSPACE: &str = "workspace.json";
const TASKS: [&str; 6] = [
    "trivial",
    "everyday",
    "architecture",
    "security",
    "ui",
    "review",
];
fn save_json(home: &Path, name: &str, v: &Value) -> Result<()> {
    let tmp = home.join(format!("{name}.tmp"));
    fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    fs::rename(tmp, home.join(name))?;
    Ok(())
}
fn load_json(home: &Path, name: &str) -> Value {
    fs::read(home.join(name))
        .ok()
        .and_then(|b| kinlink_core::outside::json(&b).ok())
        .unwrap_or(Value::Null)
}
/// Route seeds the owner ticked "use in the quota guard" for. Only complete, known-pool tables qualify.
fn seeds(plan: &Value) -> Result<String> {
    let raw = plan["files"][".kinlink/routing.json"]["content"]
        .as_str()
        .ok_or(anyhow::anyhow!("no routes"))?;
    let routes: serde_json::Map<String, Value> = kinlink_core::outside::text(raw)?;
    for task in TASKS {
        let r = routes[task].as_array().ok_or(anyhow::anyhow!("route"))?;
        ensure!(
            r.len() == 4
                && r.iter().all(Value::is_string)
                && matches!(r[0].as_str(), Some("codex" | "claude" | "manual"))
                && matches!(r[3].as_str(), Some("light" | "medium" | "heavy")),
            "unusable route"
        );
    }
    Ok(raw.to_owned())
}
fn adopt(home: &Path, raw: &str) -> Result<Value> {
    let current = home.join("routing.json");
    let previous = current.is_file();
    if previous {
        fs::copy(&current, home.join("routing.previous.json"))?;
    }
    let tmp = home.join("routing.json.tmp");
    fs::write(&tmp, raw)?;
    fs::rename(tmp, current)?;
    Ok(json!({"previous":previous,"routes":raw}))
}
/// Undo an adoption only while the quota guard still uses exactly the adopted table.
fn unadopt(home: &Path, adopted: &Value) -> Result<bool> {
    let current = home.join("routing.json");
    let Some(raw) = adopted["routes"].as_str() else {
        return Ok(false);
    };
    if fs::read_to_string(&current).ok().as_deref() != Some(raw) {
        return Ok(false);
    }
    let previous = home.join("routing.previous.json");
    if adopted["previous"] == true && previous.is_file() {
        fs::rename(previous, current)?;
    } else {
        fs::remove_file(current)?;
    }
    Ok(true)
}
fn workspace_root(home: &Path) -> Result<String> {
    let root = load_json(home, WORKSPACE)["root"]
        .as_str()
        .ok_or(anyhow::anyhow!("no workspace"))?
        .to_owned();
    ensure!(Path::new(&root).is_absolute(), "workspace");
    Ok(root)
}
async fn execute_onboard(home: &Path, a: &[&str]) -> Result<Value> {
    let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match a {
        ["wizard", "get"] => Ok(load_json(home, WIZARD)),
        ["wizard", "save", draft] => {
            ensure!(home.join("identity.key").is_file() && draft.len() <= 32768);
            let v: Value = kinlink_core::outside::text(draft)?;
            ensure!(v.is_object());
            save_json(home, WIZARD, &v)?;
            Ok(json!(true))
        }
        ["onboard", "suggest"] => {
            let base = PathBuf::from(std::env::var_os("USERPROFILE").ok_or(anyhow::anyhow!("home"))?);
            let pick = (1..20)
                .map(|n| {
                    base.join(if n == 1 {
                        "AI Workspace".into()
                    } else {
                        format!("AI Workspace {n}")
                    })
                })
                .find(|p| !p.exists())
                .ok_or(anyhow::anyhow!("taken"))?;
            Ok(json!({"root":pick}))
        }
        ["onboard", "questions"] => onboard(words(&["questions"]), None).await,
        // AI detection reads file names in PATH folders only. An empty temporary root satisfies the
        // engine's required --path without looking at any of the owner's folders.
        ["onboard", "detect"] => {
            let mut bytes = [0; 8];
            getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("entropy"))?;
            let dir = std::env::temp_dir().join(format!("kinlink-detect-{}", hex::encode(bytes)));
            fs::create_dir(&dir)?;
            // Expand an 8.3 short temp path, which the engine refuses as ambiguous.
            let path = fs::canonicalize(&dir)
                .ok()
                .and_then(|p| p.to_str().map(|s| s.strip_prefix(r"\\?\").unwrap_or(s).to_owned()))
                .unwrap_or_else(|| dir.to_string_lossy().into_owned());
            let result = onboard(words(&["scan", "--path", &path, "--path-tools", "--confirm"]), None).await;
            let _ = fs::remove_dir(&dir);
            result
        }
        ["onboard", "scan", path] if path.len() <= 1024 => {
            onboard(words(&["scan", "--path", path, "--confirm"]), None).await
        }
        ["onboard", "plan", answers] if answers.len() <= 65536 => {
            onboard(words(&["plan", "--answers", "-"]), Some(answers.to_string())).await
        }
        ["onboard", "apply", plan, choice @ ("adopt" | "keep")] if plan.len() <= 1048576 => {
            let p: Value = kinlink_core::outside::text(plan)?;
            let routes = if *choice == "adopt" { Some(seeds(&p)?) } else { None };
            let result = onboard(words(&["apply", "--plan", "-", "--confirm"]), Some(plan.to_string())).await?;
            if result.get("error").is_some() {
                return Ok(result);
            }
            let adopted = routes.map(|raw| adopt(home, &raw)).transpose()?;
            save_json(
                home,
                WORKSPACE,
                &json!({"root":p["answers"]["root"],"mode":"create","plan":p,"result":result,
                    "adopted":adopted,"at":chrono::Local::now().to_rfc3339()}),
            )?;
            Ok(json!({"result":result,"adopted":adopted.is_some()}))
        }
        // Keep and preview modes write nothing to the workspace; Kinlink only remembers the folder for health checks.
        ["workspace", "use", root, mode @ ("keep" | "preview")] => {
            ensure!(Path::new(root).is_absolute() && root.len() <= 1024 && Path::new(root).is_dir());
            save_json(home, WORKSPACE, &json!({"root":root,"mode":mode,"at":chrono::Local::now().to_rfc3339()}))?;
            Ok(json!(true))
        }
        ["workspace", "state"] => {
            let mut v = load_json(home, WORKSPACE);
            if let Some(o) = v.as_object_mut() {
                o.remove("plan");
                o.insert("canRollback".into(), json!(load_json(home, WORKSPACE)["plan"].is_object()));
                o.insert("exists".into(), json!(o["root"].as_str().is_some_and(|r| Path::new(r).is_dir())));
                if let Some(a) = o.get_mut("adopted").and_then(Value::as_object_mut) {
                    a.remove("routes");
                }
            }
            Ok(v)
        }
        ["workspace", "open"] => {
            let root = workspace_root(home)?;
            ensure!(Path::new(&root).is_dir() && open(&root));
            Ok(json!(true))
        }
        ["onboard", "health"] => onboard(words(&["health", "--path", &workspace_root(home)?]), None).await,
        ["onboard", "health", "fix"] => {
            onboard(words(&["health", "--path", &workspace_root(home)?, "--fix", "--confirm"]), None).await
        }
        ["onboard", "rollback"] => {
            let mut state = load_json(home, WORKSPACE);
            let plan = state["plan"].clone();
            ensure!(plan.is_object(), "nothing to roll back");
            let result = onboard(words(&["rollback", "--plan", "-", "--confirm"]), Some(plan.to_string())).await?;
            if result.get("error").is_some() {
                return Ok(result);
            }
            let routes = unadopt(home, &state["adopted"])?;
            state["plan"] = Value::Null;
            state["rolledBack"] = json!(chrono::Local::now().to_rfc3339());
            save_json(home, WORKSPACE, &state)?;
            Ok(json!({"result":result,"routesRestored":routes}))
        }
        _ => bail!("unsupported"),
    }
}
/// Once per run of the app: looks for an update now and then hourly whether a day has passed.
fn daily(home: &Path) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    let home = home.to_owned();
    STARTED.call_once(|| {
        tokio::spawn(async move {
            loop {
                let chosen = home.join("pending-relay").is_file() || config(&home).is_ok_and(|c| c["relay"] != "disabled");
                kinlink_core::update::daily(&home, chosen).await;
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        });
    });
}
async fn execute(p: &Profile, args: Vec<String>) -> Result<Value> {
    let home = &p.home;
    let a: Vec<_> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["boot"] | ["create", _, _] => {
            let _guard = p.startup.lock().await;
            if !home.join("identity.key").is_file() {
                if a.len() == 1 {
                    return Ok(json!({"setup":true,"defaultRelay":option_env!("KINLINK_RELAY_URL")}));
                }
                let mode = a[1];
                ensure!(matches!(mode, "disabled" | "private" | "n0" | "lan"));
                if mode == "private" {
                    let url = tauri::Url::parse(a[2])?;
                    ensure!(
                        url.scheme() == "https"
                            && url.has_host()
                            && url.username().is_empty()
                            && url.password().is_none()
                            && url.query().is_none()
                            && url.fragment().is_none()
                    );
                }
                init(home)?;
                if mode == "private" {
                    fs::write(home.join("pending-relay"), a[2])?;
                }
                if mode == "lan" {
                    relay(home, mode)?;
                }
                if mode == "n0" {
                    relay(home, mode)?;
                    fs::write(home.join("desktop-n0-consent"), b"opt-in")?;
                }
            }
            let mut status = call(home, &["status"]).await;
            if status.is_err() {
                let n0 =
                    config(home)?["relay"] == "n0" && home.join("desktop-n0-consent").is_file();
                let dir = home.clone();
                let task = tokio::spawn(async move { kinlink_core::run(&dir, n0, false).await });
                for _ in 0..80 {
                    tokio::time::sleep(Duration::from_millis(75)).await;
                    status = call(home, &["status"]).await;
                    if status.is_ok() || task.is_finished() {
                        break;
                    }
                }
            }
            let mut v = status?;
            v["existing"] = json!(
                home.join(TOKEN).is_file()
                    || home.join(OWNER).is_file()
                    || p.legacy.join(TOKEN).is_file()
                    || p.legacy.join(OWNER).is_file()
            );
            v["open"] = json!(p.open.lock().unwrap().take());
            v["pending"] = json!(fs::read_to_string(home.join("pending-relay")).ok());
            v["activateDefault"] = json!(option_env!("KINLINK_RELAY_URL")
                .is_some_and(|url| !url.is_empty() && v["pending"].as_str() == Some(url)));
            window::started();
            daily(home);
            Ok(v)
        }
        // Star and public feedback. The window gets fixed addresses only, built and checked in `github.rs`.
        ["about", "state"] => Ok(json!({
            "version":kinlink_core::update::VERSION,"windows":native::windows_build(),"github":github::repo().is_some(),"walls":WALLS,
        })),
        ["about", "visit"] => Ok(json!(
            github::repo().is_some() && github::visit(home, &chrono::Local::now().format("%Y-%m-%d").to_string())
        )),
        ["about", "star"] => {
            let repo = github::repo().ok_or(anyhow::anyhow!("no page"))?;
            ensure!(github::allowed(&repo, &repo) && open(&repo));
            github::starred(home);
            Ok(json!(true))
        }
        ["about", "check", text] if text.len() <= 65536 => Ok(json!(github::private_details(text))),
        ["about", "issue", title, body] => {
            let repo = github::repo().ok_or(anyhow::anyhow!("no page"))?;
            let (link, full) = github::issue(&repo, title, body)?;
            ensure!(github::allowed(&repo, &link) && open(&link));
            Ok(json!({"full":full}))
        }
        ["relay-guide", "en"] => Ok(json!(include_str!("../../docs/cloudflare-relay.md"))),
        ["relay-guide", "ar"] => Ok(json!(include_str!("../../docs/cloudflare-relay.ar.md"))),
        ["activate"] => {
            let url = fs::read_to_string(home.join("pending-relay"))?;
            call(home, &["relay", "private", &url]).await
        }
        ["folder"] => {
            ensure!(
                home.is_dir()
                    && open(
                        std::path::absolute(home)?
                            .to_str()
                            .ok_or(anyhow::anyhow!("path"))?
                    )
            );
            Ok(json!(true))
        }
        ["settings", prefs, _] => {
            let saved = call(home, &a).await?;
            // Only an explicit true or false changes the Windows Run entry.
            if let Some(on) = kinlink_core::outside::text::<Value>(prefs)?["autostart"].as_bool() {
                native::set_autostart(on)?;
            }
            Ok(saved)
        }
        ["update", "state"] => {
            let mut v = kinlink_core::update::status(home);
            v["installed"] = json!(installed_dir().is_some());
            Ok(v)
        }
        ["update", "auto", on @ ("on" | "off")] => kinlink_core::update::set_auto(home, *on == "on"),
        ["update", "feed", value] => kinlink_core::update::set_feed(home, value),
        ["update", "check"] => kinlink_core::update::check(home, kinlink_core::update::VERSION).await,
        ["feedback", "inbox"]
        | ["feedback", "draft", _, _, _]
        | ["feedback", "discard" | "send" | "shot" | "read" | "delete", _] => call(home, &a).await,
        ["redteam", "start", _] | ["redteam", "status" | "stop"] if WALLS => call(home, &a).await,
        ["settings"]
        | ["relay", "disabled" | "lan"]
        | ["relay", "private" | "later", _]
        | ["via" | "join", _]
        | ["pairing" | "knock"]
        | ["switch", "note"]
        | ["switch", "read" | "last" | "use" | "follow", _]
        | ["switch", "lost", ..]
        | ["relay", "n0", "opt-in"]
        | ["telegram", "remove" | "relink"]
        | ["telegram", "handled", _]
        | ["telegram", "back-at", _, _]
        | ["capabilities", _]
        | ["prayer", _] => call(home, &a).await,
        ["tour", "state"] => Ok(json!({"state":fs::read_to_string(home.join("tour-state")).ok()})),
        ["tour", mark @ ("done" | "dismissed")] => {
            fs::write(home.join("tour-state"), mark)?;
            Ok(json!(true))
        }
        // The owner's own relay. The secret goes in once and never comes back.
        ["host", "state" | "forget"] | ["host", "forget", "made" | "gone"] | ["host", "save", _, _] => host::window(home, &a[1..]).await,
        ["host", "pick", id] if id.len() <= 32 => host::window(home, &a[1..]).await,
        ["host", "finish"] => host::make::window(home, host::make::Task::Finish).await,
        // Both addresses are constants. The page only says which.
        ["host", "token-page"] => Ok(json!(open(host::make::TOKEN_PAGE))),
        ["host", "token-list"] => Ok(json!(open(host::make::TOKEN_LIST))),
        ["host", "allow" | "remove", id] if hex_code(id) && id.len() == 64 => host::window(home, &a[1..]).await,
        ["practice", "start" | "end"] => practice::window(home, &a[1..]).await,
        ["practice", "redeem", code] if hex_code(code) => practice::window(home, &a[1..]).await,
        ["practice", "accept", sas] if digits(sas) => practice::window(home, &a[1..]).await,
        ["practice", "ask", query] if query.len() <= 512 => practice::window(home, &a[1..]).await,
        ["ping" | "look" | "test" | "ask-trust" | "trust-later", name] | ["fetch" | "adopt", name, _] if kinlink_core::known_form(name) => {
            call(home, &a).await
        }
        // The core tidies and judges the new name.
        ["rename", id, name] if hex_code(id) && id.len() == 64 && name.len() <= 512 => call(home, &a).await,
        // Usage of the owner's own AI accounts. None of it goes to a friend.
        ["usage", "refresh", "open" | "now"] | ["usage", "manual", "clear"] | ["usage", "manual", _, _]
        | ["usage", "claude", "preview" | "off"] | ["usage", "claude", "on", _] => call(home, &a).await,
        ["circle", "ask", query] if query.len() <= 512 => call(home, &a).await,
        ["tray", lang] if matches!(*lang, "ar" | "en") => Ok(p.tray.state(*lang == "ar")),
        ["wizard", ..] | ["onboard", ..] | ["workspace", ..] => execute_onboard(home, &a).await,
        ["snooze", name, "1h" | "8h" | "1d" | "off"] if kinlink_core::known_form(name) => call(home, &a).await,
        // A group or Telegram invite: works once, for 5 minutes.
        ["invite", "5m"] => call(home, &a).await,
        ["existing"] => {
            if p.legacy != *home {
                fs::create_dir_all(home.join("secrets"))?;
                for file in [OWNER, TOKEN] {
                    let src = p.legacy.join(file);
                    let dst = home.join(file);
                    if src.is_file() && !dst.exists() {
                        let mut out = fs::File::create_new(dst)?;
                        std::io::copy(&mut fs::File::open(src)?, &mut out)?;
                    }
                }
            }
            call(home, &["telegram", "reload"]).await?;
            call(home, &["telegram", "status"]).await
        }
        ["save", token] => {
            ensure!(home.join("identity.key").is_file() && token.len() < 512);
            let saved = telegram::save(home, token).await?;
            call(home, &["telegram", "reload"]).await?;
            Ok(saved)
        }
        // Same path as `kl telegram test`: fixed text, locked owner only, token stays in Rust.
        ["telegram", "test"] => telegram::cli(home, &["test".into()]).await,
        ["father"] => {
            ensure!(open("tg://resolve?domain=BotFather") || open("https://t.me/BotFather"));
            Ok(json!(true))
        }
        ["link", kind] => {
            let mut bytes = [0; 16];
            getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("entropy"))?;
            let code = hex::encode(bytes);
            let status = call(home, &["telegram", "status"]).await?;
            let name = status["bot"].as_str().ok_or(anyhow::anyhow!("offline"))?;
            ensure!(
                !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            );
            let plain = *kind == "plain";
            call(
                home,
                &[
                    "telegram",
                    if plain { "begin-plain" } else { "begin" },
                    &code,
                ],
            )
            .await?;
            if !plain {
                ensure!(open(&format!("https://t.me/{name}?start={code}")));
            }
            Ok(json!(code))
        }
        // The page asks for each part alone, so one that fails or hangs never takes the others along.
        ["doctor", "app"] => {
            let webview = tauri::webview_version().ok();
            let waiting = kinlink_core::update::status(home)["available"] == true;
            Ok(json!([{"key":"app","version":kinlink_core::update::VERSION,"webview":webview,
                "status":if webview.is_none() { "FAIL" } else if waiting { "WARN" } else { "PASS" },
                "why":if webview.is_none() { "app_webview" } else if waiting { "app_update" } else { "app" }}]))
        }
        ["doctor", "fix"] => {
            let dir = home.clone();
            tokio::task::spawn_blocking(move || kinlink_core::doctor::run(&dir, &["--fix".into()])).await?
        }
        ["doctor", part] => kinlink_core::doctor::part(home, part).await,
        // One fixed address: the page of Orca's makers.
        ["orca-site"] => Ok(json!(open("https://orca.dev/"))),
        // One fixed address: where Windows sets its clock.
        ["clock-settings"] => Ok(json!(open("ms-settings:dateandtime"))),
        ["social", "digest" | "sounds"] | ["social", "profile" | "item" | "pause", _]
        | ["friends" | "preview" | "quota" | "invite" | "reject"]
        | ["reveal" | "redeem" | "discard" | "release" | "revoke", _]
        | ["accept", _, _]
        | ["revoke", _, "projects", "keep" | "delete"]
        | ["volume-notices"] | ["resume", _] | ["trust", _, _]
        | ["telegram", "status"]
        | [
            "telegram",
            "candidate" | "cancel" | "confirm" | "accept" | "deny" | "share",
            _,
        ]
        | ["bundle", "export"]
        | ["bundle", "stage", _, _]
        | ["bundle", "inspect", _]
        | ["bundle", "approve", _]
        | ["bundle", "allow", _, _]
        | ["shelf", "list"]
        | ["shelf", "publish", _, _]
        | ["shelf", "add", _, "listing", _, _]
        | ["card", _, _, _, _]
        | ["card", "export", _, _] => call(home, &a).await,
        _ => bail!("unsupported"),
    }
}
/// The one file the owner just chose in the native picker. Stage and attach accept only this path, once.
static PICKED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
async fn media_request(window: &tauri::WebviewWindow, home: &Path, args: Vec<String>) -> Result<Value> {
    let hwnd = window.hwnd()?.0 as isize;
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["media", "pick"] => {
            let v = tokio::task::spawn_blocking(move || native::pick_file(hwnd, native::MEDIA)).await??;
            *PICKED.lock().unwrap() = v.as_str().map(String::from);
            Ok(json!({"name":v.as_str().and_then(|p| Path::new(p).file_name()).map(|n| n.to_string_lossy().into_owned())}))
        }
        ["media", "save-folder"] => tokio::task::spawn_blocking(move || native::pick_folder(hwnd)).await?,
        ["media", "stage", _, kind, level, id, desc] => {
            let path = PICKED.lock().unwrap().take().ok_or_else(|| anyhow::anyhow!("choose a file first"))?;
            let words = ["media", "stage", path.as_str(), kind, level, id, desc].map(String::from);
            kinlink_core::media::window(home, &words).await
        }
        ["media", "hold", _] => {
            let path = PICKED.lock().unwrap().take().ok_or_else(|| anyhow::anyhow!("choose a file first"))?;
            kinlink_core::media::window(home, &["media".to_string(), "hold".to_string(), path]).await
        }
        _ => kinlink_core::media::window(home, &args).await,
    }
}
/// What the page learns of a failure: one of the fixed words in `reason.rs`, never the text of an error.
type Why = &'static str;
const NO: Why = "unknown";
fn word(e: anyhow::Error) -> Why {
    kinlink_core::reason(&e)
}
/// The page's only door. Pictures in any answer pass the gate in `media.rs`.
#[tauri::command]
async fn request(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    profile: tauri::State<'_, Profile>,
    args: Vec<String>,
) -> Result<Value, Why> {
    let said = answer(app, window, profile, args).await?;
    tokio::task::spawn_blocking(move || kinlink_core::media::for_page(said)).await.map_err(|_| NO)
}
async fn answer(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    profile: tauri::State<'_, Profile>,
    mut args: Vec<String>,
) -> Result<Value, Why> {
    let _work = window::Work::begin();
    #[cfg(feature = "ui-test")]
    test_driver::CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // The owner's Cloudflare token. It is taken out of the request at once and moved into the one job that uses it.
    if args.len() == 3 && args[0] == "host" && matches!(args[1].as_str(), "make" | "unmake") {
        let token = host::make::Token::new(args.pop().ok_or(NO)?);
        if window.label() != "main" { return Err(NO); }
        let task = if args[1] == "make" { host::make::Task::Make(token) } else { host::make::Task::Remove(token) };
        return host::make::window(&profile.home, task).await.map_err(word);
    }
    if args.first().is_some_and(|s| s == "workers") {
        if window.label() != "main" || !window.is_focused().unwrap_or(false) { return Err(NO); }
        if args == ["workers", "folder"] {
            let hwnd = window.hwnd().map_err(|_| NO)?.0 as isize;
            return tokio::task::spawn_blocking(move || native::pick_folder(hwnd))
                .await.map_err(|_| NO)?.map_err(word);
        }
        let home = profile.home.clone();
        return tokio::task::spawn_blocking(move || workers::request(&home, &args[1..]))
            .await.map_err(|_| NO)?.map_err(word);
    }
    if args.first().is_some_and(|s| s == "ais") {
        let front = window.is_focused().unwrap_or(false) || cfg!(feature = "ui-test") && std::env::var_os("KINLINK_TEST_FRONT").is_some();
        if window.label() != "main" || !front { return Err(NO); }
        // The owner picks a program in Windows' own dialog. A path typed by the page is never taken for that.
        if args.len() == 4 && args[1] == "add" {
            let hwnd = window.hwnd().map_err(|_| NO)?.0 as isize;
            let picked = tokio::task::spawn_blocking(move || native::pick_file(hwnd, native::PROGRAMS)).await.map_err(|_| NO)?.map_err(word)?;
            let Some(path) = picked.as_str() else { return Ok(picked) };
            args.push(path.into());
        }
        return kinlink_core::ais::window(&profile.home, &args[1..]).await.map_err(word);
    }
    if args.first().is_some_and(|s| s == "board") {
        // The test binary may run behind whatever the person at this PC is doing.
        let front = window.is_focused().unwrap_or(false) || cfg!(feature = "ui-test") && std::env::var_os("KINLINK_TEST_FRONT").is_some();
        if window.label() != "main" || !front { return Err(NO); }
        return kinlink_core::board::window(&profile.home, &args[1..]).await.map_err(word);
    }
    if args.first().is_some_and(|s| s == "things") {
        let front = window.is_focused().unwrap_or(false) || cfg!(feature = "ui-test") && std::env::var_os("KINLINK_TEST_FRONT").is_some();
        if window.label() != "main" || !front { return Err(NO); }
        // The owner picks a folder in Windows' own dialog. A path typed by the page is never taken for that.
        if args == ["things", "pick"] || args.len() == 3 && args[1] == "get" {
            let hwnd = window.hwnd().map_err(|_| NO)?.0 as isize;
            let picked = tokio::task::spawn_blocking(move || native::pick_folder(hwnd)).await.map_err(|_| NO)?.map_err(word)?;
            if args.len() == 2 || picked.is_null() { return Ok(picked); }
            args.push(picked.as_str().ok_or(NO)?.into());
        }
        if args.len() == 3 && args[1] == "open" {
            let dir = kinlink_core::things::folder(&profile.home, &args[2]).map_err(word)?;
            return Ok(json!(open(dir.to_str().ok_or(NO)?)));
        }
        return kinlink_core::things::window(&profile.home, &args[1..]).await.map_err(word);
    }
    if args.first().is_some_and(|s| s == "project") {
        if window.label() != "main" || !window.is_focused().unwrap_or(false) { return Err(NO); }
        return kinlink_core::project::window(&profile.home,&args[1..]).await.map_err(word);
    }
    if args.first().is_some_and(|s| s == "majlis") {
        if window.label() != "main" || !window.is_focused().unwrap_or(false) { return Err(NO); }
        return kinlink_core::majlis::window(&profile.home,&args[1..]).await.map_err(word);
    }
    if args.first().is_some_and(|s| s == "media" || s == "voice") {
        if window.label() != "main" || !window.is_focused().unwrap_or(false) { return Err(NO); }
        return media_request(&window, &profile.home, args).await.map_err(word);
    }
    if args.first().is_some_and(|s| s == "sandbox") {
        if window.label() != "main" || !window.is_focused().unwrap_or(false) { return Err(NO); }
        let home = profile.home.clone();
        let hwnd = window.hwnd().map_err(|_| NO)?.0 as isize;
        return tokio::task::spawn_blocking(move || collaboration::request(hwnd, &home, args))
            .await.map_err(|_| NO)?.map_err(word);
    }
    // The path goes back to the settings form; the daemon checks it again when the owner saves.
    if args == ["calendar", "pick"] {
        if window.label() != "main" || !window.is_focused().unwrap_or(false) { return Err(NO); }
        let hwnd = window.hwnd().map_err(|_| NO)?.0 as isize;
        return tokio::task::spawn_blocking(move || native::pick_file(hwnd, native::CALENDAR))
            .await.map_err(|_| NO)?.map_err(word);
    }
    if args == ["feedback", "capture"] {
        let hwnd = window.hwnd().map_err(|_| NO)?.0 as isize;
        return tokio::task::spawn_blocking(move || native::capture(hwnd, 52000))
            .await
            .map_err(|_| NO)?
            .map_err(word);
    }
    if args == ["update", "install"] {
        let launched = install_update(&profile.home).await.map_err(word)?;
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(900)).await;
            app.exit(0);
        });
        return Ok(launched);
    }
    execute(&profile, args).await.map_err(word)
}
fn main() {
    // A PDF card is built by re-running this program with a flag; it exits before any window exists.
    kinlink_core::media::probe_child();
    if std::env::args().nth(1).as_deref()==Some("--kinlink-mcp") { let _=workers::serve(); return; }
    // Started by the Windows Run entry: normal profile, window minimized.
    let background = std::env::args().len() == 2 && std::env::args().nth(1).as_deref() == Some("--background");
    // Elauncher: `kinlink.exe --open SCREEN` shows one page of the normal profile and changes nothing.
    // Only a name from the fixed list is ever used; anything else opens the ordinary window.
    let asked = std::env::args_os().nth(1).is_some_and(|a| a == "--open");
    let screen = std::env::args_os()
        .nth(2)
        .filter(|_| asked && std::env::args_os().len() == 3)
        .and_then(|a| kinlink_core::ipc::screen(a.to_str()?));
    let root = if std::env::args_os().len() == 1 || background || asked {
        PathBuf::from(std::env::var_os("APPDATA").unwrap()).join("Kinlink")
    } else {
        let Ok((root, rest)) = kinlink_core::args() else {
            return;
        };
        if !(rest.is_empty() || (cfg!(debug_assertions) && rest == ["--dev-owner"])) {
            return;
        }
        root
    };
    let home = if root.is_dir() && !root.join("identity.key").exists() {
        root.join("desktop-profile")
    } else {
        root.clone()
    };
    if asked && home.join("pipe").is_file() {
        let running = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .is_ok_and(|rt| rt.block_on(kinlink_core::ipc::hand_over(&home, screen.unwrap_or("home"))));
        if running {
            return;
        }
    }
    // One window per profile: another start brings the running window forward and leaves its page alone.
    // Starting with Windows never interrupts.
    if !window::first(&home, !background) {
        return;
    }
    collaboration::monitor(&home);
    kinlink_core::board::monitor(&home);
    tauri::Builder::default()
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("local-navigation")
                .on_navigation(|_, url| {
                    url.scheme() == "http" && url.host_str() == Some("tauri.localhost")
                })
                .build(),
        )
        .manage(Profile {
            home,
            tray: Default::default(),
            legacy: root,
            startup: Mutex::new(()),
            open: std::sync::Mutex::new(screen),
        })
        .setup(move |app| {
            tray::start(app.handle().clone());
            window::start(app.handle().clone());
            #[cfg(feature = "ui-test")]
            test_driver::start();
            let handle = app.handle().clone();
            kinlink_core::ipc::on_open(Box::new(move |screen| {
                if let Some(w) = tray::front(&handle) {
                    let _ = w.eval(format!("openScreen('{screen}')"));
                }
            }));
            if background && let Some(w) = app.get_webview_window("main") {
                let _ = w.minimize();
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Restored from the taskbar: the page is back before the next tick. A hidden window can get the focus too,
            // from its own page as that pauses, and then it goes on resting.
            if matches!(event, tauri::WindowEvent::Focused(true) | tauri::WindowEvent::Resized(_))
                && let Some(w) = window.get_webview_window(window.label())
                && window::seen(&w)
            {
                window::wake(&w);
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.state::<Profile>().tray.hide()
                && window.hide().is_ok()
            {
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![request])
        .build(tauri::generate_context!())
        .expect("desktop startup")
        .run(|app, event| if matches!(event, tauri::RunEvent::Exit) {
            // Quitting in the middle of the tour takes the practice friend along.
            let _ = tauri::async_runtime::block_on(practice::end(&app.state::<Profile>().home));
            workers::shutdown();
            collaboration::shutdown();
        });
}
