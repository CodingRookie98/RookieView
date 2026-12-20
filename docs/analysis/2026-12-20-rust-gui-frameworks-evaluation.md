# 2026 Rust GUI 框架横向调研与 RookieView 选型复评报告

> **文档控制**
> - **文档编号**: ANALYSIS-ROOKIEVIEW-GUI-EVAL-2026-12-20
> - **评估日期**: 2026-12-20
> - **状态**: 决策参考（不自动推翻既有架构，切换框架须新建 Superseding ADR）
> - **事实纠偏（首要声明）**：RookieView 当前**不是 GTK**，而是 **`GPUI = 0.3.0`（Zed 开源的 GPU 加速 Rust UI 框架，Apache-2.0）+ 离屏 `wgpu = 31.0.1` 渲染桥接**（见 `Cargo.toml`、`crates/rv-ui/Cargo.toml`、`crates/rv-render/Cargo.toml`）。
> - **证据口径**：本仓代码行数、`gpui-0.3.0` / `wgpu-31.0.1` 内部实现均直接核验自本机仓库与 Cargo 缓存源码；外部框架版本、许可与能力边界取自 2026-12 公开资料与 crates.io/docs.rs/GitHub 检索结果（未在本机逐个编译跑分，相关性能与 Windows IME 实机表现均标注“待实测/未验证”）。
> - **关联文档**：[2026-12-16 Rust+GPUI 深度评估](./2026-12-16-rust-gpui-engineering-assessment.md) · [ADR-0004](../project/decisions/0004-architecture-and-testing-guardrails.md) · [ADR-0005](../project/decisions/0005-v0.1.0-render-update-installer-arch.md) · [ADR-0008](../project/decisions/0008-relicense-gpl-3.0-only.md)

---

## 1. 一页结论（Executive Summary）

**核心判断：不建议在此时推翻 `GPUI 0.3.0` 切换框架。最稳健、总成本最低且最符合 BandiView 对标上限的路线，是「继续保留 `GPUI 0.3.0` 作应用外壳 + 在 `v0.3.0` 将已有的 `rv-render`（`wgpu 31.0.1`）升级为原生子 `HWND` / DirectComposition 的真 HDR10 图像视口」。**

做出这一判断有 4 条硬依据：

1. **没有“开箱即用 HDR10 看图引擎”的现成 Rust GUI 框架**：截至 2026 年底，无论是 `GPUI 0.3.0`、`egui 0.38`、`iced 0.14`、`anomalyco/rune`（2026-11 公开）、`Slint`、`Floem`、`Xilem/Masonry`、`Freya`、`gtk4-rs` 还是 `Tauri`/`Dioxus`，**都不提供**直接面向专业图像查看器的完整管线（Windows DX12 10-bit/FP16 HDR10 交换链、`SetColorSpace1` / PQ / scRGB 元数据、ICC 多显示器软打样、大图瓦片金字塔、低延迟预取）。核心难点永远在自建的 `rv-render` / 视口层，而不在按钮/设置页外壳。
2. **本仓 `wgpu 31.0.1` 已经具备原生 HDR 基础，无需为 HDR 换 UI 框架**：本机 Cargo 缓存实证显示 `wgpu-31.0.1`（`rv-render` 已经在依赖它）已原生提供 `SurfaceColorSpace::ExtendedSrgbLinear`（`Rgba16Float`）与 `SurfaceColorSpace::Bt2100Pq`（`Rgb10a2Unorm`）；而 `gpui_renderer_d3d11-0.3.0` 仍锁定 `DXGI_FORMAT_B8G8R8A8_UNORM`，`gpui_platform_windows-0.3.0` 甚至未接入 `gpui_renderer_wgpu`。这意味着在 `v0.3.0` 做子 `HWND`/DirectComposition 混合视口本来就是“正道”，换框架也避不开动态切换 HDR/SDR 表面格式重建的复杂度。
3. **当前切换并非零成本，但架构解耦保护了底线**：得益于 `ADR-0004` 的 5-Crate 解耦，核心领域与基础层（`rv-core` + `rv-image` + `rv-render` + 大部分 `rv-app`）几乎零 UI 绑定；但 **`rv-ui` 已有 36 个文件、12,938 行源码 + 3,212 行测试** 耦合 `gpui`，再加上已跑通验收的中文 IME、自定义标题栏、悬停底栏、无边框全屏、双语安装/更新弹窗与 CUA 测试基线。现在重写 UI 预计耗掉 **1–2 个完整 `v0.1.x` 周期**，且不会自动解决任何 HDR/RAW/压缩包核心难题。
4. **许可红线淘汰了部分看似诱人的选手**：`Slint` 的免费开源分支是 `GPLv3`，若用于保留未来闭源商业双许可空间（`ADR-0008`），要么接受免费版署名约束（Royalty-free，且仅限桌面/移动/Web），要么付费购买商业授权；`gtk4-rs` 则是 `LGPL` + Windows 端分发体积爆炸（压缩 30–50 MB，解压 80–150+ MB）且 Windows HDR/ICC 支持薄弱。

