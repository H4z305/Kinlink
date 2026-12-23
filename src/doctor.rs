use super::*;
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
pub fn run(home: &Path, args: &[String]) -> Result<Value> {
    let fix = args == ["--fix"];
    ensure!(fix || args.is_empty(), "expected doctor [--fix]");
    let mut fixes = Vec::new();
    if fix && !home.exists() {
        ipc::new_home(home)?;
        fixes.push("created profile directory")
    }
    #[cfg(windows)]
    if fix && home.exists() {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            home.symlink_metadata()?.file_attributes() & 0x400 == 0,
            "cannot fix linked profile"
        );
    }
    #[cfg(windows)]
    let report = {
        let ps = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default())
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let output = Command::new(ps)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("doctor.ps1"),
            ])
            .env("KL_PROFILE", home)
            .env("KL_FIX", if fix { "1" } else { "0" })
            .env_remove("ORCA_PAIRING_CODE")
            .output()?;
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    #[cfg(not(windows))]
    let report = probe(home);
    let has = |key: &str| report.lines().any(|l| l == key);
    fixes.extend(report.lines().filter(|s| s.starts_with("fixed-")));
    let path = home.join("config.json");
    if fix && has("private") && !path.exists() {
        fs::File::create_new(&path)?
            .write_all(&serde_json::to_vec_pretty(&storage::defaults())?)?;
        fixes.push("created default config");
    }
    let mut checks = serde_json::Map::new();
    let mut check = |key: &str, ok: bool, error: &str, en: &str, ar: &str| {
        let (en, ar) = if ok {
            (en, ar)
        } else {
            match key {
                "directory" => (
                    "Profile missing or permissions too broad",
                    "المجلد مفقود أو صلاحياته واسعة",
                ),
                "identity" => (
                    "Identity key missing, unreadable or exposed",
                    "مفتاح الهوية مفقود أو غير مقروء أو مكشوف",
                ),
                "transcript" => (
                    "Cannot verify protected history key and encrypted records",
                    "تعذر التحقق من مفتاح السجل المحمي أو السجلات المشفرة",
                ),
                "relay" if error == "FAIL" => (
                    "Missing config or invalid relay URL",
                    "الإعدادات مفقودة أو عنوان المرحّل غير صالح",
                ),
                "telegram_token" => ("Telegram token file missing", "ملف رمز تيليجرام مفقود"),
                "owner_lock" => ("Telegram owner lock missing", "ملف قفل المالك مفقود"),
                "orca" if !has("public") => (
                    "Orca unavailable or status unknown",
                    "أوركا غير متاح أو حالته مجهولة",
                ),
                "wsl2" => (
                    "WSL2 unavailable or no v2 distro detected. Check wsl --status and wsl -l -v. Only the owner can enable WSL2. Collaboration stays disabled without a working WSL2 import.",
                    "لم يتم العثور على توزيعة WSL2",
                ),
                "mcp" => ("MCP server could not start", "تعذر تشغيل خادم MCP"),
                _ => (en, ar),
            }
        };
        checks.insert(
            key.into(),
            json!({"status":if ok{"PASS"}else{error},"en":en,"ar":ar}),
        );
    };
    check(
        "directory",
        has("private"),
        "FAIL",
        "Profile permissions restrict access",
        "صلاحيات مجلد البيانات مقيّدة",
    );
    check(
        "identity",
        has("identity.key") && storage::key(home, "identity.key").is_ok(),
        "FAIL",
        "Identity key is present and protected",
        "مفتاح الهوية موجود ومحمي",
    );
    check(
        "transcript",
        has("history.key") && has("state.sqlite") && storage::Store::check_history(home).is_ok(),
        "FAIL",
        "History key and encrypted records can be verified",
        "يمكن التحقق من مفتاح السجل والسجلات المشفرة",
    );
    let cfg = fs::read(path)
        .ok()
        .and_then(|b| outside::json::<Config>(&b).ok());
    if cfg.as_ref().is_some_and(|c| c.relay == "n0") {
        check(
            "relay",
            false,
            "WARN",
            "n0 selected, requires explicit --allow-n0",
            "تم اختيار n0 ويتطلب موافقة صريحة",
        );
    } else {
        check(
            "relay",
            cfg.is_some_and(|c| wire::mode(&c, false).is_ok()),
            "FAIL",
            "Relay disabled or private relay URL valid",
            "الترحيل معطل أو عنوان المرحّل الخاص صالح",
        );
    }
    // Directory entries only, even when token file access is denied.
    let present = |name: &str| {
        fs::read_dir(home.join("secrets")).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|e| e.file_name() == name && e.file_type().is_ok_and(|t| t.is_file()))
        })
    };

    check(
        "telegram_token",
        present("telegram-bot-token.dpapi"),
        "WARN",
        "Telegram token file present",
        "ملف رمز تيليجرام موجود",
    );
    check(
        "owner_lock",
        present("telegram-owner.json"),
        "WARN",
        "Telegram owner lock present",
        "ملف قفل المالك موجود",
    );
    if has("public") {
        check(
            "orca",
            false,
            "WARN",
            "Public Orca flag or non-loopback bind detected",
            "تم رصد اتصال عام في أوركا",
        )
    } else {
        check(
            "orca",
            has("local"),
            "WARN",
            "Orca status available without public flags",
            "حالة أوركا متاحة دون مؤشرات اتصال عام",
        )
    }
    check(
        "wsl2",
        has("wsl2"),
        "WARN",
        "WSL2 distribution available for v1",
        "توزيعة WSL2 متاحة للإصدار 1",
    );
    let runnable = Command::new(std::env::current_exe()?)
        .arg("--home")
        .arg(home)
        .args(["mcp", "orca"])
        .stdin(Stdio::null())
        .status()?
        .success();
    check(
        "mcp",
        runnable,
        "FAIL",
        "MCP server starts",
        "يعمل خادم MCP",
    );
    Ok(json!({"checks":checks,"fixes":fixes}))
}
/// Linux has no PowerShell probe: the profile folder must be private and the key and state files present.
#[cfg(not(windows))]
fn probe(home: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let mut lines = vec![];
    if home
        .metadata()
        .is_ok_and(|m| m.is_dir() && m.permissions().mode() & 0o077 == 0)
    {
        lines.push("private");
    }
    for file in ["identity.key", "history.key", "state.sqlite"] {
        if home.join(file).is_file() {
            lines.push(file);
        }
    }
    lines.join("\n")
}
