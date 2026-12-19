# RookieView v0.0.1 MVP 实施方案与路径规划（Accepted）

> **文档控制**
> - **文档编号**: PLAN-ROOKIEVIEW-V001-2026-12-16
> - **版本**: V1.0.0（Accepted）
> - **日期**: 2026-12-16
> - **状态**: **User Nod 已给（2026-12-16）· Accepted · 可进入 S0 技术预检**
> - **User Nod**: 2026-12-16 用户接受 D-01/D-02/D-03 推荐 → ADR-0001/0002/0003
> - **通道**: Heavy（goal-loop）
> - **上游**: [Rust + GPUI 工程性深度评估](../../analysis/2026-12-16-rust-gpui-engineering-assessment.md) §6/§9 · [文档核对报告](../../analysis/2026-12-16-bandiview-doc-crosscheck.md)
> - **长线目标**: [LONG-HORIZON-GOAL](../long-horizon-goal.md) · **性能目标**: [performance-targets](../performance-targets.md)
> - **决策记录**: [ADR-0001](../decisions/0001-version-numbering.md) · [ADR-0002](../decisions/0002-branch-management.md) · [ADR-0003](../decisions/0003-open-source-license.md)（D-01/D-02/D-03 均 Accepted）


---

## 🚀 活跃状态与检查点 (Active Checkpoint)

- **通道 / 阶段**: Heavy / Close（**`v0.0.1` 已于 2026-12-17 由用户确认封版并打 annotated tag `v0.0.1`** → 下一阶段进入 `v0.1.0` 预研与 `UI-1-Delta` + `UI-2` 采集）
- **当前任务 / 重试**: **`v0.0.1` 已封版（tag `v0.0.1`，`dual-round-review` `PASS`）**（详见 [acceptance-v0.0.1.md](../acceptance-v0.0.1.md) · [roadmap.md](../roadmap.md)）
- **最近验证**: 2026-12-17 `e550966`：`local-check.ps1` exit 0（`fmt` / `clippy` / 76 tests / `release build`）；`s3-acceptance.ps1` 4/4 PASS；便携解压包 50 图 5 格式 + 15 坏输入 + 旋转/全屏实窗 PASS；`dual-round-review`（Full + 2×Scoped Delta）`PASS`；`dist/RookieView-v0.0.1-win-x64.zip`（`935a212f...`）；高负载（CPU 68%）下 `s2-acceptance.ps1` T-03 实测 `1343.7ms`（`24MP PeakWS = 334.7 MiB`）
- **最新提交**: `v0.0.1` tag 封版点
- **在途异步任务**: 无（worktrees 已清理，main 干净）
- **阻断 / 备注**: 1) 2026-12-17 用户确认保持 `/MD` 动态链接（依赖 `VCRUNTIME140.dll`，已在 `README.md` 注明）；2) 后续 `v0.1.0` 纳入更新检测、安装功能及 Windows + Linux 跨平台支持（macOS 暂缓），UI 编码前须过 `UI-1-Delta` + `UI-2` 门禁。

---

## 0. 先看这一页

**目标（唯一）**：用最短时间做出 RookieView **v0.0.1** —— 一个能在 Windows 10/11 x64 上打开本地图片、能看、能翻的最小桌面看图器。**不是** BandiView 的完整替代，也**不是** 0.1.0 的“日常可用版”。

**时间盒**：T0（拍板日次日）起 **20 个工作日（4 周）**，**2 名工程师全职 + 0.5 名 reviewer**，预算 2.5–4 人月（含 50% 缓冲）。**超时不延期：没做完的移入 v0.0.2**。

**路线一图**：

    D0 拍板 → S0 技术预检（D1–3，3 天）── G0 ──→ S1 骨架（D4–5，2 天）→ S2 最小查看闭环（D6–10，5 天）
                                                      → S3 日常查看（D11–15，5 天）→ S4 打包验收（D16–20，5 天）→ tag v0.0.1

**G0 是唯一生死 gate（D3 结束）**：GPUI 窗口里能加载并显示一张 24MP JPEG，滚轮缩放不崩 → 继续。不通过 → 立刻停、按评估 §9 的 fallback（Win32 壳/自绘）上报，不在 GPUI 上继续烧。

