; Per-user installer for Fix My Words on Windows. Unsigned. Needs Inno Setup 6.3 or later.
; Installs the self-contained win-x64 or win-arm64 build (windows/publish/*-self-contained.pubxml).
;
;   iscc windows\installer\FixMyWords.iss /DAppVersion=0.1.0 /DSourceX64=<dir> /DSourceArm64=<dir> /DOutDir=<dir>
;
; SourceX64 and SourceArm64 are the folders `dotnet publish` wrote with the self-contained profiles
; (FixMyWords.exe and the shared\ folder). See "Building the installer" in windows\README.md.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceX64
  #define SourceX64 "..\..\artifacts\stage\win-x64-self-contained"
#endif
#ifndef SourceArm64
  #define SourceArm64 "..\..\artifacts\stage\win-arm64-self-contained"
#endif
#ifndef OutDir
  #define OutDir "Output"
#endif

#define AppName "Fix My Words"
#define AppExe "FixMyWords.exe"
; The app's own one-copy-at-a-time mutex (Program.cs). Setup and uninstall ask the user to close the app first.
#define AppMutexName "FixMyWords.Windows.SingleInstance"
; The Run key and value name the app itself uses (StartupRegistration.cs).
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"
#define RunValue "FixMyWords"

[Setup]
AppId={{6E0B6C1D-3F6B-4C57-9A55-5F1C0001F1D0}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Fix My Words
AppPublisherURL=https://github.com/iHateCode/fix-my-words
AppMutex={#AppMutexName}
; Per user: no administrator prompt, nothing outside the user's profile.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\FixMyWords
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
SetupIconFile=..\src\FixMyWords.Windows\FixMyWords.ico
OutputDir={#OutDir}
OutputBaseFilename=FixMyWords-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; No SignTool: the installer is unsigned, so Windows shows "Windows protected your PC".

[Tasks]
; On by default, matching the Mac app's first-launch login item.
Name: "startup"; Description: "Start {#AppName} when I sign in to Windows"

[Files]
Source: "{#SourceArm64}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion; Check: IsArm64
Source: "{#SourceX64}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion; Check: not IsArm64

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"

[Registry]
; Same key, value name and quoted-path data as StartupRegistration.SetEnabled.
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "{#RunValue}"; ValueData: """{app}\{#AppExe}"""; Tasks: startup
; Marks that the installer already offered the startup choice, so first launch does not override an unticked box.
Root: HKCU; Subkey: "Software\FixMyWords"; ValueType: dword; ValueName: "StartupChosenByInstaller"; ValueData: "1"; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#AppExe}"; Description: "Start {#AppName} now"; Flags: nowait postinstall skipifsilent

[Code]
var
  DeleteData: Boolean;

{ Inno Setup calls this by name: it must be spelled CurUninstallStepChanged. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
  ResultCode: Integer;
begin
  DataDir := ExpandConstant('{localappdata}\FixMyWords');
  if CurUninstallStep = usUninstall then
  begin
    { The app may have added the Run key itself (Settings > Start at login), so remove it whatever way it got there. }
    RegDeleteValue(HKCU, '{#RunKey}', '{#RunValue}');
    { Settings, commands, history and the key. A silent uninstall never deletes them. The default button is No. }
    DeleteData := (not UninstallSilent) and
      (MsgBox('Also delete your Fix My Words settings, commands and history, and your OpenRouter key?' + #13#10#13#10 +
              DataDir + #13#10 + 'The key in Windows Credential Manager (FixMyWords/OpenRouterKey)',
              mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES);
    { The app deletes its own key, while its files are still installed. }
    if DeleteData then
      Exec(ExpandConstant('{app}\{#AppExe}'), '--remove-key', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end
  else if (CurUninstallStep = usPostUninstall) and DeleteData and DirExists(DataDir) then
    DelTree(DataDir, True, True, True);
end;
