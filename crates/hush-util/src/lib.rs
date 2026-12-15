//! hush-util — password generator, strength meter, TOTP (RFC 6238),
//! clipboard auto-clear worker, and import/export (CSV/JSON/KeePass XML).

pub mod generator;
pub mod totp;
pub mod transfer;

pub use generator::{generate_passphrase, generate_password, strength, Strength};
pub use totp::{current_totp, hotp, parse_otpauth, TotpParams};
pub use transfer::{
    export_csv, export_json, import_csv, import_json_any, import_keepass_xml, import_text,
    ExportFormat, ImportFormat,
};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum UtilError {
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("clipboard unavailable: {0}")]
    Clipboard(String),
    #[error("parse error: {0}")]
    Parse(String),
}
pub type Result<T> = std::result::Result<T, UtilError>;

/// Copy text to the clipboard and clear it after `clear_after_secs`
/// (only if the clipboard still holds our secret). Returns immediately.
pub fn copy_to_clipboard_and_clear(text: &str, clear_after_secs: u64) -> Result<()> {
    let mut clip = arboard::Clipboard::new().map_err(|e| UtilError::Clipboard(e.to_string()))?;
    clip.set_text(text.to_string())
        .map_err(|e| UtilError::Clipboard(e.to_string()))?;
    if clear_after_secs > 0 {
        let secret = text.to_string();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(clear_after_secs));
            if let Ok(mut c) = arboard::Clipboard::new() {
                let still_ours = c.get_text().map(|t| t == secret).unwrap_or(false);
                if still_ours {
                    let _ = c.clear();
                }
            }
        });
    }
    Ok(())
}

pub fn clipboard_get() -> Result<String> {
    let mut clip = arboard::Clipboard::new().map_err(|e| UtilError::Clipboard(e.to_string()))?;
    clip.get_text()
        .map_err(|e| UtilError::Clipboard(e.to_string()))
}
