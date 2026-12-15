//! hush-sync — sync providers. Providers only ever transport opaque
//! ciphertext records; they can never read vault contents.
//! Providers: JSONBin.io, Supabase (PostgREST), WebDAV/Nextcloud, Git repo,
//! Dropbox, Google Drive, local folder, generic REST API, in-memory (tests/demo).

pub mod web;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hush_model::{now_ts, ProviderConfig, ProviderKind, SyncRecord, VaultSnapshot};
use hush_vault::{MergeStats, VaultService, HEADER_RECORD_ID};
use std::collections::HashMap;
use std::sync::Mutex;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("sync http: {0}")]
    Http(String),
    #[error("sync io: {0}")]
    Io(String),
    #[error("sync parse: {0}")]
    Parse(String),
    #[error("invalid provider config: {0}")]
    Invalid(String),
    #[error("vault mismatch: remote vault is different")]
    VaultMismatch,
}
pub type Result<T> = std::result::Result<T, SyncError>;

pub trait SyncProvider: Send + Sync {
    fn name(&self) -> &str;
    fn kind(&self) -> ProviderKind;
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot>;
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()>;
    fn ping(&self, vault_id: &str) -> Result<()> {
        self.pull(vault_id).map(|_| ())
    }
}

pub fn http_client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| SyncError::Http(e.to_string()))
}

fn check_snapshot_vault(snap: &VaultSnapshot, vault_id: &str) -> Result<()> {
    if !snap.vault_id.is_empty() && snap.vault_id != vault_id {
        return Err(SyncError::VaultMismatch);
    }
    Ok(())
}

/// Offline-first sync of one provider: pull -> merge (LWW) -> push merged state.
pub fn sync_one(service: &mut VaultService, provider: &dyn SyncProvider) -> Result<MergeStats> {
    let vault_id = service.vault_id().to_string();
    let remote = provider.pull(&vault_id)?;
    check_snapshot_vault(&remote, &vault_id)?;
    let stats = service
        .merge_remote(&remote.records)
        .map_err(|e| SyncError::Parse(e.to_string()))?;
    let local = service
        .snapshot()
        .map_err(|e| SyncError::Parse(e.to_string()))?;
    provider.push(&local)?;
    Ok(stats)
}

pub fn sync_all(
    service: &mut VaultService,
    providers: &[Box<dyn SyncProvider>],
    last_sync: &mut HashMap<String, i64>,
) -> Vec<(String, Result<MergeStats>)> {
    let mut out = Vec::new();
    for p in providers {
        let r = sync_one(service, p.as_ref());
        if r.is_ok() {
            last_sync.insert(p.name().to_string(), now_ts());
        }
        out.push((p.name().to_string(), r));
    }
    out
}

// ---------------------------------------------------------------- Memory ---
pub struct MemoryProvider {
    name: String,
    state: Mutex<Option<VaultSnapshot>>,
}
impl MemoryProvider {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            state: Mutex::new(None),
        }
    }
    pub fn seed(&self, snap: VaultSnapshot) {
        *self.state.lock().unwrap() = Some(snap);
    }
}
impl SyncProvider for MemoryProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::LocalFolder
    }
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .clone()
            .filter(|s| s.vault_id == vault_id)
            .unwrap_or_else(|| VaultSnapshot::empty(vault_id)))
    }
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()> {
        *self.state.lock().unwrap() = Some(snapshot.clone());
        Ok(())
    }
}

// ---------------------------------------------------------- Local folder ---
pub struct LocalFolderProvider {
    name: String,
    dir: std::path::PathBuf,
}
impl LocalFolderProvider {
    pub fn new(name: String, dir: std::path::PathBuf) -> Self {
        Self { name, dir }
    }
    fn file_for(&self, vault_id: &str) -> std::path::PathBuf {
        self.dir.join(format!("hush-{vault_id}.json"))
    }
}
impl SyncProvider for LocalFolderProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::LocalFolder
    }
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot> {
        let f = self.file_for(vault_id);
        if !f.exists() {
            return Ok(VaultSnapshot::empty(vault_id));
        }
        let txt = std::fs::read_to_string(&f).map_err(|e| SyncError::Io(e.to_string()))?;
        serde_json::from_str(&txt).map_err(|e| SyncError::Parse(e.to_string()))
    }
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()> {
        std::fs::create_dir_all(&self.dir).map_err(|e| SyncError::Io(e.to_string()))?;
        let f = self.file_for(&snapshot.vault_id);
        let tmp = f.with_extension("json.tmp");
        let txt =
            serde_json::to_string_pretty(snapshot).map_err(|e| SyncError::Parse(e.to_string()))?;
        std::fs::write(&tmp, txt).map_err(|e| SyncError::Io(e.to_string()))?;
        std::fs::rename(&tmp, &f).map_err(|e| SyncError::Io(e.to_string()))
    }
}

