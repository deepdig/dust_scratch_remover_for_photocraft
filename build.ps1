$ErrorActionPreference = 'Stop'
$ProjectRoot = $PSScriptRoot

if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
    Write-Host 'Rust is not installed. Install rustup from https://rustup.rs and reopen PowerShell.' -ForegroundColor Yellow
    exit 1
}

rustup target add wasm32-unknown-unknown
Push-Location $ProjectRoot
try {
    cargo build --release --target wasm32-unknown-unknown
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    $Wasm = Join-Path $ProjectRoot 'target\wasm32-unknown-unknown\release\photocraft_dust_scratch.wasm'
    if (-not (Test-Path $Wasm)) { throw "Build did not produce $Wasm" }
    Copy-Item $Wasm (Join-Path $ProjectRoot 'Dust-Scratch-Remover.wasm') -Force
    Write-Host "Built: $(Join-Path $ProjectRoot 'Dust-Scratch-Remover.wasm')" -ForegroundColor Green
}
finally {
    Pop-Location
}
