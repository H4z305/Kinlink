//! Kinlink as a tool of the owner's AIs: every change shown word for word first, one approval, a result for each, and a way back
//! for each. A program's own command makes the change where it has one. Where its makers document a file instead, one entry is
//! added to that file and every other character stays.
use super::*;
use board::link;

/// Where the entry stands: the file, and the names that lead to it.
fn file(pc: &Pc, ai: &Ai) -> Option<(PathBuf, Paths)> {
    let (at, names) = match ai.tools {
        Tools::Command { seen: Seen::Json(at, names), .. } => (at, names),
        Tools::File(at, _) => (at, USUAL),
        _ => return None,
    };
    Some((pc.at(&[at]).next()?, names))
}
fn read(p: &Path) -> Result<String> {
    match fs::read_to_string(p) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}
/// Puts a value at the end of a path of names, or takes it away.
pub(super) fn nested(text: &str, path: &[&str], raw: Option<&str>) -> Result<String> {
    let Some((first, rest)) = path.split_first() else { return usage::with_key(text, "kinlink", raw) };
    let inner = usage::under_key(text, first);
    if inner.is_none() && raw.is_none() {
        return Ok(text.into());
    }
    let inner = nested(inner.unwrap_or("{}"), rest, raw)?;
    usage::with_key(text, first, Some(&inner))
}
fn entry(text: &str, at: Paths) -> Result<Option<Value>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let v: Value = outside::text(text.trim_start_matches('\u{feff}'))?;
    Ok(at.iter().map(|p| p.iter().fold(&v, |v, k| &v[*k])["kinlink"].clone()).find(|v| !v.is_null()))
}
/// Hermes keeps YAML. Its `kinlink` entry is the lines set deeper below its name.
pub(super) fn yaml(text: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|l| l.trim_end() != "mcp_servers:").skip(1).take_while(|l| l.is_empty() || l.starts_with([' ', '#']));
    lines.find(|l| l.trim_end() == "  kinlink:")?;
    Some(lines.take_while(|l| l.starts_with("   ")).collect::<Vec<_>>().join("\n"))
}
/// absent, ours, other for an entry someone else wrote, or why it can't be known.
fn state(pc: &Pc, ai: &Ai, exe: Option<&Path>, own: &[String]) -> &'static str {
    let say = |said: Option<String>| said.map_or("absent", |s| if link::ours(&s, own) { "ours" } else { "other" });
    match ai.tools {
        Tools::Command { seen: Seen::Asked, .. } => exe.map_or("no_agent", |e| link::state(e, own)),
        Tools::Command { seen: Seen::Yaml(places), .. } => pc.at(places).next().and_then(|p| read(&p).ok()).map_or("unreadable", |t| say(yaml(&t))),
        _ => {
            let Some((p, at)) = file(pc, ai) else { return "unreadable" };
            read(&p).and_then(|t| entry(&t, at)).map_or("unreadable", |e| say(e.map(|e| e.to_string())))
        }
    }
}
/// The words after the program's name that add Kinlink.
pub(super) fn adding(add: &[&str], own: &[String]) -> Vec<String> {
    add.iter().flat_map(|w| match *w {
        "{kl}" => vec![own[0].clone()],
        "{args}" => own[1..].to_vec(),
        w => match w.strip_prefix('{').and_then(|w| w.strip_suffix("args}")) {
            Some(before) => own[1..].iter().map(|a| format!("{before}{a}")).collect(),
            None => vec![w.to_owned()],
        },
    }).collect()
}
fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|s| s.to_string()).collect()
}
pub(super) fn line(exe: &Path, words: &[String]) -> String {
    let quote = |s: &str| if s.contains([' ', '&', '(', ')']) { format!("\"{s}\"") } else { s.to_owned() };
    std::iter::once(quote(&exe.file_stem().unwrap_or_default().to_string_lossy())).chain(words.iter().map(|w| quote(w))).collect::<Vec<_>>().join(" ")
}
/// What an entry in a documented file looks like.
fn value(ai: &Ai, own: &[String]) -> Result<String> {
    let Tools::File(_, more) = ai.tools else { bail!("no file") };
    let mut v = json!({"command":own[0],"args":own[1..]});
    for (k, raw) in more {
        v[*k] = outside::text(raw)?;
    }
    Ok(v.to_string())
}
/// Everything the page shows about one AI. With `state` "absent" it holds the exact change.
fn look(home: &Path, pc: &Pc, f: &Found) -> Result<Value> {
    let ai = known(&f.id)?;
    let base = |state: &str| json!({"id":ai.id,"name":ai.name,"state":state});
    if ai.tools == Tools::No {
        return Ok(base("none"));
    }
    let exe = f.path.as_deref();
    let command = matches!(ai.tools, Tools::Command { .. });
    if command && exe.is_none() || f.why == "starter" {
        return Ok(base("no_agent"));
    }
    let own = link::server(home, ai.id)?;
    let mut v = base(state(pc, ai, exe, &own));
    // Whether Kinlink itself has to write in a file, now or for the way back.
    let mut writes = true;
    match (ai.tools, exe) {
        (Tools::Command { add, undo, yes, .. }, Some(exe)) => {
            writes = undo.is_empty();
            v["change"] = json!(line(exe, &adding(add, &own)));
            v["asks_back"] = json!(yes);
            v["undo"] = json!((!writes).then(|| line(exe, &words(undo))));
        }
        _ => v["change"] = json!(format!("\"kinlink\": {}", value(ai, &own)?)),
    }
    if writes && let Some((p, _)) = file(pc, ai) {
        v[if command { "undo_file" } else { "file" }] = json!(p);
    }
    Ok(v)
}
/// The owner's yes covers these words and no others.
fn digest(items: &[Value]) -> String {
    let all: Vec<_> = items.iter().map(|v| (&v["id"], &v["change"], &v["file"])).collect();
    blake3::hash(json!(all).to_string().as_bytes()).to_hex().to_string()
}
fn write(p: &Path, old: &str, new: &str) -> Result<()> {
    // The file may be a link to where the owner keeps their settings. The link stays.
    let p = &fs::canonicalize(p).unwrap_or(p.into());
    let dir = p.parent().ok_or(anyhow!("folder"))?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(new.as_bytes())?;
    ensure!(read(p)? == old, "changed meanwhile");
    tmp.persist(p)?;
    Ok(())
}
fn run(exe: Option<&Path>, words: &[String], yes: bool) -> Result<()> {
    // One that asks back gets the answer the owner has just given.
    let input: Option<&[u8]> = yes.then_some(b"y\n");
    let words: Vec<_> = words.iter().map(String::as_str).collect();
    link::call(exe.ok_or(anyhow!("gone"))?, &words, input).map(|_| ()).ok_or(anyhow!("no answer"))
}
fn add_one(home: &Path, pc: &Pc, ai: &Ai, exe: Option<&Path>) -> Result<()> {
    let own = link::server(home, ai.id)?;
    if let Tools::Command { add, yes, .. } = ai.tools {
        return run(exe, &adding(add, &own), yes);
    }
    let (p, at) = file(pc, ai).ok_or(anyhow!("no file"))?;
    let old = read(&p)?;
    write(&p, &old, &nested(&old, at[0], Some(&value(ai, &own)?))?)
}
fn undo_one(pc: &Pc, ai: &Ai, exe: Option<&Path>) -> Result<()> {
    if let Tools::Command { undo: undo @ [_, ..], yes, .. } = ai.tools {
        return run(exe, &words(undo), yes);
    }
    let (p, at) = file(pc, ai).ok_or(anyhow!("no file"))?;
    let old = read(&p)?;
    let new = at.iter().try_fold(old.clone(), |t, path| nested(&t, path, None))?;
    write(&p, &old, &new)
}
pub(super) fn command(home: &Path, pc: &Pc, a: &[&str]) -> Result<Value> {
    // Of two that share a file, one is enough.
    let here = || -> Vec<Found> {
        let mut files = std::collections::HashSet::new();
        let fresh = |f: &Found| known(&f.id).is_ok_and(|ai| !matches!(ai.tools, Tools::File(at, _) if !files.insert(at)));
        all(pc, &kept(home), &[]).into_iter().filter(|f| !f.hidden).filter({ let mut fresh = fresh; move |f| fresh(f) }).collect()
    };
    let looks = |found: &[Found]| -> Vec<Value> {
        std::thread::scope(|s| {
            let jobs: Vec<_> = found.iter().map(|f| s.spawn(move || look(home, pc, f))).collect();
            jobs.into_iter().filter_map(|j| j.join().ok()?.ok()).collect()
        })
    };
    let ticked = |ids: &str| -> Result<(Vec<Found>, Vec<Value>)> {
        let ids: Vec<String> = outside::text(ids)?;
        let mut found = here();
        found.retain(|f| ids.contains(&f.id));
        let mut items = looks(&found);
        items.retain(|v| v["state"] == "absent");
        Ok((found, items))
    };
    let one = |id: &str| here().into_iter().find(|f| f.id == id).ok_or(anyhow!("not on this PC"));
    match a {
        ["look"] => Ok(json!({"items":looks(&here())})),
        // Exactly the ticked ones, as they are at this moment. The page shows this list and the owner approves its digest.
        ["plan", ids] => { let (_, items) = ticked(ids)?; Ok(json!({"digest":digest(&items),"items":items})) }
        ["add", ids, approved] => {
            let (found, items) = ticked(ids)?;
            ensure!(!items.is_empty() && digest(&items) == *approved, "changed meanwhile");
            // One after the other, so that a failure stays with its own AI.
            let done = found.iter().filter(|f| items.iter().any(|v| v["id"] == f.id)).map(|f| {
                let ran = known(&f.id).and_then(|ai| add_one(home, pc, ai, f.path.as_deref())).is_ok();
                // What counts is what is there now, not what a program said.
                let now = look(home, pc, f).unwrap_or_default();
                json!({"id":f.id,"ok":now["state"] == "ours","ran":ran,"state":now["state"]})
            }).collect::<Vec<_>>();
            Ok(json!(done))
        }
        ["undo", id] => {
            let (f, ai) = (one(id)?, known(id)?);
            ensure!(look(home, pc, &f)?["state"] == "ours", "not ours");
            let ran = undo_one(pc, ai, f.path.as_deref()).is_ok();
            let now = look(home, pc, &f)?;
            Ok(json!({"id":id,"ok":now["state"] == "absent","ran":ran,"state":now["state"]}))
        }
        ["test", id] => {
            ensure!(look(home, pc, &one(id)?)?["state"] == "ours", "not ours");
            Ok(json!(link::test(home, id)?))
        }
        _ => bail!("unknown command"),
    }
}
