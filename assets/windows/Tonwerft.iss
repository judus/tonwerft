#define RackProgId "Tonwerft.Rack"

[Setup]
AppId=Tonwerft
AppName=Tonwerft
AppVersion={#AppVersion}
DefaultDirName={autopf}\Tonwerft
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\Tonwerft.exe
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
PrivilegesRequired=admin
ChangesAssociations=yes
OutputBaseFilename=Tonwerft-windows-x64-setup

[Files]
Source: "{#RedistFile}"; DestName: "vc_redist.x64.exe"; Flags: dontcopy
Source: "{#AppFiles}\Tonwerft.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#AppFiles}\NotoSans-OFL.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Tonwerft"; Filename: "{app}\Tonwerft.exe"

[Registry]
Root: HKLM; Subkey: "Software\Classes\.twf"; ValueType: string; ValueData: "{#RackProgId}"; Flags: createvalueifdoesntexist
Root: HKLM; Subkey: "Software\Classes\.twf\OpenWithProgids"; ValueType: string; ValueName: "{#RackProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKLM; Subkey: "Software\Classes\{#RackProgId}"; ValueType: string; ValueData: "Tonwerft Rack"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\{#RackProgId}\DefaultIcon"; ValueType: string; ValueData: """{app}\Tonwerft.exe"",0"
Root: HKLM; Subkey: "Software\Classes\{#RackProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\Tonwerft.exe"" ""%1"""

[Code]
const
  RuntimeKey = 'Software\Microsoft\VisualStudio\14.0\VC\Runtimes\x64';
  RackExtensionKey = 'Software\Classes\.twf';

function CompatibleRuntimeInstalled: Boolean;
var
  Installed: Cardinal;
  Version: String;
  InstalledVersion, RequiredVersion: Int64;
begin
  Result := False;
  if RegQueryDWordValue(HKLM64, RuntimeKey, 'Installed', Installed) and
     (Installed = 1) and RegQueryStringValue(HKLM64, RuntimeKey, 'Version', Version) then
  begin
    if Copy(Version, 1, 1) = 'v' then Delete(Version, 1, 1);
    Result := StrToVersion(Version, InstalledVersion) and
      StrToVersion('{#RedistVersion}', RequiredVersion) and
      (ComparePackedVersion(InstalledVersion, RequiredVersion) >= 0);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ExitCode: Integer;
begin
  Result := '';
  if CompatibleRuntimeInstalled then
  begin
    Log('A compatible Microsoft Visual C++ x64 Runtime is already installed.');
    Exit;
  end;

  Log('Installing the bundled Microsoft Visual C++ x64 Runtime.');
  ExtractTemporaryFile('vc_redist.x64.exe');
  if not Exec(ExpandConstant('{tmp}\vc_redist.x64.exe'), '/install /quiet /norestart',
              '', SW_HIDE, ewWaitUntilTerminated, ExitCode) then
    Result := Format('Could not start the Microsoft Visual C++ Runtime installer (Windows error %d).', [ExitCode])
  else if ExitCode = 3010 then
  begin
    NeedsRestart := True;
    Result := 'Restart Windows to complete the Microsoft Visual C++ Runtime installation, then run Tonwerft Setup again.';
  end
  else if (ExitCode <> 0) or (not CompatibleRuntimeInstalled) then
    Result := Format('Microsoft Visual C++ Runtime installation did not succeed (exit code %d).', [ExitCode]);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ProgId: String;
begin
  if (CurUninstallStep = usPostUninstall) and
     RegQueryStringValue(HKLM64, RackExtensionKey, '', ProgId) and
     (ProgId = '{#RackProgId}') then
  begin
    if not RegDeleteValue(HKLM64, RackExtensionKey, '') then
      Log('Could not remove the Tonwerft .twf association.');
    RegDeleteKeyIfEmpty(HKLM64, RackExtensionKey);
  end;
end;
