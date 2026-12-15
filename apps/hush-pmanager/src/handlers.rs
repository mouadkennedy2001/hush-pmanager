//! CLI command handlers.

use crate::cli::*;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hush_crypto::{self, KdfParams};
use hush_i18n::Lang;
use hush_model::{ItemKind, ProviderConfig, ProviderKind, Settings, VaultItem};
use hush_vault::VaultService;
use std::path::{Path, PathBuf};

pub type CliResult<T> = Result<T, Box<dyn std::error::Error>>;

pub fn default_vault_path(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(p) = explicit {
        return p;
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".hush-pmanager").join("vault.db")
}

pub fn kdf_params() -> KdfParams {
    if std::env::var("HUSH_FAST_KDF")
        .map(|v| v == "1")
        .unwrap_or(false)
    {
        eprintln!("warning: HUSH_FAST_KDF=1 (weak KDF, demo/tests only)");
        KdfParams::fast_for_tests()
    } else {
        KdfParams::prod()
    }
}

/// Master password: env HUSH_MASTER_PASSWORD (tests/automation) or interactive prompt.
pub fn master_password(prompt: &str) -> CliResult<String> {
    if let Ok(p) = std::env::var("HUSH_MASTER_PASSWORD") {
        if !p.is_empty() {
            return Ok(p);
        }
    }
    Ok(rpassword::prompt_password(format!("{prompt}: "))?)
}

pub fn prompt_twice(label: &str) -> CliResult<String> {
    let a = master_password(label)?;
    if std::env::var("HUSH_MASTER_PASSWORD").is_ok() {
        return Ok(a);
    }
    let b = rpassword::prompt_password(format!("Confirm {label}: "))?;
    if a != b {
        return Err("values do not match".into());
    }
    Ok(a)
}

pub fn open_vault(path: &Path) -> CliResult<VaultService> {
    let pw = master_password("Master password")?;
    Ok(VaultService::open_or_create(path, &pw, &kdf_params())?)
}

pub fn load_settings(vault_path: &Path) -> Settings {
    Settings::load(&Settings::settings_path_for_vault(vault_path))
}
pub fn save_settings(vault_path: &Path, s: &Settings) -> CliResult<()> {
    s.save(&Settings::settings_path_for_vault(vault_path))?;
    Ok(())
}

pub fn fmt_date(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

pub fn print_item_row(i: &VaultItem) {
    let fav = if i.favorite { "★" } else { " " };
    let folder = i.folder.clone().unwrap_or_default();
    println!(
        "{fav} {:<28} {:<9} {:<22} {:<14} {}",
        truncate(&i.title, 28),
        i.kind.as_str(),
        truncate(&i.username, 22),
        truncate(&folder, 14),
        fmt_date(i.updated_at)
    );
    println!("  id: {}", i.id);
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!(
            "{}…",
            s.chars().take(n.saturating_sub(1)).collect::<String>()
        )
    }
}

fn mime_for(path: &Path) -> String {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "txt" | "md" => "text/plain".into(),
        "png" => "image/png".into(),
        "jpg" | "jpeg" => "image/jpeg".into(),
        "pdf" => "application/pdf".into(),
        "json" => "application/json".into(),
        "csv" => "text/csv".into(),
        "zip" => "application/zip".into(),
        _ => "application/octet-stream".into(),
    }
}

const BACKUP_MAGIC: &str = "HUSHBACKUP1";
const SHARE_MAGIC: &str = "HUSHSHARE1";

