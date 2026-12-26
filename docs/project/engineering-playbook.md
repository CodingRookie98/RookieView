# RookieView 工程规范与防踩坑手册（执行型智能体必读）

> **定位**：面向执行型 / 编码型智能体的**前置工程护栏**（错误方案、工具链方案、GPUI 0.3.0 实证速查、并发/内存红线、TDD 反击穿守则、熔断上报协议）。
> **铁律**：本手册写明的规则全部来自实测与已采纳决策（[架构设计](./architecture.md) · [ADR-0004](./decisions/0004-architecture-and-testing-guardrails.md) · [ADR-0005](./decisions/0005-v0.1.0-render-update-installer-arch.md) · [ADR-0006](./decisions/0006-v0.1.0-logging-update-channels-i18n-installer.md) · [ADR-0007 锁定对标 BandiView v8.06](./decisions/0007-parity-baseline-bandiview-v8.06.md) · [分级验收规范](./verification-policy.md) · [UI 采集门禁](./ui-survey-gate.md) · [多智能体蜂群协同手册](./agent-team-playbook.md)），执行阶段**严禁凭直觉绕开或自创替代方案**。

---

## 1. Windows 本地构建与环境红线（最常见第 1 坑）

1. **禁止直接执行 `cargo`**：本机 `PATH` 中的 `uutils coreutils` 含有 `link.exe`，直接调 `cargo` 会误用它导致 MSVC 链接失败。
2. **唯一合法的 Cargo 调用命令模板**：
   ```powershell
   cmd.exe /d /c call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && %USERPROFILE%\.cargo\bin\cargo.exe <args>
   ```
3. **固定工具链与依赖锁**：
   - Rust：`stable-x86_64-pc-windows-msvc`（当前 `1.100.1`，已在 `rust-toolchain.toml` 固定）。
   - **NASM 2.16.x（`avif-decode` / `rav1d` 汇编必需）**：若不在全局 `PATH`，本机已由 `vcpkg` 缓存提供，位于 `%LOCALAPPDATA%\vcpkg\downloads\tools\nasm\nasm-2.16.03\nasm.exe` 与 `%VCPKG_ROOT%\downloads\tools\nasm\nasm-2.16.03\nasm.exe`（注意 `%VCPKG_ROOT%\downloads\tools\nasm\` 下另有 `nasm-3.01`，而 `rav1d` / `local-check.ps1` 要求 `2.16.x`）。执行 `cargo` 或 `scripts/ci/local-check.ps1` 前在当前进程前插即可：
     ```powershell
     $env:PATH = "$env:LOCALAPPDATA\vcpkg\downloads\tools\nasm\nasm-2.16.03;" + $env:PATH
     ```
   - 严禁擅自升级 `Cargo.toml` 中锁定的 `gpui = "=0.3.0"`、`gpui_platform = "=0.3.0"`、`image = "=0.25.10"`；严禁引入 `tokio`、`anyhow`（库 crate 内）或未在任务包里声明的新 crate。
4. **每次交付必跑的 4 项本地门禁**（等价于 `scripts/ci/local-check.ps1`）：
   ```text
   1) cargo fmt --all -- --check
   2) cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
   3) cargo test --workspace
   4) cargo build --release -p rv-app   （仅修改涉及 rv-ui / rv-app 或发布切片时必跑）
   ```

### 1.2 Linux 移植与 WSL2（`ubuntu_dev`）开发/验证红线

本项目采用 **Windows 主力日常开发 + 本地 WSL2（当前默认发行版 `ubuntu_dev`，WSL 2）承担 Linux 侧移植、构建验证与平台修复** 的双环境工作流。在 WSL2 中工作的智能体必须遵守以下 4 条护栏：

1. **严禁直接在 `<windows-mount>/...` 共享 Windows `target/` 编译**：
   - 跨 9P 挂载盘执行 Rust 编译极慢，且会与 Windows `target/` 产物及 `.git/index.lock` 冲突。
   - **标准做法（推荐）**：在 WSL2 原生 ext4 目录（如 `~/workspace/RookieView`）建立独立克隆，通过 `git remote add win <win-repo-path>` 拉取/推送短命分支，再由 Windows 侧 Lead 整合；若仅临时执行只读检查，必须设置 `CARGO_TARGET_DIR="$HOME/.cache/rv-linux-target"` 且严禁与 Windows 侧并发写 Git。
2. **Linux 系统构建依赖（对齐 `.github/workflows/ci.yml`）**：
   ```bash
   sudo apt-get update && sudo apt-get install -y --no-install-recommends \
     build-essential pkg-config \
     libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libxcb-xkb-dev \
     libfontconfig1-dev libvulkan-dev xdg-utils fonts-noto-cjk
   ```
   （`xdg-utils` 用于验证 `xdg-open`；`fonts-noto-cjk` 用于验证 Fluent 简体中文渲染无缺字/豆腐块。）
   > **`v0.3.1`（BL-071）Wayland + X11 系统依赖说明**：Linux 构建显式启用 `gpui_platform` 的 `wayland` + `x11` 特性后，会编译 `xkbcommon 0.8` 的 x11 绑定（`#[link(name = "xkbcommon-x11")]`）与 `x11rb` 的 XCB FFI（`#[link(name = "xcb")]`），因此 apt 列表必须包含 `libxkbcommon-x11-dev`（同时拉取 `libxcb-xkb-dev`）并保留 `libxkbcommon-dev`、`libxcb1-dev`；`.github/workflows/ci.yml` 与 `.github/workflows/release.yml` 的 Linux apt 列表与本节保持同步。
