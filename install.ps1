# Builds dab, installs it and adds it to the Start menu.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
cargo install --path . --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME ".cargo" }
$link = Join-Path ([Environment]::GetFolderPath("Programs")) "dab.lnk"
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
$shortcut.TargetPath = Join-Path $cargo "bin\dab.exe"
$shortcut.Arguments = "gui"
$shortcut.Save()
