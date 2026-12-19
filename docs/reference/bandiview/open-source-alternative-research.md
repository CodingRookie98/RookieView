# BandiView 功能调研与开源替代评估（RookieView 参考副本）

> **RookieView 收录说明（2026-12-16）**
> - 原文：<external-reports-repo>/reports/bandiview_research_20261212/research_report_20261212_bandiview_open_source_alternative.md（2026-12-12）
> - 原文全文收录。原文的引用格式/来源编号保留；其与 feature-matrix 的口径差异及 12-15 后的修正，以 [文档核对报告](../../analysis/2026-12-16-bandiview-doc-crosscheck.md) 为准。
> - 本报告里的开源项目内容另已抽出、补充源码级调研，见 [开源竞品技术参考](../open-source/README.md)。


- 调研日期：2026-12-12
- 调研对象：BandiView（Bandisoft）v8.06，Windows 10/11 64-bit
- 调研问题：BandiView 免费版有哪些功能与限制？开源社区是否存在可替代软件？
- 一句话结论：有开源替代品，但没有单一软件能在全部功能上 1:1 等价；最接近的单款是 JarkViewer，压缩包/漫画场景需搭配 NeeView 或 PicView。

## Executive Summary

- **BandiView 的定位**：BandiView 是 Honeyview 的后续图像查看器，当前版本 v8.06（2026-12-09），仅支持 Windows 10/11 64 位；它把图片浏览、压缩包直读、漫画双页/网络漫画模式、HDR 输出、RAW/PSD/CLIP 查看和批量转换集中在同一个轻量程序里 [1][2]。
- **免费版的真实限制**：免费版是 Trial（共享软件），个人非营利可免费使用，商业用户只能限时评估；界面有广告，HDR 输出仅专业版可用（免费版打开 HDR 照片会以 SDR 显示），HEIC/CLIP 格式仅专业版支持，网络漫画模式在免费版会持续显示付费提示，批量转换速度也被限制 [2][3][4][8]。
- **开源社区的现状**：没有发现一款开源软件同时覆盖“真实 HDR 输出 + 压缩包直读 + 网络漫画模式 + CLIP + 批量转换”全部能力。JarkViewer（GPL-3.0，Windows）在 HDR 与实际看图体验上最接近；PicView（GPL-3.0）覆盖压缩包/漫画和现代格式但没有 HDR；NeeView（MIT）擅长压缩包/PDF/翻书阅读但没有 HDR；ImageGlass 10 只有 HDR Tone Mapping（面向 SDR 显示器的色调映射），且压缩包支持仍是未完成需求 [14][16][20][23][33]。
- **推荐路径**：以 JarkViewer 作为主替代；如果必须保留 CBZ/CBR/ZIP/RAR 漫画阅读，再加装 NeeView 或 PicView 组成双软件方案。只选一款且 HDR 是硬指标时选 JarkViewer；只选一款且压缩包漫画是硬指标时选 PicView（格式更全）或 NeeView（翻书体验更专注）。

**Primary Recommendation:** 先部署 JarkViewer 做 HDR 与日常看图主程序；压缩包/漫画需求用 NeeView 或 PicView 补位，不追求单款 100% 等价。

**Confidence Level:** 高（BandiView 官方功能与授权信息）、中高（开源项目的 README/Release 自述），但未做本机实测，HDR 输出与边缘格式需在目标机器上验收。

---

## Introduction

### Research Question

用户所在系统目前使用 BandiView 免费版，HDR 等功能受限，希望完整了解 BandiView 的功能情况，并在开源社区寻找替代软件，最终回答“有没有开源替代品”。本报告把“BandView”按 BandiView 处理，把“免费版”按 BandiView Trial 处理。

### Scope & Methodology

调研范围限定为 Windows 桌面图片查看器，重点比较：图片格式覆盖、HDR 输出、压缩包/漫画阅读、图像编辑与批量处理、系统集成（资源管理器缩略图、命令行、外部编辑器）、授权与维护活跃度。资料来源包括 BandiView 官方产品页与帮助中心、各开源项目的 GitHub README/Release/Issue/许可证文件；截至 2026-12-12 共核验 30 余个页面与仓库。

未纳入范围：具体采购价格谈判、企业软件合规审查、非 Windows 平台替代、闭源免费软件（如 XnView MP、IrfanView）的详细对比。功能判断以官方文档为准；未在本机安装测试的项目会标注为“项目自述/待实测”。

### Key Assumptions

