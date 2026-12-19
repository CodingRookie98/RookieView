# BandiView 功能矩阵（RookieView 参考副本）

> **RookieView 收录说明（2026-12-16）**
> - 原文：<external-research-repo>/docs/reference/product/feature-matrix.md（v8.06 基线，2026-12-12）
> - 本副本为原文全文收录（不改原意，仅改链接前缀和加本说明），供 RookieView 项目参考。
> - 与原文的差异：**原文中的已知计数/措辞问题见 [文档核对报告](../../analysis/2026-12-16-bandiview-doc-crosscheck.md) §3；原文的 CLIP 归因等旧结论见其 §4（已被 12-15 证据修正）。**
> - 原文配套的详细证据：<external-research-repo>/docs/explanation/analysis/ 与 docs/reference/product/（本项目的 docs/analysis/ 已引用）。

> **文档控制**
> - **基线版本**: v8.06（2026-12-09）
> - **调研日期**: 2026-12-12
> - **目标平台**: Windows 10 / 11（64-bit，x64 + ARM64）
> - **证据口径**: 官方产品页、版本对比页、帮助中心与更新记录；本地安装实例 v8.06（Build 35311）静态观测
> - **配套文档**（仓库外上游资料，未随本仓库分发）: `bandiview-craft/docs/reference/product/release-baseline.md` · `bandiview-craft/docs/explanation/analysis/product-and-licensing-model.md` · `bandiview-craft/docs/explanation/analysis/rust-gpui-reimplementation-assessment.md`

## 1. 产品身份

| 项目 | 事实 |
|:---|:---|
| 产品名 | BandiView |
| 厂商 | Bandisoft International Inc. |
| 产品定位 | Honeyview 的后续图像查看器；官方描述为 "A New Standard for Image Viewers" / 高速图像查看器 |
| 运行平台 | Windows 10、11（64-bit） |
| 授权模式 | 共享软件（Shareware）：BandiView Trial 免费但含广告与功能限制；BandiView Professional（PRO）需购买许可证 |
| 最新稳定版 | v8.06，2026-12-09 |
| 当前本地实例 | v8.06，`version.ini` BuildNo = 35311，`BandiView.exe` 文件版本 8.6.0.1 |
| 主要卖点 | 多格式查看、HDR 输出、Webtoon（网络漫画）视图、批量图像转换、压缩包内看图、HiDPI、多显示器色彩管理 |

## 2. 版本与授权矩阵

| 维度 | Honeyview（前代） | BandiView Trial | BandiView Professional |
|:---|:---|:---|:---|
| 操作系统 | XP、Vista、7、8、10、11 | Windows 10、11（64-bit） | Windows 10、11（64-bit） |
| 许可证 | 免费软件 | 共享软件；个人非营利免费，商业用户仅限评估 | 需付费购买；许可证永久使用，1 许可证对应 1 台计算机 |
| 更新 | 无更新 | 安全更新可用 | 安全更新可用 |
| 广告 | — | 显示广告 | 无广告 |
| 最大分辨率 | 23,170 × 23,170 | 无限制 | 无限制 |
| 基础图像格式 | 有限集合 | 支持 | 支持 |
| 扩展图像格式（AVIF/JXL/EXR/QOI/ICO/SVG/新 RAW/动画 AVIF） | — | 支持 | 支持 |
| HEIC（HEIF/HIF） | — | — | 支持 |
| CLIP STUDIO PAINT（.clip） | — | — | 支持 |
| 压缩包/漫画容器 | ZIP、RAR、7Z、LZH、TAR、CBR、CBZ | 支持扩展容器集合 | 支持扩展容器集合 |
| HiDPI（DPI 感知） | — | 支持 | 支持 |
| 多显示器色彩管理（ICM） | — | 支持 | 支持 |
| Stable Diffusion 生成提示查看 | — | 支持 | 支持 |
| Webtoon 视图模式 | — | 可用，但画面中央持续显示付费提示 | 完整可用 |
| HDR 输出 | — | — | 支持 |
| 批量图像转换器 | 慢速 | 慢速/受限 | 10× 快速转换；HEIC→任意、CLIP→任意、任意→AVIF |

> 授权事实补充：BandiView PRO 一个许可证仅允许在一台计算机使用；同一许可证在多台计算机使用时，第一台设备的注册会被自动删除。重新获取许可证可通过购买时使用的邮箱申请补发。

### 2.1 付费门控清单