> **如果未来真的要换框架，唯一值得进入决赛圈的两个候选是**：
> - **`iced 0.14` + `wgpu`**（`MIT`，Elm 单向数据流最契合 `rv-core`，支持 `widget::shader` 与 `multi-window`，视觉更现代）；
> - **`egui/eframe 0.38` + `wgpu`**（`MIT OR Apache-2.0`，最轻量、AI/MCP 调试生态 `egui_mcp` 最强、写自定义渲染回调最简单，但默认 UI 观感和复杂保留态面板精致度弱于 GPUI）。

---

## 2. 本仓现状与迁移成本定量快照（2026-12-20 实测）

| Crate | 生产文件数 | 生产源码行数 | 测试行数 | UI 框架耦合度 | 换框架能否 100% 复用 |
| :--- | ---: | ---: | ---: | :--- | :---: |
| `rv-core` | 13 | 4,179 | 2,872 | 零（纯 `std`） | ✅ 是 |
| `rv-image` | 6 | 1,554 | 2,024 | 零 | ✅ 是 |
| `rv-render` | 6 | 1,831 | 695 | 零（纯 `wgpu 31.0.1` + `bytemuck`） | ✅ 是（升级为核心 HDR 视口） |
| `rv-app` | 21 | 6,781 | 1,311 | 极低（仅 `main.rs` 2 处引用 `gpui_platform`） | ✅ ~90%（重写窗口启动壳） |
| **`rv-ui`** | **36** | **12,938** | **3,212** | **高（27 个文件直接引用 `gpui`）** | ❌ **基本重写** |

> 另：`locales/{en,zh-CN}/main.ftl` 各 335 行可 100% 复用；`rv-ui` 中纯逻辑 helper（翻译、主题色板、文件操作、布局数学）可抽离复用，但所有渲染树、事件路由、弹窗、右键菜单、无边框标题栏、悬停控制条、动画条与 UI 契约测试都必须重做。

### 2.1 本机源码核验的关键渲染事实

- **`gpui_platform_windows-0.3.0/Cargo.toml`**：仅暴露 `d3d11` feature（依赖 `gpui_renderer_d3d11`），**未接入** `gpui_renderer_wgpu`。
- **`gpui_renderer_d3d11-0.3.0`**：`directx_renderer.rs:71` 仍硬编码 `RENDER_TARGET_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM`，未检索到 `DXGI_FORMAT_R16G16B16A16_FLOAT`、`SetColorSpace1` 或 `DXGI_COLOR_SPACE_*`。
- **`gpui_renderer_wgpu-0.3.0`**：虽然使用 `wgpu`，但在 `wgpu_renderer.rs:402/473` 硬编码 `Bgra8Unorm` 与 `SurfaceColorSpace::Auto`。
- **`wgpu-31.0.1`（本仓 `rv-render` 当前锁定版本）**：`src/documentation/color/hdr_surfaces.rs` 已明确文档化并支持：
  - `SurfaceColorSpace::ExtendedSrgbLinear`（scRGB）+ `TextureFormat::Rgba16Float`
  - `SurfaceColorSpace::Bt2100Pq`（HDR10）+ `TextureFormat::Rgb10a2Unorm`
