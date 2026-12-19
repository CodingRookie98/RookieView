# 开源看图软件技术参考（Open-source competitor reference）

> **文档控制**
> - **文档编号**: REF-ROOKIEVIEW-OPENSOURCE-2026-12-16
> - **版本**: V1.0.0
> - **采集日期**: 2026-12-16（GitHub API / 仓库源码 / README 快照）
> - **范围**: 原《BandiView 功能调研与开源替代评估》（2026-12-12）提到的 7 个开源替代项目
> - **定位**: 参考库（不是需求基线）。BandiView 的需求基线是 [feature-matrix](../bandiview/feature-matrix.md) 与 [对照报告](../../analysis/2026-12-16-bandiview-doc-crosscheck.md)

## 1. 一句话

这 7 个项目覆盖 BandiView 复刻里最难的几类问题：**HDR 显示看 JarkViewer / HDRView / tev，海量格式看 JarkViewer，缓存与 tile 看 ImageGlass，压缩包/漫画看 NeeView / PicView，Windows HDR 的用户设置体验看 Luma**。它们没有一个能当完整替代，但源码可以当“工程参考实现”。

## 2. 总表（2026-12-16 快照）

| 项目 | 仓库 | 语言 / 技术栈 | 许可证 | 星 ★ | 最新 Release | HDR 实际输出 | 压缩包/漫画 | 对我们的参考点 |
|:---|:---|:---|:---:|---:|:---|:---:|:---:|:---|
| **JarkViewer** | github.com/jark006/JarkViewer | C++ · Win32 · D3D11 · ImGui · OpenCV · 多编解码库 | GPL-3.0 | 1,474 | v2.1 · 2026-12-13 | ✅ 真 HDR（默认开） | ❌ | **HDR 显示链的第一参考**（D3D11 R16G16B16A16_FLOAT scRGB） + 格式覆盖 + 编辑/批处理 |
| **PicView** | github.com/Ruben2776/PicView | C# · .NET 11 · Avalonia · Magick.NET | GPL-3.0 | 3,931 | 5.3.0 · 2026-12-01 | ❌（Issue #310 开放） | ✅ CBZ/CBR/ZIP/RAR 等 | 压缩包/漫画、动画解码、Avalonia 跨平台组织 |
| **NeeView** | github.com/neelabo/NeeView | C# · .NET 10 · WPF · Win32 | MIT | 1,140 | 46.3 · 2026-08-09 | ❌ | ✅ ZIP/RAR/7Z/CBR/CBZ/CB7 + 递归 + PDF | **压缩包/翻书阅读的架构参考**（Archiver、预提取、Susie 插件） |
| **ImageGlass** | github.com/d2phap/ImageGlass | C# · .NET 11 · Avalonia · SkiaSharp | Classic GPLv3；Pro 商业 | 15,303 | 10.0.6.906 · 2026-09-05 | ⚠️ 仅 HDR→SDR Tone Mapping | ❌（Issue #254 开放） | **MipmapTileCache 512px tile/LRU**；HDR tone mapping 算法 |
| **tev** | github.com/Tom94/tev | C++ · GLFW · nanogui · OpenGL · xsimd | GPL-3.0 | 1,469 | v2.14.0 · 2026-08-23 | ✅ 全平台 EDR | ❌ | 专业 HDR 色彩数学、gain map、逐通道/多层、HTONEMAP |
| **HDRView** | github.com/wkjarosz/hdrview | C++ · GLFW fork · OpenGL · CMake | BSD-3-Clause | 458 | v3.1.0 · 2026-10-26 | ✅ Windows Advanced Color | ❌ | **Windows Advanced Color 的显示余量读取（DXGI）**、ICC/CICP、gain map、dithering；许可证最可借鉴 |
| **Luma HDR Photo Viewer** | github.com/lueluelue12138/luma-hdr-photo-viewer | C# · WinUI 3 · .NET 8 · C++/DX11 native | MIT | 10 | v0.1.32 · 2026-10-20 | ✅ 原生 HDR（HEIC 增益图/JXR） | ❌ | Windows HDR 设置/校准 UX、WIC HEIF 扩展、RTX HDR 接入（早期项目，只做参考） |

> 星/Release 为 2026-12-16 GitHub API 快照（与 12-12 原报告的 1.4k/2.0 等数字有更新）。许可证以仓库 LICENSE/README 为准：ImageGlass “Classic” GPLv3、Pro 为商业授权；PicView LICENSE 文本 GPLv3（GitHub API 的 license 字段返回 NOASSERTION）。

## 3. 按工程难题查代码（先看这张）

