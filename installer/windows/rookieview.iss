; SPDX-License-Identifier: GPL-3.0-only
; RookieView Windows Installer Script (Inno Setup 6)
; Per-User (no UAC) by default; Per-Machine optional via dialog.
; Intentionally DOES NOT create portable.flag so installed and portable copies coexist cleanly.
; Shell integration (Open with/default-app candidates + classic RookieView cascading menu)
; is written only by this installer via [Registry]; the app never writes to the registry
; (read-only queries only: Microsoft HEIF WIC CLSID probe and updater InstallLocation lookup).

#ifndef AppVersion
#define AppVersion "0.5.0"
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

#ifndef SourceCodecHostExe
  #define SourceCodecHostExe "..\..\target\release\rv-codec-host.exe"
#endif

#ifndef SourceLibRawDll
  #define SourceLibRawDll "..\..\target\native-libraw\raw_r.dll"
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
ChangesAssociations=yes
; The app holds the same named mutex for its lifetime and releases it just before launching
; an update installer; Inno waits/asks to close RookieView when another instance still holds it.
AppMutex=RookieViewSingleMutex
CloseApplications=yes
RestartApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesesimplified"; MessagesFile: "languages\ChineseSimplified.isl"

[CustomMessages]
english.VcRedistPrompt=RookieView requires the Microsoft Visual C++ 2015-2022 Redistributable (x64), which was not detected on this system.%n%nSelect Yes to open the official Microsoft download page and exit setup, or No to continue installing anyway.
chinesesimplified.VcRedistPrompt=RookieView 需要 Microsoft Visual C++ 2015-2022 Redistributable (x64) 运行库，当前系统未检测到该组件。%n%n选择“是”将打开微软官方下载页面并退出安装，选择“否”将继续安装。

english.DeleteUserDataPrompt=Do you also want to delete RookieView user data (configuration, bookmarks, cache, and logs)?%n%nBy default (No), all user data is preserved for future reinstalls.%nIf you select Yes, %APPDATA%\RookieView and %LOCALAPPDATA%\RookieView will be permanently deleted.
chinesesimplified.DeleteUserDataPrompt=是否同时删除 RookieView 的用户数据（配置文件、书签、缓存与日志）？%n%n默认（选“否”）将保留全部用户数据，便于日后重装恢复。%n如果选择“是”，将永久清理 %APPDATA%\RookieView 与 %LOCALAPPDATA%\RookieView 目录。

english.ShellIntegrationGroup=RookieView shell integration
chinesesimplified.ShellIntegrationGroup=RookieView 系统集成
english.AssociationsTask=Register RookieView in Open with and default app candidates (does not change current defaults)
chinesesimplified.AssociationsTask=将 RookieView 注册到“打开方式”和默认应用候选（不更改当前默认应用）
english.ContextMenuTask=Add the classic RookieView cascading context menu for images and folders
chinesesimplified.ContextMenuTask=为图片和文件夹添加经典 RookieView 级联右键菜单
english.ApplicationDescription=RookieView image viewer
chinesesimplified.ApplicationDescription=RookieView 图像查看器
english.OpenWithRookieView=Open with RookieView
chinesesimplified.OpenWithRookieView=用 RookieView 打开
english.BrowseFolderInRookieView=Browse folder in RookieView
chinesesimplified.BrowseFolderInRookieView=用 RookieView 浏览文件夹
english.StartSlideshowInRookieView=Start slideshow in RookieView
chinesesimplified.StartSlideshowInRookieView=用 RookieView 幻灯片播放

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "associations"; Description: "{cm:AssociationsTask}"; GroupDescription: "{cm:ShellIntegrationGroup}"
Name: "contextmenu"; Description: "{cm:ContextMenuTask}"; GroupDescription: "{cm:ShellIntegrationGroup}"