- **`Cargo.lock` 的 `tokio` 备注**：检索 `Cargo.lock` 第 4945 行存在 `tokio` 记录（为非目标/dev 传递条目，具体归属待 `cargo tree` 复查；按现有 `acceptance-v0.1.3.md` 记录，双目标 `cargo deny --locked check` 禁令仍通过）。

---

## 3. 2026 主流 Rust GUI / 渲染路线横向总览矩阵

| 框架 / 路线 | 参考版本（2026-12） | 许可证（对 `ADR-0008` 兼容性） | 渲染后端 | HDR10 / 10-bit 实况 | Windows IME / AccessKit | 依赖 `tokio`? | 安装体积 / 运行时特征 | 对 RookieView 适配度 |
| :--- | :--- | :--- | :--- | :--- | :--- | :---: | :--- | :---: |
| **`GPUI`（当前）** | `0.3.0`（pin） | `Apache-2.0` ✅ | Win: D3D11 8-bit；Linux: Vulkan/wgpu | 外壳 **不支持**（须自建子 `HWND` + `wgpu 31`） | IME 已接 Win32；AccessKit Windows UIA | 否 | 小（当前 Win setup ~9.9 MB）；启动快 | **★★★★☆（外壳极佳，视口须分离）** |
| **`egui` / `eframe`** | `0.38.x` | `MIT OR Apache-2.0` ✅ | `wgpu`（默认）/ `glow` | `wgpu` 底层支持，但运行时切 `Rgba16Float` 需重建表面状态 | `egui-winit` IME；原生 AccessKit + `egui_mcp` | 可选（不强制） | 小；即时模式 CPU 开销可控 | **★★★★☆（强备选，观感偏工具风）** |
| **`iced`** | `0.14.x` | `MIT` ✅ | `wgpu`（`iced_wgpu`）/ `tiny-skia` | 支持 `widget::shader`；HDR 表面仍依赖 `wgpu` 配置与补改 | `winit` IME；AccessKit 集成 | 可选（feature） | 小~中；Elm 模型契合 `rv-core` | **★★★★☆（强备选，迁移成本大）** |
| **`anomalyco/rune`** *(2026-11 公开)* | `git rev` / `0.0.0-dev.N`（**极早期 alpha**） | `MIT` ✅（但须 `[patch.crates-io]` git 依赖 ⚠️） | `wgpu ~30.0.1`（Win DX12 / Linux Vulkan / macOS Metal） | Apple Metal EDR 与 `Rgba16Float` 缓存层；**Win DX12 HDR10 未证实** | Win IME 子句支持 + AccessKit + **原生 Headless (`--snap`/`--tree`)** | **部分路径引入 `tokio` ⚠️** | 中；架构极新，~13.1k stars；文档与生态尚薄 | **★★★☆☆（头号长期观察，当前勿迁）** |
| **`Slint`** | `1.x`（活跃） | **GPLv3 / Royalty-free（带署名限制）/ 付费商业** ⚠️ | Skia / FemtoVG / Software / `wgpu` 可集成 | 无开箱即用 HDR10 图像查看交换链 | 较成熟（桌面/嵌入式） | 否 | 极小；编译快 | **★★☆☆☆（商业双许可受限）** |
| **`Xilem` + `Masonry` + `Vello`** | `0.5.0`（2026-12，**alpha**） | `Apache-2.0` ✅ | Vello Classic / CPU / Hybrid (`wgpu`) | Peniko 支持现代色域；OS HDR 交换链仍待底层完善 | `winit` + Parley/HarfRust + AccessKit | 否 | 中；未来潜力极大 | **★★☆☆☆（仍属 alpha，API 变动频繁）** |
| **`Floem`** | `0.2.x` | `MIT` ✅ | `wgpu` / Vger / Vello（实验） / `tiny-skia` | 需自行绕开 UI 后端处理 HDR 交换链 | `winit` 基础 IME；a11y 演进中 | 否 | 中；Lapce 生态，社区较小 | **★★☆☆☆（生态与 Windows 成熟度偏弱）** |
| **`Freya`** | 活跃演进（Dioxus 核） | `MIT` ✅ | **Skia**（非 `wgpu` 主链路） | 受 Skia 抽象限制，无直接 `wgpu`/HDR10 管线 | 依赖 `winit` 与 Skia 文本 | 视配置 | 中（带 Skia） | **★★☆☆☆（不利于自定义 `wgpu`/HDR）** |
| **`Dioxus Desktop`** | 活跃演进 | `MIT OR Apache-2.0` ✅ | OS WebView（Wry / Tao） | 受 WebView2/WebKitGTK 限制，难以掌控 HDR10 | 系统 WebView 原生较强 | 常见配套 | 依赖系统 WebView2；多进程内存更高 | **★☆☆☆☆（不适合高速看图器）** |
| **`Tauri v2`** | `2.x` 成熟 | `MIT OR Apache-2.0` ✅ | OS WebView（Wry） | 受 WebView / WebGPU 限制；大图传输开销大 | 系统 WebView 原生最强 | **强关联常见** | 包体小，但 WebView 运行内存高、冷启动慢 | **★☆☆☆☆（定位偏 Web 桌面壳）** |
| **`gtk4-rs` + `Relm4`** | 成熟 | **`LGPL-2.1+`** ⚠️ | GSK（Vulkan/GL/NGL） | Linux Wayland 领先；**Windows HDR/ICC 弱** | 系统级强 | 否（GLib 主循环） | **Windows 打包 30–50 MB 压缩 / 80–150+ MB 解压** | **★☆☆☆☆（Windows 体验与分发重）** |
| **`winit` / `Win32` + 纯 `wgpu 31`** | 稳定基建 | `Apache-2.0` / `MIT` ✅ | 原生 `wgpu` / DX12 / Vulkan | **完全自主掌控 HDR10 / scRGB / Tile** | 无 UI 控件（需全手写 IME/a11y/菜单） | 否 | 最小、最快 | **★★★☆☆（仅适合做视口，不适合写 12 页设置）** |

