# HDR 显示实现专题笔记（HDR display engineering notes）

> 2026-12-16 · 面向 RookieView 的 P0 S-04 / P4 HDR 工作项 · 基于 JarkViewer、HDRView、tev、Luma 的源码快照与 ImageGlass 的 tone mapper
> 相关: [开源竞品索引](./README.md) · [Rust + GPUI 工程评估](../../analysis/2026-12-16-rust-gpui-engineering-assessment.md) §3.4

## 0. 先分清两层：内容 HDR vs 显示 HDR

1. **内容 HDR**：文件里有增益图（gain map：Adobe hdrgm / ISO 21496-1 / Ultra HDR JPEG）、PQ/HLG transfer、线性 float 数据等。它决定“解出来是什么数值”。
2. **显示 HDR**：把线性 HDR 值交给显示器，需要 Windows 的 HDR/Advanced Color 状态、HDR 交换链（10/16-bit、scRGB/PQ）和 display headroom 的读取。**这是我们 GPUI 最缺的一层**（GPUI d3d11 renderer 只做 8-bit BGRA，见评估 §3.2）。

两层的公共前提：**Windows HDR 设置已打开** + 显示器支持 HDR10 + 显卡支持。Windows 提供的 `DisplayConfigGetDeviceInfo`（Advanced Color）与 `IDXGIOutput6` 可查询。

## 1. 四个参考实现的 HDR 路径一览

| 项目 | 显示 API/机制 | 交换链/像素格式 | 读 headroom/SDR white 的 API | 关键源码 |
|:---|:---|:---|:---|:---|
| **JarkViewer** | D3D11 窗口 + `IDXGISwapChain3` | 常态 `B8G8R8A8_UNORM`；HDR → **`R16G16B16A16_FLOAT` scRGB** | `DisplayConfigGetDeviceInfo(DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL)` → `SDRWhiteLevel/1000*80` nits；display maxLuminance；`HdrDisplayParams{outputScRgb, headroom, sdrWhiteScale}` | `JarkViewer/src/D3D11App.cpp` 的 HDR 交换链切换；`GpuCanvasRenderer.cpp`（`cbuffer HdrParams`）；`HdrImage.h` |
| **HDRView** | GLFW fork + Windows Advanced Color；OpenGL/Metal | RGBA16Float 类显示链 | `src/display_colorspace.cpp`：`QueryDisplayConfig` 读 SDR white level；DXGI adapter/output enumeration 读 ceiling（headroom）；短缓存（几秒更新） | `src/display_colorspace.cpp`、`src/colorspace.cpp`、`src/imageio/icc.cpp` |
| **tev** | GLFW（color capability 上报）+ 各平台 EDR | float HDR 显示 | `ImageViewer::updateColorCapabilities()`: `glfwGetWindowTransfer`、`glfwGetWindowPrimaries`、`glfwGetWindowMaxLuminance` → `mSystemColorSpace {transfer, primaries, maxLuminance}` | `src/ImageViewer.cpp`、`include/tev/Colors.h` |
| **Luma** | WinUI 3 + C++ native (`Luma.Native.dll`)，Direct3D11 / FP16 | FP16 / scRGB | `RenderStatus { HdrActive, Fp16, NativeHdr, MaxNits, SdrWhite, ... }`（NativeRenderer.cs）；`docs/HDR-SETUP.md` 的说明 | `src/Luma.App/NativeRenderer.cs`、`docs/HDR-FORMATS.md` |
| ImageGlass | — 只做 **HDR→SDR tone mapping**，不是显示 HDR | SDR | n/a | `HdrToneMapper.cs` |

## 2. JarkViewer HDR 显示链（第一参考，按阅读顺序）

1. **数据模型**：`JarkViewer/include/HdrImage.h`
   - `enum class HdrKind { None = 0, GainMap = 1, LinearFloat = 2, Pq = 3 }`；
   - `struct HdrImageData { HdrKind kind; cv::Mat baseImage; std::vector<cv::Mat> displayPyramid; cv::Mat gainMap; GainMapMetadata gainMapMetadata; std::array<float,9> baseToRec709; std::string description; }`；
   - `GainMapMetadata`：`gainMapMin/Max/gamma/offsetSdr/offsetHdr`（各 3 通道）、`hdrCapacityMin/Max`、`baseRenditionIsHdr`、`useBaseColorSpace`；`computeWeight(displayHeadroom)`。
2. **HDR 解析入口**（同文件声明）：`parseAdobeGainMapXmp(...)`（Adobe hdrgm XMP，支持属性+`rdf:Seq` 三通道）、`parseIso21496GainMap(payload)`（ISO 21496-1 APP2，去掉 `urn:iso:std:iso:ts:21496:-1\0` 头）、`computeIccToRec709Matrix(iccProfile)`、Ultra HDR JPEG（MPF/GContainer XMP）。
3. **交换链切换**：`JarkViewer/src/D3D11App.cpp`，搜索 `HDR 交换链切换`。顺序：`m_pSwapChain->QueryInterface(IDXGISwapChain3)` → `CheckColorSpaceSupport(targetColorSpace, &support)` 检查 `DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT` → `swapChain3->SetColorSpace1(targetColorSpace)` → 设置 `m_hdrSwapChainActive`。日志串：`HDR 交换链切换：R16G16B16A16_FLOAT scRGB (max=... nits, sdrWhite=... nits, headroom=...x)`（成功）或 `HDR 交换链切换失败 hr=...，回退 SDR`。**失败必须回退 SDR 不崩**。
4. **headroom 的读取**：同文件 `DisplayConfigGetDeviceInfo(DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL)` 的 `SDRWhiteLevel`，换算 `SDRWhiteLevel / 1000.0f * 80.0f` 得 nits；有 `m_displayHdr.maxLuminance`、`sdrWhiteLevel`、`headroom()`。这些值通过 `GpuCanvasRenderer::setHdrDisplay(HdrDisplayParams{outputScRgb, headroom, sdrWhiteScale})` 进 shader。
5. **shader**：`GpuCanvasRenderer.cpp` 顶部 HLSL `cbuffer HdrParams`：`gainMapMin/gainMapMax/gainMapGamma`（xyz, w）、`offsetSdr/offsetHdr`、`colorMatrix0..2`（w = displayHeadroom）、`hdrMode`（对应 HdrKind：0 SDR / 1 GainMap / 2 LinearFloat / 3 PQ）、`sdrWhiteScale`、`outputScRgb`。它自己做 sRGB→linear、Lanczos2 采样、gain map 运算与 color matrix。→ 我们 `rv-render` 的 WGSL 可以按这块翻译（colorMatrix 的 mat3 + headroom 参数一样）。
6. **ICC**：`ColorManager.cpp` 用 lcms2（`cmsOpenProfileFromMem` / `cmsCreateTransform` 等）+ Exiv2 读嵌入 ICC → `computeIccToRec709Matrix`。
7. **displayPyramid**：`HdrImageData.displayPyramid` 预生成的金字塔（大图/多 mip 用）；参考 `GpuCanvasRenderer::setHdrImage` 的输入。

## 3. HDRView（Windows Advanced Color 参考，BSD）

- `src/display_colorspace.cpp` 的 Windows 分支是**专门写“display headroom 怎么读”的**：注释说 “QueryDisplayConfig for the white level, DXGI's adapter/output enumeration for the ceiling … too expensive to do every frame … a few times a second still follows the SDR content brightness slider live” → 我们按这个做缓存。
- `src/colorspace.cpp` / `include`：色彩空间、transfer function（15 gamut/23 illuminant/12 transfer/4 adaptation）、BT.2390 rolloff、blue-noise dithering。
- README 的 True HDR output 表：Windows ✓ Advanced Color（display headroom read from DXGI）；macOS EDR `RGBA16Float` extended-sRGB Metal；Linux Wayland `wp_color_manager_v1`。
- `tests/test_colorspace.cpp`, `tests/test_icc_cicp.cpp`, `tests/test_hdr_metadata.cpp` 给公式的期待值，可直接借来做我们的颜色单测。
- **许可证 BSD-3-Clause**，相对可以借鉴代码；仍保留版权声明。

## 4. tev（跨平台 EDR）

- `src/ImageViewer.cpp` 的 `updateColorCapabilities()`：`mSystemColorSpace = { ituth273::fromWpTransfer(glfwGetWindowTransfer(m_glfw_window)), static_cast<EWpPrimaries>(glfwGetWindowPrimaries(...)), glfwGetWindowMaxLuminance(...) }`，每次变化比较 `prevColorSpace` 后重算；macOS 有 10bit_edr 检查。
- 如果只用普通 GLFW，这些函数不可用（GLFW color capability 是 fork/新探针）；我们如果用 wgpu/D3D12 就不用照抄 GLFW，但**概念一致**：从 OS 读 transfer/primaries/maxLuminance，显示器切换时重新查询。
- 色彩数学在 `include/tev/Colors.h` 和 `src/Colors.cpp`：`convertColorspaceMatrix`, `applyTonemap`（ETonemap::Gamma/FalseColor/PositiveNegative），`LimitedRange`。

## 5. 给 rv-viewport 的落地步骤（我们的 D3D12/wgpu 版本）

1. 启动/窗口到新显示器时：`DisplayConfigGetDeviceInfo(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO)` 看 `advancedColorSupported/Enabled`（或 `IDXGIOutput6::GetDesc1` 的 `ColorSpace`、`MaxLuminance`、`MinLuminance`）。
2. 若 HDR 开：建 `DXGI_FORMAT_R10G10B10A2_UNORM` 或 `R16G16B16A16_FLOAT` 交换链（JarkViewer 用后者 scRGB）；`IDXGISwapChain3::CheckColorSpaceSupport` → `SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)`（HDR10 PQ）或 scRGB 的 linear 对应值；`IDXGISwapChain4::SetHDRMetaData` 按需设。**先查 present support，失败回退 SDR**。
3. 读 `DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL.SDRWhiteLevel / 1000 * 80` 得 nits；`maxLuminance / sdrWhiteLevel` = headroom；传给 shader 的 `displayHeadroom`, `sdrWhiteScale`（与 Jark 相同参数名）。每隔几秒/监视 WM_SETTINGCHANGE 重读。
4. 管线：8-bit → linearize → 在 `Rgba16Float` 线性工作空间做 ICC→Rec.709→scale→tone map → 输出。**不要 8-bit 中间**（色带）。
5. 无 HDR 屏幕/关闭 → 用 ImageGlass 的 `HdrToneMapper` 思路（per-channel for EXR/Radiance/scRGB；luminance-based for PQ/HLG wide-gamut）做 SDR tone map + `HdrToneMappingOptions` 默认 BT.2408。
6. **验收**：截图/录屏不能证明 HDR（可能被 tone map）；必须色度计/亮度仪或读显输出元数据；判定输出信号 10-bit PQ 与峰值。BandiView 原项目也只到“路径触发、未仪器验证 = PARTIAL”，不要写成 PASS。

## 6. 坑位与提醒（来自源码/README 的）

- `CheckColorSpaceSupport` 的 present flag 不满足时必须 fallback（Jark 源码直接判）；`SetColorSpace1` 失败会走 `HDR 交换链切换失败 hr=... 回退 SDR`。
- 换显示器/DPI/HDR toggle 要重建或重读 capability（tev 的 `updateColorCapabilities` 的 `mSystemColorSpace != prev`）。
- SDR white level 不是固定 80 nits；用系统值。Windows HDR 校准 App 的读数是系统报告，不是实测。
- Windows 的 `DisplayConfigGetDeviceInfo` path 可能多显示器路径，QDC_ONLY_ACTIVE_PATHS 里找窗口所在的 monitor（Jark D3D11App 有 attempt 循环 3 次）。
- Luma 用 Windows WIC/HEIF 扩展的路径：依赖用户装 HEIF/HEVC 扩展，不能当主路线（我们应用自带 libheif 等）。
- 本次只读源码，没有运行验证。

## 7. 来源文件（可直接打开）

- JarkViewer commit `afd6753c…`: `JarkViewer/src/D3D11App.cpp` · `JarkViewer/src/GpuCanvasRenderer.cpp` · `JarkViewer/include/HdrImage.h` · `JarkViewer/src/ColorManager.cpp`
- HDRView commit `0cb05603…`: `src/display_colorspace.cpp` · `src/colorspace.cpp` · `src/imageio/icc.cpp` · `tests/test_colorspace.cpp`
- tev commit `cd00ef76…`: `src/ImageViewer.cpp` · `include/tev/Colors.h` · `src/Colors.cpp`
- Luma commit `6e44310b…`: `docs/HDR-FORMATS.md` · `docs/HDR-SETUP.md` · `src/Luma.App/NativeRenderer.cs`
- ImageGlass commit `3e9fe725…`: `source/ImageGlass.Lib/Common/Photoing/Codecs/SkiaCodecs/HdrToneMapper.cs` · `.../HdrToneMappingOptions.cs`