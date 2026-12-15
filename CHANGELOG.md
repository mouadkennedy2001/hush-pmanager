# Changelog

## [0.1.0] — 2026-12-15
### Added
- Offline-first encrypted vault (SQLite, Argon2id + XChaCha20-Poly1305) with
  per-item ciphertexts, tombstone deletes and last-write-wins merge.
- Items: logins, secure notes, cards, identities, TOTP entries, encrypted
  attachments, folders, tags, favorites, trash/restore/purge.
- Password generator + passphrase generator + strength meter; TOTP (RFC 6238)
  with `otpauth://` parsing; clipboard auto-clear worker.
- Import/export: CSV, generic/Bitwarden-shaped JSON, KeePass XML,
  passphrase-encrypted `.hush` backups, passphrase-protected share bundles.
- Sync providers: JSONBin.io, Supabase (PostgREST + `supabase/schema.sql`),
  WebDAV/Nextcloud, Git repo, Dropbox, Google Drive, local folder.
- Quick-unlock PIN wrap (biometric-ready interface), auto-lock, master
  password change.
- Full CLI on Windows + Linux; GNOME-style GTK4/libadwaita GUI
  (`--features gui`) with Adwaita styling, sidebar, search, editor and
  EN/AR (RTL) UI following the system language by default.
- MIT license, CI (core tests on Windows/Linux + Linux GUI build), packaging
  (desktop entry, icon, AppStream metainfo, build/install scripts).
