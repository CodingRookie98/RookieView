# JarkViewer — 开源参考档案

> 快照 2026-12-16 · GitHub: https://github.com/jark006/JarkViewer · commit afd6753c415e636e61ecc34a19acf2a3399307b4

## 0. 速览

| 字段 | 值 |
|:---|:---|
| 定位 | 原生 Windows 看图软件（BandiView 最接近的单款替代） |
| 语言 / 栈 | C++（Win32）· Direct3D 11 · ImGui（vendor/imgui）· OpenCV（cv::Mat）· 大量内嵌编解码库 |
| 许可证 | **GPL-3.0**（注意：只可读思路，不可直接复制进非 GPL 项目） |
| 规模快照 | 1,474 ★ / 62 fork；v2.1 · 2026-12-13；最近 push 2026-12-15；创建 2023-10-24 |
| 平台 | Windows 10/11 x64 |
| 核心卖点 | HDR 显示默认开启；AVIF/HEIC/JXL/RAW/实况照片；多图对比；编辑标注；批量转换；视频/音频播放 |

## 1. 功能特点（与我们相关的）

- **HDR（最强参考点）**：默认开启，可关；支持 Ultra HDR JPEG、PQ 编码的 PNG/AVIF/HEIC/JPEG XL/TIFF 静态图，以及线性 Radiance HDR/OpenEXR。
- **格式覆盖**：JPEG/PNG/WebP、HEIC/AVIF/JPEG XL、相机 RAW、动画与实况照片（详见原调研报告）。
- **色彩**：ICC 色彩管理、EXIF、AI 生图提示词/ComfyUI 工作流。
- **其他**：缩放/旋转/1:1、缩略图带/鸟瞰图、多图对比（最多 4 张）、编辑标注、批量转换、视频/音频播放。
- **没有**：压缩包直读、Webtoon 纵向模式、CLIP STUDIO PAINT。→ 不能当全功能替代，但 HDR/日常看图/编辑最好。

## 2. 技术实现（源码级，能直接查的）

- **目录**：`JarkViewer/src/` 约 45 个 .cpp：`D3D11App.cpp`（设备+交换链+窗口）、`GpuCanvasRenderer.cpp`（GPU 画布）、`HdrImage.cpp`、`ColorManager.cpp`、`CanvasRenderer.cpp`、`PsdDecoder.cpp`、`ImageAssetCache.cpp` / `PackedImage.h`、`ImageAnnotator.cpp`、`BatchProcessor.cpp` 等；`JarkViewer/include/` 含 `HdrImage.h`、`GpuCanvasRenderer.h`、`ColorManager.h`、`D3D11App.h`；`JarkThumbnailProvider/` 是 Explorer 缩略图 COM DLL。
- **渲染方式**：不是 GDI 位图，而是 D3D11 全 GPU 画布。`GpuCanvasRenderer` 的 HLSL 里定义了 `cbuffer HdrParams`：`gainMapMin/gainMapMax/gainMapGamma`、`offsetSdr/offsetHdr`、`colorMatrix0..2`（w = displayHeadroom）、`hdrMode`（0=SDR, 1=GainMap, 2=LinearFloat, 3=PQ）。源码直接有 Lanczos2、mip-linear、point 三种采样。
- **HDR 显示链（关键文件）**：`JarkViewer/src/D3D11App.cpp` 的 HDR 交换链切换：先 `IDXGISwapChain3::CheckColorSpaceSupport` 查支持，再 `SetColorSpace1(targetColorSpace)`；成功日志写 **“HDR 交换链切换：R16G16B16A16_FLOAT scRGB (max=… nits, sdrWhite=… nits, headroom=…x)”**。它用 `DisplayConfigGetDeviceInfo(DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL)` 读 SDR white（`SDRWhiteLevel/1000*80` 得 nits）；用显示器的 `maxLuminance` / `sdrWhiteLevel` 算 `headroom`。
- **HDR 数据模型**：`HdrImage.h` 的 `enum class HdrKind { None, GainMap, LinearFloat, Pq }`；`HdrImageData { baseImage, gainMap, gainMapMetadata, displayPyramid, baseToRec709, description }`；`GainMapMetadata`（增益图元数据）字段（`gainMapMin/Max/gamma/offset/hdrCapacityMin/Max/baseRenditionIsHdr`）。`parseAdobeGainMapXmp`（Adobe hdrgm XMP）、`parseIso21496GainMap`（ISO 21496-1 APP2）、`computeIccToRec709Matrix` 都在 `HdrImage.h` 声明。
- **ICC**：`ColorManager.cpp` 用 **lcms2** + **Exiv2** 读嵌入 ICC；有 `CmsProfile`/`CmsTransform` RAII 封装，`computeIccToRec709Matrix` 从 ICC 算线性原色→Rec.709 矩阵。
- **大图/缓存**：`HdrImageData.displayPyramid` 是预生成的金字塔（每级 `cv::Mat`）；`ImageAssetCache`、`PackedImage`、`ImageDatabase` 管理缓存。`GpuCanvasRenderer::setImage` 说明“源像素常驻 GPU，视图变化只更新常量，不重传窗口画布”。
- **第三方库证据**（include 目录名）：aom、avif、dav1d、exiv2、ffmpeg、jxl、libde265、libheif、libraw、libwebp2、libyuv、minizip、opencv2、psdsdk、lcms2、libjpeg/...；**有 DirectXTex**（`include/DirectXTex.h`）、`lunasvg`（`lunasvg.h`）、stb。

