use kinlink_onboard::run;
use serde_json::{Value, json};
use std::fs;

fn call(args: &[&str]) -> anyhow::Result<Value> {
    run(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

#[test]
fn question_contract() {
    let q = call(&["questions"]).unwrap();
    let mut ids = std::collections::HashSet::new();
    for question in q["questions"].as_array().unwrap() {
        assert!(ids.insert(question["id"].as_str().unwrap()));
        for locale in ["en", "ar"] {
            assert!(!question[locale].as_str().unwrap().is_empty())
        }
        let choices = question["choices"].as_array().unwrap();
        assert!(!choices.is_empty());
        if question["required"] == false {
            assert!(choices.contains(&question["default"]))
        }
    }
}

#[test]
fn consent_and_version_boundaries() -> anyhow::Result<()> {
    let tmp = std::env::temp_dir().join(format!("kl-contract-{}", std::process::id()));
    fs::create_dir(&tmp)?;
    let target = tmp.join("workspace");
    let input = tmp.join("input.json");
    let name = input.to_str().unwrap();
    let mut a = json!({"schemaVersion":1,"templateVersion":1,"root":target,"ais":["help"],"subscriptions":["unknown"],"language":"en","work":["research"],"os":"windows","privacy":"local","budget":"strict","notification":"inbox","experience":"new"});
    let plan = |a: &Value| {
        fs::write(&input, a.to_string()).unwrap();
        call(&["plan", "--answers", name])
    };
    assert!(plan(&a).is_err());
    a["dailyLimit"] = json!(100);
    a["schemaVersion"] = json!(3);
    assert!(plan(&a).is_err());
    a["schemaVersion"] = json!(2);
    assert!(plan(&a).is_err(), "versions must match");
    a["templateVersion"] = json!(2);
    assert_eq!(plan(&a)?["schemaVersion"], 2);
    a["schemaVersion"] = json!(1);
    a["templateVersion"] = json!(1);
    assert_eq!(plan(&a)?["schemaVersion"], 2, "version 1 answers migrate");
    a["workspace"] = json!("keep");
    assert_eq!(plan(&a)?["files"], json!({}));
    a["workspace"] = json!("preview");
    let preview = plan(&a)?;
    fs::write(&input, preview.to_string())?;
    assert!(call(&["apply", "--plan", name, "--confirm"]).is_err());
    a["workspace"] = json!("create");
    let mut changed = plan(&a)?;
    changed["answers"]["root"] = json!(tmp.join("elsewhere"));
    fs::write(&input, changed.to_string())?;
    assert!(call(&["apply", "--plan", name, "--confirm"]).is_err());
    assert!(!target.exists() && !tmp.join("elsewhere").exists());
    fs::remove_file(input)?;
    fs::remove_dir(tmp)?;
    Ok(())
}

fn answers(root: &std::path::Path, lang: &str) -> Value {
    json!({"schemaVersion":2,"templateVersion":2,"root":root,"ais":["claude","mcp"],"aiText":"My editor","subscriptions":["claude","api"],"planText":"Local proxy key budget","language":lang,
        "work":["coding","study","other"],"workText":"Quran circles ٣","os":"windows","privacy":"local","budget":"balanced","notification":"inbox","experience":"some","layout":"pipeline","workspace":"create"})
}
fn tmp(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("kl-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}
fn plan_of(dir: &std::path::Path, a: &Value) -> anyhow::Result<Value> {
    let f = dir.join("answers.json");
    fs::write(&f, a.to_string())?;
    call(&["plan", "--answers", f.to_str().unwrap()])
}
fn run_plan(dir: &std::path::Path, plan: &Value, verb: &str) -> anyhow::Result<Value> {
    let f = dir.join("plan.json");
    fs::write(&f, plan.to_string())?;
    call(&[verb, "--plan", f.to_str().unwrap(), "--confirm"])
}

#[test]
fn text_fields_are_validated_and_normalised() {
    let dir = tmp("text");
    let root = dir.join("ws");
    let base = answers(&root, "en");
    let plan = plan_of(&dir, &base).unwrap();
    assert_eq!(
        plan["answers"]["workText"], "Quran circles 3",
        "digits become Western"
    );
    let content = |name: &str| plan["files"][name]["content"].as_str().unwrap().to_owned();
    assert!(
        content("CLAUDE.md").contains("Quran circles 3")
            && content("CLAUDE.md").contains("MCP (My editor)")
    );
    assert!(content("RULES.md").contains("Local proxy key budget"));
    for (field, value) in [
        ("workText", json!("<b>x</b>")),
        ("workText", json!("x".repeat(121))),
        ("workText", json!("   ")),
        ("workText", json!("hello {os}")),
        ("workText", json!("a\u{202e}b")),
        ("workText", json!("token: abcdefghijklmnop")),
        ("aiText", json!("a`b")),
        ("planText", json!("[x](y)")),
    ] {
        let mut a = base.clone();
        a[field] = value;
        assert!(plan_of(&dir, &a).is_err(), "{field} must be refused");
    }
    let mut a = base.clone();
    a.as_object_mut().unwrap().remove("workText");
    assert!(plan_of(&dir, &a).is_err(), "Something else needs text");
    a = base.clone();
    a["work"] = json!(["coding"]);
    assert!(
        plan_of(&dir, &a).is_err(),
        "text without its option is refused"
    );
    a["workText"] = json!("");
    assert!(
        plan_of(&dir, &a).unwrap()["answers"]
            .get("workText")
            .is_none()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pipeline_template_applies_once_and_rolls_back() -> anyhow::Result<()> {
    for lang in ["en", "ar"] {
        let dir = tmp(&format!("pipe-{lang}"));
        let root = dir.join("ws");
        let plan = plan_of(&dir, &answers(&root, lang))?;
        let stages: Vec<_> = plan["files"]
            .as_object()
            .unwrap()
            .keys()
            .filter(|k| k.ends_with("/CONTEXT.md"))
            .collect();
        assert_eq!(
            stages.len(),
            6,
            "brief, one main stage per work type, review, deliver: {stages:?}"
        );
        for must in [
            "CONTEXT.md",
            "_config/preferences.md",
            "shared/README.md",
            "skills/code-review/SKILL.md",
            "skills/my-routine/SKILL.md",
        ] {
            assert!(plan["files"].get(must).is_some(), "{must}");
        }
        assert!(plan["files"].get("projects/sample/README.md").is_none());
        let done = run_plan(&dir, &plan, "apply")?;
        assert!(done["created"].as_array().unwrap().len() > 20);
        let health = call(&["health", "--path", root.to_str().unwrap()])?;
        assert_eq!(
            (health["score"].as_u64(), health["layout"].as_str()),
            (Some(100), Some("pipeline")),
            "{health}"
        );
        assert!(
            run_plan(&dir, &plan, "apply")?["created"]
                .as_array()
                .unwrap()
                .is_empty(),
            "idempotent"
        );
        let undo = run_plan(&dir, &plan, "rollback")?;
        assert!(undo["preserved"].as_array().unwrap().is_empty());
        assert!(
            !root.exists() || fs::read_dir(&root)?.next().is_none(),
            "rollback leaves an empty folder at most"
        );
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

#[test]
fn health_flags_budget_inputs_orphan_and_numbering() -> anyhow::Result<()> {
    let dir = tmp("fixture");
    let root = dir.join("ws");
    let mut a = answers(&root, "en");
    a["work"] = json!(["coding"]);
    a.as_object_mut().unwrap().remove("workText");
    let plan = plan_of(&dir, &a)?;
    run_plan(&dir, &plan, "apply")?;
    let health = |fix: bool| {
        let mut args = vec!["health", "--path", root.to_str().unwrap()];
        if fix {
            args.extend(["--fix", "--confirm"]);
        }
        call(&args).unwrap()
    };
    assert_eq!(health(false)["score"], 100);
    let bloat = "word ".repeat(1200);
    for f in ["CLAUDE.md", "AGENTS.md"] {
        fs::write(root.join(f), &bloat)?;
    }
    let second = fs::read_dir(root.join("stages"))?
        .flatten()
        .map(|e| e.path())
        .min()
        .unwrap();
    let second = fs::read_dir(root.join("stages"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p != &second)
        .min()
        .unwrap();
    fs::write(second.join("CONTEXT.md"), "# Stage 02\n\nNo table here.\n")?;
    fs::create_dir_all(root.join("stages/zz-old/output"))?;
    let last = fs::read_dir(root.join("stages"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("05"))
        .next()
        .unwrap();
    fs::rename(&last, root.join("stages/07-deliver"))?;
    let h = health(false);
    let checks: Vec<_> = h["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["check"].as_str().unwrap().to_owned())
        .collect();
    for want in ["budget", "inputs-table", "orphan-output", "numbering"] {
        assert!(
            checks.iter().any(|c| c == want),
            "{want} missing from {checks:?}"
        );
    }
    assert!(
        h["issues"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| !i["fix"].as_str().unwrap().is_empty())
    );
    // Safe fixes only create folders: a deleted references/ comes back, nothing else changes.
    fs::remove_dir_all(second.join("references"))?;
    let before = fs::read_to_string(root.join("CLAUDE.md"))?;
    let fixed = health(true);
    assert!(
        second.join("references").is_dir()
            && fixed["created"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c.as_str().unwrap().ends_with("references"))
    );
    assert_eq!(before, fs::read_to_string(root.join("CLAUDE.md"))?);
    fs::remove_dir_all(dir)?;
    Ok(())
}