- 假设“HDR”指在 HDR10 显示器上以 HDR 方式输出，而不是把 HDR 内容压到 SDR 显示器上的色调映射。BandiView 的专业版 HDR 输出属于前者，ImageGlass 10 的 HDR Tone Mapping 属于后者。
- 假设用户所在环境是商业/组织环境。BandiView 免费版对商业用户只允许限时评估，这一点直接影响“免费版能否长期使用”的判断 [4]。
- 假设开源许可证以 OSI 认可许可证为准；GPL-3.0 与 MIT 都可内部使用，但对外分发修改版时需要遵守对应义务。
- 假设项目 GitHub 星数、Release 日期与 README 功能清单只代表调研时点，后续版本可能变化。

---

## Main Analysis

### Finding 1: BandiView 的产品定位与版本模型

BandiView 是 Bandisoft 的图像查看器产品线，官方将其定义为“Honeyview 的后续图像查看器”，继承 Honeyview 的轻量、快速和压缩包直读能力，并增加 HDR、AVIF/JXL/EXR、HEIC、CLIP Studio Paint 等新格式支持 [1]。当前版本为 v8.06（2026-12-09），只提供 Windows 10/11 64 位版本 [1][2]。

授权模式是“共享软件 / 商业软件”：免费版（Trial）不需要付费，但 Bandisoft 的许可政策明确写明，家庭用户应仅将试用版用于非营利目的，商业用户应仅在有限时间内用于评估；专业版（Pro）按计算机授权，一个许可证仅允许一台计算机使用，另有多 PC 授权与批量折扣 [4][5]。这意味着在组织内部长期、大规模使用免费版并不符合其许可条款。

### Finding 2: BandiView 功能全景

BandiView 的功能可以分成六组：浏览与阅读、格式支持、压缩包与漫画、HDR、图像处理与转换、系统集成。官方版本对比表与帮助中心给出的能力如下 [2][6][7][8][9][10][11][12][13]。

#### 2.1 浏览与阅读

- 文件夹与压缩包内翻页、上一张/下一张、首张/末张、随机跳转、上一个/下一个文件夹或压缩包；支持书签、最近书签、EXIF 信息、GPS 坐标地图跳转 [6]。
- 视图模式：100% 原始尺寸、适合窗口、适合宽度、智能双页（左→右 / 左←右）、网络漫画模式、拉伸小图像、双页方向切换、缩放锁定、1% 步进缩放 [6]。
- 幻灯片：Ctrl+1 到 Ctrl+9 设定 1–9 秒间隔，支持命令行 -ss 与开机自启批处理 [6][13]。
- 动画控制：上一帧/下一帧、首帧/末帧、播放/暂停；全屏、最大化、窗口置顶、隐藏标题栏/控制栏/边框、多窗口 [6]。
- 图像处理快捷键：柔化、柔化并锐化、反相、伽马校正、垂直翻转、水平翻转、透明背景切换、灰度、棕褐色、顺/逆时针旋转、90°/180° 旋转 [6]。
- 文件操作：复制图像/EXIF/路径/当前可见图像、删除到回收站、永久删除、重命名、打印、设为桌面背景、用外部编辑器打开 [6]。

#### 2.2 图像格式

免费版与专业版都支持 BMP、JPG、GIF、PNG、PSD、DDS、JXR、WebP、J2K、JP2、TGA、TIFF、PCX、PGM、PNM、PPM、BPG、DNG、CR2、CRW、NEF、NRW、ORF、RW2、PEF、SR2、RAF，以及 Animated GIF/WebP/BPG/PNG；还支持 AVIF、JXL、EXR、QOI、ICO、SVG、最新 RAW 格式与 Animated AVIF [2]。专业版额外支持 HEIC（HEIF/HIF）与 Clip Studio Paint（CLIP）[2]。最大分辨率在 Trial/Pro 中均标为无限制 [2]。

#### 2.3 压缩包与漫画

BandiView 可直接打开 ZIP、RAR、7Z、LZH、TAR、CBR、CBZ、ALZ、EGG、CAB、TGZ、LHA、ISO、UDF、ZPAQ、ZIPX、ZSTD 等压缩格式，压缩包内的图片可以像文件夹一样翻页；命令行还支持 -p:密码 打开加密压缩包 [2][7]。这是它相对多数开源看图软件最明显的差异点之一。

漫画阅读方面，BandiView 提供智能双页（LTR/RTL）、封面分离（Shift+S）、网络漫画纵向流模式；网络漫画模式可把文件夹内所有图片当成一个垂直流，并实时刷新正在编辑的 PSD/PSB/CLIP 文件 [8]。官方帮助明确说明该模式在试用版中也可用，但屏幕中央会一直显示需要付费许可证的信息 [8]。

#### 2.4 HDR

