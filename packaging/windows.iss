; The Windows installer: the window and the command line, for one user, without administrator rights.
; iscc /DVersion=1.0.0 /DStage=<folder> packaging\windows.iss
; <folder> holds the content of cli-win-x64.zip in cli and that of gui-win-x64.zip in gui.

#define Numbers Pos("-", Version) > 0 ? Copy(Version, 1, Pos("-", Version) - 1) : Version

[Setup]
; Never change it: a new version finds the old one by this name.
AppId={{6B0F6F0B-7C1B-4C55-9D53-0E2F6C1D8A47}
AppName=OpenUCL
AppVersion={#Version}
AppVerName=OpenUCL {#Version}
AppPublisher=The OpenUCL contributors
AppPublisherURL=https://github.com/fanellomiramare/OpenUCL
VersionInfoVersion={#Numbers}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DefaultDirName={autopf}\OpenUCL
DisableProgramGroupPage=yes
ChangesEnvironment=yes
SetupIconFile=..\assets\openucl.ico
UninstallDisplayIcon={app}\openucl-gui.exe
WizardStyle=modern
OutputBaseFilename=openucl-setup-win-x64

[Tasks]
Name: path; Description: "Use the command ""openucl"" in any terminal (adds its folder to PATH)"
Name: desktop; Description: "Put an icon on the desktop"; Flags: unchecked

[Files]
Source: "{#Stage}\gui\openucl-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\cli\openucl.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\cli\LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "{#Stage}\cli\RUST-LIBRARY-LICENSES.html"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "{#Stage}\cli\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}\licenses"; DestName: "THIRD-PARTY-LICENSES-openucl.txt"; Flags: ignoreversion
Source: "{#Stage}\gui\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}\licenses"; DestName: "THIRD-PARTY-LICENSES-openucl-gui.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\OpenUCL"; Filename: "{app}\openucl-gui.exe"
Name: "{autodesktop}\OpenUCL"; Filename: "{app}\openucl-gui.exe"; Tasks: desktop

[Run]
Filename: "{app}\openucl-gui.exe"; Description: "Open OpenUCL"; Flags: nowait postinstall skipifsilent

[Code]
{ PATH without the folder of the program; all the rest as it was. }
function Without(Path, Folder: String): String;
var
  Entry: String;
  At: Integer;
begin
  Result := '';
  Path := Path + ';';
  repeat
    At := Pos(';', Path);
    Entry := Copy(Path, 1, At - 1);
    Delete(Path, 1, At);
    if CompareText(RemoveBackslash(Entry), Folder) <> 0 then
      Result := Result + ';' + Entry;
  until Path = '';
  Delete(Result, 1, 1);
end;

procedure ChangePath(Add: Boolean);
var
  Path, Changed: String;
begin
  Path := '';
  { Unreadable: better no command than a PATH lost. }
  if RegValueExists(HKCU, 'Environment', 'Path') and not RegQueryStringValue(HKCU, 'Environment', 'Path', Path) then
    exit;
  Changed := Without(Path, ExpandConstant('{app}'));
  if Add and (Changed <> '') then
    Changed := Changed + ';';
  if Add then
    Changed := Changed + ExpandConstant('{app}');
  if Changed <> Path then
    RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Changed);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    ChangePath(WizardIsTaskSelected('path'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    ChangePath(False);
end;
