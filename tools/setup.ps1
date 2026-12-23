# build.ps1 and check.ps1 begin with this: the folder of the project, the path to Rust, and our own dlltool.
Set-Location "$PSScriptRoot\.."
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PWD\target" }

# Rust for windows-gnu has no working dlltool, so it is built first (see tools/dlltool).
cargo build --release --locked --quiet --manifest-path tools\dlltool\Cargo.toml --target-dir "$target\dlltool"
if ($LASTEXITCODE) { throw "dlltool could not be built, see above" } # `exit` would end only this file
$env:PATH = "$target\dlltool\release;$env:PATH"
