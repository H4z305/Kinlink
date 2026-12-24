use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Listing,
    Skill,
    Template,
    Draft,
    Work,
    /// Body is a media manifest; the bytes travel in verified chunks (see media.rs).
    Image,
    Pdf,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub description: String,
    pub kind: Kind,
    pub level: Trust,
    pub version: u64,
    pub digest: String,
    pub body: String,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Hit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    pub id: String,
    pub description: String,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Shelf {
    pub epoch: u64,
    published: BTreeMap<String, Item>,
    staged: BTreeMap<String, Item>,
    #[serde(skip)]
    cache: HashMap<(String, u64, Vec<String>), Vec<Hit>>,
}
fn level(s: &str) -> Result<Trust> {
    Ok(serde_json::from_value(json!(s))?)
}
fn tokens(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
}
fn text(s: &str) -> bool {
    let lower = s.trim_start_matches('\u{feff}').trim_start().to_lowercase();
    !s.chars()
        .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
        && ![
            "%pdf-",
            "<svg",
            "gif87a",
            "gif89a",
            "data:image/",
            "data:application/pdf",
            "orca://pair",
            "-----begin private key",
            "authorization: bearer ",
            "api_key=",
        ]
        .iter()
        .any(|p| lower.contains(p))
}
#[test]
fn s6_hit_validation() {
    for description in [
        "\u{202e}name",
        "\u{200b}name",
        "\u{2800}name",
        "orca://pair",
        "",
        &"x".repeat(65536),
    ] {
        assert!(metadata("valid", description).is_err());
    }
    for id in ["", "a b", "../bad", &"x".repeat(49)] {
        assert!(metadata(id, "valid").is_err());
    }
    let mut hits = vec![
        Hit {
            id: "a".into(),
            description: "other".into(),
            score: Some(999.),
        },
        Hit {
            id: "b".into(),
            description: "match".into(),
            score: None,
        },
    ];
    rank(&mut hits, "match").unwrap();
    assert_eq!(hits[0].id, "b");
    assert_eq!(hits[1].score, Some(0.));
}
fn metadata(id: &str, description: &str) -> Result<()> {
    ensure!(!description.chars().any(review::hidden), "invisible character");
    ensure!(
        !id.is_empty()
            && id.len() <= 48
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
        "invalid id"
    );
    ensure!(
        !description.trim().is_empty() && description.len() <= 192 && text(description),
        "invalid description"
    );
    Ok(())
}
pub(super) fn rank(items: &mut Vec<Hit>, query: &str) -> Result<usize> {
    let words: std::collections::HashSet<_> = tokens(query).collect();
    for h in items.iter_mut() {
        metadata(&h.id, &h.description)?;
        h.score = Some(tokens(&h.description).filter(|w| words.contains(w)).count() as f64);
    }
    items.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap().then(a.id.cmp(&b.id)));
    limit_hits(items)
}
pub(super) fn limit_hits(items: &mut Vec<Hit>) -> Result<usize> {
    let before = items.len();
    items.truncate(50);
    // Count JSON escaping and separators against the result array budget.
    let mut bytes = 2;
    for (i, hit) in items.iter().enumerate() {
        bytes += serde_json::to_vec(hit)?.len() + usize::from(i > 0);
        if bytes > 12 * 1024 {
            items.truncate(i);
            break;
        }
    }
    Ok(before - items.len())
}
#[test]
fn s6_reply_limits() {
    let mut hits = vec![
        Hit {
            id: "a".into(),
            description: "match".into(),
            score: None
        };
        1500
    ];
    assert_eq!(rank(&mut hits, "match").unwrap(), 1450);
    assert_eq!(hits.len(), 50);
    for h in &mut hits {
        h.description = "a".repeat(192);
        h.id = "b".repeat(48);
    }
    assert!(rank(&mut hits, "a").unwrap() > 0);
    assert!(serde_json::to_vec(&hits).unwrap().len() <= 12 * 1024);
}
impl Item {
    pub fn validate(&self) -> Result<()> {
        let min = match self.kind {
            Kind::Listing => Trust::Stranger,
            Kind::Template | Kind::Skill | Kind::Work | Kind::Image | Kind::Pdf => Trust::Friend,
            Kind::Draft => Trust::Trusted,
        };
        ensure!(self.level >= min, "audience too broad");
        metadata(&self.id, &self.description)?;
        ensure!(
            self.body.len() <= 24576
                && text(&self.body)
                && (self.kind != Kind::Listing || self.body.is_empty()),
            "text only"
        );
        ensure!(
            self.version > 0 && self.digest == blake3::hash(self.body.as_bytes()).to_hex().as_str(),
            "invalid snapshot"
        );
        if self.kind == Kind::Template { bundle::inspect(&self.body)?; }
        if matches!(self.kind, Kind::Image | Kind::Pdf) {
            let m = media::Manifest::parse(&self.body)?;
            ensure!(m.is_pdf() == (self.kind == Kind::Pdf), "type mismatch");
        }
        Ok(())
    }
}
impl Shelf {
    /// Digests of every media blob a published or staged item points at.
    pub(super) fn media_refs(&self) -> Vec<String> {
        self.published
            .values()
            .chain(self.staged.values())
            .filter(|i| matches!(i.kind, Kind::Image | Kind::Pdf))
            .filter_map(|i| media::Manifest::parse(&i.body).ok().map(|m| m.sha256))
            .collect()
    }
    pub fn fetch(&self, key: &str, t: Trust) -> Result<&Item> {
        self.published
            .get(key)
            .filter(|i| i.level <= t)
            .ok_or(anyhow!("unavailable"))
    }
    pub fn visible(&self, t: Trust) -> impl Iterator<Item = &Item> {
        self.published.values().filter(move |i| i.level <= t)
    }
    pub fn search(&mut self, peer: &str, t: Trust, q: &str) -> Result<Vec<Hit>> {
        ensure!(q.len() <= 512, "query too long");
        let terms: Vec<_> = tokens(q).collect::<BTreeSet<_>>().into_iter().collect();
        let key = (peer.to_owned(), self.epoch, terms);
        if let Some(hits) = self.cache.get(&key) {
            ensure!(
                hits.iter().all(|h| self.fetch(&h.id, t).is_ok()),
                "unavailable"
            );
            return Ok(hits.clone());
        }
        let mut df = vec![0.; key.2.len()];
        let mut total = 0;
        let mut docs = vec![];
        for item in self.visible(t) {
            let mut freq = vec![0.; df.len()];
            let mut len = 0;
            for word in tokens(&item.id)
                .chain(tokens(&item.description))
                .chain(tokens(&item.body))
            {
                len += 1;
                if let Ok(k) = key.2.binary_search(&word) {
                    if freq[k] == 0. {
                        df[k] += 1.
                    }
                    freq[k] += 1.;
                }
            }
            total += len;
            docs.push((item, freq, len));
        }
        let n = docs.len() as f64;
        let avg = (total as f64 / n.max(1.)).max(1.);
        let mut ranked = vec![];
        for (i, freq, len) in docs {
            let mut score = 0.;
            for (f, d) in freq.iter().zip(&df) {
                let idf = ((n + 1.) / (d + 0.5)).ln();
                score += idf * f * 2.2 / (f + 1.2 * (0.25 + 0.75 * len as f64 / avg));
            }
            if score > 0. || df.is_empty() {
                ranked.push((
                    score,
                    Hit {
                        score: Some(score),
                        id: i.id.clone(),
                        description: i.description.clone(),
                    },
                ))
            }
        }
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let hits: Vec<_> = ranked.into_iter().map(|(_, h)| h).collect();
        if self.cache.len() >= 128 {
            self.cache.clear()
        }
        self.cache.insert(key, hits.clone());
        Ok(hits)
    }
}
impl State {
    pub fn manage(&mut self, a: &[String]) -> Result<Value> {
        if a == ["shelf", "list"] {
            return Ok(json!(self.shelf));
        }
        let next_epoch = self.shelf.epoch + 1;
        self.shelf.cache.clear();
        let mut next = self.shelf.clone();
        next.epoch = next_epoch;
        let mut change = None;
        let mut result = json!({"epoch":next.epoch});
        let audit = match a[0].as_str() {
            "trust" if a.len() == 3 => {
                let id = self.resolve(&a[1])?;
                ensure!(!self.peers[&id].practice, "practice friend");
                let mut peer = self.peers[&id].clone();
                peer.trust = level(&a[2])?;
                peer.asked = 0;
                if peer.trust != self.peers[&id].trust { 
                    peer.social.changed = now();
                }
                let log = json!({"peer":id,"from":self.peers[&id].trust,"to":peer.trust});
                change = Some((id, peer));
                log
            }
            "shelf" if a.len() >= 3 => {
                let id = &a[2];
                match a[1].as_str() {
                    "add" if (6..=7).contains(&a.len()) => {
                        let kind = serde_json::from_value(json!(a[3]))?;
                        ensure!(
                            (kind == Kind::Listing) == (a.len() == 6),
                            "listing takes no file; other types require a text file"
                        );
                        let body = a.get(6).cloned().unwrap_or_default();
                        let item = Item {
                            id: id.clone(),
                            kind,
                            level: level(&a[4])?,
                            description: a[5].clone(),
                            digest: blake3::hash(body.as_bytes()).to_hex().to_string(),
                            body,
                            version: next.epoch,
                        };
                        item.validate()?;
                        if item.kind == Kind::Template {
                            ensure!(item.body == bundle::encode(&self.home)?, "stage a generated template only");
                        }
                        if matches!(item.kind, Kind::Image | Kind::Pdf) {
                            let m = media::Manifest::parse(&item.body)?;
                            ensure!(self.store.media_out(&m.sha256)?.is_some(), "stage the file first");
                        }
                        result["preview"] = json!(item);
                        next.staged.insert(id.clone(), item);
                    }
                    "publish" if a.len() == 4 => {
                        let item = next.staged.remove(id).ok_or(anyhow!("no staged item"))?;
                        ensure!(item.version == a[3].parse::<u64>()?, "review new version");
                        next.published.insert(id.clone(), item);
                    }
                    "rm" if a.len() == 3 => {
                        let staged = next.staged.remove(id);
                        ensure!(
                            next.published.remove(id).is_some() || staged.is_some(),
                            "unknown item"
                        );
                    }
                    _ => bail!("invalid shelf command"),
                }
                ensure!(
                    next.published.len() <= 96 && next.staged.len() <= 96,
                    "shelf full"
                );
                json!({"action":a[1],"item":id,"epoch":next.epoch})
            }
            _ => bail!("invalid command"),
        };
        self.store
            .policy(&next, change.as_ref().map(|(k, v)| (k.as_str(), v)), audit)?;
        if let Some((id, p)) = change {
            self.peers.insert(id, p);
        }
        self.shelf = next;
        self.gc_media();
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rank_only_permitted_documents() {
        let mut shelf = Shelf::default();
        for (id, description, level) in [
            ("a", "topic other other", Trust::Stranger),
            ("b", "topic topic topic", Trust::Stranger),
            ("c", "topic topic topic topic", Trust::Trusted),
        ] {
            shelf.published.insert(
                id.into(),
                Item {
                    id: id.into(),
                    description: description.into(),
                    level,
                    kind: Kind::Listing,
                    version: 1,
                    digest: blake3::hash(b"").to_hex().to_string(),
                    body: String::new(),
                },
            );
        }
        let hits = shelf.search("peer", Trust::Stranger, "TOPIC").unwrap();
        assert_eq!(
            hits.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert_eq!(
            shelf
                .search("peer", Trust::Stranger, "topic!")
                .unwrap()
                .len(),
            2
        );
        assert_eq!(shelf.cache.len(), 1);
    }
}