> 注：以上 `wgpu` / `egui` / `iced` / `Slint` / `Xilem` / `Floem` / `Freya` / `Dioxus` / `Tauri` / `gtk4-rs` 的外部信息取自 2026-12 检索结果（来源见 §7）；其中 `GPUI 0.3.0` 与 `wgpu 31.0.1` 的渲染细节直接核验自本机 Cargo 缓存。

---

## 4. 核心候选深度优缺点评析

### 4.1 `GPUI 0.3.0`（当前栈 — 留守评估）
- **优势**：
  - Zed 官方独立仓库（`zed-industries/gpui`，Apache-2.0），专为 120 FPS 高性能桌面应用设计；Flexbox（Taffy）+ retained 状态模型非常适合做出质感接近 BandiView/现代编辑器的**精修深浅主题、半透明 EXIF 浮层、悬停胶囊栏、设置中心与多窗口**。
  - 社区已有 `gpui-component`（60+ 现成组件，后续 `v0.8.0` 12 页设置中心可按需评估引入并审计许可）。
  - 本仓已经踩平了 Windows 自定义无边框标题栏、OLE 拖放、AccessKit/IME 接线、单色 SVG 图标、双语 Fluent 排版、`v0.1.0`–`v0.1.3` 实机验收及 ~772ms 的 `T-03` 首帧基线（`acceptance-v0.1.3.md` §6.1）。
- **劣势与真实风险**：
  - **Pre-1.0 API 波动**（因此当前 `Cargo.toml` 严格锁定 `=0.3.0`）。
  - **Windows 外壳渲染仍是 D3D11 8-bit `BGRA8_UNORM`**，无 HDR10/10-bit/scRGB；`gpui_renderer_wgpu` 也尚未接入 Windows 且默认 `Bgra8Unorm`。
  - **非图像引擎**：没有内建瓦片金字塔、ICC 或 HDR 元数据（**但这本来就由我们自己的 `rv-render` 承担**）。
