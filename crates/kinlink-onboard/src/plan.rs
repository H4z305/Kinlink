use super::*;
type Files = BTreeMap<String, String>;
fn work_data() -> Result<Value> {
    outside::text(include_str!("../data/work.json"))
}
/// Moves answers from an older schema to the current one. Version 1 had a single "custom" work choice
/// with no text, "mcp" and "api" without names, and no layout.
fn upgrade(a: &mut Value) -> Result<()> {
    let (s, t) = (a["schemaVersion"].as_u64(), a["templateVersion"].as_u64());
    ensure!(
        matches!((s, t), (Some(1), Some(1)) | (Some(2), Some(2))),
        "unsupported version"
    );
    if s == Some(2) {
        return Ok(());
    }
    let arabic = a["language"] == "ar";
    let obj = a
        .as_object_mut()
        .ok_or(anyhow!("answers object required"))?;
    for (list, from, to, key, en, ar) in [
        (
            "work",
            "custom",
            "other",
            "workText",
            "Other work",
            "عمل آخر",
        ),
        ("ais", "mcp", "mcp", "aiText", "MCP client", "عميل MCP"),
        (
            "subscriptions",
            "api",
            "api",
            "planText",
            "API keys",
            "مفاتيح API",
        ),
    ] {
        let mut kept: Vec<Value> = vec![];
        for v in obj
            .get(list)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let v = if v == from { json!(to) } else { v };
            if !kept.contains(&v) {
                kept.push(v)
            }
        }
        if kept.contains(&json!(to)) {
            obj.entry(key)
                .or_insert(json!(if arabic { ar } else { en }));
        }
        if obj.contains_key(list) {
            obj.insert(list.into(), json!(kept));
        }
    }
    obj.insert("schemaVersion".into(), json!(2));
    obj.insert("templateVersion".into(), json!(2));
    Ok(())
}
const FORBIDDEN: &str = "<>`[]{}|\\";
/// Plain one-line text from the owner: digits normalised to 0-9, whitespace collapsed, no markup,
/// invisible or direction-changing characters, and nothing that looks like a secret.
pub(crate) fn clean_text(raw: &str, max: usize) -> Result<String> {
    let digits = |c: char| match c {
        '\u{660}'..='\u{669}' => char::from(b'0' + (c as u32 - 0x660) as u8),
        '\u{6f0}'..='\u{6f9}' => char::from(b'0' + (c as u32 - 0x6f0) as u8),
        c => c,
    };
    let text = raw.chars().map(digits).collect::<String>();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(!text.is_empty(), "text required");
    ensure!(text.chars().count() <= max, "text too long");
    ensure!(
        text.chars().all(|c| !c.is_control()
            && !FORBIDDEN.contains(c)
            && (!crate::hidden(c) || c == '\u{fe0f}')),
        "text has characters that are not allowed"
    );
    ensure!(!health::looks_secret(&text), "text looks like a secret");
    Ok(text)
}
/// Every text field belongs to one "other" choice: required when that choice is picked, refused otherwise.
fn texts(a: &mut Value) -> Result<()> {
    for spec in questions()?["texts"].as_array().unwrap() {
        let (id, max) = (
            spec["id"].as_str().unwrap(),
            spec["max"].as_u64().unwrap() as usize,
        );
        let chosen = a[spec["when"]["id"].as_str().unwrap()]
            .as_array()
            .is_some_and(|v| v.contains(&spec["when"]["value"]));
        match (chosen, a.get(id)) {
            (true, Some(v)) => {
                let clean = clean_text(v.as_str().ok_or(anyhow!("text expected for {id}"))?, max)
                    .map_err(|e| anyhow!("{id}: {e}"))?;
                a[id] = json!(clean);
            }
            (true, None) => bail!("{id}: text required"),
            (false, Some(v)) if v.as_str() != Some("") => bail!("{id}: no matching choice"),
            (false, Some(_)) => {
                a.as_object_mut().unwrap().remove(id);
            }
            (false, None) => {}
        }
    }
    Ok(())
}
fn validate_choices(a: &Value) -> Result<()> {
    let mut a = a.clone();
    upgrade(&mut a)?;
    let q = questions()?;
    for key in a
        .as_object()
        .ok_or(anyhow!("answers object required"))?
        .keys()
    {
        ensure!(
            matches!(
                key.as_str(),
                "schemaVersion" | "templateVersion" | "root" | "dailyLimit"
            ) || q["questions"]
                .as_array()
                .unwrap()
                .iter()
                .chain(q["texts"].as_array().unwrap())
                .any(|v| v["id"] == *key),
            "unknown field"
        );
    }
    for item in q["questions"].as_array().unwrap() {
        let id = item["id"].as_str().unwrap();
        if item["required"] == false && a.get(id).is_none() {
            continue;
        }
        let choices = item["choices"].as_array().unwrap();
        if item["multiple"] == true {
            let vals = a[id].as_array().ok_or(anyhow!("expected list for {id}"))?;
            ensure!(
                !vals.is_empty()
                    && vals.len() <= choices.len()
                    && vals
                        .iter()
                        .enumerate()
                        .all(|(i, v)| choices.contains(v) && !vals[..i].contains(v)),
                "invalid {id}"
            );
        } else {
            ensure!(choices.contains(&a[id]), "invalid {id}");
        }
    }
    ensure!(
        a["budget"] != "strict" || a.get("dailyLimit").is_some(),
        "strict requires dailyLimit"
    );
    if let Some(v) = a.get("dailyLimit") {
        ensure!(
            v.as_u64().is_some_and(|n| n > 0) && a["budget"] != "unlimited",
            "invalid dailyLimit"
        )
    }
    Ok(())
}

