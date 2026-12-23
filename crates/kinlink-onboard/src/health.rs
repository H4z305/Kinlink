use super::*;
use regex::Regex;
use std::sync::OnceLock;
/// Always-loaded files (the L0 instruction files and the L1 router) stay under this many estimated tokens.
pub(crate) const L0_BUDGET: usize = 800;
fn secret() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?i)(sk-[a-z0-9_-]{12,}|gh[pousr]_[a-z0-9_]{12,}|github_pat_[a-z0-9_]{12,}|AKIA[A-Z0-9]{16}|(?:token|api[_ -]?key|password|secret)\s*[:=]\s*['"]?[^\s'"]{8,})"#,
        )
        .unwrap()
    })
}
pub(crate) fn looks_secret(s: &str) -> bool {
    secret().is_match(s)
}
/// A rough token count: about four ASCII characters or two other characters per token.
pub(crate) fn tokens(s: &str) -> usize {
    let ascii = s.chars().filter(char::is_ascii).count();
    ascii.div_ceil(4) + (s.chars().count() - ascii).div_ceil(2)
}
/// Habits that make an always-loaded instruction file longer without making agents better. Counts, not style
/// opinions: a file needs several of one kind before it is flagged. Returns the advice in English and Arabic.
fn bloat(body: &str) -> Vec<(&'static str, &'static str)> {
    static RE: OnceLock<[Regex; 5]> = OnceLock::new();
    let [shout, again, agents, rule, reason] = RE.get_or_init(|| {
        [
            r"\b(NEVER|ALWAYS|MUST|IMPORTANT|CRITICAL|WARNING|MANDATORY|ABSOLUTELY|DO NOT)\b",
            r"(?i)\b((double|triple)[- ]check|(verify|check|review|read) (it |this |everything |your work )?(again|twice|three times)|re-?verify)\b",
            r"(?i)\b(always|must|every (task|time|request))\b[^.\n]{0,60}\b(sub-?agents?|(spawn|launch|use) [^.\n]{0,20}agents)\b",
            r"(?i)\b(always|never|must|do not|don't)\b|دائما|دائمًا|أبدا|أبدًا|يجب|ممنوع",
            r"(?i)\b(because|so that|since|otherwise|to avoid|to keep|reason|why)\b|لأن|حتى|كي |لكي|بسبب|تجنب",
        ]
        .map(|r| Regex::new(r).unwrap())
    });
    // Fenced examples are quotations, not instructions.
    let text: Vec<&str> = body.split("```").step_by(2).flat_map(str::lines).collect();
    let count = |re: &Regex| text.iter().map(|l| re.find_iter(l).count()).sum::<usize>();
    let rules: Vec<_> = text.iter().filter(|l| rule.is_match(l)).collect();
    let bare = rules.iter().filter(|l| !reason.is_match(l)).count();
    let mut out = vec![];
    if count(shout) >= 4 {
        out.push((
            "Lower the volume: many rules here are in capitals. State each rule once in plain words.",
            "خفّف النبرة: قواعد كثيرة هنا بأحرف كبيرة. اكتب كل قاعدة مرة واحدة بكلمات عادية.",
        ));
    }
    if count(again) >= 2 {
        out.push((
            "Remove the repeated double-check steps. Name one check that proves the work, and when to run it.",
            "احذف خطوات إعادة التحقق المتكررة. اذكر فحصًا واحدًا يثبت صحة العمل ومتى يُجرى.",
        ));
    }
    if text.iter().any(|l| agents.find(l).is_some_and(|m| !m.as_str().to_lowercase().contains("not"))) {
        out.push((
            "Don't require subagents for every task. Say when a separate agent is worth its cost.",
            "لا تفرض وكلاء فرعيين لكل مهمة. اذكر متى يستحق الوكيل المنفصل تكلفته.",
        ));
    }
    if rules.len() >= 8 && bare * 4 > rules.len() * 3 {
        out.push((
            "Most rules here have no reason. Add a short why to the ones that matter and drop the rest.",
            "معظم القواعد هنا بلا سبب. أضف سببًا قصيرًا للمهم منها واحذف الباقي.",
        ));
    }
    out
}
/// Resolves a relative path inside the workspace. None when it climbs out of the root or isn't relative.
fn resolve(root: &Path, base: &Path, target: &str) -> Option<PathBuf> {
    let mut dest = base.to_owned();
    Path::new(target)
        .components()
        .all(|part| match part {
            std::path::Component::ParentDir => dest != root && dest.pop(),
            std::path::Component::Normal(v) => {
                dest.push(v);
                true
            }
            std::path::Component::CurDir => true,
            _ => false,
        })
        .then_some(dest)
}
/// The File column of a stage contract's Inputs table. None when there is no table with at least one row.
fn inputs(body: &str) -> Option<Vec<String>> {
    let lines: Vec<&str> = body.lines().collect();
    let head = lines.iter().position(|l| {
        l.starts_with('#')
            && matches!(
                l.trim_start_matches('#')
                    .trim()
                    .trim_end_matches(':')
                    .to_lowercase()
                    .as_str(),
                "inputs" | "المدخلات"
            )
    })?;
    let start = (head + 1..lines.len())
        .take_while(|&i| !lines[i].starts_with('#'))
        .find(|&i| lines[i].trim_start().starts_with('|'))?;
    let sep = lines.get(start + 1)?.trim();
    if !(sep.starts_with('|') && sep.contains('-') && sep.chars().all(|c| "|-: ".contains(c))) {
        return None;
    }
    let mut files = vec![];
    for row in lines[start + 2..]
        .iter()
        .take_while(|l| l.trim_start().starts_with('|'))
    {
        let cell = row.split('|').nth(2).unwrap_or("").trim().replace('`', "");
        let target = match (cell.find("]("), cell.rfind(')')) {
            (Some(i), Some(j)) if j > i => cell[i + 2..j].to_owned(),
            _ => cell,
        };
        files.push(target.split('#').next().unwrap_or("").trim().to_owned());
    }
    (!files.is_empty()).then_some(files)
}
type Flag<'a> = dyn FnMut(&str, &str, &Path, String, Option<String>, bool) + 'a;
/// Checks for a pipeline workspace: stage folders, contracts, Inputs tables and hand-off folders.
fn pipeline(root: &Path, fix: bool, flag: &mut Flag, created: &mut Vec<String>) -> Result<()> {
    let stages = root.join("stages");
    let router = root.join("CONTEXT.md");
    local::check(&router)?;
    if !router.is_file() {
        flag(
            "stages",
            "router",
            &router,
            "Add a root CONTEXT.md that links to every stage.".into(),
            Some("أضف ملف CONTEXT.md في الجذر يربط بكل مرحلة.".into()),
            false,
        );
    } else if router.metadata()?.len() > 65536 || tokens(&fs::read_to_string(&router)?) > L0_BUDGET
    {
        flag(
            "size",
            "budget",
            &router,
            format!(
                "Shorten the router to a table of stages: always-loaded files stay under {L0_BUDGET} estimated tokens."
            ),
            Some(format!(
                "اختصر الموجّه إلى جدول المراحل: الملفات الدائمة التحميل تبقى دون {L0_BUDGET} رمز تقريبا."
            )),
            false,
        );
    }
    let mut dirs: Vec<PathBuf> = vec![];
    for entry in fs::read_dir(&stages)?.take(200) {
        let e = entry?;
        let name = e.file_name().to_string_lossy().into_owned();
        let meta = fs::symlink_metadata(e.path())?;
        if name.starts_with('.') || local::linked(&meta) || !meta.is_dir() {
            continue;
        }
        dirs.push(e.path());
    }
    dirs.sort();
    let name_re = Regex::new(r"^(\d{2})-[a-z0-9][a-z0-9-]*$")?;
    let mut numbered: Vec<(u32, PathBuf)> = vec![];
    for d in &dirs {
        let name = d.file_name().unwrap().to_string_lossy().into_owned();
        match name_re.captures(&name) {
            Some(c) => numbered.push((c[1].parse()?, d.clone())),
            None => flag(
                "stages",
                "stage-name",
                d,
                "Rename the folder to NN-name, for example 03-draft, or move it out of stages/."
                    .into(),
                Some("أعد تسمية المجلد إلى NN-name مثل 03-draft، أو انقله خارج stages/.".into()),
                false,
            ),
        }
    }
    let nums: Vec<u32> = numbered.iter().map(|(n, _)| *n).collect();
    if !nums.iter().enumerate().all(|(i, n)| *n as usize == i + 1) {
        let list = nums
            .iter()
            .map(|n| format!("{n:02}"))
            .collect::<Vec<_>>()
            .join(", ");
        flag(
            "stages",
            "numbering",
            &stages,
            format!(
                "Stages are numbered {list}. Rename the folders so they run 01, 02, 03 with no gap or repeat, then update the Inputs rows that name them."
            ),
            Some(format!(
                "ترقيم المراحل {list}. أعد تسمية المجلدات لتكون 01 ثم 02 ثم 03 دون فجوة أو تكرار، ثم حدّث صفوف المدخلات التي تذكرها."
            )),
            false,
        );
    }
    let mut reads: Vec<Option<Vec<PathBuf>>> = vec![];
    for (_, d) in &numbered {
        let ctx = d.join("CONTEXT.md");
        local::check(&ctx)?;
        let mut read = None;
        if !ctx.is_file() {
            flag(
                "stages",
                "contract",
                &ctx,
                "Add a CONTEXT.md with an Inputs table, a Process and Outputs.".into(),
                Some("أضف ملف CONTEXT.md فيه جدول مدخلات وإجراء ومخرجات.".into()),
                false,
            );
        } else if ctx.metadata()?.len() > 262144 {
            flag(
                "stages",
                "contract",
                &ctx,
                "Shorten this contract: stage files stay under 256 KiB.".into(),
                Some("اختصر هذا العقد: ملفات المراحل تبقى دون 256 كيلوبايت.".into()),
                false,
            );
        } else {
            match inputs(&fs::read_to_string(&ctx)?) {
                None => flag(
                    "stages",
                    "inputs-table",
                    &ctx,
                    "Add an ## Inputs table with Source, File, Section and Why columns, with one row for each file this stage reads.".into(),
                    Some("أضف جدول ## المدخلات بأعمدة المصدر والملف والقسم والسبب، بصف لكل ملف تقرؤه المرحلة.".into()),
                    false,
                ),
                Some(files) => {
                    let mut ok = vec![];
                    let mut shown = 0;
                    for f in files.iter().filter(|f| !f.is_empty() && *f != "-" && !f.contains("://")) {
                        let dest = resolve(root, d, f).filter(|p| local::check(p).is_ok() && p.exists());
                        match dest {
                            Some(p) => ok.push(p),
                            None if shown < 3 => {
                                shown += 1;
                                flag(
                                    "stages",
                                    "inputs-missing",
                                    &ctx,
                                    format!("The Inputs table names {f}, which isn't there. Create the file or correct the path."),
                                    Some(format!("جدول المدخلات يذكر {f} وهو غير موجود. أنشئ الملف أو صحّح المسار.")),
                                    false,
                                );
                            }
                            None => {}
                        }
                    }
                    read = Some(ok);
                }
            }
        }
        reads.push(read);
        for sub in ["references", "output"] {
            let dir = d.join(sub);
            local::check(&dir)?;
            if fix && !dir.try_exists()? {
                fs::create_dir(&dir)?;
                created.push(
                    dir.strip_prefix(root)
                        .unwrap_or(&dir)
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
            if !dir.is_dir() {
                flag(
                    "stages",
                    "stage-folders",
                    &dir,
                    "Create this directory.".into(),
                    None,
                    true,
                );
            }
        }
    }
    // A stage's output is a hand-off, so some later stage has to read it. The last stage's output is the result.
    for (i, (_, d)) in numbered
        .iter()
        .enumerate()
        .take(numbered.len().saturating_sub(1))
    {
        let out = d.join("output");
        let later: Vec<_> = reads[i + 1..].iter().flatten().collect();
        if !later.is_empty()
            && !later
                .iter()
                .any(|files| files.iter().any(|f| f.starts_with(&out)))
        {
            flag(
                "stages",
                "orphan-output",
                &out,
                "No later stage reads this output. Add it to the next stage's Inputs table, or remove the folder.".into(),
                Some("لا تقرأ أي مرحلة لاحقة هذا المخرج. أضفه إلى جدول مدخلات المرحلة التالية، أو احذف المجلد.".into()),
                false,
            );
        }
    }
    // An output folder anywhere else under stages/ belongs to no stage contract.
    let mut walk = vec![(stages.clone(), 0)];
    let mut seen = 0;
    while let Some((dir, depth)) = walk.pop() {
        for entry in fs::read_dir(&dir)?.flatten() {
            seen += 1;
            let p = entry.path();
            let meta = fs::symlink_metadata(&p)?;
            if seen > 300 || !meta.is_dir() || local::linked(&meta) {
                continue;
            }
            let leaf = p.file_name().unwrap().to_string_lossy().to_lowercase();
            let valid_parent = numbered
                .iter()
                .any(|(_, d)| Some(d.as_path()) == p.parent())
                && p.parent().is_some_and(|d| d.join("CONTEXT.md").is_file());
            if leaf == "output" && !valid_parent {
                flag(
                    "stages",
                    "orphan-output",
                    &p,
                    "This output folder has no stage contract. Move its files into a stage's output/ folder, or delete it.".into(),
                    Some("مجلد المخرجات هذا بلا عقد مرحلة. انقل ملفاته إلى مجلد output/ لمرحلة، أو احذفه.".into()),
                    false,
                );
            } else if depth < 3 {
                walk.push((p, depth + 1));
            }
        }
    }
    Ok(())
}
pub fn run(root: &Path, fix: bool) -> Result<Value> {
    local::check(root)?;
    ensure!(root.is_dir(), "choose an existing workspace");
    let staged = {
        let s = root.join("stages");
        local::check(&s)?;
        s.is_dir()
    };
    let mut issues = vec![];
    let mut categories = if staged {
        json!({"instructions":15,"skills":10,"memory":5,"structure":10,"secrets":25,"size":10,"links":5,"stages":20})
    } else {
        json!({"instructions":20,"skills":15,"memory":10,"structure":10,"secrets":25,"size":10,"links":10})
    };
    let max = categories.clone();
    let mut issue = |category: &str,
                     check: &str,
                     path: &Path,
                     action: String,
                     fix_ar: Option<String>,
                     auto: bool| {
        categories[category] = json!(0);
        let mut v = json!({"category":category,"check":check,"path":path.strip_prefix(root).unwrap_or(path),"fix":action,"auto":auto});
        if let Some(ar) = fix_ar {
            v["fix_ar"] = json!(ar);
        }
        issues.push(v);
    };
    let mut created = vec![];
    let mut required = vec![];
    if !staged || root.join("projects").is_dir() {
        required.extend(["projects", "inbox", "outputs"]);
    }
    required.extend(["skills", "memory"]);
    if staged {
        required.extend(["stages", "_config", "shared"]);
    }
    for name in required {
        let dir = root.join(name);
        local::check(&dir)?;
        if fix && !dir.try_exists()? {
            fs::create_dir(&dir)?;
            created.push(name.to_owned())
        }
        if !dir.is_dir() {
            issue(
                "structure",
                "structure",
                &dir,
                "Create this directory.".into(),
                None,
                true,
            )
        }
    }
    for (name, cat) in [
        ("skills/index.md", "skills"),
        ("memory/README.md", "memory"),
    ] {
        let p = root.join(name);
        local::check(&p)?;
        if fix && p.parent().unwrap().is_dir() && !p.try_exists()? {
            create(
                &p,
                if cat == "skills" {
                    "# Skills\n\nList reviewed procedures here.\n"
                } else {
                    "# Memory\n\nIndex reviewed decisions with dates and sources.\n"
                },
            )?;
            created.push(name.to_owned())
        }
        if !p.is_file() || p.metadata()?.len() == 0 {
            issue(
                cat,
                cat,
                &p,
                "Create a nonempty index with links to reviewed entries.".into(),
                None,
                true,
            )
        }
    }
    let mut baseline = None;
    for name in ["CLAUDE.md", "AGENTS.md"] {
        let p = root.join(name);
        local::check(&p)?;
        if !p.is_file() || p.metadata()?.len() == 0 {
            issue(
                "instructions",
                "instructions",
                &p,
                "Add concise scope, approval and verification rules.".into(),
                None,
                false,
            );
            continue;
        }
        let body = if p.metadata()?.len() > 65536 {
            None
        } else {
            Some(fs::read_to_string(&p)?)
        };
        let estimate = body.as_deref().map_or(usize::MAX, tokens);
        if estimate > L0_BUDGET {
            let about = if estimate == usize::MAX {
                "far over".to_owned()
            } else {
                format!("about {estimate} tokens")
            };
            issue(
                "size",
                "budget",
                &p,
                format!(
                    "This always-loaded file is {about}; keep it under {L0_BUDGET}. Move detail into linked files that are read only when needed."
                ),
                Some(format!(
                    "هذا الملف الدائم التحميل {}؛ أبقه دون {L0_BUDGET} رمز. انقل التفاصيل إلى ملفات مرتبطة تُقرأ عند الحاجة فقط.",
                    if estimate == usize::MAX {
                        "يتجاوز الحد كثيرا".to_owned()
                    } else {
                        format!("نحو {estimate} رمزا")
                    }
                )),
                false,
            );
            continue;
        }
        let body = body.unwrap();
        if body.trim().is_empty() || baseline.as_ref().is_some_and(|b| b != &body) {
            issue(
                "instructions",
                "instructions",
                &p,
                "Compare both entry points and align their shared rules.".into(),
                None,
                false,
            )
        }
        // The two entry points usually match, so say it once.
        if baseline.as_ref() != Some(&body) {
            for (en, ar) in bloat(&body) {
                issue("size", "bloat", &p, en.into(), Some(ar.into()), false);
            }
        }
        baseline = Some(body);
    }
    if staged {
        let mut flag = |c: &str, k: &str, p: &Path, f: String, ar: Option<String>, auto: bool| {
            issue(c, k, p, f, ar, auto)
        };
        pipeline(root, fix, &mut flag, &mut created)?;
    }
    let links = Regex::new(r"\]\(([^)\n]+)\)")?;
    let mut dirs = vec![(root.to_owned(), 0)];
    let mut budget = 500;
    let mut truncated = false;
    while let Some((dir, depth)) = dirs.pop() {
        if budget == 0 {
            truncated = true;
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            truncated = true;
            continue;
        };
        for entry in entries.take(budget) {
            budget -= 1;
            let e = entry?;
            let p = e.path();
            let n = e.file_name().to_string_lossy().to_lowercase();
            if n.starts_with(".env") || n.ends_with(".pem") || n.ends_with(".key") {
                issue(
                    "secrets",
                    "secrets",
                    &p,
                    "Move credentials to a private store and rotate exposed values.".into(),
                    None,
                    false,
                );
                continue;
            }
            if local::excluded(&n) && n != "notes" {
                continue;
            }
            let m = fs::symlink_metadata(&p)?;
            if local::linked(&m) {
                continue;
            }
            if m.is_dir() {
                if dir == root.join("skills") {
                    let skill = p.join("SKILL.md");
                    local::check(&skill)?;
                    if !skill.is_file() {
                        issue(
                            "skills",
                            "skill",
                            &p,
                            "Add SKILL.md with a name and description.".into(),
                            None,
                            false,
                        )
                    }
                }
                if depth < 5 {
                    dirs.push((p, depth + 1))
                } else {
                    truncated = true
                }
                continue;
            }
            if !m.is_file() || !n.ends_with(".md") {
                continue;
            }
            if m.len() > 262144 {
                truncated = true;
                continue;
            }
            let Ok(body) = fs::read_to_string(&p) else {
                truncated = true;
                continue;
            };
            if n == "skill.md"
                && (!body.starts_with("---")
                    || !["name:", "description:"].iter().all(|key| {
                        body.lines()
                            .any(|l| l.strip_prefix(key).is_some_and(|v| !v.trim().is_empty()))
                    }))
            {
                issue(
                    "skills",
                    "skill",
                    &p,
                    "Add name and description to the skill front matter.".into(),
                    None,
                    false,
                )
            }
            if looks_secret(&body) {
                issue(
                    "secrets",
                    "secrets",
                    &p,
                    "Remove the suspected token and rotate it if genuine.".into(),
                    None,
                    false,
                )
            }
            for c in links.captures_iter(&body) {
                let target = c[1].split('#').next().unwrap();
                if target.is_empty() || target.contains(':') || target.starts_with(['/', '\\']) {
                    continue;
                }
                let dest = resolve(root, p.parent().unwrap(), target);
                if dest.is_none_or(|d| local::check(&d).is_err() || !d.exists()) {
                    issue(
                        "links",
                        "links",
                        &p,
                        "Repair the missing or out-of-scope relative link.".into(),
                        None,
                        false,
                    );
                    break;
                }
            }
        }
    }
    let score: u64 = categories
        .as_object()
        .unwrap()
        .values()
        .filter_map(Value::as_u64)
        .sum();
    Ok(
        json!({"schemaVersion":2,"score":score,"categories":categories,"max":max,"layout":if staged{"pipeline"}else{"projects"},"issues":issues,"created":created,"partial":truncated||budget==0}),
    )
}

#[test]
fn bloat_lint() {
    assert!(bloat("# Rules\n\nKeep answers short, because the owner reads on a phone.\nNever push without asking.\nAlways run the tests before handing over.\n").is_empty());
    let hits = |s: &str| bloat(s).len();
    assert_eq!(hits("NEVER guess. ALWAYS ask. You MUST stop. This is CRITICAL."), 1);
    assert_eq!(hits("Double-check the result.\nThen verify it again."), 1);
    assert_eq!(hits("Always launch three subagents for every task."), 1);
    assert_eq!(hits("You must not use subagents here."), 0);
    assert_eq!(hits(&"Never do that.\n".repeat(8)), 1);
    assert_eq!(hits(&"Never do that, because it breaks the build.\n".repeat(8)), 0);
    assert_eq!(hits(&"لا تفعل ذلك أبدا.\n".repeat(8)), 1);
    // Quoted examples do not count.
    assert_eq!(hits("```\nNEVER ALWAYS MUST CRITICAL\n```\nPlain text."), 0);
    println!("PASS instruction lint: capitals, repeated checks, forced subagents and rules without a reason");
}
