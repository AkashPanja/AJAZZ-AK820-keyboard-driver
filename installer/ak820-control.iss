; Inno Setup script for AK820 Control.
; Build:  "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\ak820-control.iss
; (run from the repository root after `cargo build --release` in app\)

#define AppName "AK820 Control"
#define AppVersion "0.1.1"
#define AppExe "AK820Control.exe"

[Setup]
AppId={{6F1C2A4E-8B7D-4C55-9E2B-3A820C0A7101}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=AK820 Control contributors
AppComments=Unofficial lighting and settings app for the AJAZZ AK820 MAX PLUS keyboard
DefaultDirName={localappdata}\Programs\AK820 Control
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Per-user install: no administrator rights needed.
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=AK820Control-{#AppVersion}-setup
SetupIconFile=..\app\crates\ak-app\ui\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
LicenseFile=..\LICENSE

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked
Name: "autostart"; Description: "Start with Windows (needed to restore lighting after a restart)"

[Files]
Source: "..\app\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: isreadme
Source: "..\LICENSE"; DestDir: "{app}"

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "AJAZZ.AK820Control"
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; Same value the app writes from Settings > Start with Windows.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "AK820Control"; ValueData: """{app}\{#AppExe}"" --autostart"; Tasks: autostart; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "AK820Control"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\AJAZZ.AK820Control"; Flags: uninsdeletekey dontcreatekey

[Run]
Filename: "{app}\{#AppExe}"; Description: "Start {#AppName} now"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Stop only the installed copy (not other copies of the exe elsewhere).
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -Command ""Get-Process AK820Control -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -like '{app}\*' }} | Stop-Process -Force"""; Flags: runhidden; RunOnceId: "StopApp"

[UninstallDelete]
; Settings live in %APPDATA%\AK820Control; they are kept on uninstall so a
; reinstall restores your profiles. Delete that folder by hand to remove them.