- **工程解法**：`v0.3.0` 按 [2026-12-16 评估](./2026-12-16-rust-gpui-engineering-assessment.md) §3.2 规划，在主窗口客户区叠加/嵌入原生子 `HWND`（或 DirectComposition visual），直接挂载 **`rv-render`（`wgpu 31`）** 的 `SurfaceColorSpace::Bt2100Pq` / `ExtendedSrgbLinear` 交换链，GPUI 只负责四周透明/悬浮控制条与弹窗。

### 4.2 `egui` / `eframe 0.38`（第一备选：极简务实派）
- **优势**：
  - 生态最成熟、`MIT OR Apache-2.0`、`wgpu` 为默认一等渲染后端；即时模式（immediate mode）写自定义 `CallbackTrait` 嵌入 `wgpu` 渲染非常简单。
  - `egui 0.38` 引入了 `classes` 样式作用域、系统字体提供器与 **`egui_inspection` / `egui_mcp`**（对 AI 智能体自动化读 AccessKit 树与交互调试非常友好）。
  - 对开发者心智负担极低，编译与迭代快，不强制 `tokio`。
- **劣势**：
  - 即时模式在做**精致现代感 UI**（如复杂毛玻璃/分层浮层、精调间距、动画过渡、12 页设置中心、响应式窄窗断点）时，通常比 GPUI 更偏“工程工具/调试器”观感，需要大量自定义样式代码。
  - **HDR 同样不是开箱即用**：虽然 `wgpu` 底层支持，但在 `eframe` 里动态在 SDR（`Rgba8Unorm`）与 HDR（`Rgba16Float`）表面格式之间切换时，公开 issue 明确记录了需重建上下文/渲染器避免黑屏等边界问题。
  - 即使迁移，仍然要在 `eframe` 回调之上自己写 tile 金字塔、ICC、色调映射和 HDR10 元数据。

### 4.3 `iced 0.14`（第二备选：架构优雅派）
- **优势**：
  - **`MIT` 许可**、`tokio` 仅作可选 feature（符合 `deny.toml` 禁 `tokio` 红线）、`wgpu` 一等支持、原生 `widget::shader` 与 `multi-window`、`AccessKit`。
  - **Elm 单向架构（`State → View → Message → Update`）与 RookieView 现有 `Command → ViewerSession → Effect/Snapshot` 高度同构**，概念映射自然，长期可维护性强。
- **劣势**：
  - 自定义无边框标题栏、悬停淡入控制栏、右键菜单边界钳位等精致细节仍需大量手工打磨；与 GPUI 一样，**不内置 HDR10 图像查看交换链**（仍需改造或自建 `wgpu` 表面）。
  - 社区生态与现成复杂组件库成熟度（如树表、多栏设置、拖拽缩略图条）不如 `gpui-component` / Web 生态丰富。
  - 迁移成本仍需重写全部 `rv-ui` 12,938 行源码 + 3,212 行测试。

### 4.4 `anomalyco/rune`（2026-11 公开新星 — 头号观察对象，当前不建议迁移）

> **同名消歧**：Rust 生态里 `rune-rs/rune` 是嵌入式动态脚本语言；本节调研的是 Anomaly（OpenCode 团队）开发的 GPU 原生跨平台 UI 框架 **`anomalyco/rune`**（`MIT`，公开约 1 个月即达 ~13.1k stars）。

