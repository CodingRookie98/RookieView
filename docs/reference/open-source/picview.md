# PicView — 开源参考档案

> 快照 2026-12-16 · GitHub: https://github.com/Ruben2776/PicView · commit ad601a300a6b06156c6def5610fc7bf230d0cbe1

## 0. 速览

| 字段 | 值 |
|:---|:---|
| 定位 | 现代跨平台图片查看器/漫画阅读器 |
| 语言 / 栈 | C# · .NET 11 · Avalonia · PublishAot · x64/ARM64 · Magick.NET (ImageMagick) |
| 许可证 | GPL-3.0（LICENSE 文本） |
| 规模快照 | 3,931 ★ / 217 fork；5.3.0 · 2026-12-01；最近 push 2026-12-16 |
| HDR | ❌ Issue #310 “Need HDR support” open（2026-02-26 创建，5 评论） |
| 漫画/压缩包 | ✅ CBZ/CBR/CBT/ZIP/RAR/TAR 等（7z/CB7 需系统装 7-Zip/NanaZip/WinRAR） |

## 1. 功能特点

- 动画 WebP/GIF/AVIF、SVG、HEIC、JPEG XL、TIFF、PSD、相机 RAW（CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2）、CBZ/CBR/CBT/ZIP/RAR/TAR 等压缩包。
- 标签页、并排查看、历史、停靠式图库、批量缩放/转换（PNG/JPG/WebP/AVIF/HEIC/JXL）、图像效果、EXIF 编辑、PDF 导出、漫画阅读、MotionPhoto。
- PicView 5.3.0 移除了幻灯片（原报告 Record）。

## 2. 技术实现与可看文件

- 跨平台层：`src/PicView.Avalonia/`（UI）、`src/PicView.Avalonia.Win32/`、`Linux`、`MacOS`；核心 `src/PicView.Core/`、`src/PicView.Core.WindowsNT/`。
- 图像加载：`src/PicView.Avalonia/ImageHandling/GetImage.cs`、`GetOriginalImage.cs`、`ImageOptimizer.cs`、`AvaloniaThumbnailDecoder.cs`；图像解码主力是 **Magick.NET**（AvaloniaMediaImaging），不是 WIC。
- 动画：`src/PicView.Avalonia/AnimatedImage/` 的 `IAnimationDecoder` / `GifAnimationDecoder` / `WebpAnimationDecoder` / `AvifAnimationDecoder` / `FFmpegAvifAnimationDecoder`。
- MotionPhoto：`src/PicView.Avalonia/MotionPhoto/*`、`src/PicView.Core/MotionPhoto/*`。
- 压缩包：`src/PicView.Core/ArchiveHandling/ArchiveExtractionService.cs`、`src/PicView.Core.WindowsNT/FileHandling/ArchiveExtractionHelper.cs`；架构决策文本 `docs/adr/0013-archive-opening-has-one-owner.md`。
- **注意**：`src/PicView.Avalonia/ColorManagement/ColorManager.cs` 是 app 主题颜色（accent/theme），**不是 ICC 色彩管理**→ 不要误引。

## 3. 我们能借鉴什么

| 我们的问题 | 看哪里 | 说明 |
|:---|:---|:---|
| 压缩包读取/漫画阅读 | `ArchiveHandling`、`docs/adr/0013...` | 与 NeeView 互补的第二个实现 |
| 动画/实况照片 | `AnimatedImage/*`、`MotionPhoto/*` | 解码器抽象、MotionPhoto 拆分 |
| 跨平台 Avalonia 工程 | `src/PicView.Avalonia` | 目录拆法、AOT 设置 |
| HDR | —（不能参考） | Issue #310 仍未解决；原报告 explicit: no HDR |

## 4. 限制 / 许可

- GPL-3.0（LICENSE.txt 正文）。**不可直接抄**。
- HDR 不支持（Issue #310 仍 open）；5.3.0 移到幻灯片之外。
- 未在本机运行。

## 5. 关键 URL

- https://github.com/Ruben2776/PicView
- https://github.com/Ruben2776/PicView/issues/310
- https://github.com/Ruben2776/PicView/tree/ad601a300a6b06156c6def5610fc7bf230d0cbe1/src/PicView.Avalonia