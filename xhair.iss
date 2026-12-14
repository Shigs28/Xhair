; Windows installer for Xhair (Inno Setup 6).
; Build: cargo build --release, then  ISCC.exe /DAppVersion=0.1.0 /DExeDir=target\release xhair.iss
; Installs per user (no admin prompt), adds a Start Menu shortcut and an entry in
; Settings > Installed apps with an uninstaller.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef ExeDir
  #define ExeDir "target\release"
#endif

[Setup]
; Never change AppId: Windows uses it to recognise upgrades of the same app.
AppId={{4C0652C1-3CD6-497E-9030-D36D9F4463ED}
AppName=Xhair
AppVersion={#AppVersion}
AppVerName=Xhair {#AppVersion}
AppPublisher=Shigs28
AppPublisherURL=https://github.com/Shigs28/Xhair
AppSupportURL=https://github.com/Shigs28/Xhair/issues
DefaultDirName={autopf}\Xhair
DefaultGroupName=Xhair
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
LicenseFile=LICENSE
SetupIconFile=assets\xhair.ico
UninstallDisplayIcon={app}\xhair.exe
UninstallDisplayName=Xhair
OutputDir=target\installer
OutputBaseFilename=xhair-setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Close a running Xhair before replacing it on upgrade.
CloseApplications=force

[Tasks]
Name: "startup"; Description: "Start Xhair when Windows starts (in the tray)"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#ExeDir}\xhair.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Xhair"; Filename: "{app}\xhair.exe"
Name: "{autodesktop}\Xhair"; Filename: "{app}\xhair.exe"; Tasks: desktopicon
Name: "{autostartup}\Xhair"; Filename: "{app}\xhair.exe"; Parameters: "--tray"; Tasks: startup

[Run]
Filename: "{app}\xhair.exe"; Description: "{cm:LaunchProgram,Xhair}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Xhair lives in the tray, so stop it before removing its files.
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im xhair.exe"; Flags: runhidden; RunOnceId: "StopXhair"