3. **WSLg 图形验收边界**：
   - WSL2 + WSLg 支持直接弹出 GPUI 窗口（Wayland/X11 + Vulkan/Mesa），用于实测窗口启动、看图/翻页、中文显示、XDG 目录（`~/.config`/`~/.local/share`/`~/.cache`/`~/.local/state/rookieview/logs`）与 `installer/linux/install-user.sh`。
   - **性能口径**：WSLg 经由虚拟 GPU/Mesa 桥接，帧率不代表物理机 Linux GPU；**不以 WSLg 帧率作为 T-06 60fps 否决门禁**，Linux 侧验收聚焦编译零警告、L0–L2 全绿与 WSLg 功能可用性。
4. **当前已识别 Linux 平台适配点清单**（移植或修复时优先核对）：
   - `crates/rv-app/src/platform/paths.rs`：XDG 四目录（含 `$XDG_STATE_HOME/rookieview/logs`）与便携模式共存；
   - `crates/rv-ui/src/shell_actions.rs`：`xdg-open` 打开目录、外部编辑器与发布页 URL；
   - `crates/rv-ui/src/chrome/titlebar.rs`：非 Windows 窗口控制按钮布局；
   - `crates/rv-app/src/main.rs`：`toggle_maximize`（`window.zoom_window()`）与 `set_always_on_top`（Wayland 协议原生受限时保持安全无报错并记录提示，X11/未来按需适配）。

### 1.3 构建缓存体积治理与清理守则（2026-12 调研落地）

> 调研依据与社区对比详见 [2026-12-25 Rust Debug 编译缓存调研报告](../analysis/2026-12-25-rust-debug-cache-bloat-research.md)。

1. **Workspace 统一裁剪第三方依赖 Debuginfo**：根 `Cargo.toml` 已配置 `[profile.dev.package."*"] debug = false`，在保持 `rv-*` 自研 crate 完整调试符号的同时，剥离 `gpui`/`wgpu`/解码器等重型依赖的 dev/test debuginfo，从源头压低 `target/debug` 与测试二进制体积。
2. **IDE 缓存隔离（用户级推荐）**：建议在**用户级** VS Code 配置（不提交 `.vscode/settings.json` 入仓）设置 `"rust-analyzer.cargo.targetDir": true`（隔离至 `target/rust-analyzer`），防止 IDE 与终端 `cargo` 争抢文件锁或因配置漂移互相触发全量重编。
3. **Windows 清理禁止粗暴整删 `target/`**：保留 `target/release` 供 QA/发布脚本复用，优先使用 `scripts/ci/clean-dev-cache.ps1`（或 `cargo clean --profile dev`）；可通过 `-CompressNtfs` 对 `target/debug` 开启 NTFS 压缩（约省 50%+；**Win11 Dev Drive ReFS 不提供透明省盘**）。
4. **禁止全局共享单一 `CARGO_TARGET_DIR`**：不要把 `build-dir` 默认指向 C 盘 `%USERPROFILE%\.cargo`（避免挤爆系统盘或破坏 CI 缓存）；WSL2 `ubuntu_dev` 执行 `cargo clean` 后如宿主磁盘未回落，需在关停 WSL 后手动压缩 `ext4.vhdx`。