- **为什么它非常惊艳（尤其适合 AI 团队）**：
  - **Headless-First / Agent-First 原生验证**：内置 `--snap`（渲染 PNG）、`--tree`（导出元素树）、`--script`（含模拟文件拖放 `drag_files`/`drop_files`），直击 RookieView 当前 `qa-cua/` 抢占前台焦点、Explorer OLE 拖放难自动化、截图慢的痛点。
  - **极现代的纯 Rust 核心栈**：`wgpu`（macOS 直走 `objc2-metal`）+ Taffy（Flex/Grid/Block）+ Parley/HarfRust/skrifa/fontique + 渲染线程解析弹簧动画（120Hz 不重建视图树）+ `AccessKit` + Windows IME 子句解析（`ImmGetCompositionStringW`/`GCS_COMPATTR`）+ `rfd` / XDG portal 原生文件对话框与 `on_drop_files`。
  - **许可友好**：`MIT`，符合 `ADR-0008`。
- **当前直接劝退 RookieView 的 4 条硬冲突 / 风险**：
  1. **强制 Git 依赖 + 大面积 `[patch.crates-io]`（撞 `deny.toml` 红线）**：目前无稳定 crates.io 主版本，仅推荐锁定 git revision 或 `0.0.0-dev.N`，且消费端必须用 `[patch.crates-io]` 把 **`winit`、`wgpu-hal`、`naga`、`sctk-adwaita`、`parley_engine`** 全部替换到同一 git rev。这直接违反本仓 `deny.toml` 的 `unknown-git = "deny"` 供应链策略，且会大幅增加维护和审计负担。
  2. **`wgpu` 版本分叉冲突**：Rune 当前绑定 **`wgpu ~30.0.1`**（及自定义补丁 `wgpu-hal`/`naga`），与 RookieView `rv-render` 已锁定的 **`wgpu = "=31.0.1"`** 直接冲突。
  3. **`tokio` 依赖风险**：检索其配置显示系统集成/后台任务等路径拉入 `tokio`；是否能在最小 feature 下彻底零 `tokio` 尚未验证，若不可剥离则撞上本仓 `deny.toml` 的 `deny = ["tokio"]`。
  4. **极早期 Alpha 与 Windows HDR10 未证实**：公开仅约 1 个月，API 频繁 breaking change；其公开 HDR/EDR 资料集中在 Apple Metal `CAMetalLayer` 与内部 `Rgba16Float` 缓存（甚至有 issue 指出缓存层无条件分配 `Rgba16Float` 带来 8 B/px 显存开销），**Windows DX12 `SetColorSpace1`/HDR10 尚未见证实**；上游仍处快速打磨期，DX12 驱动/复杂控件成熟度不足。
- **定位建议**：排在 `Xilem` 之上成为**长期观察名单第 1 位（Watchlist #1）**。在 `v0.3.0` / `v0.9.0` 复评时，若满足以下 4 条件可重新评估：① 发布稳定 crates.io 版本且取消强制 `[patch.crates-io]`；② 对齐/支持新版 `wgpu` 且证实 Windows DX12 HDR10 表面；③ 确认可零 `tokio` 编译；④ Windows IME / 多窗口 / 驱动兼容经半年以上验证。

### 4.5 明确不建议的路线（快速排除原因）
- **`Slint`**：三许可模型中开源分支为 `GPLv3`；一旦 RookieView 未来想行使 `ADR-0008` 保留的闭源商业双许可权，免费免版税许可带有强制署名要求（且排除嵌入式），彻底去署名需付费订阅——增加不必要法务成本。
- **`gtk4-rs` / `Relm4`**：虽然在 Linux 原生体验极佳，但 RookieView **主力首发平台是 Windows**；Windows 上打包 GTK4 会引入大量 C 运行时 DLL（压缩 30–50 MB，解压 80–150+ MB），且 GTK4 的色彩管理与 HDR 主战场在 Linux Wayland，Windows 端明显落后。
- **`Tauri v2` / `Dioxus Desktop`**：依赖系统 WebView（WebView2/WebKitGTK），不仅带来跨进程内存开销、冷启动波动与不同 OS 内核差异，更致命的是**24MP–50MP（96–200 MiB RGBA8）像素帧无法低延迟零拷贝直通 GPU 显示，也无法掌控原生 DXGI HDR10 交换链**。
- **`Xilem` / `Masonry` + `Vello 0.5`**：技术方向极值得长期关注（Apache-2.0、Parley + HarfRust、Vello CPU 确定性截图测试、AccessKit），但截至 2026-12 **仍明确标为 alpha**，破坏性变更频繁，不适合作为主力生产产品底座；建议保持观察（等到 `v0.9` / `1.0` 前后再看）。
- **`Floem 0.2` / `Freya`**：分别偏小众（Lapce 生态）或绑定 Skia 抽象（不利于接自定义 `wgpu` HDR10 渲染管线），综合收益不如留守 `GPUI` 或切 `egui`/`iced`。

