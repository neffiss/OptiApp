# Needs Rust (https://rustup.rs). Runs the tests, then makes OptiApp.exe.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:PATH += ";$env:USERPROFILE\.cargo\bin"
# A short path, because the linker fails when paths get longer than 260 characters.
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path ([IO.Path]::GetTempPath()) 'optiapp-build' }

cargo test --locked
if ($LASTEXITCODE) { exit 1 }
cargo build --release --locked
if ($LASTEXITCODE) { exit 1 }
Copy-Item "$env:CARGO_TARGET_DIR\release\OptiApp.exe" OptiApp.exe
