#!/usr/bin/env bash
# Install the Linux GUI build for the current user (no root needed for the app files).
set -euo pipefail
cd "$(dirname "$0")/.."
BIN="${BIN:-target/release/hush-pmanager}"
[ -f "$BIN" ] || { echo "Run scripts/build-linux.sh first"; exit 1; }

install -Dm755 "$BIN" "$HOME/.local/bin/hush-pmanager"
install -Dm644 packaging/hush-pmanager.svg "$HOME/.local/share/icons/hicolor/scalable/apps/hush-pmanager.svg"
install -Dm644 packaging/hush-pmanager.desktop "$HOME/.local/share/applications/hush-pmanager.desktop"
install -Dm644 packaging/io.github.hush_pmanager.Hush.metainfo.xml \
  "$HOME/.local/share/metainfo/io.github.hush_pmanager.Hush.metainfo.xml"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$HOME/.local/share/applications" || true
echo "Installed. Launch 'Hush Password Manager' from your app grid, or run: hush-pmanager"
