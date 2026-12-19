# Luma HDR Photo Viewer — 开源参考档案

> 快照 2026-12-16 · GitHub: https://github.com/lueluelue12138/luma-hdr-photo-viewer · commit 6e44310b9fb650b9d9eb5ff1938a6039e1dc8b6e

## 0. 速览

| 字段 | 值 |
|:---|:---|
| 定位 | Windows 11 原生 HDR 照片查看器（早期项目，小规模） |
| 语言 / 栈 | C# · WinUI 3 · .NET 8 · C++ native (`Luma.Native.dll`) · Direct3D 11 / FP16 |
| 许可证 | MIT（原创）；NVIDIA SDK/运行库为 NVIDIA 授权（不在 MIT 内） |
| 规模快照 | 10 ★ / 0 fork；v0.1.32 · 2026-10-20；最近 push 2026-10-29；创建 2026-10-13 |
| 平台 | Windows 11 x64 only（README） |
| HDR | ✅ 原生 HDR：iPhone HEIC 的 Apple/ISO 增益图、PQ HEIC；Android Ultra HDR/ISO/Apple 增益图 JPEG；线性 scRGB JPEG XR (JXR/WDP/HDP)。RTX Video HDR 用于 SDR 照片增强（需 RTX + NVIDIA SDK） |

## 1. 功能 / 支持范围（README）

- 普通：JPEG、PNG、BMP、GIF、TIFF、ICO。
- 原生 HDR：上述手机增益图 + PQ HEIC + scRGB JXR；**暂不支持 AVIF HDR、JPEG XL、OpenEXR、RAW、GIF 动画、原生 HDR 动态视频、.livp**；HLG HEIC 未验证；GIF/多页 TIFF 只显示第一帧。
- 实况/动态照片：iPhone HEIC+MOV、Google/Pixel/Samsung/Xiaomi；视频 Windows Media；RTX VSR。
- UX：WinUI 3、浅深主题、悬浮毛玻璃、相册、搜索、收藏、最近、EXIF 信息；HDR 设置页、Windows HDR 校准入口、屏幕峰值读数；按住空格对比 SDR 底图。

## 2. 技术实现（可参考的细节）

- `docs/HDR-FORMATS.md` & `docs/HDR-SETUP.md`：很细的 Windows HDR 用户前置条件（Windows HDR 设置/校准、Windows 报告的峰值是“报告”不是实测）、HEIC 依赖 Windows HEIF+HEVC 图像扩展；WIC `GUID_WICPixelFormat8bppGain`、`tmap`/`dimg` 关系；FP16/scRGB 显示；`Luma Absolute HDR v1` 标记。
- `src/Luma.App/NativeRenderer.cs`：`DllImport("Luma.Native.dll")` native API，`RenderStatus` 里直接有 `HdrActive, Fp16, NativeHdr, MaxNits, SdrWhite, HdrEffective, VsrEffective` —— 可以看到它怎么把 DisplayConfig/DXGI 的显示状态入 UI。
- `src/Luma.App/RenderDeviceCache.cs`、`HdrSetup.cs`、`HdrFormatVerification.cs`、`src/Shared/AbsoluteHdr.h`。
- 构建：VS C++ x64、CMake、.NET8；`scripts/Build-HdrCodecs.ps1`；NVIDIA 组件不随公开源码。

## 3. 我们能借鉴什么

| 我们的问题 | 看哪里 | 说明 |
|:---|:---|:---|
| Windows HDR 用户设置/检查表 | `docs/HDR-SETUP.md` | 可做我们 HDR 设置的文案/UX 检查项（Windows HDR 开关、校准 App、亮度含义） |
| HEIC 增益图/WIC 通路 | `docs/HDR-FORMATS.md` | Windows HEIF 扩展 + WIC gain map 像素格式；但不适合作为主实现（依赖用户安装扩） |
| HDR 状态入 UI | `NativeRenderer.cs` `RenderStatus` | 显示状态字段设计 |
| RTX HDR 集成 | README / `external/nvidia` | 仅参考，不作为我们范围（不属于 BandiView 功能） |

## 4. 限制 / 注意

- 只有 10 star，早期项目（创建 2026-10-13），不能当主替代；只取它的 HDR 文档和显示状态设计。
- 许可证 MIT 对原创；NVIDIA 部分不适用；未在本机运行。

## 5. 关键 URL

- https://github.com/lueluelue12138/luma-hdr-photo-viewer
- https://github.com/lueluelue12138/luma-hdr-photo-viewer/blob/main/docs/HDR-FORMATS.md
- https://github.com/lueluelue12138/luma-hdr-photo-viewer/blob/main/docs/HDR-SETUP.md
- https://github.com/lueluelue12138/luma-hdr-photo-viewer/blob/main/src/Luma.App/NativeRenderer.cs