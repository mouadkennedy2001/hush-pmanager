#!/usr/bin/env bash
# Build hush-pmanager (GUI + CLI) on Debian/Ubuntu/Fedora-style systems.
set -euo pipefail
cd "$(dirname "$0")/.."

if command -v apt-get >/dev/null 2>&1; then
  sudo apt-get update
  sudo apt-get install -y libgtk-4-dev libadwaita-1-dev libsqlite3-dev pkg-config rustc cargo
elif command -v dnf >/dev/null 2>&1; then
  sudo dnf install -y gtk4-devel libadwaita-devel sqlite-devel pkgconf rust cargo
fi

# Arabic + modern fonts (GNOME handles shaping and RTL natively)
if command -v apt-get >/dev/null 2>&1; then
  sudo apt-get install -y fonts-noto fonts-noto-core
fi

cargo build --features gui --release
echo "Built: target/release/hush-pmanager"
echo "Run:   ./target/release/hush-pmanager            # GUI"
echo "       ./target/release/hush-pmanager --help     # CLI"
