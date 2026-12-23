# Builds waystone-pricer.exe into this folder. Needs Rust; the msvc toolchain also needs the Visual
# Studio C++ Build Tools.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\tools\setup.ps1"

cargo build --release --locked
if ($LASTEXITCODE) { exit $LASTEXITCODE }
try {
    Copy-Item "$target\release\waystone-pricer.exe" $PSScriptRoot -Force
} catch {
    Write-Output "Built, but waystone-pricer.exe cannot be replaced. Close Waystone Pricer and run build.ps1 again."
    exit 1
}
Write-Output "Done: waystone-pricer.exe"
