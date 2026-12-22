# Builds waystone-pricer.exe into this folder. Needs Rust; the msvc toolchain also needs the Visual
# Studio C++ Build Tools.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\target" }

# Rust for windows-gnu has no working dlltool, so our own one is built first (see tools/dlltool).
cargo build --release --locked --manifest-path tools\dlltool\Cargo.toml --target-dir "$target\dlltool"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$env:PATH = "$target\dlltool\release;$env:PATH"

cargo build --release --locked
if ($LASTEXITCODE) { exit $LASTEXITCODE }
try {
    Copy-Item "$target\release\waystone-pricer.exe" $PSScriptRoot -Force
} catch {
    Write-Output "Built, but waystone-pricer.exe cannot be replaced. Close Waystone Pricer and run build.ps1 again."
    exit 1
}
Write-Output "Done: waystone-pricer.exe"