**如果只能记三条**：① 只做“能看图”的 8 件小事（§1.1）；② 一切 HDR/ICC/压缩包/转换/CLIP/Shell 全不进 0.0.1（§1.2）；③ 20 天到点就发，没做完的归 0.0.2。

## 1. v0.0.1 的定义（Definition of Done）

### 1.1 必须做到（in scope，all must pass）

| # | 用户可见能力 | 验收 |
|:---:|:---|:---|
| 1 | 启动：双击 exe 或 `rookieview.exe <图片路径>` 直接打开；Ctrl+O 文件对话框（Windows 原生）；拖一个文件进窗口 | 三种入口都能出图；无参数时显示空白欢迎屏 |
| 2 | 读取：PNG、JPEG（.jpg/.jpeg）、BMP、WebP、GIF（首帧）五个格式 | 每格式 ≥3 样本可显示，颜色/方向正确（EXIF Orientation） |
| 3 | 同目录浏览：同一文件夹的图片列表；上一张/下一张（←/→）、首张/末张；列表项点击跳转；按文件名自然序 | n=12 的测试夹全走通；越界循环符合预期 |
| 4 | 视图：适合窗口、1:1 原尺寸；鼠标滚轮以指针为中心缩放（10%–400%）；鼠标拖动平移；窗口 resize 后保持适配策略 | 目视 + 测试：缩放中心不跳；窗口 resize 后画面不丢 |
| 5 | 基本变换：左/右旋转 90°、水平/垂直翻转；F11/双击切换全屏；Esc 退出全屏；窗口标题显示 `文件名 [i/n] 宽x高` | 逐项可操作；状态不串图 |
| 6 | 错误：损坏/不支持/权限失败给出可读提示，不崩溃；连续切图不卡死 | 15 个坏输入 fixture + 50 图语料 零 panic/崩溃 |
| 7 | 发布形态：Windows 10/11 x64 绿色 zip（含 exe），版本号严格 `0.0.1`，附 README、CHANGELOG、LICENSE、SHA256 | 干净 Win10/11 VM（含 VC++ 2015–2022 x64 运行库）双击可跑；*注：2026-12-17 用户裁决保持 `/MD` 动态链接，不强制“不装运行库”，已记入 README 与 backlog* |
| 8 | 性能基线（本机 2026-12-16 配置，[performance-targets](../performance-targets.md)）：热启动→窗口 ≤0.8s；24MP JPEG 首帧 ≤1.0s（中位）；24MP 峰值 WorkingSet ≤512MB；2560×1440 缩放/平移 60fps（p95≤16.7ms）；首次冷启动 ≤3s | 同机 release 3 次取中位；逐项记 acceptance 表 #8 |

> 说明：性能阈值是**拟议的 0.0.1 验收线**（不是 BandiView 官方数字）。测试机 = 用户本机 HP OMEN 15-dc1xxx：i5-9300H 4 核 8 线程 / 16GB / GTX1650 4GB + UHD630 / 2560×1440 60Hz / Windows 11 Pro 26300。详见 [performance-targets](../performance-targets.md)。

### 1.2 明确不做（Non-Goals，本版一条都不加）

- HDR（HDR10 输出/色调映射/所有 HDR 格式）、ICC 色彩管理；
- HEIC/HEIF、AVIF、JXL、EXR、PSD/PSB、RAW/DNG、SVG、TIFF、ICO、PNM、TGA、QOI 等（0.0.1 只做 §1.1 的 5 个格式）；
- 压缩包/漫画/Webtoon/动画播放/幻灯片/多页；
- 转换器/`bv.exe` 类 CLI；
- Windows Shell 缩略图、右键菜单、文件关联、桌面壁纸、打印、剪贴板、OLE 拖放、安装器；
- 书本/书签/最近/多窗口/置顶/迷你标题/隐藏栏、37 语种、12 页设置、250 条命令；
- 图像编辑、标注、滤镜、通道、批量处理、视频/音频。

