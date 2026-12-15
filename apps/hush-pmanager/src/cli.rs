//! Command-line interface definition (clap derive).

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "hush-pmanager",
    version,
    about = "Hush — offline-first encrypted password manager (Rust). No subcommand: GUI (--features gui) or interactive menu.",
    arg_required_else_help = true
)]
pub struct Args {
    /// Path to the vault database (default: ~/.hush-pmanager/vault.db)
    #[arg(long, global = true)]
    pub vault: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Create a new vault (or verify unlock if it already exists)
    Init {
        /// Set a quick-unlock PIN right away
        #[arg(long)]
        pin: Option<String>,
    },
    /// Add a new item
    Add {
        title: String,
        #[arg(long, default_value = "login")]
        kind: String,
        #[arg(long, default_value = "")]
        username: String,
        /// Item password (prompted interactively if omitted)
        #[arg(long)]
        password: Option<String>,
        /// Generate a strong password instead of prompting
        #[arg(long)]
        generate: bool,
        #[arg(long, default_value = "")]
        url: String,
        #[arg(long, default_value = "")]
        notes: String,
        #[arg(long)]
        folder: Option<String>,
        /// Comma-separated tags
        #[arg(long)]
        tags: Option<String>,
        #[arg(long)]
        favorite: bool,
        /// TOTP secret (base32) or otpauth:// URL
        #[arg(long, default_value = "")]
        totp: String,
        #[arg(long)]
        card_number: Option<String>,
        #[arg(long)]
        card_expiry: Option<String>,
        #[arg(long)]
        card_cvc: Option<String>,
        #[arg(long)]
        holder: Option<String>,
    },
    /// List items
    List {
        #[arg(long)]
        trash: bool,
        #[arg(long)]
        folder: Option<String>,
        #[arg(long)]
        kind: Option<String>,
    },
    /// Search items by text
    Search { query: String },
    /// Show one item by id or exact title
    Show {
        id_or_title: String,
        #[arg(long)]
        show_password: bool,
        /// Copy the password to clipboard (auto-clears)
        #[arg(long)]
        copy_password: bool,
    },
    /// Edit fields of an item (only provided flags change)
    Edit {
        id_or_title: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        username: Option<String>,
        #[arg(long)]
        password: Option<String>,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        notes: Option<String>,
        #[arg(long)]
        totp: Option<String>,
        #[arg(long)]
        folder: Option<String>,
        #[arg(long)]
        tags: Option<String>,
        #[arg(long)]
        favorite: Option<bool>,
    },
    /// Move an item to trash (tombstone, syncs the deletion)
    Delete { id_or_title: String },
    /// Restore a trashed item
    Restore { id_or_title: String },
    /// Permanently delete a trashed item locally
    Purge { id_or_title: String },
    /// Permanently empty the trash locally
    EmptyTrash,
    /// Generate a password or passphrase (does not need the vault)
    Generate {
        #[arg(long, default_value_t = 20)]
        length: usize,
        #[arg(long)]
        no_symbols: bool,
        #[arg(long)]
        no_digits: bool,
        /// Generate a passphrase instead
        #[arg(long)]
        passphrase: bool,
        #[arg(long, default_value_t = 5)]
        words: usize,
        #[arg(long, default_value = "-")]
        separator: String,
    },
    /// Show the current TOTP code for an item (or a raw secret/otpauth URL)
    Totp {
        id_title_or_secret: String,
        #[arg(long)]
        digits: Option<u32>,
        #[arg(long)]
        period: Option<u64>,
    },
    /// Import items from a file (CSV / JSON / KeePass XML / hush encrypted backup)
    Import {
        file: PathBuf,
        #[arg(long)]
        format: Option<String>,
    },
    /// Export items (csv | json | encrypted). Encrypted = passphrase-protected hush backup.
    Export {
        file: PathBuf,
        #[arg(long, default_value = "csv")]
        format: String,
    },
    /// Attach an encrypted file to an item
    Attach {
        id_or_title: String,
        file: PathBuf,
        #[arg(long)]
        mime: Option<String>,
    },
    /// Secure sharing: create/open a passphrase-encrypted item bundle
    Share {
        #[command(subcommand)]
        action: ShareAction,
    },
    /// Quick-unlock PIN management
    Pin {
        /// set | unlock | clear
        action: String,
        /// PIN value (prefer env HUSH_PIN to avoid shell history)
        #[arg(long)]
        value: Option<String>,
        /// Biometric-ready probe (falls back to PIN where the OS offers none)
        #[arg(long)]
        biometric: bool,
    },
    /// Synchronize with all configured providers (offline vault stays usable)
    Sync {
        /// Only sync providers whose name contains this text
        #[arg(long)]
        provider: Option<String>,
    },
    /// Manage sync providers (JSONBin, Supabase, WebDAV, Git, Dropbox, Drive, local, REST API)
    Provider {
        #[command(subcommand)]
        action: ProviderAction,
    },
    /// Change the master password
    ChangePassword,
    /// Print detected language / diagnostics
    Doctor,
    /// Print the resolved UI language (system / ar / en)
    Lang,
    /// Check GitHub for a newer release; --apply downloads and applies it
    /// (Windows: silent reinstall for installed layout, zip extract over the
    /// app root for the portable layout), then restarts the app.
    Update {
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum ShareAction {
    /// Create a share bundle for one item: share create <TITLE> --out bundle.hushshare
    Create {
        id_or_title: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Open a share bundle and import it as a new item
    Open { file: PathBuf },
}

#[derive(Subcommand, Debug)]
pub enum ProviderAction {
    /// Add a provider. Kinds: jsonbin|supabase|webdav|git|dropbox|gdrive|local|rest (generic REST API: endpoint + secret token; options auth_header=, auth_prefix=)
    Add {
        #[arg(long)]
        kind: String,
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "")]
        endpoint: String,
        #[arg(long, default_value = "")]
        vault_id: String,
        /// Environment variable holding the secret (recommended)
        #[arg(long, default_value = "")]
        secret_env: String,
        /// Inline secret (discouraged — visible in shell history/ps)
        #[arg(long, default_value = "")]
        secret: String,
        #[arg(long, default_value = "")]
        username: String,
        /// Extra option key=value (repeatable): bin_id=, table=, path=, file_id=, file_name=, remote=true, auth_header=, auth_prefix=
        #[arg(long = "option")]
        options: Vec<String>,
    },
    /// List providers
    List,
    /// Remove a provider by name or id
    Remove { name_or_id: String },
    /// Test connectivity (pull) of providers
    Test {
        #[arg(long)]
        provider: Option<String>,
    },
}
