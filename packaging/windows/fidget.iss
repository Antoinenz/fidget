; Fidget installer for Windows (Inno Setup 6).
; Installs for the current user only, so neither installing nor the built-in
; updater (which runs this silently) needs an administrator prompt.
; Build: iscc /DAppVersion=0.1.0 packaging\windows\fidget.iss

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define Root "..\.."

[Setup]
AppId={{6F1D2C8A-3B7E-4E52-9C41-7A0D5E9B2F63}
AppName=Fidget
AppVersion={#AppVersion}
AppVerName=Fidget {#AppVersion}
AppPublisher=Antoine Rossi
AppPublisherURL=https://github.com/Antoinenz/fidget
AppUpdatesURL=https://github.com/Antoinenz/fidget/releases
DefaultDirName={localappdata}\Programs\Fidget
DisableDirPage=auto
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#Root}\dist
OutputBaseFilename=fidget-setup-windows-x86_64
SetupIconFile={#Root}\assets\icon.ico
UninstallDisplayIcon={app}\fidget.exe
UninstallDisplayName=Fidget
LicenseFile={#Root}\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Files]
Source: "{#Root}\target\release\fidget.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Fidget"; Filename: "{app}\fidget.exe"

[Registry]
; Start at login is a Run value the app writes itself; remove it on uninstall.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Fidget"; Flags: uninsdeletevalue dontcreatekey

[UninstallRun]
Filename: "{app}\fidget.exe"; Parameters: "quit"; Flags: runhidden; RunOnceId: "QuitFidget"

[Run]
; Also runs after a silent install, which is how the updater restarts the app.
Filename: "{app}\fidget.exe"; Description: "{cm:LaunchProgram,Fidget}"; Flags: nowait postinstall
