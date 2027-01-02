# RookieView 路径规划（Roadmap）

> 2027-01-02 更新 · **排期唯一真相源**（[ADR-0001 2026-12-27 修订](./decisions/0001-version-numbering.md)）
>
> **当前状态**：**`v0.6.0` RELEASED / 已发布**（2027-01-02，`main` @ `9a9b4a7`，annotated tag `v0.6.0`，GitHub Release 与滚动 `update-manifest` 已核验发布；见 [v0.6.0 验收记录](./acceptance-v0.6.0.md)）；上一已发布 **`v0.5.0`**（tag `v0.5.0` @ `577889a`，`BL-028` ③ / `BL-067` / `BL-068` + 透明背景 4 档 + R/G/B/A 5 档通道 + Ultra HDR 只读探测，见 [验收记录](./acceptance-v0.5.0.md)）；再上一已发布为 **`v0.4.1`**（tag `v0.4.1` @ `1a921cd`，[验收记录](./acceptance-v0.4.1.md)）。下一功能阶段为 **`v0.7.0`**（Webtoon 漫画模式与阅读/窗口增强：Minimap / `BL-029` ① / `BL-084` / `BL-085`）。
>
> **方案 A 规则**：自 `v0.4.0` 起严格回归 SemVer——严禁向 PATCH 位预排新功能，大功能分期各自占独立 MINOR（可按需演进至 `0.10.0+`），PATCH 仅用于纯缺陷修复 / 安全 / 性能维护。`ADR-0012` 原定「`v0.3.1` 原生 HDR10/PQ 上屏」的时点安排已改排至 `v0.5.0`；`ADR-0012` 关于线性色彩管线与 `NativeHdrPresenter` 接缝的架构决策仍然有效。

## 1. 北极星与排期原则

- **最终目标**：BandiView `v8.06` Professional（`Build 35311`，`2026-12-09`，[ADR-0007](./decisions/0007-parity-baseline-bandiview-v8.06.md)）全功能等价复刻（Rust + GPUI + wgpu）；不自动追更 `v8.07+`，不复制其商标、美术、文案或许可/广告闸门。
- **排期治理**：本文件是**唯一排期真相源**；[Backlog](./backlog.md) 的「建议目标版本」、[README](../../README.md) / [README.zh-CN](../../README.zh-CN.md) 的精简 Roadmap 均由本表映射，不得另立版本或把新功能预排进 PATCH。ADR 只记录架构决策，不构成排期承诺。
- **SemVer 边界**：`v0.3.2`（PATCH）只修已登记缺陷；`v0.4.0`–`v0.10.0` 各为一个独立 MINOR 功能分期；`v1.0.0`（MAJOR）在 RC 冻结公共契约后作为 GA 发布。0.x 阶段不承诺跨 MINOR 的公共契约稳定，1.0.0 起承诺。
- **交付策略**：先纵切、再横扩——每个 MINOR 交付一条可独立验收的完整能力闭环；未纳入本表的想法先登记 Backlog，不插队、不抢占 PATCH。

## 2. 方案 A 现行排期表（2026-12-27 起）

