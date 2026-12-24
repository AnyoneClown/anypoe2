# Builds target\setup\waystone-pricer-setup.exe, which players install. Needs Inno Setup 6:
# winget install JRSoftware.InnoSetup
$ErrorActionPreference = 'Stop'
& "$PSScriptRoot\..\build.ps1"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Set-Location "$PSScriptRoot\.."

$places = "$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles
$compiler = $places | ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (!$compiler) { throw 'Inno Setup 6 is missing: winget install JRSoftware.InnoSetup' }

$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([\d.]+)"').Groups[1].Value
& $compiler /Q "/DVersion=$version" tools\setup.iss
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Write-Output "Done: target\setup\waystone-pricer-setup.exe, version $version"
