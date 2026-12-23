; Throwaway installer used to photograph installer/wizard.iss without touching a
; real profile: its own AppId, its own output directory, and a two-file payload.
;
;   ISCC.exe scripts\installer-preview\preview.iss
;   pwsh -File scripts\installer-preview\capture.ps1
;
; The captured pages land in outputs\installer\. Nothing is registered outside
; %LOCALAPPDATA%\AnsaPreview, which the generated uninstaller removes.
#define AppVersion "0.1.0-alpha.1"

[Setup]
AppId={{6C0F0B3A-1D62-4A2B-9E55-2A1A2C0F7F11}
AppName=Ansa Preview
AppVersion={#AppVersion}
AppVerName=Ansa Preview
DefaultDirName={localappdata}\AnsaPreview\app
DefaultGroupName=Ansa Preview
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\..\outputs\installer
OutputBaseFilename=AnsaPreview
Compression=none
DisableWelcomePage=yes
DisableReadyPage=yes
AllowNoIcons=yes
WizardStyle=modern
UninstallDisplayName=Ansa Preview

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Desktop icon"; GroupDescription: "Icons:"; Flags: unchecked
Name: "startup"; Description: "Start at sign in"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
Source: "..\..\crates\ui-rune\assets\fonts\Geist-Regular.ttf"; Flags: dontcopy
Source: "..\..\crates\ui-rune\assets\fonts\Geist-SemiBold.ttf"; Flags: dontcopy
Source: "..\..\crates\ui-rune\assets\fonts\GeistMono-Regular.ttf"; Flags: dontcopy
Source: "..\..\crates\ui-rune\assets\fonts\Micro5-Regular.ttf"; Flags: dontcopy
Source: "..\..\LICENSE"; Flags: dontcopy
Source: "..\..\installer\README-FIRST.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}\docs"; Flags: ignoreversion

[Run]
Filename: "{app}\README-FIRST.txt"; Description: "Open the readme"; Flags: nowait postinstall skipifsilent

[Code]
#include "..\..\installer\wizard.iss"

// A short pause before the file copy leaves the progress page on screen long
// enough for the capture script to photograph it.
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then Sleep(1500);
end;