| 版本 | 类型 | 主题 | 范围与待办映射 | 状态 |
| :---: | :---: | :--- | :--- | :---: |
| **v0.3.2** | PATCH（维护补丁） | 维护补丁：OSD 计时协调 / 多窗口 CLI 覆盖边界 / What's New 滚动 | 修复 **`BL-075`**（OSD 直写/清除路径统一经 `refresh_osd_dismiss` 协调自动消退计时）、**`BL-076`**（多窗口 New Window 按字段单调修订号继承已解除的 CLI `--profile` 覆盖掩码，旧窗口不覆盖新选择）、**`BL-077`**（What's New 弹窗正文最大高度与垂直滚动，标题栏与底部按钮不裁切）（[验收](./acceptance-v0.3.2.md)） | ✅ 已发布（tag `v0.3.2` @ `5a3b8cc`） |
| **v0.4.0** | MINOR | 日常文件操作、剪贴板与幻灯片完整版 | **`BL-030` 全量**（应用内右键 7 图标快捷栏、剪贴板复制/粘贴图片 `Ctrl+C`/`Ctrl+V`、重命名 `F2`、在资源管理器中显示、外部编辑器 `Ctrl+E`；`Slideshow` 补齐 `Ctrl+1~9`（1–9s）/ `Ctrl+0` 停止、重复/随机、翻页特效）+ **`Ctrl+Alt+S` 另存当前可见图** + **`BL-036` 经典右键增量**（47 个扩展别名 + `Directory` 的本地化「用 RookieView 幻灯片播放」与 `--slideshow "%1"`）+ **`--slideshow` CLI**（[验收记录](./acceptance-v0.4.0.md)） | ✅ 已发布（tag `v0.4.0` @ `4af29c1`） |
| **v0.4.1** | PATCH（维护补丁） | 维护补丁：流式异步捕获 / 重命名加固 / 窄窗溢出菜单 | 修复 **`BL-078`**（`<= 5` 行 `RollingRowRing` + `50 MP/64 MiB` 预算护栏 + `background_executor()` 卸载 + `clipboard_copy_gen` 代次守卫）、**`BL-079`**（Unicode `CONIN$`/`CONOUT$`/上标 `COM¹⁻³`/`LPT¹⁻³` + 128-bit `SystemRandom` 无覆盖重试/回滚透传 + 扩展名变更非阻断警告）、**`BL-080`**（顶/底栏 `...` 溢出菜单、`< 290px` 断点、横幅之上层级与 `Esc` 协同）（[验收记录](./acceptance-v0.4.1.md)） | ✅ 已发布（tag `v0.4.1` @ `1a921cd`） |
| **v0.5.0** | MINOR | 原生 HDR10/PQ 上屏与色彩闭环 | **`BL-028` ③ `NativeHdrPresenter`**（路线 A 无归属 `WS_POPUP` DX12 Underlay，优先 `scRGB`、回退 `HDR10/PQ` + `DisplayConfig`/`DXGIOutput6` 峰值/白电平探测）+ **`HDR Settings` 面板（`Alt+H`）** + 透明通道背景 4 档 + R/G/B/A 5 档通道 + Ultra HDR / ISO 21496-1 只读探测 + **`BL-067`**（GPU `33³` 3D LUT）+ **`BL-068`**（`PreparedColorCache` 清理与 `256 MiB` 上限）；[验收记录](./acceptance-v0.5.0.md) | ✅ 已发布（tag `v0.5.0` @ `577889a`） |
| **v0.6.0** | MINOR | 压缩包直看与高级排序 | 内置纯 Rust 宽松许可直看 **ZIP/CBZ/7Z/CB7/TAR/.tar.gz**（含加密、嵌套与双密码及解压资源护栏）；**RAR/CBR（含加密 RAR5）采用方案 1 可选外部解压器策略**（绝不随包分发非自由 `UnRAR` 库，探测用户本机已装 `7-Zip`/`WinRAR` 或设置指定路径经只读独立进程管道解包，未装时清晰引导）+ **`BL-029` ②**（`Sort` 补齐压缩包/文件夹间切换排序：`Name` / `Date modified` / `Descending` 与按资源管理器顺序）+ **`BL-035` 增量**（仅注册 6 个原生内置格式 `.zip`/`.cbz`/`.7z`/`.cb7`/`.tar`/`.tgz`，右键仅 `Open`，不注册 RAR/CBR/通用 `.gz`）；[验收记录](./acceptance-v0.6.0.md) | ✅ 已发布（2027-01-02，tag `v0.6.0` @ `9a9b4a7`，Release Run `53266823559` 全绿） |
| **v0.7.0** | MINOR | Webtoon 漫画模式与阅读/窗口增强 | **`BL-029` ①**（`Webtoon` 纵向阅读 + 右下角悬浮 Minimap 缩略图小地图与当前视口指示框）+ 双页封面页 `Shift+S` + 拉伸小图 + 窗口边框/尺寸控制 + 书签管理器 `F3` + 文件夹同步监听 + AI Prompt / 动画信息 + 顺延自 `v0.6.0` 的 **`BL-084`**（Ultra HDR 完整合成）与 **`BL-085`**（归档原始字节复制/移动到照片文件夹） | 下一里程碑 |
| **v0.8.0** | MINOR | 批量图像转换器与 CLI 流水线 | **`BL-031`**（独立 `Image Conversion` 窗口：文件队列、旋转/缩放、棋盘格背景实时预览与输出像素/文件名/预估体积信息）+ CLI 批量转换流水线 + **`BL-036` 增量**（经典右键挂入转换入口） | 排队 |
| **v0.9.0** | MINOR | Windows 深度 Shell 集成、壁纸与打印 | **`BL-036` Stage 2**（`rv_shell.dll` COM：`IThumbnailProvider` 缩略图与 Win11 顶层原生 `IExplorerCommand` 右键菜单，按格式开关、快速路径隔离防崩 + MSIX Sparse Package 身份包与签名评估）+ **`BL-032`**（桌面壁纸 + 独立 `Print` 打印预览弹窗：打印机选择/属性、实时页边距预览、份数、四周边距、缩放、旋转 90°、适应纸张） | 排队 |
| **v0.10.0** | MINOR | 完整设置中心、Linux 桌面正式化与 RC 加固 | **完整设置中心与集成收口**：**`BL-033` / `BL-035` / `BL-036`**（`Configuration` 11–12 页签：`Association` / `Context Menu` 开关、单实例、窗口吸附、首尾图/压缩包边界行为、更新设置、快捷键/鼠标自定义等）；**Linux 桌面正式化**：**`BL-004` / `BL-024` / `BL-025`**（`.deb/AppImage` 官方分发、窗口置顶、全量 K3 验收，达成后 Linux 正式 GA）；**RC 加固**：**`BL-009`**（持续/CI 化 fuzz 安全门禁收口）/ **`BL-042`**（`trash 5.4.2` 未维护依赖替换或本地薄封装）/ **`BL-058`**（启动性能）/ **`BL-005`**（启动耗时根因优化）/ **`BL-069`**（静默宿主性能门禁评估） | 排队 |
| **v1.0.0** | MAJOR | BandiView v8.06 全功能等价稳定版（GA） | 经 RC 冻结公共契约后发布：达成 BandiView `v8.06` Professional（`Build 35311`）全功能等价稳定版；冻结公共 API、配置 schema 与格式/交互契约，自 `1.0.0` 起承诺公共契约稳定 | 排队 |