[Files]
; NOTE: portable.flag MUST NOT be installed by the setup package.
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "{#SourceCliExe}"; DestDir: "{app}"; DestName: "rookieview-cli.exe"; Flags: ignoreversion
Source: "{#SourceCodecHostExe}"; DestDir: "{app}"; DestName: "rv-codec-host.exe"; Flags: ignoreversion
Source: "{#SourceLibRawDll}"; DestDir: "{app}"; DestName: "raw_r.dll"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\ATTRIBUTION.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\docs\guides\installation-and-data.md"; DestDir: "{app}\docs"; Flags: ignoreversion

[Registry]
; Shell integration (D-03/D-09/D-10/D-11). Only the Inno Setup installer writes these keys;
; the application never writes to the registry, so portable copies stay registry-free.
; HKA resolves to HKCU for the default Per-User install and HKLM for Per-Machine installs.
; Never write a default value for Software\Classes\.<ext>; only OpenWithProgids values below.

; --- Open with / default-app candidate registration (Task: associations) ---
; Application entry: FriendlyAppName, icon, open command, and every supported extension alias.
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".png"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".jpg"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".jpeg"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".jfif"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".bmp"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".webp"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".gif"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".tif"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".tiff"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".ico"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".tga"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".qoi"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".pbm"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".pgm"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".ppm"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".pnm"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".hdr"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".exr"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".dds"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".jxl"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".psd"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".svg"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".jp2"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".j2k"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".j2c"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".pcx"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".avif"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".avifs"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".dng"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".cr2"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".cr3"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".nef"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".nrw"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".arw"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".srf"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".sr2"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".orf"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".rw2"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".raf"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".pef"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".srw"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".3fr"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".erf"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".kdc"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".dcr"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".mrw"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".x3f"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".zip"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".cbz"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".7z"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".cb7"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".tar"; ValueData: ""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\Applications\rookieview.exe\SupportedTypes"; ValueType: string; ValueName: ".tgz"; ValueData: ""; Tasks: associations

; ProgIDs (one per decoded format, named after the canonical extension).
Root: HKA; Subkey: "Software\Classes\RookieView.Image.png"; ValueType: string; ValueName: ""; ValueData: "RookieView PNG image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.png\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.png\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.jpeg"; ValueType: string; ValueName: ""; ValueData: "RookieView JPEG image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.jpeg\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.jpeg\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.bmp"; ValueType: string; ValueName: ""; ValueData: "RookieView BMP image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.bmp\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.bmp\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.webp"; ValueType: string; ValueName: ""; ValueData: "RookieView WebP image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.webp\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.webp\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.gif"; ValueType: string; ValueName: ""; ValueData: "RookieView GIF image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.gif\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.gif\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.tiff"; ValueType: string; ValueName: ""; ValueData: "RookieView TIFF image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.tiff\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.tiff\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.ico"; ValueType: string; ValueName: ""; ValueData: "RookieView ICO image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.ico\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.ico\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.tga"; ValueType: string; ValueName: ""; ValueData: "RookieView TGA image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.tga\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.tga\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.qoi"; ValueType: string; ValueName: ""; ValueData: "RookieView QOI image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.qoi\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.qoi\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.pnm"; ValueType: string; ValueName: ""; ValueData: "RookieView PNM image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.pnm\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.pnm\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.hdr"; ValueType: string; ValueName: ""; ValueData: "RookieView HDR image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.hdr\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.hdr\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.exr"; ValueType: string; ValueName: ""; ValueData: "RookieView EXR image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.exr\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.exr\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.dds"; ValueType: string; ValueName: ""; ValueData: "RookieView DDS image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.dds\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.dds\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.jxl"; ValueType: string; ValueName: ""; ValueData: "RookieView JXL image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.jxl\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.jxl\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.psd"; ValueType: string; ValueName: ""; ValueData: "RookieView PSD image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.psd\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.psd\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.svg"; ValueType: string; ValueName: ""; ValueData: "RookieView SVG image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.svg\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.svg\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.jp2"; ValueType: string; ValueName: ""; ValueData: "RookieView JPEG 2000 image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.jp2\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.jp2\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.pcx"; ValueType: string; ValueName: ""; ValueData: "RookieView PCX image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.pcx\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.pcx\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.avif"; ValueType: string; ValueName: ""; ValueData: "RookieView AVIF image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.avif\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.avif\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.raw"; ValueType: string; ValueName: ""; ValueData: "RookieView Camera RAW image"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.raw\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Image.raw\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations

; Native built-in archive ProgIDs (one per container family; BL-035, ADR-0014 2.3).
Root: HKA; Subkey: "Software\Classes\RookieView.Archive.zip"; ValueType: string; ValueName: ""; ValueData: "RookieView ZIP archive"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Archive.zip\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Archive.zip\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Archive.7z"; ValueType: string; ValueName: ""; ValueData: "RookieView 7Z archive"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Archive.7z\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Archive.7z\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Archive.tar"; ValueType: string; ValueName: ""; ValueData: "RookieView TAR archive"; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Archive.tar\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\Classes\RookieView.Archive.tar\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: associations

; Per-extension OpenWithProgids values (empty data). No .ext default values are touched.
Root: HKA; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.png"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.jpeg"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.jpeg"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.jfif\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.jpeg"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.bmp"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.webp"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.gif"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.tiff"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.tiff"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.ico\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.ico"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.tga\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.tga"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.qoi\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.qoi"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.pbm\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.pnm"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.pgm\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.pnm"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.ppm\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.pnm"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.pnm\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.pnm"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.hdr\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.hdr"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.exr\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.exr"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.dds\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.dds"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.jxl\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.jxl"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.psd\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.psd"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.svg\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.svg"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.jp2\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.jp2"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.j2k\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.jp2"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.j2c\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.jp2"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.pcx\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.pcx"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.avif\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.avif"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.avifs\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.avif"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.dng\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.cr2\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.cr3\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.nef\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.nrw\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.arw\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.srf\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.sr2\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.orf\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.rw2\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.raf\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.pef\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.srw\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.3fr\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.erf\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.kdc\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.dcr\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.mrw\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.x3f\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Image.raw"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.zip\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Archive.zip"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.cbz\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Archive.zip"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.7z\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Archive.7z"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.cb7\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Archive.7z"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.tar\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Archive.tar"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations
Root: HKA; Subkey: "Software\Classes\.tgz\OpenWithProgids"; ValueType: string; ValueName: "RookieView.Archive.tar"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associations