**任何新想法先写进 `docs/project/backlog-v0.0.1.md` 等 v0.0.2；不写進本版计划。**

### 1.3 0.0.1 最小架构（必须是最终架构的种子，不是一次性 demo）

- 工作区：`crates/rv-app`（GPUI 应用）、`crates/rv-core`（文档模型/状态）、`crates/rv-image`（解码 facade）、`crates/rv-ui`（控件/视口 facade）；不提前建 §4 完整 10 个 crate。
- **`rv-viewport` 0.0.1 = 快速版**：先用 GPUI 的 `img()/RenderImage`（`ImageDecoder` trait 可自接我们的 decoder）做整图显示和变换（**名为 `RvViewportLite`，隔离在 `rv-ui::viewport` 后面**）；0.1.0 换评估里的 `rv-viewport`（wgpu/D3D12）。这是有意的、写明的临时捷径——只为了 0.0.1。
- **不使用 GPUI 默认 `image` 解码器做业务解码**：只把 `image` 0.25 的 codec 包在 `rv-image::decode()` 后面，统一输出 `Rgba8 { width,height,pixels }`（0.0.1 先不用 16bit/HDR）。
- 0.0.1 的唯一数据接口（给后续留门）：
  - `pub fn decode_path(path: &Path) -> Result<DecodedImage, ImageError>`；`DecodedImage { width: u32, height: u32, rgba8: Vec<u8>, format: FormatKind }`
  - `pub struct ImageDocument { path: PathBuf, index: usize, total: usize, width: u32, height: u32, format: FormatKind }`
  - `pub trait Viewport { fn set_image(&mut self, img: &DecodedImage); fn set_view(&mut self, view: ViewTransform); }`
- 目录扫描：`std::fs::read_dir` 只读一层，过滤扩展名大小写不敏感，自然排序（numbers as numeric）可留普通字典序，列 no hidden。

## 2. 路径规划（T0 起 20 个工作日，按依赖排序）

### 2.1 阶段表与 Gate

| 阶段 | 日 | 目标 | 交付 / 出口 |
|:---:|:---:|:---|:---|
| **D0** | 拍板日 | 确认本计划 + 3 项决策 | 3 项决策的 Accepted ADR；本文件 `User Nod = 日期+SHA` |
| **S0 技术预检** | D1–3（3d） | 只验唯一未知：GPUI 窗口 + 图片显示 | **G0**：同一 GPUI 窗口加载并显示 24MP JPEG、滚轮缩放、无崩溃；留 screenshot + timing。失败→停，按评估 §9 fallback |
| **S1 骨架** | D4–5（2d） | workspace、crate 边界、CI、CLI | `cargo fmt --check && cargo clippy -D warnings && cargo test` 全绿；`rookieview --version` 打 `0.0.1` |
| **S2 最小查看闭环** | D6–10（5d） | 打开→解码→显示→缩放 | 一条端到端：`rookieview <jpeg>` 显示＋缩放＋窗口适配；五格式单测 |
| **S3 日常查看** | D11–15（5d） | 目录导航 + 变换 + 错误体验 | §1.1 #3–#6 全部勾完；50 图语料 + 15 坏输入 |
| **S4 打包验收** | D16–20（5d） | 打包、QA、清理、发布 | §1.1 #7–#8；干净 VM 复验；**tag `v0.0.1`** |

**依赖 DAG（硬）：** `D0 → S0 → S1 → S2 → S3 → S4 → tag v0.0.1`。`S3` 的文档/翻译类工作无前置不要做（本版没有）。**S0 没过绝不许进 S1。** S1 以后每一项新功能都必须挂 §1.1 # 缺一不批。

### 2.2 任务清单（可直接派给执行者）