- **PATCH 边界**：`v0.3.2` 是维护补丁（只修 `BL-075` / `BL-076` / `BL-077`，[验收记录](./acceptance-v0.3.2.md)），不承载新功能；自 `v0.4.0` 起严禁向 PATCH 位预排新功能。
- **RAR 策略（2026-12-27 用户拍板方案 1）**：严守 `GPL-3.0-only` 与 [ADR-0008](./decisions/0008-relicense-gpl-3.0-only.md) 宽松第三方依赖红线，绝不静态链接或随包分发非自由 `UnRAR` 库；`v0.6.0` 内置纯 Rust 宽松许可 **ZIP/CBZ/7Z/CB7/TAR**（含加密/嵌套），`.rar`/`.cbr` 通过可选外部进程调用用户本机 `7-Zip` / `WinRAR`（只读管道解包，未安装时友好提示）。
- **版本号规划**：`0.x.0` 各独立功能分期按序推进，可自然演进至 `0.10.0+` 后再升 `v1.0.0`（[ADR-0001](./decisions/0001-version-numbering.md)）。
- **历史时点纠偏**：原排期曾把原生 HDR10/PQ 上屏与 `HDR Settings` 列在 `v0.3.1`；`v0.3.1` 实际已作为缺陷修复维护版发布，原生 HDR10/PQ 上屏与 `HDR Settings` 按方案 A 改排至 `v0.5.0`（`BL-028` ③；①② 已随 `v0.3.0` 发布）。

## 3. 长期按需池（On-Demand / Post-1.0）

以下条目**不纳入** `v0.4.0`–`v1.0.0` 的承诺排期，保留在 Backlog 或架构边界中按需评估，不因未排期而丢弃：