// ---------------------------------------------------------------- JSONBin ---
pub struct JsonBinProvider {
    name: String,
    base: String,
    api_key: String,
    bin_id: Mutex<String>,
}
impl JsonBinProvider {
    pub fn new(name: String, base: String, api_key: String, bin_id: String) -> Self {
        Self {
            name,
            base: if base.trim().is_empty() {
                "https://api.jsonbin.io/v3/b".into()
            } else {
                base.trim_end_matches('/').to_string()
            },
            api_key,
            bin_id: Mutex::new(bin_id),
        }
    }
    fn headers(&self, req: reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder {
        req.header("X-Master-Key", &self.api_key)
            .header("Content-Type", "application/json")
    }
}
impl SyncProvider for JsonBinProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::JsonBin
    }
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot> {
        let bin = self.bin_id.lock().unwrap().clone();
        if bin.is_empty() {
            return Ok(VaultSnapshot::empty(vault_id));
        }
        let url = format!("{}/{}/latest", self.base, bin);
        let resp = self
            .headers(http_client()?.get(&url))
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        let status = resp.status();
        if status.as_u16() == 404 {
            return Ok(VaultSnapshot::empty(vault_id));
        }
        if !status.is_success() {
            return Err(SyncError::Http(format!(
                "JSONBin pull HTTP {status}: {}",
                resp.text().unwrap_or_default()
            )));
        }
        let v: serde_json::Value = resp.json().map_err(|e| SyncError::Http(e.to_string()))?;
        let record = v.get("record").cloned().unwrap_or(v);
        if record.is_null() || record.get("vault_id").is_none() {
            return Ok(VaultSnapshot::empty(vault_id));
        }
        serde_json::from_value(record).map_err(|e| SyncError::Parse(e.to_string()))
    }
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()> {
        let bin = self.bin_id.lock().unwrap().clone();
        let body = serde_json::to_string(snapshot).map_err(|e| SyncError::Parse(e.to_string()))?;
        if bin.is_empty() {
            // Create a new bin and remember its id for this session.
            let resp = self
                .headers(http_client()?.post(&self.base))
                .header("X-Bin-Name", format!("hush-pmanager-{}", snapshot.vault_id))
                .header("X-Bin-Private", "true")
                .body(body)
                .send()
                .map_err(|e| SyncError::Http(e.to_string()))?;
            if !resp.status().is_success() {
                return Err(SyncError::Http(format!(
                    "JSONBin create HTTP {}: {}",
                    resp.status(),
                    resp.text().unwrap_or_default()
                )));
            }
            let v: serde_json::Value = resp.json().map_err(|e| SyncError::Http(e.to_string()))?;
            let new_id = v
                .pointer("/metadata/id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            *self.bin_id.lock().unwrap() = new_id;
            return Ok(());
        }
        let resp = self
            .headers(http_client()?.put(format!("{}/{bin}", self.base)))
            .body(body)
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(SyncError::Http(format!(
                "JSONBin push HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )))
        }
    }
}

// --------------------------------------------------------------- Supabase ---
pub struct SupabaseProvider {
    name: String,
    url: String,
    key: String,
    table: String,
    vault_id: String,
}
impl SupabaseProvider {
    pub fn new(name: String, url: String, key: String, table: String, vault_id: String) -> Self {
        Self {
            name,
            url: url.trim_end_matches('/').to_string(),
            key,
            table: if table.trim().is_empty() {
                "hush_vault_records".into()
            } else {
                table
            },
            vault_id,
        }
    }
    fn req(&self, req: reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder {
        req.header("apikey", &self.key)
            .header("Authorization", format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
    }
    fn rows_to_snapshot(&self, rows: &[serde_json::Value], vault_id: &str) -> VaultSnapshot {
        let mut snap = VaultSnapshot::empty(vault_id);
        for r in rows {
            let item_id = r
                .get("item_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            if item_id == HEADER_RECORD_ID {
                let ct = r.get("ciphertext").and_then(|x| x.as_str()).unwrap_or("");
                if let Ok(bytes) = B64.decode(ct) {
                    snap.header_json = String::from_utf8_lossy(&bytes).into_owned();
                }
                continue;
            }
            snap.records.push(SyncRecord {
                item_id,
                ciphertext_b64: r
                    .get("ciphertext")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                version: r.get("version").and_then(|x| x.as_i64()).unwrap_or(0) as u64,
                updated_at: r.get("updated_at").and_then(|x| x.as_i64()).unwrap_or(0),
                deleted: r.get("deleted").and_then(|x| x.as_bool()).unwrap_or(false),
            });
        }
        snap
    }
}
impl SyncProvider for SupabaseProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::Supabase
    }
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot> {
        let vid = if vault_id.is_empty() {
            &self.vault_id
        } else {
            vault_id
        };
        let url = format!(
            "{}/rest/v1/{}?vault_id=eq.{}&select=item_id,ciphertext,version,updated_at,deleted&limit=10000",
            self.url, self.table, vid
        );
        let resp = self
            .req(http_client()?.get(&url))
            .header("Accept", "application/json")
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(SyncError::Http(format!(
                "Supabase pull HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )));
        }
        let rows: Vec<serde_json::Value> =
            resp.json().map_err(|e| SyncError::Http(e.to_string()))?;
        Ok(self.rows_to_snapshot(&rows, vid))
    }
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()> {
        let mut rows: Vec<serde_json::Value> = Vec::new();
        if !snapshot.header_json.is_empty() {
            rows.push(serde_json::json!({
                "vault_id": snapshot.vault_id,
                "item_id": HEADER_RECORD_ID,
                "ciphertext": B64.encode(snapshot.header_json.as_bytes()),
                "version": 0,
                "updated_at": snapshot.exported_at,
                "deleted": false,
            }));
        }
        for rec in &snapshot.records {
            rows.push(serde_json::json!({
                "vault_id": snapshot.vault_id,
                "item_id": rec.item_id,
                "ciphertext": rec.ciphertext_b64,
                "version": rec.version as i64,
                "updated_at": rec.updated_at,
                "deleted": rec.deleted,
            }));
        }
        let url = format!("{}/rest/v1/{}", self.url, self.table);
        let resp = self
            .req(http_client()?.post(&url))
            .header("Prefer", "resolution=merge-duplicates,return=minimal")
            .json(&rows)
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if resp.status().is_success() || resp.status().as_u16() == 201 {
            Ok(())
        } else {
            Err(SyncError::Http(format!(
                "Supabase push HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )))
        }
    }
}

// ------------------------------------------------------------- REST API ---
/// Generic REST sync against any HTTP endpoint the user controls.
///
/// Contract (payloads are always the encrypted [`VaultSnapshot`] JSON):
/// - `GET {endpoint}` returns `200` with snapshot JSON, or `404` for an empty vault.
/// - `PUT {endpoint}` expects the snapshot JSON as its request body.
/// - A `{vault_id}` placeholder inside the endpoint is replaced with the vault id, so one endpoint can serve several vaults: `https://sync.example.com/vaults/{vault_id}`.
/// - Auth: header `auth_header` (option, default `Authorization`) with value `{auth_prefix}{token}` (option `auth_prefix`, default `Bearer `); the token is the provider secret (`secret_env` preferred) and is sent only when non-empty.
/// - GET responses may wrap the snapshot in a `data`, `record`, `snapshot`, `vault` or `result` object; it is unwrapped automatically.
///
/// Any tiny server implementing GET/PUT works (Cloudflare Worker, a home
/// HTTP server, a VPS script…). The server only ever sees ciphertext.
pub struct RestApiProvider {
    name: String,
    endpoint: String,
    token: String,
    auth_header: String,
    auth_prefix: String,
}
impl RestApiProvider {
    pub fn new(
        name: String,
        endpoint: String,
        token: String,
        auth_header: String,
        auth_prefix: String,
    ) -> Self {
        Self {
            name,
            endpoint: endpoint.trim().to_string(),
            token,
            auth_header: if auth_header.trim().is_empty() {
                "Authorization".into()
            } else {
                auth_header.trim().to_string()
            },
            auth_prefix: if auth_prefix.is_empty() {
                "Bearer ".into()
            } else {
                auth_prefix
            },
        }
    }
    fn url_for(&self, vault_id: &str) -> String {
        self.endpoint.replace("{vault_id}", vault_id)
    }
    fn check_endpoint(&self) -> Result<()> {
        if self.endpoint.is_empty() {
            Err(SyncError::Invalid(format!(
                "provider {}: REST endpoint missing (endpoint)",
                self.name
            )))
        } else {
            Ok(())
        }
    }
    fn auth(&self, req: reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder {
        if self.token.is_empty() {
            req
        } else {
            req.header(
                self.auth_header.as_str(),
                format!("{}{}", self.auth_prefix, self.token),
            )
        }
    }
    fn unwrap_snapshot(v: &serde_json::Value, vault_id: &str) -> Result<VaultSnapshot> {
        if v.get("vault_id").is_some() || v.get("records").is_some() {
            return serde_json::from_value(v.clone()).map_err(|e| SyncError::Parse(e.to_string()));
        }
        for key in ["data", "record", "snapshot", "vault", "result"] {
            if let Some(inner) = v.get(key) {
                if inner.get("vault_id").is_some() || inner.get("records").is_some() {
                    return serde_json::from_value(inner.clone())
                        .map_err(|e| SyncError::Parse(e.to_string()));
                }
            }
        }
        Ok(VaultSnapshot::empty(vault_id))
    }
}
impl SyncProvider for RestApiProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::RestApi
    }
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot> {
        self.check_endpoint()?;
        let url = self.url_for(vault_id);
        let resp = self
            .auth(http_client()?.get(&url))
            .header("Accept", "application/json")
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        let status = resp.status();
        if status.as_u16() == 404 {
            return Ok(VaultSnapshot::empty(vault_id));
        }
        if !status.is_success() {
            return Err(SyncError::Http(format!(
                "REST pull HTTP {status}: {}",
                resp.text().unwrap_or_default()
            )));
        }
        let v: serde_json::Value = resp.json().map_err(|e| SyncError::Http(e.to_string()))?;
        Self::unwrap_snapshot(&v, vault_id)
    }
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()> {
        self.check_endpoint()?;
        let url = self.url_for(&snapshot.vault_id);
        let body = serde_json::to_string(snapshot).map_err(|e| SyncError::Parse(e.to_string()))?;
        let resp = self
            .auth(http_client()?.put(&url))
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(SyncError::Http(format!(
                "REST push HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )))
        }
    }
}

// ---------------------------------------------------------------- Factory ---
pub fn provider_from_config(cfg: &ProviderConfig) -> Result<Box<dyn SyncProvider>> {
    let secret = cfg.resolved_secret();
    let opt = |k: &str| cfg.options.get(k).cloned().unwrap_or_default();
    let boxed: Box<dyn SyncProvider> = match cfg.kind {
        ProviderKind::JsonBin => Box::new(JsonBinProvider::new(
            cfg.name.clone(),
            cfg.endpoint.clone(),
            secret,
            opt("bin_id"),
        )),
        ProviderKind::Supabase => Box::new(SupabaseProvider::new(
            cfg.name.clone(),
            cfg.endpoint.clone(),
            secret,
            opt("table"),
            cfg.vault_id.clone(),
        )),
        ProviderKind::WebDav => Box::new(web::WebDavProvider::new(
            cfg.name.clone(),
            cfg.endpoint.clone(),
            cfg.username.clone(),
            secret,
        )),
        ProviderKind::Git => Box::new(web::GitProvider::new(
            cfg.name.clone(),
            if !opt("path").is_empty() {
                opt("path")
            } else {
                cfg.endpoint.clone()
            },
            opt("file_name"),
            opt("remote").eq_ignore_ascii_case("true"),
        )),
        ProviderKind::Dropbox => Box::new(web::DropboxProvider::new(cfg.name.clone(), secret)),
        ProviderKind::GoogleDrive => Box::new(web::GoogleDriveProvider::new(
            cfg.name.clone(),
            secret,
            opt("file_id"),
        )),
        ProviderKind::LocalFolder => {
            let dir = if !opt("path").is_empty() {
                std::path::PathBuf::from(opt("path"))
            } else if !cfg.endpoint.is_empty() {
                std::path::PathBuf::from(&cfg.endpoint)
            } else {
                return Err(SyncError::Invalid(format!(
                    "provider {}: local folder path missing (options.path)",
                    cfg.name
                )));
            };
            Box::new(LocalFolderProvider::new(cfg.name.clone(), dir))
        }
        ProviderKind::RestApi => Box::new(RestApiProvider::new(
            cfg.name.clone(),
            cfg.endpoint.clone(),
            secret,
            opt("auth_header"),
            opt("auth_prefix"),
        )),
    };
    Ok(boxed)
}

pub fn providers_from_configs(cfgs: &[ProviderConfig]) -> Vec<Box<dyn SyncProvider>> {
    cfgs.iter()
        .filter_map(|c| provider_from_config(c).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hush_crypto::KdfParams;
    use std::path::PathBuf;

    fn setup(tag: &str) -> (VaultService, PathBuf) {
        let path = std::env::temp_dir().join(format!("hush-sync-{tag}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let v = VaultService::open_or_create(&path, "master-pw-sync", &KdfParams::fast_for_tests())
            .unwrap();
        (v, path)
    }

    #[test]
    fn local_folder_roundtrip_and_sync() {
        let (mut v, db) = setup("local");
        v.add_login("GitHub", "u", "p", "", "", "").unwrap();
        let dir = std::env::temp_dir().join(format!("hush-sync-dir-{}", std::process::id()));
        let prov = LocalFolderProvider::new("local".into(), dir.clone());
        let stats = sync_one(&mut v, &prov).unwrap();
        assert_eq!(stats.pulled_new, 0);
        let pulled = prov.pull(v.vault_id()).unwrap();
        assert_eq!(pulled.records.len(), 1);
        assert!(!pulled.records[0].ciphertext_b64.contains("GitHub")); // encrypted at rest
        drop(v);
        let _ = std::fs::remove_file(&db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn memory_provider_seed_pull() {
        let (mut v, db) = setup("mem");
        v.add_login("Bank", "u", "p", "", "", "").unwrap();
        let snap = v.snapshot().unwrap();
        let mem = MemoryProvider::new("mem");
        mem.seed(snap.clone());
        let pulled = mem.pull(v.vault_id()).unwrap();
        assert_eq!(pulled.records.len(), snap.records.len());
        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn rest_url_and_unwrap() {
        let p = RestApiProvider::new(
            "r".into(),
            "https://sync.example.com/v/{vault_id}".into(),
            "tok".into(),
            String::new(),
            String::new(),
        );
        assert_eq!(p.url_for("abc"), "https://sync.example.com/v/abc");
        assert_eq!(p.auth_header, "Authorization");
        assert_eq!(p.auth_prefix, "Bearer ");

        // bare snapshot
        let bare = serde_json::json!({"vault_id": "abc", "records": []});
        assert_eq!(
            RestApiProvider::unwrap_snapshot(&bare, "abc")
                .unwrap()
                .vault_id,
            "abc"
        );
        // wrapped snapshot
        let wrapped = serde_json::json!({"data": {"vault_id": "abc", "records": []}});
        assert_eq!(
            RestApiProvider::unwrap_snapshot(&wrapped, "abc")
                .unwrap()
                .vault_id,
            "abc"
        );
        // anything else = empty
        let other = serde_json::json!({"hello": "world"});
        assert!(RestApiProvider::unwrap_snapshot(&other, "abc")
            .unwrap()
            .records
            .is_empty());
    }
}
