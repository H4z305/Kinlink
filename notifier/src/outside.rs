//! The one way this program reads JSON. Friends, relays, Cloudflare, Telegram, AI tools, invites, templates and update
//! feeds all write text that ends up here, so the check cannot be forgotten: a test refuses any other JSON parsing.
//!
//! A parser walks into nested values one call at a time. Running out of stack ends the whole process and cannot be
//! caught, so nesting is counted on the raw bytes first, without recursion.
//!
//! serde_json also has names of its own. An object with the key `$serde_json::private::RawValue` holds text that it
//! parses again, from depth zero, and that is how a small message once reached any depth (RUSTSEC-2026-0650). No
//! message of ours has such a key, so one is refused wherever it stands, also when it is written with escapes.
use anyhow::{Result, ensure};
use serde::de::DeserializeOwned;

/// Our own messages stay under 16. AI tools and Cloudflare nest a little deeper.
pub const DEPTH: usize = 64;
const PRIVATE: &str = "$serde_json::";

pub fn json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    check(bytes)?;
    Ok(serde_json::from_slice(bytes)?)
}
pub fn text<T: DeserializeOwned>(s: &str) -> Result<T> {
    json(s.as_bytes())
}
/// Counts brackets outside strings and looks at every key. Whether it is valid JSON is for the parser to say.
fn check(b: &[u8]) -> Result<()> {
    let (mut i, mut depth) = (0, 0usize);
    while i < b.len() {
        match b[i] {
            b'[' | b'{' => {
                depth += 1;
                ensure!(depth <= DEPTH, "nested too deeply");
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            b'"' => {
                let start = i;
                let mut escaped = false;
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        escaped = true;
                        i += 1;
                    }
                    i += 1;
                }
                let end = (i + 1).min(b.len());
                let key = b[end..].iter().find(|c| !c.is_ascii_whitespace()) == Some(&b':');
                if key {
                    let raw = &b[start..end];
                    let private = if escaped {
                        // Only a string is read here, which needs no depth.
                        serde_json::from_slice::<String>(raw)?.starts_with(PRIVATE)
                    } else {
                        raw[1..].starts_with(PRIVATE.as_bytes())
                    };
                    ensure!(!private, "reserved name");
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    #[test]
    fn hardening_b1_depth_is_counted_before_parsing() {
        let nest = |n: usize| format!("{}1{}", "[".repeat(n), "]".repeat(n));
        assert!(text::<Value>(&nest(DEPTH)).is_ok());
        assert!(text::<Value>(&nest(DEPTH + 1)).is_err());
        // Far more than any stack holds, with and without an end.
        for bad in [nest(1_000_000), "[".repeat(1_000_000), "{\"a\":".repeat(1_000_000)] {
            assert_eq!(text::<Value>(&bad).unwrap_err().to_string(), "nested too deeply");
        }
        // Brackets that people write are text, not nesting.
        let words = serde_json::json!({"text":"[[{{".repeat(500),"quote":"\\\"[".repeat(500)}).to_string();
        assert!(text::<Value>(&words).is_ok());
        for broken in ["\"", "\"\\", "{\"a", "", "]]]]", "{\"\\u12\":1}"] {
            assert!(text::<Value>(broken).is_err(), "{broken}");
        }
    }
    #[test]
    fn hardening_b1_names_of_the_parser_are_refused() {
        for key in ["$serde_json::private::RawValue", "\\u0024serde_json::private::RawValue", "$serde_json::private::Number", "$serde\\u005fjson::x"] {
            for raw in [format!("{{\"{key}\":\"[1]\"}}"), format!("[{{\"a\":{{\"{key}\" \n\t: \"1\"}}}}]")] {
                assert_eq!(text::<Value>(&raw).unwrap_err().to_string(), "reserved name", "{raw}");
            }
        }
        // As a value it is only a word.
        assert!(text::<Value>(r#"{"a":"$serde_json::private::RawValue"}"#).is_ok());
    }
}
