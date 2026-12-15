//! WebDAV/Nextcloud, Git, Dropbox and Google Drive providers.

use crate::{http_client, Result, SyncError};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hush_model::{ProviderKind, VaultSnapshot};
use std::process::Command;
use std::sync::Mutex;

fn snap_empty(vault_id: &str) -> VaultSnapshot {
    VaultSnapshot::empty(vault_id)
}

// ------------------------------------------------------------- WebDAV -----
pub struct WebDavProvider {
    name: String,
    endpoint: String, // full file URL, or base URL/dir
    username: String,
    password: String,
}
impl WebDavProvider {
    pub fn new(name: String, endpoint: String, username: String, password: String) -> Self {
        Self {
            name,
            endpoint: endpoint.trim_end_matches('/').to_string(),
            username,
            password,
        }
    }
    fn file_url(&self, vault_id: &str) -> String {
        if self.endpoint.ends_with(".json") {
            self.endpoint.clone()
        } else {
            format!("{}/hush-{vault_id}.json", self.endpoint)
        }
    }
    fn authed(&self, req: reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder {
        if !self.username.is_empty() || !self.password.is_empty() {
            let token = B64.encode(format!("{}:{}", self.username, self.password));
            req.header("Authorization", format!("Basic {token}"))
        } else {
            req
        }
    }
}
impl crate::SyncProvider for WebDavProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::WebDav
    }
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot> {
        let url = self.file_url(vault_id);
        let resp = self
            .authed(http_client()?.get(&url))
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if resp.status().as_u16() == 404 {
            return Ok(snap_empty(vault_id));
        }
        if !resp.status().is_success() {
            return Err(SyncError::Http(format!(
                "WebDAV pull HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )));
        }
        let txt = resp.text().map_err(|e| SyncError::Http(e.to_string()))?;
        if txt.trim().is_empty() {
            return Ok(snap_empty(vault_id));
        }
        serde_json::from_str(&txt).map_err(|e| SyncError::Parse(e.to_string()))
    }
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()> {
        let url = self.file_url(&snapshot.vault_id);
        // Best-effort MKCOL on parent (ignoreord failures — file may still PUT fine).
        if let Some(parent) = url.rsplit_once('/') {
            let _ = self
                .authed(
                    http_client()?
                        .request(reqwest::Method::from_bytes(b"MKCOL").unwrap(), parent.0),
                )
                .send();
        }
        let body = serde_json::to_string(snapshot).map_err(|e| SyncError::Parse(e.to_string()))?;
        let resp = self
            .authed(http_client()?.put(&url))
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if resp.status().is_success()
            || resp.status().as_u16() == 201
            || resp.status().as_u16() == 204
        {
            Ok(())
        } else {
            Err(SyncError::Http(format!(
                "WebDAV push HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )))
        }
    }
}

// ----------------------------------------------------------------- Git -----
pub struct GitProvider {
    name: String,
    repo: std::path::PathBuf,
    file_name: String,
    use_remote: bool,
}
impl GitProvider {
    pub fn new(name: String, repo: String, file_name: String, use_remote: bool) -> Self {
        Self {
            name,
            repo: std::path::PathBuf::from(repo),
            file_name: if file_name.trim().is_empty() {
                "hush-vault-sync.json".into()
            } else {
                file_name
            },
            use_remote,
        }
    }
    fn git(&self, args: &[&str]) -> std::result::Result<String, String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        let s = String::from_utf8_lossy(&out.stdout).into_owned();
        if out.status.success() {
            Ok(s)
        } else {
            Err(format!(
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            ))
        }
    }
    fn file_path(&self, vault_id: &str) -> std::path::PathBuf {
        let base = self.file_name.trim_end_matches(".json");
        self.repo.join(format!("{base}-{vault_id}.json"))
    }
}
impl crate::SyncProvider for GitProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::Git
    }
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot> {
        if self.use_remote {
            let _ = self.git(&["pull", "--rebase"]);
        }
        let f = self.file_path(vault_id);
        if !f.exists() {
            // fall back to the plain file name
            let plain = self.repo.join(&self.file_name);
            if plain.exists() {
                let txt =
                    std::fs::read_to_string(&plain).map_err(|e| SyncError::Io(e.to_string()))?;
                return serde_json::from_str(&txt).map_err(|e| SyncError::Parse(e.to_string()));
            }
            return Ok(snap_empty(vault_id));
        }
        let txt = std::fs::read_to_string(&f).map_err(|e| SyncError::Io(e.to_string()))?;
        serde_json::from_str(&txt).map_err(|e| SyncError::Parse(e.to_string()))
    }
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()> {
        if !self.repo.exists() {
            return Err(SyncError::Invalid(format!(
                "git repo path does not exist: {}",
                self.repo.display()
            )));
        }
        let f = self.file_path(&snapshot.vault_id);
        let txt =
            serde_json::to_string_pretty(snapshot).map_err(|e| SyncError::Parse(e.to_string()))?;
        std::fs::write(&f, txt).map_err(|e| SyncError::Io(e.to_string()))?;
        let rel = f
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let _ = self.git(&["add", &rel]);
        let msg = format!("hush-pmanager sync {}", snapshot.exported_at);
        let _ = self.git(&["commit", "-m", &msg]); // nothing-to-commit is fine
        if self.use_remote {
            self.git(&["push"]).map_err(SyncError::Http)?;
        }
        Ok(())
    }
}

// ------------------------------------------------------------- Dropbox -----
pub struct DropboxProvider {
    name: String,
    token: String,
}
impl DropboxProvider {
    pub fn new(name: String, token: String) -> Self {
        Self { name, token }
    }
    fn path_for(&self, vault_id: &str) -> String {
        format!("/hush-pmanager/hush-{vault_id}.json")
    }
}
impl crate::SyncProvider for DropboxProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::Dropbox
    }
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot> {
        let arg = serde_json::json!({ "path": self.path_for(vault_id) }).to_string();
        let resp = http_client()?
            .post("https://content.dropboxapi.com/2/files/download")
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Dropbox-API-Arg", arg)
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if resp.status().as_u16() == 409 {
            return Ok(snap_empty(vault_id));
        }
        if !resp.status().is_success() {
            return Err(SyncError::Http(format!(
                "Dropbox pull HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )));
        }
        let txt = resp.text().map_err(|e| SyncError::Http(e.to_string()))?;
        if txt.trim().is_empty() {
            return Ok(snap_empty(vault_id));
        }
        serde_json::from_str(&txt).map_err(|e| SyncError::Parse(e.to_string()))
    }
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()> {
        let arg = serde_json::json!({
            "path": self.path_for(&snapshot.vault_id),
            "mode": "overwrite",
            "autorename": false,
            "mute": false
        })
        .to_string();
        let body = serde_json::to_string(snapshot).map_err(|e| SyncError::Parse(e.to_string()))?;
        let resp = http_client()?
            .post("https://content.dropboxapi.com/2/files/upload")
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Dropbox-API-Arg", arg)
            .header("Content-Type", "application/octet-stream")
            .body(body)
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(SyncError::Http(format!(
                "Dropbox push HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )))
        }
    }
}

// ---------------------------------------------------------- Google Drive ---
pub struct GoogleDriveProvider {
    name: String,
    token: String,
    file_id: Mutex<String>,
}
impl GoogleDriveProvider {
    pub fn new(name: String, token: String, file_id: String) -> Self {
        Self {
            name,
            token,
            file_id: Mutex::new(file_id),
        }
    }
    fn find_file(&self, vault_id: &str) -> Result<String> {
        let known = self.file_id.lock().unwrap().clone();
        if !known.is_empty() {
            return Ok(known);
        }
        let fname = format!("hush-{vault_id}.json");
        let url = format!(
            "https://www.googleapis.com/drive/v3/files?q=name%3D%27{}%27&fields=files(id,name)",
            fname
        );
        let resp = http_client()?
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(SyncError::Http(format!(
                "Drive search HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )));
        }
        let v: serde_json::Value = resp.json().map_err(|e| SyncError::Http(e.to_string()))?;
        let id = v
            .pointer("/files/0/id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        if !id.is_empty() {
            *self.file_id.lock().unwrap() = id.clone();
        }
        Ok(id)
    }
}
impl crate::SyncProvider for GoogleDriveProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::GoogleDrive
    }
    fn pull(&self, vault_id: &str) -> Result<VaultSnapshot> {
        let id = self.find_file(vault_id)?;
        if id.is_empty() {
            return Ok(snap_empty(vault_id));
        }
        let resp = http_client()?
            .get(format!(
                "https://www.googleapis.com/drive/v3/files/{id}?alt=media"
            ))
            .header("Authorization", format!("Bearer {}", self.token))
            .send()
            .map_err(|e| SyncError::Http(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(SyncError::Http(format!(
                "Drive pull HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )));
        }
        let txt = resp.text().map_err(|e| SyncError::Http(e.to_string()))?;
        if txt.trim().is_empty() {
            return Ok(snap_empty(vault_id));
        }
        serde_json::from_str(&txt).map_err(|e| SyncError::Parse(e.to_string()))
    }
    fn push(&self, snapshot: &VaultSnapshot) -> Result<()> {
        let body = serde_json::to_string(snapshot).map_err(|e| SyncError::Parse(e.to_string()))?;
        let existing = self.find_file(&snapshot.vault_id)?;
        let resp = if existing.is_empty() {
            // multipart create
            let boundary = "hush-pmanager-boundary-7c9e2a";
            let meta = serde_json::json!({
                "name": format!("hush-{}.json", snapshot.vault_id),
                "mimeType": "application/json"
            })
            .to_string();
            let payload = format!(
                "--{b}\r\nContent-Type: application/json\r\n\r\n{meta}\r\n--{b}\r\nContent-Type: application/json\r\n\r\n{body}\r\n--{b}--\r\n",
                b = boundary
            );
            http_client()?
                .post("https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart")
                .header("Authorization", format!("Bearer {}", self.token))
                .header(
                    "Content-Type",
                    format!("multipart/related; boundary={boundary}"),
                )
                .body(payload)
                .send()
                .map_err(|e| SyncError::Http(e.to_string()))?
        } else {
            http_client()?
                .patch(format!(
                    "https://www.googleapis.com/upload/drive/v3/files/{existing}?uploadType=media"
                ))
                .header("Authorization", format!("Bearer {}", self.token))
                .header("Content-Type", "application/json")
                .body(body)
                .send()
                .map_err(|e| SyncError::Http(e.to_string()))?
        };
        if resp.status().is_success() {
            // remember created file id if Drive returned one
            if let Ok(v) = resp.json::<serde_json::Value>() {
                if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                    *self.file_id.lock().unwrap() = id.to_string();
                }
            }
            Ok(())
        } else {
            Err(SyncError::Http(format!(
                "Drive push HTTP {}: {}",
                resp.status(),
                resp.text().unwrap_or_default()
            )))
        }
    }
}
