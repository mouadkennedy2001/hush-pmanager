# Build dist\HushPasswordManager-Setup.exe with Inno Setup (ISCC).
# Not installed? Inno Setup 6 per-user: download innosetup-6.7.3.exe from
# https://github.com/jrsoftware/issrc/releases and run it with /CURRENTUSER.
param([switch]$CompilerOutput)
$ErrorActionPreference = "Stop"
$root = Join-Path $PSScriptRoot ".."
Set-Location $root

$exe = "target\release\hush-pmanager.exe"
if (-not (Test-Path $exe)) {
  Write-Host "Building release CLI (cargo build --release)..."
  cargo build --release -p hush-pmanager
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}

$ico = "packaging\hush-pmanager.ico"
if (-not (Test-Path $ico)) {
  python -m pip install --quiet resvg-py Pillow
  python scripts\make-icon.py
  if ($LASTEXITCODE -ne 0) { throw "icon generation failed (pip install resvg-py Pillow)" }
}

$iscc = $env:INNO_SETUP_ISCC
if (-not $iscc -or -not (Test-Path $iscc)) {
  foreach ($candidate in @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe"
  )) {
    if (Test-Path $candidate) { $iscc = $candidate; break }
  }
}
if (-not $iscc -or -not (Test-Path $iscc)) {
  throw "ISCC.exe not found. Install Inno Setup 6 (per-user with /CURRENTUSER works) or set INNO_SETUP_ISCC."
}

Write-Host "Compiling installer with $iscc ..."
& $iscc "packaging\windows\hush-pmanager.iss"
if ($LASTEXITCODE -ne 0) { throw "Inno Setup compile failed ($LASTEXITCODE)" }

$out = "dist\HushPasswordManager-Setup.exe"
if (Test-Path $out) {
  $size = [math]::Round((Get-Item $out).Length / 1MB, 2)
  Write-Host "Built: $out ($size MB)"
} else {
  throw "Expected output not found: $out"
}
