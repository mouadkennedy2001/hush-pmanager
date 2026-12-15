//! hush-pmanager binary.
//!
//! * Built WITHOUT `--features gui`: full CLI (works on Windows + Linux today).
//! * Built WITH `--features gui` (Linux libadwaita, or Windows via MSYS2):
//!   no arguments (or `gui`) launches the GNOME-style GTK4/libadwaita GUI;
//!   any CLI subcommand still runs the CLI.

mod cli;
mod handlers;
#[cfg(not(feature = "gui"))]
mod menu;
mod update;

#[cfg(feature = "gui")]
mod gui;

use clap::Parser;
use std::path::PathBuf;

/// If argv is just the program name plus an optional `--vault <path>`, there
/// is no subcommand — return `Some(vault)` so the caller opens the GUI
/// (--features gui) or the interactive menu instead of clap's help-and-exit
/// (which made a double-clicked .exe flash open and vanish instantly).
/// Any flag (`--help`, `--version`, …) or token returns `None` → clap.
fn no_command_vault(argv: &[String]) -> Option<Option<PathBuf>> {
    let mut vault: Option<PathBuf> = None;
    let mut i = 1;
    while i < argv.len() {
        if argv[i] == "--vault" {
            if i + 1 >= argv.len() {
                return None; // let clap report the missing value
            }
            vault = Some(PathBuf::from(&argv[i + 1]));
            i += 2;
        } else {
            let v = argv[i].strip_prefix("--vault=")?;
            vault = Some(PathBuf::from(v));
            i += 1;
        }
    }
    Some(vault)
}

// GUI-subsystem builds own no console: when launched from a terminal
// (CLI subcommands), attach to the parent console so stdio and hidden
// password prompts work. When double-clicked there is no parent console
// and this simply fails silently. Also switch the console output code
// page to UTF-8 so Arabic/star characters print correctly in legacy
// consoles (Rust stdio writes UTF-8 bytes).
#[cfg(all(windows, feature = "gui"))]
extern "system" {
    fn AttachConsole(process_id: u32) -> i32;
    fn SetConsoleOutputCP(code_page_id: u32) -> i32;
}

fn main() {
    #[cfg(all(windows, feature = "gui"))]
    unsafe {
        AttachConsole(u32::MAX);
        SetConsoleOutputCP(65001);
    }

    #[cfg(feature = "gui")]
    {
        let argv: Vec<String> = std::env::args().collect();
        if argv.len() <= 1
            || argv.get(1).map(|s| s.as_str()) == Some("gui")
            || no_command_vault(&argv).is_some()
        {
            // Optional --vault <path> before/after `gui` is honored by the GUI itself.
            let mut vault: Option<PathBuf> = None;
            let mut i = 1;
            while i < argv.len() {
                if argv[i] == "--vault" && i + 1 < argv.len() {
                    vault = Some(PathBuf::from(&argv[i + 1]));
                } else if let Some(v) = argv[i].strip_prefix("--vault=") {
                    vault = Some(PathBuf::from(v));
                }
                i += 1;
            }
            gui::run(vault);
            return;
        }
    }

    // Non-GUI build, launched with no subcommand (double-click / shortcut):
    // open the interactive menu and stay open instead of printing help+exit.
    #[cfg(not(feature = "gui"))]
    {
        let argv: Vec<String> = std::env::args().collect();
        if let Some(vault) = no_command_vault(&argv) {
            let vault_path = handlers::default_vault_path(vault);
            menu::run_menu(vault_path);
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
