; Inno Setup script for the Emulsion installer.
; Built by .github/workflows/build.yml; expects the two exes in ..\dist.

#define AppName "Emulsion"
#define AppVersion "0.1.0"

[Setup]
AppId={{ECBD91B4-4C83-4C75-9B98-AADCBB3EF569}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Emulsion
DefaultDirName={autopf}\Emulsion
DefaultGroupName=Emulsion
DisableProgramGroupPage=yes
OutputDir=..\dist-installer
OutputBaseFilename=Emulsion-Setup
SetupIconFile=..\assets\logo\emulsion.ico
UninstallDisplayIcon={app}\emulsion-panel.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
; Installs for the current user by default, so no administrator prompt is needed.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog

[Tasks]
Name: "autostart"; Description: "Start Emulsion when Windows starts"
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\dist\emulsion.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\emulsion-panel.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Emulsion"; Filename: "{app}\emulsion-panel.exe"
Name: "{autodesktop}\Emulsion"; Filename: "{app}\emulsion-panel.exe"; Tasks: desktopicon

[Registry]
; Same entry the panel's "Start with Windows" switch uses.
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Emulsion"; ValueData: """{app}\emulsion.exe"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\emulsion-panel.exe"; Description: "Open Emulsion"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM emulsion.exe /IM emulsion-panel.exe"; Flags: runhidden; RunOnceId: "StopEmulsion"

[Code]
// Close a running copy first, so an update can replace the files.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM emulsion.exe /IM emulsion-panel.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;
