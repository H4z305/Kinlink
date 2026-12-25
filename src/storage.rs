use super::*;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use rusqlite::{Connection as Db, params};
use std::fs;
/// Each peer's share of the audit store before it is paused for unusual volume.
const SHARE: u64 = 4 * 1024 * 1024;

#[cfg(windows)]
pub(super) fn protect(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    dpapi(bytes, encrypt, true).or_else(|err| {
        if encrypt {
            Err(err)
        } else {
            dpapi(bytes, false, false)
        }
    })
}
#[cfg(windows)]
fn dpapi(bytes: &[u8], encrypt: bool, context: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    let tag = b"Kinlink local storage v2";
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: tag.len() as u32,
        pbData: tag.as_ptr().cast_mut(),
    };
    let optional = if context { &entropy } else { null() };
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // Input lives through the call. DPAPI owns the output until LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                optional,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                optional,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(data)
    }
}
#[cfg(unix)]
pub(super) fn protect(bytes: &[u8], _: bool) -> Result<Vec<u8>> {
    Ok(bytes.to_vec())
}

/// Linux: key files are owner-only, on top of the 0700 profile folder. Windows keeps the DPAPI path.
#[cfg(unix)]
fn write_key(path: std::path::PathBuf, bytes: &[u8]) -> Result<()> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(bytes)?;
    Ok(())
}
#[cfg(not(unix))]
fn write_key(path: std::path::PathBuf, bytes: &[u8]) -> Result<()> {
    Ok(fs::write(path, bytes)?)
}
pub(crate) fn defaults() -> Config {
    Config {
        _legacy_auto: false,
        settings: Default::default(),

        port: 0,
        relay: "disabled".into(),
        retention_seconds: 90 * 86400,
        invite_seconds: 600,
    }
}
pub fn init(home: &Path) -> Result<Value> {
    ipc::new_home(home)?;
    let key = random();
    write_key(home.join("identity.key"), &protect(&key, true)?)?;
    write_key(home.join("history.key"), &protect(&random(), true)?)?;
    fs::write(
        home.join("config.json"),
        serde_json::to_vec_pretty(&defaults())?,
    )?;
    Ok(json!({"id":SecretKey::from_bytes(&key).public().to_string()}))
}
pub fn key(home: &Path, file: &str) -> Result<[u8; 32]> {
    Ok(protect(&fs::read(home.join(file))?, false)?
        .as_slice()
        .try_into()?)
}
pub struct Store {
    pub(super) db: Db,
    cipher: LessSafeKey,
    pub(super) ttl: u64,
    pub(super) routine_ttl: u64,
}
impl Store {
    pub(super) fn consume_majlis(&self, nonce: &str, end: u64) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS majlis_seen(nonce TEXT PRIMARY KEY,expires INTEGER NOT NULL);")?;
        self.db
            .execute("DELETE FROM majlis_seen WHERE expires<=?", [now()])?;
        self.db
            .execute("INSERT INTO majlis_seen VALUES (?,?)", params![nonce, end])?;
        Ok(())
    }
    pub(crate) fn check_history(home: &Path) -> Result<()> {
        let cipher = LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, &key(home, "history.key")?)
                .map_err(|_| anyhow!("key"))?,
        );
        let db = Db::open_with_flags(
            home.join("state.sqlite"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let store = Self {
            db,
            cipher,
            routine_ttl: 0,
            ttl: 0,
        };
        let mut q = store.db.prepare("SELECT t,body FROM records")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            store.read::<Value>(&r.get::<_, u64>(0)?.to_string(), r.get(1)?)?;
        }
        Ok(())
    }
    pub fn open(home: &Path, ttl: u64) -> Result<Self> {
        let db = Db::open(home.join("state.sqlite"))?;
        db.execute_batch(
            "PRAGMA max_page_count=16384; PRAGMA secure_delete=ON; PRAGMA synchronous=FULL;
 CREATE TABLE IF NOT EXISTS projects(id TEXT PRIMARY KEY,body BLOB NOT NULL,seen INTEGER DEFAULT 0);
 CREATE TABLE IF NOT EXISTS project_options(id TEXT PRIMARY KEY,body BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS project_sittings(id TEXT,nonce TEXT,body BLOB NOT NULL,PRIMARY KEY(id,nonce));
 CREATE TABLE IF NOT EXISTS project_log(id TEXT,n INTEGER,body BLOB NOT NULL,PRIMARY KEY(id,n));
 CREATE TABLE IF NOT EXISTS reminders(k INTEGER PRIMARY KEY,body BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS records(t INTEGER,body BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS shelf(k INTEGER PRIMARY KEY,body BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS peers(id TEXT PRIMARY KEY,body BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS feedback(k INTEGER PRIMARY KEY AUTOINCREMENT,peer TEXT NOT NULL,t INTEGER NOT NULL,body BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS media(k INTEGER PRIMARY KEY AUTOINCREMENT,peer TEXT NOT NULL,dir TEXT NOT NULL,t INTEGER NOT NULL,ref TEXT NOT NULL,body BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS says(k INTEGER PRIMARY KEY AUTOINCREMENT,peer TEXT NOT NULL,t INTEGER NOT NULL,body BLOB NOT NULL);",
        )?;
        let cipher = LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, &key(home, "history.key")?)
                .map_err(|_| anyhow!("key"))?,
        );
        // Existing encrypted history predates classification. Keep it under owner retention.
        if db.query_row(
            "SELECT count(*) FROM pragma_table_info('records') WHERE name='peer'",
            [],
            |r| r.get::<_, u32>(0),
        )? == 0
        {
            db.execute_batch(
                "BEGIN;
            ALTER TABLE records ADD COLUMN peer TEXT;
            ALTER TABLE records ADD COLUMN routine INTEGER NOT NULL DEFAULT 0;
            ALTER TABLE records ADD COLUMN summary TEXT;
            COMMIT;",
            )?;
        }
        // Whose project it is, where it stands and which side the friend is on, and which side wrote an entry. `project::upgrade` fills them in.
        for (table, column, kind) in [("projects", "peer", "TEXT"), ("projects", "state", "INTEGER NOT NULL DEFAULT 1"), ("projects", "theirs", "INTEGER"), ("project_log", "side", "INTEGER")] {
            let there: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?) WHERE name=?)",
                [table, column],
                |r| r.get(0),
            )?;
            if !there {
                db.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
            }
        }
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS project_refused(id TEXT PRIMARY KEY,peer TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS records_peer ON records(peer) WHERE peer IS NOT NULL;
        CREATE TABLE IF NOT EXISTS pauses(peer TEXT PRIMARY KEY,pending INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS boards(id TEXT PRIMARY KEY,body BLOB NOT NULL);",
        )?;
        Ok(Self {
            db,
            cipher,
            ttl,
            routine_ttl: 7 * 86400,
        })
    }
    fn room(&self, routine: bool, theirs: bool) -> Result<bool> {
        // Leave 2 MiB for owner state. Reclaim routine history first, in batches.
        loop {
            let pages: u64 = self.db.query_row(
                "SELECT page_count-freelist_count FROM pragma_page_count,pragma_freelist_count",
                [],
                |r| r.get(0),
            )?;
            if pages < 15872 {
                return Ok(true);
            }
            let reclaimed=self.db.execute(
                "DELETE FROM records WHERE rowid IN (SELECT rowid FROM records WHERE routine=1 LIMIT 256)",[],
            )?;
            if reclaimed == 0 {
                if routine {
                    return Ok(false);
                }
                if pages < 16352 {
                    return Ok(true);
                }
                // What friends and strangers caused goes before the record of what the owner did, and never makes
                // room for itself at that record's cost.
                let reclaimed = self.db.execute(
                    "DELETE FROM records WHERE rowid IN (SELECT rowid FROM records WHERE peer IS NOT NULL LIMIT 256)",
                    [],
                )?;
                if reclaimed == 0 {
                    let own = !theirs
                        && self.db.execute("DELETE FROM records WHERE rowid IN (SELECT rowid FROM records LIMIT 256)", [])? > 0;
                    if !own {
                        return Ok(false);
                    }
                }
            }
        }
    }
    pub fn manual_pause(&self, id: &str) -> Result<()> {
        self.db.execute("INSERT OR IGNORE INTO pauses VALUES (?,2)", [id])?;
        Ok(())
    }
    pub fn manual(&self,id:&str)->Result<bool>{
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM pauses WHERE peer=? AND pending=2)",[id],|r|r.get(0))?)
    }
    pub fn paused(&self, id: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pauses WHERE peer=?)",
            [id],
            |r| r.get(0),
        )?)
    }
    /// Share of this peer's audit allowance in use, 0 to 1. Reaching 1 pauses the peer.
    pub fn activity(&self, id: &str) -> Result<f64> {
        let used: u64 = self.db.query_row(
            "SELECT coalesce(sum(2*length(body)+256),0) FROM records WHERE peer=?",
            [id],
            |r| r.get(0),
        )?;
        Ok((used as f64 / (SHARE - 16384) as f64).min(1.0))
    }
    pub fn notices(&self) -> Result<Vec<String>> {
        let tx = self.db.unchecked_transaction()?;
        let ids = tx
            .prepare("SELECT peer FROM pauses WHERE pending=1")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        tx.execute("UPDATE pauses SET pending=0 WHERE pending=1", [])?;
        tx.commit()?;
        Ok(ids)
    }
    pub fn resume(&self, id: &str) -> Result<()> {
        if self.db.execute("DELETE FROM pauses WHERE peer=? AND pending=2",[id])?==1 { return Ok(()) }
        let tx = self.db.unchecked_transaction()?;
        ensure!(
            tx.execute("DELETE FROM pauses WHERE peer=?", [id])? == 1,
            "not paused"
        );
        tx.execute("DELETE FROM records WHERE peer=? AND routine=1", [id])?;
        self.record("volume reviewed", id)?;
        tx.commit()?;
        Ok(())
    }
    pub fn purge(&self) -> Result<()> {
        let t = now();
        self.db.execute(
            "DELETE FROM records WHERE t<=? OR (routine=1 AND t<=?)",
            params![
                t.saturating_sub(self.ttl),
                t.saturating_sub(self.routine_ttl)
            ],
        )?;
        self.db.execute(
            "DELETE FROM feedback WHERE t<=?",
            [t.saturating_sub(self.ttl)],
        )?;
        self.db.execute(
            "DELETE FROM says WHERE t<=?",
            [t.saturating_sub(self.ttl)],
        )?;
        // Received media ages out with history; our own outbox is only removed by the owner.
        self.db.execute(
            "DELETE FROM media WHERE dir='in' AND t<=?",
            [t.saturating_sub(self.ttl)],
        )?;
        Ok(())
    }
    pub(super) fn seal(&self, aad: &str, body: &impl Serialize) -> Result<Vec<u8>> {
        let nonce: [u8; 12] = random()[..12].try_into()?;
        let mut v = serde_json::to_vec(body)?;
        self.cipher
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(aad.as_bytes()),
                &mut v,
            )
            .map_err(|_| anyhow!("seal"))?;
        v.extend(nonce);
        Ok(v)
    }
    pub(super) fn read<T: serde::de::DeserializeOwned>(&self, aad: &str, mut v: Vec<u8>) -> Result<T> {
        ensure!(v.len() >= 28, "corrupt record");
        let pos = v.len() - 12;
        let (body, n) = v.split_at_mut(pos);
        let bytes = self
            .cipher
            .open_in_place(
                Nonce::try_assume_unique_for_key(n).map_err(|_| anyhow!("nonce"))?,
                Aad::from(aad.as_bytes()),
                body,
            )
            .map_err(|_| anyhow!("authentication failed"))?;
        outside::json(bytes)
    }
    pub fn record(&self, event: &str, body: impl Serialize) -> Result<()> {
        self.append(None, false, event, body)
    }
    pub fn traffic(&self, id: &str, event: &str, body: impl Serialize) -> Result<()> {
        self.append(Some(id), true, event, body)
    }
    pub fn truncation(&self, id: &str, dropped: usize) -> Result<()> {
        if dropped > 0 {
            self.security(id, "reply truncated", json!({"peer":id,"dropped":dropped}))?;
        }
        Ok(())
    }
    pub fn security(&self, id: &str, event: &str, body: impl Serialize) -> Result<()> {
        self.append(Some(id), false, event, body)
    }
    fn append(
        &self,
        peer: Option<&str>,
        routine: bool,
        event: &str,
        body: impl Serialize,
    ) -> Result<()> {
        let t = now();
        let sealed = self.seal(&t.to_string(), &json!({"time":t,"event":event,"body":body}))?;
        let mut summary = None;
        if let Some(id) = peer {
            // Charge ciphertext, row and index overhead, plus conservative page slack.
            let (used, security): (u64, u64) = self.db.query_row(
                "SELECT coalesce(sum(2*length(body)+256),0),
                        coalesce(sum(2*length(body)+256) FILTER(WHERE routine=0),0)
                 FROM records WHERE peer=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let full = self.paused(id)? || used + 2 * sealed.len() as u64 + 256 > SHARE - 16384;
            if full {
                if self
                    .db
                    .execute("INSERT OR IGNORE INTO pauses VALUES(?,1)", [id])?
                    == 1
                {
                    self.record("volume paused", id)?;
                }
                ensure!(!routine, "unusual volume; paused");
            }
            // Bound repeat denials separately so reviewing a pause always restores space.
            if !routine && (full || security >= 256 * 1024) {
                self.db.execute(
                    "DELETE FROM records WHERE peer=? AND summary=?",
                    params![id, event],
                )?;
                summary = Some(event);
            }
        }
        if self.room(routine, peer.is_some())? {
            self.db.execute(
                "INSERT INTO records(t,body,peer,routine,summary) VALUES(?,?,?,?,?)",
                params![t, sealed, peer, routine, summary],
            )?;
        }
        Ok(())
    }
    pub fn log(&self) -> Result<Value> {
        self.purge()?;
        let mut q = self
            .db
            .prepare("SELECT t,body FROM records ORDER BY rowid DESC LIMIT 100")?;
        let mut rows = q.query([])?;
        let mut log = vec![];
        while let Some(r) = rows.next()? {
            log.push(self.read::<Value>(&r.get::<_, u64>(0)?.to_string(), r.get(1)?)?)
        }
        Ok(json!(log))
    }
    /// When something last came in from this friend, by the history. What only went out proves nothing.
    pub fn heard(&self, id: &str) -> Result<Option<u64>> {
        let mut q = self.db.prepare("SELECT t,body FROM records WHERE peer=? AND routine=1 ORDER BY t DESC LIMIT 500")?;
        let mut rows = q.query([id])?;
        while let Some(r) = rows.next()? {
            let t: u64 = r.get(0)?;
            let Ok(v) = self.read::<Value>(&t.to_string(), r.get(1)?) else { continue };
            if v["event"].as_str().is_some_and(|e| e.starts_with("in ")) {
                return Ok(Some(t));
            }
        }
        Ok(None)
    }
    pub fn peers(&self) -> Result<HashMap<String, Peer>> {
        let mut q = self.db.prepare("SELECT id,body FROM peers")?;
        let mut rows = q.query([])?;
        let mut map = HashMap::new();
        while let Some(r) = rows.next()? {
            let id: String = r.get(0)?;
            let p = self.read(&id, r.get(1)?)?;
            map.insert(id, p);
        }
        Ok(map)
    }
    pub fn save(&self, id: &str, p: &Peer) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO peers VALUES (?,?)",
            params![id, self.seal(id, p)?],
        )?;
        Ok(())
    }

    /// Removes every trace of a peer. For the practice friend only: a real friend is revoked, and stays revoked.
    pub fn forget(&self, id: &str) -> Result<()> {
        for table in ["records", "pauses", "feedback", "media", "says"] {
            self.db.execute(&format!("DELETE FROM {table} WHERE peer=?"), [id])?;
        }
        self.db.execute("DELETE FROM peers WHERE id=?", [id])?;
        Ok(())
    }
    pub fn reminders<T: serde::de::DeserializeOwned + Default>(&self) -> Result<T> {
        use rusqlite::OptionalExtension;
        match self
            .db
            .query_row("SELECT body FROM reminders WHERE k=1", [], |r| r.get(0))
            .optional()?
        {
            Some(v) => self.read("reminders", v),
            None => Ok(Default::default()),
        }
    }
    /// Notices a prayer window is holding, so a restart cannot lose them.
    pub fn held_news(&self) -> Result<Vec<String>> {
        use rusqlite::OptionalExtension;
        match self
            .db
            .query_row("SELECT body FROM reminders WHERE k=2", [], |r| r.get(0))
            .optional()?
        {
            Some(v) => self.read("held news", v),
            None => Ok(vec![]),
        }
    }
    pub fn hold_news(&self, v: &[String]) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO reminders VALUES(2,?)",
            [self.seal("held news", &v)?],
        )?;
        Ok(())
    }
    pub fn save_reminders(&self, v: &impl Serialize) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO reminders VALUES(1,?)",
            [self.seal("reminders", v)?],
        )?;
        Ok(())
    }
    /// Feedback from friends: sealed text and an optional picture. At most 10 a day per sender,
    /// 60 in total and 1.5 MiB of ciphertext; the oldest go first.
    pub fn feedback_add(&self, peer: &str, text: &str, shot: Option<&str>) -> Result<()> {
        let day: u64 = self.db.query_row(
            "SELECT count(*) FROM feedback WHERE peer=? AND t>?",
            params![peer, now().saturating_sub(86400)],
            |r| r.get(0),
        )?;
        ensure!(day < 10, "daily feedback limit");
        let sealed = self.seal("feedback", &json!({"text":text,"shot":shot,"read":false}))?;
        self.db.execute(
            "INSERT INTO feedback(peer,t,body) VALUES(?,?,?)",
            params![peer, now(), sealed],
        )?;
        self.db.execute(
            "DELETE FROM feedback WHERE k NOT IN (SELECT k FROM feedback ORDER BY k DESC LIMIT 60)",
            [],
        )?;
        while self.db.query_row(
            "SELECT coalesce(sum(length(body)),0) FROM feedback",
            [],
            |r| r.get::<_, u64>(0),
        )? > 1536 * 1024
        {
            self.db.execute(
                "DELETE FROM feedback WHERE k=(SELECT min(k) FROM feedback)",
                [],
            )?;
        }
        Ok(())
    }
    pub fn feedback_list(&self) -> Result<Value> {
        let mut q = self
            .db
            .prepare("SELECT k,peer,t,body FROM feedback ORDER BY k DESC")?;
        let mut rows = q.query([])?;
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            let v: Value = self.read("feedback", r.get(3)?)?;
            out.push(
                json!({"id":r.get::<_,u64>(0)?,"peer":r.get::<_,String>(1)?,"at":r.get::<_,u64>(2)?,
                "text":v["text"],"hasShot":v["shot"].is_string(),"read":v["read"]}),
            );
        }
        Ok(json!(out))
    }
    pub fn feedback_shot(&self, k: u64) -> Result<Value> {
        let v: Value = self.read(
            "feedback",
            self.db
                .query_row("SELECT body FROM feedback WHERE k=?", [k], |r| r.get(0))?,
        )?;
        Ok(v["shot"].clone())
    }
    pub fn feedback_mark(&self, k: u64, delete: bool) -> Result<Value> {
        if delete {
            ensure!(
                self.db.execute("DELETE FROM feedback WHERE k=?", [k])? == 1,
                "unknown item"
            );
            return Ok(json!(true));
        }
        let mut v: Value = self.read(
            "feedback",
            self.db
                .query_row("SELECT body FROM feedback WHERE k=?", [k], |r| r.get(0))?,
        )?;
        v["read"] = json!(true);
        self.db.execute(
            "UPDATE feedback SET body=? WHERE k=?",
            params![self.seal("feedback", &v)?, k],
        )?;
        Ok(json!(true))
    }
    /// Media rows are sealed JSON. Received (`in`): 40 rows and 14 MiB, oldest first out. Own outbox (`out`):
    /// 12 rows and 14 MiB, and a full outbox refuses rather than dropping something already published.
    pub(crate) fn media_put(&self, peer: &str, dir: &str, sha: &str, body: &Value) -> Result<u64> {
        let sealed = self.seal("media", body)?;
        ensure!(sealed.len() <= 4 << 20, "media too large");
        let (rows, bytes): (u64, u64) = self.db.query_row(
            "SELECT count(*),coalesce(sum(length(body)),0) FROM media WHERE dir=?",
            [dir],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if dir == "out" {
            ensure!(rows < 12 && bytes + sealed.len() as u64 <= 14 << 20, "outbox full");
        }
        self.db.execute(
            "INSERT INTO media(peer,dir,t,ref,body) VALUES(?,?,?,?,?)",
            params![peer, dir, now(), sha, sealed],
        )?;
        let k = self.db.last_insert_rowid() as u64;
        if dir == "in" {
            self.db.execute("DELETE FROM media WHERE dir='in' AND k NOT IN (SELECT k FROM media WHERE dir='in' ORDER BY k DESC LIMIT 40)", [])?;
            while self.db.query_row("SELECT coalesce(sum(length(body)),0) FROM media WHERE dir='in'", [], |r| r.get::<_, u64>(0))? > 14 << 20 {
                self.db.execute("DELETE FROM media WHERE k=(SELECT min(k) FROM media WHERE dir='in')", [])?;
            }
        }
        Ok(k)
    }
    pub(crate) fn media_rows(&self, dir: &str) -> Result<Vec<(u64, String, u64, Value)>> {
        let mut q = self.db.prepare("SELECT k,peer,t,body FROM media WHERE dir=? ORDER BY k DESC")?;
        let mut rows = q.query([dir])?;
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            out.push((r.get(0)?, r.get(1)?, r.get(2)?, self.read("media", r.get(3)?)?));
        }
        Ok(out)
    }
    pub(crate) fn media_get(&self, k: u64, dir: &str) -> Result<Value> {
        self.read("media", self.db.query_row("SELECT body FROM media WHERE k=? AND dir=?", params![k, dir], |r| r.get(0))?)
    }
    pub(crate) fn media_del(&self, k: u64) -> Result<()> {
        ensure!(self.db.execute("DELETE FROM media WHERE k=?", [k])? == 1, "unknown item");
        Ok(())
    }
    pub(crate) fn media_keys(&self, dir: &str) -> Result<Vec<(u64, String)>> {
        let mut q = self.db.prepare("SELECT k,ref FROM media WHERE dir=?")?;
        let rows = q.query_map([dir], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
    fn media_by(&self, dir: &str, sha: &str) -> Result<Option<(u64, Value)>> {
        use rusqlite::OptionalExtension;
        let row: Option<(u64, Vec<u8>)> = self
            .db
            .query_row("SELECT k,body FROM media WHERE dir=? AND ref=? ORDER BY k DESC LIMIT 1", params![dir, sha], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        row.map(|(k, b)| Ok((k, self.read("media", b)?))).transpose()
    }
    /// Own outbox blob by content digest.
    pub(crate) fn media_out(&self, sha: &str) -> Result<Option<(u64, Value)>> {
        self.media_by("out", sha)
    }
    /// Received blob (already sanitised) by the digest of the original bytes.
    pub(crate) fn media_in_sha(&self, sha: &str) -> Result<Option<(u64, Value)>> {
        self.media_by("in", sha)
    }
    /// Spoken messages from friends: text only. Ten a day per sender, 100 in all.
    pub(crate) fn say_add(&self, peer: &str, text: &str) -> Result<()> {
        let day: u64 = self.db.query_row(
            "SELECT count(*) FROM says WHERE peer=? AND t>?",
            params![peer, now().saturating_sub(86400)],
            |r| r.get(0),
        )?;
        ensure!(day < 10, "daily voice limit");
        self.db.execute(
            "INSERT INTO says(peer,t,body) VALUES(?,?,?)",
            params![peer, now(), self.seal("say", &json!({"text":text,"read":false}))?],
        )?;
        self.db.execute("DELETE FROM says WHERE k NOT IN (SELECT k FROM says ORDER BY k DESC LIMIT 100)", [])?;
        Ok(())
    }
    pub(crate) fn say_list(&self) -> Result<Value> {
        let mut q = self.db.prepare("SELECT k,peer,t,body FROM says ORDER BY k DESC")?;
        let mut rows = q.query([])?;
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            let v: Value = self.read("say", r.get(3)?)?;
            out.push(json!({"id":r.get::<_,u64>(0)?,"peer":r.get::<_,String>(1)?,"at":r.get::<_,u64>(2)?,"text":v["text"]}));
        }
        Ok(json!(out))
    }
    pub(crate) fn say_del(&self, k: u64) -> Result<()> {
        ensure!(self.db.execute("DELETE FROM says WHERE k=?", [k])? == 1, "unknown item");
        Ok(())
    }
    pub fn load_shelf(&self) -> Result<shelf::Shelf> {
        use rusqlite::OptionalExtension;
        let bytes = self
            .db
            .query_row("SELECT body FROM shelf WHERE k=1", [], |row| row.get(0))
            .optional()?;
        match bytes {
            Some(v) => self.read("shelf", v),
            None => Ok(Default::default()),
        }
    }
    pub fn policy(
        &self,
        next: &shelf::Shelf,
        peer: Option<(&str, &Peer)>,
        audit: Value,
    ) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        self.record("policy", audit)?;
        if let Some((id, p)) = peer {
            self.save(id, p)?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO shelf VALUES(1,?)",
            [self.seal("shelf", next)?],
        )?;
        tx.commit()?;
        Ok(())
    }
}
impl Store {
    pub(super) fn modes(&self) -> Result<HashMap<String, String>> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS phone_modes(peer TEXT PRIMARY KEY,mode TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS phone_cap(day INTEGER PRIMARY KEY,n INTEGER NOT NULL);",
        )?;
        Ok(self
            .db
            .prepare("SELECT peer,mode FROM phone_modes")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub(super) fn set_mode(&self, peer: &str, mode: &str) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO phone_modes VALUES(?,?)",
            [peer, mode],
        )?;
        Ok(())
    }
    pub(super) fn phone_accept(&self, day: u64, cap: u32) -> Result<()> {
        ensure!(cap>0 &&
            self.db.execute(
                "INSERT INTO phone_cap VALUES(?,1) ON CONFLICT(day) DO UPDATE SET n=n+1 WHERE n<?",
                params![day,cap]
            )? == 1,
            "daily cap"
        );
        Ok(())
    }
}

