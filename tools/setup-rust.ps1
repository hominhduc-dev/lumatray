$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
$env:CARGO_HOME = Join-Path $projectRoot '.tools\cargo'
$env:RUSTUP_HOME = Join-Path $projectRoot '.tools\rustup'
$rustup = Join-Path $env:CARGO_HOME 'bin\rustup.exe'
if (-not (Test-Path -LiteralPath $rustup)) {
    $installer = Join-Path $PSScriptRoot 'rustup-init.exe'
    Invoke-WebRequest 'https://win.rustup.rs/x86_64' -OutFile $installer
    & $installer -y --profile minimal --default-toolchain stable --no-modify-path
    if ($LASTEXITCODE -ne 0) { throw 'Cài Rust thất bại.' }
}
& $rustup component add rustfmt clippy
if ($LASTEXITCODE -ne 0) { throw 'Cài Rust components thất bại.' }
Write-Host 'Rust đã sẵn sàng. Chạy npm ci, rồi npm run desktop.'
