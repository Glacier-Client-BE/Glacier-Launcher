# Build and/or launch Glacier Launcher (Tauri 2 + Svelte + Rust).
#
# Usage (run from the repo root, in PowerShell):
#   .\build-and-launch.ps1            # dev mode: hot-reload window (default)
#   .\build-and-launch.ps1 -Release   # build the release .exe and launch it
#   .\build-and-launch.ps1 -BuildOnly # build the release .exe, don't launch
param(
    [switch]$Release,
    [switch]$BuildOnly
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Set-Location $root

foreach ($tool in 'node', 'npm', 'cargo') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "'$tool' not found on PATH. Install Node.js and Rust (rustup) first."
    }
}

# Install frontend dependencies on first run (or if package-lock changed).
if (-not (Test-Path "$root\frontend\node_modules")) {
    Write-Host '==> Installing frontend dependencies' -ForegroundColor Cyan
    npm --prefix frontend install
    if ($LASTEXITCODE -ne 0) { throw 'npm install failed' }
}

if (-not $Release -and -not $BuildOnly) {
    Write-Host '==> Starting dev build (hot reload)' -ForegroundColor Cyan
    npm run dev
    exit $LASTEXITCODE
}

Write-Host '==> Building release bundle' -ForegroundColor Cyan
npm run build
if ($LASTEXITCODE -ne 0) { throw 'release build failed' }

$exe = Join-Path $root 'target\release\glacier-launcher.exe'
if (-not (Test-Path $exe)) { throw "Build finished but $exe was not found" }
Write-Host "==> Built: $exe" -ForegroundColor Green

if (-not $BuildOnly) {
    Write-Host '==> Launching' -ForegroundColor Cyan
    Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe)
}
