# RookieView 长线目标书（Long-horizon Goal）

> 文档编号: GOAL-ROOKIEVIEW-2026-12-16 · 状态: **ACTIVE（长线）** · 设定: 2026-12-16 · 负责人: 用户
> 唯一执行状态源：对应阶段计划的 `Active Checkpoint`（上一功能阶段 [`v0.5.0`](./plans/2026-12-29-v0.5.0-plan.md) 已发布 @ `577889a`（[验收](./acceptance-v0.5.0.md)）；下一开发阶段 [`v0.6.0` 压缩包直看与高级排序](./plans/2026-12-30-v0.6.0-plan.md)，排期见 [roadmap](./roadmap.md)）
> 功能基线版本锁：[ADR-0007](./decisions/0007-parity-baseline-bandiview-v8.06.md) — **严格锁定为 BandiView `v8.06`（Professional 全功能面，Build 35311，2026-12-09，`BandiView.exe 8.6.0.1`），不自动追更 `v8.07+`**。

## 1. 总目标（长线，不变）

**用 Rust + GPUI 对 BandiView v8.06（Build 35311，Windows 10/11 x64+ARM64）做全功能复刻，最终到 v1.0.0 的功能等价。** 以 [feature-matrix 参考副本](../reference/bandiview/feature-matrix.md) 为需求分母，以 [Rust+GPUI 工程评估](../analysis/2026-12-16-rust-gpui-engineering-assessment.md) 为工程基线。

**跨度**：从 2026-12-16 起，跨话轮、跨会话的长线任务；不要求一轮做完，**每轮从 Active Checkpoint 续跑**。

## 2. 长线目标分解（版本路线）

| 里程碑 | 主题 | 状态（2026-12-30） |
|:---:|:---|:---:|
| **v0.0.1** | 能看图的 MVP（20 工作日） | ✅ 已封版（tag `v0.0.1`） |
| **v0.1.0** | 日常可用 + 更新/安装 + 日志/i18n + Win/Linux 地基 | ✅ 已发布（tag `v0.1.0`） |
| **v0.1.1** | 交互补齐 + 单色 SVG + 基础系统注册 | ✅ 已发布（tag `v0.1.1`） |
| **v0.1.2** | 设置中心 + Ed25519 签名自更新 + 双语 What's New | ✅ 已发布（tag `v0.1.2`） |
| **v0.1.3** | 预览时删除当前图片（回收站 / 永久删除） + `BL-044` | ✅ 已发布（tag `v0.1.3` @ `a7e4ed7`） |
| **v0.1.4** | 维护补丁（`BL-011` / `BL-039` / `BL-040` / `BL-045` + 超线文件拆分） | ✅ 已发布（tag `v0.1.4` @ `4c73208`） |
| **v0.2.0** | 多格式（纯 Rust + Win WIC）+ 元数据弹窗 + 缩略图胶片条 + 同名分组 | ✅ 已发布（tag `v0.2.0` @ `9ab9d16`） |
| **v0.2.1** | 纯加固与大文件瘦身（`BL-049`–`BL-060`） | ✅ 已发布（tag `v0.2.1` @ `f8c626a`） |
| **v0.2.2** | UI 资源生命周期修复与架构重构（`BL-061` Wave A/B） | ✅ 已发布（tag `v0.2.2`） |
| **v0.2.3** | 主包分发 LibRaw 进程隔离 + 日志日轮转/诊断包 + 结构化错误 | ✅ 已发布（tag `v0.2.3` @ `e7e9d98`） |
| **v0.3.0** | Wave 0 收敛 + 线性色彩/ICC/SDR 色调映射 + Image/Zoom 面板（方案 A ①） | ✅ 已发布（tag `v0.3.0` @ `a354477`） |
| **v0.3.1** | 缺陷修复版（`BL-070` / `BL-071` / `BL-066` + `BL-073` / `BL-072` / `BL-074` / `BL-069` 注释） | ✅ 已发布（tag `v0.3.1` @ `ca94ec3`） |
| **v0.3.2** | 维护补丁：`BL-075` / `BL-076` / `BL-077`（PATCH） | ✅ 已发布（2026-12-27） |
| **v0.4.0** | 日常文件操作、剪贴板与幻灯片完整版（`BL-030` 全量 + `Ctrl+Alt+S` 另存当前可见图 + `BL-036` 增量） | ✅ 已发布（2026-12-28，tag `v0.4.0` @ `4af29c1`） |
| **v0.5.0** | 原生 HDR10/PQ 上屏与色彩闭环（`BL-028` ③ `NativeHdrPresenter` + `HDR Settings` + 透明通道背景切换 + R/G/B 独立通道 + Ultra HDR Gain Map 评估 + `BL-067` / `BL-068`） | ✅ 已发布（2026-12-30，tag `v0.5.0` @ `577889a`） |
| **v0.6.0** | 压缩包直看与高级排序（内置纯 Rust ZIP/CBZ/7Z/CB7/TAR + 加密/嵌套 + 可选外部 `7-Zip`/`WinRAR` 只读管道支持 RAR/CBR + `BL-029` ② + `BL-035` 增量） | 下一开发阶段（[实施计划](./plans/2026-12-30-v0.6.0-plan.md)） |
| **v0.7.0** | Webtoon 漫画模式与阅读/窗口增强（`BL-029` ① + 双页封面页 `Shift+S` + 拉伸小图 + 窗口边框/尺寸控制 + 书签管理器 `F3` + 文件夹同步监听 + AI Prompt / 动画信息） | 未开始 |
| **v0.8.0** | 批量图像转换器与 CLI 流水线（`BL-031` + `BL-036` 增量） | 未开始 |
| **v0.9.0** | Windows 深度 Shell 集成、壁纸与打印（`BL-036` Stage 2 + `BL-032`） | 未开始 |
| **v0.10.0** | 完整设置中心、Linux 桌面正式化与 RC 加固（`BL-033` / `BL-035` / `BL-036` + Linux 正式化 `BL-004` / `BL-024` / `BL-025` + `BL-009` / `BL-042` / `BL-058` / `BL-005` / `BL-069`） | 未开始 |
| **v1.0.0** | BandiView v8.06 全功能等价稳定版（GA，经 RC 冻结契约后发布） | 未开始 |

