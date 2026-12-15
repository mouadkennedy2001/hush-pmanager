//! hush-pmanager binary.
//!
//! * Built WITHOUT `--features gui`: full CLI (works on Windows + Linux today).
//! * Built WITH `--features gui` (Linux libadwaita, or Windows via MSYS2):
//!   no arguments (or `gui`) launches the GNOME-style GTK4/libadwaita GUI;
//!   any CLI subcommand still runs the CLI.

mod cli;
mod handlers;

#[cfg(feature = "gui")]
mod gui;

use clap::Parser;
#[cfg(feature = "gui")]
use std::path::PathBuf;

fn main() {
    #[cfg(feature = "gui")]
    {
        let argv: Vec<String> = std::env::args().collect();
        if argv.len() <= 1 || argv.get(1).map(|s| s.as_str()) == Some("gui") {
            // Optional --vault <path> before/after `gui` is honored by the GUI itself.
            let mut vault: Option<PathBuf> = None;
            let mut i = 1;
            while i < argv.len() {
                if argv[i] == "--vault" && i + 1 < argv.len() {
                    vault = Some(PathBuf::from(&argv[i + 1]));
                }
                i += 1;
            }
            gui::run(vault);
            return;
        }
    }

    let args = cli::Args::parse();
    let vault_path = handlers::default_vault_path(args.vault.clone());
    if let Err(e) = handlers::run(args.command, vault_path) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
