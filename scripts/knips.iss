; Installationsprogramm für Windows (Inno Setup 6). Aufruf: iscc /DVersion=1.0.0 scripts\knips.iss
[Setup]
AppId={{6C8B0C0E-7B0B-4B0E-9A53-2F0E6E0B7A41}
AppName=Knips
AppVersion={#Version}
AppPublisher=SirCartaux
AppPublisherURL=https://github.com/SirCartaux/knips
DefaultDirName={autopf}\Knips
DefaultGroupName=Knips
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.18362
OutputDir=..\target\pakete
OutputBaseFilename=Knips-{#Version}-Setup
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\knips.exe
WizardStyle=modern
Compression=lzma2/ultra64
SolidCompression=yes
CloseApplications=force
[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
[Tasks]
Name: "desktop"; Description: "Symbol auf dem Desktop"; Flags: unchecked
[Files]
Source: "..\target\release\knips.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"
Source: "..\THIRD_PARTY.md"; DestDir: "{app}"
Source: "..\target\LIZENZEN.txt"; DestDir: "{app}"
Source: "..\assets\OFL.txt"; DestDir: "{app}"
[Icons]
Name: "{group}\Knips"; Filename: "{app}\knips.exe"
Name: "{autodesktop}\Knips"; Filename: "{app}\knips.exe"; Tasks: desktop
[Run]
Filename: "{app}\knips.exe"; Description: "Knips starten"; Flags: nowait postinstall skipifsilent
[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/im knips.exe /f"; Flags: runhidden; RunOnceId: "ende"
[UninstallDelete]
Type: files; Name: "{app}\*.log"
[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Knips"; Flags: uninsdeletevalue dontcreatekey
