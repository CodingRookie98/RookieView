# tev — 开源参考档案（The EDR Viewer）

> 快照 2026-12-16 · GitHub: https://github.com/Tom94/tev · commit cd00ef764981e558033bd77e5aaa0662a926a765

## 0. 速览

| 字段 | 值 |
|:---|:---|
| 定位 | 专业 HDR/EDR 图像查看器（像素级分析工具，不是消费级图库） |
| 语言 / 栈 | C++ · CMake · GLFW + nanogui · OpenGL · xsimd · 大量 imageio loader |
| 许可证 | GPL-3.0 |
| 规模快照 | 1,469 ★ / 125 fork；v2.14.0 · 2026-08-23；最近 push 2026-11-26 |
| 平台 | Windows / Linux / macOS |
| 核心卖点 | “Displays HDR on all operating systems”；精准颜色/ICC/CICP；gain map；多层 EXR；直方图/tonemap/error metrics；IPC 协议 |

## 1. 功能特点

- 支持 EXR、JPEG XL（含 gain map）、JPEG XR、JPEG（含 gain map）、JPEG 2000、PNG/APNG、PFM/PNM、QOI、DDS、KTX/KTX2、WebP、TIFF/DNG、AVIF（含 gain map）、HEIC（二进制版默认关闭）、BMP/ICO/CUR、HDR/GIF/PSD/TGA、RAW、DICOM、FITS。
- 像素级：histogram、tonemap、error metrics、channel/layer 检查、网络 IPC（`--host`）。支持多层/多通道、gain map、动画、metadata（EXIF/XMP）。
- 非消费级：无压缩包、无批量转换、无漫画。

## 2. 技术实现（源码级）

- `src/ImageViewer.cpp::updateColorCapabilities()`：每次窗口改变时用 **`glfwGetWindowTransfer(m_glfw_window)`、`glfwGetWindowPrimaries(...)`、`glfwGetWindowMaxLuminance(...)`** 构造 `ColorSpace { transfer, primaries, maxLuminance }`；macOS 走 10bit-EDR 检查；Windows 使用 GLFW 的 color capability 上报（这是 GLFW 的 color management 扩展/fork）。→ `mSystemColorSpace`。
- `include/tev/Colors.h` / `src/Colors.cpp`：色域转换矩阵 `convertColorspaceMatrix`、`applyTonemap`（Gamma/FalseColor/PositiveNegative）、CICP/ICC 处理（lcms2 cmsHPROFILE...）、`LimitedRange`。
- 图像 loader 独立目录：`src/imageio/*ImageLoader.cpp` 每个格式一个类（`ExrImageLoader`、`JxlImageLoader`、`PngImageLoader`、`JpegTurboImageLoader`、`HeifImageLoader`、`JxrImageLoader`、`DdsImageLoader`、`RawImageLoader`、`HeifImageLoader`、`GainMap.cpp`、`IsoGainMapMetadata.h`...）；`Image` 统一内部 float data。
- `include/tev/UberShader.h`/`src/UberShader.cpp`、`include/tev/ImageCanvas.h`、`ImageViewer.h`：主渲染；`ThreadPool.h`/`Task.h` 多线程加载；`include/tev/imageio/ImageLoader.h` 是可仿的 loader 接口。
- 支持多级/raw 图像；有 `src/Ipc.cpp` 的 TCP 协议（OpenImage/CreateImage/UpdateImage...）。

## 3. 我们能借鉴什么

| 我们的问题 | 看哪里 | 说明 |
|:---|:---|:---|
| P4 HDR 色彩/显示 | `ImageViewer.cpp::updateColorCapabilities`; `Colors.h/colors.cpp` | 跨 OS 的 HDR 能力探测/系统色彩空间；tonemap 数学与色域矩阵 |
| P3 格式 loader 接口 | `include/tev/imageio/*.h`, `src/imageio/*.cpp` | 每格式独立 `ImageLoader` 的接口设计，可抄形不抄码 |
| Gain map | `include/tev/imageio/GainMap.h` `IsoGainMapMetadata.h` | ISO gain map 的解析字段；和 JarkViewer/HDRView 对照 |
| 测试 | 可看 `tests/`（若有） | — |

## 4. 限制与许可

- GPL-3.0 → 只读，不可直接复制。
- UI 是专业工具（控件密集），视觉风格不可直接照搬。
- 未在本机运行。

## 5. 关键 URL

- https://github.com/Tom94/tev
- https://github.com/Tom94/tev/blob/cd00ef764981e558033bd77e5aaa0662a926a765/src/ImageViewer.cpp
- https://github.com/Tom94/tev/blob/cd00ef764981e558033bd77e5aaa0662a926a765/include/tev/Colors.h