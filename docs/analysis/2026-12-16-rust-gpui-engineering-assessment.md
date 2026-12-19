# BandiView 全功能复刻 × Rust + GPUI 工程性深度评估

> **文档控制**
> - **文档编号**: ANALYSIS-ROOKIEVIEW-RUST-GPUI-2026-12-16
> - **版本**: V1.0.0
> - **评估日期**: 2026-12-16
> - **文档状态**: 评估稿（立项决策输入，非最终设计）
> - **评估对象**: BandiView v8.06（Build 35311，Windows 10/11 x64 + ARM64）全功能复刻
> - **拟定技术栈**: Rust（stable，edition 2024）+ GPUI 0.3.0 + wgpu 31 / Direct3D 12 + 必要的 C/C++ 本地库
> - **事实基线**: `bandiview-craft/docs/reference/product/feature-matrix.md`（仓库外资料） · [文档核对报告](./2026-12-16-bandiview-doc-crosscheck.md) · bandiview-craft 结项材料（2026-12-15）
> - **证据口径**: 文档事实以已存档的 feature-matrix 为主；GPUI/生态事实为 2026-12-16 的源码/仓库/crates.io 快照；未编译、未实机运行的项目均标“未验证”

## 0. 一页结论

**可以用 Rust + GPUI 做，但必须把 GPUI 当“应用外壳”，不能把它当“图像查看器引擎”。**

- **Rust 侧（约 70%–80% 的代码）**：状态机、文件模型、调度、配置、元数据、文件管理、转换器 CLI、解码编排 → Rust 原生完全合适；90% 的解码器有成熟 C ABI 库，bindgen 直接接。
- **GPUI 侧**：只负责窗口框架、面板、菜单、设置页、对话框、键盘路由和可访问性（AccessKit 已提供 Windows UIA 适配；Windows 后端 Cargo 依赖已启用 Win32_UI_Input_Ime feature 与 accesskit_windows，但完整 IME 行为仍需 P0 smoke test）。GPUI 0.3.0 是 pre-1.0、API 可能破坏性变更；要 pin 版本。
- **最大的三个自建（GPUI 给不了）**：① **大图视口 + HDR10 输出**（GPUI 的 Windows D3D11 renderer 只有 8-bit BGRA render target，源码里没有 DXGI_COLOR_SPACE_*、SetColorSpace1、HDR 元数据，要自建 rv-viewport：原生子 HWND + D3D12/DXGI 或 wgpu）；② **Windows Shell 扩展**（IThumbnailProvider、IExplorerCommand 是 in-proc COM DLL，GPUI 放不下，单写 C++ DLL）；③ **C++-only 的库**（LibRaw、DNG SDK、DirectXTex → 写很小的 C ABI shim）。
- **其余 Windows 能力**（显示器枚举、per-monitor ICC、桌面壁纸、打印、剪贴板、OLE 拖放、文件对话框）用 windows 0.101 的 windows-rs 在 Rust 内调用即可，**不要误以为 GPUI 没有就等于 Rust 做不了，更不要一遇问题就上 C++**。
- **不能忽视的事实**：最难的单项是 **CLIP STUDIO PAINT（.clip）全量解析/渲染**（无成熟 Rust 库，来自社区逆向；「非兼容模式保存导致模糊」的旧归因已被证伪，现归因为与 Pro 状态耦合的质量门控）；其次是 **HDR10 的仪器级验证**（本机无色彩分析仪，只能 PARTIAL）与 RAW/DNG 的机型矩阵。
- **总判断**：有条件 Go。先用 **P0 技术验证（2–4 周、1–2 人、≤2 人月）**过 7 个 gate（§9），再投入 P1。到“日常可用 MVP”约 **18–30 人月**，到“广覆盖”约 **60–120 人月**，到“全功能等价”约 **150–300 人月**（沿用 12-12 旧评估的数量级并经本次复核；不含法务/专利时间）。

## 1. 评估范围与方法

**与既有评估的关系**：`bandiview-craft` 仓库的旧评估 `docs/explanation/analysis/rust-gpui-reimplementation-assessment.md`（2026-12-12，不在本仓库内）结论是“不建议 GPUI-first”，建议 `egui + wgpu`/Win32。本次操作者已把 Rust + GPUI 定为既定技术栈，故不重开选型；旧评估关于“GPUI 无图像管线/非图像查看器框架”的论据经本次 0.3.0 源码快照复核成立，本报告把这些论据转成必须自建 `rv-viewport` 的设计与 P0 门禁（§3.2/§9）。旧评估的 5 项 spike 建议全部纳入：第1→S-01、第2→S-03、第3→S-04、第4→S-06、第5→S-07，并新增 S-02（子 HWND 视口）与 S-05（FFI 构建链）。

**范围**：BandiView v8.06 功能矩阵 §3（格式）、§4（功能域）、§4.7（配置）、§5（命令面）、§6（版本演进）的全部可复刻功能；不包含原版商标/美术素材/私有翻译的照搬，不包含原版许可校验/广告系统的复刻（那是原产品的商业机制，不是“功能”）。

**判定记号**：

| 记号 | 含义 |
|:---:|:---|
| N | Rust 原生 crate 可完成（无 unsafe FFI） |
| F | C ABI 库 + bindgen FFI（库是 C 接口，非 C++） |
| C | 必须 C++ shim 或 C++ 独立模块（库只有 C++ 接口，或必须是 COM DLL） |
| W | windows crate 的 Win32/COM API（Rust 内直接调用） |
| X | 自研核心（算法/引擎/格式解析） |

**难度**：D1 ≤1 周（现成调用）；D2 1–4 周（集成/调优）；D3 1–3 人月（子系统）；D4 3–12 人月（攻坚）；D5 >12 人或不确定（极高）。**以下为工程判断，不是报价承诺；置信度以“高/中/低”注在必要处。**

**关键假设**：① Windows 10/11 x64 + ARM64；② 行为对齐，不要求像素级复刻原 UI，不抄原版文字素材；③ 单机本地产品，无云端账号；④ 官方声明未实测的规格按“要实现的规格”看待，但不写成“已验证”；⑤ 以 GPUI 0.3.0（2026-12-09 发布）为栈基；⑥ 先中文/英文两语，37 语种为收尾项。

## 2. 功能面规模：先看数字

摘自已核对的 feature-matrix（详见[核对报告](./2026-12-16-bandiview-doc-crosscheck.md)）：

| 指标 | 值 | 工程含义 |
|:---|---:|:---|
| 图像扩展名关联 token | 64 个唯一 token（文档声称） | 不要为 64 个扩展名写 64 个解码器：约 20 个上游库/编解码族能覆盖 90% |
| 压缩包容器 token | 正文可枚举 47 个（文档写 48） | ZIP/7Z/RAR 三族吃掉大部分；ALZ/EGG/ZPAQ 等长尾是麻烦 |
| 界面命令 CMD_* | 250 条 | 逐条做成 CommandId/Action/快捷键表，是“抄表工作”，不是算法难题 |
| 界面语言 | 37 个 .lang | 先做 i18n 框架，最后灌词条；不要一开始翻 37 语 |
| HDR 格式 | 10 类 | 每类由上游库支持，但 HDR 输出显示链要自建（§3.4） |
| 功能域 | 6 大域（查看导航、图像处理色彩、元数据、文件管理、转换器、系统集成）+ 配置 | 规模不是“一个图片窗口”，是 6 个产品面叠加 |
| 配置页签 | 12 个（General/View/Image Processing/Association/Keyboard/Mouse/Bookmark/Context Menu/Photo Folder/File Access/Miscellaneous/Language） | 每页项多且都是表面工作，排 P8 |
| 本地安装文件 | 108 个文件，~73.91 MB；BandiView.exe 9.18 MB；bv.exe 5.80 MB | 不是“小软件”；功能面宽度就是成本本体 |

**规模判断**：把 §4 的 63 条功能行、§3 的 30+ 条格式行、§5 的 250 条命令展开后，是**约 100 条可验收的粗需求 / 250+ 条细项**。其中 60% 是 D1–D2 的表层工作（快捷键、设置、文案）；**真正吃掉 80% 工期的只有 6 件**：视口引擎、HDR10、专业格式覆盖、压缩包、CLIP、Windows Shell 集成。


## 3. 子系统逐项工程判断

### 3.1 总览（先看这张表）

| 子系统 | 代表功能（feature-matrix 节） | 主实现 | 路线 | 难度 |
|:---|:---|:---|:---:|:---:|
| UI 外壳/窗口/命令 | 窗口、全屏、多窗口、快捷键、菜单、12 页设置（§4.1/4.7） | GPUI 0.3.0 + gpui-component 1.0 + windows crate | N/W | D2 |
| 图像文档与视口 | 缩放/平移、100%/适合宽高、双页、Webtoon、动画、幻灯片（§4.1） | 自研 rv-viewport（wgpu 31/D3D12） + GPUI 事件 | X | D4 |
| 基础解码 | PNG/JPEG/GIF/WebP/BMP/TIFF/ICO/PNM/TGA/QOI（§3.1） | image 0.25.10 + 专用 crate | N | D2 |
| 专业格式解码 | AVIF/JXL/EXR/JXR/JPEG2000/DDS/BPG/SVG/HEIC/RAW/PSD（§3.1） | C ABI 库 FFI + LibRaw C++ shim | F/C | D4 |
| ICC 色彩管理 | 3 模式、多显示器 ICM、16bit 管线（§4.2） | lcms2 6.3.0 + windows（EnumDisplayMonitors/GetICMProfile） | F/W | D3 |
| HDR | HDR 输出开/关/自动、10 类格式、HDR 校准（§3.2/4.2） | DXGI 1.6 + D3D12 自建 presenter；IDXGIOutput6 | X | D4 |
| 元数据 | EXIF/XMP/GPS/SD 提示词/动画信息（§4.3） | kamadak-exif + quick-xml + windows maps | N/W | D1–D2 |
| 文件管理与整理 | 照片文件夹 20、RAW+JPG 分组、书签、最近、文件夹同步（§4.4） | Rust 状态/JSON + notify | N | D2 |
| 压缩包/漫画容器 | 47 个 token、嵌套、密码、双重密码（§3.3） | zip 9.9 + sevenz-rust2 0.28 + unrar 0.5.8 + libarchive C | F | D4 |
| 转换器/CLI | 批量转换、尺寸、EXIF、TIFF 多页、bv.exe conv（§4.5/4.6） | 复用解码器 + 编码 crates + clap | N/F | D3 |
| Windows 系统集成 | 缩略图、右键菜单、文件关联、壁纸、打印、剪贴板（§4.6） | windows-rs + rv_shell.dll（C++ COM） | W/C | D3–D4 |
| 设置/本地化 | 12 页签、37 语、.reg 导出（§4.7） | GPUI + fluent-rs/serde | N | D2 |

### 3.2 GPUI 0.3.0 的适配性（源码级事实，不是印象）

**能用的（用于外壳）**：多平台（macOS/Windows/Linux/FreeBSD/WASM）、GPU 加速、Flexbox、retained 状态模型、元素树、async task、多窗口（WindowOptions）、自定义标题栏、无障碍（AccessKit：文档明确 macOS 原生 / Windows UI Automation / Linux AT-SPI）、Windows IME（Cargo 依赖启用 Win32_UI_Input_Ime feature，实际行为待 P0 验证）、拖放示例（crates/gpui/examples/drag_drop.rs）、文件对话框（gpui_platform_windows/src/dialog.rs）。0.3.0 的 Windows 平台默认 features = ["gpui/default", "d3d11", "windows-manifest"]。

**不能用的 / 不提供的**（2026-12-16 的 zed-industries/gpui main 快照 7d77296，1025 个文件）：

1. **GPU 视口不是通用图像视口**：gpui_renderer_d3d11 的 render target 格式是 DXGI_FORMAT_B8G8R8A8_UNORM（directx_renderer.rs:71），atlas 只用 B8G8R8A8_UNORM / R8G8B8A8_UNORM / R8_UNORM（directx_atlas.rs:9）。全仓检索不到 DXGI_COLOR_SPACE_*、SetColorSpace1、HDR 元数据、IDXGISwapChain3/4（只有 IDXGISwapChain1）。→ **不能承载 HDR10、10-bit、宽色域、自定义 tone mapping**；也没有大图 tile / mip 金字塔 / 虚拟纹理概念。
2. **GPUI 的 image 特性只是 UI 资产图片解码器**：它包含 image crate 的 bmp/dds/exr/gif/hdr/ico/jpeg/png/pnm/qoi/tga/tiff/webp + resvg（crates/gpui/Cargo.toml 的 image feature）；但 ImageDecodeLimits::default() 是 max_image_bytes = 512 MiB、max_frame_bytes = 128 MiB，所有动画帧全驻留，没有分块/金字塔/按需解码。→ **只可用于图标/控件，不得当查看器引擎**。
3. **没有图像查看器电池**：没有 ICC、HDR、动画播放、幻灯、双页、Webtoon、RAW、PSD、CLIP、压缩包、Shell 集成、打印、剪贴板文件——这些都要我们写或者调别的库。
4. **API 稳定性**：README 开头写明 GPUI pre-1.0，releases can include breaking API changes，不保证 MSRV（track latest stable）。→ **pin gpui = =0.3.0 + gpui_platform = =0.3.0（crates.io 2026-12-09 发布），vendor 一份或窄封装自有的 RvUi facade，不允许全仓直接散落调用 GPUI API。**
5. **许可**：gpui / gpui_platform Apache-2.0；gpui-component 1.0.0（第三方，2026-12-14）60+ 组件可加速设置页/表格，但要单独审计许可与维护度。

**如何嵌入自建视口（建议，需 spike 验证）**：GPUI 窗口给 raw-window-handle 的 HWND；在其上建原生子 HWND（或 DirectComposition visual）作为 rv-viewport，用 **D3D12 DXGI swap chain**（或 wgpu 31.0.1 的 Surface）画；GPUI 只画四周的工具栏/面板。**不要**试图改 GPUI 的 D3D11 renderer 的 render target 成 16-bit——那是在 fork 一个正在演进的框架（成本大，且 HDR 元数据还是缺）。

### 3.3 图像解码：哪些用现成库，哪些必须 FFI/C++

**判定原则**：一张格式表不是 64 个工作包。把“格式扩展名”归并成 ~16 个解码族，每个族选一个权威上游库；只有上游只有 C++ API 的才写 C++ shim。

| 格式族（§3.1） | 首选方案（版本为 2026-12-16 crates.io） | 接口 | 判断 | 备注（风险） |
|:---|:---|:---:|:---:|:---|
| PNG、BMP、TGA、PCX、PGM/PNM/PPM/PBM | image 0.25.10 或 png crate 直接 | N | D1 | 基础底层，零风险 |
| JPEG/JFIF（含 Ultra HDR JPEG） | libjpeg-turbo 3.0.1（C）主，zune-jpeg 备用；Ultra HDR 另走 libultrahdr 1.4.0 C API | F | D2 | 注意渐进式/CMYK/算术编码的边角 |
| GIF / 动画 WebP / 动画 PNG / 动画 AVIF | gif、image-webp、png、libavif | N/F | D2 | 帧时序、循环数、disposal |
| WebP | image 0.25 的 webp 解码器 | N | D1 | — |
| TIFF/TIF（多页） | tiff crate | N | D2 | 多页、系留、压缩族 |
| SVG/SVGZ | resvg 0.51.0 + usvg | N | D2 | 非 100% SVG 特性；同原厂“用 SVG Tiny 1.1 另存”告警 |
| EXR | exr 1.74.3（纯 Rust）或 OpenEXR 3.2.4 C API（OpenEXRCore） | N/F | D2 | 多视图、多 part 是坑 |
| JXL | libjxl 0.10.3 C API 主（速度/全功能）；jxl-oxide 0.12.6 纯 Rust 备选 | F | D3 | 动画、progressive、gain map |
| AVIF/AVIFS | libavif 1.0.4 C + dav1d 1.5.3；编码 ravif 0.13.0 | F | D2 | 10/12-bit、alpha、grid stack |
| HEIC/HEIF/HIF | libheif 1.17.3 C API + libde265 1.0.12（libheif-rs 3.0.0 可包） | F | D3 | 10-bit、gain map、sequence；HEVC 专利（法务） |
| JPEG 2000 (J2K/JP2/JPC/J2C) | OpenJPEG 2.5.2 C | F | D2 | — |
| JPEG XR (JXR/HDP/WDP) | jxrlib 1.1 C | F | D2 | API 老，需自己包装 |
| DDS | image dds 或 DirectXTex（C++ header-only） | N/C | D2 | BCn/DXT 压缩纹理；cubemap/mip 选择 |
| BPG | libbpg 0.9.8 C | F | D2 | 小众 |
| RAW (CR2/CR3/NEF/ARW/DNG/…38 个) | **LibRaw 202403 C++ 类 API → 写 C shim**；rawler 0.8.0 仅作 fallback | C | D4 | 机型矩阵大；LibRaw 需 MSVC 编译；有 LGPL；**不能自己重写** |
| DNG | LibRaw 主；Adobe DNG SDK 1.7.1（C++）补 | C | D3 | 与 RAW 共用 shim |
| PSD / PSB | psd 0.3.5（crate 旧=2024 年）先做；不行就自写 composite 解析 | N/X | D3 | 只用 composite preview；需兼容模式条件 |
| **CLIP (.clip)** | 无成熟库；参照 .goal-loop 的 clip_to_psd.py / clipfile-format 文档，自研 rv-clip（SQLite 容器 + CanvasPreview + chunk 层） | X | **D5** | **最大单点风险**；不可用「兼容模式」解释旧结论（已证伪） |

**统一解码接口（必须早定，否则每格式都要重写）：**

- trait DecodeBackend { fn probe(&self, head: &[u8]) -> Option<ImageInfo>; fn decode(&self, req: DecodeRequest, sink: &mut dyn FrameSink) -> Result<DecodeOutcome>; }
- DecodeRequest { path: Option<&Path>, bytes: FileSlice, region: Option<Rect>, level: u32, animation: bool, limit: DecodeLimits }
- DecodedFrame { width, height, pixel_format: PixelFormat, stride, data: FrameBuffer, icc: Option<IccProfile>, orientation: u16, … }
- 禁止把 image::DynamicImage 作为全项目的公共中间表示：它是 owned single-frame，无法表达 tile、16bit HDR、ICC；只在 rv-codec-rs 内用。

**必须写 C++ shim 的只有：LibRaw（类 API）、Adobe DNG SDK、DirectXTex（可用 image 替代，非必需）。** 其余都是 C ABI（libheif、libavif、libjxl、OpenEXRCore、libopenjpeg、jxrlib、libultrahdr、lcms2）——那是“FFI”，不是“C++”。**不要把 C ABI 库也说成必须 C++。**


### 3.4 色彩管理与 HDR10（最难的自建显示层）

- **ICC 色彩管理**：lcms2 6.3.0（Little CMS 2.12，C ABI）→ 做 rv-color；支持 A2B/B2A LUT、matrix-shaper、CMYK/Lab。Rust 的 qcms/moxcms 只有子集 → 不建议作为主路径。三种模式（不转换/转 sRGB/转显示器）分别对应 pipeline 的 3 条 transform；多显示器 ICC 用 EnumDisplayMonitors + GetICMProfileW + WcsGetDefaultColorProfile（windows-rs）。显示器切换/DPI 变化用 WM_DISPLAYCHANGE/WM_SETTINGCHANGE 重建。
- **工作色彩空间**：统一 Rgba16Float 线性（scRGB）；SDR 输出走 sRGB；HDR 输出走 PQ 10-bit（DXGI_FORMAT_R10G10B10A2_UNORM）。**严禁 8-bit 中间缓冲做 ICC/HDR**（色带）。
- **HDR10 显示链（GPUI 完全不提供，要自建 rv-viewport）**：
  1. IDXGIOutput6::GetDesc1 读 DXGI_OUTPUT_DESC1（MaxLuminance、MinLuminance、RedPrimary 等）与 ColorSpace；
  2. DisplayConfigGetDeviceInfo(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO) 确认 Windows HDR/高级颜色已开启；
  3. D3D12 的 IDXGISwapChain4::SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020) + SetHDRMetaData(DXGI_HDR_METADATA_TYPE_HDR10, ...)（mastering 亮度/色域）；
  4. 做 HDR→HDR 的 tone mapping（HDR10 10 类格式），HDR 输出开/关/自动三态；Windows HDR 校准按系统校准或自建 calibration.json。
- **GPUI 的缺口有硬证据**：全仓无 DXGI_COLOR_SPACE_*/SetColorSpace1；gpui_renderer_d3d11 的 RENDER_TARGET_FORMAT 固定 DXGI_FORMAT_B8G8R8A8_UNORM（directx_renderer.rs:71）。**所以 HDR 不能“用 GPUI 的 GPU 加速”直接做；必须自建独立 presenter 或以子窗口叠在 GPUI 窗口内。**
- **GDI 兼容模式 (/gdi)**：按原需求是“禁用 HDR、翻页特效和部分视觉效果”的兜底。用 GDI StretchDIBits 做软件合成即可（Rust+windows 可），不要接进 GPU 管线。
- **验收风险**：本机无 HDR 色彩分析仪，license-patch-verification 只做到“HDR 路径被触发、截图变亮 = PARTIAL，未仪器验证”；我们做新实现同样只能做客观指标（输出信号格式、色度计外借）——**在计划里保留 PARTIAL/未验证，不写成 PASS**。

### 3.5 压缩包/漫画容器（另一个高难区）

把 §3.3 的 47 个可枚举 token 按“成熟度”分四档，**不要照字母顺序做**：

| 档 | 格式族 | 方案（crate 版本 2026-12-16） | 难度 |
|:---:|:---|:---|:---:|
| 1 | ZIP、ZIPX、TAR、GZ/BZ2/XZ/ZSTD、TGZ/TBZ2/TXZ | zip 9.9.0、flate2/bzip2/xz2/zstd、tar | D2 |
| 2 | 7Z、CB7、CAB、ISO、UDF、LZH/LHA、ARJ、ARC、WIM、XAR、WAR | sevenz-rust2 0.28.0；libarchive C API 覆盖其余多族；其余自写 | D3 |
| 3 | RAR/RAR5、CBZ/CBR | unrar 0.5.8 的 unrar.dll（原生闭源许可）；zip for CBZ | D2 |
| 4 | ALZ、EGG、ZPAQ、ZIPX 细节、密码组合、嵌套 | ALZ/EGG 需自研/找社区解析（无成熟 Rust 库，预留 2–4 周/个）；libzpaq C++ | D4 |

- **结构**：ArchiveSource 要支持 Read+Seek + 随机读（不解全包）；ArchiveIndex（目录表、文件名字符集 CP949/Shift_JIS/GBK、自然排序）→ DocSource 直接喂给解码器。**嵌套压缩包**用“父路径链 + 子索引”的 TreeSource，不临时解压全盘；-p:{password} 密码回调传每层，支持“外层/内层不同密码的 v8.06 双重压缩”。
- **边界**：zip 需开 AES 加密/ZIP64；7z 的 BCJ2 固实包需能部分读（原 .goal-loop 用过“已下前缀+尾 header 构造部包”的办法）；处理 ZIP bomb：解压上限、深度上限、条目数上限、路径穿越拒绝。
- **漫画阅读依赖**：Webtoon 纵向流（所有图一条无限滚动）、智能双页 LTR/RTL、封面分离（Shift+S） → 是 rv-viewer-core 的通用视图模型，不是压缩包特有，可与 §3.3 视口一起做。

### 3.6 转换器与 bv.exe CLI

- 入口：主程序 Ctrl+T / /conv；独立 bv.exe conv <input> <output>（bv.exe 5.80 MB 的独立性要复刻）；批处理文件列表；进度条；取消。
- 功能：批量转换格式/尺寸；宽高、预设、适合高度（v7.21）、边距透明；输出控制（删除原文件、重名覆盖、多核 10→20 线程）；GIF 输出、HDR AVIF 输出；TIFF 多页拆单文件（v8.05）；EXIF 复制/质量值。
- 编码侧路线：PNG png；JPEG mozjpeg/image；WebP libwebp；AVIF ravif 0.13（rav1e）/libavif；JXL libjxl；HEIC libheif；GIF gif；TIFF tiff。大多与解码同一库，增量低成本。
- **“10× 速度”是原厂营销数字、无官方基线**：建 benchmark harness（N 文件、W×H、计时、CPU 同机），内部接受“相对参考基线 ≥ 某倍”而非复读 10×；线程池 rayon；解码/编码都多线程；大图 pipeline 复用 tile。工作量集中在正确性（EXIF、ICC、方向、颜色）。
- CLI 参数面：主程序有 /open、/setup、/nop、/cmdfile、/conv 及 -fg、-maximize、-fullscreen、-rect:A,B,C,D、-r、-L、-p:{password}、-mode:{MODE}、-ss:{time}、-page:{page_idx}、-select:{path_name} 等；安装器 /S、/auto、/S <email> <product_key>、/D:（**产品许可相关的参数不复制**，其余照做）。

### 3.7 元数据、文件管理、设置与本地化（相对简单，别提前做）

- 元数据：kamadak-exif 读 EXIF；quick-xml 读 XMP; IPTC 自己读；GPS → ShellExecuteW 打开地图；Stable Diffusion 提示词 → 读 EXIF UserComment/PNG tEXt chunk 的 JSON；动画信息。全部 D1–D2。
- 文件管理：照片文件夹 20 目标；Alt+数字复制（是原版快捷键，要保留）；RAW+JPG 分组（同名 pair）；书签 JSON；最近文件；notify 做文件夹同步（v7.11）；外部编辑器 ShellExecute；打印（PrintDlgExW + GDI，windows-rs）。
- 设置：12 页签、JSON/ini 序列化、导出 .REG（winreg 或直接写文本）、导入；多实例共享书签/配置（file lock/SQLite）。
- 本地化：37 个 .lang 是原版资产，不直接照搬文本；做 rust-i18n/fluent-rs 的 key 表，先 zh-CN/en；翻译文案后续外包。**先把命令系统 ID 化**（250 条 CMD_* 对齐），不然本地化后重工。

### 3.8 Windows 系统集成（GPUI 完全没有，但不是都难）

| 功能 | 方案 | 判定 | 难度 |
|:---|:---|:---:|:---:|
| 文件关联、右键菜单（Win11 IExplorerCommand + MSIX sparse package）、bvshell.x64.dll | C++/COM in-proc DLL（推荐 rv_shell.dll）+ MSIX 打包；windows-rs 也能写 | C | D4 |
| 资源管理器缩略图 IThumbnailProvider（IInitializeWithStream / IInitializeWithItem） | 同上 C++ DLL；可复用 rv-codec 的 C ABI（静态库或同进程 DLL） | C | D3 |
| 桌面背景（多显示器）/ 单显示器 | IDesktopWallpaper COM → windows-rs | W | D1 |
| 打印 Ctrl+P | PrintDlgExW + GDI/StartDocW；多页 | W | D2 |
| 剪贴板：CF_DIBV5、CF_HDROP、PNG | windows-rs/arboard；GPUI 有基础 clip 能力（待验证） | W/N | D1 |
| OLE 拖放：从资源管理器拖入（IDropTarget）、拖出（CF_HDROP） | windows-rs COM（GPUI 自带 drag_drop 示例不保证 OLE 拖放，需 P0 验证） | W | D2 |
| 外部编辑器 Ctrl+E / 拖到图标 | ShellExecuteW | W | D1 |
| 文件夹同步 | ReadDirectoryChangesW → notify crate | N | D1 |
| 安装器（/S 静默、/auto、/D:） | WiX/MSIX + 自定义 bootstrap；NSIS 不是必须 | N | D2 |
| HiDPI、多显示器 DPI | GPUI 有 scale factor；沿 Windows Per Monitor V2 | W | D2 |

**Shell 扩展的边界要点**：in-proc 到 explorer.exe → 24-bit 内存限制、不能弹 UI、必须线程健壮、崩溃会连累资源管理器；建议崩溃隔离（不要做 heavy 解码，缩略图只走快速路径 rv-codec 的 256px 缩略接口）；Windows 11 菜单必须 MSIX。COM 注册表需按 Microsoft 文档写 HKCU\Software\Classes\...\shellex\... 等；不抄原版的注册项。


## 4. 推荐目标架构

    RookieView.exe (Rust, GPUI main process)
      ui        rv-ui        GPUI windows, Chrome/panels, dialogs, shortcut engine
                rv-ui-model  view state, command registry, settings model
      core      rv-doc       ImageDocument, page/frame list, view state
                rv-viewer-core   tile plan, cache LRU, prefetch, scroll math
                rv-render    wgpu 31 scene: tile quads, shaders, tone map
                rv-color     lcms2 wrapper: ICC transforms, monitor profiles
                rv-codec     DecoderRegistry, job scheduler, memory budget
                rv-container archive index/tree, zip/7z/rar/...
                rv-meta      EXIF/XMP/format metadata
                rv-conv      converter pipeline + bv.exe CLI (rv-cli)
      platform  rv-win       windows-rs: monitor, ICC, wallpaper, print, clipboard, DnD
      native    rv_viewport  D3D12/DXGI HDR presenter (C ABI, can be Rust windows-rs)
                rv_rawshim   C++ LibRaw/DNG SDK shim -> C ABI
                rv_shell.dll C++ COM: IThumbnailProvider / IExplorerCommand (MSIX)
                rv-codec-c   C ABI bindings: libheif, libavif, libjxl, openexr, ...

**模块依赖规则（防糊）：**

- rv-ui 可以有 GPUI 类型；rv-viewer-core/rv-codec 不许依赖 gpui（可单测、可换 UI）。
- rv-render 只吃 rv-viewer-core 的 RenderScene（不直接在 UI 回调里解码）。
- 所有外部解码器都走 rv-codec::DecoderRegistry 的 trait（枚举失败、超时、内存）；不允许 UI 代码直接调 libheif FFI。
- rv-codec 的 worker 线程池：默认 num_cpus-1，当前页优先（LIFO + 1 个 prefetch），可取消：Arc<AtomicBool>；每次 decode 检查 DecodeLimits。
- 大图内存账（要写进预算）：23,170×23,170 = 5.37e8 px ×4 byte ≈ **2.15 GB RGBA8**（RGBA16F 4.3 GB），不能整张加载。256×256 tile 一个 = 256 KiB；512×512 = 1 MB；全图 512 tile = 46×46=2116 个。只加载视口+预取，LRU 上限 512 MB。GPU 最大纹理 D3D11 典型 16,384、D3D12 更高；tile 化本来就必需。

**建议的 crate 布局（新增）：** crates/rv-ui, rv-viewer-core, rv-render, rv-color, rv-codec, rv-container, rv-meta, rv-conv, rv-win, rv-cli；native/rv_rawshim, native/rv_shell, native/rv_viewport。顶层 cargo workspace，[profile.release] panic = "abort" 或 FFI 边界 catch_unwind；build.rs 用 cmake/cc。

## 5. C++ / FFI 边界规则（“什么时候才上 C++”）

1. **先问“有 C ABI 吗？”**：有 → bindgen + unsafe extern "C"（libheif、libavif、libjxl、OpenEXRCore、OpenJPEG、jxrlib、libultrahdr、lcms2、zlib、libpng、libjpeg-turbo、libtiff、libwebp），不写 C++。**C 接口 ≠ C++ 接口**。
2. **只在以下三类写 C++**：① 只有 C++ 类 API：LibRaw、DNG SDK、DirectXTex；② Windows in-proc COM DLL（Shell 扩展）；③ 需要直接 DXGI/D3D12 的 HDR presenter（也可用 windows crate 的 Rust 实现，不强制 C++）。**加总预计 3 个本地二进制。**
3. **FFI ABI 规范**：一律 extern "C"；**不传 Rust 类型**（不用 String/Vec/&str），只传 #[repr(C)] + 不透明 handle（*mut c_void） + (ptr,len)；长度 usize；错误用 i32 返回码 + last error（rv_last_error()）。
4. **异常不能跨边界**：C++ shim 全部 try {…} catch(...) { return RV_E_*; }；Rust 用 catch_unwind 拦 panic；panic=abort 的 crate 放边界外；永远不允许 unwind 穿过 FFI。内存在哪边分配就在哪边释放：提供 rv_free(ptr,len)，不要跨 CRT 释放。
5. **线程**：解码句柄 !Send 或加锁；每个 worker 独占一个 decoder 实例（libheif 等很多非线程安全）；线程名/COM CoInitializeEx。
6. **DLL 加载**：所有 DLL 放 exe 同目录；启动时 SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_APPLICATION_DIR)，**不要** LoadLibrary 任意路径；按 SHA-256 台账；GetFileVersionInfo。
7. **静态 vs 动态 link**：许可宽松（zlib/libpng/libjpeg-turbo/lcms2/libwebp/libavif/zstd…）**静态**；LGPL（libheif、LibRaw）或 BSD（libjxl）等条件各异的**动态**并保留 replaced-DLL 文件 + 许可声明；专利敏感（HEVC）单独评估；CMake 固定版本源码 + 校验和，写 THIRD-PARTY-NOTICES.md。统一 vcpkg/CMake 外部工程，x64+ARM64 两套 build matrix（GPUI 0.3 的 Windows ARM64 支持未验证，P0 需单独实测）。
8. **崩溃隔离**：恶意/畸形文件是主要攻击面。生产建议 rv-codec-host.exe 走独立进程（named pipe/共享内存），先用在 CLIP/RAW/PSD 等高风险 parser；每类设置 timeout + 内存上限（Job Object JOB_OBJECT_LIMIT_PROCESS_MEMORY）。“catch 不了 C 的 segfault”是必须外置的原因。
9. **禁止**：在 Rust 堆上创建 C++ 对象后交给 C++ 释放；C++ 引用的 callback 回调入 Rust 后 panic；多个 DLL 各带一份 CRT；把 std::string 放 ABI。


## 6. 分阶段复刻路线（从简单到难）

### 6.1 阶段表（顺序就是依赖顺序；有可并行项另注）

| 阶段 | 目标 | 包含（first cut） | 出口验收（Exit） | 参考工期/人力 |
|:---:|:---|:---|:---|:---:|
| **P0** 技术验证 | 先验伪 7 个底座假设，不做功能 | GPUI 0.3 Windows 窗口/IME/AccessKit/多显示器 DPI；子 HWND 视口 + wgpu/D3D12 贴图；23,170² tile 原型；HDR10 DXGI 探测；FFI CMake 链 x64+ARM64 | 7 个 gate 全过（§9）→ GO；否则按 fallback；不写产品代码 | 2–4 周 / 1–2 人（≤2 人月） |
| **P1** 最小可用查看器（MVP） | “能看图” | 自绘视口；打开文件/文件夹；PNG/JPEG/GIF/WebP/BMP/TIFF/ICO/PNM/TGA/QOI；缩放/平移/100%/适合窗口/适合宽度；上一张/下一张/首末/±10；文件列表/文件导航器；标题栏；全屏；基本快捷键；配置读写；CLI /open | 20 种文件基线、开 100MP 首屏 <1s（拟）、60fps 拖拽；内存<1GB | 6–8 周 / 2–3 人（4–6 人月） |
| **P2** 典型查看体验 | “日常好用” | 适合高度、智能双页 LTR/RTL、双页封面、拉伸小图像；动画播放；幻灯片（Ctrl1~9/0、特效）；颜色调整（反相/伽马/灰度/棕褐/亮度/对比度/饱和度）；翻转旋转；通道查看；透明背景；排序；书签/最近；多窗口/置顶/隐藏栏/迷你标题；剪贴板；外部编辑器；照片文件夹 v1 | 逐项对照 §4.1/4.2/4.4 的 normal 项；无 P0 回归；可用性测试 | 6–8 周 / 2–3 人（4–6 人月） |
| **P3** 多格式解码层 | 把“格式矩阵”做大 | AVIF/JXL/EXR/DDS/JXR/JPEG2000/BPG/SVG/HEIC/RAW/PSD 接入（§3.3 的顺序：先易后难）；动画 AVIF；多页 TIFF；EXIF orientation；格式探测与报错；格式测试语料 | 格式矩阵覆盖率 ≥ 官方声明 90%；每个格式 3 个真实样本 + fuzz；解码失败不出崩溃 | 10–14 周 / 2–3 人（5–11 人月） |
| **P4** 色彩管理与 HDR | “专业画质” | lcms2 三模式；多显示器 ICC；16-bit 线性管线；HDR 10 类格式；HDR 输出开/关/自动；Windows HDR 校准；GDI 模式；tone map；直方图/通道 | ICC 测色 ΔE 阈值；HDR 有仪器部分单独报告（无仪器一律 PARTIAL） | 6–10 周 / 2–3 人（4–8 人月） |
| **P5** 压缩包与漫画 | “BandiView 的护城河” | zip/tar/7z/rar 首版 → libarchive 全族 → ALZ/EGG/ZPAQ 长尾；嵌套/密码/双密码；档案内翻页；Webtoon 纵向流；双页 | §3.3 格式矩阵核心全过；嵌套 3 层 + 双密码；10GB 压缩包不卡 | 6–8 周 / 2–3 人（3–6 人月） |
| **P5b** CLIP STUDIO PAINT（独立工作包，单列） | 专有 .clip 全量渲染（D5，最大单点风险） | SQLite 容器 + CanvasPreview；chunk/图层/混合解析；全量渲染 | 多来源 .clip 样本清晰全幅；不崩溃、有内存上限 | 16–32 周 / 1–2 人（8–16 人月，**单列，不计入 P0–P8 小计**） |
| **P6** 转换器与 CLI | 输出产能 | 批量转换、尺寸预设、EXIF 保留、TIFF 多页拆、GIF/HDR AVIF、多线程、重名/删除原文件；bv.exe conv；主程序 /conv 入口；10× 基准 harness | 全转换矩阵 golden 测试；吞吐基线报告；CLI vs GUI 等价 | 5–7 周 / 2 人（2.5–3.5 人月） |
| **P7** Windows 系统集成 | “像原版一样嵌入系统” | 文件关联、右键菜单、缩略图（C++ COM）、桌面背景、打印、剪贴板、OLE 拖放、外部编辑器、文件夹同步、安装器（静默/自动/D:）、MSIX | 在 Win10 & Win11 干净机安装/卸载；Explorer 无崩溃；MSIX 签名 | 6–8 周 / 2–3 人（3–6 人月） |
| **P8** 长尾与产品化 | 全量等价 | 37 语种、12 设置页、250 命令、全快捷键、.reg 导出、ARM64、崩溃报告、性能优化、可访问性、fuzz、许可/第三方声明、更新 | 全量需求清单 100% 有状态；无 CVE 级高危；性能达标 | 8–12 周 / 2–3 人（6–10 人月） |

**分阶段判断（按“先做后做”的理由）**：

- P1 复用 §3.3 的基础解码和 rv-viewport 最小实现；**不要一开始就追 64 个格式/250 条命令**。
- P3 的 HEIC/AVIF/JXL 等是 licence-sensitive，先做库选型再写代码；**不要把 CLIP 放在 P3**（其 D5 会拖死整阶段，单列 P5b/独立工作包）。
- P4 与 P3 可并行（不同 owner）；P7 可在 P1 之后随时开始；P5→P6→P8 线性。
- **难度的真实排序（Top→低）**：CLIP 全量渲染（D5）> HDR10 视口与仪器验证（D4）> RAW/DNG + 50 格式长尾（D4）> 大图 tile 引擎（D4）> Shell 扩展/MSIX（D4）> 压缩包长尾（D4）> ICC（D3）> 转换器（D3）> 普通 UI（D2）。

### 6.2 最小 MVP 的边界（砍到什么程度仍然有价值）

若资源有限：只做 P0+P1+P2（约 8–14 人月）可得“可日常看的全格式缺失版”；加上 P3 常用族（AVIF/JXL/HEIC，不要 RAW）再加 4–6 人月。**不要承诺“全功能等价 MVP”**——全功能等价的估算在 P0–P8 之外还有未知长尾，别把 150–300 人月说成 90 天。

## 7. 工作量估算（bottom-up，数量级）

| 阶段 | 人月 |
|:---|---:|
| P0 | 0.5–2 |
| P1 | 4–6 |
| P2 | 4–6 |
| P3 | 5–11 |
| P4 | 4–8 |
| P5 | 3–6 |
| P6 | 2.5–3.5 |
| P7 | 3–6 |
| P8 | 6–10 |
| **小计** | **32–59 人月** |
| 20% 管理/测试/缓冲 | 38–71 人月 |

> 另有 **P5b CLIP STUDIO PAINT 独立工作包：8–16 人月（D5，不确定）**，**未计入上表 32–59 人月的小计**，需另加。

参见 12-12 旧评估的数量级：**MVP 18–30 人月；广覆盖 60–120 人月；全功能替代 150–300 人月；GPUI spike 1–2 人月**。本评估的 bottom-up 只到“主要功能齐全（P0–P8）约 32–71 人月”的乐观值，**不推翻旧评估的上界**：旧评估的“全功能替代 150–300 人月”包含了长期兼容性/性能/完整格式边缘/本地化。**两者一致的口径是：先看 18–30 的 MVP，再看 60–120 的广覆盖，别在立项时相信 30 人月能全功能。**


## 8. 风险登记（按 impact × probability 排）

| # | 风险 | 概率 | 影响 | 缓解 / 决策 |
|:---:|:---|:---:|:---|:---|
| R1 | **GPUI 0.3 pre-1.0 API 变动**（README 明说 breaking） / Windows 后端缺口 | 高 | 高 | pin =0.3.0 commit + vendor; rv-ui facade 隔离；P0 验证；不合并主分支前锁版本。若 P0 不过→备用 Win32 壳（代价是 UI 全自写） |
| R2 | **HDR10 无法用 GPUI 渲染 → 自建 presenter 工期** + 无仪器不能验证 | 中高 | 高 | P0 S-04 先造 D3D12 HDR swapchain 原型；把 HDR 标 PARTIAL；采购/借色度计 |
| R3 | **CLIP** 无成熟库、无公开规范（D5） | 高 | 高 | 放独立工作包/最后做；先用 CanvasPreview 做“能看”（低清）→ 全量渲染渐进；以 clip_to_psd.py 现成算法作参照；不承诺日期 |
| R4 | 格式长尾（RAW 机型、EXR 多 part、JXL 动画、HEIC 10bit） | 高 | 中高 | 用上游 lib 的完整功能，不自研编解码；建立 corpus+差分；每个格式有 skip/降级策略 |
| R5 | 大图内存/性能（23,170² = 2.15 GB） | 中 | 高 | tile 金字塔 + LRU + 取消 + 内存预算；P0 S-03 先量；无上限的预取是事故源 |
| R6 | Windows Shell 扩展在 Explorer 里崩溃/被禁用；MSIX 签名 | 中 | 中高 | C++ DLL、小接口、缩略图只走 quick path；独立测试 VM；IThumbnailProvider timeout 返回失败不抛 |
| R7 | 许可/专利（HEVC、LibRaw LGPL、GPL 组件） | 中 | 中高 | 法务清单：动态链接 LGPL、保留替换权；HEVC 专利单独评估；不要照搬原版 OpenSourceLicense.txt 文本 |
| R8 | 恶意文件解析漏洞 | 中 | 高 | fuzz（cargo-fuzz）+ out-of-process codec host + 限制；安全发布流程 |
| R9 | “全功能等价”的未写法行为（官方文档只描述粗粒度） | 高 | 中 | 以 feature-matrix 为需求上限；逐条量测原版行为（black-box baseline）补差异；接受有边界 |
| R10 | 10× 速度/性能目标无官方基线 | 中 | 中 | 自建 A/B benchmark；报告实测，不吹对手数 |

## 9. P0 Go/No-Go 技术验证清单（≤2 人月，先做）

| ID | 要验证的问题 | 方法/通过标准 | 不过的 fallback |
|:---:|:---|:---|:---|
| S-01 | GPUI Windows 窗口基础：多窗口/全屏/DPI/IME 中文/可访问性 | 写 150 行 demo：2 窗口、borderless、125–200% DPI、Win11 中文 IME 组词、Narrator 读 button（AccessKit）。全过=G1 | 自写 Win32 壳（失去 GPUI）；或 Windows TSF bridge |
| S-02 | GPUI 窗口内嵌自建视口（子 HWND/DirectComposition + wgpu/D3D12） | GPUI 窗口内放 child HWND：画一张 8K 纹理，鼠标滚轮缩放跟手 60fps；无闪屏。过=G2 | 顶层级 borderless 独立 window 配 D3D12; GPUI 外框只留面板（可接受） |
| S-03 | 23,170×23,170 大图 tile 原型（解码/金字塔/内存） | 用任意大 JPEG/PNG：首帧<1s（拟）；总内存<1GB；pan 无卡；有 LRU；过=G3 | 先降级“最大 10k”开 MVP；tile 永远是 P0 必测 |
| S-04 | HDR10 输出链路 | D3D12 swapchain SetColorSpace1(G2084_P2020)+SetHDRMetaData；IDXGIOutput6 读 MaxLuminance；屏幕 HDR 开；10-bit 输出能起；过=G4 | 只做 SDR/ tone map（HDR 需求标 PARTIAL） |
| S-05 | FFI 构建链 (x64+ARM64) | cargo build 能编 libheif/libavif/libjxl/OpenEXRCore/LibRaw shim（CMake + bindgen），产物独立目录跑通 | 固定 x64 only；ARM64 后补 |
| S-06 | ICC 显示转换与多显示器（旧评估第 4 项） | lcms2 做 sRGB↔显示器 profile 变换，两台不同 ICC 的显示器模拟；输出无可见色差（ΔE 目标另定）→ G5 | 只做 sRGB 直通；ICC 需求降级 |
| S-07 | Shell 缩略图/右键菜单的进程边界（旧评估第 5 项） | 最小 C++ COM DLL + MSIX，在测试 VM 的 Explorer 调起缩略图 provider；确认与 Rust codec Core 的 C ABI 通道、无崩溃 → G6 | 独立 out-of-proc helper；放弃 context menu |

**门禁**：S-01 与 S-02 任一不通过 → **不得**按 GPUI-first 开工（走 Plan B：Win32 原生窗口 + 自绘 UI）；S-04 不过 → HDR 需求降级为 backlog，明确告知利益相关者。P0 产出 spike-report.md 和可复用最小骨架（不是 demo code 直接进主代码）。

## 10. 最终判断与建议

1. **技术路线可行**：Rust+GPUI 本身不是“能不能”的问题，是**“GPUI 只能当壳、图像管线要独立自建”**的工程问题。按本评估的边界做，可以复刻全部功能；工作量在 **150–300 人月**级别（到全功能等价），不是 3 个月能完的事。
2. **推荐立即做的唯一件事**：**P0 的 7 个 gate**（§9）— 2–4 周、1–2 人。它们是全项目最大未知数，成本极低。
3. **说“不”的部分**：不做 GPUI 渲染层的 fork 去改 HDR（成本远大于自建视口）；不自研 PNG/JPEG/WebP/HEIF 等编解码器（用现成上游）；不用 Rust 重写 LibRaw（接 C++ shim）；不把 CLIP 放进首期；不追 37 语种和 250 条命令早期。
4. **下一步产物**：P0 spike-report.md（每条 S-01..S-07 的通过/不通过+测量数）；rv-viewport 原型仓库结构；格式 corpus 第一批（每族 3 样本）；然后才出 P1 的详细 plan + 验收测试表。

## 11. 调研快照与依据（2026-12-16）

**GPUI（从 GitHub main 快照 7d772964d6ff75293671c1f41a1b46ca28f0d03b、crates.io gpui 0.3.0）**：

- gpui 0.3.0 发布于 2026-12-09；Apache-2.0；描述 “Zed's GPU-accelerated UI framework”；README 明示 pre-1.0、breaking changes。
- crates/gpui/Cargo.toml feature image 包含 image/bmp,dds,exr,ff,gif,hdr,ico,jpeg,png,pnm,qoi,rayon,tga,tiff,webp + resvg/raster-images。
- crates/gpui/src/assets.rs：ImageDecodeLimits { max_image_bytes: 512*1024*1024, max_frame_bytes: 128*1024*1024 } 的 Default。
- crates/gpui_platform_windows/Cargo.toml：default features = gpui/default, d3d11, windows-manifest；依赖 accesskit_windows、windows（含 Win32_UI_Input_Ime、Win32_Graphics_Dwm 等）。
- crates/gpui_renderer_d3d11/src/directx_renderer.rs:71：const RENDER_TARGET_FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;；directx_atlas.rs:9 的 texture formats = B8G8R8A8_UNORM / R8G8B8A8_UNORM / R8_UNORM。
- docs/src/app/accessibility.md：GPUI 通过 AccessKit 提供 macOS/Windows UIA/Linux AT-SPI。
- crates/gpui_renderer_wgpu/README.md：wgpu renderer 用于 Linux 与浏览器后端（Windows 默认 d3d11），headless-renderer 也支持。

**crates.io 快照（2026-12-16 查得的最新版，仅候选未审计）**：image 0.25.10 · zune-image 0.5.0 · jxl-oxide 0.12.6 · exr 1.74.3 · resvg 0.51.0 · psd 0.3.5 · lcms2 6.3.0 · windows 0.101.0 · wgpu 31.0.1 · rawler 0.8.0 · libheif-rs 3.0.0 · libavif 0.15.0 · ravif 0.13.0 · sevenz-rust2 0.28.0 · zip 9.9.0 · unrar 0.5.8 · rusqlite 0.44.0 · cxx 1.0.206 · bindgen 0.73.2 · accesskit 0.25.2 · gpui-component 1.0.0。

**来源 URL**：

- GPUI repo: https://github.com/zed-industries/gpui ; crate: https://crates.io/crates/gpui ; docs: https://gpui.rs/docs/
- GPUI README: https://raw.githubusercontent.com/zed-industries/gpui/main/README.md
- GPUI accessibility: https://github.com/zed-industries/gpui/blob/main/docs/src/app/accessibility.md
- 各 crate: https://crates.io/crates/<name>

**未验证项（写明）**：GPUI 未在本机编译/运行（仅读源码快照）；crates.io 版本仅是当天最新、未做兼容/许可审计；所有性能阈值均为拟议验收线，不是 BandiView 官方数据；HDR10 本机无仪器。