/// Produce a portable preview without interpreting a path supplied by a peer.
pub fn portable(mut a: Value) -> Result<Value> {
    ensure!(a.is_object() && a.get("root").is_none() && a["workspace"]=="create", "generated workspace required");
    ensure!(a["schemaVersion"]==2 && a["templateVersion"]==2, "unsupported version");
    texts(&mut a)?;
    validate_choices(&a)?;
    a["scan"]=json!("skip");
    a["connect"]=json!("skip");
    a["review"]=json!("preview");
    let files=generate(&a)?;
    Ok(json!({"answers":a,"folders":folders(&a,&files),"files":files}))
}

fn validate(a: &Value) -> Result<PathBuf> {
    validate_choices(a)?;
    let root = PathBuf::from(a["root"].as_str().ok_or(anyhow!("root required"))?);
    local::check(&root)?;
    ensure!(!root.try_exists()? || root.is_dir(), "invalid workspace");
    ensure!(
        root.parent().is_some_and(Path::is_dir),
        "choose an existing parent directory"
    );
    Ok(root)
}
/// One stage of a pipeline: folder slug, heading and the sentence that says what the stage does.
struct Stage {
    slug: String,
    title: String,
    does: String,
}
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c)
        } else if !out.ends_with('-') {
            out.push('-')
        }
    }
    let out = out.trim_matches('-');
    let out = &out[..out.len().min(24)];
    let out = out.trim_matches('-');
    if out.is_empty() {
        "custom".into()
    } else {
        out.into()
    }
}
/// Stages come from the work types: a brief first, then the craft stages of each chosen type, then review
/// and delivery. One or two types keep both of their stages; more keep each type's main stage. At most five
/// craft stages, and the owner's own text is never the one dropped.
fn stages(a: &Value, w: &Value) -> Vec<Stage> {
    let lang = a["language"].as_str().unwrap();
    let free = a["workText"].as_str().unwrap_or("");
    let picked: Vec<&str> = w["order"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|k| a["work"].as_array().is_some_and(|v| v.contains(&json!(k))))
        .collect();
    let all_stages = |k: &str| w["types"][k]["stages"].as_array().unwrap().clone();
    let both = picked.len() <= 2;
    let mut craft: Vec<(bool, Value)> = vec![];
    for k in &picked {
        let list = all_stages(k);
        let take = if both { list.len() } else { 1 };
        for s in list.into_iter().rev().take(take).rev() {
            craft.push((*k == "other", s));
        }
    }
    while craft.len() > 5 {
        let i = craft.iter().rposition(|(own, _)| !own).unwrap_or(0);
        craft.remove(i);
    }
    let make = |s: &Value| {
        let sub = |v: &Value| v.as_str().unwrap().replace("{text}", free);
        Stage {
            slug: if s["slug"] == "custom" {
                slug(free)
            } else {
                s["slug"].as_str().unwrap().into()
            },
            title: sub(&s[lang]),
            does: sub(&s[format!("do_{lang}")]),
        }
    };
    let mut out = vec![make(&w["frame"]["brief"])];
    out.extend(craft.iter().map(|(_, s)| make(s)));
    for k in ["review", "deliver"] {
        out.push(make(&w["frame"][k]));
    }
    out
}
fn yaml(s: &str) -> String {
    if s.contains([':', '#', '"', '\'']) {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.to_owned()
    }
}
fn generate(a: &Value) -> Result<Files> {
    let t: Value = outside::text(include_str!("../data/templates.json"))?;
    let profiles: Value = outside::text(include_str!("../data/profiles.json"))?;
    let w = work_data()?;
    let lang = a["language"].as_str().unwrap();
    let text = &t[lang];
    let pt = &w["text"]["pipeline"][lang];
    let kind = a["layout"].as_str().unwrap_or("projects");
    let (pipe, proj) = (kind != "projects", kind != "pipeline");
    let free = a["workText"].as_str().unwrap_or("");
    let sep = if lang == "ar" { "، " } else { ", " };
    let translate = |s: &str| text[s].as_str().unwrap_or(s).to_owned();
    let picked: Vec<&str> = w["order"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|k| a["work"].as_array().is_some_and(|v| v.contains(&json!(k))))
        .collect();
    let work_label = |k: &str| {
        if k == "other" {
            free.to_owned()
        } else {
            w["types"][k][lang].as_str().unwrap().to_owned()
        }
    };
    let work_list = picked
        .iter()
        .map(|k| work_label(k))
        .collect::<Vec<_>>()
        .join(sep);
    let tool = |v: &Value| {
        let name = translate(v.as_str().unwrap());
        match (v.as_str(), a["aiText"].as_str()) {
            (Some("mcp"), Some(extra)) => format!("{name} ({extra})"),
            _ => name,
        }
    };
    let render = |key: &str| {
        let mut body =
            translate(key).replace("{level}", &translate(a["experience"].as_str().unwrap()));
        body = body.replace("{work}", &work_list);
        for field in ["os", "ais", "privacy", "notification", "budget"] {
            let vals = a[field]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or(std::slice::from_ref(&a[field]));
            body = body.replace(
                &format!("{{{field}}}"),
                &vals.iter().map(&tool).collect::<Vec<_>>().join(", "),
            );
        }
        body + "\n"
    };
    let mut files = Files::new();
    let rules = |extra: &str| {
        let body = render("rules");
        if extra.is_empty() {
            body
        } else {
            body.replacen("\n\n## ", &format!("\n\n{extra}\n\n## "), 1)
        }
    };
    let entry = rules(if pipe {
        pt["rules_add"].as_str().unwrap()
    } else {
        ""
    });
    files.insert("AGENTS.md".into(), entry.clone());
    files.insert("CLAUDE.md".into(), entry);
    files.insert(
        "README.md".into(),
        match (proj, pipe) {
            (true, false) => render("readme"),
            (false, _) => pt["readme_pipeline"].as_str().unwrap().to_owned() + "\n",
            (true, true) => {
                render("readme").trim_end().to_owned() + pt["readme_add"].as_str().unwrap() + "\n"
            }
        },
    );
    // Shared rules: the loading rules, then one line per kind of work, then the owner's own notes.
    let mut shared = if proj {
        render("shared")
    } else {
        pt["shared_pipeline"].as_str().unwrap().to_owned() + "\n"
    };
    shared += &format!("\n## {}\n", w["notes_heading"][lang].as_str().unwrap());
    for k in &picked {
        shared += &format!(
            "- {}\n",
            w["types"][k][format!("rule_{lang}")]
                .as_str()
                .unwrap()
                .replace("{text}", free)
        );
    }
    if let Some(plans) = a["planText"].as_str() {
        shared += &format!(
            "- {}\n",
            w["notes"]["plans"][lang]
                .as_str()
                .unwrap()
                .replace("{text}", plans)
        );
    }
    files.insert("RULES.md".into(), shared);
    files.insert("memory/README.md".into(), render("memory"));
    if proj {
        files.insert("projects/sample/README.md".into(), render("project"));
        files.insert("templates/project/README.md".into(), render("project"));
    }
    let mut index = String::new();
    let data = questions()?;
    let skills = &data["experienceDefaults"][a["experience"].as_str().unwrap()]["skills"];
    let mut skill = |name: &str, description: String, extra: &str| {
        index += &format!("- [{description}]({name}/SKILL.md)\n");
        files.insert(
            format!("skills/{name}/SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: {}\n---\n\n{}{extra}",
                yaml(&description),
                render("steps")
            ),
        );
    };
    for s in skills.as_array().unwrap() {
        let name = s.as_str().unwrap();
        skill(name, translate(name), "");
    }
    for k in &picked {
        let ty = &w["types"][k];
        skill(
            ty["skill"].as_str().unwrap(),
            ty[format!("skill_{lang}")]
                .as_str()
                .unwrap()
                .replace("{text}", free),
            &format!(
                "\n{}\n",
                ty[format!("rule_{lang}")]
                    .as_str()
                    .unwrap()
                    .replace("{text}", free)
            ),
        );
    }
    files.insert("skills/index.md".into(), index);
    if proj {
        for k in &picked {
            let ty = &w["types"][k];
            files.insert(
                format!("{}/README.md", ty["folder"].as_str().unwrap()),
                format!(
                    "# {}\n\n{}\n",
                    work_label(k),
                    ty[format!("folder_{lang}")]
                        .as_str()
                        .unwrap()
                        .replace("{text}", free)
                ),
            );
        }
    }
    if pipe {
        let list = stages(a, &w);
        let dir = |i: usize| format!("{:02}-{}", i + 1, list[i].slug);
        let row = |cells: &[&str]| format!("| {} |\n", cells.join(" | "));
        let cols = |key: &str| -> Vec<&str> {
            pt[key]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect()
        };
        let mut router = format!(
            "# {}\n\n{}\n\n",
            pt["router_title"].as_str().unwrap(),
            pt["router_intro"].as_str().unwrap()
        );
        router += &row(&cols("router_cols"));
        router += "| --- | --- | --- |\n";
        for (i, s) in list.iter().enumerate() {
            let first = s
                .does
                .split_inclusive('.')
                .next()
                .unwrap_or(&s.does)
                .trim()
                .to_owned();
            router += &row(&[
                &format!("[{:02} {}](stages/{}/CONTEXT.md)", i + 1, s.title, dir(i)),
                &first,
                &format!("`stages/{}/output/handoff.md`", dir(i)),
            ]);
        }
        files.insert("CONTEXT.md".into(), router);
        files.insert(
            "_config/preferences.md".into(),
            pt["prefs"].as_str().unwrap().to_owned() + "\n",
        );
        files.insert(
            "_config/pipeline.md".into(),
            pt["pipeline_doc"].as_str().unwrap().to_owned() + "\n",
        );
        files.insert(
            "shared/README.md".into(),
            pt["shared"].as_str().unwrap().to_owned() + "\n",
        );
        files.insert(
            "inbox/README.md".into(),
            pt["inbox"].as_str().unwrap().to_owned() + "\n",
        );
        for (i, s) in list.iter().enumerate() {
            let last = i + 1 == list.len();
            let g = |k: &str| pt[k].as_str().unwrap().to_owned();
            let mut c = format!(
                "# {}\n\n## {}\n\n",
                g("stage_title")
                    .replace("{n}", &format!("{:02}", i + 1))
                    .replace("{name}", &s.title),
                g("inputs")
            );
            c += &row(&cols("inputs_cols"));
            c += "| --- | --- | --- | --- |\n";
            let first = if i == 0 {
                (
                    g("src_request"),
                    "../../inbox/README.md".to_owned(),
                    g("why_request"),
                )
            } else {
                (
                    g("src_previous"),
                    format!("../{}/output/handoff.md", dir(i - 1)),
                    g("why_previous"),
                )
            };
            let whole = g("sec_whole");
            for (src, file, why) in [
                first,
                (
                    g("src_prefs"),
                    "../../_config/preferences.md".into(),
                    g("why_prefs"),
                ),
                (
                    g("src_shared"),
                    "../../shared/README.md".into(),
                    g("why_shared"),
                ),
                (g("src_refs"), "references/README.md".into(), g("why_refs")),
            ] {
                c += &row(&[&src, &format!("`{file}`"), &whole, &why]);
            }
            c += &format!("\n## {}\n\n", g("process"));
            let steps = pt[if last {
                "process_last"
            } else {
                "process_steps"
            }]
            .as_array()
            .unwrap();
            for (n, step) in steps.iter().enumerate() {
                c += &format!(
                    "{}. {}\n",
                    n + 1,
                    step.as_str().unwrap().replace("{do}", &s.does)
                );
            }
            c += &format!(
                "\n## {}\n\n{}\n",
                g("outputs"),
                g(if last { "outputs_last" } else { "outputs_text" })
            );
            let d = dir(i);
            files.insert(format!("stages/{d}/CONTEXT.md"), c);
            files.insert(format!("stages/{d}/references/README.md"), g("refs") + "\n");
            files.insert(format!("stages/{d}/output/handoff.md"), g("handoff") + "\n");
        }
    }
    let profile = &profiles[a["budget"].as_str().unwrap()];
    let mut routes = json!({});
    let mut missing = vec![];
    let ais = a["ais"].as_array().unwrap();
    for (task, seed) in profile["routing"].as_object().unwrap() {
        let family = if ais.contains(&seed[0]) {
            &seed[0]
        } else {
            missing.push(task);
            let Some(other) = ais.iter().find(|v| *v == "codex" || *v == "claude") else {
                continue;
            };
            if task == "review_alt" {
                continue;
            }
            other
        };
        let idx = match seed[1].as_str() {
            Some("low") => 0,
            Some("medium") => 1,
            _ => 2,
        };
        routes[task] = json!([
            family,
            profile["models"][family.as_str().unwrap()][idx],
            seed[1],
            seed[2]
        ]);
    }
    files.insert(
        ".kinlink/routing.json".into(),
        serde_json::to_string_pretty(&routes)?,
    );
    let settings = json!({
        "answers":a, "advisoryOnly":true, "missingPreferredRoutes":missing,
        "preset":profile, "shelf":[], "retentionDays":90,
        "exclusions":["private","credentials","browser","environment","cloud","hidden"]
    });
    files.insert(
        ".kinlink/profile.json".into(),
        serde_json::to_string_pretty(&settings)?,
    );
    Ok(files)
}
/// Folders to create: the empty ones each layout needs, plus every folder a generated file lives in.
fn folders(a: &Value, files: &Files) -> Vec<String> {
    let kind = a["layout"].as_str().unwrap_or("projects");
    let mut dirs: Vec<String> = vec![
        String::new(),
        ".kinlink".into(),
        "memory".into(),
        "inbox".into(),
        "notes".into(),
        "notes/inbox".into(),
        "notes/decisions".into(),
    ];
    if kind != "pipeline" {
        dirs.extend(["projects", "outputs", "templates"].map(String::from));
    }
    if kind != "projects" {
        dirs.extend(["_config", "shared", "stages"].map(String::from));
    }
    for name in files.keys() {
        let mut p = String::new();
        let parts: Vec<_> = name.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            p = if p.is_empty() {
                (*part).into()
            } else {
                format!("{p}/{part}")
            };
            dirs.push(p.clone());
        }
    }
    dirs.sort_by_key(|d| (d.split('/').filter(|s| !s.is_empty()).count(), d.clone()));
    dirs.dedup();
    dirs
}
fn snapshot(p: &Path) -> Result<String> {
    local::check(p)?;
    match fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("absent".into()),
        Err(e) => Err(e.into()),
        Ok(m) if m.is_file() && m.len() <= 1048576 => {
            Ok(blake3::hash(&fs::read(p)?).to_hex().to_string())
        }
        Ok(_) => Ok("occupied".into()),
    }
}
pub fn preview(mut a: Value) -> Result<Value> {
    upgrade(&mut a)?;
    if let Some(obj) = a.as_object_mut() {
        for item in questions()?["questions"].as_array().unwrap() {
            if let Some(default) = item.get("default") {
                obj.entry(item["id"].as_str().unwrap())
                    .or_insert_with(|| default.clone());
            }
        }
    }
    // Text answers are cleaned before the plan exists, so the digest covers exactly what gets written.
    texts(&mut a)?;
    let root = validate(&a)?;
    let mut files = json!({});
    let mut conflicts = vec![];
    let mut dirs = vec![];
    if a["workspace"] != "keep" {
        let generated = generate(&a)?;
        for dir in folders(&a, &generated) {
            let p = root.join(&dir);
            local::check(&p)?;
            if !p.try_exists()? {
                dirs.push(dir)
            } else {
                ensure!(p.is_dir(), "folder conflict at {dir}")
            }
        }
        for (name, body) in generated {
            let before = snapshot(&root.join(&name))?;
            let action = if before == "absent" {
                "create"
            } else if before == hash(&body) {
                "unchanged"
            } else {
                conflicts.push(name.clone());
                "skip"
            };
            files[&name] = json!({"before":before,"action":action,"content":body});
        }
    }
    let mut plan = json!({
        "schemaVersion":2,"templateVersion":2,"answers":a,"directories":dirs,
        "files":files,"conflicts":conflicts,
        "journal":if dirs.is_empty() && !files.as_object().unwrap().values().any(|v|v["action"]=="create"){Value::Null}else{json!(".kinlink/{digest}.json")}
    });
    let digest = hash(&plan.to_string());
    plan["digest"] = json!(digest);
    plan["planId"] = json!(digest);
    Ok(plan)
}
fn journal(root: &Path, p: &Value) -> Result<PathBuf> {
    let id = p["digest"].as_str().ok_or(anyhow!("missing digest"))?;
    ensure!(
        id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid digest"
    );
    let path = root.join(format!(".kinlink/{id}.json"));
    local::check(&path)?;
    Ok(path)
}
pub fn verify(p: Value) -> Result<Value> {
    ensure!(
        preview(p["answers"].clone())? == p,
        "stale or modified plan"
    );
    Ok(p)
}
pub fn apply(p: Value) -> Result<Value> {
    let a = &p["answers"];
    let root = validate(a)?;
    ensure!(a["workspace"] != "preview", "preview only");
    let j = journal(&root, &p)?;
    if j.try_exists()? {
        ensure!(snapshot(&j)? == hash(&p.to_string()), "journal mismatch");
        let current = preview(a.clone())?;
        return Ok(
            json!({"created":[],"skipped":current["conflicts"],"rollbackId":p["digest"],"repeat":true}),
        );
    }
    verify(p.clone())?;
    let mut dirs = vec![];
    let mut made = vec![];
    let result = (|| -> Result<()> {
        for d in p["directories"].as_array().unwrap() {
            let dir = root.join(d.as_str().unwrap());
            local::check(&dir)?;
            fs::create_dir(&dir)?;
            dirs.push(dir);
        }
        for (name, v) in p["files"].as_object().unwrap() {
            if v["action"] == "create" {
                create(&root.join(name), v["content"].as_str().unwrap())?;
                made.push(name);
            }
        }
        if !made.is_empty() || !dirs.is_empty() {
            create(&j, &p.to_string())?
        }
        Ok(())
    })();
    if let Err(e) = result {
        for name in made {
            let f = root.join(name);
            if snapshot(&f).ok() == Some(hash(p["files"][name]["content"].as_str().unwrap())) {
                let _ = fs::remove_file(f);
            }
        }
        for dir in dirs.iter().rev() {
            if local::check(dir).is_ok() {
                let _ = fs::remove_dir(dir);
            }
        }
        return Err(e);
    }
    Ok(
        json!({"created":made,"skipped":p["conflicts"],"rollbackId":if j.exists(){p["digest"].clone()}else{Value::Null}}),
    )
}
pub fn undo(p: Value) -> Result<Value> {
    let root = validate(&p["answers"])?;
    let j = journal(root.as_path(), &p)?;
    ensure!(snapshot(&j)? == hash(&p.to_string()), "no matching journal");
    let mut removed = vec![];
    let mut kept = vec![];
    // The plan itself says what was created: older plans stay removable after the templates change.
    for (name, v) in p["files"].as_object().ok_or(anyhow!("invalid plan"))? {
        if v["action"] != "create" {
            continue;
        }
        let f = root.join(name);
        if snapshot(&f)? == hash(v["content"].as_str().unwrap_or_default()) {
            fs::remove_file(f)?;
            removed.push(name.clone())
        } else {
            kept.push(name.clone())
        }
    }
    fs::remove_file(j)?;
    for d in p["directories"]
        .as_array()
        .ok_or(anyhow!("invalid plan"))?
        .iter()
        .rev()
    {
        let dir = root.join(d.as_str().unwrap_or("."));
        local::check(&dir)?;
        let _ = fs::remove_dir(dir);
    }
    Ok(json!({"removed":removed,"preserved":kept}))
}