| 付费门控 | Trial 行为 | Pro 行为 |
|:---|:---|:---|
| 广告 | 显示广告 | 无广告 |
| Webtoon 视图 | 可用但持续显示付费提示 | 完整可用 |
| HDR 输出 | 不输出 HDR（HDR 图像按 SDR 显示） | HDR10 输出 |
| HEIC/HEIF/HIF 查看 | 受限 | 完整查看 |
| CLIP STUDIO PAINT 查看 | 受限 | 完整查看 |
| 图像转换器速度 | 慢速/受限 | 10× 快速 |
| HEIC→任意、CLIP→任意、任意→AVIF | 受限 | 支持 |

## 3. 图像格式矩阵

### 3.1 官方明确支持的格式

| 格式族 | 格式与扩展名 | 查看 | HDR 输出 | 版本 |
|:---|:---|:---:|:---:|:---|
| 基础位图 | BMP、JPG/JPEG/JFIF、GIF、PNG、TGA、PCX、PGM、PNM、PPM、PBM | 支持 | 部分格式见 §3.2 | Trial / Pro |
| 专业位图 | PSD/PSB、DDS、JXR/HDP/WDP、TIFF/TIF、J2K/JP2/JPC/J2C、WebP、BPG、QOI、ICO、EXR、JXL、AVIF/AVIFS、SVG | 支持 | 部分格式见 §3.2 | Trial / Pro |
| RAW | DNG、CR2、CRW、NEF、NRW、ORF、RW2、PEF、SR2、RAF，"Recent RAW formats" | 支持 | 不支持 RAW HDR | Trial / Pro |
| 移动/ Apple | HEIC、HEIF、HIF | 支持 | 支持 | **Pro only** |
| 绘图工程 | CLIP STUDIO PAINT（.clip） | 支持（兼容模式保存的文件可原始尺寸查看） | — | **Pro only** |
| 动画 | Animated GIF、Animated WebP、Animated BPG、Animated PNG、Animated AVIF | 支持 | — | Trial / Pro |
| 相机/其他 | Ugoira（本地文件关联声明） | 关联登记，解码能力未单独验证 | — | Trial / Pro |

官方格式说明中的关键边界：

- PSD/PSB 需要保存时启用 Photoshop 的 "Maximize PSD and PSB File Compatibility"；否则可能无法完整预览或转换。
- SVG 由内置 SVG 库解析，并非 100% 支持 SVG 全部特性；官方建议兼容性不佳时用 Illustrator 另存为 SVG Tiny 1.1。
- CLIP 文件若未以兼容模式保存，且图像大于 2000 × 2000 像素，BandiView 会把图像缩小到 2000 × 2000 内显示。
- RAW 支持 "Recent RAW formats"，具体相机型号与解码覆盖未在版本对比页逐项列出。

### 3.2 HDR 支持矩阵

| HDR 格式 | 是否支持 HDR 输出 | 备注 |
|:---|:---:|:---|
| Ultra HDR（JPEG） | 支持 | v7.21 引入，v8.02 增加 Adobe HDR JPEG 与自适应色调映射 |
| AVIF | 支持 | 含 HDR AVIF 输出能力（v7.24） |
| EXR | 支持 | 多视图/多 part 支持（v7.02） |
| JXR（HDP/WDP） | 支持 | v7.06 增加 JXL/DDS HDR 输出后持续完善 |
| HEIC（HEIF/HIF） | 支持 | v8.0 增加 Ultra HDR HEIC |
| HDR PSD（32-bit） | 支持 | v7.05 增加 32 位 PSD HDR 输出 |
| HDR DDS | 支持 | — |
| HDR JXL | 支持 | — |
| HDR PNG（cICP） | 支持 | v7.14 增加 HDR PNG（cICP） |
| Radiance HDR | 支持 | v7.18 增加 |
| RAW（DNG、CRW、ARW 等） | 不支持 HDR 输出 | 官方明确说明当前以 SDR 输出 |
| HDR TIFF | 不支持 HDR 输出 | 官方明确说明当前以 SDR 输出 |

HDR 输出为 **Professional 专属**。使用条件：Windows 10/11、HDR10 显示器、支持 HDR 的显卡、Windows HDR 设置开启、BandiView PRO、HDR 输出设为 "开启/自动"、视频输出设为 DirectX。

### 3.3 压缩包与漫画容器

官方版本对比页列出的支持范围：

