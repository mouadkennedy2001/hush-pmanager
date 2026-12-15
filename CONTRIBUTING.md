# Contributing

Welcome! hush-pmanager is MIT-licensed and built in Rust as a Cargo workspace
of small, own libraries:

| Crate | Responsibility |
| --- | --- |
| `hush-crypto` | Argon2id KDF, XChaCha20-Poly1305, vault key + PIN wrapping |
| `hush-model` | Items, sync records, provider settings |
| `hush-i18n` | Arabic/English strings, system-language detection, RTL |
| `hush-util` | Generator, strength meter, TOTP, clipboard, import/export |
| `hush-vault` | Encrypted SQLite vault service, merge/LWW engine |
| `hush-sync` | JSONBin, Supabase, WebDAV, Git, Dropbox, Drive, local providers |
| `hush-pmanager` (app) | CLI (always) + GTK4/libadwaita GUI (`--features gui`) |

## Dev loop
```bash
cargo test                 # core crates (Windows + Linux)
cargo run -- --help        # CLI
# Linux GUI:
sudo apt install libgtk-4-dev libadwaita-1-dev
cargo run --features gui
cargo fmt --all
cargo clippy -p hush-crypto -p hush-model -p hush-i18n -p hush-util -p hush-vault -p hush-sync -- -D warnings
```

Guidelines: keep crypto changes minimal and reviewed; add tests for new
providers (in-memory/local round-trips); keep Arabic and English strings in
sync in `hush-i18n`; never log secrets; never store provider secrets in code.