长期按需池（On-Demand / Post-1.0，不纳入 `v0.4.0`–`v1.0.0` 承诺排期）：`BL-001`、`BL-003`、跨平台 HEIC 独立解码、`.clip`/`.psb` 完整解析、macOS 移植。

详见 [roadmap](./roadmap.md)。**版本号、分支、许可证** 已由 [ADR-0001/0002/0003](./decisions/index.md) 固化，不再重议。

## 3. 长线运行规则（2026-12-16 早期规则，历史参考）

> **历史归档提示**：本节为 2026-12-16/17 立项期的长线规则原文，其中「当前 v0.0.1 计划 / Active Checkpoint」「backlog-v0.0.1.md」等表述仅属当时阶段。当前版本状态与排期一律以 [docs/project/roadmap.md](./roadmap.md) 为唯一真相源（截至 2026-12-27：最新已发布 `v0.3.1`，下一维护补丁 `v0.3.2`，首个功能 MINOR `v0.4.0`）。

1. **唯一真相源**：执行状态只认当前阶段计划的 `Active Checkpoint`（当前 [v0.0.1 计划 §Active Checkpoint](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)）。本目标书只定方向，不另写并行进度账。
2. **每个回合开始**：读本文件 → 读当前计划的 Active Checkpoint → 做“当前任务”的下一可执行步骤 → 更新 checkpoint（状态、最近验证、下一步）→ 再报告。
3. **连续跑**：长线任务不等待用户逐次确认（已拍板项不再问）；只有碰硬停边界（改公共契约/不可逆/外部权限）才请示。
4. **范围锁**：当前阶段之外的东西写 `docs/project/backlog-v0.0.1.md`，不插队。0.0.1 只做 [v0.0.1 §1.1](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md) 的 8 条。
5. **冲刺规则**：时间盒 20 工作日到点就发 v0.0.1；未完成→v0.0.2。G0 不过→停。
6. **证据口径**：所有宣称要带证据/命令/日期；未验证写未验证。性能目标见 [performance-targets.md](./performance-targets.md)（按本机 i5-9300H/16GB/GTX1650 定制）。

## 4. 历史执行台账（2026-12-17 封版快照，非当前状态）

> **历史归档提示**：下表为 2026-12-17 封版时的旧执行台账（含当时「下一步（立即）」启动 `v0.1.0` 的记录），仅作历史快照保留，不代表当前进度或下一步计划。当前状态与后续排期以 [docs/project/roadmap.md](./roadmap.md) 为唯一真相源。

| 项 | 状态 |
|:---|:---|
| 前期调研/评估/文档核对 | ✅ 完成（analysis/、reference/） |
| D-01/D-02/D-03/D-04/D-05~D-08 | ✅ 全部 Accepted → ADR-0001/0002/0003/0004/0005 |
| `v0.0.1` MVP 交付 | ✅ **已封版（tag `v0.0.1`，`dual-round-review` `PASS`）**，绿色包 `dist/RookieView-v0.0.1-win-x64.zip` 已构建 |
| `v0.1.0` 架构与原型预研 | ✅ **已完成**（[ADR-0005](./decisions/0005-v0.1.0-render-update-installer-arch.md) · [原型报告](./spike-v0.1.0-report.md) 分支 `spike/v0.1.0-wgpu-render` @ `f9ef598` · [v0.1.0 实施计划](./plans/2026-12-17-v0.1.0-plan.md)） |
| 下一步（立即） | ① 可并行启动 `v0.1.0` Wave 0–3（`V1-01`~`V1-09` 无阻塞任务）；② 同步触发本机 `UI-1-Delta` + `UI-2` 采集以解锁 Wave 4（`V1-10`/`V1-11`） |
| 已 Accepted 决定 | D-01 SemVer；D-02 trunk-based；D-03 Apache-2.0 + NOTICE；D-04 方案 A；`/MD` 动态 VC++；D-05 离屏 `wgpu 31` + GPUI `paint_image`；D-06 Inno Setup 6 + Linux XDG；D-07 GitHub Releases `latest.json` + `ureq`；D-08 默认严格对齐 `UI-1`（含 `Esc` 退出）+ `ClassicZoom` 开关 |

## 5. 历史证据索引（早期归档，非当前状态）

> 以下为立项与早期阶段的证据链接快照，仅作归档；当前排期与版本状态见 [docs/project/roadmap.md](./roadmap.md)。

- [v0.0.1 计划](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md) · [roadmap](./roadmap.md) · [decisions](./decisions/index.md)
- [S0 技术预检报告](./spike-report.md) · [性能基线与目标](./performance-targets.md)
- [评估](../analysis/2026-12-16-rust-gpui-engineering-assessment.md) · [文档核对](../analysis/2026-12-16-bandiview-doc-crosscheck.md)
- [参考文档](../reference/README.md) · [开源竞品](../reference/open-source/README.md)

## 6. 历史变更记录（2026-12-16 – 2026-12-21，归档）

> 本节仅记录立项期早期变更，后续版本变更以 [CHANGELOG.md](../../CHANGELOG.md) 与 [roadmap.md](./roadmap.md) 为准。

- 2026-12-16：创建为长线目标书；纳入已 Accepted 的 D-01/2/3、v0.0.1 计划、S0 进行中状态。
- 2026-12-21：`v0.1.4` 已发布（tag `v0.1.4` @ `4c73208`）；`v0.2.0` `E-0` Spike 完成并全量定稿 [ADR-0010](./decisions/0010-v0.2.0-codecs-safety-metadata-thumbnails.md)（纯 Rust 零随包 DLL、`avif-decode` + `nasm`、RAW 拆 `v0.2.1` `BL-047`），正式进入 `E-1`。
