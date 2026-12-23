# Checks the format, the lints and the tests like CI does: everything, or only the crates you name,
# for example .\check.ps1 pricing app
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\tools\setup.ps1"

$crates = @($args | ForEach-Object { '-p', $_ })
cargo fmt --check
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cargo clippy --locked --quiet --all-targets @crates -- -D warnings
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cargo test --locked --quiet @crates
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Write-Output "Everything is fine."
