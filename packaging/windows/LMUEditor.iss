; Windows installer of LMUEditor, built by Inno Setup in .github/workflows/release.yml:
;   iscc /DVersion=0.1.0 /DSourceDir=<folder of the .exe> /DOutputDir=dist packaging\windows\LMUEditor.iss
; Installs for the current user only (no administrator rights asked), or for everyone if chosen.
; LMUEditor's updater runs it silently (crates/app/src/updater.rs):
;   setup.exe /SILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS /CURRENTUSER|/ALLUSERS [/RELAUNCH]
; /RELAUNCH starts LMUEditor again once installed.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\target\release"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
AppId={{6F0B1D7E-3C52-4A8E-9B1F-4C2D7A9E5B31}
AppName=LMUEditor
AppVersion={#Version}
AppVerName=LMUEditor {#Version}
AppPublisher=Arkyan
AppPublisherURL=https://github.com/Arkyan/LMUEditor
DefaultDirName={autopf}\LMUEditor
DefaultGroupName=LMUEditor
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=LMUEditor-{#Version}-windows-x64-setup
SetupIconFile=..\..\crates\app\assets\logo.ico
UninstallDisplayIcon={app}\LMUEditor.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\LMUEditor.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\lmueditor-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\LMUEditor"; Filename: "{app}\LMUEditor.exe"
Name: "{autodesktop}\LMUEditor"; Filename: "{app}\LMUEditor.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\LMUEditor.exe"; Description: "{cm:LaunchProgram,LMUEditor}"; Flags: nowait postinstall skipifsilent
; An update from LMUEditor: started again, as the user (not as the administrator of /ALLUSERS).
Filename: "{app}\LMUEditor.exe"; Flags: nowait runasoriginaluser; Check: Relaunch

[Code]
function Relaunch: Boolean;
begin
  Result := WizardSilent and (Pos('/RELAUNCH', Uppercase(GetCmdTail)) > 0);
end;
