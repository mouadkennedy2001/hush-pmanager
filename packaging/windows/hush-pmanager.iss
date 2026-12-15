; hush-pmanager — Inno Setup installer script (Windows, per-user, GUI build)
; Build:  powershell -File scripts\build-gui-windows.ps1   (cargo build + staging)
;         powershell -File scripts\build-installer.ps1     (compile this script)
; Output: dist\HushPasswordManager-Setup.exe
;
; Layout installed:
;   {app}\bin\hush-pmanager.exe        GUI binary (double-click opens the GUI)
;   {app}\bin\*.dll                    GTK/libadwaita runtime closure
;   {app}\lib\...                      gdk-pixbuf loaders, GTK input modules
;   {app}\share\...                    Adwaita icons + GSettings schemas
;   {app}\hush-pmanager.ico            uninstall icon
;
; Design notes:
; * PrivilegesRequired=lowest -> installs to %LOCALAPPDATA%\Programs (no admin)
; * The vault itself lives in %USERPROFILE%\.hush-pmanager and is NEVER
;   deleted by the uninstaller, so your credentials survive reinstalls.

#define MyAppName "Hush Password Manager"
#define MyAppVersion "0.3.0"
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
Source: "..\..\dist\gui-app\bin\*"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "..\..\dist\gui-app\lib\*"; DestDir: "{app}\lib"; Flags: ignoreversion recursesubdirs
Source: "..\..\dist\gui-app\share\*"; DestDir: "{app}\share"; Flags: ignoreversion recursesubdirs
Source: "..\hush-pmanager.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\bin\{#MyAppExeName}"; IconFilename: "{app}\hush-pmanager.ico"; Comment: "Hush — encrypted password manager (GUI + CLI)"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\bin\{#MyAppExeName}"; IconFilename: "{app}\hush-pmanager.ico"; Comment: "Hush — encrypted password manager (GUI + CLI)"; Tasks: desktopicon

[Run]
Filename: "{app}\bin\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent
