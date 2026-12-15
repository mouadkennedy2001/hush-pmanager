# Build hush-pmanager on Windows.
# CLI (no GUI deps) always works:
#   cargo build --release
# GUI needs GTK4/libadwaita via MSYS2:
#   1) Install MSYS2 from https://www.msys2.org/
#   2) In an MSYS2 MinGW64 shell:
#        pacman -S mingw-w64-x86_64-gtk4 mingw-w64-x86_64-libadwaita mingw-w64-x86_64-pkg-config
#   3) Back in PowerShell:
param([switch]$Gui)
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")

if ($Gui) {
  $mingw = "C:\msys64\mingw64\bin"
  if (-not (Test-Path "$mingw\pkg-config.exe")) {
    throw "MSYS2 MinGW64 not found at $mingw — install it and: pacman -S mingw-w64-x86_64-gtk4 mingw-w64-x86_64-libadwaita mingw-w64-x86_64-pkg-config"
  }
  $env:PKG_CONFIG_PATH = "$mingw\lib\pkgconfig"
  $env:PATH = "$mingw;$env:PATH"
  cargo build --features gui --release
} else {
  cargo build --release
}
Write-Host "Built: target\release\hush-pmanager.exe"
