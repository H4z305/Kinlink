use super::*;
use std::fs;
const DEFAULT: &str = include_str!("../routing.json");
type Route = (String, String, String, String);
type Reader = fn(&Value) -> [Value; 2];
fn percent(w: &Value, key: &str, reset: &str) -> Value {
    json!({"used":w[key].as_f64().filter(|p|(0.0..=100.).contains(p)),"reset":w[reset].as_u64()})
}
fn codex(v: &Value) -> [Value; 2] {
    let r = &v["result"]["rateLimits"];
    [300, 10080].map(|mins| {
        ["primary", "secondary"]
            .iter()
            .map(|k| &r[k])
            .find(|w| w["windowDurationMins"] == mins)
            .map(|w| percent(w, "usedPercent", "resetsAt"))
            .unwrap_or(Value::Null)
    })
}
fn claude(v: &Value) -> [Value; 2] {
    ["five_hour", "seven_day"]
        .map(|k| percent(&v["rate_limits"][k], "used_percentage", "resets_at"))
}
fn manual(v: &Value) -> [Value; 2] {
    ["5h", "7d"].map(|k| percent(&v[k], "used", "reset"))
}
fn band(p: f64) -> usize {
    [70., 85., 95.].partition_point(|n| p >= *n)
}
fn sample(v: &Value, read: Reader, t: u64) -> Value {
    let stamp = v["observed_at"].as_u64().filter(|s| *s <= t);
    let stale = stamp.is_some_and(|s| t - s > usage::OLD);
    let mut worst = None;
    let mut incomplete = false;
    let names = ["GREEN", "AMBER", "RED", "CRITICAL"];
    let [short, week] = read(v).map(|w| {
        let b = w["used"]
            .as_f64()
            .filter(|_| stamp.is_some() && !stale && w["reset"].as_u64().is_none_or(|r| r > t))
            .map(band);
        incomplete |= b.is_none();
        worst = worst.max(b);
        json!({"used":w["used"],"reset":w["reset"],"band":b.map_or("UNKNOWN",|i|names[i])})
    });
    json!({"observed_at":stamp,"stale":stale,"incomplete":incomplete,"5h":short,"7d":week,"band":match worst{None=>"UNKNOWN",Some(0) if incomplete=>"UNKNOWN",Some(i)=>names[i]}})
}
fn advice(
    routes: &HashMap<String, Route>,
    pools: &Value,
    task: &str,
    author: &str,
) -> Result<Value> {
    ensure!(
        matches!(
            task,
            "trivial" | "everyday" | "architecture" | "security" | "ui" | "review"
        ),
        "unknown local class"
    );
    let mut route = routes.get(task).ok_or(anyhow!("missing route"))?;
    if task == "review" {
        ensure!(
            matches!(author, "codex" | "claude"),
            "specify author family"
        );
        if route.0 == author {
            route = routes
                .get("review_alt")
                .ok_or(anyhow!("missing alternate"))?
        }
        ensure!(route.0 != author, "no independent reviewer");
    }
    let (pool, model, effort, weight) = route;
    // Routine work gains little from the extremes: the lowest setting redoes work, the highest burns quota.
    let routine = matches!(task, "trivial" | "everyday" | "ui" | "review");
    let (effort, mut notes) = match effort.as_str() {
        "minimal" | "none" if routine => ("low", vec!["effort_raised"]),
        "xhigh" | "max" if routine => ("high", vec!["effort_lowered"]),
        e => (e, vec![]),
    };
    ensure!(
        pools.get(pool).is_some() && matches!(weight.as_str(), "light" | "medium" | "heavy"),
        "invalid route"
    );
    let p = &pools[pool];
    let heavy = weight == "heavy" || matches!(effort, "high" | "xhigh" | "max");
    let action = match p["band"].as_str() {
        Some("CRITICAL") => "stop_pool",
        Some("RED") if heavy || weight != "light" => "blocked_step_down",
        Some("AMBER") if p["7d"]["band"] == "AMBER" && heavy => "blocked_step_down",
        _ if p["incomplete"] == true => "review_bounded_only",
        Some("AMBER") => "dial_effort",
        _ => "go",
    };
    // Any switch this advice suggests costs a running session its warm prompt cache.
    if !notes.is_empty() || matches!(action, "stop_pool" | "blocked_step_down" | "dial_effort") {
        notes.push("cache_switch");
    }
    Ok(
        json!({"notes":notes,"origin":"owner","task":task,"pool":pool,"model":model,"effort":effort,"weight":weight,"action":action,"prompt":match action{
            "stop_pool"=>"Switch pool or wait",
            "blocked_step_down"=>"Step down, switch pool or wait",
            "review_bounded_only"=>"Review unknown usage before bounded work",
            _=>"How hard do you want to push this? Go / dial effort / step down"
        }}),
    )
}
pub fn report(home: &Path, args: &[String]) -> Result<Value> {
    ensure!(args.len() <= 2, "quota [class [author]]");
    let mut pools = json!({});
    for (name, read) in [
        ("codex", codex as Reader),
        ("claude", claude),
        ("manual", manual),
    ] {
        let path = home.join(format!("usage-{name}.json"));
        let v = fs::read(path)
            .ok()
            .and_then(|bytes| outside::json(&bytes).ok())
            .unwrap_or_default();
        pools[name] = sample(&v, read, now());
    }
    let raw = match fs::read_to_string(home.join("routing.json")) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DEFAULT.into(),
        Err(e) => return Err(e.into()),
    };
    let routes = outside::text(&raw)?;
    let plan = advice(
        &routes,
        &pools,
        args.first().map_or("everyday", String::as_str),
        args.get(1).map_or("", String::as_str),
    )?;
    Ok(json!({"pools":pools,"advice":plan,"tools":usage::states()}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thresholds() {
        for (p, b) in [(69, 0), (70, 1), (84, 1), (85, 2), (94, 2), (95, 3)] {
            assert_eq!(band(p as f64), b)
        }
        let mut v = json!({"observed_at":10,"5h":{"used":95},"7d":{"used":0}});
        assert_eq!(sample(&v, manual, 10 + usage::OLD)["band"], "CRITICAL");
        assert_eq!(sample(&v, manual, 11 + usage::OLD)["band"], "UNKNOWN");
        v["5h"]["used"] = json!(101);
        assert_eq!(sample(&v, manual, 11)["band"], "UNKNOWN");
    }
    #[test]
    fn effort_guardrails_and_cache_warning() {
        let fresh = json!({"observed_at":1,"5h":{"used":10},"7d":{"used":10}});
        let tight = json!({"observed_at":1,"5h":{"used":75},"7d":{"used":10}});
        let ask = |task: &str, effort: &str, usage: &Value| {
            let r = HashMap::from([(task.into(), ("claude".into(), "m".into(), effort.into(), "light".into()))]);
            let v = advice(&r, &json!({"claude":sample(usage, manual, 2)}), task, "codex").unwrap();
            (v["effort"].as_str().unwrap().to_owned(), v["notes"].clone())
        };
        for task in ["trivial", "everyday", "ui", "review"] {
            assert_eq!(ask(task, "minimal", &fresh), ("low".into(), json!(["effort_raised", "cache_switch"])));
            assert_eq!(ask(task, "max", &fresh), ("high".into(), json!(["effort_lowered", "cache_switch"])));
            assert_eq!(ask(task, "medium", &fresh), ("medium".into(), json!([])));
        }
        assert_eq!(ask("security", "max", &fresh), ("max".into(), json!([])));
        assert_eq!(ask("everyday", "medium", &tight).1, json!(["cache_switch"]));
        println!("PASS advisor: no extreme effort for routine work, and a cache warning with every suggested switch");
    }
    #[test]
    fn owner_only() {
        let r = outside::text(DEFAULT).unwrap();
        let v = json!({"observed_at":1,"5h":{"used":10},"7d":{"used":70},"peer":{"effort":"low","task":"trivial"}});
        let p = json!({"codex":sample(&v,manual,2),"claude":sample(&v,manual,2)});
        assert_eq!(
            advice(&r, &p, "architecture", "").unwrap()["action"],
            "blocked_step_down"
        );
        for author in ["codex", "claude"] {
            assert_ne!(advice(&r, &p, "review", author).unwrap()["pool"], author)
        }
    }
}
