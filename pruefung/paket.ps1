# Installiert Knips still, startet es, prüft Fenster und Zweitstart, probiert das ZIP und entfernt alles wieder.
#   pruefung/paket.ps1 <Paketordner> <Ordner für Bilder>
param($Pakete, $Bilder); $ErrorActionPreference = 'Stop'; New-Item -ItemType Directory -Force $Bilder | Out-Null; Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Bild($n) { $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height; [System.Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save((Join-Path (Resolve-Path $Bilder) "$n.png")) }
function Probe($exe, $n) {
    & (Join-Path (Split-Path $exe) 'ffmpeg.exe') -hide_banner -version | Select-Object -First 1; $p = Start-Process $exe -PassThru
    foreach ($i in 1..60) { Start-Sleep -Milliseconds 250; $p.Refresh(); if ($p.HasExited) { throw "${n}: beendet mit $($p.ExitCode)" }; if ($p.MainWindowTitle -eq 'Knips') { break } }
    Start-Sleep 2; Bild $n; if ($p.MainWindowTitle -ne 'Knips') { throw "${n}: kein Fenster" }
    $z = Start-Process $exe '--bereich' -PassThru; if (-not $z.WaitForExit(10000)) { $z.Kill(); throw "${n}: zweiter Start endet nicht" }; Start-Sleep 2; Bild "$n-bereich"; $p.Kill(); $p.WaitForExit(); "${n}: in Ordnung"
}
$setup = (Get-ChildItem $Pakete -Filter '*-Setup.exe').FullName; $q = Start-Process $setup '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER' -PassThru; if (-not $q.WaitForExit(120000) -or $q.ExitCode) { throw "Installation: $($q.ExitCode)" }
Get-Process knips -ErrorAction SilentlyContinue | Stop-Process -Force
$d = @("$env:LOCALAPPDATA\Programs\Knips", "$env:ProgramFiles\Knips") | Where-Object { Test-Path "$_\knips.exe" } | Select-Object -First 1; if (-not $d) { throw 'nach der Installation fehlt knips.exe' }; Probe "$d\knips.exe" 'installiert'
$u = Start-Process "$d\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES' -PassThru; $u.WaitForExit(60000) | Out-Null; Start-Sleep 3; if (Test-Path "$d\knips.exe") { throw 'nach dem Entfernen ist knips.exe noch da' }; 'Entfernen: in Ordnung'
Expand-Archive (Get-ChildItem $Pakete -Filter '*-windows-x64.zip').FullName ausgepackt; Probe (Resolve-Path ausgepackt\Knips\knips.exe).Path 'zip'
