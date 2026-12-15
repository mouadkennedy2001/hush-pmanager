; hush-pmanager — Inno Setup installer script (Windows, per-user)
; Build:  powershell -File scripts\build-installer.ps1
; Output: dist\HushPasswordManager-Setup.exe
;
; Design notes:
; * PrivilegesRequired=lowest -> installs to %LOCALAPPDATA%\Programs (no admin)
; * The vault itself lives in %USERPROFILE%\.hush-pmanager and is NEVER
;   deleted by the uninstaller, so your credentials survive reinstalls.

#define MyAppName "Hush Password Manager"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "hush-pmanager contributors"
#define MyAppExeName "hush-pmanager.exe"
#define MyAppURL "https://github.com/mouadkennedy2001/hush-pmanager"

[Setup]
AppId={{1B804B7F-C399-4AD9-BAC7-50FCC0DAD990}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases/latest
DefaultDirName={autopf}\HushPasswordManager
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\..\dist
OutputBaseFilename=HushPasswordManager-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\hush-pmanager.ico
LicenseFile=..\..\LICENSE
UninstallDisplayName={#MyAppName}
UninstallDisplayIcon={app}\hush-pmanager.ico
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.10240
CloseApplications=force
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "arabic"; MessagesFile: "compiler:Languages\Arabic.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\hush-pmanager.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\hush-pmanager.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\hush-pmanager.ico"; Comment: "Hush — encrypted password manager (offline-first, CLI)"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\hush-pmanager.ico"; Comment: "Hush — encrypted password manager (offline-first, CLI)"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent
