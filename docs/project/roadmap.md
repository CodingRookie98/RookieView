# RookieView 路径规划（Roadmap）

> 2026-12-16 · 讨论稿 · 与 [v0.0.1 计划](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md) 配套

## 1. 北极星与路径总览

**最终目标**：BandiView v8.06 全功能等价复刻（Rust + GPUI）。**当前唯一目标**：最快做出 **v0.0.1 MVP**。

策略：**先纵切、再横扩**。0.0.1 只做一条端到端最窄的“打开→看→翻”；验证技术栈与产品闭环后，再按能力层一个个加宽。不要先铺平台（插件系统/全部 crate/多语言）。

| 版本 | 主题 | 大致范围 | 前置 |
|:---:|:---|:---|:---|
| **v0.0.1** | 能看图的 MVP | 五格式、缩放/平移、同目录翻页、旋转翻转/全屏；**已于 2026-12-17 封版（tag `v0.0.1`）** | ✅ 已完成 |
| v0.0.2 | 修补 | 只修 0.0.1 已知 bug；无新功能（按需触发，无阻塞 bug 可直接进 `v0.1.0`） | v0.0.1 |
| **v0.1.0** | 日常可用 + 更新/安装 + 跨平台地基 | P1 余项 + P2（动画/幻灯片/书签/多窗口/照片文件夹）+ **版本更新检测** + **安装器**；**Windows 主力首发实测，架构/渲染同步兼容 Linux（macOS 暂缓）** | v0.0.1 + `UI-1-Delta`/`UI-2` + ADR-0005 |
| v0.2.0 | 多格式 | P3（HEIC/AVIF/JXL/EXR/RAW/PSD 等） | v0.1.0 |
| v0.3.0 | 色彩 / HDR | P4（lcms2 ICC、HDR10 链路） | v0.2.0 |
| v0.4.0 | 压缩包 / 漫画 | P5 + Webtoon | v0.2.0 |
| v0.5.0 | 转换器 / CLI | P6 | v0.3.0 |
| v0.6.0 | 桌面系统集成 | P7（Windows Shell / 右键 / 打印 / 关联；Linux 桌面条目对应预留） | v0.1.0 可并行 |
| v0.9.0 | RC / 全量收尾 | P8 | 前项 |
| v1.0.0 | 全功能等价 | 需求全表 | v0.9.0 |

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
