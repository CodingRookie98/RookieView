; SPDX-License-Identifier: GPL-3.0-only
; RookieView Windows Installer Script (Inno Setup 6)
; Per-User (no UAC) by default; Per-Machine optional via dialog.
; Intentionally DOES NOT create portable.flag so installed and portable copies coexist cleanly.

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

#ifndef RepoRoot
  #define RepoRoot "..\.."
#endif

#ifndef SourceExe
  #define SourceExe "..\..\target\release\rookieview.exe"
#endif

#ifndef SourceCliExe
  #define SourceCliExe "..\..\target\release\rookieview-cli.exe"
#endif

#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

#ifndef OutputBaseFilename
  #define OutputBaseFilename "RookieView-v" + AppVersion + "-win-x64-setup"
#endif

#define MyAppName "RookieView"
#define MyAppPublisher "CodingRookie98"
#define MyAppURL "https://github.com/CodingRookie98/RookieView"
#define MyAppExeName "rookieview.exe"
#define VcRedistUrl "https://aka.ms/vs/17/release/vc_redist.x64.exe"

[Setup]
AppId={{ROOKIEVIEW-WIN-X64}}
AppName={#MyAppName}
AppVersion={#AppVersion}
AppVerName={#MyAppName} {#AppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile={#RepoRoot}\LICENSE
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
SetupIconFile={#RepoRoot}\assets\icons\rookieview.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName} {#AppVersion}
ChangesAssociations=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesesimplified"; MessagesFile: "languages\ChineseSimplified.isl"

[CustomMessages]
english.VcRedistPrompt=RookieView requires the Microsoft Visual C++ 2015-2022 Redistributable (x64), which was not detected on this system.%n%nSelect Yes to open the official Microsoft download page and exit setup, or No to continue installing anyway.
chinesesimplified.VcRedistPrompt=RookieView 需要 Microsoft Visual C++ 2015-2022 Redistributable (x64) 运行库，当前系统未检测到该组件。%n%n选择“是”将打开微软官方下载页面并退出安装，选择“否”将继续安装。

english.DeleteUserDataPrompt=Do you also want to delete RookieView user data (configuration, bookmarks, cache, and logs)?%n%nBy default (No), all user data is preserved for future reinstalls.%nIf you select Yes, %APPDATA%\RookieView and %LOCALAPPDATA%\RookieView will be permanently deleted.
chinesesimplified.DeleteUserDataPrompt=是否同时删除 RookieView 的用户数据（配置文件、书签、缓存与日志）？%n%n默认（选“否”）将保留全部用户数据，便于日后重装恢复。%n如果选择“是”，将永久清理 %APPDATA%\RookieView 与 %LOCALAPPDATA%\RookieView 目录。

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; NOTE: portable.flag MUST NOT be installed by the setup package.
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "{#SourceCliExe}"; DestDir: "{app}"; DestName: "rookieview-cli.exe"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\ATTRIBUTION.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\docs\guides\installation-and-data.md"; DestDir: "{app}\docs"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
const
  VcRuntimeKey = 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64';
  VcRedistDownloadUrl = '{#VcRedistUrl}';

var
  ShouldDeleteUserData: Boolean;

function IsVcRedistInstalled(): Boolean;
var
  Installed: Cardinal;
  Major: Cardinal;
begin
  Result := False;
  if RegQueryDWordValue(HKLM64, VcRuntimeKey, 'Installed', Installed) and
     RegQueryDWordValue(HKLM64, VcRuntimeKey, 'Major', Major) then
  begin
    Result := (Installed = 1) and (Major >= 14);
  end;
end;

function InitializeSetup(): Boolean;
var
  ErrorCode: Integer;
  Choice: Integer;
begin
  Result := True;
  if IsVcRedistInstalled() then
    Exit;

  if WizardSilent() then
  begin
    Log('VC++ 2015-2022 x64 Redistributable not detected in HKLM\' + VcRuntimeKey + '; continuing silent install.');
    Exit;
  end;

  Choice := MsgBox(
    CustomMessage('VcRedistPrompt'),
    mbConfirmation,
    MB_YESNO
  );

  if Choice = IDYES then
  begin
    ShellExec('open', VcRedistDownloadUrl, '', '', SW_SHOWNORMAL, ewNoWait, ErrorCode);
    Result := False;
  end;
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  ShouldDeleteUserData := False;
  if SuppressibleMsgBox(CustomMessage('DeleteUserDataPrompt'), mbConfirmation, MB_YESNO, IDNO) = IDYES then
  begin
    ShouldDeleteUserData := True;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  UserDataDir: String;
  LocalDataDir: String;
begin
  if (CurUninstallStep = usPostUninstall) and ShouldDeleteUserData then
  begin
    UserDataDir := ExpandConstant('{userappdata}\RookieView');
    LocalDataDir := ExpandConstant('{localappdata}\RookieView');
    if DirExists(UserDataDir) then
      DelTree(UserDataDir, True, True, True);
    if DirExists(LocalDataDir) then
      DelTree(LocalDataDir, True, True, True);
  end;
end;