| 类别 | 格式 |
|:---|:---|
| Honeyview 基线 | ZIP、RAR、7Z、LZH、TAR、CBR、CBZ |
| BandiView Trial / Pro | ZIP、RAR、7Z、LZH、TAR、CBR、CBZ、ALZ、EGG、CAB、TGZ、LHA、ISO、UDF、ZPAQ、ZIPX、ZSTD 等 |

本地 `BandiView.exe` 文件关联字符串进一步声明了以下容器扩展名（共 48 个唯一 token，属于关联候选，不等同于全部解码验证）：

`001、7z、aes、alz、arc、arj、bh、bin、bz、bz2、cab、cb7、cba、cbr、cbt、cbz、egg、gz、hv3、i00、img、ipa、isz、j2j、jar、lha、lzh、lz、lzma、pma、rar、tar、tbz、tbz2、tgz、tlz、txz、udf、war、wgt、wim、xpi、xz、z、zip、zipx、zpaq`

> 说明：本地字符串中还存在 `*.msi*.iso` 这类拼接异常 token；该字符串反映安装器的关联注册候选，不代表每个扩展名均通过解码验证。

压缩包能力补充：

- 支持打开加密压缩包，使用 `-p:{password}` 传入密码。
- v8.06 新增：外层与内层压缩包密码不同的双重压缩文件支持。
- 支持嵌套压缩包（压缩包中再含压缩包）浏览。
- 压缩包内图片可直接查看、复制/移动到照片文件夹；从压缩包移动时原始压缩包内文件不会被删除。

### 3.4 本地文件关联声明的图像扩展名（64 个唯一 token）

`3fr、apng、arw、avif、avifs、bmp、bpg、clip、cr2、cr3、crw、dds、dng、erf、exr、gif、hdp、hdr、heic、heif、hif、ico、j2c、j2k、jfif、jp2、jpc、jpe、jpeg、jpf、jpg、jpm、jpx、jxl、jxr、kdc、mef、mos、mrw、nef、nrw、orf、pbm、pcx、pef、pgm、png、pnm、ppm、psb、psd、qoi、raf、rw2、sr2、srw、svg、tga、tif、tiff、ugoira、wdp、webp、x3f`

> 该集合来自 `BandiView.exe` 的 UTF-16 字符串，包含官方页面未逐项列出的 RAW 扩展名（CR3、ARW、SRW、3FR、ERF、KDC、MEF、MOS、MRW、X3F 等）。它证明安装器会登记这些文件关联，**不证明**每个格式都具备完整解码能力。

## 4. 功能域矩阵

### 4.1 查看、导航与窗口

| 功能项 | 能力说明 | 版本 |
|:---|:---|:---|
| 图片翻页 | 第一张/最后一张、上一张/下一张、上十张/下十张、随机上一张/下一张 | Trial / Pro |
| 文件夹/压缩包切换 | `[` / `]` 切换上一个/下一个文件夹或压缩包 | Trial / Pro |
| 文件导航器 | Enter 打开文件导航器，可跳转图片列表 | Trial / Pro |
| 图像列表 | 查看当前文件夹/压缩包内的图像列表 | Trial / Pro |
| 开始屏幕 | 启动时的起始界面（官方截图列出） | Trial / Pro |
| 标题栏信息 | 标题栏显示图像宽度、高度与文件大小（v7.05 改进） | Trial / Pro |
| 视图模式 | 原始尺寸（100%）、适合窗口、适合宽度、适合高度（v7.12）、智能双页（左→右/左←右）、Webtoon 模式、拉伸小图像 | Trial / Pro（Webtoon 完整功能需 Pro） |
| 双页控制 | 智能双页方向切换；双页模式把第一页视为封面（Shift+S） | Trial / Pro |
| 缩放 | 放大/缩小、1% 步进、Ctrl+滚轮、重置缩放、100%、固定缩放级别、缩放控件显示/隐藏 | Trial / Pro |
| 平移/滚动 | 鼠标拖动、Alt+拖动图像、Ctrl+Shift+拖动画布、九宫格滚动定位 | Trial / Pro |
| 全屏与窗口 | 全屏（Alt+Enter/F11）、最大化、隐藏标题栏、隐藏控制栏、隐藏窗口边框、迷你标题、窗口置顶、窗口大小适合图像、自定义窗口大小（v8.06） | Trial / Pro |
| 动画播放 | 上一帧/下一帧、第一帧/最后一帧、播放/暂停、动画信息窗口 | Trial / Pro |
| 幻灯片 | Ctrl+1~9 以 1~9 秒间隔播放、Ctrl+0 停止、进度条（v7.23）、翻页特效（无/翻转/淡入/滑动） | Trial / Pro |
| 图片排序 | 文件名、修改日期、大小、类型、拍摄日期、按资源管理器方式、创建日期、升降序 | Trial / Pro |

