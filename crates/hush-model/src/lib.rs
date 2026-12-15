//! hush-model — shared data types for hush-pmanager.
//! Items are ALWAYS encrypted before leaving the vault; sync providers only
//! ever see opaque `SyncRecord` ciphertexts.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

pub fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}
pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Login,
    Note,
    Card,
    Identity,
    Totp,
}
impl ItemKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ItemKind::Login => "login",
            ItemKind::Note => "note",
            ItemKind::Card => "card",
            ItemKind::Identity => "identity",
            ItemKind::Totp => "totp",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "note" => ItemKind::Note,
            "card" | "creditcard" | "credit_card" => ItemKind::Card,
            "identity" | "person" => ItemKind::Identity,
            "totp" | "otp" | "authenticator" => ItemKind::Totp,
            _ => ItemKind::Login,
        }
    }
    pub fn all() -> [ItemKind; 5] {
        [
            ItemKind::Login,
            ItemKind::Note,
            ItemKind::Card,
            ItemKind::Identity,
            ItemKind::Totp,
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub filename: String,
    pub mime: String,
    /// Plaintext inside the item; the whole item is encrypted, so this stays secret.
    pub data_b64: String,
}
impl Attachment {
    pub fn new(filename: String, mime: String, bytes: &[u8]) -> Self {
        Self {
            id: new_id(),
            filename,
            mime,
            data_b64: B64.encode(bytes),
        }
    }
    pub fn bytes(&self) -> Vec<u8> {
        B64.decode(&self.data_b64).unwrap_or_default()
    }
    pub fn size(&self) -> usize {
        self.bytes().len()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultItem {
    pub id: String,
    pub kind: ItemKind,
    pub title: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub totp_secret: String,
    #[serde(default)]
    pub card_number: String,
    #[serde(default)]
    pub card_expiry: String,
    #[serde(default)]
    pub card_cvc: String,
    #[serde(default)]
    pub holder_name: String,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    pub created_at: i64,
    pub updated_at: i64,
    pub version: u64,
    #[serde(default)]
    pub deleted: bool,
}

impl VaultItem {
    pub fn new(kind: ItemKind, title: impl Into<String>) -> Self {
        let t = now_ts();
        Self {
            id: new_id(),
            kind,
            title: title.into(),
            username: String::new(),
            password: String::new(),
            url: String::new(),
            notes: String::new(),
            totp_secret: String::new(),
            card_number: String::new(),
            card_expiry: String::new(),
            card_cvc: String::new(),
            holder_name: String::new(),
            favorite: false,
            folder: None,
            tags: Vec::new(),
            attachments: Vec::new(),
            created_at: t,
            updated_at: t,
            version: 1,
            deleted: false,
        }
    }
    /// Bump version + timestamp for conflict resolution (LWW by (version, updated_at)).
    pub fn touch(&mut self) {
        self.version = self.version.saturating_add(1);
        let t = now_ts();
        self.updated_at = if t <= self.updated_at {
            self.updated_at + 1
        } else {
            t
        };
    }
    pub fn search_text(&self) -> String {
        format!(
            "{} {} {} {} {} {} {}",
            self.title,
            self.username,
            self.url,
            self.notes,
            self.folder.clone().unwrap_or_default(),
            self.tags.join(" "),
            self.kind.as_str()
        )
        .to_lowercase()
    }
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        q.is_empty() || self.search_text().contains(&q)
    }
}

/// One encrypted item record as stored/synced everywhere. Providers never see plaintext.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncRecord {
    pub item_id: String,
    /// base64( nonce || ciphertext ) of the serialized VaultItem.
    pub ciphertext_b64: String,
    pub version: u64,
    pub updated_at: i64,
    pub deleted: bool,
}
impl SyncRecord {
    /// Ordering key for last-write-wins merge.
    pub fn stamp(&self) -> (u64, i64) {
        (self.version, self.updated_at)
    }
}

/// Whole-vault snapshot exchanged with file-like providers (WebDAV/Git/Dropbox/Drive/JSONBin/Local).
/// Contains only ciphertexts + the (non-secret) KDF header JSON.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultSnapshot {
    pub vault_id: String,
    #[serde(default)]
    pub header_json: String,
    #[serde(default)]
    pub records: Vec<SyncRecord>,
    #[serde(default)]
    pub exported_at: i64,
}
impl VaultSnapshot {
    pub fn empty(vault_id: impl Into<String>) -> Self {
        Self {
            vault_id: vault_id.into(),
            header_json: String::new(),
            records: Vec::new(),
            exported_at: now_ts(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    JsonBin,
    Supabase,
    WebDav,
    Git,
    Dropbox,
    GoogleDrive,
    LocalFolder,
    /// Generic REST API endpoint (user's own server/worker): GET/PUT of the
    /// encrypted vault snapshot JSON. See hush-sync docs for the contract.
    RestApi,
}
impl ProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderKind::JsonBin => "jsonbin",
            ProviderKind::Supabase => "supabase",
            ProviderKind::WebDav => "webdav",
            ProviderKind::Git => "git",
            ProviderKind::Dropbox => "dropbox",
            ProviderKind::GoogleDrive => "gdrive",
            ProviderKind::LocalFolder => "local",
            ProviderKind::RestApi => "rest",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        let normalized: String = s
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| *c != '_' && *c != '-')
            .collect();
        match normalized.as_str() {
            "jsonbin" => Some(ProviderKind::JsonBin),
            "supabase" => Some(ProviderKind::Supabase),
            "webdav" | "nextcloud" => Some(ProviderKind::WebDav),
            "git" | "github" | "gitlab" => Some(ProviderKind::Git),
            "dropbox" => Some(ProviderKind::Dropbox),
            "gdrive" | "googledrive" | "drive" => Some(ProviderKind::GoogleDrive),
            "local" | "localfolder" | "folder" => Some(ProviderKind::LocalFolder),
            "rest" | "restapi" | "api" | "genericrest" | "httpsync" => Some(ProviderKind::RestApi),
            _ => None,
        }
    }
    pub fn all() -> [ProviderKind; 8] {
        [
            ProviderKind::JsonBin,
            ProviderKind::Supabase,
            ProviderKind::WebDav,
            ProviderKind::Git,
            ProviderKind::Dropbox,
            ProviderKind::GoogleDrive,
            ProviderKind::LocalFolder,
            ProviderKind::RestApi,
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub vault_id: String,
    /// Name of an environment variable holding the secret (preferred over `secret`).
    #[serde(default)]
    pub secret_env: String,
    /// Direct secret. Discouraged: prefer `secret_env` or your OS keychain env.
    #[serde(default)]
    pub secret: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub options: HashMap<String, String>,
}
impl ProviderConfig {
    pub fn new(kind: ProviderKind, name: impl Into<String>) -> Self {
        Self {
            id: new_id(),
            kind,
            name: name.into(),
            endpoint: String::new(),
            vault_id: String::new(),
            secret_env: String::new(),
            secret: String::new(),
            username: String::new(),
            options: HashMap::new(),
        }
    }
    /// Resolve the effective secret: env var first, then inline value.
    pub fn resolved_secret(&self) -> String {
        if !self.secret_env.trim().is_empty() {
            if let Ok(v) = std::env::var(self.secret_env.trim()) {
                if !v.trim().is_empty() {
                    return v;
                }
            }
        }
        self.secret.clone()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    /// "system" | "ar" | "en"
    #[serde(default = "default_lang")]
    pub language: String,
    /// "system" | "light" | "dark"
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_auto_lock")]
    pub auto_lock_minutes: u64,
    #[serde(default = "default_clip_clear")]
    pub clipboard_clear_seconds: u64,
    #[serde(default)]
    pub providers: Vec<ProviderConfig>,
    #[serde(default)]
    pub last_sync: HashMap<String, i64>,
    /// Quietly check GitHub for a newer release at GUI startup (default on).
    /// Set to false in this JSON to disable all update checks.
    #[serde(default = "default_true")]
    pub update_check: bool,
}
fn default_lang() -> String {
    "system".into()
}
fn default_theme() -> String {
    "system".into()
}
fn default_auto_lock() -> u64 {
    5
}
fn default_clip_clear() -> u64 {
    45
}
fn default_true() -> bool {
    true
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            language: default_lang(),
            theme: default_theme(),
            auto_lock_minutes: default_auto_lock(),
            clipboard_clear_seconds: default_clip_clear(),
            providers: Vec::new(),
            last_sync: HashMap::new(),
            update_check: true,
        }
    }
}
impl Settings {
    pub fn load(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(txt) => serde_json::from_str(&txt).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let txt = serde_json::to_string_pretty(self).unwrap_or_default();
        std::fs::write(path, txt)
    }
    pub fn settings_path_for_vault(vault_path: &std::path::Path) -> std::path::PathBuf {
        let dir = vault_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        dir.join("hush-pmanager-settings.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_touch_increases_version() {
        let mut i = VaultItem::new(ItemKind::Login, "GitHub");
        let v = i.version;
        i.touch();
        assert!(i.version > v);
        assert!(i.matches("git"));
        assert!(!i.matches("gitlab-xyz"));
    }

    #[test]
    fn provider_parse_and_settings_roundtrip() {
        assert_eq!(ProviderKind::parse("JSONBin"), Some(ProviderKind::JsonBin));
        assert_eq!(ProviderKind::parse("nextcloud"), Some(ProviderKind::WebDav));
        assert_eq!(
            ProviderKind::parse("gdrive"),
            Some(ProviderKind::GoogleDrive)
        );
        let s = Settings::default();
        assert_eq!(s.auto_lock_minutes, 5);
        let j = serde_json::to_string(&s).unwrap();
        let s2: Settings = serde_json::from_str(&j).unwrap();
        assert_eq!(s2.language, "system");
    }
}