| 我们的难题 | 首选 | 第二参考 | 具体入口 |
|:---|:---|:---|:---|
| **HDR10 输出 / Windows HDR 交换链** | JarkViewer | HDRView、tev | Jark: `JarkViewer/src/D3D11App.cpp`（HDR 交换链切换，`SetColorSpace1`、`DisplayConfigGetDeviceInfo GET_SDR_WHITE_LEVEL`、headroom）、`GpuCanvasRenderer.cpp`（HdrParams HLSL）、`HdrImage.h`（HdrKind/GainMapMetadata）；HDRView: `src/display_colorspace.cpp`（DXGI 余量/QueryDisplayConfig）；tev: `src/ImageViewer.cpp::updateColorCapabilities`（glfwGetWindowTransfer/Primaries/MaxLuminance） |
| HDR 文件格式/gain map 解析 | JarkViewer | HDRView、tev | Jark `HdrImage.h/HdrImage.cpp`（Adobe hdrgm XMP、ISO 21496-1 APP2、Ultra HDR JPEG MPF/GContainer）；tev `include/tev/imageio/GainMap.h` `IsoGainMapMetadata.h`；HDRView `src/imageio/uhdr.cpp` `hdr_metadata.cpp` |
| ICC/CICP/色彩空间 | JarkViewer | HDRView、tev | Jark `ColorManager.cpp`（lcms2、Exiv2 读 ICC、computeIccToRec709Matrix）；HDRView `src/colorspace.cpp` `src/imageio/icc.cpp`；tev `Colors.cpp` |
| 大图 tile / mip / LRU 缓存 | ImageGlass | JarkViewer | ImageGlass `source/ImageGlass.Lib/UI/Viewer/Renderer/MipmapTileCache.cs`（TILE_SIZE=512, MAX_CACHED_TILES=100, MAX_MIP_LEVEL=6）、`PhotoRenderer.cs`；Jark `HdrImageData.displayPyramid` / `ImageAssetCache` |
| HDR→SDR tone mapping（屏幕不支持 HDR 时） | ImageGlass `HdrToneMapper.cs` | HDRView 的 BT.2390 rolloff + dithering | ImageGlass `HdrToneMappingMode`（BT.2408 / Reinhard / ACES / None），按内容类型用 per-channel 或 luminance-based；HDRView 有 blue-noise dithering/假色/高光警告 |
| 压缩包/漫画、递归压缩包 | NeeView | PicView | NeeView `NeeView/Archiver/Archive.cs`（abstract Archive, ArchiveManager, ArchivePreExtractor, ArchiveCache …）、`Book/Book.cs`；PicView `src/PicView.Core/ArchiveHandling/ArchiveExtractionService.cs`、`docs/adr/0013-archive-opening-has-one-owner.md` |
| 动画 / 实况照片 | PicView | JarkViewer | PicView `src/PicView.Avalonia/AnimatedImage/*`、`MotionPhoto/*`；Jark `MediaDecoder`/`videoDecoder` |
| Windows Shell 缩略图扩展 | JarkViewer | — | `JarkThumbnailProvider/src/ThumbDecoders.cpp` 是 `JarkThumbnailProvider.dll` 同名 COM 组件；可对照 `IThumbnailProvider` 的进程边界/注册实现 |
| PSD / CLIP 类专业格式 | JarkViewer | — | Jark `PsdDecoder.cpp`、`include/psdsdk/*`（Photoshop PSD SDK）；`AdditionalImageFormats.cpp`（多格式） |
| 压缩包内翻页/书籍式阅读 UI | NeeView | — | NeeView/Book、BookPageLoader、BookHub；Facing/Loupe/Fast/全屏 |

## 4. 许可再提醒（工程决策）

| 许可 | 项目 | 可借鉴方式（工程口径，非法律意见） |
|:---|:---|:---|
| GPL-3.0 | JarkViewer、PicView、ImageGlass Classic、tev | 可以把源码当**阅读/算法参考**照着重写；不要直接 copy 进我们自有代码（GPL 的传染性）。如要复用代码，先走法务/许可评审。 |
| MIT | NeeView、Luma | 可复用代码但要保留版权/许可声明；它们主体是 C# 代码，参考设计即可。 |
| BSD-3-Clause | HDRView | 可复用算法/代码（保留版权）；最值得“参考实现可沾”的 HDR 参考。 |

## 5. 文件导航

- [jarkviewer.md](./jarkviewer.md) — 详细档案（首要参考）
- [hdrview.md](./hdrview.md) — 详细档案（Windows HDR 显示参考、BSD）
- [tev.md](./tev.md) — 详细档案（专业 HDR 色彩）
- [imageglass.md](./imageglass.md) — 详细档案（tile cache / tone mapper）
- [neeview.md](./neeview.md) — 详细档案（压缩包/漫画）
- [picview.md](./picview.md) — 详细档案（压缩包/动画）
- [luma-hdr-photo-viewer.md](./luma-hdr-photo-viewer.md) — 详细档案（HDR UX，早期）
- [hdr-display-notes.md](./hdr-display-notes.md) — **HDR 显示实现专题笔记**（遇到 HDR 显示/色彩管理问题时看这个）
- [2026-12-16-open-source-projects.csv](./2026-12-16-open-source-projects.csv) — 机读总表

## 6. 快照与取证

数据获取：GitHub REST API repo/release、`git/trees/<branch>?recursive=1`、raw 文件；日期 2026-12-16。主仓库 commit：JarkViewer `afd6753c…`；PicView `ad601a30…`；NeeView `686a4336…`；ImageGlass `3e9fe725…`；tev `cd00ef76…`；HDRView `0cb05603…`；Luma `6e44310b…`。逐项目 page 内有完整 URL 与关键文件路径。

**证据等级**：源码文件名/片段 = 我们直接读取；星数/release = API 快照；是否已经支持 = README/issue 所载状态；未在本机跑。**不要直接复制代码**，见 §4。
