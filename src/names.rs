//! The owner's own names for friends. One rule for the core and the window.
use super::*;

/// Characters, as people count them, and the bytes they may take.
const CHARS: usize = 48;
const BYTES: usize = 192;

/// Trimmed, with one space where there were several. The name is refused, never repaired, when it holds anything that
/// can't be seen, moves other text around, or could pass for something else than a name.
pub fn tidy(name: &str) -> Result<String> {
    ensure!(!name.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') || review::hidden(c) && !joiner(c)), Reason::BadText);
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(
        (1..=CHARS).contains(&name.chars().count())
            && name.len() <= BYTES
            && name.chars().any(char::is_alphanumeric)
            && name.chars().all(|c| c == ' ' || joiner(c) || is_mark(c) || c.is_alphanumeric() || PUNCTUATION.contains(c))
            // "own" is what AI tools call the owner's own shelf.
            && !name.eq_ignore_ascii_case("own")
            && !is_id(&name),
        Reason::BadText
    );
    Ok(name)
}
/// Marks that belong to a letter, such as Arabic vowels. Rust has no name for them, so the common blocks are listed.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{034e}' | '\u{0350}'..='\u{036f}' | '\u{0610}'..='\u{061a}' | '\u{064b}'..='\u{065f}' | '\u{0670}' | '\u{0900}'..='\u{0903}' | '\u{093a}'..='\u{094f}')
}
/// Persian and several Indian scripts need these two between letters.
fn joiner(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}')
}
const PUNCTUATION: &str = "-_.,'’()&+!?،؟·";
/// Text that could be a device ID is one.
fn is_id(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
/// A friend as the page may name one: a name that could exist, or a device ID.
pub fn known_form(s: &str) -> bool {
    is_id(s) || tidy(s).is_ok_and(|t| t == s)
}
impl State {
    /// The name in its final form, unless another friend has it. Someone the owner unpaired gives theirs up.
    pub(super) fn new_name(&self, name: &str, of: Option<&str>) -> Result<String> {
        let name = tidy(name)?;
        // Two names that look the same are the same, whatever joins their letters.
        let plain = |s: &str| s.chars().filter(|c| !joiner(*c)).collect::<String>().to_lowercase();
        let low = plain(&name);
        ensure!(
            !self.peers.iter().any(|(id, p)| !p.revoked && Some(id.as_str()) != of && plain(&p.alias) == low),
            Reason::BadText
        );
        Ok(name)
    }
    /// Only on this PC. Nothing goes to the friend, and everything kept about them follows the ID.
    pub(super) fn rename(&mut self, who: &str, name: &str) -> Result<Value> {
        let id = self.resolve(who)?;
        ensure!(!self.peers[&id].practice, "practice friend");
        let mut peer = self.peers[&id].clone();
        peer.alias = self.new_name(name, Some(&id))?;
        self.store.record("friend renamed", &id)?;
        self.store.save(&id, &peer)?;
        let alias = peer.alias.clone();
        self.peers.insert(id.clone(), peer);
        Ok(json!({"id":id,"alias":alias}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_people_use() {
        for (typed, kept) in [
            ("Sam", "Sam"),
            ("  Sam   Example ", "Sam Example"),
            ("سالم المثال", "سالم المثال"),
            ("مُحَمَّد", "مُحَمَّد"),
            ("O'Neil, J. (work)", "O'Neil, J. (work)"),
            ("Zoë-2", "Zoë-2"),
            ("علی\u{200c}رضا", "علی\u{200c}رضا"),
            ("山田", "山田"),
        ] {
            assert_eq!(tidy(typed).unwrap(), kept);
        }
        assert_eq!(tidy(&"ب".repeat(48)).unwrap().chars().count(), 48);
    }
    #[test]
    fn names_that_could_mislead() {
        let id = SecretKey::from_bytes(&random()).public().to_string();
        for bad in [
            "", "   ", "a\nb", "a\tb", "a\u{202e}b", "a\u{200b}b", "a\u{2066}b", "\u{feff}a", "a\u{0}", "a\u{e0041}", "a\u{2028}b", "...", "\u{200d}",
            "<b>", "a\"b", "a`b", "$(x)", "a|b", "a\\b", "a/b", "a:b", "{a}", "own", "Own", "a%b", "a;b", &id, &id.to_uppercase(), &"ب".repeat(49), &"😀".repeat(3),
        ] {
            assert!(tidy(bad).is_err(), "{bad:?}");
        }
    }
    #[test]
    fn rename_keeps_the_friend() -> Result<()> {
        let (home, mut st) = telegram::tests::fixture()?;
        let before = st.peers["peer"].clone();
        let second = Peer { alias: "Rana".into(), ..before.clone() };
        st.peers.insert("second".into(), second);
        for taken in ["Rana", "rana", " RANA "] {
            assert_eq!(st.rename("Bob", taken).unwrap_err().downcast_ref(), Some(&Reason::BadText), "{taken}");
        }
        st.rename("Bob", "bob")?;
        let v = st.local(&["rename".into(), "bob".into(), " أبو  سالم ".into()])?;
        assert_eq!(v["alias"], "أبو سالم");
        assert_eq!(st.resolve("أبو سالم")?, "peer");
        assert!(st.resolve("Bob").is_err());
        let after = &st.peers["peer"];
        assert!(after.epoch == before.epoch && after.trust == before.trust && after.commit == before.commit);
        // Kept over a restart, and a name is free again once its owner is gone.
        assert_eq!(st.store.peers()?["peer"].alias, "أبو سالم");
        st.peers.get_mut("second").unwrap().revoked = true;
        st.rename("peer", "Rana")?;
        drop(st);
        std::fs::remove_dir_all(home)?;
        Ok(())
    }
}
