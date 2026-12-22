# Збирає waystone-pricer.exe у цю теку. Потрібен лише Rust (x86_64-pc-windows-gnu або -msvc).
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\target" }

# Rust для windows-gnu не має робочого dlltool, тому спершу збираємо власний (див. tools/dlltool).
cargo build --release --manifest-path tools\dlltool\Cargo.toml --target-dir "$target\dlltool"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$env:PATH = "$target\dlltool\release;$env:PATH"

cargo build --release
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Copy-Item "$target\release\waystone-pricer.exe" $PSScriptRoot -Force
Write-Output "Готово: waystone-pricer.exe"