### 4.2 图像处理与色彩

| 功能项 | 能力说明 | 版本 |
|:---|:---|:---|
| 滤镜 | 无滤镜、柔化、柔化并锐化 | Trial / Pro |
| 颜色调整 | 反相、伽马校正、灰度、棕褐色、亮度、对比度、饱和度（v7.26） | Trial / Pro |
| 几何变换 | 垂直翻转、水平翻转、顺时针/逆时针旋转 90°、180°、直立（无旋转） | Trial / Pro |
| 透明通道 | 切换透明图片的背景处理方式；32 位图像默认 Alpha 处理回滚为"使用背景色"（v7.25） | Trial / Pro |
| 通道查看 | 分别显示 R/G/B（RGBA）通道 | Trial / Pro |
| ICC 色彩管理 | 不转换色彩空间、转换为 sRGB、转换为显示器色彩空间；多显示器 ICM；快捷键循环切换 ICC 模式（v8.05） | Trial / Pro |
| HDR 设置 | HDR 输出关闭/开启/自动；Windows HDR 校准（v8.02） | **Pro only**（HDR 输出） |
| 视频输出 | 默认 DirectX 12；GDI 兼容模式（`/gdi`）会禁用 HDR、翻页特效及部分视觉效果 | Trial / Pro |

### 4.3 元数据与信息

| 功能项 | 能力说明 | 版本 |
|:---|:---|:---|
| EXIF 显示 | Tab 切换文件/EXIF 信息；复制 EXIF 数据（Ctrl+Shift+C） | Trial / Pro |
| 元信息详情 | 元信息窗口显示更详细 EXIF、XMP、图像缩略图数据、像素信息（不同格式逐步增强） | Trial / Pro |
| 格式特有元数据 | PSD EXIF（v8.0）、JXL 压缩元数据（v8.0）、TIFF EXIF（v8.05）、DNG 详细元数据（v7.25） | Trial / Pro |
| GPS | Ctrl+Shift+G 在地图中查找 GPS 坐标 | Trial / Pro |
| AI 提示查看 | 查看 Stable Diffusion 生成图像中的提示信息 | Trial / Pro |
| 动画信息 | 显示动画帧信息与播放时间（悬停） | Trial / Pro |

### 4.4 文件管理与整理

| 功能项 | 能力说明 | 版本 |
|:---|:---|:---|
| 文件操作 | 打开文件/文件夹、打开文件所在位置、新建窗口、关闭文件、重命名（F2）、删除（回收站）、Shift+Del 永久删除 | Trial / Pro |
| 剪贴板 | 复制图像、复制可见的缩放后图像、复制图像文件、复制图片路径、从剪贴板粘贴图像（Ctrl+V） | Trial / Pro |
| 外部编辑器 | Ctrl+E 调用已注册的图像编辑器；Ctrl+拖动到编辑器图标直接加载 | Trial / Pro |
| 照片文件夹 | 1~20 个目标文件夹；复制/移动；相对路径；压缩包内图片可提取；同名冲突确认/另存 | Trial / Pro |
| RAW+JPG 分组 | 将同名的 RAW 与 JPG 作为一张图片显示；也支持 PSD 与 CLIP 分组；可同时删除/重命名两个文件 | Trial / Pro |
| 书签 | 添加书签（B）、打开最近书签、书签管理器（v8.0）、编辑书签（F3）、多实例共享配置/书签 | Trial / Pro |
| 最近记录 | 最近文件/文件夹；可选"不保存最近使用的文件夹路径"（v7.27） | Trial / Pro |
| 文件夹同步 | 显示文件夹中新加入的图片（v7.11） | Trial / Pro |

### 4.5 图像转换器

