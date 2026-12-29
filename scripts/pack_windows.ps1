# Packt target\release\knips.exe samt vendor\ffmpeg.exe als ZIP und Installationsprogramm nach target\pakete.
$ErrorActionPreference = 'Stop'; Set-Location (Join-Path $PSScriptRoot '..')
$v = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value; $o = 'target\pakete'; New-Item -ItemType Directory -Force $o | Out-Null
$t = "target\zip\Knips"; if (Test-Path target\zip) { Remove-Item -Recurse -Force target\zip }; New-Item -ItemType Directory -Force $t | Out-Null
Copy-Item target\release\knips.exe, vendor\ffmpeg.exe, THIRD_PARTY.md, assets\OFL.txt $t; Copy-Item LICENSE "$t\LICENSE.txt"; python -X utf8 scripts\lizenzen.py x86_64-pc-windows-msvc target\LIZENZEN.txt; if ($LASTEXITCODE) { throw "Lizenzen" }; Copy-Item target\LIZENZEN.txt $t; Compress-Archive -Force -Path $t -DestinationPath "$o\Knips-$v-windows-x64.zip"
$i = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $i) { choco install innosetup -y --no-progress | Out-Null; $i = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" }
& $i /Q "/DVersion=$v" scripts\knips.iss; if ($LASTEXITCODE) { throw "Inno Setup: $LASTEXITCODE" }; Get-ChildItem $o
