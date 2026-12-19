# NeeView — 开源参考档案

> 快照 2026-12-16 · GitHub: https://github.com/neelabo/NeeView · commit 686a43362dc4b3c9f2ea014240dbba2d0e9fbcaa

## 0. 速览

| 字段 | 值 |
|:---|:---|
| 定位 | “把文件夹和压缩包里的图片当书来翻”的 Windows 图片查看器/漫画阅读器 |
| 语言 / 栈 | C# · .NET 10 · WPF（net10.0-windows, x64）· CommunityToolkit.Mvvm · PDFium · SharpVectors · PhotoSauce.MagicScaler |
| 许可证 | **MIT**（对我们最可复用的代码许可之一） |
| 规模快照 | 1,140 ★ / 65 fork；46.3 · 2026-08-09；最近 push 2026-08-09 |
| HDR | ❌ 官方功能页未列出（无 HDR 管线） |
| 核心卖点 | 压缩包/PDF/视频、递归压缩包、翻书式阅读、双页、放大镜、全屏、幻灯片、鼠标手势、Susie 插件 |

## 1. 功能特点

- 支持 bmp/jpg/gif/tiff/png/webp/ico/WIC；ZIP/RAR/7Z/LZH/CBR/CBZ/CB7 递归压缩包；PDF；视频；翻书式/Facing/Loupe；脚本扩展命令；Susie plugin；触控/手势/键位自定义。
- 设计目标：书页式浏览（Book/BookSource/BookPageLoader 等）。

## 2. 技术实现与可看文件

- **压缩包子系统（主参考）**：`NeeView/Archiver/Archive.cs`（abstract `Archive`；`ArchiveTemporary`、`ArchivePreExtractor`、`ArchiveEntryTree`、`ArchiveCache`、`ArchiveEntryExtractor`）；`ArchiveManager.cs` 的 `ArchiveType`: `SevenZipArchive`、`ZipArchive`、`PdfArchive`、`MediaArchive`、`SusieArchive`、`PlaylistArchive`；`ArchiveEntry.cs`、`ArchivePreExtractor.cs`（预提取）。
- 书籍模型：`NeeView/Book/Book.cs`、`BookSource`、`BookPageLoader`、`BookHub`、`BookOperation`、`BookHistory`。加载模型和 UI 分离。
- **Susie 插件**：`NeeView.Susie` + `NeeView.Susie.Server` 是独立进程/JSON-RPC-style 桥（`SusiePluginServer.cs`、`SusiePluginRemote.cs`、`SusiePluginApi.cs`）→ 给旧图片/归档插件做进程隔离的架构样本。
- 依赖示例：PDFiumViewer.Updated、PhotoSauce.MagicScaler（缩放）、SharpVectors（SVG）、MetadataExtractor、System.Data.SQLite.Core、VirtualizingWrapPanel、Microsoft.Windows.CsWin32。
- `NeeView.Interop` 为 Win32 interop 项目。

## 3. 我们能借鉴什么

| 我们的问题 | 看哪里 | 说明 |
|:---|:---|:---|
| 压缩包/递归/预提取/缓存 | `NeeView/Archiver/*` | 唯一一个把归档层做得最系统的开源样本；NeeView 只读/翻书场景与我们 P5 完全一致 |
| 压缩包内翻页/书籍式 UI | `NeeView/Book/*`、`BookPageLoader` | Book 页面模型；翻页缓存 |
| Susie 插件进程隔离 | `NeeView.Susie.Server` | 老插件（进程外）通信的架构可参考对我们“恶意解码器用 out-of-proc host”的方案 |
| 设置/命令架构 | `NeeView/Command/`、`Config/` | 可大概看看 |

## 4. 限制 / 许可

- 只能做压缩包阅读参考；**无 HDR**，不要用它的显示管线。
- 图片格式只有常见格式（bmp/jpg/gif/tiff/png/webp/ico/WIC）。
- MIT：可复用代码 but preserve notice；未在本机运行。

## 5. 关键 URL

- https://github.com/neelabo/NeeView
- https://github.com/neelabo/NeeView/blob/686a43362dc4b3c9f2ea014240dbba2d0e9fbcaa/NeeView/Archiver/Archive.cs
- https://github.com/neelabo/NeeView/blob/686a43362dc4b3c9f2ea014240dbba2d0e9fbcaa/NeeView/Archiver/ArchiveManager.cs