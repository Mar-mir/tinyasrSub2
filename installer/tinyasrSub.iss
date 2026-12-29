; Inno Setup 6 script for tinyasrSub.
; Build: iscc /DAppVersion=0.1.0 /DSourceDir=..\dist installer\tinyasrSub.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist"
#endif

[Setup]
AppId={{7C1E2F4A-3B9D-4E5F-8A6B-1D2C3E4F5A6B}
AppName=tinyasrSub
AppVersion={#AppVersion}
AppVerName=tinyasrSub {#AppVersion}
AppPublisher=tinyasrSub
AppPublisherURL=https://github.com/Nassami1?tab=repositories
AppSupportURL=https://github.com/Mar-mir/tinyasrSub2
VersionInfoVersion={#AppVersion}
VersionInfoProductName=tinyasrSub
VersionInfoDescription=tinyasrSub installer
DefaultDirName={autopf}\tinyasrSub
DefaultGroupName=tinyasrSub
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=tinyasrSub-Setup-{#AppVersion}
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\tinyasrSub.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\LICENSE

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\tinyasrSub.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\assets\fonts\OFL.txt"; DestDir: "{app}\licenses"; DestName: "Vazirmatn-OFL.txt"; Flags: ignoreversion
Source: "..\assets\icons\LICENSE.txt"; DestDir: "{app}\licenses"; DestName: "Lucide-LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\tinyasrSub"; Filename: "{app}\tinyasrSub.exe"
Name: "{group}\{cm:UninstallProgram,tinyasrSub}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\tinyasrSub"; Filename: "{app}\tinyasrSub.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\tinyasrSub.exe"; Description: "{cm:LaunchProgram,tinyasrSub}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Extracted English and Persian packs. Downloaded languages and settings stay unless the user removes them.
Type: files; Name: "{localappdata}\tinyasrSub\data\packs\core.ttpack"
Type: files; Name: "{localappdata}\tinyasrSub\data\packs\en.ttpack"
Type: files; Name: "{localappdata}\tinyasrSub\data\packs\en_in.ttpack"
Type: files; Name: "{localappdata}\tinyasrSub\data\packs\fa.ttpack"
Type: files; Name: "{localappdata}\tinyasrSub\data\packs\fa_out.ttpack"
