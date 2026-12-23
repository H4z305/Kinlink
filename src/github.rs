//! The star button and public feedback. Only builds made with a repository address have them, and a
//! build that pins feedback to one PC never does (see `feedback.rs`, `lib.rs`).
use super::*;

/// The public page. Fixed when the app is built, never read from a file, a friend or the window.
const REPO: Option<&str> = option_env!("KINLINK_REPO_URL");
const PINNED: Option<&str> = option_env!("KINLINK_FEEDBACK_TO");
/// GitHub refuses longer addresses. Beyond this the owner pastes the text on the page instead.
const LONGEST: usize = 8000;
/// Days of real use before the one question about a star.
const DAYS: u64 = 5;
const STATE: &str = "about.json";

fn public<'a>(repo: Option<&'a str>, pinned: Option<&str>) -> Option<&'a str> {
    repo.filter(|r| pinned.is_none_or(str::is_empty) && page(r).is_some())
}
/// Exactly `https://github.com/OWNER/NAME`. Returns the path.
fn page(repo: &str) -> Option<&str> {
    let path = repo.strip_prefix("https://github.com")?;
    let (owner, name) = path.strip_prefix('/')?.split_once('/')?;
    let plain = |s: &str, more: &[u8]| {
        (1..=100).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || more.contains(&b))
    };
    (plain(owner, b"-") && plain(name, b"-_.") && !name.starts_with('.')).then_some(path)
}
/// The address of the public page, or none in private, beta and unconfigured builds.
pub fn repo() -> Option<String> {
    // Debug builds may name one for tests; nothing in a release reads this.
    #[cfg(debug_assertions)]
    if let Ok(test) = std::env::var("KINLINK_TEST_REPO_URL") {
        return public(Some(&test), None).map(Into::into);
    }
    public(REPO, PINNED).map(Into::into)
}
/// The only two addresses the window may open: the page itself, and its new-issue form with a title and a text.
pub fn allowed(repo: &str, link: &str) -> bool {
    let (Some(path), Ok(url)) = (page(repo), url::Url::parse(link)) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("github.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && link.len() <= LONGEST
        && match url.query() {
            None => link == repo,
            Some(_) => {
                url.path() == format!("{path}/issues/new")
                    && url.query_pairs().map(|(k, _)| k.into_owned()).eq(["title", "body"])
            }
        }
}
/// A new-issue link holding exactly the owner's words. Text too long for a link is left out, and `false` says so.
pub fn issue(repo: &str, title: &str, body: &str) -> Result<(String, bool)> {
    ensure!((1..=200).contains(&title.trim().chars().count()) && body.len() <= 65536, "text");
    let link = |body: &str| {
        let mut url = url::Url::parse(&format!("{repo}/issues/new"))?;
        url.query_pairs_mut().append_pair("title", title).append_pair("body", body);
        Ok::<_, anyhow::Error>(String::from(url))
    };
    let mut out = (link(body)?, true);
    if out.0.len() > LONGEST {
        out = (link("")?, false);
    }
    ensure!(allowed(repo, &out.0), "link");
    Ok(out)
}
/// Kinds of private detail found in a text that is about to become public. The text itself is not changed.
pub fn private_details(text: &str) -> Vec<&'static str> {
    feedback::scrub(text).1
}
/// Counts one day of use and says whether to ask about a star now. The answer is yes once in the life of a
/// profile: it is written down before the window asks, and a file that can't be read or written means no.
pub fn visit(home: &Path, today: &str) -> bool {
    let file = home.join(STATE);
    let mut v = match std::fs::read(&file) {
        Ok(raw) => match outside::json::<Value>(&raw) {
            Ok(v) if v["days"].is_u64() && v["asked"].is_boolean() => v,
            _ => return false,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({"days":0,"last":"","asked":false}),
        Err(_) => return false,
    };
    if v["asked"] == true || v["last"] == today {
        return false;
    }
    let days = v["days"].as_u64().unwrap_or(0) + 1;
    v = json!({"days":days,"last":today,"asked":days >= DAYS});
    let part = home.join("about.json.tmp");
    std::fs::write(&part, v.to_string()).and_then(|()| std::fs::rename(part, file)).is_ok() && days >= DAYS
}
/// The owner used the star button, so the question is never needed.
pub fn starred(home: &Path) {
    let _ = std::fs::write(home.join(STATE), json!({"days":DAYS,"last":"","asked":true}).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: &str = "https://github.com/H4z305/Kinlink";

    #[test]
    fn github_only_public_builds_with_an_address_have_a_page() {
        assert_eq!(public(Some(PAGE), None), Some(PAGE));
        assert_eq!(public(Some(PAGE), Some("")), Some(PAGE));
        assert_eq!(public(None, None), None);
        assert_eq!(public(Some(PAGE), Some(&"ab".repeat(32))), None, "a beta build stays private");
        for bad in ["", "http://github.com/H4z305/Kinlink", "https://github.com/H4z305", "https://github.com/H4z305/Kinlink/", "https://github.com/H4z305/Kinlink/issues",
            "https://github.com/H4z305/Kinlink?x=1", "https://github.com/H4z305/Kinlink#x", "https://github.com:444/H4z305/Kinlink", "https://me@github.com/H4z305/Kinlink",
            "https://github.com.evil.example/owner/Kinlink", "https://evil.example/owner/Kinlink", "https://github.com/H4z305/..", "https://github.com//Kinlink", "https://github.com/H4z305/Kin link"] {
            assert_eq!(public(Some(bad), None), None, "{bad}");
        }
        println!("PASS github page: only a plain repository address counts, and beta or unset builds have none");
    }

    #[test]
    fn github_links_are_limited_to_the_page_and_its_new_issue_form() {
        assert!(allowed(PAGE, PAGE));
        assert!(allowed(PAGE, &format!("{PAGE}/issues/new?title=a&body=b")));
        for bad in ["", "calc.exe", "file:///C:/Windows/System32/calc.exe", "https://github.com", "https://github.com/H4z305/Kinlink/", "https://github.com/H4z305/Kinlink-evil",
            "https://github.com/other/Kinlink", "http://github.com/H4z305/Kinlink", "https://github.com:8443/H4z305/Kinlink", "https://a:b@github.com/H4z305/Kinlink",
            "https://github.com/H4z305/Kinlink#x", "https://github.com/H4z305/Kinlink?tab=x", "https://github.com/H4z305/Kinlink/issues/new", "https://github.com/H4z305/Kinlink/issues/new?title=a",
            "https://github.com/H4z305/Kinlink/issues/new?title=a&body=b&assignees=x", "https://github.com/H4z305/Kinlink/issues/new?body=b&title=a", "https://github.com/H4z305/Kinlink/settings?title=a&body=b",
            "https://github.com/H4z305/Kinlink/issues/new/../../settings?title=a&body=b", "https://github.com.evil.example/owner/Kinlink", "javascript:alert(1)//https://github.com/H4z305/Kinlink"] {
            assert!(!allowed(PAGE, bad), "{bad}");
        }
        println!("PASS github allowlist: the page and its new-issue form, nothing else");
    }

    #[test]
    fn github_issue_carries_exactly_the_owners_words() -> Result<()> {
        let body = "The board didn't load & said \"#1 = 100%\".\n\nاللوحة لا تفتح\nassignees=x&labels=y\r\n\nKinlink 1.0.0, Windows build 26200";
        let (link, full) = issue(PAGE, "Board: 50% done?&body=x", body)?;
        assert!(full && allowed(PAGE, &link));
        let sent: Vec<_> = url::Url::parse(&link)?.query_pairs().into_owned().collect();
        assert_eq!(sent, [("title".to_owned(), "Board: 50% done?&body=x".to_owned()), ("body".to_owned(), body.to_owned())]);
        let (long, full) = issue(PAGE, "Long", &"م".repeat(3000))?;
        assert!(!full && long.ends_with("?title=Long&body="), "too long for a link: the owner pastes it");
        assert!(issue(PAGE, "  ", "x").is_err() && issue(PAGE, &"x".repeat(201), "x").is_err() && issue("https://evil.example/a/b", "x", "x").is_err());
        assert_eq!(private_details("mail me at sam@example.org about C:\\Users\\Sam\\a.txt"), ["email", "path"]);
        println!("PASS github issue: title and text arrive exactly as written, with nothing added");
        Ok(())
    }

    #[test]
    fn github_star_is_asked_once_after_real_use() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for day in 1..=4 {
            assert!(!visit(dir.path(), &format!("2026-12-0{day}")));
            assert!(!visit(dir.path(), &format!("2026-12-0{day}")), "the same day counts once");
        }
        assert!(visit(dir.path(), "2026-12-09"));
        for day in 10..30 {
            assert!(!visit(dir.path(), &format!("2026-12-{day}")), "never twice");
        }
        std::fs::write(dir.path().join(STATE), "{")?;
        assert!(!visit(dir.path(), "2027-01-01"), "a damaged file means no");
        let other = tempfile::tempdir()?;
        starred(other.path());
        for day in 10..30 {
            assert!(!visit(other.path(), &format!("2026-12-{day}")), "someone who starred is never asked");
        }
        println!("PASS github star: asked once, on the fifth day of use, and never after a star");
        Ok(())
    }
}
