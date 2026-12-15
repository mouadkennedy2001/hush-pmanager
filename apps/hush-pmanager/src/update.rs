//! Self-update: check GitHub releases for a newer hush-pmanager, download
//! the matching asset and apply it.
//!
//! * Installed layout (`unins000.exe` next to `bin\`): the `Setup.exe`
//!   asset is downloaded and silently re-run over the same install dir.
//! * Portable layout: the portable zip is downloaded and extracted over
//!   the app root.
//!
//! Applying happens in a detached PowerShell helper that waits for this
//! process to exit, applies the update, and relaunches the app — so the
//! caller only has to quit promptly after [`apply`] returns.

use std::path::{Path, PathBuf};

pub const LATEST_URL: &str =
    "https://api.github.com/repos/mouadkennedy2001/hush-pmanager/releases/latest";

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    /// Version without leading `v`, e.g. `0.3.0`.
    pub version: String,
    /// Full tag, e.g. `v0.3.0`.
    pub tag: String,
    pub page_url: String,
    pub installer_url: Option<String>,
    pub portable_url: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// True when `candidate` (e.g. `v0.10.2`) is strictly newer than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    fn parts(s: &str) -> Vec<u64> {
        s.trim_start_matches(['v', 'V'])
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|p| {
                if p.is_empty() {
                    None
                } else {
                    p.parse::<u64>().ok()
                }
            })
            .collect()
    }
    let a = parts(candidate);
    let b = parts(current);
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Query GitHub for the latest release; `Ok(Some)` only when it is newer
/// than the running version.
pub fn check_latest() -> Result<Option<UpdateInfo>, String> {
    let client = hush_sync::http_client().map_err(|e| e.to_string())?;
    let resp = client
        .get(LATEST_URL)
        .header("User-Agent", "hush-pmanager-updater")
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("update check request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub HTTP {}", resp.status()));
    }
    let v: serde_json::Value = resp.json().map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().unwrap_or("").to_string();
    if tag.is_empty() || !is_newer(&tag, current_version()) {
        return Ok(None);
    }
    let mut installer_url = None;
    let mut portable_url = None;
    if let Some(assets) = v["assets"].as_array() {
        for a in assets {
            let name = a["name"].as_str().unwrap_or("");
            let url = a["browser_download_url"].as_str().unwrap_or("").to_string();
            if url.is_empty() {
                continue;
            }
            if name.ends_with("Setup.exe") {
                installer_url = Some(url);
            } else if name == "hush-pmanager-portable.zip" {
                portable_url = Some(url);
            }
        }
    }
    Ok(Some(UpdateInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        tag,
        page_url: v["html_url"].as_str().unwrap_or("").to_string(),
        installer_url,
        portable_url,
    }))
}

fn download(url: &str, dest: &Path) -> Result<(), String> {
    let client = hush_sync::http_client().map_err(|e| e.to_string())?;
    let mut resp = client
        .get(url)
        .header("User-Agent", "hush-pmanager-updater")
        .send()
        .map_err(|e| format!("update download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("update download HTTP {}", resp.status()));
    }
    let mut f = std::fs::File::create(dest)
        .map_err(|e| format!("cannot create {}: {e}", dest.display()))?;
    std::io::copy(&mut resp, &mut f).map_err(|e| format!("update download write failed: {e}"))?;
    Ok(())
}

/// App root directory: the parent of `bin\` in the packaged layout, else the
/// executable's own directory (dev builds).
pub fn app_root() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let is_bin = dir
        .file_name()
        .map(|n| n.eq_ignore_ascii_case("bin"))
        .unwrap_or(false);
    if is_bin {
        dir.parent().map(|p| p.to_path_buf()).unwrap_or(dir)
    } else {
        dir
    }
}

/// Installed (Inno) layout vs portable zip layout.
pub fn is_installed() -> bool {
    app_root().join("unins000.exe").exists()
}

/// Download the update asset, spawn the detached applier script and return.
/// The caller should quit the app right away; the helper waits for this
/// PID to disappear, applies the update and relaunches the app.
pub fn apply(info: &UpdateInfo) -> Result<(), String> {
    #[cfg(windows)]
    {
        apply_windows(info)
    }
    #[cfg(not(windows))]
    {
        Err(format!(
            "automatic apply is only implemented on Windows; download manually: {}",
            info.page_url
        ))
    }
}

#[cfg(windows)]
fn apply_windows(info: &UpdateInfo) -> Result<(), String> {
    let root = app_root();
    let exe = root.join("bin").join("hush-pmanager.exe");
    let tmp = std::env::temp_dir();
    let pid = std::process::id();
    let body = if is_installed() {
        let url = info
            .installer_url
            .clone()
            .ok_or_else(|| "release has no installer asset".to_string())?;
        let setup = tmp.join("hush-update-Setup.exe");
        download(&url, &setup)?;
        format!(
            "$pidToWait = {pid}\n\
             Wait-Process -Id $pidToWait -ErrorAction SilentlyContinue\n\
             Start-Sleep -Milliseconds 500\n\
             & '{setup}' /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /DIR='{root}'\n\
             Start-Process '{exe}'\n\
             Remove-Item '{setup}' -Force -ErrorAction SilentlyContinue\n",
            pid = pid,
            setup = setup.display(),
            root = root.display(),
            exe = exe.display(),
        )
    } else {
        let url = info
            .portable_url
            .clone()
            .ok_or_else(|| "release has no portable asset".to_string())?;
        let zip = tmp.join("hush-update-portable.zip");
        download(&url, &zip)?;
        format!(
            "$pidToWait = {pid}\n\
             Wait-Process -Id $pidToWait -ErrorAction SilentlyContinue\n\
             Start-Sleep -Milliseconds 500\n\
             Expand-Archive -Path '{zip}' -DestinationPath '{root}' -Force\n\
             Start-Process '{exe}'\n\
             Remove-Item '{zip}' -Force -ErrorAction SilentlyContinue\n",
            pid = pid,
            zip = zip.display(),
            root = root.display(),
            exe = exe.display(),
        )
    };
    let script = tmp.join("hush-update.ps1");
    // Best-effort UTF-8 without BOM is fine for pure-ASCII paths/scripts.
    std::fs::write(&script, body)
        .map_err(|e| format!("cannot write update script {}: {e}", script.display()))?;
    std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script)
        .spawn()
        .map_err(|e| format!("cannot launch update helper: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn version_compare() {
        assert!(is_newer("v0.3.0", "0.2.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.1.9", "0.2.0"));
        assert!(!is_newer("0.2", "0.2.0"));
        assert!(is_newer("v0.2.1", "0.2.0"));
    }
}
