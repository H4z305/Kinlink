use super::*;
#[test]
#[ignore = "requires temporary gh.exe stub and WSL"]
fn github_gate() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var("KL_GH_FIXTURE")?);
    ensure!(
        root.parent() == Some(std::env::temp_dir().as_path())
            && root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("kl-gh-")
    );
    let log = || std::fs::read_to_string(root.join("calls")).unwrap();
    let mut s = Session::default();
    s.authenticate(10)?;
    s.bind_majlis(Arc::new(AtomicBool::new(false)))?;
    s.github(r#"{"op":"auth"}"#)?;
    assert!(
        s.github(r#"{"op":"pull","repo":"--help","branch":"main"}"#)
            .is_err()
    );
    let pull = r#"{"op":"pull","repo":"demo/docs","branch":"topic"}"#;
    let review = s.github(pull)?;
    assert_eq!(review["changes"][0]["entry"], true);
    assert_eq!(review["changes"][0]["+"]["text"], "hello");
    let mut v = json!({"op":"push","title":"New file","body":"hello\nGenerated with AI\nCo-Authored-By: Bot","friend":"","number":"42","base":"main","path":"new.md"});
    assert!(s.github(&v.to_string()).is_err());
    s.approve_pull(review["review"].as_str().unwrap())?;
    let spec = s.review_spec("printf 'hello\\nGenerated with AI\\n' > new.md")?;
    s.approve_spec(spec["token"].as_str().unwrap())?;
    v["sandbox"] = json!(true);
    let approve = |r: &Value| json!({"op":"approve","token":r["token"]}).to_string();
    for (i, op) in ["push", "pr", "issue", "comment"].into_iter().enumerate() {
        v["op"] = json!(op);
        if op != "push" {
            v["friend"] = json!("</pre><script>@team</script>");
        }
        let r = s.github(&v.to_string())?;
        assert_eq!(log().matches("--method").count(), i);
        assert_eq!(r["warn"], true);
        assert_eq!(r["account"], "fixture");
        if op == "push" {
            assert_eq!(r["request"]["input"]["content"], "aGVsbG8K");
        }
        let body = r["body"].as_str().unwrap();
        assert!(!body.contains("Generated") && !body.contains("Authored"));
        if op != "push" {
            assert!(
                body.contains("From friend")
                    && body.contains("&lt;/pre&gt;")
                    && !body.contains("@team")
            );
        }
        if op == "pr" {
            assert_eq!(r["diff"][0][0], "README.md");
        }
        s.github(&approve(&r))?;
        assert!(s.github(&approve(&r)).is_err());
        let request = &r["request"];
        let args = request["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            log().lines().last().unwrap(),
            format!("{}\t{}", args, request["input"])
        );
    }
    let r = s.github(&v.to_string())?;
    s.github(&json!({"op":"cancel","token":r["token"]}).to_string())?;
    assert!(s.github(&approve(&r)).is_err());
    let r = s.github(&v.to_string())?;
    std::fs::write(root.join("moved"), "")?;
    assert!(s.github(&approve(&r)).is_err());
    assert_eq!(log().matches("--method").count(), 4);
    s.finish(false)?;
    println!(
        "PASS gh auth, config review, exact one-use push, PR, issue and comment, stripped attribution, inert quote and moved head"
    );
    Ok(())
}
