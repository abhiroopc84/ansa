; Ansa - Windows installer definition (Inno Setup 6).
;
; Per-user install: no elevation, no machine-wide registry writes, no services.
; The launcher's own data lives in %LOCALAPPDATA%\Ansa and is deliberately not
; owned by the uninstaller, so removing Ansa never deletes quicklinks, snippets,
; scripts, clipboard history or settings. See docs/INSTALLATION.md.
;
; Build it through scripts/release/package.ps1, which passes the version and the
; staging directory on the compiler command line:
;
;   ISCC.exe /DAppVersion=0.1.0-alpha.1 /DAppVersionNumeric=0.1.0.0 ^
;            /DSourceDir=..\dist\ANSA-0.1.0-alpha.1-x64 /DOutputDir=..\dist ^
;            installer\ansa.iss

#define AppName "Ansa"
#define AppPublisher "Ansa contributors"
#define AppURL "https://github.com/ansalabs/ansa"
#define AppExeName "ansa-desktop.exe"

#ifndef AppVersion
  #define AppVersion "0.0.0-dev"
#endif
#ifndef AppVersionNumeric
  #define AppVersionNumeric "0.0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\staging"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

[Setup]
; Stable identity for upgrades and the uninstall entry. Generated once from
; "dev.ansa.launcher"; do not change it after the first public release, or
; upgrades install side by side and the old copy stays behind.
AppId={{B06DC855-AB4F-5C53-83CB-4E3E54405807}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
VersionInfoVersion={#AppVersionNumeric}
VersionInfoCompany={#AppPublisher}
VersionInfoDescription=Ansa keyboard launcher setup
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersionNumeric}

DefaultDirName={localappdata}\Programs\Ansa
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=

; x64 is the only tested target. ARM64 Windows runs this build under emulation;
; the wizard is allowed to install and the README states the emulation caveat
; instead of silently pretending there is a native ARM64 binary.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0

OutputDir={#OutputDir}
OutputBaseFilename=ANSA-Setup-{#AppVersion}-x64
SetupIconFile=..\assets\branding\ansa.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName} {#AppVersion}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
AllowNoIcons=yes
; The tasks page hosts both the landing screen and its options, after Inno
; has loaded the previous install path and any command-line task choices.
DisableWelcomePage=yes
DisableReadyPage=yes
LicenseFile=..\LICENSE
InfoBeforeFile=..\installer\README-FIRST.txt

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "startup"; Description: "Start Ansa when I sign in to Windows"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
; Private wizard fonts must precede the payload in the solid archive.
Source: "..\crates\ui-gpui\assets\fonts\Geist-Regular.ttf"; Flags: dontcopy
Source: "..\crates\ui-gpui\assets\fonts\Geist-SemiBold.ttf"; Flags: dontcopy
Source: "..\crates\ui-gpui\assets\fonts\GeistMono-Regular.ttf"; Flags: dontcopy
Source: "..\crates\ui-gpui\assets\fonts\Micro5-Regular.ttf"; Flags: dontcopy
; The custom license page reads the text itself; Inno's own page is skipped.
Source: "..\LICENSE"; Flags: dontcopy
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Comment: "Open the Ansa launcher"
Name: "{group}\Ansa documentation"; Filename: "{#AppURL}/tree/main/docs"
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon
Name: "{userstartup}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: startup

[Run]
Filename: "{app}\{#AppExeName}"; Parameters: "--setup"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Only files this installer created are removed. %LOCALAPPDATA%\Ansa (settings,
; quicklinks, snippets, scripts, clipboard history, logs and diagnostics) is
; intentionally preserved, so uninstall followed by reinstall keeps the user's
; data. Deleting it is an explicit user action, documented in
; docs/INSTALLATION.md.
Type: filesandordirs; Name: "{app}\*.log"

[Code]
#include "wizard.iss"
