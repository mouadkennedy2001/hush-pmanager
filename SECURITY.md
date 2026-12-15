# Security policy & design

## Reporting
Please report vulnerabilities privately via GitHub Security Advisories
(Repository → Security → Report a vulnerability) rather than public issues.
We aim to acknowledge within 72 hours.

## Design summary
- **Master password → Argon2id KEK** (19 MiB, t=2, p=1 interactive profile),
  wrapping a random 32-byte **vault key**. Changing the password only re-wraps
  the key; item ciphertexts never change.
- **XChaCha20-Poly1305 (AEAD)** for every item, with a random 24-byte nonce per
  encryption. The header contains a canary plaintext so wrong passwords are
  detected immediately, and any tampering (local DB or remote ciphertext)
  fails authentication.
- **Offline-first SQLite vault** (`~/.hush-pmanager/vault.db`). Only `meta`
  (non-secret KDF header + vault id) and per-item ciphertexts are stored.
- **Sync is ciphertext-only.** JSONBin / Supabase / WebDAV / Git / Dropbox /
  Google Drive providers transport opaque per-item records and merge them
  last-write-wins on `(version, updated_at)` with tombstones for deletions.
  A provider compromise leaks metadata (record count/timing) but not contents.
- **PIN quick-unlock** additionally wraps the vault key under a PIN-derived key.
  It is a convenience lock for an already-unlocked device profile, not a
  replacement for a strong master password. Biometric unlock is exposed
  behind the same interface where the OS provides it.
- Clipboard copies auto-clear after the configured delay (default 45 s) if the
  clipboard still holds our secret. The vault auto-locks after 5 minutes of
  inactivity by default (GUI watcher + service check).
- Secrets are advised to be supplied via environment variables
  (`HUSH_MASTER_PASSWORD`, provider `--secret-env`) or interactive prompts —
  never commit `settings.json` secrets to git.

## Threat model (v0.1)
In scope: passive provider/disk attackers, tampered sync data, wrong-password
unlock, clipboard residue. Out of scope: a fully compromised OS/user account,
shoulder-surfing a live unlocked session, side channels (see GitHub issues
for hardening roadmap: memory locking, Argon2id profile upgrades).