| 功能项 | 能力说明 | 版本 |
|:---|:---|:---|
| 批量转换 | 多图同时转换格式与尺寸；官方宣称比同类产品快 10× | Trial 慢速；Pro 快速 |
| 转换入口 | 主程序内转换器（Ctrl+T / `/conv`）；命令行 `bv.exe conv <input_file> <output_file>` | Trial / Pro |
| 尺寸调整 | 调整宽高、预设管理、适应高度（v7.21）、添加边距时可指定透明度（v7.21） | Trial / Pro |
| 输出控制 | 转换后删除原文件（v7.21）、重复文件名覆盖选项（v7.21）、多核线程上限 10→20（v7.08）、GIF 输出（v7.10）、HDR AVIF 输出（v7.24） | Trial / Pro |
| TIFF 多页 | 将 TIFF 所有页面转换为独立文件（v8.05） | Trial / Pro |
| 专业转换 | HEIC→任意、CLIP→任意、任意→AVIF | **Pro only** |
| EXIF 处理 | 转换时复制 EXIF 信息；可添加质量值；不再保存 EXIF 方向（历史版本变更） | Trial / Pro |

### 4.6 系统集成与命令行

| 功能项 | 能力说明 | 版本 |
|:---|:---|:---|
| 资源管理器缩略图 | 为 Windows 资源管理器无法预览的格式提供缩略图；可在配置中按文件类型开关 | Trial / Pro |
| 右键菜单 | Windows 上下文菜单集成；Windows 11 右键菜单；`bvshell.x64.dll` + MSIX 包 | Trial / Pro |
| 文件关联 | 安装时注册图像/RAW/压缩包关联；可在配置中调整 | Trial / Pro |
| 桌面背景 | 设置当前图片为桌面背景；v8.06 支持指定单个显示器；v7.07 支持多显示器 | Trial / Pro |
| 打印 | Ctrl+P 打印，支持打印设置 | Trial / Pro |
| 主程序命令行 | `/open`、`/setup`、`/nop`、`/cmdfile`、`/conv`；开关 `-fg`、`-maximize`、`-fullscreen`、`-rect:A,B,C,D`、`-r`、`-L`、`-p:{password}`、`-mode:{MODE}`、`-ss:{time}`、`-page:{page_idx}`、`-select:{path_name}`；支持 `clipboard:` 与管道输入 | Trial / Pro |
| 安装器命令行 | `/S` 静默安装、`/auto` 显示 UI 自动安装、`/S <email> <product_key>` 安装并激活、`/D:"DEST FOLDER"` 指定目录 | Trial / Pro |
| 便携/更新 | 支持插件按需下载；安装目录含 `version.ini`、`config.ini` | Trial / Pro |

### 4.7 配置项（本地语言文件）

配置窗口包含以下页签：

| 页签 | 主要能力 |
|:---|:---|
| General | 常规设置、更新设置、系统集成引导 |
| View | 视图行为、DPI 图像放大、窗口/缩放相关 |
| Image Processing | ICC 模式、图像处理选项 |
| Association | 文件关联 |
| Keyboard | 快捷键列表、添加/修改/删除、仅方向键滚动图像 |
| Mouse | 鼠标操作与滚轮设置 |
| Bookmark | 书签共享、书签管理 |
| Context Menu | 资源管理器右键菜单、缩略图预览开关 |
| Photo Folder | 照片文件夹路径、相对路径、排序、添加/删除 |
| File Access | 已保存访问权限的文件夹 |
| Miscellaneous | 杂项、导出设置（REG 文件） |
| Language | 界面语言 |

## 5. 命令面统计（本地静态观测）