---

## 2. 统一错误处理方案（Error Taxonomy & Propagation）

### 2.1 错误分级与归属表

所有可恢复错误收敛于 `rv_core::ImageError`（库边界**禁止**使用 `anyhow::Error` 或 `Box<dyn Error>`）：

| 变体 | 语义与触发边界 | 允许产生层 | UI 呈现与恢复策略 |
|:---|:---|:---|:---|
| `ImageError::Io(io::Error)` | 文件不存在、无权限、目录不可读、打开/读取失败 | `rv-core::navigation`、`rv-image::decode_path` | 友好错误提示 + 保留 `DocumentList` 允许 `←/→` 切图；启动路径错误时建窗展示并向 `stderr` 打印诊断，**绝不退出或 panic** |
| `ImageError::Unsupported(String)` | 扩展名不在 `FormatKind` 内，或无声明格式时魔数不在支持族内 | `rv-core`、`rv-image` | 提示格式不支持；不阻塞目录内其他支持格式浏览 |
| `ImageError::Decode(String)` | 空文件、截断、结构损坏、扩展名与魔数不符、第三方解码器 panic 被 `catch_unwind` 拦截、像素缓冲长度不匹配 | `rv-image` | 提示图片损坏/无法解码；清空旧图尺寸与缓存，允许 `←/→` 切到正常图立即恢复 |
| `ImageError::TooLarge(String)` | 超 64 MiB 文件上限、超 16,384px 单边、超 50,000,000 像素、超 512 MiB 解码内存估算、尺寸乘法溢出 | `rv-image` | 在分配像素缓冲**之前**拦截，提示图片超限；绝不 OOM |
| `ImageError::Cancelled`（按需） | 解码任务在执行前/中被新 `LoadId` 取代 | 异步解码执行器 | **静默忽略**，不展示错误提示，不污染当前视图状态 |

### 2.2 生产代码错误传播红线

1. **生产代码零裸 `unwrap()` / `expect()`**：仅测试代码（`#[cfg(test)]` 与 `tests/`）允许使用。生产代码一律使用 `?`、`let ... else`、`ok_or_else`、`unwrap_or_default`。
2. **禁止吞错误与静默 fallback**：不许把 `Err(_)` 静默变成空白画面且无状态反馈；所有失败必须流回 `ViewerSession::on_decoded(id, Err(err))` 进入 `LoadState::Failed(err)`。
3. **第三方解码 / 未来 FFI 强制 `catch_unwind`**：`rv-image::decode_bytes` 已包裹 `catch_unwind`，任何新增解码器必须留在同一安全边界内。
4. **不要在 `rv-core` 拼接用户可见英文/中文标题长句**：`rv-core` 的 `Display` 提供技术诊断信息；窗口标题与 UI 提示文案统一由 `rv-ui` 组装。

---

## 3. GPUI 0.3.0 实证 API 速查（已核验源码，禁止猜 API）

> 以下签名均于 2026-12-17 直接核验自本机 Cargo 缓存中的 `gpui-0.3.0/src/`，避免执行型智能体查错版本或耗尽上下文。

### 3.1 `DecodedImage (RGBA8)` → `gpui::RenderImage (BGRA8)`

- `gpui::RenderImage::new(data: impl Into<SmallVec<[image::Frame; 1]>>)`（`gpui-0.3.0/src/assets.rs:61`）
- `gpui` **没有** re-export `image::Frame`；因此 `rv-ui/Cargo.toml` 需声明 `image = { version = "=0.25.10", default-features = false }`（仅用于 `image::Frame` 与 `image::RgbaImage`，**严禁调用任何解码函数**）。
- `Vec<image::Frame>` 自动实现 `Into<SmallVec<[image::Frame; 1]>>`，**无需**额外添加 `smallvec` 依赖。
- GPUI Windows D3D11 渲染目标要求 **BGRA8**（与 `gpui-0.3.0/src/platform.rs:3613-3617` 完全一致）：
  ```rust
  // 1) 拿到旋转/翻转后的紧致 RGBA8 像素缓冲（w, h, mut bytes）
  for pixel in bytes.chunks_exact_mut(4) {
      pixel.swap(0, 2); // RGBA -> BGRA
  }
  let buf = image::RgbaImage::from_raw(w, h, bytes)
      .ok_or_else(|| ImageError::Decode("invalid RGBA buffer length".into()))?;
  let render_image = Arc::new(gpui::RenderImage::new(vec![image::Frame::new(buf)]));
  ```
- **缓存硬要求**：`rv-ui` 必须按 `(LoadId, ImageTransform)` 缓存 `Arc<RenderImage>`。缩放、平移、窗口 resize、焦点切换、工具栏刷新时**绝不重新执行 RGBA→BGRA 转换或构造新 `RenderImage`**。

### 3.2 原生文件对话框（Ctrl+O）

- API：`cx.prompt_for_paths(options: gpui::PathPromptOptions) -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>>`（`gpui-0.3.0/src/app.rs:2289`）
- `PathPromptOptions` 精确字段（`gpui-0.3.0/src/platform.rs:3163-3172`）：
  ```rust
  gpui::PathPromptOptions {
      files: true,
      directories: false,
      multiple: false,
      prompt: Some("Open Image".into()),
  }
  ```
- 配合 `cx.spawn(async move |this, cx| { ... })` 等待 `receiver.await`，用户取消（`Ok(Ok(None))`）时静默返回，拿到路径后通过 `this.update(cx, |view, cx| view.dispatch_command(Command::OpenPath(path), window, cx))` 回到统一命令流。

### 3.3 窗口拖放（ExternalPaths）

- API：在根 `div()` 上绑定 `.on_drop::<gpui::ExternalPaths>(cx.listener(Self::on_drop_paths))`（`gpui-0.3.0/src/elements/div.rs:591` & `interactive.rs:715`）。
- 读取路径：`external.paths().first().cloned()` → 派发 `Command::OpenPath(path)`。不直接读盘，一切状态流转仍走 `ViewerSession`。

### 3.4 后台异步解码与 UI 唤醒

- API：`cx.spawn(async move |this, cx| { ... })`（`gpui-0.3.0/src/app/context.rs:225`）+ `cx.background_executor().spawn(async move { ... })`。
- **Latest-Wins 防雪崩规则**：
  - 每次 `Effect::Decode { id, path }` 触发时，仅保留一个最新 `Option<gpui::Task<()>>` 句柄字段（如 `active_decode_task: Option<Task<()>>`）；新请求直接覆盖旧 `Task`（旧任务在 await 点自动 drop 取消），并在后台任务入口与完成回填时双重检查 `id == current_load_id`。
  - 后台闭包内只执行纯 Rust 解码（`decoder.decode_path(&path)`），完成后回到主线程调 `session.on_decoded(id, result)` + `cx.notify()`。
  - **严禁在 `render()` 里做任何文件 I/O、解码或阻塞计算！**

### 3.5 GPUI 0.3.0 资源生命周期 6 条守则（v0.2.2 起强制）