| 条目 | 内容 | 触发口径 / 当前边界 |
| :--- | :--- | :--- |
| **`BL-001`** | 评估 `+crt-static` 静态链接 `VCRUNTIME140.dll` | On-Demand (Post-1.0)：当前保持 `/MD` 动态 CRT，开源后视用户裸机无运行库需求再定 |
| **`BL-003`** | 第三语言等 i18n 扩展（如繁中 `zh-TW`、日语 `ja`、韩语 `ko`） | On-Demand (Post-1.0)：开源后按 GitHub Issues / Discussions 社区呼声由维护者 + AI 按需生成（Closed External PRs） |
| **跨平台 HEIC 独立解码** | 不依赖 Windows WIC 的跨平台 HEIC/HEIF 独立解码（含 HEVC 软解与许可评估） | On-Demand (Post-1.0)：当前 Windows 仅 WIC 运行时探测/提示，不承诺内置 HEVC 解码 |
| **`.clip` / `.psb` 完整解析** | CLIP STUDIO PAINT `.clip` 与大型文档 `.psb` 完整解析 | On-Demand (Post-1.0)：当前 `.clip` 仅作同名伴生标记、`.psb` 不在解码支持范围 |
| **macOS 移植** | macOS 适配、构建与发布 | On-Demand (Post-1.0)：暂无设备实测；当前仅保持 `rv-core` / `rv-image` 纯 Rust 零平台污染 |

## 4. 平台支持矩阵（2026-12-27 更新）

| 平台 | 状态 | 说明 |
| :--- | :---: | :--- |
| **Windows (`x86_64-pc-windows-msvc`)** | **正式支持 / 主力首发平台** | 当前开发与主力实测平台；`v0.3.1` 已通过 Windows Tier 0（`local-check.ps1` exit 0，76 个 test-result 块 / 0 failed）与 Tier 1 实机 CUA（3 PASS / 0 FAIL），发布安装版与便携版。`v0.4.0` release-prep 已验证全量本地门禁、Windows Tier 2 CUA（Pass 1 + 3/3 定向复测）与 WSL2 K1/K2/核心 K3；真实宿主 HKCU 安装/卸载与安装器/注册表 harness 仍延后（[验收 § 边界](./acceptance-v0.4.0.md)）。 |
| **Linux (`x86_64-unknown-linux-gnu`)** | **实验性 / Experimental（Wayland/X11 verified on WSL2）** | `v0.6.0` 已发布 `RookieView-v0.6.0-linux-x64.tar.gz`（Release Run `53266823559` 的 `Linux x64 release tarball` 全绿）；`v0.3.1` 已在 WSL2 验证 Wayland/X11 真窗口与 XDG 用户级安装/卸载（[验收 §3/§7](./acceptance-v0.3.1.md)）；`v0.4.0` 在 WSL2 `ubuntu_dev` 通过 K1（84 groups / 758 passed / 0 failed / 3 ignored）、K2 与 K3 核心启动/日志脱敏及剪贴板/重命名/外部编辑器/幻灯片/CLI 核心冒烟（WSLg 受限的 Portal/指针/`wl-copy` GUI 项标 BLOCKED，X11 偶发屏外落位登记 `BL-081`），持续随 GitHub Actions `ubuntu-latest` CI 与本地 WSL2（`ubuntu_dev` 原生 ext4）演进；计划在 `v0.10.0` 完成 `.deb/AppImage` 官方分发与全量 K3 验收后正式 GA。当前仍为实验性，并非正式支持的 Linux 桌面发行版。 |
| **macOS** | **暂不支持（On-Demand / Post-1.0）** | 暂无设备实测，仅保持 `rv-core` / `rv-image` 纯 Rust 零平台污染；排期见 §3 长期按需池。 |

## 5. 已发布历史（v0.0.1 – v0.3.1，只读快照）

> 以下为已发布版本的交付记录；早期 Linux「暂缓 / K3 豁免」为当时决策，现行 Linux 实验性口径以 §4 为准。

| 版本 | 主题 | 大致范围 | 状态 |
|:---:|:---|:---|:---|
| **v0.0.1** | 能看图的 MVP | 五格式、缩放/平移、同目录翻页、旋转翻转/全屏；**已于 2026-12-17 封版（tag `v0.0.1`）** | ✅ 已完成 |
| **v0.1.0** | 日常可用 + 更新/安装 + 双语首发 | 10 格式、`wgpu` 渲染、双页/动画/幻灯片/书签/照片文件夹复制、日志脱敏、双频道更新、Fluent 中英、Windows 双模式安装器与便携版；**已公开发布（当时 Linux 暂缓/实验性，K3 豁免）** | ✅ 已发布 |
| **v0.1.1** | 截图缺口快修 & 基础系统注册 | 顶栏 `GPS` 按钮、底栏 Scrubber 进度拖拽条、`Photo Folder` 移动与一键打开、`Sort` 拍摄/创建日期与升降序、`BL-010`/`BL-012`（`BL-026`）、单色线性 SVG 图标精修（`BL-034`）；Windows **`Open with` / 默认应用候选注册**（仅 10 种已支持格式、不强抢默认，`BL-035` 首期）与**经典右键菜单静态级联 `RookieView >`**（纯注册表、`More options` 可用，`BL-036` Stage 1）；**已交付并封版（2026-12-19）** | ✅ 已发布 |
| **v0.1.2** | 设置迁移 + 签名自更新 + 双语更新说明 | 轻量可扩展 `Settings` 弹窗（左栏分组 + 扩展位，迁出 `About` 设置项并接出既有 `AppConfig`，含 `需重启生效` 徽章与未知字段保留）；Windows 安装版 + 便携版应用内下载、**Ed25519 签名验证**、SHA-256 与重启更新（`UpdateMode` 4 档、Per-Machine UAC 降级、Inno `AppMutex`、`rookieview-updater.exe` 白名单替换回滚）；更新前/后双语同源 `What's New`（`release-notes/vX.Y.Z.json` + 非阻塞顶部提示条）；`BL-023` 失败退避、`BL-025` 核心清单容错、`BL-037` 截图重拍与 `BL-038` 权限位回退（[ADR-0009](./decisions/0009-v0.1.2-settings-signed-updater-whats-new.md) · [计划](./plans/2026-12-19-v0.1.2-plan.md) · [验收](./acceptance-v0.1.2.md)）；**已交付 v0.1.2（2026-12-19）** | ✅ 已交付 |
| **v0.1.3** | 预览时删除当前图片 | `Delete` 按设置删除（默认移至系统回收站），`Shift+Delete` 临时永久删除（不绑 `Backspace`）；回收站默认确认（可勾选不再提示），永久删除始终强制确认；双页模式仅删主图并按当前排序补位邻图 / 末张回空屏；位置不支持回收站时弹「取消 / 改为永久删除」绝不静默降级；接入 `Settings` 与右键菜单；修复 `BL-044` 空态 EXIF 残影（`BL-041`，[计划](./plans/2026-12-20-v0.1.3-delete-image-plan.md) · [验收](./acceptance-v0.1.3.md)） | ✅ 已发布（tag `v0.1.3`） |
| **v0.1.4** | 维护补丁与大文件瘦身 | 修复 `BL-011`、`BL-039`、`BL-040`、`BL-045`；拆分 5 个超 1000 行生产 `.rs` 文件（[计划](./plans/2026-12-20-v0.1.4-maintenance-plan.md) · [验收](./acceptance-v0.1.4.md)） | ✅ 已发布（tag `v0.1.4`） |
| v0.2.0 | 多格式 + 缩略图体验 | 纯 Rust 多格式（`hdr`/`exr`/`dds`/`jxl-oxide`/`psd`/`resvg`/`hayro-jpeg2000`/`pcx`/`avif-decode` + `nasm`）+ Win WIC HEIF 探测（`D-HEVC=A`；**RAW 拆 `v0.2.1` `BL-047`**），`Group RAW+JPG / PSD+CLIP`、`Meta information` 弹窗、导航器缩略图胶片条（`BL-027`）、`BL-009` 样本与 fuzz 门禁、`BL-035` 增量关联（[验收](./acceptance-v0.2.0.md)） | ✅ 已发布（tag `v0.2.0`） |
| **v0.2.1** | 纯加固与大文件瘦身 | `v0.2.0` 审查/验收遗留项闭环（`BL-057`/`BL-050`/`BL-049`/`BL-058`+`BL-005`/`BL-051`/`BL-052`/`BL-053`/`BL-055`/`BL-056`/`BL-059`/`BL-019`/`BL-054`/`BL-060`），拆分 `persistence_and_updater.rs`/`reading_modes.rs`/`wgpu_engine.rs`（[验收](./acceptance-v0.2.1.md)） | ✅ 已发布（tag `v0.2.1`） |
| **v0.2.2** | UI 资源生命周期修复与架构重构 | 修复缩略图胶片条每帧重建 `RenderImage`（P0）与 120ms 轮询空转、`rv-ui` 同步文件 I/O 异步化与 `ShellExecuteW` 迁出（`rv-ui` 零 `serde` / `#![forbid(unsafe_code)]`）、`ShellConfig` 11 回调收敛为 3 Seam、抽 `rv-ui/src/widgets/` 并拆 `dialogs/settings/` 与 `persistence/dto.rs`、补后台池与离屏 Target 按需回收（`BL-061` Wave A/B + U5/R5，[计划](./plans/2026-12-23-v0.2.2-refactor-and-ui-lifecycle-plan.md) · [验收](./acceptance-v0.2.2.md)） | ✅ 已发布（tag `v0.2.2`） |
| **v0.2.3** | 主包分发 LibRaw 隔离沙箱 + 可观测性与结构化错误 | 主包随附可替换 `LibRaw 0.22.3` 动态库（双端统一源码编译、`LGPL-2.1-only`、同 Release 附源码包）+ 独立进程外沙箱 crate `rv-codec-host` + `native/THIRD_PARTY_NATIVE.json` + `GroupingPreference::RawFirst` UI 与同名分组实时折叠（`BL-064`）+ 19 RAW 关联（`BL-047`/`BL-009`/`BL-035`）；按日 + 5 MiB 双维度日志轮转留 14 份（`BL-063`）；一键导出脱敏诊断包 `.zip`（`BL-006`）；`ImageError` 结构化双语本地化（`BL-013`）；删图停幻灯片测试与 Linux 回收站错误细分（`BL-043`）（[ADR-0011](./decisions/0011-v0.2.3-bundled-libraw-isolation-and-observability.md) · [计划](./plans/2026-12-25-v0.2.3-plan.md) · [验收](./acceptance-v0.2.3.md)） | ✅ 已发布（tag `v0.2.3`） |
| **v0.3.0** | Wave 0 收敛 + 线性色彩/图像与缩放 | **Wave 0**（`BL-061` Wave C：`FileNavigator` 迁 `gpui::uniform_list`、4 弹窗迁懒创建子 `Entity`、`ViewSnapshot` 收敛 + `navigation.rs` 拆分；闭环 `BL-062` `shell*.rs ≤ 700`）+ `BL-065` 截断 JPEG 治理 + `moxcms 0.8.2` ICC/cICP 色彩管理（`Off`/`Srgb`/`Monitor` + `Ctrl+Shift+I`）+ `PixelBuffer::Rgba16F` 线性浮点管线与 BT.2408/Reinhard HDR→SDR 色调映射 + `Image` 滤镜/色彩调整与 `Zoom` 高级面板（`±1%`/`Ctrl+K` 固定缩放/固定滚动位置，`BL-028` ①②）（[ADR-0012](./decisions/0012-v0.3.0-linear-color-pipeline-wave0-and-hdr-staging.md) · [计划](./plans/2026-12-25-v0.3.0-plan.md) · [验收](./acceptance-v0.3.0.md)） | ✅ 已发布（tag `v0.3.0` @ `a354477`） |
| **v0.3.1** | 缺陷修复版（维护补丁） | 修复 `BL-070`（懒加载弹窗重入 panic）、`BL-071`（Linux `wayland`+`x11` 窗口后端与 CI/Release 依赖）、`BL-066`（CLI `--profile` 覆盖持久化隔离）、`BL-073`（短时 OSD 自动消退）、`BL-072`（XDG `cache_dir` 契约对齐）、`BL-074`（Linux 卸载空 `mimeinfo.cache` 清理）与 `BL-069` 测试注释（[验收](./acceptance-v0.3.1.md)） | ✅ 已发布（tag `v0.3.1` @ `ca94ec3`） |

