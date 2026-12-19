; Veloce Browser Windows x64 Installer Script (Inno Setup 6)
#define MyAppName "Veloce Browser"
#define MyAppShortName "Veloce"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "Veloce Browser Contributors"
#define MyAppExeName "veloce-browser.exe"
#define WebView2ClientGuid "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

[Setup]
AppId={{8F5E3B21-6B4C-4F9A-9D12-5C8E4E210001}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\{#MyAppShortName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Veloce-Setup-x64
SetupIconFile=..\assets\branding\veloce.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
CloseApplicationsFilter=veloce-browser.exe
RestartApplications=no
VersionInfoVersion=0.1.0.0
VersionInfoProductName={#MyAppName}
VersionInfoDescription={#MyAppName} Setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\x86_64-pc-windows-msvc\release\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\assets\branding\veloce.ico"; DestDir: "{app}\assets\branding"; Flags: ignoreversion
Source: "..\assets\branding\Champagne-Center.jpg"; DestDir: "{app}\assets\branding"; Flags: ignoreversion
Source: "..\dist\LICENSES\*"; DestDir: "{app}\LICENSES"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; AppUserModelID: "Veloce.Browser"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; AppUserModelID: "Veloce.Browser"; Tasks: desktopicon

[Registry]
; Register Veloce Browser in Windows Default Apps (HKCU, no admin required)
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser"; ValueType: string; ValueName: ""; ValueData: "{#MyAppName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Fast, resource-efficient native Windows browser"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\{#MyAppExeName},0"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#MyAppName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "VeloceHTML"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "VeloceHTML"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\Capabilities\Startmenu"; ValueType: string; ValueName: "StartMenuInternet"; ValueData: "VeloceBrowser"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "VeloceHTML"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "VeloceHTML"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},0"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\VeloceBrowser\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"""; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "VeloceBrowser"; ValueData: "Software\Clients\StartMenuInternet\VeloceBrowser\Capabilities"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\VeloceHTML"; ValueType: string; ValueName: ""; ValueData: "Veloce HTML Document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\VeloceHTML\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},0"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\VeloceHTML\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" -- ""%1"""; Flags: uninsdeletekey

[Run]
Filename: "ms-settings:defaultapps"; Description: "Open Windows Default Apps to make Veloce your default browser"; Flags: shellexec postinstall unchecked skipifsilent
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
function IsWebView2Installed(): Boolean;
var
  Ver: String;
begin
  Result := False;
  if RegQueryStringValue(HKCU, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{#WebView2ClientGuid}', 'pv', Ver) and (Ver <> '') and (Ver <> '0.0.0.0') then
    Result := True
  else if RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{#WebView2ClientGuid}', 'pv', Ver) and (Ver <> '') and (Ver <> '0.0.0.0') then
    Result := True
  else if RegQueryStringValue(HKLM, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{#WebView2ClientGuid}', 'pv', Ver) and (Ver <> '') and (Ver <> '0.0.0.0') then
    Result := True;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
  PsCmd: String;
begin
  Result := '';
  if IsWebView2Installed() then
    Exit;

  if not WizardSilent then
    MsgBox('Veloce Browser requires Microsoft Edge WebView2 Runtime. Setup will now download and verify the official Microsoft Evergreen installer.', mbInformation, MB_OK);

  PsCmd := '-NoProfile -ExecutionPolicy Bypass -Command "' +
    '$out = Join-Path $env:TEMP ''MicrosoftEdgeWebview2Setup.exe''; ' +
    'Invoke-WebRequest -Uri ''https://go.microsoft.com/fwlink/p/?LinkId=2124703'' -OutFile $out -UseBasicParsing; ' +
    '$sig = Get-AuthenticodeSignature $out; ' +
    'if ($sig.Status -ne ''Valid'' -or $sig.SignerCertificate.Subject -notmatch ''Microsoft Corporation'') { exit 2 }; ' +
    '$p = Start-Process -FilePath $out -ArgumentList ''/silent'',''/install'' -Wait -PassThru; ' +
    'exit $p.ExitCode"';

  if not Exec('powershell.exe', PsCmd, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) or (ResultCode <> 0) then
  begin
    Result := 'Failed to install Microsoft Edge WebView2 Runtime (exit code ' + IntToStr(ResultCode) + '). Please install WebView2 Evergreen Runtime from Microsoft and re-run Setup.';
    Exit;
  end;

  if not IsWebView2Installed() then
    Result := 'Microsoft Edge WebView2 Runtime installation did not complete. Please install it manually and re-run Setup.';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
  ResCode: Integer;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    DataDir := ExpandConstant('{localappdata}\VeloceBrowser');
    if DirExists(DataDir) and not UninstallSilent then
    begin
      if MsgBox('Do you also want to delete your Veloce Browser profiles, bookmarks, history, and saved settings?'#13#10 + DataDir, mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(DataDir, True, True, True);
      end;
    end;
  end;
end;
