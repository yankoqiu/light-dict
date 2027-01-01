; Builds the Windows installer from target\release\light-dict.exe. Needs Inno Setup 6.3+.
;   iscc /DAppVersion=0.3.4 packaging\windows\installer.iss
#ifndef AppVersion
  #error AppVersion is not defined
#endif

[Setup]
AppId={{87FBB89F-69ED-4DF5-B184-F7E13B844986}
AppName=轻词 LightDict
AppVersion={#AppVersion}
AppPublisher=Yanko Qiu
AppCopyright=Copyright © 2026 Yanko Qiu
; Created in src/main.rs. Asks the user to quit the tray app before replacing it.
AppMutex=LightDict-Desktop-1
; Installs for the current user, so Windows never asks for administrator rights.
PrivilegesRequired=lowest
DefaultDirName={autopf}\LightDict
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
WizardStyle=modern
SetupIconFile=..\..\assets\light-dict.ico
UninstallDisplayIcon={app}\light-dict.exe
OutputDir=..\..\target
OutputBaseFilename=LightDict-{#AppVersion}-windows-x64-setup

[Languages]
; Copied unchanged from Inno Setup 6.7.1, which does not install its unofficial translations.
Name: "zh"; MessagesFile: "ChineseSimplified.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\target\release\light-dict.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\providers\LICENSE.txt"; DestDir: "{app}"; DestName: "Provider-Icons-LICENSE.txt"; Flags: ignoreversion
Source: "..\..\assets\ocr\LICENSE.txt"; DestDir: "{app}"; DestName: "OCR-LICENSE.txt"; Flags: ignoreversion
Source: "..\..\assets\ocr\NOTICE.txt"; DestDir: "{app}"; DestName: "OCR-NOTICE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\轻词 LightDict"; Filename: "{app}\light-dict.exe"
Name: "{autodesktop}\轻词 LightDict"; Filename: "{app}\light-dict.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\light-dict.exe"; Description: "{cm:LaunchProgram,轻词 LightDict}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
  RunKey: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    RunKey := 'Software\Microsoft\Windows\CurrentVersion\Run';
    if RegQueryStringValue(HKCU, RunKey, 'LightDict', Command) then
      if CompareText(Command, ExpandConstant('"{app}\light-dict.exe" --tray')) = 0 then
        RegDeleteValue(HKCU, RunKey, 'LightDict');
  end;
end;
