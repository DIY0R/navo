; Inno Setup script for navo.
; Build: iscc /DAppVersion=0.1.0 installer\navo.iss   (after `cargo build --release -p navo`)

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define AppExe "navo.exe"
#define AppUserModel "DIY0R.navo"

[Setup]
AppId={{6F3B2C1E-8A4D-4E7B-9F21-5C0D7A3E9B42}
AppName=navo
AppVersion={#AppVersion}
AppVerName=navo {#AppVersion}
AppPublisher=DIY0R
AppPublisherURL=https://github.com/DIY0R/navo
AppSupportURL=https://github.com/DIY0R/navo/issues
AppUpdatesURL=https://github.com/DIY0R/navo/releases
DefaultDirName={localappdata}\Programs\navo
DisableDirPage=auto
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=navo-setup-{#AppVersion}-x64
SetupIconFile=..\assets\navo.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName=navo
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesEnvironment=yes
MinVersion=10.0.17763
VersionInfoVersion={#AppVersion}
CloseApplications=yes

[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
ru.AddToPath=Добавить navo в PATH (запуск командой navo)
en.AddToPath=Add navo to PATH
ru.WtProfile=Добавить профиль navo в Windows Terminal
en.WtProfile=Add a navo profile to Windows Terminal
ru.DesktopIcon=Ярлык на рабочем столе
en.DesktopIcon=Desktop shortcut
ru.Launch=Запустить navo
en.Launch=Launch navo
ru.Comment=Терминальный плеер для Яндекс Музыки и Spotify
en.Comment=Terminal music player for Yandex Music and Spotify

[Tasks]
Name: "path"; Description: "{cm:AddToPath}"
Name: "wtprofile"; Description: "{cm:WtProfile}"
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\navo.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\navo.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\navo"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\navo.ico"; Comment: "{cm:Comment}"; AppUserModelID: "{#AppUserModel}"
Name: "{userdesktop}\navo"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\navo.ico"; Comment: "{cm:Comment}"; AppUserModelID: "{#AppUserModel}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Parameters: "terminal-profile install"; Flags: runhidden; Tasks: wtprofile
Filename: "{app}\{#AppExe}"; Description: "{cm:Launch}"; Flags: postinstall nowait skipifsilent

[UninstallRun]
Filename: "{app}\{#AppExe}"; Parameters: "terminal-profile remove"; Flags: runhidden; RunOnceId: "wtprofile"

[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\Microsoft\Windows Terminal\Fragments\navo"

[Code]
const
  EnvKey = 'Environment';

function PathHas(Paths, Dir: string): Boolean;
begin
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';') > 0;
end;

procedure AddToPath(Dir: string);
var
  Paths: string;
begin
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Paths) then
    Paths := '';
  if PathHas(Paths, Dir) then
    exit;
  if (Paths <> '') and (Copy(Paths, Length(Paths), 1) <> ';') then
    Paths := Paths + ';';
  RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Paths + Dir);
end;

procedure RemoveFromPath(Dir: string);
var
  Paths: string;
  P: Integer;
begin
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Paths) then
    exit;
  Paths := ';' + Paths + ';';
  P := Pos(';' + Uppercase(Dir) + ';', Uppercase(Paths));
  if P = 0 then
    exit;
  Delete(Paths, P, Length(Dir) + 1);
  Paths := Copy(Paths, 2, Length(Paths) - 2);
  RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('path') then
    AddToPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath(ExpandConstant('{app}'));
end;
