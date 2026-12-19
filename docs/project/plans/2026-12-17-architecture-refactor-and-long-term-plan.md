# RookieView 骨架重构与长期演进实施计划（供轻量执行型智能体逐项交付）

> **文档控制**
> - **文档编号**: PLAN-ROOKIEVIEW-ARCH-LONGTERM-2026-12-17
> - **状态**: Accepted 基线执行计划（仅设计与规划，待用户授权后按 Task 派发给执行型智能体）
> - **配套文档**: [架构设计文档](../architecture.md) · [ADR-0004](../decisions/0004-architecture-and-testing-guardrails.md) · [工程与防踩坑手册](../engineering-playbook.md) · **[UI 采集门禁规范](../ui-survey-gate.md)** · **[多智能体蜂群与 Worktree 协同手册](../agent-team-playbook.md)** · [v0.0.1 MVP 原计划](./2026-12-16-rookieview-v0.0.1-mvp-plan.md)
> - **协作模式**: Lead（协调者）严格按 [agent-team-playbook.md](../agent-team-playbook.md) 做前置门禁检查、worktree 隔离拆包、Zero-Trust 验收与整合；轻量执行型智能体在独立 worktree 分支按单 Task 契约完成 TDD 编码。

> **⛔ 强制前置门禁声明（所有协调/执行智能体开工必查）**：
> 1. **UI/交互采集门禁**：进入 **Phase S3-Finish（Task E5-1）**、**v0.1.0**、**v0.5.0**、**v0.9.0** 前，必须先核对 [ui-survey-gate.md](../ui-survey-gate.md) 对应批次（`UI-1`～`UI-4`）是否为 `READY`。若仍为 `PENDING`，**立即停止 UI 编码并按其中 §5.1 模板显式提醒用户先完成本机 Computer-Use UI 采集**！Phase R（R1–R6 纯骨架重构）不受阻塞，可并行推进。
> 2. **多智能体并行隔离**：拉起 ≥2 个写者智能体前，必须严格完成 [agent-team-playbook.md §5](../agent-team-playbook.md#5-协调者启动蜂群前-8-项-pre-flight-checklist缺一不可开工) 的 8 项 Pre-Flight Checklist（1 人 1 个独立 `git worktree` + 写入面交集为空）。

**Goal:** 先用 6 个原子重构任务把 RookieView 扶正为高可维护、高可测的 4-Crate 深模块骨架（方案 A），再在此骨架上收口 v0.0.1 MVP（S3 余项 E-05 + S4 打包），并提供从 v0.0.2 到 v1.0.0 的分阶段工程路线图与演进门禁。

**Architecture:** `rv-core`（零第三方依赖）承载领域模型、纯内存导航、视口数学、纯几何变换、`Command`/`Effect`/`LoadState`/`ViewerSession` 状态机与 `ImageDecoder` 端口；`rv-image` 实现单一解码入口与像素变换；`rv-ui` 作为唯一依赖 `gpui` 的库隔离 GPUI 0.3.0 变动并承载 `RvViewportLite` 与后台解码接线；`rv-app` 瘦身为极薄组合根。

**Tech Stack:** Rust 1.100.1 (edition 2024, `stable-x86_64-pc-windows-msvc`), `gpui = "=0.3.0"`, `gpui_platform = "=0.3.0"`, `image = "=0.25.10"`.

**Spec:** [architecture.md](../architecture.md) + [engineering-playbook.md](../engineering-playbook.md)（执行者在动工前**必须先读** `engineering-playbook.md` 与当前 Task 指定的只读文件，不读无关大文件）。

---

## Global Constraints（所有 Task 隐式继承，违反即退回）

1. **Cargo 调用必须先激活 MSVC**：`cmd.exe /d /c call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && %USERPROFILE%\.cargo\bin\cargo.exe <args>`。
2. **依赖锁**：严禁修改 `gpui = "=0.3.0"`、`gpui_platform = "=0.3.0"`、`image = "=0.25.10"`；严禁在 `rv-core` 引入任何第三方 crate；严禁引入 `tokio` 或在库 crate 中使用 `anyhow`。
3. **生产零裸 `unwrap`/`expect`**：生产代码一律使用 `?` / `let ... else` / `ImageError`；`clippy.toml` 仅放行测试代码。
4. **局部豁免用 `#[expect]`**：禁止新增 `#[allow(clippy::...)]`，确有必要使用 `#[expect(clippy::..., reason = "...")]`。
5. **写入面严格受控**：只编辑当前 Task `Files` 列出的文件；禁止修改 `docs/`（除显式文档任务）、禁止执行破坏性 Git 命令、禁止 `git push`。
6. **门禁全绿才可提交**：每个 Task 结束前必须跑通 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace`。

---

## Review Focus（高危隐性故障模式 —— 已逐条钉入对应 Task 的测试）

1. **快速连切图片导致异步解码乱序覆盖（串图）**：用户 100ms 内连按 5 次 `→`，第 2 张 24MP 图比第 5 张小图晚返回 150ms；系统必须丢弃过期 `LoadId` 结果，绝不把第 2 张图覆盖显示到第 5 张的位置。→ 钉入 **Task R4** 测试 `on_decoded_ignores_stale_load_id_after_rapid_navigation`。
2. **从坏图/空目录恢复后状态残留**：上一张图在 1:1 放大 + 顺时针旋转 90° 状态，切到损坏图失败后再切到下一张正常图；旋转状态必须重置为恒等、视口必须按新图重新 `Fit`、不得残留上一张图尺寸或旧错误。→ 钉入 **Task R4** 测试 `navigation_resets_transform_viewport_and_clears_error_on_recovery`。
3. **非正方形图片旋转 90°/270° 后视口适配错乱**：600×400 图旋转 90° 变为 400×600 后，`ViewportState` 必须按 `size_after` 更新为 `(400, 600)`，否则 `Fit` 比例和拖拽边界夹紧全部算错。→ 钉入 **Task R4** 测试 `rotate_quarter_turn_updates_viewport_image_dimensions`。
4. **RGBA 与 BGRA 通道反色（红蓝互换）**：`rv-image` 输出标准 `RGBA8`，GPUI D3D11 `RenderImage` 要求 `BGRA8`；适配层必须执行 `pixel.swap(0, 2)`，否则红色变蓝色。→ 钉入 **Task R5** 测试 `rgba8_to_bgra8_swaps_red_and_blue_channels_preserving_alpha`。
5. **24MP 首帧性能退化（T-03 超 1000ms）或重复像素转换卡顿**：接通 `rv-image` + BGRA 转换后，缩放/平移重绘不得重复转换像素；必须实测 `s2-acceptance.ps1` 验证 24MP 首帧中位 ≤ 1000ms 且 S3 QA 4/4 PASS。→ 钉入 **Task R5** 实测门禁。

---

# Part A：可执行任务包（Phase R 骨架重构 → Phase S3 收口 → Phase S4 发布）

## Phase R：方案 A 骨架重构（Tasks R1–R6，按顺序串联执行）

```mermaid
flowchart LR
    R1["R1: Workspace Lints\n& 清理死代码"] --> R2["R2: rv-core\n领域归位与端口"]
    R2 --> R3["R3: rv-image\n像素变换与 Decoder 实现"]
    R2 --> R4["R4: rv-core\nCommand & ViewerSession"]
    R3 --> R5["R5: rv-ui 隔离 GPUI\n& rv-app 接通真实解码"]
    R4 --> R5
    R5 --> R6["R6: L2 集成闭环\n& QA 脚本收敛"]
```

> **并行提示**：R2 合并后，**R3**（仅写 `crates/rv-image/**`）与 **R4**（仅写 `crates/rv-core/**`）写入面完全互斥，可派两个轻量智能体在不同 worktree 并行！

---

### Task R1：启用 Workspace Lints、`clippy.toml` 与清理既有死代码

**Read-Only Context Limit（仅需读这 4 个文件）**：
- `docs/project/engineering-playbook.md`
- `Cargo.toml`
- `crates/rv-ui/src/lib.rs`
- `crates/rv-app/src/main.rs`（仅 L315–L335）

**Files:**
- Create: `clippy.toml`
- Modify: `Cargo.toml`
- Modify: `crates/rv-core/Cargo.toml`, `crates/rv-image/Cargo.toml`, `crates/rv-ui/Cargo.toml`, `crates/rv-app/Cargo.toml`
- Modify: `crates/rv-core/src/lib.rs`, `crates/rv-core/src/navigation.rs`
- Modify: `crates/rv-ui/src/lib.rs`
- Modify: `crates/rv-app/src/main.rs`

**Interfaces:**
- Consumes: 无
- Produces:
  - 全工作区统一 `[workspace.lints]`（`redundant_clone`、`large_enum_variant`、`needless_collect`、`clone_on_copy`、`unwrap_used`、`expect_used`），配合根 `clippy.toml`（`allow-unwrap-in-tests = true`、`allow-expect-in-tests = true`）。
  - 删除未使用死符号：`rv_core::ImageDocument`、`rv_ui::ViewTransform`、`rv_ui::is_supported`。

**Steps:**
- [x] **Step 1: 新增 `clippy.toml` 并配置根 `Cargo.toml` `[workspace.lints]`**
  - `clippy.toml` 内容固定为：
    ```toml
    allow-unwrap-in-tests = true
    allow-expect-in-tests = true
    ```
  - 根 `Cargo.toml` 追加：
    ```toml
    [workspace.lints.rust]
    future_incompatible = { level = "warn", priority = -1 }

    [workspace.lints.clippy]
    all = { level = "warn", priority = -1 }
    redundant_clone = "warn"
    large_enum_variant = "warn"
    needless_collect = "warn"
    clone_on_copy = "warn"
    unwrap_used = "warn"
    expect_used = "warn"
    ```
  - 4 个子 crate 的 `Cargo.toml` 末尾各自追加：
    ```toml
    [lints]
    workspace = true
    ```
- [x] **Step 2: 清理生产 `.expect()`、死代码并将 `#[allow]` 改为 `#[expect]`**
  - `crates/rv-app/src/main.rs:324`：将 `self.image.clone().expect("checked above").into()` 改为 `let Some(source) = ... else { return self.root_div(cx).into_any_element(); }`（零 `.expect`）。
  - `crates/rv-core/src/navigation.rs:217`：`#[allow(clippy::should_implement_trait)]` 改为 `#[expect(clippy::should_implement_trait, reason = "wrapping navigation returns a borrowed &Path and does not match Iterator::next semantics")]`。
  - 删除 `crates/rv-core/src/lib.rs` 中未使用的 `ImageDocument`；删除 `crates/rv-ui/src/lib.rs` 中未使用的 `ViewTransform` 与 `is_supported`。
- [x] **Step 3: 运行全套门禁验证**
  - Run: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --all-features --locked -- -D warnings && cargo test --workspace`（经 `vcvars64.bat` 封装）
  - Expected: 全部 exit 0，`42 passed; 0 failed`。
- [x] **Step 4: 提交**
  - `git commit -m "chore(arch): enable workspace lints and remove unused skeleton symbols"`

---

### Task R2：`rv-core` 领域模型归位与 `ImageDecoder` 端口建立

**Read-Only Context Limit（仅需读这 5 个文件）**：
- `docs/project/engineering-playbook.md`
- `crates/rv-core/src/lib.rs`
- `crates/rv-core/src/navigation.rs`
- `crates/rv-ui/src/viewport.rs`
- `crates/rv-ui/src/transform.rs`

**Files:**
- Create: `crates/rv-core/src/viewport.rs`
- Create: `crates/rv-core/src/transform.rs`
- Create: `crates/rv-core/src/ports.rs`
- Modify: `crates/rv-core/src/lib.rs`
- Modify: `crates/rv-core/src/navigation.rs`
- Modify: `crates/rv-image/src/lib.rs`（仅改 `DecodedImage` 导入自 `rv_core::DecodedImage` 并 `pub use rv_core::DecodedImage` 保持兼容）
- Modify: `crates/rv-ui/src/lib.rs`（暂时 `pub use rv_core::{ImageTransform, MAX_ZOOM, MIN_ZOOM, ViewMode, ViewportState, WHEEL_ZOOM_STEP};` 保持现有 `rv-app` 可编译）
- Delete: `crates/rv-ui/src/viewport.rs`（待迁入 `rv-core` 后删除；`crates/rv-ui/src/transform.rs` 暂留 `transform_rgba8` 函数或待 R3 迁入 `rv-image` 后删除）

**Interfaces:**
- Consumes: Task R1 的 workspace lints 与干净 `rv-core`
- Produces（`rv_core` 公开导出精确签名）:
  - `pub struct LoadId(u64);`（`#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]`，提供 `pub const fn new(raw: u64) -> Self`、`pub const fn next(self) -> Self`、`pub const fn get(self) -> u64`）
  - `pub struct DecodedImage { pub width: u32, pub height: u32, pub rgba8: Vec<u8>, pub format: FormatKind }`
  - `ImageError` 新增变体 `Cancelled`（`Display` 输出 `"decode cancelled"`）
  - `DocumentList::from_paths(files: Vec<PathBuf>, current: Option<usize>) -> Self`（若 `files.is_empty()` 则 `current = None`；否则夹紧/越界回落 `Some(0)`）
  - `DocumentList::file_name(&self) -> Option<&str>`（或 `Option<Cow<'_, str>>`）与 `DocumentList::position(&self) -> Option<(usize, usize)>`（返回 1-based `(index + 1, total)`）；**移除 `DocumentList::title()`**（先在 `rv-app/src/main.rs:67` 改用 `file_name` + `position` 拼接，确保本 Task 编译全绿！）
  - `rv_core::viewport::{ViewportState, ViewMode, MIN_ZOOM, MAX_ZOOM, WHEEL_ZOOM_STEP}`：新增 `pub fn reset_for_new_image(&mut self, image_w: u32, image_h: u32)`（重回 `ViewMode::Fit` 并适配）；删除多余的 `RvViewportLite` 别名、`clamp_zoom`、`zoom_after_wheel`
  - `rv_core::transform::ImageTransform`（仅纯状态：`new/rotation/is_flip_horizontal/is_flip_vertical/rotate_cw/rotate_ccw/flip_horizontal/flip_vertical/reset/is_identity/size_after`，**不含 `transform_rgba8`**）
  - `rv_core::ports::ImageDecoder`:
    ```rust
    pub trait ImageDecoder: Send + Sync {
        fn decode_path(&self, path: &Path) -> Result<DecodedImage, ImageError>;
        fn decode_bytes(
            &self,
            bytes: &[u8],
            declared: Option<FormatKind>,
        ) -> Result<DecodedImage, ImageError>;
    }
    ```

**Steps:**
- [x] **Step 1: 为 `DocumentList::from_paths`、`position`、`ViewportState::reset_for_new_image`、`LoadId` 写失败测试**
  - 在 `crates/rv-core/tests/navigation_pure.rs`（外部集成测试，零磁盘 I/O）写 `from_paths` 导航回绕/越界/`position()` 测试。
  - 在 `crates/rv-core/src/viewport.rs` 写 `reset_for_new_image_returns_to_fit_from_free_mode`。
- [x] **Step 2: 跑 `cargo test -p rv-core` 确认红灯（符号未定义）**
- [x] **Step 3: 迁移 `viewport.rs`、纯 `transform.rs`、新增 `ports.rs` 与 `DecodedImage` / `LoadId` / `DocumentList::from_paths`**
  - 同步更新 `crates/rv-image/src/lib.rs` 引用 `rv_core::DecodedImage`；
  - 同步更新 `crates/rv-app/src/main.rs` 的 `update_title` 改用 `list.file_name()` + `list.position()`，不再调用 `list.title()`；
  - `crates/rv-core/src/navigation.rs` 中保留 `collect_images` / `from_file` / `from_dir` 磁盘测试，把纯导航单测迁到零 I/O 的 `from_paths`。
- [x] **Step 4: 跑全套门禁（fmt / clippy / test）确认全绿且 `rv-core` 保持零外部依赖**
- [x] **Step 5: 提交**
  - `git commit -m "refactor(core): consolidate domain models, viewport, transform state, and decoder port"`

---

### Task R3：`rv-image` 承接像素变换并实现 `rv_core::ImageDecoder`（可与 R4 并行）

**Read-Only Context Limit（仅需读这 4 个文件）**：
- `docs/project/engineering-playbook.md`
- `crates/rv-core/src/ports.rs` & `crates/rv-core/src/transform.rs`
- `crates/rv-image/src/lib.rs`
- `crates/rv-ui/src/transform.rs`

**Files:**
- Create: `crates/rv-image/src/transform.rs`
- Modify: `crates/rv-image/src/lib.rs`
- Delete: `crates/rv-ui/src/transform.rs`（同步更新 `crates/rv-ui/src/lib.rs` 移除 `pub mod transform;`）
- Test: `crates/rv-image/tests/transform.rs`

**Interfaces:**
- Consumes: `rv_core::{DecodedImage, FormatKind, ImageDecoder, ImageError, ImageTransform}`
- Produces（`rv_image` 公开导出精确签名）:
  - `pub struct DefaultDecoder;`（`#[derive(Debug, Default, Clone, Copy)]`，实现 `rv_core::ImageDecoder`）
  - `pub fn transform_rgba8(transform: ImageTransform, width: u32, height: u32, rgba: &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>`（注意错误类型从 `String` 升级为强类型 `ImageError::Decode` / `ImageError::TooLarge`！）
  - `pub fn transform_decoded(image: &DecodedImage, transform: ImageTransform) -> Result<DecodedImage, ImageError>`（当 `transform.is_identity()` 时只克隆或由调用方直接跳过）

**Steps:**
- [x] **Step 1: 在 `crates/rv-image/tests/transform.rs` 编写外部集成测试（D4 8 状态像素映射、非正方形 90°/270°、非法长度返回 `ImageError::Decode`、溢出返回 `ImageError::TooLarge`、及 `DefaultDecoder` 通过 `&dyn ImageDecoder` 对象安全调用测试）**
- [x] **Step 2: 跑 `cargo test -p rv-image --test transform` 确认红灯**
- [x] **Step 3: 实现 `crates/rv-image/src/transform.rs` 与 `DefaultDecoder`，删除 `crates/rv-ui/src/transform.rs`**
- [x] **Step 4: 跑全套门禁确认全绿（含既有 `formats`/`orientation`/`bad_inputs` 全部通过）**
- [x] **Step 5: 提交**
  - `git commit -m "refactor(image): implement ImageDecoder port and move RGBA8 transform into rv-image"`

---

### Task R4：`rv-core` 深模块 `Command` + `Effect` + `LoadState` + `ViewerSession`（纯 TDD，可与 R3 并行）

**Read-Only Context Limit（仅需读这 5 个文件）**：
- `docs/project/engineering-playbook.md`
- `docs/project/architecture.md`（仅 §3.2）
- `crates/rv-core/src/lib.rs`
- `crates/rv-core/src/navigation.rs`
- `crates/rv-core/src/viewport.rs` & `transform.rs`

**Files:**
- Create: `crates/rv-core/src/command.rs`
- Create: `crates/rv-core/src/session.rs`
- Modify: `crates/rv-core/src/lib.rs`
- Test: `crates/rv-core/tests/session.rs`（外部集成测试，只通过 `pub` 接口驱动）

**Interfaces:**
- Consumes: `rv_core::{DecodedImage, DocumentList, ImageError, ImageTransform, LoadId, ViewMode, ViewportState}`
- Produces（`rv_core` 公开导出精确签名）:
  - `pub enum Command`:
    - `OpenPath(PathBuf)` / `RequestOpenFileDialog`
    - `NavNext` / `NavPrev` / `NavFirst` / `NavLast` / `NavStep(isize)` / `NavJump(usize)`
    - `ViewFit` / `ViewActualSize` / `ViewZoomAt { notches: f32, cursor_x: f32, cursor_y: f32 }` / `ViewPanBy { dx: f32, dy: f32 }` / `ViewResize { width: f32, height: f32 }`
    - `RotateCw` / `RotateCcw` / `FlipHorizontal` / `FlipVertical` / `ResetTransform`
    - `ToggleFullscreen` / `ExitFullscreen`
  - `pub enum Effect`:
    - `Decode { id: LoadId, path: PathBuf }`
    - `OpenFileDialog`
    - `ToggleFullscreen`
    - `ExitFullscreen`
  - `pub enum LoadState`:
    - `Empty`
    - `Loading(LoadId)`
    - `Ready { id: LoadId, image: Arc<DecodedImage> }`
    - `Failed { id: LoadId, error: String }`（或保留 `Arc<ImageError>` / `ImageError`；若保留 `ImageError` 注意保持枚举体均衡不触发 `large_enum_variant`）
  - `pub struct ViewSnapshot<'a>`:
    - `pub state: &'a LoadState`
    - `pub startup_error: Option<&'a str>`
    - `pub file_name: Option<Cow<'a, str>>`
    - `pub position: Option<(usize, usize)>`（1-based）
    - `pub display_dimensions: Option<(u32, u32)>`（已应用 `transform.size_after` 后的显示宽高！）
    - `pub transform: ImageTransform`
    - `pub viewport: ViewportState`
    - `pub has_list: bool`
  - `pub struct ViewerSession`:
    - `pub fn empty() -> Self`
    - `pub fn from_document_list(list: DocumentList) -> (Self, Vec<Effect>)`
    - `pub fn from_startup_error(error: ImageError) -> Self`
    - `pub fn with_open_list(&mut self, list: DocumentList) -> Vec<Effect>`（供 `OpenPath` 扫描完成后注入纯内存列表，避免 `ViewerSession` 强绑磁盘）
    - `pub fn dispatch(&mut self, cmd: Command) -> Vec<Effect>`
    - `pub fn on_decoded(&mut self, id: LoadId, result: Result<Arc<DecodedImage>, ImageError>) -> bool`
    - `pub fn snapshot(&self) -> ViewSnapshot<'_>`

**Steps:**
- [x] **Step 1: 在 `crates/rv-core/tests/session.rs` 编写全部核心行为不变量失败测试**
  - `from_document_list_emits_initial_decode_effect_and_enters_loading`
  - `on_decoded_ignores_stale_load_id_after_rapid_navigation`（Review Focus #1）
  - `navigation_resets_transform_viewport_and_clears_error_on_recovery`（Review Focus #2）
  - `rotate_quarter_turn_updates_viewport_image_dimensions`（Review Focus #3）
  - `flip_and_rotate_emit_no_decode_effect_and_update_snapshot_transform`
  - `view_zoom_pan_fit_actual_resize_update_viewport_through_commands`
  - `fullscreen_and_open_dialog_commands_emit_corresponding_effects`
  - `empty_session_navigation_is_noop`
  - `cancelled_decode_result_is_ignored_without_entering_failed_state`
- [x] **Step 2: 跑 `cargo test -p rv-core --test session` 确认红灯**
- [x] **Step 3: 实现 `command.rs` 与 `session.rs`（最小、扁平、Early Return、零 `unwrap`）**
- [x] **Step 4: 跑全套门禁确认全绿（耗时应 < 1s）**
- [x] **Step 5: 提交**
  - `git commit -m "feat(core): add Command, Effect, and ViewerSession state machine with LoadId fencing"`

---

### Task R5：`rv-ui` 隔离 GPUI + 接通 `rv-image` 单一解码入口 + `rv-app` 瘦身为组合根

**Read-Only Context Limit（仅需读这 5 个文件）**：
- `docs/project/engineering-playbook.md`（重点 §3 GPUI 0.3.0 实证速查 + §4 性能护栏）
- `crates/rv-core/src/session.rs` & `crates/rv-core/src/command.rs`
- `crates/rv-image/src/lib.rs` & `transform.rs`
- `crates/rv-app/src/main.rs` & `crates/rv-app/src/timing.rs`

**Files:**
- Modify: `crates/rv-ui/Cargo.toml`（添加 `gpui = { workspace = true }`、`image = { version = "=0.25.10", default-features = false }`，**严禁启用 `image` 解码 features**）
- Create: `crates/rv-ui/src/viewport_lite.rs`（`RGBA8 → BGRA8` + `RenderImage` 构造与 `(LoadId, ImageTransform)` 缓存 + 纯函数单测）
- Create: `crates/rv-ui/src/title.rs`（窗口标题纯格式化函数 + 单测，保持 `文件名 [i/n] 宽x高 — RookieView 0.0.1` 契约兼容现有 S3 QA）
- Create: `crates/rv-ui/src/shell.rs`（GPUI `ViewerShell` View：事件→`Command`、执行 `Effect::Decode` 后台任务、Latest-Wins `active_decode_task`、标题去重更新、零阻塞 `render()`、保留 `RV_TIMING=1` 埋点回调接口）
- Modify: `crates/rv-ui/src/lib.rs`
- Modify: `crates/rv-app/src/main.rs`（瘦身为极薄组合根：仅处理 `--version`、CLI 参数打开 `DocumentList`、装配 `DefaultDecoder` + `ViewerShell` + `TimingTrace`；**删除 `image_format_for`、`std::fs::read`、`Image::to_image_data`、`type_name` 占位符**）

**Interfaces:**
- Consumes: `rv_core::{Command, DecodedImage, Effect, ImageDecoder, ImageError, ImageTransform, LoadId, LoadState, ViewSnapshot, ViewerSession}`、`rv_image::{DefaultDecoder, transform_rgba8}`
- Produces:
  - `rv_ui::viewport_lite::build_render_image(image: &DecodedImage, transform: ImageTransform, transformer: impl FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>) -> Result<Arc<gpui::RenderImage>, ImageError>`（这样 `rv-ui` 仍不直接依赖 `rv-image`，像素变换通过组合根注入函数指针或闭包完成！）
  - `rv_ui::title::format_window_title(snapshot: &ViewSnapshot<'_>, version: &str) -> String`
  - `rv_ui::shell::ViewerShell`（接受 `Arc<dyn ImageDecoder>`、像素变换函数、初始 `ViewerSession` + 初始 `Vec<Effect>`、可选观测回调）

**Steps:**
- [x] **Step 1: 在 `crates/rv-ui/src/viewport_lite.rs` 与 `title.rs` 写失败单测**
  - `rgba8_to_bgra8_swaps_red_and_blue_channels_preserving_alpha`（Review Focus #4）
  - `format_window_title_includes_index_dimensions_and_version`
  - `format_window_title_formats_startup_error_and_empty_state`
- [x] **Step 2: 跑 `cargo test -p rv-ui` 确认红灯**
- [x] **Step 3: 实现 `viewport_lite.rs`、`title.rs`、`shell.rs` 并瘦身 `crates/rv-app/src/main.rs`**
  - 确认 `render()` 内 **没有任何** 文件读取、解码调用或无条件 `set_window_title`；
  - 确认 `RV_TIMING=1` 仍打印 `main_entry`、`window_created`、`image_decoded decode_ms=... size=WxH`、`first_frame_with_image`、`[rv-zoom]`、`[rv-pan]`；
  - 确认启动错误与解码错误仍打印到 `stderr`（兼容 S3 errorProtection 验收）。
- [x] **Step 4: 跑全套门禁 + Release 构建 + S2/S3 真实回归验收**
  - Run: `scripts/ci/local-check.ps1`
  - Run: `pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/qa/s2-acceptance.ps1 -Exe <repo-root>\target\release\rookieview.exe`
  - Run: `pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/qa/s3-acceptance.ps1 -Exe <repo-root>\target\release\rookieview.exe`
  - Expected: 两个 QA 脚本均 **4/4 PASS**，且 **T-03 24MP 首帧中位 ≤ 1000ms**（Review Focus #5；若超标立即停手分析 BGRA 拷贝耗时，不掩盖！）。
- [x] **Step 5: 提交**
  - `git commit -m "refactor(ui,app): isolate GPUI in rv-ui and wire rv-image as single decode entrypoint"`

---

### Task R6：补齐 L2 无头端到端集成测试 + 收敛 QA PowerShell 公共脚手架

**Read-Only Context Limit（仅需读这 4 个文件）**：
- `docs/project/engineering-playbook.md`（§5）
- `crates/rv-core/src/session.rs`
- `crates/rv-image/tests/common/mod.rs`
- `scripts/qa/s2-acceptance.ps1`（仅 L1–L160）& `scripts/qa/s3-acceptance.ps1`（仅 L1–L160）

**Files:**
- Create: `crates/rv-image/tests/session_integration.rs`（L2 真实无头端到端集成测试：用真实 `DefaultDecoder` + 真实 5 格式/EXIF/坏图 fixtures 驱动 `ViewerSession` 走完“打开→解码→旋转→缩放→切图→坏图恢复”，防止主链路脱节）
- Create: `crates/rv-image/tests/stress_limits.rs`（把 `bad_inputs.rs` 中的 64MiB 大内存分配与全前缀逐字节穷举拆出，保持常规单测秒级）
- Modify: `crates/rv-image/tests/bad_inputs.rs`
- Create: `scripts/qa/common.ps1`（抽取 `s2-acceptance.ps1` 与 `s3-acceptance.ps1` 重复的进程跟踪、共享读取、ForceForeground、cleanup 公共函数）
- Modify: `scripts/qa/s2-acceptance.ps1`, `scripts/qa/s3-acceptance.ps1`（dot-source `common.ps1`，删掉重复模板代码）

**Steps:**
- [x] **Step 1: 编写 `crates/rv-image/tests/session_integration.rs` 覆盖真实 5 格式 + EXIF 6 旋转 + 损坏文件恢复完整闭环**
- [x] **Step 2: 拆分 `stress_limits.rs` 并确认常规测试耗时 < 2s**
- [x] **Step 3: 抽取 `scripts/qa/common.ps1` 并复跑 `s2-acceptance.ps1` 与 `s3-acceptance.ps1` 均 4/4 PASS**
- [x] **Step 4: 跑全套门禁并提交**
  - `git commit -m "test(arch): add headless session integration suite and deduplicate QA harness"`

---

## Phase S3-Finish：在稳固骨架上快速收口 v0.0.1 S3 余项 E-05（Tasks E5-1 ~ E5-3）

> **⛔ HARD GATE — 进入 Task E5-1 前必须检查 `UI-1` 门禁！**
> 请先读取 [ui-survey-gate.md §2](../ui-survey-gate.md#2-触发时机矩阵与门禁状态台账)：如果 `UI-1`（核心看图界面与基础交互采集）状态仍为 `PENDING`，**严禁擅自猜测旋转/翻转快捷键和工具栏布局**，必须立刻使用 [ui-survey-gate.md §5.1](../ui-survey-gate.md#51-智能体触发门禁时给用户的标准提醒话术阻塞提示模板) 提醒用户先完成第 1 批采集（或明确确认跳过），待 `UI-1` 置为 `READY` 后再启动 E5-1。

> 完成 Phase R 且 `UI-1` 门禁放行后，S3 余项不再需要在 `main.rs` 里硬塞逻辑，全部退化为极薄的 `Command` 绑定 + GPUI 外壳接线：

- **Task E5-1（旋转/翻转 UI 集成与快捷键）**：
  - 写入面：`crates/rv-ui/src/shell.rs` + `crates/rv-core/tests/session.rs`（或 `rv-ui` shell 单测）
  - 动作：按 2026-12-17 方案一拍板口径（对齐 `ui-spec.md §1.4` & `§1.8`）绑定快捷键：`Alt+Right` 与 `Ctrl+R` 顺时针 90°（`RotateCw`）、`Alt+Left` 逆时针 90°（`RotateCcw`）、`Alt+Down` 旋转 180°（连续两次 `RotateCw` 或辅助组合）、`Alt+Up` 复位旋转（`ResetTransform`）、`Ctrl+F` 垂直翻转（`FlipVertical`）、`Ctrl+M` 水平翻转（`FlipHorizontal`）；并在工具栏增加 `↺`、`↻`、`⇄`、`⇅`、`Reset` 按钮，由 `viewport_lite` 按 `(LoadId, ImageTransform)` 缓存生成 `RenderImage`，标题与 `ViewportState` 自动同步新尺寸；保留既有 `0` Fit、`1` 1:1、直接滚轮缩放与 S2/S3 导航键位。
  - 验收：L1/L2 测试 + 实测非正方形图连续旋转 4 次恢复原状且不串图。
- **Task E5-2（Ctrl+O 原生文件对话框 & 拖放 ExternalPaths）**：
  - 写入面：`crates/rv-ui/src/shell.rs`（注意需复用 `rv_core::DocumentList::from_file` / `from_dir` + `session.with_open_list`，使拖入单图或文件夹都能正常同目录切换；`rv-app/src/main.rs` 按需微调或零改动）
  - 动作：
    - `Ctrl+O`（及工具栏 `Open` 按钮） → `Command::RequestOpenFileDialog` → `Effect::OpenFileDialog` → `cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Open Image".into()) })` → 选定路径后扫描所在目录构建 `DocumentList` 并调 `session.with_open_list(list)`，用户取消时保持现状。
    - 根 `div()` 挂 `.on_drop::<ExternalPaths>` → 取首路径：目录走 `DocumentList::from_dir`，文件走 `DocumentList::from_file`（失败或不支持格式则安全降级 `Command::OpenPath(path)` 触发错误反馈或保留可读错误提示）。
  - 验收：L1/L2 测试 + 手工/冒烟验证 Ctrl+O 打开、取消不破坏当前图、拖放单图与拖放文件夹均可正常切换。
- **Task E5-3（全屏补测 & S3 阶段签收）**：
  - 验证 F11 / 双击切全屏、Esc 退出全屏；更新 `docs/project/s3-report.md` 与 Active Checkpoint；由 Lead 签收 S3。

## Phase S4：v0.0.1 打包、合规与发布（Tasks S4-1 ~ S4-2）

- **Task S4-1（ADR-0003 合规与发布文档）**：创建根 `LICENSE`（Apache-2.0）、`NOTICE`、`ATTRIBUTION.md`、`TRADEMARK.md`、`CONTRIBUTING.md`、`THIRD_PARTY_NOTICES.md`、`CHANGELOG.md`（0.0.1）。
- **Task S4-2（发布打包与终审门禁）**：构建绿色 zip `RookieView-v0.0.1-win-x64.zip` + SHA256；50 图 5 格式语料 + 15 坏输入零 panic；干净 Windows VM 复验；执行 `dual-round-review` 取得 Zero Blockers 裁决；填写 `docs/project/acceptance-v0.0.1.md`；打 annotated tag `v0.0.1`。

---

# Part B：中长期工程演进 Roadmap（v0.0.2 → v1.0.0）

> 原则：**架构师先过技术 Gate 与接口设计（ADR），再拆原子 Task 派发给轻量执行型智能体**。不在需要前提前建空 crate。

| 里程碑 | 主题 | 前置 Gate / 架构师切点 | Crate / Seam 演进动作 | 对应测试防击穿要求 | 适合派给轻量智能体的范围 |
|:---:|:---|:---|:---|:---|:---|
| **v0.0.2** | 0.0.1 稳定性修补 | 无新 Gate | 不改架构与公共契约；只修 0.0.1 已知 bug | 每个 bug 先补 L1/L2 回归测试再修 | 100% 可派发 |
| **v0.1.0** | 日常可用（P1 余 + P2 + 更新/安装 + Win/Linux 跨平台地基） | **① 核验 UI 门禁 `UI-1`、`UI-1-Delta` 与 `UI-2`（多阅读模式/多窗口）均为 `READY`**（否则先停手提醒用户采集）；② 架构师先做 P0 S-01（多窗口/DPI/IME，兼顾 Win+Linux）、S-02/S-03（跨平台 `rv-render` `wgpu` 视口 + 大图 tile 原型，macOS 暂缓）以及**版本更新检测**与**安装器**（提前自原 P7）架构设计，签 ADR-0005 | 新增 `rv-render`（跨平台 `wgpu`，替换 Seam 3 的 `RvViewportLite`）；`rv-core` 扩展双页/动画帧/幻灯片/书签/配置/更新状态；新增更新检测模块与 Windows 安装器脚本/引导（预留 Linux 打包接口）；**`rv-core` 与 L1 测试零大改** | 保留全部 `ViewportState`/`ViewerSession` 行为不变量测试；补动画帧时序、LRU 内存上限、更新检测超时/降级与跨平台抽象 L1/L2 测试 | 新格式(TIFF/ICO/TGA/QOI)、快捷键/命令表扩充、书签/最近 JSON、配置读写、更新 JSON 解析与安装包构建 |
| **v0.2.0** | 多格式解码层（P3） | **架构师先过 S-05（CMake/vcpkg FFI 构建链 x64+ARM64）与许可审计**，签 ADR-0006（`CodecRegistry` ABI + 进程外隔离边界） | 演进 Seam 1：`rv-image` 内部升级为 `CodecRegistry`（支持按需 `DecodeRequest { region, level }`）；高危 C++ 库（LibRaw）放独立 `native/rv_rawshim` | **强制使用表驱动 `Decoder Contract Suite`**（每族 3 正例 + 坏例 + fuzz），严禁为 64 扩展名复制 64 套测试 | 各 C ABI 格式适配器逐个接入、fixture 语料与契约表注册 |
| **v0.3.0** | 色彩管理与 HDR10（P4） | **架构师先过 S-04（D3D12 HDR10 swapchain）与 S-06（lcms2 多显示器 ICC）**，签 ADR-0007 | 新增 `rv-color`（lcms2）；`DecodedImage` 演进为 `PixelBuffer { Rgba8 \| Rgba16F, icc }`；GDI 兼容模式走独立软件路径 | ICC ΔE 数值测试放 L2；无色彩分析仪的 HDR 项诚实标 `PARTIAL`，禁止伪造 PASS | 显示器枚举、校准配置、通道/反相/伽马等图像调整命令 |
| **v0.4.0** | 压缩包与漫画（P5） | **架构师设计 `DocumentSource` / `TreeSource`（嵌套 + 双密码 + ZIP bomb 护栏）**，签 ADR-0008 | 演进 Seam 2：新增 `rv-container`；`DocumentList` 元素从 `PathBuf` 泛化为 `DocumentId`；`rv-core` 新增 Webtoon 纵向流布局数学 | 表驱动 `Archive Contract Suite`（ZIP/7Z/RAR、嵌套 3 层、路径穿越、ZIP bomb 上限、CP949/GBK/Shift_JIS 编码） | 成熟容器库适配、漫画翻页命令、密码弹窗 UI |
| **v0.5.0** | 转换器 + `rv.exe` CLI（P6） | **① GUI 部分开工前核验 UI 门禁 `UI-3` 为 `READY`**（不阻塞纯 CLI）；② 架构师定义批处理流水线与 CLI 参数契约 | 新增 `rv-conv` + `rv-cli`（**零 `rv-ui`/GPUI 依赖**，直接复用 `rv-core` + `rv-image`） | 转换矩阵 golden 测试 + 吞吐 benchmark harness | CLI 子命令、参数解析、批量预设、EXIF 复制 |
| **v0.6.0** | Windows 系统集成（P7） | **架构师过 S-07（C++ COM Shell DLL 崩溃隔离与 MSIX）** | 新增 `rv-win`（windows-rs：壁纸/打印/剪贴板/文件夹同步）与 `native/rv_shell`（C++ COM 缩略图/右键菜单） | 干净 Win10/11 VM 安装/卸载与 Explorer 零崩溃验证 | 壁纸、外部编辑器、剪贴板、文件夹同步 `notify` 接入 |
| **v0.9.0 / v1.0.0** | 全量收尾与等价（P8）+ P5b `.clip` 独立包 | **① 设置页开工前核验 UI 门禁 `UI-4`（12 页设置弹窗）为 `READY`**；② 架构师冻结 250 条命令与 i18n key 表；`.clip` 单列独立评估不阻塞主线 | 37 语种本地化、12 设置页、`.reg` 导入导出、ARM64、崩溃报告、安全 fuzz | 全量需求追踪表 100% 有状态 + 发布前 `dual-round-review` | 设置页 UI、命令表绑定、翻译词条灌入 |

---

# Part C：轻量执行型智能体标准派单模板（可直接复制使用）

每次把 Part A 中的一个 Task 派给轻量执行型智能体（在独立 worktree 中运行）时，直接套用下面模板，避免其越权、猜 API 或耗尽上下文：

```markdown
你是 RookieView 项目的执行型编码智能体，只负责完成下面这 1 个独立任务。

## 必须先读（仅限以下文件，不要扫描全仓）
1. `docs/project/engineering-playbook.md`（强制遵守所有构建、错误处理、GPUI API、TDD 与禁止红线）
2. `docs/project/plans/2026-12-17-architecture-refactor-and-long-term-plan.md` 中的 **Task <ID>** 章节
3. 若本任务涉及 UI/交互：先核对 `docs/project/ui-survey-gate.md` 对应批次门禁是否为 `READY`（未就绪立即停手提醒用户）
4. Task <ID> 的 `Read-Only Context Limit` 所列文件

## 你的隔离工作目录与写入边界（严格遵守 `agent-team-playbook.md`）
- 专属 worktree 目录：`<worktrees-root>\<lane>`（分支 `<branch>`，**严禁碰主目录或其他 worktree**）
- 允许新建/修改：<复制 Task <ID> 的 Files 列表>
- 严禁修改：`docs/`、`Cargo.lock`（除非 Task 显式要求）、其他 Task 的文件

## 执行规则
1. 严格按 TDD：先写 Task <ID> 指定的失败测试 -> 跑测试确认红灯 -> 写最小实现 -> 跑测试全绿。
2. 所有 cargo 命令必须走 MSVC 封装：`cmd.exe /d /c call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && %USERPROFILE%\.cargo\bin\cargo.exe <args>`。
3. 同一报错尝试 3 次未解立刻停止，按 `engineering-playbook.md §7.1` 格式上报阻塞，绝不盲改。
4. 完成后在当前分支 commit（不 push），按 `engineering-playbook.md §7.2` 模板回报 SHA、改动文件与实测命令退出码。
```