BandiView 的 HDR 输出是专业版付费功能 [3]。官方列出的 HDR 格式包括：Ultra HDR JPEG、AVIF、EXR、JXR（HDP/WDP）、HEIC（HEIF/HIF）、HDR PSD（32bit）、HDR DDS、HDR JXL、HDR PNG（cICP）、Radiance HDR；RAW（DNG/CRW/ARW 等）与 HDR TIFF 暂不支持 HDR 输出，会以 SDR 显示 [3]。

HDR 查看的硬性条件包括：Windows 10/11、HDR10 显示器、支持 HDR 的显卡、Windows HDR 设置已开启、视频输出设为 DirectX；若改用 GDI 输出，HDR、翻页效果等会被禁用 [3][11]。免费版可以打开 HDR 照片，但官方 FAQ 明确回答“会以 SDR 显示” [3]。

#### 2.5 图像处理与批量转换

BandiView 内置图像转换器，可批量转换格式与尺寸；专业版标称比试用版和 Honeyview 快 10 倍，并支持 HEIC→Any、Clip→Any、Any→AVIF 的快速转换，试用版为慢速 [2]。此外还有照片文件夹（最多 20 个目标文件夹，Alt+数字复制、Ctrl+Alt+数字移动）、RAW/JPG 分组（也支持 PSD/CLIP 分组）、资源管理器缩略图、外部编辑器、设置导出/导入与快捷键自定义 [2][6][9][10][12]。

#### 2.6 系统集成与技术细节

- 默认使用 DirectX 12 输出，硬件加速异常时可切换 GDI；GDI 模式下 HDR、翻页效果等视觉功能会被禁用 [11]。
- 支持 HiDPI（DPI 感知）与多显示器色彩管理（ICM），并可查看 Stable Diffusion 生成的图像提示词（两者在 Trial/Pro 均提供）[2]。
- 可为 Windows 资源管理器补充其未支持预览的图片格式缩略图 [12]。
- 命令行支持文件、文件夹、压缩包、递归子目录、全屏、幻灯片、指定页、窗口位置等参数 [7]。

### Finding 3: 免费版（Trial）的真实限制

官方版本对比表和帮助页面的限制可以归纳为下表 [2][3][4][8]。

| 能力 | 免费版（Trial） | 专业版（Pro） |
|---|---|---|
| 平台 | Windows 10/11 64-bit | Windows 10/11 64-bit |
| 授权 | 个人非营利免费；商业仅限限时评估；有广告 | 付费；一机一授权；可购多 PC 授权 |
| 基础格式与 AVIF/JXL/EXR/QOI/ICO/SVG | 支持 | 支持 |
| HEIC（HEIF/HIF）、CLIP | 不支持 | 支持 |
| 压缩包格式（ZIP/RAR/7Z/CBZ/CBR 等） | 支持 | 支持 |
| 最大分辨率 | 无限制 | 无限制 |
| HDR 输出 | 仅 SDR 显示 HDR 图片 | 支持 HDR10 输出（多格式） |
| 网络漫画模式 | 可用，但中央持续显示付费提示 | 完整可用 |
| 批量图像转换器 | 慢速 | 快速（10 倍），含 HEIC→Any、Clip→Any、Any→AVIF |
| 广告 | 有 | 无 |
| HiDPI、多显示器 ICM、SD 提示词 | 支持 | 支持 |
| 照片文件夹、RAW+JPG 分组、资源管理器缩略图、幻灯片、命令行 | 支持 | 支持 |

结论很直接：免费版并不是“功能残缺的试用版”，它在常规格式、压缩包、浏览、照片文件夹等大部分能力上可用；真正影响专业使用的限制集中在 HDR 输出、HEIC/CLIP、去广告、批量转换速度和商业授权。如果用户当前最在意 HDR，那么免费版与专业版的差距是结构性的，不是设置问题。

### Finding 4: 开源替代候选筛选

按“OSI 认可许可证 + Windows 可运行 + 仍在维护 + 具备图片浏览器形态”筛选后，候选集中在 JarkViewer、PicView、NeeView、ImageGlass 四个通用型项目，以及 tev、HDRView 两个技术型 HDR 查看器。另有一个较新的 Luma HDR Photo Viewer，但成熟度与格式覆盖不足，暂不作为主推荐 [14][16][20][22][26][27][28]。

| 软件 | 许可证 | 平台 | HDR 实际输出 | 压缩包/漫画 | 编辑/批处理 | 主要短板 |
|---|---|---|---|---|---|---|
| JarkViewer | GPL-3.0 | Windows 10/11 x64 | 支持（默认开启，多格式） | 未提供压缩包直读 | 编辑标注、批量处理、打印、音视频播放 | 无 Webtoon、无 CLIP、无压缩包 |
| PicView | GPL-3.0 | Windows/macOS | 不支持（Issue #310 仍开放） | 支持 CBZ/CBR/CBT/ZIP/RAR/TAR 等 | 批量转换/缩放、效果、EXIF 编辑、PDF 导出 | 无 HDR、5.3 移除幻灯片 |
| NeeView | MIT | Windows 10 64-bit+ | 未提供 | 支持 ZIP/RAR/7Z/CBR/CBZ/CB7、递归压缩包、PDF | 以阅读为主，无批处理编辑器 | 格式少、无 HDR |
| ImageGlass 10 | GPLv3（Classic；Pro 另售） | Windows/macOS/Linux | HDR Tone Mapping（面向 SDR 显示） | 压缩包支持 Issue #254 仍开放 | 裁剪、缩放、无损压缩等 | 非真实 HDR 输出、无压缩包 |
| tev | GPL-3.0 | Windows/Linux/macOS | 支持（各系统真实 HDR） | 无 | 技术分析、直方图、对比 | 非消费级浏览器 |
| HDRView | BSD-3-Clause | Windows/macOS/Linux | 支持（Windows Advanced Color） | 无 | HDR 检查、比较、简单编辑 | 研究工具，非通用浏览器 |

### Finding 5: JarkViewer——最接近的单款替代

JarkViewer 是当前最值得作为 BandiView 主替代的开源项目：GPL-3.0、约 1.4k GitHub 星、Windows 10/11 x64、单文件绿色便携，v2.0 于 2026-11-01 发布，仓库在 2026-12-12 仍有提交 [14][15][30]。

它的核心能力包括：

- **HDR 显示默认开启**，支持 Ultra HDR JPEG、PQ 编码的 PNG/AVIF/HEIC/JPEG XL/TIFF 静态图，以及线性 Radiance HDR/OpenEXR [30]。这一点直接命中 BandiView 免费版最痛的 HDR 限制。
- **格式覆盖广**：JPEG、PNG、WebP、HEIC、AVIF、JPEG XL、SVG/SVGZ、PSD/PSB、Krita、OpenRaster、XCF、Aseprite、KTX/VTF、WMF/EMF、ICO/CUR/ANI、LIVP 实况照片、38 种 RAW 扩展名，以及 44 种静态图、15 种视频、26 种音频扩展名 [30][15]。
- **阅读体验**：缩放、旋转、1:1、缩略图带、鸟瞰图、EXIF、RGB 直方图、ICC 色彩管理、AI 生图提示词/ComfyUI 工作流、11 种界面语言、深浅主题 [30]。
- **编辑与批处理**：矩形/椭圆/箭头/直线/画笔/马赛克/文字标注，裁剪、旋转、翻转、反相；批量转换、缩放、旋转、重命名、亮度/对比度/颜色模式调整；打印预览；视频/音频播放器；实况照片导出 [30][15]。
- **系统集成**：可选 JarkThumbnailProvider.dll 为 JXL/AVIF/HEIC/ICNS 等格式提供资源管理器缩略图；支持文件关联、外部编辑器、设为壁纸/锁屏 [30]。

但按官方 README 的功能与格式清单，JarkViewer **没有列出压缩包直读（ZIP/RAR/7Z/CBZ/CBR）**，也没有 BandiView 的 Webtoon 纵向多图模式与 Clip Studio Paint（CLIP）支持；HDR 清单未明确覆盖 JXR、HDR PSD、HDR DDS 等边缘格式。因此它是“HDR + 日常看图 + 编辑”的最强单款，但不是 BandiView 的全功能克隆 [30]。

### Finding 6: PicView 与 NeeView——压缩包/漫画的补位

**PicView** 是 GPL-3.0、约 3.9k 星、Windows/macOS 的现代图片查看器。它支持动画 WebP/GIF/AVIF、SVG、HEIC、JPEG XL、TIFF、PSD、相机 RAW（CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2）以及 CBZ/CBR/CBT/ZIP/RAR/TAR 等压缩包（Windows 上 7z/CB7 需安装 7-Zip、NanaZip 或 WinRAR）[16][17]。功能包括标签页、并排查看、历史记录、停靠式图库、批量缩放/转换（PNG/JPG/WebP/AVIF/HEIC/JXL）、图像效果、EXIF 编辑、PDF 导出、漫画阅读 [16]。

PicView 的明确短板是 HDR：GitHub Issue #310“Need HDR support”仍处于开放状态，用户反馈 JXL HDR 未能正常显示，维护者表示需要更换图像加载方式，尚未解决 [18]。此外 PicView 5.3.0 移除了幻灯片功能 [19]。因此它适合做“压缩包/漫画 + 现代格式 + 批量处理”的补位，而不是 HDR 主替代。

**NeeView** 是 MIT、约 1.1k 星的 Windows 图片查看器，定位非常接近 BandiView 的漫画阅读侧：支持 ZIP/RAR/7Z/LZH/CBR/CBZ/CB7、递归压缩包、PDF、视频播放、翻书式浏览、双页模式、放大镜、全屏、幻灯片、鼠标手势、快捷键自定义与 Susie 插件 [20][21]。它的图片格式停留在 BMP/JPG/GIF/TIFF/PNG/WebP/ICO/WIC 等常见格式，官方功能页未列出 HDR 或 AVIF/HEIC/JXL 等新格式 [21][31]。因此 NeeView 适合做“压缩包漫画/PDF 阅读器”，不适合做唯一替代。

### Finding 7: ImageGlass / tev / HDRView 的定位

**ImageGlass** 是知名度最高的开源图片查看器之一：约 15k 星、Windows/macOS/Linux、90+ 格式，Classic 版为 GPLv3 开源，Pro 版另售 [22][25]。ImageGlass 10 引入了 HDR Tone Mapping，官方描述是为 AVIF、JPEG XL、HDR、EXR 提供“HDR 色调映射管线”，Classic 使用优化默认曲线把 HDR 内容准确呈现在标准显示器上，Pro 解锁可调的 HDR Tone Mapper [23]。这属于“把 HDR 内容映射到 SDR 显示”的能力，不是 BandiView Pro 的 HDR10 输出；同时 ImageGlass 的压缩包直读需求 Issue #254 从 2017 年至今仍开放（里程碑 v10.2）[33]。因此它适合作为“跨平台、现代 UI、格式多”的通用查看器，但解决不了用户的 HDR 输出诉求。

**tev** 是 GPL-3.0、约 1.5k 星的专业 HDR 图像查看器，官方明确写“Displays HDR on all operating systems”，支持 EXR、JPEG XL（含 gain map）、JPEG XR、JPEG（含 gain map）、JPEG 2000、PNG/APNG、PFM/PNM、QOI、DDS、KTX/KTX2、WebP、TIFF/DNG、AVIF（含 gain map）、HEIC（二进制版默认关闭，需要自行编译开启）、BMP/ICO/CUR、HDR/GIF/PSD/TGA、RAW、DICOM、FITS 等 [26]。它提供直方图、tonemap、误差度量、通道/图层检查、网络协议等专业功能，但不是消费级图片浏览器，不支持压缩包、批量转换或漫画阅读。

**HDRView** 是 BSD-3-Clause、约 459 星的研究型 HDR 图像查看器，Windows 通过 Advanced Color 读取显示器 headroom 实现真实 HDR 输出，支持 UltraHDR JPEG、JPEG/HEIC/AVIF/JXL gain map、PNG cICP、TIFF、JPEG 2000、EXR/PFM、PSD、RAW 等格式，并提供曝光/色调映射、伪彩色、像素探针、图像对比、简单编辑等能力 [27]。它适合 HDR/VFX/渲染审阅，不适合日常图库或压缩包漫画。

**Luma HDR Photo Viewer** 是 MIT、约 9 星的 Windows 11 原生照片查看器，支持原生 HDR、RTX Video HDR、Live Photos 与 VSR，但官方支持范围明确不包含 AVIF HDR、JPEG XL、OpenEXR、RAW，属于早期项目 [28]。它证明了开源社区在 HDR 照片查看上的活跃度，但当前不适合作为组织级主替代。

### Finding 8: 组合方案与差距矩阵

把 BandiView 的能力拆成“必须项”和“加分项”后，可以得到更实际的替代组合：

| 使用场景 | 推荐方案 | 理由 |
|---|---|---|
| 只选一款，HDR 是硬指标 | JarkViewer | 唯一在 Windows 上明确支持多格式真实 HDR 显示、且具备完整日常看图/编辑/批处理的开源通用查看器 |
| HDR + 压缩包/漫画都要 | JarkViewer + NeeView | JarkViewer 负责 HDR 与现代格式；NeeView 负责 CBZ/CBR/ZIP/RAR/7Z、PDF 与翻书阅读 |
| 压缩包/漫画为主，HDR 可放弃 | PicView 或 NeeView | PicView 格式更全、带批量处理；NeeView 翻书/双页/PDF 体验更专注 |
| 技术型 HDR/EXR/VFX 审阅 | tev 或 HDRView | 真实 HDR、色彩管理、直方图/对比/探针能力远超 BandiView |
| 跨平台、现代 UI、90+ 格式 | ImageGlass 10 | 生态大、界面现代；但 HDR 只是 tone mapping，压缩包支持未完成 |
| 不想装多款、只看常见图片 | JarkViewer | 单文件便携、格式覆盖广、无广告、无需付费 |

真正的差距不是“开源没有 HDR”，而是“开源没有把 HDR、压缩包、Webtoon、CLIP 和批量转换做进同一个消费级 Windows 程序”。JarkViewer 补上了 HDR 与日常体验，PicView/NeeView 补上了压缩包与漫画，但三者之间没有一款能独立完成全部组合。

### Claims-Evidence Table

| 关键断言 | 证据 | 状态 |
|---|---|---|
| BandiView 免费版打开 HDR 图片时只以 SDR 显示 | E01, E02 | 已证实（官方） |
| BandiView 商业用户只能限时评估免费版 | E03 | 已证实（官方许可政策） |
| BandiView 免费版可用 Webtoon，但持续显示付费提示 | E04 | 已证实（官方帮助） |
| BandiView 专业版 HDR 覆盖 Ultra HDR/AVIF/EXR/JXR/HEIC/PSD/DDS/JXL/PNG/Radiance HDR | E01, E02 | 已证实（官方） |
| JarkViewer 默认开启 HDR，覆盖 Ultra HDR/PQ PNG/AVIF/HEIC/JXL/TIFF/Radiance HDR/OpenEXR | E08 | 项目自述，待本机实测 |
| JarkViewer README 未列出压缩包直读、Webtoon、CLIP | E09 | README 清单推断，待实测 |
| PicView 支持 CBZ/CBR/CBT/ZIP/RAR/TAR 漫画阅读 | E11 | 已证实（官网） |
| PicView 当前不支持 HDR，Issue #310 开放 | E12 | 已证实（Issue 状态） |
| NeeView 支持 ZIP/RAR/7Z/CBR/CBZ/CB7、递归压缩包、PDF、翻书模式 | E13 | 已证实（官网） |
| ImageGlass 10 的 HDR 是 Tone Mapping，不等同于 HDR10 输出 | E14 | 官方表述支持该判断，仍需实机验证 |
| ImageGlass 压缩包直读 Issue #254 仍开放（里程碑 v10.2） | E15 | 已证实（Issue 状态） |
| tev 与 HDRView 提供真实 HDR，但定位为技术型查看器 | E16, E17 | 已证实（README） |

### Counterevidence Register

- **ImageGlass 10 官方称支持 HDR**：其发布说明写的是 HDR Tone Mapping，目标是让 HDR 内容在标准显示器上准确呈现；这与 BandiView Pro 的 HDR10 输出不是同一能力。该反证会削弱“ImageGlass 完全无 HDR”的绝对表述，因此报告采用“仅 Tone Mapping、非真实 HDR 输出”的限定说法 [23][24]。
- **BandiView 版本对比表与 Webtoon 帮助页存在表述差异**：对比表把 Webtoon 放在专业版列，帮助页说试用版可用但显示付费提示。本报告采用帮助页的更具体说法，并把差异列入限制 [2][8]。
- **JarkViewer README 未列出压缩包，不等于永远不支持**：README 是功能清单，不是穷举；Issue 搜索未发现相关实现说明，但仍需实机拖入 ZIP/CBZ 测试后才能下最终结论 [30]。
- **网络上的“PicView 支持 HDR”可能指另一个 Mac 应用**：搜索可见 picview.chitaner.com 的 Picview 支持 HDR，但它与 Ruben2776/PicView 不是同一项目；本报告只采用 GitHub 仓库与 PicView 官网证据 [16][17][18]。
- **星数与维护活跃度只是弱信号**：JarkViewer 约 1.4k 星、PicView 约 3.9k 星、ImageGlass 约 15k 星，但 JarkViewer 与 PicView 都偏单一维护者；星数高不等于长期维护稳定，部署时应锁定版本并保留回退包 [14][17][22]。
- **BandiView Pro 的 HDR 格式覆盖比 JarkViewer README 更广**：JarkViewer 未明确列出 JXR、HDR PSD、HDR DDS；如果用户的工作流依赖这些边缘格式，需要实测后再决定是否保留 BandiView 处理该类文件 [3][30]。

---

## Synthesis & Insights

第一，BandiView 的护城河是集成度，不是单点技术。压缩包直读、双页/网络漫画、HDR、HEIC/CLIP、批量转换这些能力单看都不难找到开源实现，但同时做进一个轻量 Windows 查看器、并把交互打磨到漫画/摄影用户可用，是它真正的差异。

第二，开源社区在 HDR 上已经不再是空白。JarkViewer、tev、HDRView 都提供了真实 HDR 输出；其中 JarkViewer 最接近“消费级图片浏览器”，tev/HDRView 更接近“专业图像审阅工具”。这意味着用户不必为了 HDR 继续购买 BandiView Pro，但需要接受“功能拆分到多个软件”的现实。

第三，压缩包/漫画是开源替代的最大缺口。ImageGlass 的压缩包 Issue 从 2017 年开到 2026 年仍未完成；JarkViewer 的 README 也没有压缩包直读。相反，PicView 和 NeeView 把这块做得不错，但都不支持 HDR。这个组合缺口正好对应 BandiView 的核心用户群。

第四，许可证与维护风险需要纳入决策。JarkViewer、PicView、ImageGlass 都是 GPL 系许可证；内部使用没有问题，但如果组织要把修改版分发给外部，需要履行 GPL 义务。NeeView 是 MIT，更适合作为内部工具二次集成。JarkViewer 与 PicView 都偏单一维护者，建议锁定版本并保留回退安装包。

---

## Limitations & Caveats

- 本报告基于官方页面、README、Release 与 Issue 的文本证据，未在目标 Windows 机器上安装并逐项实测 HDR 输出、ICC 色彩管理、压缩包直读和异常格式兼容性。所有“支持/不支持”描述均应以本地验收为准。
- JarkViewer 的“无压缩包直读”是从官方 README 的功能清单与格式清单推断，并由其 Issue 搜索未发现相关实现说明佐证；不排除未来版本增加。
- BandiView 版本对比表与网络漫画帮助页对“试用版是否可用 Webtoon”表述略有差异；本报告采用帮助页的“可用但显示付费提示”说法 [8]。
- ImageGlass 10 的 HDR 能力是 HDR Tone Mapping，官方表述面向标准显示器；不同版本/显卡/显示器组合下的实际效果需要实测，不等同于 BandiView Pro 的 HDR10 输出。
- PicView 的 HDR 需求仍为开放 Issue，尚不保证未来版本会支持；PicView 5.3.0 已移除幻灯片，若用户依赖幻灯片需注意 [19]。
- 星数、Release 日期、Issue 状态均为 2026-12-12 的快照，开源项目变化快，建议部署前重新核对最新 Release Notes。

---

## Recommendations

1. **先做小范围试点**：在 2–3 台有 HDR 显示器的 Windows 10/11 机器上安装 JarkViewer 便携版，用真实的 Ultra HDR JPEG、AVIF、HEIC、JXL、EXR、PNG（cICP）样本验证 HDR 输出、ICC、缩放性能与资源管理器缩略图。
2. **按场景补位**：如果用户经常打开 CBZ/CBR/ZIP/RAR 漫画，安装 NeeView（翻书/双页/PDF 更专注）或 PicView（格式更全、带批量转换）；不要期待 JarkViewer 单独完成压缩包阅读。
3. **保留 BandiView 作为回退**：试点期不要卸载 BandiView，至少保留一个专业版或试用版安装包，便于对比 HDR 效果和处理 CLIP/Webtoon 等开源暂缺场景。
4. **建立验收清单**：HDR 开关是否生效、HDR 照片是否比 SDR 明显更亮、ICC 是否按显示器配置转换、10-bit 渐变是否出现断层、压缩包内排序是否正确、批量转换是否保留 EXIF/色彩配置、资源管理器缩略图是否注册成功。
5. **许可证复核**：若组织要把软件打包进镜像或对外分发，先让法务/IT 复核 GPL-3.0（JarkViewer/PicView/ImageGlass）与 MIT（NeeView）义务；内部自用通常只需保留版权与许可证声明。
6. **采购结论**：如果组织必须使用 Windows 且要求单款软件覆盖全部 BandiView Pro 能力，目前没有开源等价物；如果接受“主程序 + 补位程序”，JarkViewer + NeeView/PicView 是成本最低、风险可控的开源方案。

---

## Bibliography

[1] BandiView 官方首页（Bandisoft），https://cn.bandisoft.com/bandiview/ ，访问日期 2026-12-12。
[2] BandiView 各版本功能对比，https://cn.bandisoft.com/bandiview/help/edition-comparison/ ，访问日期 2026-12-12。
[3] BandiView HDR 支持，https://cn.bandisoft.com/bandiview/help/about-hdr ，访问日期 2026-12-12。
[4] BandiView 许可政策，https://cn.bandisoft.com/bandiview/help/license-policy/ ，访问日期 2026-12-12。
[5] BandiView 购买页，https://cn.bandisoft.com/bandiview/buy/ ，访问日期 2026-12-12。
[6] BandiView 快捷键，https://cn.bandisoft.com/bandiview/help/shortcut/ ，访问日期 2026-12-12。
[7] BandiView 命令行参数，https://cn.bandisoft.com/bandiview/help/command-line-parameter/ ，访问日期 2026-12-12。
[8] BandiView 网络漫画视图模式，https://cn.bandisoft.com/bandiview/help/webtoon-mode/ ，访问日期 2026-12-12。
[9] BandiView 照片文件夹，https://cn.bandisoft.com/bandiview/help/photo-folder/ ，访问日期 2026-12-12。
[10] BandiView RAW 和 JPG 分组，https://cn.bandisoft.com/bandiview/help/group-raw-and-jpg/ ，访问日期 2026-12-12。
[11] BandiView 视频输出设置，https://cn.bandisoft.com/bandiview/help/setting-video-output/ ，访问日期 2026-12-12。
[12] BandiView 资源管理器缩略图，https://cn.bandisoft.com/bandiview/help/explorer-image-thumbnails/ ，访问日期 2026-12-12。
[13] BandiView 自动播放幻灯片，https://cn.bandisoft.com/bandiview/help/autorun-slideshow/ ，访问日期 2026-12-12。
[14] JarkViewer GitHub 仓库，https://github.com/jark006/JarkViewer ，访问日期 2026-12-12。
[15] JarkViewer v2.0 Release，https://github.com/jark006/JarkViewer/releases/tag/v2.0 ，访问日期 2026-12-12。
[16] PicView 官方网站，https://picview.org/ ，访问日期 2026-12-12。
[17] PicView GitHub 仓库，https://github.com/Ruben2776/PicView ，访问日期 2026-12-12。
[18] PicView Issue #310 Need HDR support，https://github.com/Ruben2776/PicView/issues/310 ，访问日期 2026-12-12。
[19] PicView Changelog，https://picview.org/changelog ，访问日期 2026-12-12。
[20] NeeView GitHub 仓库，https://github.com/neelabo/NeeView ，访问日期 2026-12-12。
[21] NeeView 官方功能页，https://neelabo.github.io/NeeView/en-us/ ，访问日期 2026-12-12。
[22] ImageGlass GitHub 仓库，https://github.com/d2phap/ImageGlass ，访问日期 2026-12-12。
[23] ImageGlass 10 Beta 2 发布说明，https://imageglass.org/news/announcing-imageglass-10-beta-2-101 ，访问日期 2026-12-12。
[24] ImageGlass Issue #2148 Lack of HDR Support，https://github.com/d2phap/ImageGlass/issues/2148 ，访问日期 2026-12-12。
[25] ImageGlass LICENSE，https://github.com/d2phap/ImageGlass/blob/develop/LICENSE ，访问日期 2026-12-12。
[26] tev GitHub 仓库，https://github.com/Tom94/tev ，访问日期 2026-12-12。
[27] HDRView GitHub 仓库，https://github.com/wkjarosz/hdrview ，访问日期 2026-12-12。
[28] Luma HDR Photo Viewer GitHub 仓库，https://github.com/lueluelue12138/luma-hdr-photo-viewer ，访问日期 2026-12-12。
[29] BandiView 帮助中心，https://cn.bandisoft.com/bandiview/help/ ，访问日期 2026-12-12。
[30] JarkViewer README，https://raw.githubusercontent.com/jark006/JarkViewer/main/README.md ，访问日期 2026-12-12。
[31] NeeView README，https://raw.githubusercontent.com/neelabo/NeeView/master/README.md ，访问日期 2026-12-12。
[32] PicView LICENSE，https://github.com/Ruben2776/PicView/blob/dev/LICENSE.txt ，访问日期 2026-12-12。
[33] ImageGlass Issue #254 Add support for viewing images in compressed archives，https://github.com/d2phap/ImageGlass/issues/254 ，访问日期 2026-12-12。

---

## Methodology Appendix

- 检索路径：先以官方产品页与帮助中心建立 BandiView 功能/版本/授权基线；再以 GitHub 仓库 README、Release、Issue 与 LICENSE 文件核对开源候选的功能、许可证和维护状态；最后以功能矩阵交叉验证“是否有单款 100% 替代”。
- 关键检索词：BandiView 免费版 功能 HDR；BandiView edition comparison；open source image viewer HDR Windows；JarkViewer HDR；PicView HDR issue；NeeView archive；ImageGlass HDR tone mapping；tev HDR viewer；HDRView true HDR。
- 证据等级：A = 官方产品页/官方帮助/官方 LICENSE；B = 项目 README/Release；C = Issue/社区讨论。报告中的功能结论优先使用 A/B，Issue 仅用于确认“尚未支持”的状态。
- 版本基线：BandiView v8.06（2026-12-09）；JarkViewer v2.0（2026-11-01 发布，仓库 2026-12-12 仍有提交）；PicView 5.3.0（2026-12-01）；NeeView v46.3（2026-08-09）；ImageGlass 10.x（2026 年发布线）；tev / HDRView 以仓库 README 为准。
- 未实测项：HDR 实际亮度/色域表现、ICC 多显示器行为、压缩包内排序、超大图性能、批量转换保真度、Explorer 缩略图注册。建议在试点机器上补测。