#[test]
fn s6_legacy_and_split_retention() -> Result<()> {
    let home = std::env::temp_dir().join(format!("kinlink-{}", hex::encode(random())));
    init(&home)?;
    let db = Db::open(home.join("state.sqlite"))?;
    db.execute_batch("CREATE TABLE records(t INTEGER,body BLOB NOT NULL);")?;
    drop(db);
    let mut store = Store::open(&home, 90 * 86400)?;
    let age = now() - 8 * 86400;
    for routine in [false, true] {
        let blob = store.seal(&age.to_string(), &json!({"routine":routine}))?;
        store.db.execute(
            "INSERT INTO records(t,body,routine) VALUES(?,?,?)",
            params![age, blob, routine],
        )?;
    }
    store.routine_ttl = 9 * 86400;
    assert_eq!(store.log()?.as_array().unwrap().len(), 2);
    store.routine_ttl = 7 * 86400;
    assert_eq!(store.log()?, json!([{"routine":false}]));
    store
        .db
        .execute("INSERT INTO pauses VALUES('peer',1)", [])?;
    for _ in 0..10 {
        store.security("peer", "in denied", json!({"reason":"paused"}))?;
    }
    assert_eq!(store.log()?.as_array().unwrap().len(), 2);
    assert!(store.traffic("peer", "in allowed", ()).is_err());
    drop(store);
    fs::remove_dir_all(home)?;
    Ok(())
}
