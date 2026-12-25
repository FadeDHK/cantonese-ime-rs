#ifndef MyAppVersion
  #define MyAppVersion "0.5.0"
#endif

[Setup]
AppId={{D6E3E2A1-4F7C-4A89-9D5E-8B3F1C7A2030}
AppName=JyutIME 粵拼
AppVersion={#MyAppVersion}
AppVerName=JyutIME 粵拼 {#MyAppVersion}
AppPublisher=FadeDHK
AppPublisherURL=https://github.com/FadeDHK/cantonese-ime-rs
AppSupportURL=https://github.com/FadeDHK/cantonese-ime-rs/issues
DefaultDirName={autopf}\JyutIME
DefaultGroupName=JyutIME
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
OutputDir=..\dist\windows
OutputBaseFilename=JyutIME-Setup-{#MyAppVersion}
SetupIconFile=..\assets\jyutime.ico
UninstallDisplayIcon={app}\jyutime-settings.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "zhtw"; MessagesFile: "ChineseTraditional.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "..\dist\windows\jyutime_tsf.dll"; DestDir: "{app}"; Flags: ignoreversion restartreplace uninsrestartdelete
Source: "..\dist\windows\jyutime.dat"; DestDir: "{app}"; Flags: ignoreversion restartreplace uninsrestartdelete
Source: "..\dist\windows\jyutime-settings.exe"; DestDir: "{app}"; Flags: ignoreversion restartreplace
Source: "..\dist\windows\jyutime-tray.exe"; DestDir: "{app}"; Flags: ignoreversion restartreplace
Source: "..\windows\deploy_windows.ps1"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\JyutIME 設定"; Filename: "{app}\jyutime-settings.exe"; WorkingDir: "{app}"; IconFilename: "{app}\jyutime-settings.exe"

[Registry]
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "JyutIME"; ValueData: """{app}\jyutime-tray.exe"""; Flags: uninsdeletevalue

[Run]
Filename: "{app}\jyutime-tray.exe"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent runasoriginaluser
Filename: "{app}\jyutime-settings.exe"; WorkingDir: "{app}"; Description: "開啟 JyutIME 設定"; Flags: nowait postinstall skipifsilent unchecked runasoriginaluser

[Code]
procedure StopJyutProcesses();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM jyutime-tray.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM jyutime-settings.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  FindRec: TFindRec;
  OldPath: String;
  ActiveDll: String;
  BackupDll: String;
begin
  StopJyutProcesses();
  if FindFirst(ExpandConstant('{app}\jyutime_tsf.dll.*.old'), FindRec) then
  begin
    try
      repeat
        OldPath := ExpandConstant('{app}\') + FindRec.Name;
        DeleteFile(OldPath);
      until not FindNext(FindRec);
    finally
      FindClose(FindRec);
    end;
  end;
  if FindFirst(ExpandConstant('{app}\is-*.tmp'), FindRec) then
  begin
    try
      repeat
        OldPath := ExpandConstant('{app}\') + FindRec.Name;
        DeleteFile(OldPath);
      until not FindNext(FindRec);
    finally
      FindClose(FindRec);
    end;
  end;
  ActiveDll := ExpandConstant('{app}\jyutime_tsf.dll');
  if FileExists(ActiveDll) then
  begin
    BackupDll := ActiveDll + '.' + GetDateTimeString('yyyymmddhhnnss', #0, #0) + '.old';
    if RenameFile(ActiveDll, BackupDll) then
      DeleteFile(BackupDll);
  end;
  Result := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
  UserDir: String;
  StampFile: String;
begin
  if CurStep = ssPostInstall then
  begin
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'JyutIME');
    RegDeleteValue(HKEY_CURRENT_USER, 'Keyboard Layout\Substitutes', '00000c04');
    Exec(ExpandConstant('{sys}\regsvr32.exe'), '/s "' + ExpandConstant('{app}\jyutime_tsf.dll') + '"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    UserDir := ExpandConstant('{userappdata}\JyutIME');
    ForceDirectories(UserDir);
    StampFile := UserDir + '\deploy.stamp';
    SaveStringToFile(StampFile, GetDateTimeString('yyyymmddhhnnss', #0, #0), False);
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM ctfmon.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Exec(ExpandConstant('{sys}\ctfmon.exe'), '', '', SW_HIDE, ewNoWait, ResultCode);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ResultCode: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    StopJyutProcesses();
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'JyutIME');
    Exec(ExpandConstant('{sys}\regsvr32.exe'), '/u /s "' + ExpandConstant('{app}\jyutime_tsf.dll') + '"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;
