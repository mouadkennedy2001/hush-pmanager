//! hush-vault — encrypted SQLite vault service.
//!
//! Storage layout (SQLite file, only ciphertexts inside):
//!   meta(key, value)     — vault_id, header_json (KDF header, non-secret)
//!   items(id, ciphertext, version, updated_at, deleted)
//! Each row's ciphertext is base64(nonce||ct) of the serialized VaultItem.
//! Offline-first: everything works with no network. Sync merges per-item
//! records (last-write-wins on (version, updated_at), tombstones included).

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hush_crypto::{self as crypto, CryptoError, KdfParams, VaultCrypto, VaultHeader};
use hush_model::{now_ts, Attachment, ItemKind, SyncRecord, VaultItem, VaultSnapshot};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("crypto: {0}")]
    Crypto(#[from] CryptoError),
    #[error("database: {0}")]
    Db(String),
    #[error("io: {0}")]
    Io(String),
    #[error("vault is locked")]
    Locked,
    #[error("item not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("serialization: {0}")]
    Serde(String),
}
impl From<rusqlite::Error> for VaultError {
    fn from(e: rusqlite::Error) -> Self {
        VaultError::Db(e.to_string())
    }
}
impl From<serde_json::Error> for VaultError {
    fn from(e: serde_json::Error) -> Self {
        VaultError::Serde(e.to_string())
    }
}
pub type Result<T> = std::result::Result<T, VaultError>;

pub const HEADER_RECORD_ID: &str = "__hush_header__";

#[derive(Debug, Default)]
pub struct MergeStats {
    pub pulled_new: usize,
    pub applied_updates: usize,
    pub kept_local_newer: usize,
    pub skipped_same: usize,
}

/// Unlocked vault session. `crypto` is `None` after `lock()` (key zeroized inside).
pub struct VaultService {
    conn: Connection,
    db_path: PathBuf,
    vault_id: String,
    header: VaultHeader,
    crypto: Option<VaultCrypto>,
    kdf_params: KdfParams,
    last_activity: Instant,
    auto_lock: Duration,
}

fn meta_get(conn: &Connection, key: &str) -> Result<Option<String>> {
    let mut stmt = conn.prepare("SELECT value FROM meta WHERE key = ?1")?;
    let mut rows = stmt.query(params![key])?;
    Ok(rows.next()?.map(|r| r.get::<_, String>(0)).transpose()?)
}
fn meta_set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO meta(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS items (
             id TEXT PRIMARY KEY,
             ciphertext TEXT NOT NULL,
             version INTEGER NOT NULL,
             updated_at INTEGER NOT NULL,
             deleted INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS idx_items_updated ON items(updated_at);",
    )?;
    Ok(())
}