pub fn run(cmd: Command, vault_path: PathBuf) -> CliResult<()> {
    // Commands that do not need the vault:
    match &cmd {
        Command::Generate {
            length,
            no_symbols,
            no_digits,
            passphrase,
            words,
            separator,
        } => {
            if *passphrase {
                println!("{}", hush_util::generate_passphrase(*words, separator));
            } else {
                let opts = hush_util::generator::GenOptions {
                    length: *length,
                    upper: true,
                    lower: true,
                    digits: !no_digits,
                    symbols: !no_symbols,
                };
                let pw = hush_util::generate_password(&opts);
                let (bits, s) = hush_util::strength(&pw);
                println!("{pw}");
                eprintln!("strength: {} ({} bits)", s.label(), bits);
            }
            return Ok(());
        }
        Command::Lang => {
            let settings = load_settings(&vault_path);
            let lang = Lang::resolve(&settings.language);
            println!(
                "setting={} detected={} code={} rtl={}",
                settings.language,
                Lang::detect_system().code(),
                lang.code(),
                lang.is_rtl()
            );
            return Ok(());
        }
        Command::Update { apply } => {
            match crate::update::check_latest() {
                Ok(Some(info)) => {
                    println!(
                        "update available: {} -> {} (v{}, {})",
                        crate::update::current_version(),
                        info.tag,
                        info.version,
                        info.page_url
                    );
                    if *apply {
                        crate::update::apply(&info)?;
                        // The detached helper waits for this PID to exit,
                        // applies the update and relaunches the app.
                        println!("update staged — the app will restart to finish applying it");
                    }
                }
                Ok(None) => {
                    println!(
                        "you are up to date (hush-pmanager {})",
                        crate::update::current_version()
                    );
                }
                Err(e) => {
                    eprintln!("warning: update check failed: {e}");
                }
            }
            return Ok(());
        }
        _ => {}
    }

    let settings = load_settings(&vault_path);
    let lang = Lang::resolve(&settings.language);

    match cmd {
        Command::Init { pin } => {
            let pw = if vault_path.exists() {
                master_password("Master password")?
            } else {
                prompt_twice("New master password")?
            };
            let mut v = VaultService::open_or_create(&vault_path, &pw, &kdf_params())?;
            println!(
                "vault ready: {} (id {})",
                vault_path.display(),
                v.vault_id()
            );
            let pin_val = pin
                .or_else(|| std::env::var("HUSH_PIN").ok())
                .filter(|s| !s.is_empty());
            if let Some(p) = pin_val {
                v.set_pin(&p)?;
                println!("quick-unlock PIN set");
            }
            Ok(())
        }
        Command::Add {
            title,
            kind,
            username,
            password,
            generate,
            url,
            notes,
            folder,
            tags,
            favorite,
            totp,
            card_number,
            card_expiry,
            card_cvc,
            holder,
        } => {
            let mut v = open_vault(&vault_path)?;
            let item_kind = ItemKind::parse(&kind);
            let mut item = VaultItem::new(item_kind, &title);
            item.username = username;
            item.password = if generate {
                hush_util::generate_password(&hush_util::generator::GenOptions::default())
            } else if let Some(p) = password {
                p
            } else if std::env::var("HUSH_MASTER_PASSWORD").is_ok() {
                std::env::var("HUSH_ITEM_PASSWORD").unwrap_or_default()
            } else {
                rpassword::prompt_password("Item password (blank = generate): ")?
                    .if_empty_generate()
            };
            item.url = url;
            item.notes = notes;
            item.totp_secret = totp;
            item.folder = folder.filter(|s| !s.is_empty());
            if let Some(t) = tags {
                item.tags = t
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            item.favorite = favorite;
            if let Some(c) = card_number {
                item.card_number = c;
            }
            if let Some(c) = card_expiry {
                item.card_expiry = c;
            }
            if let Some(c) = card_cvc {
                item.card_cvc = c;
            }
            if let Some(c) = holder {
                item.holder_name = c;
            }
            let (bits, s) = hush_util::strength(&item.password);
            let saved = v.create_item(item)?;
            println!(
                "added {} ({}) strength={} ({} bits)",
                saved.id,
                saved.title,
                s.label(),
                bits
            );
            if generate {
                println!("generated password: {}", saved.password);
            }
            Ok(())
        }
        Command::List {
            trash,
            folder,
            kind,
        } => {
            let mut v = open_vault(&vault_path)?;
            let mut items = v.list_items(trash)?;
            if let Some(f) = &folder {
                items.retain(|i| i.folder.as_deref() == Some(f.as_str()));
            }
            if let Some(k) = &kind {
                let want = ItemKind::parse(k);
                items.retain(|i| i.kind == want);
            }
            if items.is_empty() {
                println!("{}", hush_i18n::t(lang, "no_items"));
            } else {
                for i in &items {
                    print_item_row(i);
                }
                println!("-- {} item(s)", items.len());
            }
            Ok(())
        }
        Command::Search { query } => {
            let mut v = open_vault(&vault_path)?;
            let items = v.search(&query)?;
            for i in &items {
                print_item_row(i);
            }
            println!("-- {} match(es)", items.len());
            Ok(())
        }
        Command::Show {
            id_or_title,
            show_password,
            copy_password,
        } => {
            let mut v = open_vault(&vault_path)?;
            let item = v.find(&id_or_title)?.ok_or("item not found")?;
            println!("title:    {}", item.title);
            println!("id:       {}", item.id);
            println!("type:     {}", item.kind.as_str());
            if !item.username.is_empty() {
                println!("username: {}", item.username);
            }
            if !item.password.is_empty() {
                if copy_password {
                    let secs = settings.clipboard_clear_seconds;
                    hush_util::copy_to_clipboard_and_clear(&item.password, secs)?;
                    println!("password: (copied, clears in {secs}s)");
                } else if show_password {
                    println!("password: {}", item.password);
                } else {
                    println!("password: ******** (use --show-password or --copy-password)");
                }
            }
            if !item.url.is_empty() {
                println!("url:      {}", item.url);
            }
            if !item.card_number.is_empty() {
                println!(
                    "card:     {} exp {} holder {}",
                    mask_card(&item.card_number),
                    item.card_expiry,
                    item.holder_name
                );
            }
            if !item.totp_secret.is_empty() {
                println!("totp:     present (use `totp` command)");
            }
            if !item.notes.is_empty() {
                println!("notes:\n{}", item.notes);
            }
            if let Some(f) = &item.folder {
                println!("folder:   {f}");
            }
            if !item.tags.is_empty() {
                println!("tags:     {}", item.tags.join(", "));
            }
            for a in &item.attachments {
                println!(
                    "attachment: {} ({} bytes, {})",
                    a.filename,
                    a.size(),
                    a.mime
                );
            }
            println!("updated:  {}", fmt_date(item.updated_at));
            if item.deleted {
                println!("(in trash)");
            }
            Ok(())
        }
        Command::Edit {
            id_or_title,
            title,
            username,
            password,
            url,
            notes,
            totp,
            folder,
            tags,
            favorite,
        } => {
            let mut v = open_vault(&vault_path)?;
            let mut item = v.find(&id_or_title)?.ok_or("item not found")?;
            if let Some(x) = title {
                item.title = x;
            }
            if let Some(x) = username {
                item.username = x;
            }
            if let Some(x) = password {
                item.password = x;
            }
            if let Some(x) = url {
                item.url = x;
            }
            if let Some(x) = notes {
                item.notes = x;
            }
            if let Some(x) = totp {
                item.totp_secret = x;
            }
            if let Some(x) = folder {
                item.folder = if x.is_empty() { None } else { Some(x) };
            }
            if let Some(x) = tags {
                item.tags = x
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            if let Some(x) = favorite {
                item.favorite = x;
            }
            let saved = v.update_item(item)?;
            println!("updated {} {}", saved.id, saved.title);
            Ok(())
        }
        Command::Delete { id_or_title } => {
            let mut v = open_vault(&vault_path)?;
            let item = v
                .find_including_deleted(&id_or_title)?
                .ok_or("item not found")?;
            v.delete_item(&item.id)?;
            println!("{} — {}", hush_i18n::t(lang, "deleted"), item.title);
            Ok(())
        }
        Command::Restore { id_or_title } => {
            let mut v = open_vault(&vault_path)?;
            let item = v
                .find_including_deleted(&id_or_title)?
                .ok_or("item not found")?;
            v.restore_item(&item.id)?;
            println!("restored {}", item.title);
            Ok(())
        }
        Command::Purge { id_or_title } => {
            let mut v = open_vault(&vault_path)?;
            let item = v
                .find_including_deleted(&id_or_title)?
                .ok_or("item not found")?;
            v.purge_item(&item.id)?;
            println!("purged permanently {}", item.title);
            Ok(())
        }
        Command::EmptyTrash => {
            let mut v = open_vault(&vault_path)?;
            let n = v.empty_trash()?;
            println!("trash emptied ({n} purged locally)");
            Ok(())
        }
        Command::Totp {
            id_title_or_secret,
            digits,
            period,
        } => {
            let mut v = open_vault(&vault_path)?;
            let (secret, d, p) = match v.find(&id_title_or_secret)? {
                Some(item) if !item.totp_secret.is_empty() => {
                    if item.totp_secret.starts_with("otpauth://") {
                        let prm = hush_util::parse_otpauth(&item.totp_secret)?;
                        (
                            prm.secret,
                            digits.unwrap_or(prm.digits),
                            period.unwrap_or(prm.period_secs),
                        )
                    } else {
                        (
                            item.totp_secret.clone(),
                            digits.unwrap_or(6),
                            period.unwrap_or(30),
                        )
                    }
                }
                _ => {
                    if id_title_or_secret.starts_with("otpauth://") {
                        let prm = hush_util::parse_otpauth(&id_title_or_secret)?;
                        (
                            prm.secret,
                            digits.unwrap_or(prm.digits),
                            period.unwrap_or(prm.period_secs),
                        )
                    } else {
                        (
                            id_title_or_secret.clone(),
                            digits.unwrap_or(6),
                            period.unwrap_or(30),
                        )
                    }
                }
            };
            let params = hush_util::TotpParams {
                secret,
                digits: d,
                period_secs: p,
            };
            let code = hush_util::totp::totp_at(&params, chrono::Utc::now().timestamp())?;
            println!("{code}  (valid {}s)", hush_util::totp::seconds_remaining(p));
            Ok(())
        }
        Command::Import { file, format } => {
            let text = std::fs::read_to_string(&file)?;
            let mut v = open_vault(&vault_path)?;
            let items = if text.starts_with(BACKUP_MAGIC) {
                import_encrypted_backup(&text)?
            } else {
                hush_util::import_text(&text, format.as_deref())?
            };
            let n = items.len();
            for item in items {
                v.create_item(item)?;
            }
            println!("imported {n} item(s)");
            Ok(())
        }
        Command::Export { file, format } => {
            let mut v = open_vault(&vault_path)?;
            let items = v.list_items(false)?;
            let text = match format.to_ascii_lowercase().as_str() {
                "json" => hush_util::export_json(&items),
                "encrypted" => export_encrypted_backup(&items)?,
                _ => hush_util::export_csv(&items),
            };
            std::fs::write(&file, text)?;
            println!(
                "exported {} item(s) -> {} ({})",
                items.len(),
                file.display(),
                format
            );
            Ok(())
        }
        Command::Attach {
            id_or_title,
            file,
            mime,
        } => {
            let mut v = open_vault(&vault_path)?;
            let item = v.find(&id_or_title)?.ok_or("item not found")?;
            let bytes = std::fs::read(&file)?;
            let fname = file
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".into());
            let m = mime.unwrap_or_else(|| mime_for(&file));
            let att = v.add_attachment(&item.id, &fname, &m, &bytes)?;
            println!(
                "attached {} ({} bytes) to {}",
                att.filename,
                att.size(),
                item.title
            );
            Ok(())
        }
        Command::Share { action } => match action {
            ShareAction::Create { id_or_title, out } => {
                let mut v = open_vault(&vault_path)?;
                let item = v.find(&id_or_title)?.ok_or("item not found")?;
                let pass = share_passphrase()?;
                let plain = serde_json::to_vec(&item)?;
                let blob = hush_crypto::encrypt_with_passphrase(&pass, &plain, &KdfParams::prod())?;
                let text = format!("{SHARE_MAGIC}\n{}\n", B64.encode(blob));
                match out {
                    Some(p) => {
                        std::fs::write(&p, &text)?;
                        println!(
                            "share bundle written to {} (keep its passphrase secret)",
                            p.display()
                        );
                    }
                    None => print!("{text}"),
                }
                Ok(())
            }
            ShareAction::Open { file } => {
                let text = std::fs::read_to_string(&file)?;
                let b64 = text
                    .lines()
                    .find(|l| !l.trim().is_empty() && *l != SHARE_MAGIC)
                    .ok_or("not a hush share bundle")?;
                let blob = B64.decode(b64.trim())?;
                let pass = share_passphrase()?;
                let plain = hush_crypto::decrypt_with_passphrase(&pass, &blob, &KdfParams::prod())?;
                let original: VaultItem = serde_json::from_slice(&plain)?;
                let mut v = open_vault(&vault_path)?;
                let mut copy = original;
                copy.id = hush_model::new_id();
                copy.title = format!("{} (shared)", copy.title);
                copy.deleted = false;
                copy.version = 1;
                let saved = v.create_item(copy)?;
                println!("imported shared item {} ({})", saved.id, saved.title);
                Ok(())
            }
        },
        Command::Pin {
            action,
            value,
            biometric,
        } => {
            match action.to_ascii_lowercase().as_str() {
                "set" => {
                    let pin = value
                        .or_else(|| std::env::var("HUSH_PIN").ok())
                        .filter(|s| !s.is_empty())
                        .ok_or("provide --value or env HUSH_PIN")?;
                    let mut v = open_vault(&vault_path)?;
                    v.set_pin(&pin)?;
                    println!("PIN set (quick unlock)");
                }
                "unlock" => {
                    let pin = value
                        .or_else(|| std::env::var("HUSH_PIN").ok())
                        .filter(|s| !s.is_empty())
                        .ok_or("provide --value or env HUSH_PIN")?;
                    let v = VaultService::unlock_with_pin(&vault_path, &pin, &kdf_params())?;
                    println!("PIN unlock OK (vault {})", v.vault_id());
                    if biometric {
                        println!("note: biometric unlock uses the OS prompt where supported; PIN wrap is the cross-platform fallback on Windows/Linux.");
                    }
                }
                "clear" => {
                    let mut v = open_vault(&vault_path)?;
                    v.clear_pin()?;
                    println!("PIN cleared");
                }
                other => {
                    return Err(format!("unknown pin action '{other}' (set|unlock|clear)").into())
                }
            }
            Ok(())
        }
        Command::Sync { provider } => {
            let mut v = open_vault(&vault_path)?;
            let mut settings = load_settings(&vault_path);
            let cfgs: Vec<ProviderConfig> = settings
                .providers
                .iter()
                .filter(|c| {
                    provider
                        .as_ref()
                        .map(|p| c.name.contains(p.as_str()))
                        .unwrap_or(true)
                })
                .cloned()
                .collect();
            if cfgs.is_empty() {
                println!("no sync providers configured — add one: hush-pmanager provider add --kind jsonbin --name mybin ...");
                return Ok(());
            }
            let providers = hush_sync::providers_from_configs(&cfgs);
            let results = hush_sync::sync_all(&mut v, &providers, &mut settings.last_sync);
            for (name, r) in &results {
                match r {
                    Ok(st) => println!(
                        "✓ {name}: new={} updated={} kept_local={} same={}",
                        st.pulled_new, st.applied_updates, st.kept_local_newer, st.skipped_same
                    ),
                    Err(e) => println!("✗ {name}: {e}"),
                }
            }
            save_settings(&vault_path, &settings)?;
            Ok(())
        }
        Command::Provider { action } => provider_action(action, &vault_path),
        Command::ChangePassword => {
            let mut v = open_vault(&vault_path)?;
            let new_pw = std::env::var("HUSH_NEW_PASSWORD")
                .ok()
                .filter(|s| !s.is_empty())
                .ok_or("set env HUSH_NEW_PASSWORD or run interactively")?;
            v.change_password(&new_pw)?;
            println!("master password changed");
            Ok(())
        }
        Command::Doctor => {
            println!("hush-pmanager {}", env!("CARGO_PKG_VERSION"));
            println!(
                "vault: {} (exists={})",
                vault_path.display(),
                vault_path.exists()
            );
            println!("language setting: {} -> {}", settings.language, lang.code());
            let mut v = open_vault(&vault_path)?;
            let (active, trash) = v.stats()?;
            println!(
                "items: {active} active, {trash} trashed; vault_id={}",
                v.vault_id()
            );
            println!("providers configured: {}", settings.providers.len());
            for c in &settings.providers {
                println!(
                    "  - {} [{}] endpoint={}",
                    c.name,
                    c.kind.as_str(),
                    c.endpoint
                );
            }
            Ok(())
        }
        Command::Generate { .. } | Command::Lang | Command::Update { .. } => unreachable!(),
    }
}

trait IfEmptyGenerate {
    fn if_empty_generate(self) -> String;
}
impl IfEmptyGenerate for String {
    fn if_empty_generate(self) -> String {
        if self.is_empty() {
            hush_util::generate_password(&hush_util::generator::GenOptions::default())
        } else {
            self
        }
    }
}

fn mask_card(num: &str) -> String {
    let digits: String = num.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() <= 4 {
        "••••".into()
    } else {
        format!("•••• •••• •••• {}", &digits[digits.len() - 4..])
    }
}

fn share_passphrase() -> CliResult<String> {
    if let Ok(p) = std::env::var("HUSH_SHARE_PASSWORD") {
        if !p.is_empty() {
            return Ok(p);
        }
    }
    Ok(rpassword::prompt_password("Share passphrase: ")?)
}

fn export_passphrase() -> CliResult<String> {
    if let Ok(p) = std::env::var("HUSH_EXPORT_PASSWORD") {
        if !p.is_empty() {
            return Ok(p);
        }
    }
    Ok(rpassword::prompt_password("Export passphrase: ")?)
}

fn export_encrypted_backup(items: &[VaultItem]) -> CliResult<String> {
    let pass = export_passphrase()?;
    let plain = serde_json::to_vec(&items)?;
    let blob = hush_crypto::encrypt_with_passphrase(&pass, &plain, &KdfParams::prod())?;
    Ok(format!("{BACKUP_MAGIC}\n{}\n", B64.encode(blob)))
}

fn import_encrypted_backup(text: &str) -> CliResult<Vec<VaultItem>> {
    let b64 = text
        .lines()
        .find(|l| !l.trim().is_empty() && *l != BACKUP_MAGIC)
        .ok_or("not a hush encrypted backup")?;
    let blob = B64.decode(b64.trim())?;
    let pass = export_passphrase()?;
    let plain = hush_crypto::decrypt_with_passphrase(&pass, &blob, &KdfParams::prod())?;
    Ok(serde_json::from_slice(&plain)?)
}

fn provider_action(action: ProviderAction, vault_path: &Path) -> CliResult<()> {
    let mut settings = load_settings(vault_path);
    match action {
        ProviderAction::Add {
            kind,
            name,
            endpoint,
            vault_id,
            secret_env,
            secret,
            username,
            options,
        } => {
            let kind = ProviderKind::parse(&kind).ok_or_else(|| format!("unknown provider kind '{kind}' (jsonbin|supabase|webdav|git|dropbox|gdrive|local|rest)"))?;
            let mut cfg = ProviderConfig::new(kind, name.clone());
            cfg.endpoint = endpoint;
            cfg.vault_id = vault_id;
            cfg.secret_env = secret_env;
            cfg.secret = secret;
            cfg.username = username;
            for o in &options {
                if let Some((k, v)) = o.split_once('=') {
                    cfg.options
                        .insert(k.trim().to_string(), v.trim().to_string());
                }
            }
            // Re-adding a provider with an existing name replaces it instead
            // of registering a duplicate (settings are shared per directory,
            // so copied vaults would otherwise accumulate duplicates).
            settings.providers.retain(|c| c.name != cfg.name);
            settings.providers.push(cfg);
            save_settings(vault_path, &settings)?;
            println!(
                "provider '{name}' added ({}) — run `sync` to use it",
                kind.as_str()
            );
            Ok(())
        }
        ProviderAction::List => {
            if settings.providers.is_empty() {
                println!("(none) — add: provider add --kind jsonbin --name home --secret-env JSONBIN_KEY --option bin_id=...");
            }
            for c in &settings.providers {
                let secret_state = if !c.secret_env.is_empty() {
                    format!("secret via env ${}", c.secret_env)
                } else if !c.secret.is_empty() {
                    "secret inline (discouraged)".to_string()
                } else {
                    "no secret".to_string()
                };
                println!(
                    "- {} [{}] endpoint={} vault={} {} options={:?}",
                    c.name,
                    c.kind.as_str(),
                    c.endpoint,
                    c.vault_id,
                    secret_state,
                    c.options
                );
            }
            Ok(())
        }
        ProviderAction::Remove { name_or_id } => {
            let before = settings.providers.len();
            settings
                .providers
                .retain(|c| c.name != name_or_id && c.id != name_or_id);
            save_settings(vault_path, &settings)?;
            println!("removed {} provider(s)", before - settings.providers.len());
            Ok(())
        }
        ProviderAction::Test { provider } => {
            let v = open_vault(vault_path)?;
            let vid = v.vault_id().to_string();
            let cfgs: Vec<ProviderConfig> = settings
                .providers
                .iter()
                .filter(|c| {
                    provider
                        .as_ref()
                        .map(|p| c.name.contains(p.as_str()))
                        .unwrap_or(true)
                })
                .cloned()
                .collect();
            if cfgs.is_empty() {
                println!("no providers to test");
                return Ok(());
            }
            for c in &cfgs {
                match hush_sync::provider_from_config(c) {
                    Ok(p) => match p.ping(&vid) {
                        Ok(()) => println!("✓ {} reachable", c.name),
                        Err(e) => println!("✗ {}: {e}", c.name),
                    },
                    Err(e) => println!("✗ {}: bad config: {e}", c.name),
                }
            }
            Ok(())
        }
    }
}