## 6. 历史参考：v0.0.1 路径与早期决策状态

### 6.1 到 v0.0.1 的具体路径：20 个工作日（历史）

`D0 拍板 → S0 技术预检(D1–3) —G0→ S1 骨架(D4–5) → S2 最小查看闭环(D6–10) → S3 日常查看(D11–15) → S4 打包验收(D16–20) → tag v0.0.1`

- **唯一生死 gate = G0**：D3 末同一 GPUI 窗口显示 24MP JPEG + 滚轮缩放无崩。不过 → 停、回退（评估 §9）。
- **S0 要验证的 4 件**：① GPUI 窗口/标题/拖放/文件对话框；② 从文件→我们 decoder→GPUI RenderImage 显示；③ 24MP 计时+内存；④ `cargo build --release` 干净。
- **不在 0.0.1 的**：HDR、ICC、HEIC/AVIF/JXL/RAW/PSD/CLIP、压缩包、转换器、Shell 集成、多语言、设置页。任何这时冒出的新点子写 backlog，不插队。
- 详细任务与验收：[v0.0.1 实施方案 §2](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)；DoD：[§1](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)。

### 6.2 早期决策状态（2026-12-16 记录）

- D-01 版本号 → ✅ Accepted → [ADR-0001](./decisions/0001-version-numbering.md)（现行严格 SemVer 口径见该 ADR 2026-12-27 修订与本文 §2）
- D-02 分支 → ✅ Accepted → [ADR-0002](./decisions/0002-branch-management.md)
- D-03 许可证 → ✅ Accepted → [ADR-0003](./decisions/0003-open-source-license.md)（后被 [ADR-0008](./decisions/0008-relicense-gpl-3.0-only.md) 的 `GPL-3.0-only` 重许可取代）
- D-04 架构骨架与防测试击穿治理 → ✅ Accepted（2026-12-17）→ [ADR-0004](./decisions/0004-architecture-and-testing-guardrails.md) · [架构设计](./architecture.md) · [重构与长期实施计划](./plans/2026-12-17-architecture-refactor-and-long-term-plan.md)
- D-05~D-08 `v0.1.0` 渲染桥接/安装器/更新协议/默认键鼠 → ✅ Accepted（2026-12-17）→ [ADR-0005](./decisions/0005-v0.1.0-render-update-installer-arch.md) · [v0.1.0 原型报告](./spike-v0.1.0-report.md) · [v0.1.0 原子实施计划](./plans/2026-12-17-v0.1.0-plan.md)

原始三条提案见 [v0.0.1 三项决策提案](./decisions/2026-12-16-v0.0.1-decision-proposals.md)：
- **D-01 版本号** → 推荐 SemVer 2.0.0，`v0.0.1` tag（0.0.x=内部预览，0.1.0=公开 alpha，1.0.0=全功能）
- **D-02 分支** → 推荐 trunk-based GitHub Flow：`main` + 短生命分支 + PR squash + annotated tag
- **D-03 许可证** → 推荐代码 `MIT OR Apache-2.0` 双许可（文档 CC-BY-4.0）；参考 GPL 只读不 copy，HDRView BSD 可借鉴

### 6.3 阶段映射（与工程评估，历史）

评估 §6 的 P0–P8 是完整项目的阶段。本路线只把 **P0 的缩水子集 + P1 的 1/3 提前成 v0.0.1**：被删的 5 个 gate（大图 tile、HDR、FFI 构建、ICC、Shell）搬到 0.1.0 之后，不算 0.0.1 门禁。完整级段表仍看 [工程评估 §6](../analysis/2026-12-16-rust-gpui-engineering-assessment.md)。
