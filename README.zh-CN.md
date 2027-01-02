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
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-v0.6.0-blue" alt="Version v0.6.0" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-blue" alt="License GPL-3.0-only" /></a>
  <a href="docs/LICENSE-CC-BY-4.0"><img src="https://img.shields.io/badge/docs-CC--BY--4.0-lightgrey" alt="Docs CC-BY-4.0" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="Platform Windows x64" />
  <img src="https://img.shields.io/badge/Linux-Experimental%20(Wayland%2FX11%20verified%20on%20WSL2)-orange" alt="Linux 实验性（WSL2 已验证 Wayland/X11）" />
</p>

---

**RookieView** 旨在提供一个启动快、渲染锐利、键盘优先、零遥测的开源本地看图器，长期功能基线对标 **BandiView v8.06 Professional**（`Build 35311`，详见 [ADR-0007](docs/project/decisions/0007-parity-baseline-bandiview-v8.06.md)）。

- **作者**：`CodingRookie98` · **官方仓库**：[https://github.com/CodingRookie98/RookieView](https://github.com/CodingRookie98/RookieView)
- **项目阶段**：`v0.6.0`（`2027-01-02`）新增压缩包直看、可选外部 RAR/CBR 只读管道、资源管理器自然排序与原生压缩包关联；下一里程碑为 `v0.7.0`（Webtoon 阅读、双页/封面控制、书签管理器等，详见[路线图](docs/project/roadmap.md)）。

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
  <sub><em>左：浅色主题双页阅读模式（L→R） &nbsp;·&nbsp; 右：简体中文文件导航器（网格视图）与顶部缩略图胶片条</em></sub>
</p>

<p align="center">
  <img src="docs/assets/preview-meta-info-zh.png" width="49%" alt="RookieView 元数据信息弹窗（简体中文，深色主题）" />
  <img src="docs/assets/preview-settings-zh.png" width="49%" alt="RookieView 设置 → 查看与交互（含同名文件分组开关，简体中文，深色主题）" />
  <br />
  <sub><em>元数据信息弹窗 &nbsp;·&nbsp; 设置 → 查看与交互中的同名文件分组开关（简体中文 · 深色主题）</em></sub>
</p>

---

## 平台支持状态

| 平台 | 状态 | 说明 |
| :--- | :---: | :--- |
| **Windows 10 / 11 (`x86_64`)** | **主力支持** | 主力首发平台：原生 DX12 HDR 上屏、压缩包直看（内置 ZIP/CBZ、7Z/CB7、TAR，可选通过本机 7-Zip/UnRAR 只读查看 RAR/CBR）、19 种内置图像格式 + 19 种相机 RAW 格式、Per-User/Per-Machine 安装版、便携版、CLI 伴随程序与 Shell 集成。 |
| **Linux (`x86_64`)** | **实验性（WSL2 已验证 Wayland/X11）** | 已在 WSL2 `ubuntu_dev` 验证 Wayland/X11 桌面窗口与 XDG 用户级安装/卸载；Linux 保持实验性，待 `.deb`/AppImage 分发与全量 K3 验收落地后于 `v0.10.0` 正式 GA。非 Windows 显示器 ICC 安全回退 sRGB。 |
| **macOS** | **暂未支持** | 暂无实测设备，核心模块保持纯 Rust 零平台污染。 |

---

## v0.6.0 新亮点

- **压缩包直看**：就地只读浏览 ZIP/CBZ、7Z/CB7 与 TAR/.tar.gz，支持加密头、成员密码与有限嵌套，并可通过本机 7-Zip/UnRAR 可选只读查看 RAR/CBR（绝不随包分发）。
- **高级排序与分组**：可选资源管理器自然序、压缩包/文件夹分组模式与归档头元数据排序，各平台结果一致。
- **只读护栏与原生压缩包关联**：归档会话禁用就地破坏性操作同时保留像素复制/另存，Windows 安装器为 6 种原生压缩包格式添加 `Open` 关联，不抢默认应用且便携版不写注册表。

完整更新记录见 [CHANGELOG.md](CHANGELOG.md)。

---

## 功能一览

| 领域 | 已支持能力 | 常用快捷键 / 入口 | 说明与边界 |
| :--- | :--- | :--- | :--- |
| **格式与解码** | 19 种内置格式 —— PNG、JPEG、BMP、WebP、GIF、TIFF、ICO、TGA、QOI、PNM、Radiance HDR、OpenEXR、DDS、JPEG XL、PSD、SVG、JPEG 2000、PCX、AVIF —— 及 19 种相机 RAW 扩展名、GIF/WebP 动图播放与 EXIF 方向自动修正。 | 打开（`Ctrl+O`）、拖拽、文件关联 | RAW 经进程外沙箱与随包可替换 `LibRaw 0.22.3` 解码；HEIF 仅 Windows WIC 运行时探测提示（不内置 HEVC 解码）；Ultra HDR 仅只读 Gain Map 探测。 |
| **压缩包直看** | 内置纯 Rust 只读 `ZIP/CBZ`、`7Z/CB7`（含固实与加密头）与 `TAR/.tar.gz`，支持有限嵌套（≤3 层）与按层双密码；可选通过用户本机已装的 `7-Zip 24.01+`（推荐 `26.x`）或 `UnRAR 7.30+` 只读查看 `RAR/CBR`（绝不随包分发）。 | 直接打开 `.zip`/`.cbz`/`.7z`/`.cb7`/`.tar`/`.tgz`/`.rar`/`.cbr`；归档栏内 `Go Up` 与密码提示 | 只读源护栏禁用就地破坏性操作，像素级 `Ctrl+C` / `Ctrl+Alt+S` 仍可用（另存名自动清洗）；未安装外部工具时给出清晰安装提示。 |
| **色彩、渲染与 HDR** | GPU 分块 `wgpu` 渲染与 Lanczos3/Bicubic 重采样、ICC/cICP 色彩管理、`33³` 显示器 3D LUT、Windows 原生 DX12 `scRGB` / `HDR10 PQ` 上屏与 `HDR Settings` 面板、4 档透明背景、5 档独立 RGBA 通道、柔化/柔化并锐化/反相/灰度/棕褐及 BT.2408 / Reinhard / Clip 色调映射。 | `Alt+H` HDR 设置、`Ctrl+Shift+I` 切换 ICC 模式、`0`/`1` 适应/1:1、`Ctrl+K` 固定缩放、`Z`/`Shift+Z` 精细缩放 | ICC 模式 `关闭`/`sRGB`/`显示器`；非 Windows 显示器 ICC 回退 sRGB；淡入淡出与视觉调整仅驻留会话。 |
| **浏览、排序与文件操作** | 单页/双页（`L→R`·`R→L`，含封面单独与左右互换）、缩放平移与滚动锁定、资源管理器自然序与高级排序/分组、幻灯片（1–9 秒间隔/重复/随机/转场）、导航器网格与缩略图胶片条、书签（`Ctrl+B`）、复制/移动到照片文件夹、剪贴板复制/粘贴、另存可见图、重命名、回收站/永久删除、外部编辑器。 | `←/→`、`Home/End`、`Ctrl+C/V`、`Ctrl+Alt+S`、`F2`、`Del`/`Shift+Del`、`Ctrl+E`、`Ctrl+1..9` | 归档内与剪贴板内存图自动禁用破坏性操作；删除默认进回收站并有确认，永久删除强制确认。 |
| **界面与多语言** | `深色`/`浅色`/`跟随系统` 主题、窄窗（最低 `240 px`）溢出折叠菜单、可切换 EXIF/GPS 浮层与元数据信息弹窗，`English` / `简体中文` 运行时即时切换。 | `Tab` EXIF 浮层、`Ctrl+,` 设置、`F1` 关于、`Enter` 文件导航器 | 设置中心涵盖通用、查看与交互、照片文件夹、更新、诊断；语言可跟随系统或运行时切换。 |
| **部署、更新与隐私** | Per-User / Per-Machine Windows 安装版与零注册表便携 zip、原生 Shell 右键菜单与格式关联、`rookieview-cli.exe` 伴随程序、Ed25519 签名双频道（`Stable`/`Preview`）更新、脱敏日志与一键导出脱敏诊断包 `.zip`。 | `rookieview-cli.exe --version`；设置 → 更新 / 诊断 | 不抢默认应用（仅作候选），零遥测；更新先验签、HTTPS 白名单、精确大小与 SHA-256 再应用；便携版绝不写注册表。 |

---

## 规划中功能（Roadmap）

仅列后续里程碑 —— **方案 A** SemVer 排期规矩（PATCH 严禁预排新功能，每个功能分期各占独立 MINOR）以 [docs/project/roadmap.md](docs/project/roadmap.md) 为权威：

| 计划版本 | 主题 | 规划范围 |
| :--- | :--- | :--- |
| **`v0.7.0`**（MINOR） | Webtoon 漫画模式与阅读/窗口增强 | Webtoon 纵向阅读与悬浮小地图、双页封面页、拉伸小图、窗口边框/尺寸控制、书签管理器、文件夹同步监听、AI Prompt/动画信息 |
| **`v0.8.0`**（MINOR） | 批量图像转换器与 CLI 流水线 | 独立 `Image Conversion` 窗口（队列、旋转/缩放、棋盘格实时预览）与批量 CLI 流水线 |
| **`v0.9.0`**（MINOR） | Windows 深度 Shell 集成、壁纸与打印 | Win11 原生右键菜单与缩略图提供程序（`rv_shell.dll`）、桌面壁纸、打印预览弹窗 |
| **`v0.10.0`**（MINOR） | 完整设置中心、Linux 桌面正式化与 RC 加固 | 完整 `Configuration` 页签（关联、右键菜单、快捷键等）、`.deb`/AppImage 分发与全量 K3 验收、启动与性能加固 |
| **`v1.0.0`**（MAJOR） | BandiView v8.06 全功能等价稳定版（GA） | 经 RC 冻结公共契约后发布，达成 BandiView `v8.06` 全功能等价稳定版 |

**长期按需池（On-Demand / Post-1.0）**（不纳入承诺排期）：跨平台独立 HEIC 解码、`.clip`/`.psb` 完整解析、更多界面语言、静态 CRT 评估与 macOS 移植。详见 [docs/project/roadmap.md](docs/project/roadmap.md)。

---

## 安装与快速开始（Windows x64）

- **运行环境**：Windows 10 / Windows 11（64 位 `x86_64`），需要 **Microsoft Visual C++ 2015–2022 Redistributable (x64)**（`VCRUNTIME140.dll`）；未安装时，安装向导会主动检测并引导下载。
  - *为何暂不静态链接 CRT（`/MT`）*：绝大多数 Windows PC 已预装该运行库；保持 `/MD` 避免与 MSVC 运行库工具链及未来进程外原生插件伴随程序产生跨 DLL 堆冲突。
- **安装向导**（`RookieView-v0.6.0-win-x64-setup.exe`）：支持简体中文与 English，默认 Per-User 安装至 `%LOCALAPPDATA%\Programs\RookieView\`，卸载时默认保留用户数据，并可原地升级旧版且保留配置。**Shell 集成** 任务（默认启用）会添加经典 `RookieView >` 级联右键菜单（含全部图片别名与文件夹的「用 RookieView 幻灯片播放」），并把 RookieView 注册为 20 类图像格式（47 个扩展名别名，含 19 种相机 RAW）与 6 个原生压缩包扩展名（`.zip`、`.cbz`、`.7z`、`.cb7`、`.tar`、`.tgz` —— 仅 `Open`，无幻灯片入口，不注册 `.rar`/`.cbr`/通用 `.gz`）的 `Open with` / 默认应用候选（不会抢占现有默认关联）。当前可执行文件尚未购买代码签名证书，首次运行可能触发 Windows SmartScreen 提示。
- **绿色便携版**（`RookieView-v0.6.0-win-x64.zip`）：解压即用，内置 `portable.flag`、`rookieview-updater.exe`、`rv-codec-host.exe` 与 `raw_r.dll`，配置/缓存/日志及更新暂存全部保存在 `<exe_dir>\data\` / `<exe_dir>\.update\`，且不写任何注册表项。（注：`v0.2.2` 便携版需从 Releases 页手动覆盖升级至 `v0.2.3` 或更高版本；`v0.2.3+`（含 `v0.6.0`）因未新增可执行文件，支持应用内无缝更新。）
- **脚本查询版本**：请调用控制台伴随程序 `rookieview-cli.exe --version`。

完整目录布局、日志脱敏规则与卸载说明见：[安装、目录布局与卸载指南](docs/guides/installation-and-data.md)。

> **Linux 用户说明**：Linux 为**实验性**支持（`v0.6.0` 的 K1–K3 已在 WSL2 `ubuntu_dev` 验证，WSLg 受限的 Portal/指针项在该环境仍未验证）。发布流水线产物为 `RookieView-v0.6.0-linux-x64.tar.gz`；仓库内保留 `installer/linux/install-user.sh` 供 XDG 用户级安装与源码体验。Linux 正式 GA（`.deb/AppImage` 分发与全量 K3 验收）计划在 `v0.10.0` 达成，此前尚未正式发行，全量 GUI 视觉验收尚未完成。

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
