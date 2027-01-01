; The Windows installer, made with Inno Setup 6. ZDM starts it without a window to renew itself.
#ifndef Version
  #define Version "0.0.0"
#endif
#define Name "Zero Download Manager"
#define Exe "zdm-desktop.exe"
#define Site "https://github.com/AmerAlreyahi/zdm"

[Setup]
; Never change this: Windows knows by it that a new version belongs to the old one.
AppId={{5B0C6A1E-9D37-4B52-A7E4-2F1C83D96A40}
AppName={#Name}
AppVersion={#Version}
AppPublisher=Amer Alreyahi
AppPublisherURL={#Site}
AppSupportURL={#Site}/issues
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
; For this person only. No administrator rights, so ZDM can renew itself without asking.
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=ZDM-Setup-{#Version}-x64
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\..\assets\icons\zdm.ico
UninstallDisplayIcon={app}\{#Exe}

[Files]
Source: "..\..\target\release\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\zdm.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Exe}"; Tasks: desktopicon

[Registry]
; ZDM tells the browsers itself where it is. This only takes it back when ZDM is removed.
Root: HKCU; Subkey: "Software\Google\Chrome\NativeMessagingHosts\io.github.ameralreyahi.zdm"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Edge\NativeMessagingHosts\io.github.ameralreyahi.zdm"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Chromium\NativeMessagingHosts\io.github.ameralreyahi.zdm"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\io.github.ameralreyahi.zdm"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Mozilla\NativeMessagingHosts\io.github.ameralreyahi.zdm"; Flags: dontcreatekey uninsdeletekey
; The name and picture of its notices.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\io.github.ameralreyahi.zdm"; Flags: dontcreatekey uninsdeletekey

[Run]
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent

[Code]
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;

function EndZdm: Boolean;
var
  Code: Integer;
begin
  Result := not FileExists(ExpandConstant('{app}\{#Exe}'))
    or (Exec(ExpandConstant('{app}\{#Exe}'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0));
end;

// Closed beside the clock, ZDM still holds its file.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not EndZdm then
    Result := 'ZDM is still running. Quit it with its icon beside the clock, then try again.';
end;

// After an update ZDM comes back, the old one too if the new one could not be put in place.
procedure DeinitializeSetup;
var
  Code: Integer;
  Zdm: String;
begin
  Zdm := ExpandConstant('{localappdata}\Programs\{#Name}\{#Exe}');
  if Relaunch and FileExists(Zdm) then
    Exec(Zdm, '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then
    EndZdm;
end;
