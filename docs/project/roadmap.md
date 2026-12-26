# RookieView 路径规划（Roadmap）

> 2026-12-26 更新 · 长期路线图（`v0.0.1`–`v0.3.1` 已封版发布；`v0.3.1` 为缺陷修复版（`BL-070` / `BL-071` / `BL-066` + `BL-073` / `BL-072` / `BL-074` / `BL-069` 注释）@ `ca94ec3`；下一功能阶段为原生 HDR10/PQ 交换链上屏与 `HDR Settings` 面板（`BL-028` ③），`BL-046` DP 1.4 链路已就绪）

## 1. 北极星与路径总览

**最终目标**：BandiView v8.06 全功能等价复刻（Rust + GPUI）。**当前状态**：已发布 **`v0.3.1`**（tag `v0.3.1` @ `ca94ec3`，[验收](./acceptance-v0.3.1.md)）；下一功能阶段为原生 DXGI HDR10/PQ 交换链上屏 + `HDR Settings` 面板（`BL-028` ③；①② 已随 `v0.3.0` 发布）。

策略：**先纵切、再横扩**。0.0.1 只做一条端到端最窄的“打开→看→翻”；验证技术栈与产品闭环后，再按能力层一个个加宽。不要先铺平台（插件系统/全部 crate/多语言）。

