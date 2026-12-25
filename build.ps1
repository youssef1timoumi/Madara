# Builds dist\madara.exe in Docker (the ytm-build image), so Windows needs no Rust.
#   .\build.ps1            the app
#   .\build.ps1 -Snapshot  also draws every view into .\snapshots
#   .\build.ps1 -Test      also runs clippy and the tests
param([switch]$Snapshot, [switch]$Test)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
New-Item -ItemType Directory -Force dist | Out-Null
function Invoke-Build([string]$Command) {
    docker run --rm -v "${PSScriptRoot}:/app" -v ytm-cargo:/usr/local/cargo/registry -v madara-target:/target `
        -e CARGO_TARGET_DIR=/target -e CARGO_BUILD_TARGET=x86_64-pc-windows-gnu -w /app ytm-build bash -c $Command
    if ($LASTEXITCODE) { throw 'The build failed.' }
}
if ($Test) {
    Invoke-Build 'cargo clippy --locked --all-targets --all-features -- -D warnings && sh test-exe.sh'
    & .\dist\tests.exe | Out-Host
    if ($LASTEXITCODE) { throw 'Tests failed.' }
}
Invoke-Build 'cargo build --locked --release && cp /target/x86_64-pc-windows-gnu/release/madara.exe dist/'
if ($Snapshot) {
    Invoke-Build 'cargo build --locked --features snapshot && cp /target/x86_64-pc-windows-gnu/debug/madara.exe dist/snapshot.exe'
    Start-Process -Wait .\dist\snapshot.exe -ArgumentList '--snapshot', 'snapshots'
}
Get-Item dist\madara.exe | Select-Object Name, Length