---

## 5. 三大架构方案对比与决策建议

| 维度 | **方案 1（强烈推荐）：留守 `GPUI 0.3.0` + `v0.3.0` 原生子 `HWND`/`wgpu 31` 视口** | **方案 2（备选）：迁至 `iced 0.14` + `wgpu`** | **方案 3（备选）：迁至 `egui/eframe 0.38` + `wgpu`** |
| :--- | :--- | :--- | :--- |
| **近期成本（切换到能发布同等功能）** | **0（直接推进 `v0.1.4` → `v0.2.0`）** | 高（重写 ~1.3 万行 `rv-ui` + 全量 Tier 3 复测） | 中~高（重写 ~1.3 万行 `rv-ui` + 全量 Tier 3 复测） |
| **真 HDR10 / 10-bit 终局能力** | **极强**（子 `HWND`/DirectComposition 直控 `wgpu 31` / DXGI 1.6，不受外壳限制） | 强（须适配/绕开 `iced_wgpu` 默认 SDR 表面） | 强（须处理 `eframe` 动态表面重建） |
| **UI 质感与复杂面板潜力** | **强**（现代 Flexbox + `gpui-component` 可选） | 中~强 | 偏弱（需重度定制主题） |
| **AI 协作与调试友好度** | 中（`rv-core` 已脱离 GPUI；但缺内建 UI 自动化树） | 中 | **强**（`egui_mcp` 可直接读 AccessKit 树） |
| **Linux 兼容性** | 已通过 CI/WSL2 `K1`；`K3` 待按需补测 | 较好（`winit` + Vulkan） | 好（`winit` + `wgpu`） |
| **最大风险** | 子 `HWND` 叠加悬浮透明浮层（EXIF/底栏/弹窗）时的 **Z-order 与输入穿透**（必须做 `v0.3.0` Spike！） | 迁移期间功能冻结、精修控件成本高 | 界面质感妥协、复杂保留态设置页代码易膨胀 |

### 推荐执行策略（低风险“不盲改、早排雷”）

1. **现在（`v0.1.4` → `v0.2.0`）不动框架**：直接沿用 `GPUI 0.3.0`，专注把 `v0.1.4` 收口和 `v0.2.0`（多格式/元数据/缩略图/分组）做扎实。
2. **持续强化 `rv-ui` 解耦纪律**：新增 `v0.2.0` 功能（胶片条、元数据、分组）时，所有业务规则/状态一律放在 `rv-core` / `rv-image`，渲染计算放在 `rv-render`，确保即使未来万一要换 UI 外壳，重写面也永远封顶在 `rv-ui`。
3. **在 `v0.3.0` 开工前做 1 次短小 Spike（`S-HDR`）**：专门验证 **「GPUI 窗口内嵌原生子 `HWND`（或 DirectComposition visual）挂载 `wgpu 31` `ExtendedSrgbLinear` / `Bt2100Pq` 表面 + 悬浮控制条/弹窗遮挡与输入路由」**。
4. **明确 3 条“框架止损触发器”**——只有命中任一条，才正式立项迁往 `iced 0.14` 或 `egui 0.38`：
   - ① `v0.3.0` `S-HDR` Spike 证实 GPUI 子 `HWND` / DirectComposition 方案在 **Windows 10/11 出现无法接受的闪烁、空洞、Z-order 穿透或 IME 失效**；
   - ② 上游 `zed-industries/gpui` 停滞或长期出现无法绕开的 Windows/Linux 严重崩溃（且无法用锁版本补丁缓解）；
   - ③ `v0.1.4`–`v0.2.0` 期间出现难以根治的 GPUI 自身框架级死锁/泄漏/多显示器 DPI 撕裂。