| 版本 | 主题 | 大致范围 | 前置 |
|:---:|:---|:---|:---|
| **v0.0.1** | 能看图的 MVP | 五格式、缩放/平移、同目录翻页、旋转翻转/全屏；**已于 2026-12-17 封版（tag `v0.0.1`）** | ✅ 已完成 |
| **v0.1.0** | 日常可用 + 更新/安装 + 双语首发 | 10 格式、`wgpu` 渲染、双页/动画/幻灯片/书签/照片文件夹复制、日志脱敏、双频道更新、Fluent 中英、Windows 双模式安装器与便携版；**已公开发布（Linux 暂缓/实验性，K3 豁免）** | ✅ 已发布 |
| **v0.1.1** | 截图缺口快修 & 基础系统注册 | 顶栏 `GPS` 按钮、底栏 Scrubber 进度拖拽条、`Photo Folder` 移动与一键打开、`Sort` 拍摄/创建日期与升降序、`BL-010`/`BL-012`（`BL-026`）、单色线性 SVG 图标精修（`BL-034`）；Windows **`Open with` / 默认应用候选注册**（仅 10 种已支持格式、不强抢默认，`BL-035` 首期）与**经典右键菜单静态级联 `RookieView >`**（纯注册表、`More options` 可用，`BL-036` Stage 1）；**已交付并封版（2026-12-19）** | ✅ 已发布 |
| **v0.1.2** | 设置迁移 + 签名自更新 + 双语更新说明 | 轻量可扩展 `Settings` 弹窗（左栏分组 + 扩展位，迁出 `About` 设置项并接出既有 `AppConfig`，含 `需重启生效` 徽章与未知字段保留）；Windows 安装版 + 便携版应用内下载、**Ed25519 签名验证**、SHA-256 与重启更新（`UpdateMode` 4 档、Per-Machine UAC 降级、Inno `AppMutex`、`rookieview-updater.exe` 白名单替换回滚）；更新前/后双语同源 `What's New`（`release-notes/vX.Y.Z.json` + 非阻塞顶部提示条）；`BL-023` 失败退避、`BL-025` 核心清单容错、`BL-037` 截图重拍与 `BL-038` 权限位回退（[ADR-0009](./decisions/0009-v0.1.2-settings-signed-updater-whats-new.md) · [计划](./plans/2026-12-19-v0.1.2-plan.md) · [验收](./acceptance-v0.1.2.md)）；**已交付 v0.1.2（2026-12-19）** | ✅ 已交付 |
| **v0.1.3** | 预览时删除当前图片 | `Delete` 按设置删除（默认移至系统回收站），`Shift+Delete` 临时永久删除（不绑 `Backspace`）；回收站默认确认（可勾选不再提示），永久删除始终强制确认；双页模式仅删主图并按当前排序补位邻图 / 末张回空屏；位置不支持回收站时弹「取消 / 改为永久删除」绝不静默降级；接入 `Settings` 与右键菜单；修复 `BL-044` 空态 EXIF 残影（`BL-041`，[计划](./plans/2026-12-20-v0.1.3-delete-image-plan.md) · [验收](./acceptance-v0.1.3.md)） | ✅ 已发布（tag `v0.1.3`） |
| **v0.1.4** | 维护补丁与大文件瘦身 | 修复 `BL-011`、`BL-039`、`BL-040`、`BL-045`；拆分 5 个超 1000 行生产 `.rs` 文件（[计划](./plans/2026-12-20-v0.1.4-maintenance-plan.md) · [验收](./acceptance-v0.1.4.md)） | ✅ 已发布（tag `v0.1.4`） |
| v0.2.0 | 多格式 + 缩略图体验 | 纯 Rust 多格式（`hdr`/`exr`/`dds`/`jxl-oxide`/`psd`/`resvg`/`hayro-jpeg2000`/`pcx`/`avif-decode` + `nasm`）+ Win WIC HEIF 探测（`D-HEVC=A`；**RAW 拆 `v0.2.1` `BL-047`**），`Group RAW+JPG / PSD+CLIP`、`Meta information` 弹窗、导航器缩略图胶片条（`BL-027`）、`BL-009` 样本与 fuzz 门禁、`BL-035` 增量关联（[验收](./acceptance-v0.2.0.md)） | ✅ 已发布（tag `v0.2.0`） |
| **v0.2.1** | 纯加固与大文件瘦身 | `v0.2.0` 审查/验收遗留项闭环（`BL-057`/`BL-050`/`BL-049`/`BL-058`+`BL-005`/`BL-051`/`BL-052`/`BL-053`/`BL-055`/`BL-056`/`BL-059`/`BL-019`/`BL-054`/`BL-060`），拆分 `persistence_and_updater.rs`/`reading_modes.rs`/`wgpu_engine.rs`（[验收](./acceptance-v0.2.1.md)） | ✅ 已发布（tag `v0.2.1`） |
| **v0.2.2** | UI 资源生命周期修复与架构重构 | 修复缩略图胶片条每帧重建 `RenderImage`（P0）与 120ms 轮询空转、`rv-ui` 同步文件 I/O 异步化与 `ShellExecuteW` 迁出（`rv-ui` 零 `serde` / `#![forbid(unsafe_code)]`）、`ShellConfig` 11 回调收敛为 3 Seam、抽 `rv-ui/src/widgets/` 并拆 `dialogs/settings/` 与 `persistence/dto.rs`、补后台池与离屏 Target 按需回收（`BL-061` Wave A/B + U5/R5，[计划](./plans/2026-12-23-v0.2.2-refactor-and-ui-lifecycle-plan.md) · [验收](./acceptance-v0.2.2.md)） | ✅ 已发布（tag `v0.2.2`） |
| **v0.2.3** | 主包分发 LibRaw 隔离沙箱 + 可观测性与结构化错误 | 主包随附可替换 `LibRaw 0.22.3` 动态库（双端统一源码编译、`LGPL-2.1-only`、同 Release 附源码包）+ 独立进程外沙箱 crate `rv-codec-host` + `native/THIRD_PARTY_NATIVE.json` + `GroupingPreference::RawFirst` UI 与同名分组实时折叠（`BL-064`）+ 19 RAW 关联（`BL-047`/`BL-009`/`BL-035`）；按日 + 5 MiB 双维度日志轮转留 14 份（`BL-063`）；一键导出脱敏诊断包 `.zip`（`BL-006`）；`ImageError` 结构化双语本地化（`BL-013`）；删图停幻灯片测试与 Linux 回收站错误细分（`BL-043`）（[ADR-0011](./decisions/0011-v0.2.3-bundled-libraw-isolation-and-observability.md) · [计划](./plans/2026-12-25-v0.2.3-plan.md) · [验收](./acceptance-v0.2.3.md)） | ✅ 已发布（tag `v0.2.3`） |
| **v0.3.0** | Wave 0 收敛 + 线性色彩/图像与缩放（方案 A ①） | **Wave 0**（`BL-061` Wave C：`FileNavigator` 迁 `gpui::uniform_list`、4 弹窗迁懒创建子 `Entity`、`ViewSnapshot` 收敛 + `navigation.rs` 拆分；闭环 `BL-062` `shell*.rs ≤ 700`）+ `BL-065` 截断 JPEG 治理 + `moxcms 0.8.2` ICC/cICP 色彩管理（`Off`/`Srgb`/`Monitor` + `Ctrl+Shift+I`）+ `PixelBuffer::Rgba16F` 线性浮点管线与 BT.2408/Reinhard HDR→SDR 色调映射 + `Image` 滤镜/色彩调整与 `Zoom` 高级面板（`±1%`/`Ctrl+K` 固定缩放/固定滚动位置，`BL-028` ①②）（[ADR-0012](./decisions/0012-v0.3.0-linear-color-pipeline-wave0-and-hdr-staging.md) · [计划](./plans/2026-12-25-v0.3.0-plan.md) · [验收](./acceptance-v0.3.0.md)） | ✅ 已发布（tag `v0.3.0` @ `a354477`） |
| **v0.3.1** | 缺陷修复版（维护补丁） | 修复 `BL-070`（懒加载弹窗重入 panic）、`BL-071`（Linux `wayland`+`x11` 窗口后端与 CI/Release 依赖）、`BL-066`（CLI `--profile` 覆盖持久化隔离）、`BL-073`（短时 OSD 自动消退）、`BL-072`（XDG `cache_dir` 契约对齐）、`BL-074`（Linux 卸载空 `mimeinfo.cache` 清理）与 `BL-069` 测试注释（[验收](./acceptance-v0.3.1.md)） | ✅ 已发布（tag `v0.3.1` @ `ca94ec3`） |
| 下一功能版本（待定） | 原生 HDR10/PQ 上屏与 HDR 设置面板（方案 A ②） | `NativeHdrPresenter: ViewportPresenter` 原生 DXGI HDR10/PQ / scRGB 交换链上屏 + Windows `DisplayConfig`/`DXGIOutput6` 峰值亮度/白电平探测 + `HDR Settings` 面板（`BL-028` ③）；复用 `v0.3.0` 线性浮点与 WGSL 接缝零返工（`BL-046` 已就绪，实机开测前必过 `HDR Pre-Flight Gate`） | v0.3.0 |
| v0.4.0 | 压缩包 / Webtoon 漫画 | P5（ZIP/CBZ/7Z/RAR 等 + 嵌套/密码）、`Webtoon` 纵向阅读 + 右下角 Minimap 小地图、压缩包/文件夹排序与 Explorer 排序（`BL-029`）；按需增量注册 CBZ/CBR 等关联候选（`BL-035`） | v0.2.0 |
| v0.5.0 | 文件操作与幻灯片增强 | 应用内右键菜单 7 图标快捷栏、剪贴板复制/粘贴、重命名（删除确认已提前至 `v0.1.3` / `BL-041`）、资源管理器定位、外部编辑器 `Ctrl+E`、`Slideshow` 增强（`Ctrl+1~9`/重复/随机/翻页特效，`BL-030`）；经典右键级联菜单按需挂入新动作（`BL-036`） | v0.1.x |
| v0.6.0 | 批量转换器 / CLI | P6（独立 `Image Conversion` 窗口：队列、缩放/旋转、棋盘格实时预览与预估体积 + CLI 批量转换，`BL-031`）；经典右键级联菜单挂入转换入口（`BL-036`） | v0.3.0 |
| v0.7.0 | 深度 Shell 集成 + 打印 | P7（`rv_shell.dll` COM 缩略图 `IThumbnailProvider`、**Win11 顶层右键菜单 `IExplorerCommand`** + MSIX Sparse Package 签名评估，`BL-036` Stage 2；壁纸、`Print` 独立打印预览弹窗，`BL-032`）；按需评估重启 Linux 桌面发行与 K3 验收（`BL-024`） | v0.1.0 可并行 |
| v0.8.0 – v0.9.0 | 设置中心 / RC 收尾 | P8（`Configuration` 11–12 页签：含 `Association` / `Context Menu` 开关、单实例、窗口吸附、边界策略、快捷键/鼠标自定义，`BL-033`/`BL-035`/`BL-036`；`BL-009` fuzz 安全门禁与全量验收） | 前项 |
| v1.0.0 | 全功能等价稳定版 | 冻结公共契约，完成 BandiView v8.06 目标范围打磨（遵循 SemVer 2.0.0，`0.x.0` 可自然演进至 `0.10.0+` 后再升 `1.0.0`） | v0.9.0 |

