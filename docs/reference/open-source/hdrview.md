# HDRView — 开源参考档案

> 快照 2026-12-16 · GitHub: https://github.com/wkjarosz/hdrview · commit 0cb05603e7b526d00e531fe4bc9a290170e7c02a

## 0. 速览

| 字段 | 值 |
|:---|:---|
| 定位 | 研究型 HDR 图像查看/对比工具（不是日常图库） |
| 语言 / 栈 | C++；CMake；GLFW fork + hello_imgui + OpenGL；也支持 macOS Metal；Web 版 |
| 许可证 | **BSD-3-Clause**（最宽松，可直接借鉴算法） |
| 规模快照 | 458 ★ / 26 fork；v3.1.0 · 2026-10-26；最近 push 2026-12-03；创建 2021-04-23 |
| 平台 | macOS / Linux / Windows；Windows 通过 **Advanced Color** 读显示 headroom |
| 核心卖点 | True HDR output、ICC/CICP/gain map 全解析、假色/直方图/对比/像素探针/高精度 dithering |

## 1. 功能特点

- **True HDR 输出**（README 表格）：macOS EDR `RGBA16Float` extended-sRGB Metal layer；**Windows Advanced Color，display headroom 从 DXGI 读取**；Linux Wayland `wp_color_manager_v1`；Linux X11/Web → SDR。
- 色彩：嵌入 ICC via Little-CMS、CICP code points（PNG `cICP`、ICC `cicp` tag）、多种 gain map（JPEG/HEIC/AVIF/JPEG XL/UltraHDR，ISO 21496-1/Adobe/Apple）、15 gamuts、23 illuminants、12 transfer functions、4 chromatic adaptation。
- 检查：曝光/黑位/gamma live、17 colormaps 假色、**蓝噪声 dithering**、BT.2390 高光 rolloff（按 headroom）、高光/阴影 clip warning、0:1 to 512:1 zoom、像素网格/读数、直方图、统计、annotations、comparisons。
- HDR 源格式：UltraHDR JPEG、JPEG/HEIC/AVIF/JXL gain map、PNG cICP、TIFF、JPEG 2000、EXR/PFM、PSD、RAW 等。

## 2. 技术实现（看代码的入口）

- `src/display_colorspace.cpp`：**Windows 关键** `#if _WIN32` 分支：用 `QueryDisplayConfig` 走 every display path 读 **SDR white level**，用 DXGI adapter/output enumeration 读 **Ceiling**（headroom）；结果短缓存（“持续跟随 SDR content brightness slider”），注释说不能每帧 Query。文件名直指 display color space。
- `src/colorspace.cpp` / `src/colorspace.h`：所有色彩转换；`src/imageio/icc.cpp`、`src/imageio/hdr_metadata.cpp`、`src/imageio/uhdr.cpp`（UltraHDR）、`src/imageio/ihdr` 等。`src/colormap.cpp` 假色；`assets/shaders/colorpass.sglsl` 颜色着色器；`src/renderpass.h` / `renderpass_gl.cpp` / `renderpass_metal.mm`。
- `src/display_colorspace.h`、`src/display_colorspace.cpp`：**“从 HDR-enabling GLFW fork 的报告翻译到内部结构”**，`#if defined(GLFW_FLOATBUFFER)` 有编译保护 → 对普通 GLFW 编译自动退 SDR；用 `glfwGetWindowTransfer/Primaries/MaxLuminance`（同 tev）。
- 有 `tests/test_colorspace.cpp`、`tests/test_icc_cicp.cpp`、`tests/test_hdr_metadata.cpp` 等单测可当公式金标准。
- 架构：`hello_imgui` + GLFW；渲染 pass OpenGL / Metal；`src/edit/*` 以及 `src/clipboard`, `src/ipc`。

## 3. 我们能借鉴什么

| 我们的问题 | 看哪里 | 说明 |
|:---|:---|:---|
| P4 HDR 显示 headroom | `src/display_colorspace.cpp` | Windows Advanced Color 的 query → SDR white + headroom 完整流程，且已绕过每帧 Query 的性能坑 |
| P4 色彩管理 | `src/colorspace.cpp`, `src/imageio/icc.cpp` | ICC+CICP；gain map；transfer function |
| P4 色调映射/显示细节 | `src/colorspace.cpp`, `assets/shaders/colorpass.sglsl` | BT.2390、blue-noise dithering；高光 clip warning |
| 测试基准 | `tests/test_colorspace.cpp`, `tests/test_icc_cicp.cpp` | 颜色公式测试集，可借用概念（BSD） |

**推荐**：HDR 的“显示端”参考优先级：**HDRView = 许可证最友好、代码小而专、Windows Advanced Color 说得最清楚**；JarkViewer 是完整运行路径、规模大。两者一起看。

## 4. 限制与许可

- 研究工具：无压缩包/无批量/无漫画；不适合日常图库。
- BSD-3-Clause 可借鉴，但注意保留版权与许可证声明。
- 未在本机运行。

## 5. 关键 URL

- https://github.com/wkjarosz/hdrview
- https://github.com/wkjarosz/hdrview/blob/0cb05603e7b526d00e531fe4bc9a290170e7c02a/src/display_colorspace.cpp
- https://github.com/wkjarosz/hdrview/blob/0cb05603e7b526d00e531fe4bc9a290170e7c02a/src/colorspace.cpp