impl VaultService {
    /// Open an existing vault and unlock it, or create a new one if the file does not exist.
    pub fn open_or_create(
        db_path: impl AsRef<Path>,
        password: &str,
        params: &KdfParams,
    ) -> Result<Self> {
        let db_path = db_path.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| VaultError::Io(e.to_string()))?;
            }
        }
        let exists = db_path.exists()
            && std::fs::metadata(&db_path)
                .map(|m| m.len() > 0)
                .unwrap_or(false);
        let conn = Connection::open(&db_path)?;
        init_schema(&conn)?;
        if exists {
            let header_json = meta_get(&conn, "header_json")?.ok_or_else(|| {
                VaultError::Invalid("vault file has no header (not a hush vault?)".into())
            })?;
            let header: VaultHeader = serde_json::from_str(&header_json)?;
            let vault_id = meta_get(&conn, "vault_id")?.unwrap_or_default();
            let crypto = crypto::unlock(password, &header)?;
            Ok(Self {
                conn,
                db_path,
                vault_id,
                header,
                crypto: Some(crypto),
                kdf_params: params.clone(),
                last_activity: Instant::now(),
                auto_lock: Duration::from_secs(300),
            })
        } else {
            let (crypto, header) = crypto::create(password, params)?;
            let vault_id = hush_model::new_id();
            meta_set(&conn, "vault_id", &vault_id)?;
            meta_set(&conn, "header_json", &serde_json::to_string(&header)?)?;
            Ok(Self {
                conn,
                db_path,
                vault_id,
                header,
                crypto: Some(crypto),
                kdf_params: params.clone(),
                last_activity: Instant::now(),
                auto_lock: Duration::from_secs(300),
            })
        }
    }

    /// Unlock an existing vault with the quick-unlock PIN.
    pub fn unlock_with_pin(
        db_path: impl AsRef<Path>,
        pin: &str,
        params: &KdfParams,
    ) -> Result<Self> {
        let db_path = db_path.as_ref().to_path_buf();
        let conn = Connection::open(&db_path)?;
        init_schema(&conn)?;
        let header_json = meta_get(&conn, "header_json")?
            .ok_or_else(|| VaultError::Invalid("vault has no header".into()))?;
        let header: VaultHeader = serde_json::from_str(&header_json)?;
        if header.pin_wrap.is_none() {
            return Err(VaultError::Invalid("no PIN set for this vault".into()));
        }
        let vault_id = meta_get(&conn, "vault_id")?.unwrap_or_default();
        let crypto = crypto::unlock_with_pin(pin, &header)?;
        Ok(Self {
            conn,
            db_path,
            vault_id,
            header,
            crypto: Some(crypto),
            kdf_params: params.clone(),
            last_activity: Instant::now(),
            auto_lock: Duration::from_secs(300),
        })
    }

    pub fn vault_id(&self) -> &str {
        &self.vault_id
    }
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }
    pub fn header(&self) -> &VaultHeader {
        &self.header
    }
    pub fn header_json(&self) -> String {
        serde_json::to_string(&self.header).unwrap_or_default()
    }
    pub fn is_locked(&self) -> bool {
        self.crypto.is_none()
    }
    pub fn set_auto_lock(&mut self, timeout: Duration) {
        self.auto_lock = timeout;
    }
    pub fn touch_activity(&mut self) {
        self.last_activity = Instant::now();
    }
    /// Lock if idle longer than the auto-lock timeout. Returns true if it locked.
    pub fn lock_if_expired(&mut self) -> bool {
        if self.crypto.is_some()
            && self.auto_lock.as_secs() > 0
            && self.last_activity.elapsed() > self.auto_lock
        {
            self.lock();
            true
        } else {
            false
        }
    }
    pub fn lock(&mut self) {
        if let Some(mut c) = self.crypto.take() {
            c.wipe();
        }
    }
    fn crypto(&self) -> Result<&VaultCrypto> {
        self.crypto.as_ref().ok_or(VaultError::Locked)
    }
    fn save_header(&mut self) -> Result<()> {
        meta_set(
            &self.conn,
            "header_json",
            &serde_json::to_string(&self.header)?,
        )
    }

    pub fn change_password(&mut self, new_password: &str) -> Result<()> {
        let mut h = self.header.clone();
        {
            let c = self.crypto()?;
            crypto::change_password(c, &mut h, new_password, &self.kdf_params.clone())?;
        }
        self.header = h;
        self.save_header()
    }
    pub fn set_pin(&mut self, pin: &str) -> Result<()> {
        let mut h = self.header.clone();
        {
            let c = self.crypto()?;
            crypto::set_pin(c, &mut h, pin)?;
        }
        self.header = h;
        self.save_header()
    }
    pub fn clear_pin(&mut self) -> Result<()> {
        crypto::clear_pin(&mut self.header);
        self.save_header()
    }
    pub fn has_pin(&self) -> bool {
        self.header.pin_wrap.is_some()
    }

    fn encrypt_item(&self, item: &VaultItem) -> Result<String> {
        let plain = serde_json::to_vec(item)?;
        let ct = self.crypto()?.encrypt(&plain)?;
        Ok(B64.encode(ct))
    }
    fn decrypt_ct(&self, b64: &str) -> Result<VaultItem> {
        let raw = B64
            .decode(b64.trim())
            .map_err(|e| VaultError::Invalid(e.to_string()))?;
        let plain = self.crypto()?.decrypt(&raw)?;
        Ok(serde_json::from_slice(&plain)?)
    }
    fn store(&self, item: &VaultItem) -> Result<()> {
        let ct = self.encrypt_item(item)?;
        self.conn.execute(
            "INSERT INTO items(id, ciphertext, version, updated_at, deleted) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(id) DO UPDATE SET ciphertext=excluded.ciphertext, version=excluded.version,
             updated_at=excluded.updated_at, deleted=excluded.deleted",
            params![
                item.id,
                ct,
                item.version as i64,
                item.updated_at,
                item.deleted as i64
            ],
        )?;
        Ok(())
    }
    fn load_row(&self, id: &str) -> Result<Option<VaultItem>> {
        let mut stmt = self
            .conn
            .prepare("SELECT ciphertext FROM items WHERE id = ?1")?;
        let mut rows = stmt.query(params![id])?;
        match rows.next()? {
            Some(r) => {
                let ct_b64: String = r.get(0)?;
                Ok(Some(self.decrypt_ct(&ct_b64)?))
            }
            None => Ok(None),
        }
    }

    pub fn create_item(&mut self, item: VaultItem) -> Result<VaultItem> {
        self.touch_activity();
        self.store(&item)?;
        Ok(item)
    }
    pub fn add_login(
        &mut self,
        title: impl Into<String>,
        username: &str,
        password: &str,
        url: &str,
        notes: &str,
        totp_secret: &str,
    ) -> Result<VaultItem> {
        let mut item = VaultItem::new(ItemKind::Login, title);
        item.username = username.into();
        item.password = password.into();
        item.url = url.into();
        item.notes = notes.into();
        item.totp_secret = totp_secret.into();
        self.create_item(item)
    }
    pub fn get_item(&mut self, id: &str) -> Result<Option<VaultItem>> {
        self.touch_activity();
        self.load_row(id)
    }
    /// Find by id or exact title (first match) — handy for CLI/GUI.
    pub fn find(&mut self, id_or_title: &str) -> Result<Option<VaultItem>> {
        if let Some(i) = self.get_item(id_or_title)? {
            return Ok(Some(i));
        }
        Ok(self
            .list_items(false)?
            .into_iter()
            .find(|i| i.title == id_or_title || i.id == id_or_title))
    }
    /// Like [`Self::find`] but also matches trashed items by title.
    /// Needed by restore/purge flows, where the target is by definition
    /// in the trash and plain `find` (active items only) would miss it.
    pub fn find_including_deleted(&mut self, id_or_title: &str) -> Result<Option<VaultItem>> {
        if let Some(i) = self.get_item(id_or_title)? {
            return Ok(Some(i));
        }
        Ok(self
            .list_items(true)?
            .into_iter()
            .find(|i| i.title == id_or_title || i.id == id_or_title))
    }
    pub fn list_items(&mut self, include_deleted: bool) -> Result<Vec<VaultItem>> {
        self.touch_activity();
        let mut stmt = self
            .conn
            .prepare("SELECT ciphertext FROM items ORDER BY updated_at DESC")?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let ct: String = r.get(0)?;
            let item = self.decrypt_ct(&ct)?;
            if include_deleted || !item.deleted {
                out.push(item);
            }
        }
        Ok(out)
    }
    pub fn search(&mut self, query: &str) -> Result<Vec<VaultItem>> {
        Ok(self
            .list_items(false)?
            .into_iter()
            .filter(|i| i.matches(query))
            .collect())
    }
    pub fn update_item(&mut self, mut item: VaultItem) -> Result<VaultItem> {
        self.touch_activity();
        item.touch();
        item.deleted = false;
        self.store(&item)?;
        Ok(item)
    }
    /// Soft delete -> tombstone (kept for sync so deletions propagate).
    pub fn delete_item(&mut self, id: &str) -> Result<()> {
        self.touch_activity();
        let mut item = self
            .load_row(id)?
            .ok_or_else(|| VaultError::NotFound(id.into()))?;
        item.deleted = true;
        item.touch();
        self.store(&item)
    }
    pub fn restore_item(&mut self, id: &str) -> Result<()> {
        let mut item = self
            .load_row(id)?
            .ok_or_else(|| VaultError::NotFound(id.into()))?;
        item.deleted = false;
        item.touch();
        self.store(&item)
    }
    /// Permanently remove the row (no tombstone — use only for local trash emptying).
    pub fn purge_item(&mut self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM items WHERE id = ?1", params![id])?;
        Ok(())
    }
    pub fn empty_trash(&mut self) -> Result<usize> {
        let trash: Vec<String> = self
            .list_items(true)?
            .into_iter()
            .filter(|i| i.deleted)
            .map(|i| i.id)
            .collect();
        let n = trash.len();
        for id in &trash {
            self.purge_item(id)?;
        }
        Ok(n)
    }
    pub fn folders(&mut self) -> Result<Vec<String>> {
        let mut seen: Vec<String> = Vec::new();
        for i in self.list_items(false)? {
            if let Some(f) = i.folder {
                if !f.is_empty() && !seen.contains(&f) {
                    seen.push(f);
                }
            }
        }
        seen.sort();
        Ok(seen)
    }
    pub fn add_attachment(
        &mut self,
        item_id: &str,
        filename: &str,
        mime: &str,
        bytes: &[u8],
    ) -> Result<Attachment> {
        let mut item = self
            .load_row(item_id)?
            .ok_or_else(|| VaultError::NotFound(item_id.into()))?;
        let att = Attachment::new(filename.to_string(), mime.to_string(), bytes);
        item.attachments.push(att.clone());
        self.update_item(item)?;
        Ok(att)
    }

    // ---- Sync primitives -------------------------------------------------

    pub fn records(&mut self) -> Result<Vec<SyncRecord>> {
        self.touch_activity();
        let mut stmt = self.conn.prepare(
            "SELECT id, ciphertext, version, updated_at, deleted FROM items ORDER BY updated_at",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push(SyncRecord {
                item_id: r.get(0)?,
                ciphertext_b64: r.get(1)?,
                version: r.get::<_, i64>(2)? as u64,
                updated_at: r.get(3)?,
                deleted: r.get::<_, i64>(4)? != 0,
            });
        }
        Ok(out)
    }

    pub fn snapshot(&mut self) -> Result<VaultSnapshot> {
        Ok(VaultSnapshot {
            vault_id: self.vault_id.clone(),
            header_json: self.header_json(),
            records: self.records()?,
            exported_at: now_ts(),
        })
    }

    /// Merge remote records into the local vault (LWW on (version, updated_at)).
    /// Remote ciphertexts are stored verbatim — they were made by this vault's key.
    pub fn merge_remote(&mut self, remote: &[SyncRecord]) -> Result<MergeStats> {
        self.touch_activity();
        let mut stats = MergeStats::default();
        for rec in remote {
            let local: Option<(u64, i64)> = {
                let mut stmt = self
                    .conn
                    .prepare("SELECT version, updated_at FROM items WHERE id = ?1")?;
                let mut rows = stmt.query(params![rec.item_id])?;
                match rows.next()? {
                    Some(r) => Some((r.get::<_, i64>(0)? as u64, r.get(1)?)),
                    None => None,
                }
            };
            match local {
                None => {
                    self.conn.execute(
                        "INSERT INTO items(id, ciphertext, version, updated_at, deleted) VALUES(?1,?2,?3,?4,?5)",
                        params![rec.item_id, rec.ciphertext_b64, rec.version as i64, rec.updated_at, rec.deleted as i64],
                    )?;
                    stats.pulled_new += 1;
                }
                Some((lv, lu)) => {
                    let local_stamp = (lv, lu);
                    let remote_stamp = rec.stamp();
                    if remote_stamp > local_stamp {
                        self.conn.execute(
                            "UPDATE items SET ciphertext=?2, version=?3, updated_at=?4, deleted=?5 WHERE id=?1",
                            params![rec.item_id, rec.ciphertext_b64, rec.version as i64, rec.updated_at, rec.deleted as i64],
                        )?;
                        stats.applied_updates += 1;
                    } else if local_stamp > remote_stamp {
                        stats.kept_local_newer += 1;
                    } else {
                        stats.skipped_same += 1;
                    }
                }
            }
        }
        Ok(stats)
    }

    pub fn stats(&mut self) -> Result<(usize, usize)> {
        let items = self.list_items(false)?;
        let trash = self
            .list_items(true)?
            .into_iter()
            .filter(|i| i.deleted)
            .count();
        Ok((items.len(), trash))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("hush-test-{}-{}.db", tag, std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn crud_search_and_tombstone() {
        let path = temp_db("crud");
        let params = KdfParams::fast_for_tests();
        let mut v = VaultService::open_or_create(&path, "master-pw-1", &params).unwrap();
        let item = v
            .add_login(
                "GitHub",
                "ahmed",
                "s3cr3t",
                "https://github.com",
                "note",
                "",
            )
            .unwrap();
        assert_eq!(v.search("git").unwrap().len(), 1);
        assert_eq!(v.search("zzz").unwrap().len(), 0);
        assert_eq!(v.get_item(&item.id).unwrap().unwrap().password, "s3cr3t");
        v.delete_item(&item.id).unwrap();
        assert_eq!(v.list_items(false).unwrap().len(), 0);
        assert_eq!(v.list_items(true).unwrap().len(), 1); // tombstone kept
        assert!(v.list_items(true).unwrap()[0].deleted);
        v.restore_item(&item.id).unwrap();
        assert_eq!(v.list_items(false).unwrap().len(), 1);
        drop(v);
        // wrong password cannot unlock
        assert!(VaultService::open_or_create(&path, "wrong", &params).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn merge_last_write_wins() {
        let pa = temp_db("merge-a");
        let pb = temp_db("merge-b");
        let params = KdfParams::fast_for_tests();
        let mut a = VaultService::open_or_create(&pa, "pw-one-123", &params).unwrap();
        // Simulate B sharing A's vault_id + key by importing A's snapshot into a fresh vault
        // is not possible (different keys), so instead test merge within one vault:
        // create item in A, export records, delete locally, merge back -> tombstone wins.
        let item = a.add_login("Bank", "u", "p", "", "", "").unwrap();
        let recs_v1 = a.records().unwrap();
        let mut it = a.get_item(&item.id).unwrap().unwrap();
        it.password = "p2".into();
        a.update_item(it).unwrap();
        let recs_v2 = a.records().unwrap();
        let stats = a.merge_remote(&recs_v1).unwrap(); // older -> kept local
        assert_eq!(stats.kept_local_newer, 1);
        let stats2 = a.merge_remote(&recs_v2).unwrap(); // same -> skipped
        assert_eq!(stats2.skipped_same, 1);
        assert_eq!(a.get_item(&item.id).unwrap().unwrap().password, "p2");
        let _ = pb;
        drop(a);
        let _ = std::fs::remove_file(&pa);
        let _ = std::fs::remove_file(&pb);
    }

    #[test]
    fn pin_unlock() {
        let path = temp_db("pin");
        let params = KdfParams::fast_for_tests();
        let mut v = VaultService::open_or_create(&path, "master-pw-9", &params).unwrap();
        v.add_login("Mail", "x", "y", "", "", "").unwrap();
        v.set_pin("2580").unwrap();
        assert!(v.has_pin());
        drop(v);
        let v2 = VaultService::unlock_with_pin(&path, "2580", &params).unwrap();
        assert_eq!(v2.vault_id.len(), 36);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn attachment_roundtrip() {
        let path = temp_db("att");
        let params = KdfParams::fast_for_tests();
        let mut v = VaultService::open_or_create(&path, "master-pw-2", &params).unwrap();
        let item = v.add_login("Doc", "u", "p", "", "", "").unwrap();
        v.add_attachment(&item.id, "note.txt", "text/plain", b"hello-bytes")
            .unwrap();
        let got = v.get_item(&item.id).unwrap().unwrap();
        assert_eq!(got.attachments[0].bytes(), b"hello-bytes");
        let _ = std::fs::remove_file(&path);
    }
}
