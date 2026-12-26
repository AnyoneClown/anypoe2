; The setup of Waystone Pricer. tools\setup-exe.ps1 builds it with Inno Setup 6.
;
; It is for the current user only: that takes no administrator rights, and the program keeps its settings, its list and
; its pictures next to itself. The program updates itself with the same setup, started with /SILENT.

#ifndef Version
  #error Give the version: ISCC /DVersion=0.5.0 tools\setup.iss
#endif

#define Program "waystone-pricer.exe"

[Setup]
; It tells an update from another program, so it must never change.
AppId={{6B0F6E53-0C0B-4C41-9B1E-6B8C5E6D0A27}
AppName=Waystone Pricer
AppVersion={#Version}
AppVerName=Waystone Pricer {#Version}
AppPublisher=AnyoneClown
AppPublisherURL=https://github.com/AnyoneClown/anypoe2
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Waystone Pricer
DefaultGroupName=Waystone Pricer
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SourceDir=..
OutputDir=target\setup
OutputBaseFilename=waystone-pricer-setup
SetupIconFile=tools\setup.ico
UninstallDisplayIcon={app}\waystone-pricer.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; PrepareToInstall waits for the program itself.
CloseApplications=no

[Files]
Source: "target\release\{#Program}"; DestDir: "{app}"; Flags: ignoreversion
Source: "tools\setup.ico"; DestDir: "{app}"; DestName: "waystone-pricer.ico"; Flags: ignoreversion
Source: "NOTICE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Icons]
Name: "{autoprograms}\Waystone Pricer"; Filename: "{app}\{#Program}"; IconFilename: "{app}\waystone-pricer.ico"
Name: "{autodesktop}\Waystone Pricer"; Filename: "{app}\{#Program}"; IconFilename: "{app}\waystone-pricer.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\{#Program}"; Description: "{cm:LaunchProgram,Waystone Pricer}"; Flags: nowait postinstall skipifsilent
; After an update the program comes back by itself.
Filename: "{app}\{#Program}"; Flags: nowait; Check: WizardSilent

[UninstallDelete]
; They are loaded again when they are needed. The settings and the list stay.
Type: filesandordirs; Name: "{app}\pictures"
Type: files; Name: "{app}\history.json"

[Code]
const
  // The program holds it for as long as it is open; see already_running in crates\win\src\lib.rs.
  Instance = 'WaystonePricerInstance';

var
  IsInstalled: Boolean;

function IsClosed(Seconds: Integer): Boolean;
var
  Tries: Integer;
begin
  Tries := Seconds * 10;
  while CheckForMutexes(Instance) and (Tries > 0) do
  begin
    Sleep(100);
    Tries := Tries - 1;
  end;
  Result := not CheckForMutexes(Instance);
end;

// During an update the program closes itself, and that takes a moment.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not IsClosed(15) then
    Result := 'Waystone Pricer is open. Close it and start the setup again.';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssDone then
    IsInstalled := True;
end;

// The program has closed itself for the update. When that fails, whatever version is there comes back and says so: the
// word is known to src\main.rs.
procedure DeinitializeSetup();
var
  Path: String;
  Code: Integer;
begin
  if IsInstalled or not WizardSilent then
    exit;
  try
    Path := ExpandConstant('{app}\{#Program}');
  except
    exit; // it has ended before it knew the folder
  end;
  if FileExists(Path) then
    Exec(Path, '--update-failed', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function InitializeUninstall(): Boolean;
begin
  Result := IsClosed(1);
  if not Result then
    SuppressibleMsgBox('Waystone Pricer is open. Close it first.', mbError, MB_OK, IDOK);
end;
