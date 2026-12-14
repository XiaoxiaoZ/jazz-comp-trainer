; Inno Setup script for jazz-comp-trainer.
; Build:  ISCC.exe /DAppVersion=0.1.0 /DSrc=<staging folder> /O<output folder> installer\jazz-comp-trainer.iss
; <staging folder> holds the same files as the release zip:
;   jazz-comp-trainer.exe, assets\, charts\, voicings.txt, LICENSE, README.md, README.zh-CN.md
;
; Installs per user (no admin rights) into %LOCALAPPDATA%\Programs\jazz-comp-trainer, because the app
; saves charts, custom voicings/scales and settings next to itself.

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef Src
  #error Pass /DSrc=<staging folder>
#endif

[Setup]
AppId={{6F3B2C1E-8A47-4D2B-9C55-3E1A7B0D9F21}
AppName=jazz-comp-trainer
AppVersion={#AppVersion}
AppPublisher=XiaoxiaoZ
AppPublisherURL=https://github.com/XiaoxiaoZ/jazz-comp-trainer
AppSupportURL=https://github.com/XiaoxiaoZ/jazz-comp-trainer/issues
DefaultDirName={autopf}\jazz-comp-trainer
DefaultGroupName=jazz-comp-trainer
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile={#Src}\LICENSE
OutputBaseFilename=jazz-comp-trainer-v{#AppVersion}-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\jazz-comp-trainer.exe

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Src}\jazz-comp-trainer.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Src}\assets\*"; DestDir: "{app}\assets"; Flags: ignoreversion
Source: "{#Src}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Src}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Src}\README.zh-CN.md"; DestDir: "{app}"; Flags: ignoreversion
; The user edits these; never overwrite them on upgrade, and keep them on uninstall.
Source: "{#Src}\charts\*"; DestDir: "{app}\charts"; Flags: onlyifdoesntexist uninsneveruninstall
Source: "{#Src}\voicings.txt"; DestDir: "{app}"; Flags: onlyifdoesntexist uninsneveruninstall

[Icons]
Name: "{group}\jazz-comp-trainer"; Filename: "{app}\jazz-comp-trainer.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\jazz-comp-trainer"; Filename: "{app}\jazz-comp-trainer.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\jazz-comp-trainer.exe"; WorkingDir: "{app}"; Description: "{cm:LaunchProgram,jazz-comp-trainer}"; Flags: nowait postinstall skipifsilent