## 3. 我们能借鉴什么（按我们评估的问题编号）

| 我们的问题 | 看 JarkViewer 的哪里 | 说明 |
|:---|:---|:---|
| P0 S-04 / P4 HDR10 | `D3D11App.cpp` HDR 交换链；`GpuCanvasRenderer.cpp` HdrParams；`HdrImage.h` | 这是一套**完整可运行**的 D3D11 HDR 路径（Windows-only），我们 `rv-viewport` 可以按它的步骤在 D3D12/wgpu 重写：检测 headroom → 建 FP16 scRGB 交换链 → 着色器线性化+gain map；参考 headroom 的计算。 |
| HDR 格式/增益图 | `HdrImage.h` `HdrImage.cpp` | Adobe hdrgm XMP / ISO 21496-1 / Ultra HDR JPEG 的解析字段清单 |
| ICC | `ColorManager.cpp` | lcms2 的调用序列、从 ICC 算 RGB→Rec.709 矩阵 |
| 大图金字塔 | `HdrImageData.displayPyramid`、`ImageAssetCache` | 可参考金字塔级数/内存（但不如 ImageGlass 的 MipmapTileCache 详细） |
| Shell 缩略图 | `JarkThumbnailProvider/src/ThumbDecoders.cpp` | 最小 Explorer 缩略图 COM 扩展样本 |
| 普通解码 | `DecodeProbe.cpp`、`FormatSniffer.cpp`、`AdditionalImageFormats.cpp` | 格式探测/探测顺序 |

## 4. 限制与许可

- **GPL-3.0**：仅作阅读/算法参考，不要 copy code；需要复用请先走许可评审（见 [README](./README.md) §4）。
- 体量大（repo size 约 580,519 KB，vendored 大量库）；不是设计干净的学习项目。
- 没有压缩包/Webtoon/CLIP；没有覆盖 BandiView 的全部功能。
- 本项目未在本机编译运行 JarkViewer；以上来自 2026-12-16 源码快照静态阅读。

## 5. 关键 URL

- https://github.com/jark006/JarkViewer
- https://github.com/jark006/JarkViewer/tree/afd6753c415e636e61ecc34a19acf2a3399307b4/JarkViewer/src
- https://github.com/jark006/JarkViewer/blob/afd6753c415e636e61ecc34a19acf2a3399307b4/JarkViewer/src/D3D11App.cpp
- https://github.com/jark006/JarkViewer/blob/afd6753c415e636e61ecc34a19acf2a3399307b4/JarkViewer/src/GpuCanvasRenderer.cpp
- https://github.com/jark006/JarkViewer/blob/afd6753c415e636e61ecc34a19acf2a3399307b4/JarkViewer/include/HdrImage.h