# Build the Windows GUI app (GTK4 + libadwaita via MSYS2), stage a runnable
# tree under dist\gui-app (bin\*.dll closure + lib\ + share\), and pack the
# portable zip dist\hush-pmanager-portable.zip.
#
# Prerequisites (one-time):
#   * MSYS2 installed (default C:\msys64), then in a UCRT64 shell:
#       pacman -S mingw-w64-ucrt-x86_64-gtk4 mingw-w64-ucrt-x86_64-libadwaita `
#                 mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-pkgconf
#   * rustup with the GNU target:  rustup target add x86_64-pc-windows-gnu
#   * python + pefile (the DLL bundler):  pip install pefile
#
# Usage:  powershell -File scripts\build-gui-windows.ps1 [-SkipBuild]
param(
  [switch]$SkipBuild,
  [string]$MsysRoot = "C:\msys64\ucrt64"
)
$ErrorActionPreference = "Stop"
$root = Join-Path $PSScriptRoot ".."
Set-Location $root

if (-not (Test-Path "$MsysRoot\bin\pkg-config.exe")) {
  throw "MSYS2 UCRT64 runtime not found under $MsysRoot. Install with pacman (see header)."
}

# pkg-config + gcc (linker for the gnu target) come from MSYS2.
$env:PATH = "$MsysRoot\bin;$env:PATH"
# Host is the MSVC target while we build for gnu: allow pkg-config to run.
$env:PKG_CONFIG_ALLOW_CROSS = "1"
if (-not $env:PKG_CONFIG_PATH) { $env:PKG_CONFIG_PATH = "$MsysRoot\lib\pkgconfig" }
if (-not $env:RUSTFLAGS) { $env:RUSTFLAGS = "-C target-feature=+crt-static" }

$exe = "target\x86_64-pc-windows-gnu\release\hush-pmanager.exe"
if (-not $SkipBuild) {
  Write-Host "Building GUI release (cargo, gnu target, features: gui)..."
  cargo build --release --features gui --target x86_64-pc-windows-gnu -p hush-pmanager
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}
if (-not (Test-Path $exe)) { throw "Built exe not found: $exe" }

# --- Stage the runnable tree ---------------------------------------------
$stage = "dist\gui-app"
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory "$stage\bin" -Force | Out-Null
Copy-Item $exe "$stage\bin\hush-pmanager.exe" -Force

python -c "import pefile" 2>$null
if ($LASTEXITCODE -ne 0) { python -m pip install --quiet pefile }
python scripts\bundle-dlls.py $exe "$MsysRoot\bin" "$stage\bin"
if ($LASTEXITCODE -ne 0) { throw "DLL bundling failed (pip install pefile)" }

function Copy-Tree($src, $dst) {
  if (Test-Path $src) {
    New-Item -ItemType Directory $dst -Force | Out-Null
    Copy-Item "$src\*" $dst -Recurse -Force
    Write-Host "  copied $src -> $dst"
  } else {
    Write-Warning "optional dir missing, skipped: $src"
  }
}

# Dynamic GTK modules are loaded by name at runtime (not in the import table).
Copy-Tree "$MsysRoot\lib\gdk-pixbuf-2.0\2.10.0\loaders" "$stage\lib\gdk-pixbuf-2.0\2.10.0\loaders"
Copy-Tree "$MsysRoot\lib\gtk-4.0\4.0.0\immodules" "$stage\lib\gtk-4.0\4.0.0\immodules"
Copy-Tree "$MsysRoot\lib\gio\modules" "$stage\lib\gio\modules"
# Symbolic icons + GSettings schemas (Adwaita) + hicolor fallback theme.
Copy-Tree "$MsysRoot\share\icons\Adwaita" "$stage\share\icons\Adwaita"
Copy-Tree "$MsysRoot\share\icons\hicolor" "$stage\share\icons\hicolor"
Copy-Tree "$MsysRoot\share\glib-2.0\schemas" "$stage\share\glib-2.0\schemas"

# Report (do not fail) icon names referenced in gui.rs that are absent from
# the staged themes: fallback chains may legitimately include names from
# other Adwaita versions; resolution happens at runtime via has_icon.
$iconNames = Select-String -Path "apps\hush-pmanager\src\gui.rs" -Pattern '"([a-z0-9-]+-symbolic)"' -AllMatches | ForEach-Object { $_.Matches } | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique
$missingIcons = @()
foreach ($n in $iconNames) {
  $found = Get-ChildItem "$stage\share\icons" -Recurse -Filter "$n.*" -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $found) { $missingIcons += $n }
}
if ($missingIcons.Count) {
  Write-Warning "icon names not in staged themes (runtime fallbacks cover these): $($missingIcons -join ', ')"
} else {
  Write-Host "all referenced icon names present in staged themes"
}

$compileSchemas = "$MsysRoot\bin\glib-compile-schemas.exe"
$schemaDir = "$stage\share\glib-2.0\schemas"
if ((Test-Path $compileSchemas) -and (Test-Path $schemaDir)) {
  & $compileSchemas $schemaDir
  Write-Host "compiled GSettings schemas in $schemaDir"
}

Copy-Item "packaging\windows\PORTABLE-README.txt" "$stage\PORTABLE-README.txt" -Force

# --- Portable zip ----------------------------------------------------------
$zip = "dist\hush-pmanager-portable.zip"
Compress-Archive -Path "$stage\*" -DestinationPath $zip -Force
$zipSize = [math]::Round((Get-Item $zip).Length / 1MB, 2)
Write-Host "Portable zip: $zip ($zipSize MB) - run bin\hush-pmanager.exe from it."
Write-Host "Next: powershell -File scripts\build-installer.ps1"
