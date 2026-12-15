# 🔐 Hush — hush-pmanager

**مدير كلمات مرور مفتوح المصدر بـ Rust — يعمل أوفلاين بالكامل، ومزامنة مشفّرة اختيارية مع JSONBin.io و Supabase و WebDAV/Nextcloud و Git و Dropbox و Google Drive. واجهة GNOME (GTK4/libadwaita) + CLI كامل، عربي RTL وإنجليزي.**

An offline-first, encrypted, open-source password manager in Rust. Optional end-to-end encrypted sync (providers only ever see ciphertext), GNOME-style GTK4/libadwaita GUI plus a full CLI on Linux + Windows, full Arabic (RTL) / English UI.

[![CI](https://github.com/mouadkennedy2001/hush-pmanager/actions/workflows/ci.yml/badge.svg)](https://github.com/mouadkennedy2001/hush-pmanager/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

---

## ✨ Features / الميزات

- **الأمان أولاً / Security-first:** Argon2id (master password → KEK) يلتفّ حول مفتاح خزنة عشوائي، وكل عنصر مشفّر بـ XChaCha20-Poly1305. انظر [SECURITY.md](SECURITY.md).
- **أوفلاين دائماً / Offline-first:** خزنة SQLite محلية (`~/.hush-pmanager/vault.db`) — كل شيء يعمل بدون إنترنت؛ المزامنة إضافة لا شرط.
- **عناصر كاملة:** تسجيل دخول، ملاحظات آمنة، بطاقات، هويات، رموز TOTP، مرفقات مشفّرة، مجلدات، وسوم، مفضلة، سلة مهملات.
- **مولّدات:** كلمات مرور قوية + عبارات مرور (passphrase) + مقياس قوة، وTOTP وفق RFC 6238 مع دعم `otpauth://`.
- **استيراد/تصدير:** CSV، JSON (عام/بشكل Bitwarden)، KeePass XML، نسخ احتياطية مشفّرة بكلمة مرور، وحزم مشاركة آمنة مشفّرة (`share create/open`).
- **فتح سريع:** PIN يلتفّ حول مفتاح الخزنة (وواجهة جاهزة للبصمة حيث يوفرها النظام)، قفل تلقائي، ومسح تلقائي للحافظة.
- **لغتان كاملتان:** العربية (RTL كامل) والإنجليزية — الافتراضي لغة النظام، مع خطوط `Noto Sans Arabic, Noto Sans, Inter, Cantarell, Segoe UI` (Pango يشكّل العربية أصلاً).

## 🧱 Architecture / المعمارية

Cargo workspace من مكتبات خاصة بنا:

```
hush-pmanager/
├── crates/
│   ├── hush-crypto/   Argon2id + XChaCha20-Poly1305, vault key & PIN wrapping
│   ├── hush-model/    items, sync records, provider settings
│   ├── hush-i18n/     AR/EN translations, system-language detection, RTL
│   ├── hush-util/     generator, strength, TOTP, clipboard, import/export
│   ├── hush-vault/    encrypted SQLite vault service + LWW merge engine
│   └── hush-sync/     JSONBin · Supabase · WebDAV · Git · Dropbox · Drive · Local · REST API
├── apps/hush-pmanager/  CLI always + GTK4/libadwaita GUI (--features gui)
├── supabase/schema.sql
├── packaging/           .desktop, icon, AppStream metainfo
└── scripts/             build-linux.sh · build-windows.ps1 · install-linux.sh
```

Sync model: كل عنصر سجلٌّ مشفّر مستقل؛ المزامنة = سحب → دمج (آخر كاتب يفوز بـ `(version, updated_at)` مع tombstones للحذف) → دفع. المزوّد لا يرى أي نصّ صريح أبداً.

## 🚀 Quick start (CLI — Windows & Linux)

```bash
cargo build --release
./target/release/hush-pmanager init                 # create vault (prompts)
./target/release/hush-pmanager add GitHub --username you@mail.com --generate --url https://github.com --folder Work
./target/release/hush-pmanager list
./target/release/hush-pmanager show GitHub --copy-password   # auto-clears clipboard
./target/release/hush-pmanager totp GitHub
./target/release/hush-pmanager generate --length 24
./target/release/hush-pmanager generate --passphrase --words 5
./target/release/hush-pmanager doctor
```

Use `--vault <path>` everywhere to point at another database. For automation/tests you may set `HUSH_MASTER_PASSWORD` (never do this in production shells you share).

## 🖥️ GUI (GNOME-style)

Linux (GNOME/KDE/... — أي بيئة بـ GTK4):

```bash
sudo apt install libgtk-4-dev libadwaita-1-dev   # Debian/Ubuntu
# Fedora: sudo dnf install gtk4-devel libadwaita-devel
./scripts/build-linux.sh
./target/release/hush-pmanager        # no args → GUI
./scripts/install-linux.sh            # optional: app-grid entry + icon
```

Windows: الـ CLI يعمل مباشرة. للواجهة الرسومية ثبّت MSYS2 ثم:

```powershell
# داخل MSYS2 MinGW64:  pacman -S mingw-w64-x86_64-gtk4 mingw-w64-x86_64-libadwaita mingw-w64-x86_64-pkg-config
.\scripts\build-windows.ps1 -Gui
```

The GUI: unlock/create screen (password + optional PIN, Enter to submit, show/hide peek icons, live strength meter), Adwaita sidebar (All/Favorites/Trash/folders — every action button has a symbolic icon), live search, item list, full editor (kind/title/username/password+generate+copy/URL/TOTP/folder/tags/favorite/notes/attachments; trashed items offer Restore / Delete Permanently), Sync button (runs in the background — the UI never freezes), auto-update banner + manual check button, auto-lock watcher, and an EN/عربي toggle that flips RTL instantly.

## 🔄 Sync setup / إعداد المزامنة

Add providers with `provider add` (secrets via `--secret-env VAR` — **recommended** — so nothing secret lands in `hush-pmanager-settings.json`), then run `sync`:

```bash
# JSONBin.io — create a bin at jsonbin.io, keep your X-Master-Key in the env:
export JSONBIN_KEY=...            # PowerShell: $env:JSONBIN_KEY="..."
hush-pmanager provider add --kind jsonbin --name home --secret-env JSONBIN_KEY --option bin_id=YOUR_BIN_ID

# Supabase — run supabase/schema.sql in the SQL editor, then:
export SUPABASE_KEY=...           # anon (or service) key
hush-pmanager provider add --kind supabase --name cloud --endpoint https://YOURPROJECT.supabase.co --secret-env SUPABASE_KEY --option table=hush_vault_records

# WebDAV / Nextcloud — endpoint = base URL (file hush-<vault>.json is used):
export WEBDAV_PASS=...
hush-pmanager provider add --kind webdav --name nextcloud --endpoint https://cloud.example.com/remote.php/dav/files/me/hush --username me --secret-env WEBDAV_PASS

# Git — a (cloned) repo you control; the encrypted snapshot is committed:
hush-pmanager provider add --kind git --name gitremote --option path=/path/to/clone --option remote=true

# Dropbox / Google Drive — OAuth bearer token in env:
hush-pmanager provider add --kind dropbox --name dropbox --secret-env DROPBOX_TOKEN
hush-pmanager provider add --kind gdrive  --name drive   --secret-env GDRIVE_TOKEN

# Local folder (offline file sync / backup):
hush-pmanager provider add --kind local --name folder --option path=/path/to/folder

# Generic REST API — any tiny HTTP server you control (Cloudflare Worker, VPS script, home server…):
#   GET  {endpoint} -> 200 encrypted snapshot JSON, or 404 = empty vault
#   PUT  {endpoint} <- encrypted snapshot JSON body
# {vault_id} in the endpoint is replaced per vault; auth header/prefix are configurable:
export HUSH_REST_TOKEN=...
hush-pmanager provider add --kind rest --name myserver --endpoint "https://sync.example.com/vaults/{vault_id}" --secret-env HUSH_REST_TOKEN
# optional: --option auth_header=X-Api-Key --option auth_prefix= (defaults: Authorization + "Bearer ")

hush-pmanager provider list
hush-pmanager provider test
hush-pmanager sync        # pull → merge → push, works provider by provider
```

⚠️ Important: all devices must use **the same vault** (same master password and vault file lineage) — sync providers carry ciphertexts made by your vault key; they cannot (and must not) decrypt for you. Copy the vault DB itself to a new device first, or export/import.

## ⬆️ Auto-update / التحديث التلقائي

The GUI quietly checks GitHub Releases at startup. If a newer version exists, an in-app banner offers **Update now** — the matching installer (installed layout) or portable zip (portable layout) is downloaded and applied, then the app restarts itself. Use the header update button anytime for a manual check, or disable the startup check with `"update_check": false` in `hush-pmanager-settings.json`. From the CLI: `hush-pmanager update` (check) / `hush-pmanager update --apply` (download + apply + restart, Windows).

## 🔐 Security notes

- Wrong password → immediate rejection (canary check). Tampered DB or remote record → AEAD failure.
- PIN quick-unlock is a convenience wrap for a trusted device profile — your master password remains the real secret.
- Encrypted backups/shares use a separate passphrase with Argon2id (`HUSHBACKUP1` / `HUSHSHARE1` files).
- Full threat model: [SECURITY.md](SECURITY.md). Please report issues privately (GitHub Security Advisories).

## 🧪 Development

```bash
cargo test        # 27+ unit tests: crypto, vault CRUD/merge, TOTP RFC vectors, import/export, sync round-trips
cargo fmt --all
cargo clippy -p hush-crypto -p hush-model -p hush-i18n -p hush-util -p hush-vault -p hush-sync -- -D warnings
cargo build --features gui   # Linux/MSYS2 only (needs system GTK4+libadwaita)
```

CI builds the core on Windows + Linux and the GUI on Linux for every push.

## 📦 Repository / downloads

**https://github.com/mouadkennedy2001/hush-pmanager** (public, MIT, pinned on the author's profile)

- Latest release (Windows `HushPasswordManager-Setup.exe` installer + portable `hush-pmanager-portable.zip` + source archives): https://github.com/mouadkennedy2001/hush-pmanager/releases/latest
- v0.3.0 fixes the missing GUI icons (every button now has a proper Adwaita icon — lock, star, new, save, delete, copy, generate, sync, update…) and adds: a generic configurable **REST API sync provider**, **in-app auto-update**, trash Restore/Purge actions in the GUI, non-blocking sync (UI stays responsive), and a deep audit pass (CLI restore/purge by title, provider de-duplication, UTF-8 console output, Enter-to-unlock, live password strength).
- v0.2.0 is the full-GUI release: the Windows build is now a GTK4 + libadwaita desktop app (Adwaita symbolic icons, full Arabic/English RTL). It is a GUI-subsystem executable — double-clicking opens the window directly, with no console window behind it. CLI subcommands (`init`, `add`, `list`, `sync`, …) still work when launched from a terminal.
- Windows portable (`hush-pmanager-portable.zip`): unzip anywhere, then double-click `bin\hush-pmanager.exe`. Keep the bundled `bin\*.dll`, `lib\` and `share\` folders next to it (GTK runtime + Adwaita icons load from there) — the exe alone is not portable. No install needed; works on Windows 10/11 (64-bit).
- Windows installer (`HushPasswordManager-Setup.exe`): per-user install to `%LOCALAPPDATA%\Programs\HushPasswordManager` — no admin rights, Start-menu/desktop shortcuts, clean uninstall from Settings, and your vault in `%USERPROFILE%\.hush-pmanager` is preserved on uninstall. Rebuild it anytime with Inno Setup 6: `powershell -File scripts\build-gui-windows.ps1` then `powershell -File scripts\build-installer.ps1` (icon generated from `packaging\hush-pmanager.svg` via `scripts\make-icon.py`).
- The previous v0.1.0 (CLI + interactive console menu, single static exe) remains available at https://github.com/mouadkennedy2001/hush-pmanager/releases/tag/v0.1.0
- Clone: `git clone https://github.com/mouadkennedy2001/hush-pmanager.git`

## 📄 License

MIT — see [LICENSE](LICENSE). Contributions welcome: [CONTRIBUTING.md](CONTRIBUTING.md).