---

## 6. 局限性与未验证说明

- 本报告未在本机为 `egui 0.38`、`iced 0.14`、`Slint`、`Xilem 0.5`、`Floem`、`Freya`、`gtk4-rs` 建立可编译原型，也未实测它们在 i5-9300H / GTX 1650 上的冷启动、峰值内存与中文 IME 行为。
- 2026-12 外部框架版本号/信息（如 `egui 0.38.1`、`iced 0.14`、`anomalyco/rune` 2026-11、`Xilem/Masonry 0.5.0`、`Floem 0.2.0`）基于本次检索结果，若后续立项迁移，须先用 `cargo` / crates.io 锁定实测版本并跑通双目标 `cargo deny --locked check`。
- `anomalyco/rune` 的最小 feature 是否可零 `tokio` 编译、其 Windows DX12 是否已支持 `SetColorSpace1`/HDR10，以及具体安装体积与中文输入实机体验，均未在本机编译验证。
- `Cargo.lock` 中第 4945 行 `tokio` 出现的具体依赖来源（应为 dev 或未激活平台目标）本回合未跑 `cargo tree` 复查。
- `GPUI` + 子 `HWND`/DirectComposition 叠加悬浮透明浮层的细节尚待 `v0.3.0` Spike 实机验证（历史 [2026-12-16 评估](./2026-12-16-rust-gpui-engineering-assessment.md) 亦将其列为必验项）。

---

## 7. 参考资料（Bibliography）

1. 本地仓库实证：`Cargo.toml`、`crates/rv-ui/Cargo.toml`、`crates/rv-render/Cargo.toml`、`docs/project/acceptance-v0.1.3.md`、`docs/analysis/2026-12-16-rust-gpui-engineering-assessment.md`。
2. 本机 Cargo 缓存实证：`gpui_platform_windows-0.3.0/Cargo.toml`、`gpui_renderer_d3d11-0.3.0/src/directx_renderer.rs`、`gpui_renderer_wgpu-0.3.0/src/wgpu_renderer.rs`、`wgpu-31.0.1/src/documentation/color/hdr_surfaces.rs`。
3. `egui` / `eframe` 0.38.x（crates.io / GitHub / `egui_mcp`）：https://crates.io/crates/eframe · https://github.com/emilk/egui
4. `iced` 0.14.x（`iced_wgpu` / `shader` / `AccessKit`）：https://iced.rs/ · https://github.com/iced-rs/iced
5. `GPUI`（`zed-industries/gpui`）与 `gpui-component`：https://github.com/zed-industries/gpui · https://docs.rs/gpui-component
6. `Slint` 三许可模型与条款：https://slint.dev/ · https://github.com/slint-ui/slint
7. `Xilem` / `Masonry` 0.5.0（Linebender 2026-12 博客与仓库）：https://linebender.org/ · https://github.com/linebender/xilem
8. `Floem` 0.2.x（Lapce）：https://github.com/lapce/floem
9. `Tauri` / `Dioxus` / `Freya` 桌面方案对比资料：https://v2.tauri.app/ · https://dioxuslabs.com/ · https://github.com/marc2332/freya
10. `gtk4-rs` / `Relm4` Windows 分发与色彩管理现状：https://relm4.org/ · https://gtk-rs.org/
11. `wgpu` `SurfaceColorSpace` / DXGI `SetColorSpace1`：https://wgpu.rs/ · https://docs.rs/wgpu/latest/wgpu/enum.SurfaceColorSpace.html
12. `anomalyco/rune`（Anomaly 原生 GPU Rust UI 框架，MIT，2026-11 公开）：https://github.com/anomalyco/rune · 缓存层 issue 与架构说明见该仓库公开源码与 issue（如 `Rgba16Float` / `Cargo.toml` patches / headless `--snap`/`--tree`/`--script`）