1. **RenderImage 句柄按帧缓存复用**：缩略图/胶片条 `RenderImage` 必须缓存为 `ViewerShell` 持有的 `ThumbnailRenderCache`（键为路径，值为 `(Arc::as_ptr(&frame.rgba8) as usize, Arc<RenderImage>)`）；仅新帧或热替换帧执行一次 RGBA8→BGRA8 与 `RenderImage::new`，重绘直接 `Arc::clone` 复用同一 `ImageId`，严禁在 `render()` 中每帧重建。
2. **GPU 句柄淘汰即 `drop_image`**：路径滑出 `strip_request_range`、关闭/切换/确认 `FileNavigator`、帧热替换或清空胶片条时，对每个被淘汰/替换的 `Arc<RenderImage>` 执行 `let _ = window.drop_image(old)`；GPU 句柄归 `ViewerShell`，`ShellUiState` 保持纯值 `Clone + PartialEq`，并沿渲染链传递 `&mut Window` 以满足 `Window::drop_image` 的 `&mut self` 要求。
3. **缩略图轮询必须有停表条件**：`poll_thumbnail_frames` 在请求窗口内所有路径均落入 `thumbnail_frames`（有效帧）或 `thumbnail_failures` 时立即停止 120ms 轮询（`should_continue_thumbnail_poll == false`）；仅 `refresh_thumbnail_strip` 发起新请求时重启，并保留失败路径的重试恢复。
4. **后台池按需缩容/清空并带 epoch 守卫**：`ThumbnailPool::trim_to(max_bytes)` / `clear()` 与 `PrefetchPool::clear()` 是显式回收接口；关闭 `FileNavigator` 后启动可取消的 30 秒定时器，超时缩容至 8 MiB、重开即取消；切目录或进入 `LoadState::Empty` 时 `prefetch_pool.clear()`，并通过 `clear_epoch` 丢弃旧 in-flight 解码回填；缩略图像素用 `Arc<[u8]>` 零拷贝共享。
5. **离屏 GPU Target 空屏即释放**：进入 `NonReadyLayer::Clear(_)`（空屏/错误态）时调用 `presenter.release_offscreen_target()` → `ViewportRenderSession::release_offscreen_target()` 释放离屏纹理与 `MAP_READ` staging buffer；下次 `render_frame` 由 `ensure_target` 按需重建并校验像素一致，避免常驻大缓冲。
6. **异步回填与长寿命运行期上下文都必须有生命周期守卫**：后台 copy/move/兄弟目录/缩略图/预取完成回填前，同时校验 generation 与 origin 目录/当前路径（同目录切图也必须丢弃过期结果），统一经 `WeakEntity::update`/`update_in` 回到 UI 线程；`AppRuntime` 等长寿命上下文必须由 GPUI 生命周期锚点（如 `cx.on_app_quit` 持有的强 `Arc`）覆盖整个消息循环，不得仅留 `Weak` 导致 New Window 等宿主命令静默失效。

---

## 4. 性能与内存护栏（守住 T-03 ≤ 1000ms & WorkingSet ≤ 512 MiB）

1. **24MP 单图尺寸基准**：6000×4000×4 = **96 MiB**。
2. **禁止隐式整图 clone**：
   - `DecodedImage` 在 `ViewerSession` 与 `rv-ui` 间以 `Arc<DecodedImage>` 共享；
   - 切图时立即释放旧图的 `Arc<DecodedImage>` 与 `Arc<RenderImage>`，禁止把历史图滞留在 Vec/HashMap 缓存中（v0.0.1 无 LRU 缓存，只留当前图）。
3. **保留 `RV_TIMING=1` 契约**：重构后必须保留 `main_entry`、`window_created`、`image_decoded decode_ms=... size=WxH`、`first_frame_with_image`、`[rv-zoom]`、`[rv-pan]` 埋点，避免打断既有 T-03 性能回归验证。
4. **切图/旋转像素变换成本控制**：
   - `ImageTransform::is_identity()` 为 `true` 时（绝大多数查看场景），严禁多做一次整图拷贝；
   - 只有旋转/翻转非恒等时才生成变换后像素，且可与 RGBA→BGRA 通道交换合并或单次分配完成。

---

## 5. TDD 与防“测试击穿功能建设”实操守则

1. **严格先红后绿**：每个 Task 必须先写失败测试 → 跑测试确认因缺失功能而失败 → 写最小实现 → 跑测试全绿 → 跑 clippy/fmt。
2. **外部 `tests/` 优先**：`ViewerSession`、`DocumentList`、`ImageDecoder` 的行为契约测试优先放在各 crate 的 `tests/` 目录（强制只能调用 `pub` 接口，编译期杜绝测试绑死私有字段）。
3. **测试命名与粒度**（对齐 Apollo Rust Best Practices Ch.5）：
   - 按 `mod <unit>` 分组，命名读起来像行为句子（如 `on_decoded_ignores_stale_load_id_after_rapid_navigation`）；
   - 单测试聚焦单一行为，**共享 setup helper，不要把 `assert!` 隐藏进多层抽象里**；
   - 模式匹配断言优先使用 `std::assert_matches::assert_matches!`（Rust 1.100.1 原生支持）。
4. **快慢测试分离**：
   - 常规 `cargo test --workspace` 中的 L1/L2 核心测试保持 **< 2s**；
   - 分配 64 MiB 内存或全字节前缀穷举的重型测试独立成文件（不混进高频业务单测）。
5. **严禁再新建千行 PowerShell QA 脚本**：所有新交互逻辑都在 L1/L2 无头测透；`scripts/qa/` 只维护 1 套共享 PowerShell 公共库 + 极薄冒烟入口。
6. **Failure-Driven 无头回归铁律**：每修复 1 个由 CUA 实机黑盒或用户反馈抓出的 UI/交互 Bug（如 `Hide Chrome` 面板不渲染、`Shift+滚轮` 横向 delta、About 版本漂移、双页封面元数据错配），**必须补 1 条无头中层回归单元测试**，把昂贵的实机验收持续下沉为毫秒级 Tier 0 自动化防线。