| ID | 日 | 任务 | 产出（文件） | 验收命令 |
|:---|:---|:---|:---|:---|
| E-00 | D1–3 | S0 预检：`cargo init` 工作区 → GPUI window 1200×800 → 载入 24MP JPEG → 显示/缩放 smoke | `spike-report.md`（G0 测量+截图）；`crates/rv-app` 最小 main | `cargo run --release -p rv-app -- sample24.jpg` 目视 + `spike-report.md` |
| E-01 | D4–5 | 建 workspace：`Cargo.toml [workspace.package] version="0.0.1"`、`rust-toolchain.toml`、`.gitignore`、`README`、CI（fmt/clippy/test/build） | 4 个 crate 骨架；`.github/workflows/ci.yml` | `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`；`--version` 回 `0.0.1` |
| E-02 | D6–8 | `rv-image::decode_path` 五格式：PNG/JPEG/BMP/WebP/GIF(首帧)；EXIF Orientation；大小限制/错误类型 | `crates/rv-image/src/lib.rs`, tests | `cargo test -p rv-image`：每格式≥3 正例 + 3 坏例 |
| E-03 | D6–10 | `rv-ui::viewport`（0.0.1 = RvViewportLite，GPUI img）＋ 状态：fit/1:1、wheel 缩放 10–400%、drag 平移、resize 保持 | `crates/rv-ui/src/viewport.rs`, `rv-core/src/document.rs` | 手工验收表 §1.1 #4 + 单测 `ViewTransform` 数学 |
| E-04 | D11–13 | 同目录列表自然排序、点击跳转、←→/首末、标题 `文件名 [i/n] 宽x高` | `rv-core/src/navigation.rs`, UI | `cargo test -p rv-core`；12 图夹走通 |
| E-05 | D13–15 | 旋转90/翻转、F11/双击全屏、Esc、拖放、Ctrl+O 原生对话框 | `rv-app/src/actions.rs` | §1.1 #5 全勾；快捷键冲突无 |
| E-06 | D15 | 错误提示 + 坏输入保护：损坏/超大/不支持 → toast；不 panic；切图取消 | `rv-core/src/error.rs` | 15 坏 fixture：全可读提示、无 crash |
| E-07 | D16–18 | 发布打包：绿色 zip（`RookieView-v0.0.1-win-x64.zip`）、README、CHANGELOG（0.0.1）、LICENSE（按 D-03）、SHA256 | `dist/…zip`、`CHANGELOG.md` | 解压→干净 VM 双击跑；sha256sum 对 |
| E-08 | D18–20 | QA：50 图 5 格式语料、15 坏输入、24MP/启动/内存计时、干净 VM、bugfix freeze | `docs/project/acceptance-v0.0.1.md` | 所有 §1.1 项 pass；`cargo test` 全绿；回归无 |
| V-1 | D20 | 验收签字 → tag `v0.0.1`（annotated）→ CHANGELOG 固定 | `git tag -a v0.0.1 -m ...` | tag 指向主分支；`cargo metadata` version == tag 去掉 v |

**工时总计**：20 工作日 × 2 名 = 2 人月（1 人月按 20 工作日计）；0.5 名 reviewer 约 0.1 人月；含 50% 缓冲 2.5–4 人月。**不做提前优化**。

### 2.3 已决定的裁剪（与评估 §9 的差异，写在这里避免忘）

- 评估 §9 的 7 个 P0 gate 是完整版计划；**0.0.1 只做其中 S-01 的一部分（窗口/DPI/基础输入，不做完整 IME/可访问性）与 S-02 的缩水版（不做子 HWND，仅 GPUI img）**。S-03 大图 tile、S-04 HDR、S-05 FFI 构建、S-06 ICC、S-07 Shell 全部不是 0.0.1 门禁。
- 被裁掉的 gate 变成 0.1.0 的前置；0.0.1 接受风险：24MP 之外大图不保证、不测 HDR/ICC/Hello后面。
- 0.0.1 不追求 100% 像素级同原版；图像缩放质量先“可用”，0.1.0 再做高质量重采样。

## 3. 版本演进路线（0.0.1 之后的路径，只做路标不作承诺）