> **平台支持矩阵（2026-12-17 用户确认）**：
> - **Windows (`x86_64-pc-windows-msvc`)**：当前开发与主力实测首发平台。
> - **Linux (`x86_64-unknown-linux-gnu`)**：纳入全平台战略目标，从 `v0.1.0` 起在渲染（跨平台 `wgpu`）、路径/对话框/更新/安装接口上避免 Windows 死绑；**本地 Linux 移植、编译、WSLg 功能验证与平台专属修复统一在本机 WSL2（`ubuntu_dev` 原生 ext4 目录）执行**，并由 GitHub Actions `ubuntu-latest` CI 兜底（详见 [engineering-playbook.md](./engineering-playbook.md) §1.2 与 [verification-policy.md](./verification-policy.md) §3 K）。
> - **macOS**：因暂无设备实测，暂缓适配与构建，仅保持 `rv-core` / `rv-image` 纯 Rust 零平台污染。

## 2. 到 v0.0.1 的具体路径：20 个工作日

`D0 拍板 → S0 技术预检(D1–3) —G0→ S1 骨架(D4–5) → S2 最小查看闭环(D6–10) → S3 日常查看(D11–15) → S4 打包验收(D16–20) → tag v0.0.1`

- **唯一生死 gate = G0**：D3 末同一 GPUI 窗口显示 24MP JPEG + 滚轮缩放无崩。不过 → 停、回退（评估 §9）。
- **S0 要验证的 4 件**：① GPUI 窗口/标题/拖放/文件对话框；② 从文件→我们 decoder→GPUI RenderImage 显示；③ 24MP 计时+内存；④ `cargo build --release` 干净。
- **不在 0.0.1 的**：HDR、ICC、HEIC/AVIF/JXL/RAW/PSD/CLIP、压缩包、转换器、Shell 集成、多语言、设置页。任何这时冒出的新点子写 backlog，不插队。
- 详细任务与验收：[v0.0.1 实施方案 §2](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)；DoD：[§1](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)。

## 3. 决策状态（2026-12-16）

- D-01 版本号 → ✅ Accepted → [ADR-0001](./decisions/0001-version-numbering.md)
- D-02 分支 → ✅ Accepted → [ADR-0002](./decisions/0002-branch-management.md)
- D-03 许可证 → ✅ Accepted → [ADR-0003](./decisions/0003-open-source-license.md)（Apache-2.0 + NOTICE）
- D-04 架构骨架与防测试击穿治理 → ✅ Accepted（2026-12-17）→ [ADR-0004](./decisions/0004-architecture-and-testing-guardrails.md) · [架构设计](./architecture.md) · [重构与长期实施计划](./plans/2026-12-17-architecture-refactor-and-long-term-plan.md)
- D-05~D-08 `v0.1.0` 渲染桥接/安装器/更新协议/默认键鼠 → ✅ Accepted（2026-12-17）→ [ADR-0005](./decisions/0005-v0.1.0-render-update-installer-arch.md) · [v0.1.0 原型报告](./spike-v0.1.0-report.md) · [v0.1.0 原子实施计划](./plans/2026-12-17-v0.1.0-plan.md)

原始三条提案：

见 [v0.0.1 三项决策提案](./decisions/2026-12-16-v0.0.1-decision-proposals.md)：
- **D-01 版本号** → 推荐 SemVer 2.0.0，`v0.0.1` tag（0.0.x=内部预览，0.1.0=公开 alpha，1.0.0=全功能）
- **D-02 分支** → 推荐 trunk-based GitHub Flow：`main` + 短生命分支 + PR squash + annotated tag
- **D-03 许可证** → 推荐代码 `MIT OR Apache-2.0` 双许可（文档 CC-BY-4.0）；参考 GPL 只读不 copy，HDRView BSD 可借鉴

## 4. 阶段映射（与工程评估）

评估 §6 的 P0–P8 是完整项目的阶段。本路线只把 **P0 的缩水子集 + P1 的 1/3 提前成 v0.0.1**：被删的 5 个 gate（大图 tile、HDR、FFI 构建、ICC、Shell）搬到 0.1.0 之后，不算 0.0.1 门禁。完整级段表仍看 [工程评估 §6](../analysis/2026-12-16-rust-gpui-engineering-assessment.md)。
