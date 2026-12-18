; Inno Setup script for QR code maker. Build with packaging\build.ps1, which passes AppVersion.
; Installs the PyInstaller folder (dist\QR code maker), so Python and all libraries come with it.
; The only outside requirement is Microsoft Edge WebView2; setup installs it if it's missing.

#ifndef AppVersion
  #define AppVersion "1.0.4"
#endif
#define AppName "QR code maker"
#define AppExe "QR code maker.exe"
#define SourceDir "..\dist\QR code maker"

[Setup]
; AppId identifies the app for upgrades and uninstall. Never change it.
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
; 64-bit Windows 10 version 1809 or newer (what Python 3.13 and WebView2 support).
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
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; Silent installs started by the app's own updater (/relaunch=1) reopen the app when done.
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: RelaunchRequested

[InstallDelete]
; On upgrade, clear the previous version's libraries so no stale files are left behind.
Type: filesandordirs; Name: "{app}\_internal"

[UninstallDelete]
; WebView2 cache the app keeps in %LOCALAPPDATA%\QR code maker
Type: filesandordirs; Name: "{localappdata}\{#AppName}"

[Code]
const
  WebView2Guid = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  WebView2Url = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703';
  WebView2Page = 'https://developer.microsoft.com/microsoft-edge/webview2/';

var
  DownloadPage: TDownloadWizardPage;

function HasVersion(Root: Integer; Key: String): Boolean;
var
  V: String;
begin
  Result := RegQueryStringValue(Root, Key, 'pv', V) and (V <> '') and (V <> '0.0.0.0');
end;

function WebView2Installed(): Boolean;
begin
  Result :=
    HasVersion(HKLM32, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\' + WebView2Guid) or
    HasVersion(HKLM64, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\' + WebView2Guid) or
    HasVersion(HKCU, 'Software\Microsoft\EdgeUpdate\Clients\' + WebView2Guid);
end;

function RelaunchRequested(): Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;

procedure InitializeWizard;
begin
  DownloadPage := CreateDownloadPage('Installing Microsoft Edge WebView2',
    'QR code maker needs WebView2 to show its window. Setup is downloading it from Microsoft.', nil);
end;

procedure TellUserToInstallWebView2(Reason: String);
var
  Code: Integer;
begin
  if MsgBox(Reason + #13#10#13#10 +
      'QR code maker won''t open until WebView2 is installed. Open Microsoft''s download page now?',
      mbError, MB_YESNO) = IDYES then
    ShellExec('open', WebView2Page, '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Code: Integer;
begin
  Result := True;
  if (CurPageID <> wpReady) or WebView2Installed() then
    exit;
  DownloadPage.Clear;
  DownloadPage.Add(WebView2Url, 'MicrosoftEdgeWebview2Setup.exe', '');
  DownloadPage.Show;
  try
    try
      DownloadPage.Download;
      DownloadPage.SetText('Installing Microsoft Edge WebView2…', '');
      if not Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), '/silent /install', '',
                  SW_HIDE, ewWaitUntilTerminated, Code) or not WebView2Installed() then
        TellUserToInstallWebView2('WebView2 couldn''t be installed (code ' + IntToStr(Code) + ').');
    except
      TellUserToInstallWebView2('WebView2 couldn''t be downloaded. Check the internet connection.');
    end;
  finally
    DownloadPage.Hide;
  end;
end;