| 版本 | 主题 | 对应评估阶段 | 出口标准（一句话） |
|:---:|:---|:---:|:---|
| **v0.0.1** | 能看图的 MVP | P0 的缩水 + P1 的 1/3 | 本文件 §1.1 |
| v0.0.2 | 0.0.1 修补（不新增功能） | — | 0.0.1 的已知 bug 全关；无新面 |
| v0.1.0 | “日常可用” | P1 余 + P2 | 全部 §4.1/4.2 基础查看项、动画/幻灯片/书签/多窗口；常用格式 10 个 |
| v0.2.0 | 多格式层 | P3 | AVIF/JXL/EXR/HEIC/RAW/PSD 等；每格式语料 |
| v0.3.0 | 色彩与 HDR | P4 | lcms2 三模式 + 多显示器 ICC；HDR10 链路（有仪器才 PASS） |
| v0.4.0 | 压缩包与漫画 | P5 | ZIP/7Z/RAR 首版 + Webtoon |
| v0.5.0 | 转换器 + CLI | P6 | batch / `bv.exe` 等价 `rv.exe conv` |
| v0.6.0 | Windows 系统集成 | P7 | 缩略图/右键/文件关联/打印/拖放/安装器 |
| v0.9.0 | RC | P8 前 | 37 语、设置、全命令；冻结 |
| v1.0.0 | 全功能等价 | P8 | 需求全量表 100% 有状态；release |

**版本号规则**：见待拍板 D-01（推荐 SemVer 2.0.0）；上表是**主题按版本粗排**，不是承诺日期。每版仅在达到出口条件时打 tag；不到不打。

## 4. 测试策略（0.0.1 必须的，别照抄全部）

- L0：`cargo fmt --check`；`cargo clippy --all-targets -- -D warnings`；`cargo check`。
- L1：`cargo test`（decode/format 表、ViewTransform 数学、自然排序）。
- L2：`cargo build --release` + 打包 zip 干净机 smoke；50 图语料。
- 手工验收表：§1.1 每项 是/否 + 证据截图（存 `docs/project/acceptance-v0.0.1.md`）。
- 反例必测：损坏文件、0 字节、非图片, 超大尺寸 (>20000px) 的 fail gracefully。

## 5. 止损・决策规则

- **G0 不过（D3）**：停止，不进入开发；选评估 §9 fallback（Win32 原生窗口）或回到评估阶段。
- **到 D10 还看不到一张图**：缩小 S2（少 1-2个格式）不延期；砍包装面。
- **范围变更**：一律记 `backlog-v0.0.1.md`，不插进本版；只有用户明确同意才能改。
- **超时**：D20 到点就发当前能过验收的 `v0.0.1`；未过项→v0.0.2，不拖延。
- **不写/不做的**：不提前抽公共 crate、不写插件系统、不设多进程、不做更新器。

## 6. 决策状态（2026-12-16 全部落定）

- **D-01 版本号** → ✅ **Accepted** → [ADR-0001](../decisions/0001-version-numbering.md)：SemVer 2.0.0，`v0.0.1` tag。
- **D-02 分支管理** → ✅ **Accepted** → [ADR-0002](../decisions/0002-branch-management.md)：trunk-based / GitHub Flow。
- **D-03 开源许可证** → ✅ **Accepted**（用户 2026-12-16 确认「Apache 2.0 and NOTICE」）→ [ADR-0003](../decisions/0003-open-source-license.md)：Apache-2.0 only + NOTICE + ATTRIBUTION.md。
- **本计划已获 User Nod（2026-12-16）** → 下一步 S0 技术预检 E-00（D1–3，G0 门）；**S0 没过不得进 S1**。

## 7. 事实与引用（不重复所有）

- 评估 §6 给出分阶段 P0–P8；本计划只取 P0 最小子集 + P1 的 1/3 作为 0.0.1，其余原封放上表 §3。
- 评估 §9 的 S-01..S-07 gate 原文还在：**完整版的 gate 不应在 0.0.1 全部消耗**，理由见 §2.3。
- 功能基线： [feature-matrix 参考副本](../../reference/bandiview/feature-matrix.md)（任务范围分母）；[文档核对报告](../../analysis/2026-12-16-bandiview-doc-crosscheck.md)。
- 参考实现： [开源竞品索引](../../reference/open-source/README.md) / [HDR 专题](../../reference/open-source/hdr-display-notes.md) 不属 0.0.1 的实现，只备查阅。
