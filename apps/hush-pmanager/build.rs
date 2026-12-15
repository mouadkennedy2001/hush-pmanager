fn main() {
    // Windows GUI builds must behave as GUI-subsystem apps: double-clicking
    // opens the GTK window directly, with no console window behind it.
    // CLI subcommands still work when launched from an existing terminal
    // (stdio handles are inherited). No-op for CLI builds and on Linux.
    let gui = std::env::var_os("CARGO_FEATURE_GUI").is_some();
    let windows = std::env::var_os("CARGO_CFG_WINDOWS").is_some();
    if gui && windows {
        println!("cargo:rustc-link-arg=-mwindows");
    }
}
