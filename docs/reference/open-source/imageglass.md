# ImageGlass — 开源参考档案

> 快照 2026-12-16 · GitHub: https://github.com/d2phap/ImageGlass · commit 3e9fe72504852f5c114c5121a3119be29a7f4316

## 0. 速览

| 字段 | 值 |
|:---|:---|
| 定位 | 跨平台现代图片查看器（90+ 格式） |
| 语言 / 栈 | C# · .NET 11 · Avalonia · SkiaSharp · PublishAot · x64/ARM64 |
| 许可证 | **Classic: GPLv3**；Pro 为商业授权/另售（README 定价页）；LICENSE 文件是 GPLv3 |
| 规模快照 | 15,303 ★ / 783 fork；10.0.6.906 · 2026-09-05；最近 push 2026-12-14 |
| HDR | ⚠️ 仅 **HDR→SDR Tone Mapping**，不是 HDR10 真输出（官方措辞，原报告已指出） |
| 压缩包 | ❌ Issue #254（2017-11-08 开）仍 open（milestone v10.2） |

## 1. 功能特点

- 90+ 格式；硬件感知 smart cache；Turbo mode；幻灯片；原生 SVG 渲染；动画 GIF/WEBP/SVG；color management + basic HDR support；tool bar、裁剪、缩放、无损压缩等。
- v10 source 位置：`source/ImageGlass.Lib/`、`source/ImageGlass.Win32/`、`source/ImageGlass.Linux/`、`source/ImageGlass.Mac/`。

## 2. 技术实现（源码级，最适合我们的两处）

### 2.1 HDR→SDR tone mapping（不是真 HDR 输出）

- 文件：`source/ImageGlass.Lib/Common/Photoing/Codecs/SkiaCodecs/HdrToneMapper.cs`（约 35 KB）。类注释明确：*Tone-maps HDR images to SDR sRGB for display on standard monitors.* 两种策略：
  - **Per-channel**：for linear sRGB-primaries content（EXR、Radiance HDR、scRGB）——避免 sRGB 空间溢出（skyblue tint/wash-out）。
  - **Luminance-based**：for wide-gamut PQ/HLG content（JXL、AVIF、HEIF）——保 channel ratios 供 Rec.2020→sRGB gamut matrix。
- 选项在 `HdrToneMappingOptions.cs`：`HdrToneMappingMode` = **BT.2408**（default） / Reinhard / ACES / None（pass-through），`Exposure`（EV）、reference white override 等。
- 相关：`DisplayColorPass.cs`、`PhotoColorProfile.cs`、`Win32ColorProfileProvider.cs`、`PhotoRenderer.cs`。
- 用途：screen 不支持 HDR 时做 SDR 显示；也是 BandiView“HDR 图像在 SDR 显示”的参考算法。**不**是 HDR10 输出路径。

### 2.2 MipmapTileCache（大图 tile 的现成设计）

- 文件：`source/ImageGlass.Lib/UI/Viewer/Renderer/MipmapTileCache.cs`。类注释：*A tiled mipmap cache for rendering large images efficiently*，downscaled proxy 先显示；按需抽取 tile 并按 LRU 淘汰。
- 常量（自源码）：`TILE_SIZE = 512`、`MAX_CACHED_TILES = 100`、`MAX_MIP_LEVEL = 6`。注释：每级 mip 一个 tile 覆盖 `TILE_SIZE << mipLevel` 源像素、总是输出 `TILE_SIZE × TILE_SIZE`，可让不同 zoom 的可见 tile 数基本恒定（1920×1080 约 12 个）。**动画图像不用该 cache**。
- 同目录：`PhotoRenderer.cs`、`DisplayColorPass.cs`、`ViewerControl_Render.cs`。

## 3. 我们能借鉴什么

| 我们的问题 | 看哪里 | 说明 |
|:---|:---|:---|
| 大图 tile/mip/LRU | `MipmapTileCache.cs` | 直接照这个参数/思路做我们的 tile 缓存：512 tile、100 cache、6 mip |
| HDR→SDR tone mapping | `HdrToneMapper.cs`、`HdrToneMappingOptions.cs` | 两种内容类型的算法分派；BT.2408/Reinhard/ACES 可选；只做 SDR 时参考 |
| ICC Profile | `PhotoColorProfile.cs`、`Win32ColorProfileProvider.cs` | 读 ICC 元数据、Windows 色管 |
| 架构 | source/ImageGlass.Lib + platform projects | Avalonia 跨平台工程结构参考 |

## 4. 限制 / 注意

- 曾常说 ImageGlass 有 HDR：其 10 Beta 的 HDR 是 Tone Mapping，**不等同** BandiView Pro 的 HDR10 输出（原报告主要 counterevidence）。
- Issue #2148 “Lack of HDR Support in ImageGlass” 已 closed completed（2026-06-05）——之后有的是 tone mapping，不是 HDR10 输出。
- Classic GPLv3；Pro 商业授权，别照搬 pro 文件。未在本机运行。

## 5. 关键 URL

- https://github.com/d2phap/ImageGlass
- https://github.com/d2phap/ImageGlass/blob/3e9fe72504852f5c114c5121a3119be29a7f4316/source/ImageGlass.Lib/Common/Photoing/Codecs/SkiaCodecs/HdrToneMapper.cs
- https://github.com/d2phap/ImageGlass/blob/3e9fe72504852f5c114c5121a3119be29a7f4316/source/ImageGlass.Lib/UI/Viewer/Renderer/MipmapTileCache.cs