---

## 6. 轻量执行型智能体「绝不许做」10 条红线（Anti-Patterns）

| # | 禁止行为 | 正确做法 |
|:---:|:---|:---|
| 1 | 在 `rv-app` 或 `rv-ui` 中调用 `std::fs::read` + `gpui::Image::to_image_data` 解码业务图片 | 100% 走 `rv_core::ImageDecoder` → `rv_image::DefaultDecoder` |
| 2 | 在 `rv-core` 中引入 `gpui`、`image` 或任何第三方重依赖 | `rv-core` 保持纯 `std` |
| 3 | 在 `render()` 方法里执行解码、读盘或无条件重复设置窗口标题 | 解码走 `Effect::Decode` 后台任务；标题仅在值变化时同步 |
| 4 | 在生产代码写 `.unwrap()` / `.expect(...)` 或吞掉 `Err` | 使用 `?`、`let ... else`、返回 `ImageError` |
| 5 | 用 `#[allow(clippy::...)]` 消音告警 | 优先修复代码；确有理由用 `#[expect(clippy::..., reason = "...")]` |
| 6 | 擅自扩大修改范围（顺手重构无关模块、改 `Cargo.toml` 锁定的依赖版本、改 `docs/`） | 严格只修改任务卡 `Files` 清单内声明的文件 |
| 7 | 写完纯模块单测就报 DONE，却没按任务接入调用链 | 必须完成本任务声明的全部接线与 L2 集成验证 |
| 8 | 为了过旧测试扭曲新接口，或把内部字段改成 `pub` 方便测试 | 通过深模块公开接口测不变量；旧浅层重复测试按 Replace 原则清理 |
| 9 | 擅自执行 `git reset` / `git checkout .` / `git rebase` / `git branch -D` / `git push` | 严禁任何破坏性或重写历史 Git 命令；只在分配的 worktree 分支做常规 `git add` + `git commit` |
| 10 | 同一报错连续尝试超过 3 次仍瞎改或读遍无关大文件耗尽上下文 | **立刻触发 3-Tries 熔断**，按第 7 节模板停手上报给 Lead/架构师 |
| 11 | 绕过 `PENDING` 状态的 UI 采集门禁凭空猜布局/快捷键/菜单 | 先查 [ui-survey-gate.md](./ui-survey-gate.md)，未 `READY` 立刻停手显式提醒用户 |
| 12 | 多个写者智能体共用同一目录并发改代码或并发跑 `cargo`/GUI QA | 必须按 [agent-team-playbook.md](./agent-team-playbook.md) 1 人 1 个独立 `git worktree` 且写面互斥 |
| 13 | 每次小修复都重跑全量 23 项 GUI 截图验收，或发版前跳过 Tier 3 全量验收 | 开工与验证前必查 [verification-policy.md](./verification-policy.md)，严格按任务卡标注的 Tier 0–3 执行 |

---

## 7. 3-Tries 熔断与标准回报模板

### 7.1 触发熔断时（连续 3 次未解立刻停手）
```text
[BLOCKED - 3-Tries Circuit Breaker]
- Task: <Task ID>
- Attempted (3): <简述 3 次尝试与假设>
- Exact Error: <粘贴关键编译器/测试报错，不超过 30 行>
- Files Touched: <已改文件列表>
- Needs Decision: <卡点是什么，需要架构师/Lead 确认的 1 个具体问题>
```

### 7.2 任务完成回报模板（Lead 做 Zero-Trust 验收用）
```text
[DONE - Ready for Lead Verification]
- Task: <Task ID>
- Branch / Commit: <branch> @ <short SHA>
- Files Changed: <精确列表>
- Commands Run & Exit Code:
  - cargo fmt --all -- --check -> exit 0
  - cargo clippy --workspace --all-targets --all-features --locked -- -D warnings -> exit 0
  - cargo test --workspace -> <N passed, 0 failed>
  - (if applicable) scripts/qa/... -> <PASS X/X + T-03 median>
- Unverified / Deferred: <显式写明未测项，无则写 None>
```
