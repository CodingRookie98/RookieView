<p align="center">
  <img src="assets/icons/hicolor/128x128/apps/io.rookieview.RookieView.png" width="96" height="96" alt="RookieView icon" />
</p>

<h1 align="center">RookieView</h1>

<p align="center">
  基于 <strong>Rust + GPUI + wgpu</strong> 的轻量、高速、隐私优先本地看图器
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>简体中文</strong>
</p>

<p align="center">
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-v0.5.0-blue" alt="Version v0.5.0" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-blue" alt="License GPL-3.0-only" /></a>
  <a href="docs/LICENSE-CC-BY-4.0"><img src="https://img.shields.io/badge/docs-CC--BY--4.0-lightgrey" alt="Docs CC-BY-4.0" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="Platform Windows x64" />
  <img src="https://img.shields.io/badge/Linux-Experimental%20(Wayland%2FX11%20verified%20on%20WSL2)-orange" alt="Linux 实验性（WSL2 已验证 Wayland/X11）" />
</p>

---

**RookieView** 旨在提供一个启动快、渲染锐利、键盘优先、零遥测的开源本地看图器，长期功能基线对标 **BandiView v8.06 Professional**（`Build 35311`，详见 [ADR-0007](docs/project/decisions/0007-parity-baseline-bandiview-v8.06.md)）。

- **作者**：`CodingRookie98` · **官方仓库**：[https://github.com/CodingRookie98/RookieView](https://github.com/CodingRookie98/RookieView)
- **项目阶段**：`v0.5.0` 已发布（2026-12-30，`main` @ `577889a`，annotated tag `v0.5.0`）；`v0.6.0` 预发布候选位于 `feat/v0.6.0-archives`（压缩包只读直看、可选外部 RAR/CBR 管道、高级排序与 `BL-035` 原生格式关联 —— 待 Tier 3 CUA、可选真机 RAR5 CLI 与 `cbc5272` 跨屏 HDR 复测；遵循 SemVer 的 `0.x` 通过各独立 MINOR 功能版本持续演进，成熟后发布 `1.0.0`）

---

## 界面预览

<p align="center">
  <img src="docs/assets/preview-dark.png" width="880" alt="RookieView 深色主题与 EXIF 浮层、底部悬浮栏" />
  <br />
  <sub><em>深色主题：演示相册上的 EXIF 信息浮层（<code>Tab</code>）与底部悬浮操作栏</em></sub>
</p>

<p align="center">
  <img src="docs/assets/preview-dual-page.png" width="49%" alt="RookieView 浅色主题双页阅读模式" />
  <img src="docs/assets/preview-navigator-zh.png" width="49%" alt="RookieView 简体中文文件导航器网格视图与顶部缩略图胶片条" />
  <br />
  <sub><em>左：浅色主题双页阅读模式（L→R） &nbsp;·&nbsp; 右：简体中文文件导航器（网格视图）与新增的顶部缩略图胶片条</em></sub>
</p>

<p align="center">
  <img src="docs/assets/preview-meta-info-zh.png" width="49%" alt="RookieView 元数据信息弹窗（简体中文，深色主题）" />
  <img src="docs/assets/preview-settings-zh.png" width="49%" alt="RookieView 设置 → 查看与交互（含同名文件分组开关，简体中文，深色主题）" />
  <br />
  <sub><em>v0.2.0 新增：元数据信息弹窗 &nbsp;·&nbsp; 设置 → 查看与交互中的同名文件分组开关（简体中文 · 深色主题）</em></sub>
</p>

---

## 平台支持状态

| 平台 | 状态 | 说明 |
| :--- | :---: | :--- |
| **Windows 10 / 11 (`x86_64`)** | **主力支持** | 提供 Per-User 默认 / Per-Machine 安装版、绿色便携版、CLI 伴随程序、19 种内置格式 + 19 种相机 RAW 格式（`rv-codec-host` + `LibRaw 0.22.3`）与 Shell 关联。`v0.3.0` 交付线性 RGBA16F 色彩/HDR 管线与 Image/Zoom 面板；`v0.3.1`/`v0.3.2` 交付维护修复 `BL-070`–`BL-077`。`v0.4.1` 加固捕获内存/响应性（`BL-078`）、F2 重命名校验/暂存（`BL-079`）与窄窗溢出菜单（`BL-080`）。`v0.5.0`（2026-12-30 发布，`577889a`）交付原生 DX12 HDR 上屏、GPU 3D LUT、缓存治理、透明背景、RGBA 通道查看与 Ultra HDR 只读探测。物理 `>200 nits` 观感仍为 `PARTIAL`（无仪器测量），`cbc5272` 跨屏探测修复仅有单元/契约测试覆盖（真机 `AUO20ED ↔ XMI300C` CUA 复测待补，已排入 `v0.6.0` Tier 3；见[验收记录](docs/project/acceptance-v0.5.0.md)） |
| **Linux (`x86_64`)** | **实验性（WSL2 已验证 Wayland/X11）** | `v0.3.1` 启用 Wayland + X11 窗口后端，已在 WSL2 验证 Wayland/X11 真窗口与 XDG 用户级安装/卸载（`BL-071` / `BL-072` / `BL-074`；跟踪项 `BL-024`）。Linux 保持实验性并随 CI/WSL2 持续演进，计划在 `v0.10.0` 完成 `.deb`/AppImage 分发与全量 K3 验收后正式 GA。核心/图像/渲染 crate 保持跨平台（非 Windows 显示器 ICC 安全回退 sRGB）；全量 GUI 视觉验收尚未完成 |
| **macOS** | **暂未支持** | 暂无实测设备，仅保持核心模块（`rv-core` / `rv-image`）纯 Rust 零平台污染 |

---

## 已实现功能（`v0.5.0`）

### v0.5.0 原生 HDR 上屏与色彩闭环（2026-12-30，已发布 @ `577889a`）

- **Windows 原生 DX12 HDR 上屏（`BL-028` ③）**：路线 A 无归属 `WS_POPUP` DX12 Underlay（`NativeHdrPresenter`），优先 `scRGB (Rgba16Float / ExtendedSrgbLinear)`、回退 `HDR10/PQ (Rgb10a2Unorm / Bt2100Pq)`，支持主窗 `Transparent`/`Opaque` 动态切换、`DisplayConfig` + `DXGIOutput6` 遥测，Windows 默认优先选择 `Backends::DX12`。
- **`HDR Settings` 面板（`Alt+H`）**：只读屏幕/源图 HDR 状态，持久化 `HdrOutputMode`（关闭/自动/开启）、峰值/SDR 白电平覆盖预设及重置、`ToneMapOperator` 与会话级曝光 EV；顶栏 HDR 状态仅在原生 HDR 管线实际激活时高亮。
- **GPU `33³` 3D LUT 与缓存治理（`BL-067`、`BL-068`）**：以缓存的 287 KiB GPU 3D LUT 替代交互帧 CPU `moxcms` 区域变换（仅作用于前景）；3×3 色域矩阵下沉至 WGSL（`Rgba16F` 零额外 CPU 副本），补齐驱逐清理并将 `PreparedColorCache` 限制在 `256 MiB`。
- **透明通道背景与 RGBA 独立通道**：持久化 4 档（棋盘格/黑/白/主题色）与会话态 5 档（`RGB`/`R`/`G`/`B`/`A`，`Alpha` 绕过 EOTF/LUT/背景）；`Ctrl+C` 与 `Ctrl+Alt+S` 跟随所见通道与背景。
- **Ultra HDR / ISO 21496-1 只读探测**：零新依赖纯 Rust 探测并在「元数据信息」弹窗展示（完整线性光合成顺延至 `v0.7.0+`，跟踪见 `BL-084`）。

### v0.4.1 维护补丁（2026-12-28）

- **流式异步捕获与内存预算护栏（`BL-078`）**：移除整图 `f32` 卷积缓冲，`None` 走 O(1) 流式、`Soften` / `SoftenAndSharpen` 改用 `<= 5` 行 `RollingRowRing`，新增 `50 MP / 200 MB` 与 `64 MiB` 行环预算护栏及 `Vec::try_reserve_exact`，并将 CPU 滤镜/变换/色彩与剪贴板/落盘 I/O 卸载至 `background_executor()`，保留直通 Alpha 与 `Ctrl+C` 代次守卫。
- **F2 重命名加固（`BL-079`）**：Unicode 校验拦截 `CONIN$`/`CONOUT$`/`COM1–9`/`LPT1–9`/`COM¹⁻³`/`LPT¹⁻³`，改用 128-bit `SystemRandom` 无覆盖两步仅大小写改名并透传回滚诊断，修改扩展名时给出非阻断双语警告。
- **窄窗溢出折叠菜单（`BL-080`）**：顶栏与底栏在窄窗直至 `240 px` 最小宽度按断点（含 `< 290 px`）将隐藏控件折入受视口约束的 `...` 溢出菜单，并置于更新/What's New 横幅、OSD/Toast 与幻灯片徽章之上。

### v0.4.0 日常文件操作、剪贴板与幻灯片（2026-12-28）

- **升级版右键菜单与日常文件操作（`BL-030`）**：图像右键菜单顶部新增 7 图标快捷栏（图像、复制、另存、重命名、外部编辑器、在资源管理器中定位、关闭），并新增「复制图像」（`Ctrl+C`）、「另存可见图…」（`Ctrl+Alt+S`）、「从剪贴板粘贴」（`Ctrl+V`）与「重命名…」（`F2`）行；磁盘专属操作在剪贴板内存图上禁用，菜单在窄视口内自动钳位。
- **剪贴板复制/粘贴**：`Ctrl+C` 同时写入 `PNG` 与 `CF_DIB`，并对透明/半透明图像保留直通 alpha（预发布 400×300 alpha 复测中 0/120,000 像素差异）；`Ctrl+Shift+C` 复制当前文件路径；`Ctrl+V` 可将外部图像粘贴为内存图（本地化窗口标题 `Clipboard image` / `剪贴板图像`），也可打开粘贴的单个/多个文件路径，对空剪贴板、普通文本与损坏数据给出本地化提示。
- **另存可见图（`Ctrl+Alt+S`）**：将当前可见视口（布局、缩放平移、滤镜、色彩、HDR 色调映射、背景；不含菜单/OSD）原子写入为 PNG、JPEG、BMP、WebP 或 TIFF，使用同目录临时文件；默认文件名 `{stem}-visible.png`。
- **重命名弹窗（`F2`）**：默认选中主文件名，实时校验输入（非法字符、保留设备名、末尾点/空格、未更改名称与已存在目标），绝不覆盖已有文件，Windows 上支持仅大小写改名，并提示保持原名的伴随文件。
- **外部编辑器（`Ctrl+E`）**：在**设置 → 通用**中选择或清除外部编辑器；直接以图像路径为唯一参数启动该可执行文件（不经 shell），未配置、内存图与路径不存在/不可执行时给出本地化提示。
- **完整幻灯片面板、`--slideshow` CLI 与经典右键菜单增量（`BL-030`、`BL-036` Stage 1）**：1–9 秒间隔按钮、停止、重复、随机与翻页特效（无 / 淡入 / 滑动 / 翻转）持久化到配置；`Ctrl+1..9` / `Ctrl+0`；260 毫秒 Fade/Slide/Flip 转场与取消时安全释放；徽章/OSD 相互错开；`rookieview --slideshow[=<N>]` 启动；安装器经典 `RookieView >` 菜单为全部 47 个扩展别名与 `Directory` 增加本地化「用 RookieView 幻灯片播放」入口（卸载移除，应用与便携版不写注册表）。已在发布前通过 WSL2 与 Windows Tier 2 CUA（含 3 项定向复测）验证。

### v0.3.2 维护修复（2026-12-27）

- **OSD 自动消退计时协调（`BL-075`）**：删除弹窗或直接删除路径停用活动幻灯片后现重臂共享代际保护 OSD 消退截止时间（`refresh_osd_dismiss`）；复制/移动跳过伴随文件而清除提示后经 `sync_osd_dismiss` 取消陈旧计时器。
- **多窗口 CLI `--profile` 继承（`BL-076`）**：显式 `input_profile` / `esc_action` / `nav_boundary` 选择通过带按字段单调修订号的 `SharedCliOverrides` 与 `SharedWindowConfig` 跨窗口共享，New Window 继承最新有效配置与剩余掩码，较早窗口之后保存无关设置不会重新发布已被取代的旧选择；未编辑字段继续显示 CLI 临时值，并在其他设置持久化时恢复磁盘基线。
- **What's New 弹窗视口滚动（`BL-077`）**：高 DPI 下弹窗高度受视口约束，仅版本说明正文垂直滚动，标题栏与底部操作按钮保持可见。

### v0.3.1 维护修复（2026-12-26）

- **稳定性与 Linux**：启用 Wayland/X11 窗口后端，恢复真实 Linux 桌面窗口（`BL-071`）；修复懒加载弹窗重入 panic（`BL-070`）、短时 OSD 提示不自动消退（`BL-073`）、CLI `--profile` 覆盖泄漏至 `config.json`（`BL-066`）与 Linux 卸载残留空 `mimeinfo.cache`（`BL-074`）；同步 XDG 缓存契约（`BL-072`）与性能门禁注释（`BL-069`）。

### 图像解码与浏览
- **19 种内置图像格式 + 19 种相机 RAW 格式**：原有 10 种格式 —— PNG、JPEG（`.jpg` / `.jpeg`）、BMP、WebP、GIF、TIFF、ICO、TGA、QOI、PNM（基于 `image 0.25.10`）—— 加上 `v0.2.0` 新增的 9 个纯 Rust 解码器（**Radiance HDR**、**OpenEXR**、**DDS**、**JPEG XL**、**PSD**、**SVG**、**JPEG 2000**、**PCX**、**AVIF**），以及 `v0.2.3` 主包随附可替换 `LibRaw 0.22.3`（`LGPL-2.1-only`）与独立隔离沙箱 `rv-codec-host` 支持的 **19 种主流相机 RAW 格式**（`.dng`、`.cr2`、`.cr3`、`.nef`、`.nrw`、`.arw`、`.srf`、`.sr2`、`.orf`、`.rw2`、`.raf`、`.pef`、`.srw`、`.3fr`、`.erf`、`.kdc`、`.dcr`、`.mrw`、`.x3f`；按需懒启动、128 MiB 单文件上限、优先内嵌缩略图快速路径）。每条解码路径均做魔数校验、解码前尺寸/像素/内存限额与崩溃/panic 隔离；全格式具备自动 **EXIF 方向**修正以及全量结构化双语（`en` / `zh-CN`）错误本地化提示。
- **格式边界（如实披露）**：AVIF 仅接受严格 size-delimited OBU framing 的单序列头 reduced 静帧；JPEG XL 对所有编码（含 Modular/lossless）统一适用保守工作集上限（VarDCT 32 B/px、Modular 24 B/px，回退 32 B/px）及解码输出缓冲余量。**HEIC/HEIF** 暂不在进程内解码像素，也不内置 HEVC 软解 —— Windows 上通过 WIC 运行时探测检测系统是否安装 Microsoft HEIF 解码扩展，并返回清晰可读的提示。`v0.4.0` 不解码 `.psb` 与 `.clip`。
- **高速同目录浏览**：单层目录扫描与自然文件名排序，支持 `Left`/`Right`、`Home`/`End`、`PageUp`/`PageDown`、`Ctrl+O` 原生文件对话框与拖拽打开。
- **即时文件导航器（`Enter`）与顶部缩略图胶片条**：支持列表/网格双视图切换，按名称/日期/大小/类型排序与快速跳转；由独立 64 MiB `ThumbnailPool` 驱动的有界顶部胶片条（160×120 等比缩略图、点击同步选中、文件热替换后按文件戳自动失效缓存）。`v0.3.0` 起列表与网格均采用 `gpui::uniform_list` 虚拟滚动，仅渲染可视行及其缓冲窗口，渲染闭包仅持有弱引用子实体。
- **元数据信息弹窗**：只读分类模态框，可从 EXIF 浮层第 3 个文档按钮或右键菜单打开；按文件、图像、拍摄/EXIF、版权与备注列出字段（位深、像素格式、色彩空间、方向、镜头、曝光程序、测光、闪光灯、白平衡、作者、版权、GPS 等），支持一键**复制全部**。`v0.3.0` 在「图像」分组新增实际解码像素格式（`RGBA8` / `RGBA16F Linear`）、色彩空间/ICC 摘要（如 `Display P3 (ICC)`、`Rec.2020 PQ (cICP)`、`Linear Rec.709 (HDR)` 或 `sRGB`）、当前 ICC 模式，以及存在时的 `MaxCLL` / `MaxFALL` HDR 亮度信息。
- **可选同名文件分组（`JPEG 优先` / `RAW 优先`）**：默认关闭（`group_paired_files`）；开启后按目录与同名主干配对 `RAW+JPG` 与 `PSD+CLIP`，可在**设置 → 查看与交互**切换 `JPEG 优先` 或 `RAW 优先`，在导航器与 EXIF 浮层显示轻量组标签，明确标注 `.clip` 伴生文件暂不支持预览，并在删除确认框中列出全部同组受影响文件 —— 实际仅删除主显示图片，伴生文件安全保留。
- **书签与照片文件夹**：`Ctrl+B` 本地书签面板，以及 `1..=20` 可配置槽位的「复制到照片文件夹（Copy to Photo Folder）」，每个槽位新增 **Move（移动）** 与 **Open（打开目标文件夹）**。
- **导航细节补齐**：顶栏 `GPS` 按钮用当前图 EXIF 坐标打开 OpenStreetMap；底部可拖拽 **Scrubber** 进度条便于大目录快速跳转；排序面板新增 `Date taken`（拍摄日期）/ `Date created`（创建日期）升降序（无日期项排在最后）。

- **安全删除当前图片（`Delete` / `Shift+Delete`）**：`Delete` 默认将当前主图移至系统回收站，并弹出确认框（可勾选「以后移至回收站时不再提示」）；`Shift+Delete` 临时触发一次性永久删除，始终强制确认。默认删除方式与确认策略可在**设置 → 查看与交互**中修改。双页模式仅删除当前主图并按当前排序补位邻图；目标位置不支持回收站时弹窗提供「取消 / 改为永久删除」，绝不静默降级。`Backspace` 刻意不绑定删除。

### 色彩管理、HDR 管线与图像效果（`v0.3.0`）

- **线性 RGBA16F GPU 管线**：HDR（Radiance HDR、OpenEXR）、10 位 HDR AVIF、高位深/浮点 JPEG XL 与 cICP HDR PNG 解码为线性 `Rgba16F` 像素（`PixelBuffer::{Rgba8, Rgba16F}` + `ColorInfo`）。WGSL 管线在线性光空间完成精确 sRGB EOTF/OETF、不裁切高光的 Bicubic/Lanczos3 重采样、柔化/柔化并锐化滤镜、反相、原色/灰度/棕褐、线性亮度/对比度/饱和度/伽马、曝光 EV，以及 BT.2408/Reinhard/裁切 HDR→SDR 色调映射，并为恒等 SDR 渲染保留快速路径。可从 PNG、JPEG、WebP、TIFF、GIF、JPEG XL、AVIF 提取嵌入式 ICC 与 cICP/cLLI/mDCV 元数据。
- **ICC 色彩管理 `关闭` / `sRGB` / `显示器`**：基于 moxcms 0.8.2 的色彩转换，嵌入与显示器配置设 4 MiB 上限、解析 panic 隔离，配置缺失、超大或损坏时安全回退 sRGB。Windows 通过 `GetICMProfileW` 查询当前活动显示器 ICC 配置并在诊断信息中报告可用性，路径严格脱敏；非 Windows 平台安全回退 sRGB。缩略图与预取保留 `Rgba16F`，GPU 表面零 8 位降采样直接上传，显示器模式对缩略图应用当前屏幕配置。
- **图像/缩放面板、快捷键与会话作用域**：**Image** 面板保留适应/阅读/重采样/变换/主题分区，并新增持久化滤镜（无/柔化/柔化并锐化）、会话级色彩效果与调整（反相、原色/灰度/棕褐、亮度/对比度/饱和度/伽马步进控制与可点击进度条、一键重置、图像按钮非默认指示点）、持久化 ICC 模式、HDR→SDR 色调映射与曝光 EV；**Zoom** 面板新增 -1%/+1% 精细步进、25/50/100/150/200/400% 预设、适应窗口/宽度/高度、固定缩放级别（`Ctrl+K`）与固定滚动位置。`Ctrl+Shift+I` 循环 ICC 模式并显示本地化 OSD，`Ctrl+K` 切换固定缩放级别并显示本地化 OSD。`AppConfig` 持久化 `image_filter`、`color_management_mode` 与 `tone_map_operator`；视觉色彩调整及缩放/滚动锁定仅驻留会话，绝不写入 `config.json`。`v0.3.0` 的线性管线输出至 SDR 表面；原生 HDR10 显示与 `HDR Settings` 面板未纳入 `v0.3.1`（该版为缺陷修复维护版），按 2026-12-27 方案 A 排期重整改排至 `v0.5.0`（[路线图](docs/project/roadmap.md)）。
- **截断 JPEG 防护（BL-065）**：JPEG 解码按完整 iMCU 行校验；至少保留一整行完整数据的部分截断帧会解码并记录警告，完整但缺少 EOI 的帧可接受，而零完整行或畸形截断流返回结构化解码错误，避免误渲染损坏图像。

### 阅读模式、交互与渲染
- **GPU 加速视口（`wgpu`）**：线性 Rgba16Float / Rgba8 离屏管线、Lanczos3 / Bicubic 高质量重采样与后台预解码预取池（Prefetch Pool）。
- **视口操作与变换**：适应窗口（`0`）、`1:1` 原始大小（`1`）、光标锚定滚轮缩放、拖拽平移、90°/180° 旋转、水平/垂直翻转、全屏（`F11` / 双击，`Esc` 退出）。
- **双页阅读模式**：支持 `L→R` / `R→L` 双页并排、封面单独显示（`cover_separate`）与左右互换（`7`）。
- **动图与幻灯片**：GIF / 动画格式播放控制栏（播放/暂停、调速、分段进度条）与幻灯片模式（含进度徽章）。
- **键鼠预设**：支持 `BandiViewDefault` 与 `ClassicZoom` 两套操作方案。

### 界面、主题与本地化
- **可扩展设置中心（`Ctrl+,` / 文件菜单 / 右键菜单）**：左栏分类（`通用`、`查看与交互`、`照片文件夹`、`更新`、`诊断`）并预留后续扩展槽位；集中暴露主题、语言、输入方案、Esc 行为、边界策略、照片文件夹可视化管理（上限 20）、更新频道/自动化、调试日志、GPU/预取缓存预算、高级清单 URL 重置，以及“需重启生效”徽章与“立即重启”。`关于`（`F1`）瘦身为纯信息展示并保留“打开设置”“查看当前版本变更”。
- **无边框自适应外壳**：32px 标题栏 + 34px 响应式菜单栏，支持隐藏外框（`Space`）、迷你标题栏（`Alt+Enter`）、全屏边缘自动显隐底部悬浮栏（带锁定与退出宽限）。
- **明暗主题**：`System`（跟随系统外观实时切换，默认）、`Dark`（`#202020`）、`Light`（`#f3f4f6`）。
- **信息浮层与提示**：左上角可切换 EXIF / 文件元数据面板（`Tab`），顶部三枚圆钮（关闭、复制元数据、打开元数据信息弹窗），右上角缩放百分比与目录边界跳转提示（`↑`/`↓`），右键上下文菜单。
- **双语国际化（Fluent）**：内置 **English** 与 **简体中文**（`Auto` 自动检测系统语言，运行时无缝切换）；`v0.3.0` 为全部新增 Image/Zoom 控件、OSD、MetaInfo 色彩字段与显示器回退提示补齐双语条目。
- **弹窗懒加载与外壳模块化（`v0.3.0`）**：FileNavigator、Settings、MetaInfo、Update 弹窗改为按需创建的懒加载子 Entity，关闭即释放缓存并局部重绘（如更新下载进度）；`ViewSnapshot` 收敛为紧凑分组投影，`shell.rs` / `shell_actions.rs` / `shell_effects.rs` / `chrome/menubar.rs` 均守住 700 行上限。
- **应用图标与品牌资产**：全尺寸圆角透明图标，已嵌入 Windows EXE、任务栏、标题栏与安装向导。
- **单色 SVG 图标体系**：窗口外框与弹窗符号统一为内嵌 Lucide（ISC）线性 SVG 图标，随 Dark/Light 主题调色板着色，并精修菜单顶部快捷栏、行高与悬停态。

### 部署、CLI、更新与隐私
- **三种 Windows 部署模式**：Per-User 默认安装（免 UAC）、Per-Machine 全机安装（可选）、绿色便携版（`portable.flag`），安装版与便携版完全隔离、互不干扰。
- **双可执行程序**：主程序 `rookieview.exe`（GUI 子系统，双击启动无控制台黑框）+ 伴随命令行 `rookieview-cli.exe`（控制台子系统，用于脚本可靠捕获 `--version` 与退出码）。
- **隐私优先本地诊断与更新**：纯本地运行、零遥测；默认日志路径脱敏（`<redacted>.<ext>`），支持按日 + 5 MiB 双维度轮转且保留 14 份（`rookieview.log`）与崩溃报告（`crash-*.log`，`--debug-log` 仅放开 `rv_*` 目标），并在**设置 → 诊断**提供一键导出脱敏诊断包（`.zip`）；HTTPS 双频道（`Stable` / `Preview`）更新提示（带 24h 冷却与跳过版本）。
- **Ed25519 签名应用内更新（Windows）**：对 `channels.json.sig` 进行 Fail-Closed 验签、逐跳 HTTPS 域名白名单校验、精确大小与 SHA-256 校验、流式进度与取消；`UpdateMode` 四档自动化（默认 `CheckOnly`，失败按 1h → 6h → 24h 退避），安装版静默更新（`/CURRENTUSER` / `/ALLUSERS`），便携版通过 `rookieview-updater.exe` 执行白名单 rename-swap 并支持自动回滚（`v0.2.2 → v0.2.3` 便携版因白名单新增 `rv-codec-host.exe` 与 `raw_r.dll` 需从 Releases 页手动覆盖升级一次）；Per-Machine 安装的退出自动应用自动降级为提示，不弹出 UAC。
- **双语 What's New**：编译期内嵌离线 `release-notes/vX.Y.Z.json` 中英双语亮点，在更新弹窗与升级后首次启动展示一次（空屏 / `--post-update` 启动弹出窗口，带图片参数启动仅显示非阻塞顶部提示条；全新安装不弹出）。
- **Windows Shell 集成（安装器任务）**：为文件与文件夹提供经典 `RookieView >` 级联右键菜单（v0.4.0 为全部 47 个扩展别名与 `Directory` 增加本地化「用 RookieView 幻灯片播放」入口），并把 RookieView 注册为全部 19 种内置格式及 19 种相机 RAW 格式（20 个 ProgID、47 个扩展名别名，含 `RookieView.Image.raw`）的 `Open with` / 默认应用候选——**不改变现有默认应用**，卸载完整清理，便携版不写注册表。`.psb`、`.clip` 与 HEIC/HEIF 不注册。

> 完整版本变更记录见 [CHANGELOG.md](CHANGELOG.md)。

---

## 规划中功能（Roadmap）

`v0.5.0`（2026-12-30，tag `v0.5.0` @ `577889a`）交付 Windows 原生 DX12 HDR 上屏（`BL-028` ③）、`HDR Settings` 面板、GPU `33³` 3D LUT（`BL-067`）、`PreparedColorCache` 治理（`BL-068`）、透明背景、RGBA 通道查看与 Ultra HDR 只读探测。后续 `BL-082` 依赖补丁（`cf44235`）恢复零豁免安全公告门禁。`v0.4.1`（2026-12-28）为维护补丁，加固捕获内存与响应性（`BL-078`）、F2 重命名校验与暂存（`BL-079`）及窄窗溢出折叠菜单（`BL-080`）。`v0.4.0`（2026-12-28，tag `v0.4.0` @ `4af29c1`）交付日常文件操作、剪贴板复制/粘贴、另存可见图、F2 重命名弹窗、可配置外部编辑器、完整幻灯片面板与转场、`--slideshow` CLI 与经典右键菜单幻灯片增量。`v0.3.2`（2026-12-27）交付 `BL-075` / `BL-076` / `BL-077` 维护修复。下一开发阶段为 `v0.6.0`（[实施计划](docs/project/plans/2026-12-30-v0.6.0-plan.md)）。**方案 A** SemVer 排期规矩（PATCH 严禁预排新功能，每个功能分期各占独立 MINOR）以 [docs/project/roadmap.md](docs/project/roadmap.md) 为权威：

| 计划版本 | 主题 | 规划范围 |
| :--- | :--- | :--- |
| **`v0.3.2`**（PATCH，2026-12-27 已发布） | 维护补丁 | `BL-075` OSD 计时协调、`BL-076` 多窗口 CLI `--profile` 继承、`BL-077` What's New 视口滚动 |
| **`v0.4.1`**（PATCH，2026-12-28） | 维护补丁 | `BL-078` 流式异步捕获与预算护栏、`BL-079` 重命名加固、`BL-080` 窄窗溢出菜单 |
| **`v0.4.0`**（MINOR，2026-12-28 已发布） | 日常文件操作、剪贴板与幻灯片完整版 | 已实现：`BL-030` 全量（7 图标右键菜单、图像/路径剪贴板、F2 重命名、定位、`Ctrl+E` 外部编辑器、完整 1–9 秒 / 停止 / 重复 / 随机 / 无·淡入·滑动·翻转 幻灯片）+ `Ctrl+Alt+S` 另存可见图 + `BL-036` 经典右键增量 + `--slideshow` CLI |
| **`v0.5.0`**（MINOR，2026-12-30 已发布 @ `577889a`） | 原生 HDR10/PQ 上屏与色彩闭环 | 已交付：`BL-028` ③ `NativeHdrPresenter` + `HDR Settings`（`Alt+H`）+ 透明背景 4 档 + R/G/B/A 5 档通道 + Ultra HDR 只读探测 + `BL-067` / `BL-068` |
| **`v0.6.0`**（MINOR，下一开发阶段） | 压缩包直看与高级排序 | 已规划、进行中：内置纯 Rust 宽松许可 ZIP/CBZ/7Z/CB7/TAR（含加密/嵌套）+ 可选探测用户本机 `7-Zip`/`WinRAR` 只读管道支持 RAR/CBR（零非自由库随包）+ `BL-029` ② + `BL-035` 增量 + `cbc5272` 真机 CUA 复测（见[计划](docs/project/plans/2026-12-30-v0.6.0-plan.md)） |
| **`v0.7.0`**（MINOR） | Webtoon 漫画模式与阅读/窗口增强 | `BL-029` ① + 双页封面页 `Shift+S` + 拉伸小图 + 窗口边框/尺寸控制 + 书签管理器 `F3` + 文件夹同步监听 + AI Prompt/动画信息 |
| **`v0.8.0`**（MINOR） | 批量图像转换器与 CLI 流水线 | `BL-031` + `BL-036` 增量 |
| **`v0.9.0`**（MINOR） | Windows 深度 Shell 集成、壁纸与打印 | `BL-036` Stage 2 + `BL-032` |
| **`v0.10.0`**（MINOR） | 完整设置中心、Linux 桌面正式化与 RC 加固 | `BL-033` / `BL-035` / `BL-036` + Linux 正式化 `BL-004` / `BL-024` / `BL-025` + `BL-009` / `BL-042` / `BL-058` / `BL-005` / `BL-069` |
| **`v1.0.0`**（MAJOR） | BandiView v8.06 全功能等价稳定版（GA） | 经 RC 冻结公共契约后发布，达成 BandiView `v8.06` 全功能等价稳定版 |

**长期按需池（On-Demand / Post-1.0）**（不纳入 `v0.4.0`–`v1.0.0` 承诺排期）：`BL-001`、`BL-003`、跨平台 HEIC 独立解码、`.clip`/`.psb` 完整解析与 macOS 移植。详见 [docs/project/roadmap.md](docs/project/roadmap.md)。

---

## 安装与快速开始（Windows x64）

- **运行环境**：Windows 10 / Windows 11（64 位 `x86_64`），需要 **Microsoft Visual C++ 2015–2022 Redistributable (x64)**（`VCRUNTIME140.dll`）；未安装时，安装向导会主动检测并引导下载。
  - *为何暂不静态链接 CRT（`/MT`）*：绝大多数 Windows PC 已预装该运行库；保持 `/MD` 避免与 MSVC 运行库工具链及未来进程外原生插件伴随程序产生跨 DLL 堆冲突。
- **安装向导**（`RookieView-v0.5.0-win-x64-setup.exe`）：支持简体中文与 English，默认 Per-User 安装至 `%LOCALAPPDATA%\Programs\RookieView\`，卸载时默认保留用户数据，并可原地升级旧版且保留配置。**Shell 集成** 任务（默认启用）会添加经典 `RookieView >` 级联右键菜单（含全部别名与文件夹的「用 RookieView 幻灯片播放」），并把 RookieView 注册为 20 类格式（47 个扩展名别名，含 19 种相机 RAW）的 `Open with` / 默认应用候选（不会抢占现有默认关联）。当前可执行文件尚未购买代码签名证书，首次运行可能触发 Windows SmartScreen 提示。
- **绿色便携版**（`RookieView-v0.5.0-win-x64.zip`）：解压即用，内置 `portable.flag`、`rookieview-updater.exe`、`rv-codec-host.exe` 与 `raw_r.dll`，配置/缓存/日志及更新暂存全部保存在 `<exe_dir>\data\` / `<exe_dir>\.update\`，且不写任何注册表项。（注：`v0.2.2` 便携版需从 Releases 页手动覆盖升级至 `v0.2.3` 或更高版本；`v0.2.3+`（含 `v0.5.0`）因未新增可执行文件，支持应用内无缝更新。）
- **脚本查询版本**：请调用控制台伴随程序 `rookieview-cli.exe --version`。

完整目录布局、日志脱敏规则与卸载说明见：[安装、目录布局与卸载指南](docs/guides/installation-and-data.md)。

> **Linux 用户说明**：Linux 为**实验性**支持（`v0.3.1` 已在 WSL2 验证 Wayland/X11 真窗口与 XDG 安装/卸载；`v0.3.2` 已完成 WSL2 全量构建与测试复验；`v0.4.0` 与 `v0.5.0` 在 WSL2 `ubuntu_dev` 通过 K1/K2/核心 K3 冒烟 —— WSLg 受限的 Portal/指针项仍未验证）。发布流水线产物为 `RookieView-v0.5.0-linux-x64.tar.gz`；仓库内保留 `installer/linux/install-user.sh` 供 XDG 用户级安装与源码体验。Linux 正式 GA（`.deb/AppImage` 分发与全量 K3 验收）计划在 `v0.10.0` 达成，此前尚未正式发行，全量 GUI 视觉验收尚未完成。

---

## 隐私与安全

- **零遥测、零云端上传**：看图、书签与日志完全保留在本地。
- **默认日志脱敏**：默认级别下本地目录与文件名记录为 `<redacted>.<ext>`，仅在显式开启 `--debug-log` / `RV_LOG=debug` 时输出详细诊断路径。
- **签名更新**：更新清单使用编译期内置的 Ed25519 公钥验签（Fail-Closed）；下载必须通过 HTTPS 白名单主机、精确大小与 SHA-256 校验后才进入暂存或安装。签名私钥仅保存在 GitHub Actions Secret `RV_UPDATE_SIGNING_KEY`。
- **安全漏洞报告**：请勿在公开 Issue 披露细节，参阅 [SECURITY.md](SECURITY.md)。

---

## 从源码构建与验证

Windows 下建议使用仓库内置脚本（自动加载 MSVC `vcvars64.bat`，避免与 `link.exe` 冲突）：

```powershell
.\scripts\ci\local-check.ps1
```

该脚本依次执行：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked` 和 `cargo build --release -p rv-app --locked`。如需一并构建随包分发的 `LibRaw 0.22.3` 动态库与独立解码宿主：

```powershell
.\scripts\native\build-libraw.ps1
# 加载 MSVC vcvars64.bat 并前置 nasm-2.16.03 到 PATH 后执行：
cargo build --release -p rv-app -p rv-codec-host --locked
```

依赖合规与公告审计：

```powershell
cargo deny --locked check
cargo audit
```

---

## 开源治理模式（Open Source, Closed External PRs）

RookieView 采用与 SQLite / Litestream 类似的**开源但关闭外部 PR** 治理模式：
- 源代码以 **`GPL-3.0-only`** 完全开源，欢迎审计代码、自由 Fork 与按许可再分发。
- 项目由单人维护者 + AI 智能体团队统一维护，**不接收外部代码或翻译 Pull Request**。
- 欢迎通过 **GitHub Issues / Discussions** 反馈 Bug（附版本号与脱敏日志）、提交界面词条纠错/新语言诉求或讨论功能建议，详见 [CONTRIBUTING.md](CONTRIBUTING.md)。

---

## 许可证、归属与文档

- **代码许可**：[`GPL-3.0-only`](LICENSE)（详见 [ADR-0008](docs/project/decisions/0008-relicense-gpl-3.0-only.md)；保留 [`NOTICE`](NOTICE) 与署名要求见 [`ATTRIBUTION.md`](ATTRIBUTION.md)。如需闭源商业授权，可联系维护者单独洽谈）
- **文档许可**：本项目原创文档采用 [`CC-BY-4.0`](docs/LICENSE-CC-BY-4.0)（具体适用范围见 [docs/index.md](docs/index.md)）
- **第三方声明**：依赖与资产清单见 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)；完整许可原文见 [`THIRD_PARTY_LICENSES.txt`](THIRD_PARTY_LICENSES.txt)（第三方依赖仍严格保持宽松/GPL-3.0 兼容，双许可依赖选用宽松分支如 `Apache-2.0`）
- **商标与图标**：[`TRADEMARK.md`](TRADEMARK.md) · [`assets/icons/README.md`](assets/icons/README.md)
- **文档入口**：[docs/index.md](docs/index.md) · [更新日志](CHANGELOG.md) · [项目计划区](docs/project/README.md) · [路线图](docs/project/roadmap.md)