; Registered application capabilities (default-app candidate metadata).
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "RookieView"; ValueData: "Software\RookieView\Capabilities"; Flags: uninsdeletevalue; Tasks: associations
Root: HKA; Subkey: "Software\RookieView"; ValueType: none; Flags: uninsdeletekey; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "RookieView"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{cm:ApplicationDescription}"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\rookieview.exe,0"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".png"; ValueData: "RookieView.Image.png"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpg"; ValueData: "RookieView.Image.jpeg"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpeg"; ValueData: "RookieView.Image.jpeg"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jfif"; ValueData: "RookieView.Image.jpeg"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bmp"; ValueData: "RookieView.Image.bmp"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webp"; ValueData: "RookieView.Image.webp"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gif"; ValueData: "RookieView.Image.gif"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tif"; ValueData: "RookieView.Image.tiff"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tiff"; ValueData: "RookieView.Image.tiff"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ico"; ValueData: "RookieView.Image.ico"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tga"; ValueData: "RookieView.Image.tga"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".qoi"; ValueData: "RookieView.Image.qoi"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pbm"; ValueData: "RookieView.Image.pnm"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pgm"; ValueData: "RookieView.Image.pnm"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ppm"; ValueData: "RookieView.Image.pnm"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pnm"; ValueData: "RookieView.Image.pnm"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".hdr"; ValueData: "RookieView.Image.hdr"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".exr"; ValueData: "RookieView.Image.exr"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dds"; ValueData: "RookieView.Image.dds"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jxl"; ValueData: "RookieView.Image.jxl"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".psd"; ValueData: "RookieView.Image.psd"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".svg"; ValueData: "RookieView.Image.svg"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jp2"; ValueData: "RookieView.Image.jp2"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".j2k"; ValueData: "RookieView.Image.jp2"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".j2c"; ValueData: "RookieView.Image.jp2"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pcx"; ValueData: "RookieView.Image.pcx"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avif"; ValueData: "RookieView.Image.avif"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avifs"; ValueData: "RookieView.Image.avif"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dng"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cr2"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cr3"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".nef"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".nrw"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".arw"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".srf"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".sr2"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".orf"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rw2"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".raf"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pef"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".srw"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3fr"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".erf"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".kdc"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dcr"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mrw"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".x3f"; ValueData: "RookieView.Image.raw"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".zip"; ValueData: "RookieView.Archive.zip"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cbz"; ValueData: "RookieView.Archive.zip"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".7z"; ValueData: "RookieView.Archive.7z"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cb7"; ValueData: "RookieView.Archive.7z"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tar"; ValueData: "RookieView.Archive.tar"; Tasks: associations
Root: HKA; Subkey: "Software\RookieView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tgz"; ValueData: "RookieView.Archive.tar"; Tasks: associations

; --- Classic cascading context menu RookieView > (Task: contextmenu) ---
; Files: Open + Start slideshow actions per supported extension alias (pure registry entries).
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avifs\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avifs\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avifs\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avifs\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avifs\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avifs\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avifs\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu

; Native built-in archives: Open only; never attach slideshow (ADR-0014 2.3).
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.zip\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.zip\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.zip\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.zip\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.zip\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cbz\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cbz\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cbz\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cbz\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cbz\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.7z\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.7z\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.7z\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.7z\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.7z\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cb7\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cb7\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cb7\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cb7\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cb7\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tar\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tar\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tar\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tar\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tar\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tgz\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tgz\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tgz\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tgz\shell\RookieView\shell\open"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tgz\shell\RookieView\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu

; Directories: one implemented Browse action (main.rs opens directory arguments as a folder list).
Root: HKA; Subkey: "Software\Classes\Directory\shell\RookieView"; ValueType: string; ValueName: "MUIVerb"; ValueData: "RookieView"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\RookieView"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\rookieview.exe,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\RookieView"; ValueType: string; ValueName: "SubCommands"; ValueData: ""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\RookieView\shell\browse"; ValueType: string; ValueName: ""; ValueData: "{cm:BrowseFolderInRookieView}"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\RookieView\shell\browse\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" ""%1"""; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\RookieView\shell\slideshow"; ValueType: string; ValueName: ""; ValueData: "{cm:StartSlideshowInRookieView}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\RookieView\shell\slideshow\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rookieview.exe"" --slideshow ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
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
  RelaunchAfterUpdate: Boolean;

function HasCmdParam(const Param: String): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if UpperCase(ParamStr(I)) = UpperCase(Param) then
    begin
      Result := True;
      Exit;
    end;
end;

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
  RelaunchAfterUpdate := HasCmdParam('/RVPOSTUPDATE=1');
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

procedure CurStepChanged(CurStep: TSetupStep);
var
  ErrorCode: Integer;
begin
  if (CurStep = ssPostInstall) and RelaunchAfterUpdate then
  begin
    // In-app silent updates pass /RVPOSTUPDATE=1: relaunch the freshly installed app so it
    // starts with --post-update (and runs What's New plus post-update cleanup).
    ExecAsOriginalUser(
      ExpandConstant('{app}\{#MyAppExeName}'),
      '--post-update',
      ExpandConstant('{app}'),
      SW_SHOWNORMAL,
      False,
      ErrorCode
    );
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