| 指标 | 数值 | 来源 |
|:---|:---:|:---|
| `English.lang` 中的 `CMD_*` 命令行数 | 250 | `langs\English.lang` |
| 照片文件夹上限 | 20 | 官方帮助 + `English.lang` |
| 幻灯片默认快捷键 | Ctrl+1~9（1~9 秒）、Ctrl+0 停止 | 官方快捷键页 |
| 图像扩展名关联 token | 64 个唯一 token（含重复共 65） | `BandiView.exe` UTF-16 字符串 |
| 压缩包扩展名关联 token | 48 个唯一 token（含重复共 51） | `BandiView.exe` UTF-16 字符串 |
| 界面语言文件 | 37 个 `.lang` 文件 | 安装目录 `langs\` |

## 6. 版本演进摘要（v7.0 → v8.06）

| 版本 | 日期 | 关键变化 |
|:---|:---|:---|
| v7.0 | 2024-03-13 | 仅支持 64-bit Windows 10/11；新增 AVIF、EXR、ICO、JXL、QOI、SVG、HEIC、CLIP；插件按需下载；Webtoon 视图；ARM64；HDR 输出；HiDPI；书签/设置导出等 |
| v7.12 | 2025-03-17 | 新增"适合高度"视图模式 |
| v7.21 | 2025-09-01 | 新增 `bv.exe` 命令行转换工具；`-rect` 开关；Ultra HDR JPEG 支持 |
| v7.24 | 2026-01-19 | HDR AVIF 输出；TIFF/WebP/AVIF 多项修复；独立 RGB 通道显示 |
| v7.26 | 2026-03-18 | 饱和度调整；自定义快捷键开关；EXIF 显示改进 |
| v7.27 | 2026-05-23 | 网格背景颜色；不保存最近文件夹路径 |
| v7.28 | 2026-07-15 | 修复图像元数据任意代码执行漏洞（KVE-2026-1519）与 AVIF 漏洞 |
| v8.0 | 2026-09-15 | 深色主题；PSD EXIF；JXL 压缩元数据；Ultra HDR HEIC；书签管理器；保存当前可见图像（Ctrl+Alt+S）；SVG 改进；多项安全修复 |
| v8.02 | 2026-10-08 | Adobe HDR JPEG；自适应 HDR 色调映射；Windows 11 HDR 校准；DNG/压缩包加载提速 |
| v8.03 | 2026-10-14 | 大图缩放崩溃、隐藏边框裁切、深色模式转换器修复 |
| v8.05 | 2026-11-03 | 照片文件夹 2→4；ICC 快捷键切换；适合窗口缩放停顿；TIFF 全页拆分、TIFF EXIF |
| v8.06 | 2026-12-09 | 照片文件夹 4→20；打开文件夹支持多选；嵌套压缩包不同密码；单显示器桌面背景；方向键回弹跳过；自定义窗口大小；稳定性改进 |

## 7. 研究边界与未知项

- 官方版本对比页与帮助中心描述的是**产品声明能力**；本次未对每个格式逐文件进行解码验证。
- 本地补丁验证补充（2026-12-13）：`.clip` 样本可打开并识别元数据，但非兼容模式保存的样本显示为低分辨率预览；完整原尺寸渲染需要兼容模式样本，且可能仍受 Pro 门控。HDR 输出路径可在 HDR 显示设置下触发，但实际 10-bit PQ/HDR10 未仪器验证。详见仓库外上游资料 `bandiview-craft/docs/reference/product/license-patch-verification.md`。
- 本地文件关联字符串覆盖的扩展名多于官方页面列出的格式；关联登记不等于完整解码支持。
- HDR 输出依赖硬件、Windows 设置、视频输出模式和 PRO 许可证，实际效果需在目标机器上运行验证。
- Webtoon 模式在 Trial 中可用但持续显示付费提示；其具体限制点（提示频次、功能禁用范围）需运行时观察。
- 图像转换器的完整输入/输出格式矩阵未在官方帮助中逐项列出；`bv.exe` 仅确认 `bv conv <input_file> <output_file>` 入口。
- 版本历史页仅保留 v7.0 及之后记录；v7.0 之前的产品形态未纳入本矩阵。

## 8. 来源

| 来源 | URL | 用途 |
|:---|:---|:---|
| BandiView 产品页（中文） | https://cn.bandisoft.com/bandiview/ | 产品定位、版本号、格式与功能概览 |
| BandiView 版本对比页（中文） | https://cn.bandisoft.com/bandiview/help/edition-comparison/ | Trial/Pro 功能与格式矩阵 |
| BandiView 更新记录（中文） | https://cn.bandisoft.com/bandiview/history/ | 版本演进与功能变更 |
| BandiView 帮助中心（中文） | https://cn.bandisoft.com/bandiview/help/ | 功能说明索引 |
| 快捷键 | https://cn.bandisoft.com/bandiview/help/shortcut/ | 命令与快捷键清单 |
| 命令行参数 | https://cn.bandisoft.com/bandiview/help/command-line-parameter/ | 主程序命令行 |
| 安装器命令行 | https://cn.bandisoft.com/bandiview/help/setup_parameter/ | 安装/激活参数 |
| HDR 支持 | https://cn.bandisoft.com/bandiview/help/about-hdr/ | HDR 格式与前置条件 |
| 照片文件夹 | https://cn.bandisoft.com/bandiview/help/photo-folder/ | 1~20 个照片文件夹 |
| ICC 配置 | https://cn.bandisoft.com/bandiview/help/icc-profile/ | ICC 三种处理模式 |
| 许可政策 | https://cn.bandisoft.com/bandiview/help/license-policy/ | Trial/Pro 授权规则 |
| 本地安装实例 | `C:\Program Files\BandiView` | `version.ini`、`English.lang`、`BandiView.exe` 静态观测 |
