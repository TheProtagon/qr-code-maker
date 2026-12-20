; Inno Setup script for QR code maker (Rust). Build with packaging\build.ps1, which passes AppVersion.
; Installs one self-contained exe: no Python, no WebView2, no runtime DLLs.

#ifndef AppVersion
  #define AppVersion "2.0.1"
#endif
#define AppName "QR code maker"
#define AppExe "QR code maker.exe"
#define SourceDir "..\dist\QR code maker"

[Setup]
; AppId identifies the app for upgrades and uninstall. Never change it: it is the same as the Python
; app's, so installed 1.0.x copies upgrade in place.
AppId={{078F9C7B-0C19-407C-8EC2-81E457B8232B}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Protagon
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Installs for the current user without admin rights; the user can pick "all users" instead.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
; 64-bit Windows 10 version 1809 or newer.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\dist\installer
OutputBaseFilename=QRCodeMaker-Setup-{#AppVersion}
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
VersionInfoVersion={#AppVersion}
VersionInfoProductName={#AppName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
; Show the version in the setup window's title bar, not just the app name.
SetupWindowTitle=Setup - {#AppName} {#AppVersion}

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; Silent installs started by the app's own updater (/relaunch=1) reopen the app when done.
; runasoriginaluser: after an all-users (admin) install the app still opens as the normal user.
Filename: "{app}\{#AppExe}"; Flags: nowait runasoriginaluser; Check: RelaunchRequested

[InstallDelete]
; Upgrading from the Python app (1.0.x): remove its bundled Python and libraries.
Type: filesandordirs; Name: "{app}\_internal"
; ...and the WebView2 cache it kept beside update.json (update.json itself is kept).
Type: filesandordirs; Name: "{localappdata}\{#AppName}\EBWebView"

[UninstallDelete]
; Settings (update.json) and the old WebView2 cache in %LOCALAPPDATA%\QR code maker
Type: filesandordirs; Name: "{localappdata}\{#AppName}"

[Code]
function RelaunchRequested(): Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;
