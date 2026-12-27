# RookieView 架构设计文档（方案 A）

> **文档控制**
> - **状态**: Accepted（2026-12-17 用户采纳方案 A，作为骨架重构与长期演进基线；配套决策见 [ADR-0004](./decisions/0004-architecture-and-testing-guardrails.md)）
> - **适用范围**: v0.0.1 MVP 骨架重构及向 v1.0.0（BandiView v8.06 全功能等价）演进的核心边界
> - **上游依据**: [长线目标书](./long-horizon-goal.md) · [v0.0.1 MVP 计划](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md) · [Rust + GPUI 工程性深度评估](../analysis/2026-12-16-rust-gpui-engineering-assessment.md)
- **语言规范参考**: Apollo GraphQL `rust-best-practices`（v1.1.2，已核验为纯文档技能）

---

## 1. 设计目标与反目标

### 1.1 核心设计原则

1. **GPUI 只做外壳，不做看图器引擎**：GPUI 0.3.0 为 pre-1.0 且 D3D11 渲染目标固定 8-bit BGRA，必须将其严格隔离在 `rv-ui` 层；所有看图器核心状态、命令、导航、视口数学、解码与像素管线均保持**零 GPUI 依赖**。
2. **深模块（Deep Modules）+ 真实接缝（Real Seams）**：核心业务收敛在少量小接口、深实现的模块背后；只有存在 **≥2 个真实适配器**（典型为生产实现 + 测试替身，或 v0.0.1 Lite + v0.1.0 正式实现）时才定义 Seam，拒绝无意义的空壳抽象与透传包装。
3. **单一真相源，禁止旁路**：格式识别、资源上限、解码入口、状态变换均只保留唯一权威路径；严禁 UI 层绕过领域层直读文件或直接调用第三方解码器。
4. **可测试性优先，防范 TDD 击穿功能建设**：80%+ 行为逻辑在纯 Rust 无 UI、无磁盘 I/O 的状态机内毫秒级验证；测试只贴紧深模块对外契约与业务不变量，不耦合内部实现与脆弱 GUI 脚本。

### 1.2 明确不做（当前阶段防过度设计）

- 不提前拆分评估稿中的 10+ 个长期 crate（保持 **4 个 crate**，等子系统真实长出边界时再按依赖自然拆出）。
- 不在 v0.0.1 引入插件系统、进程外 codec host、16-bit/HDR 像素管线、压缩包库或异步运行时（如 `tokio`）；后台解码用标准库轻量工作线程 + 有界任务通道即可满足需求且零额外依赖膨胀。

---

## 2. 4-Crate 依赖拓扑与职责红线

```mermaid
flowchart TD
    APP["rv-app (Binary / Composition Root)\nCLI · 装配 · 平台桥接(Ctrl+O/拖放) · RV_TIMING"]
    UI["rv-ui (GPUI 适配层)\n唯一依赖 gpui · RvViewportLite · 布局/工具栏 · 键鼠→Command · 标题格式化"]
    IMG["rv-image (解码与像素管线)\n唯一依赖 image · 5格式解码/EXIF/上限/panic隔离 · transform_rgba8"]
    CORE["rv-core (无 UI / 无重 IO 的深领域与应用核心)\nmodel · navigation · viewport · transform · command · session · ports"]

    APP --> UI
    APP --> IMG
    APP --> CORE
    UI --> CORE
    IMG --> CORE
```

### 2.1 Crate 职责与依赖禁令表

| Crate | 类型 | 允许的外部依赖 | 明确禁止的依赖 / 行为 | 核心职责 |
|:---|:---:|:---|:---|:---|
| **`rv-core`** | `lib` | 仅 `std`（后续最多轻量 `thiserror`） | **严禁**依赖 `gpui`、`image`、Win32/COM、任何渲染库；不拼接 UI 展示文案（含版本号/本地化模板） | 领域模型、纯内存导航 + 目录发现、视口数学、纯 D4 几何状态、`Command`/`Effect`/`ViewSnapshot`、`ViewerSession` 状态机、Seam trait 定义 |
| **`rv-image`** | `lib` | `rv-core`、`image`（后续扩展专用 codec/FFI） | **严禁**依赖 `gpui` 或 UI 状态；不泄露 `image::DynamicImage` 到公开接口 | 实现 `rv-core` 解码端口（五格式 + 魔数校验 + EXIF 1–8 + 资源上限 + `catch_unwind`）；承载像素级操作（`transform_rgba8`、后续缩放/tile/色彩转换） |
| **`rv-ui`** | `lib` | `rv-core`、`gpui`（唯一依赖 `gpui` 的库 crate）；`image` 仅允许使用 `Frame`/`RgbaImage` 作为 `RenderImage::new` 载体类型（`default-features = false`） | **严禁**调用 `image` 任何解码器（`ImageReader`/`load_from_memory` 等）、直接读盘解码、绕过 `ViewerSession` 修改领域状态、在 `render()` 内执行阻塞 I/O 或同步解码 | 把 GPUI 0.3.0 破坏性 API 变动隔离在本层；`RvViewportLite`（`RGBA8 → GPUI BGRA RenderImage` 适配）；窗口布局、工具栏、错误提示、标题格式化、输入事件 → `Command` 翻译 |
| **`rv-app`** | `bin` | `rv-core`、`rv-image`、`rv-ui`、`gpui_platform`（后续按需 `windows`） | **严禁**包含导航/视口/缩放/变换/错误恢复等业务规则；不重复定义格式扩展名表 | 极薄组合根（Composition Root）：`--version`/CLI 解析、装配 `ViewerSession + RvImageDecoder + Worker + GpuiShell`、原生文件对话框/拖放胶水、`RV_TIMING` 埋点 |

> **关键约束**：`rv-ui` 与 `rv-image` 彼此不直接依赖，通过 `rv-core` 定义的不可变数据结构（`DecodedImage`、`ImageError`、`ViewSnapshot`）解耦。这样 `rv-image` 升级解码后端或 `rv-ui` 替换渲染器时，双方零互相传染。

---

## 3. 核心深模块与数据流设计

### 3.1 数据流总览（单向循环：Command → Session → Effect / Snapshot）

```mermaid
sequenceDiagram
    participant OS as OS / GPUI 输入
    participant UI as rv-ui (GpuiShell)
    participant Core as rv-core (ViewerSession)
    participant Worker as 后台解码工作线程 (rv-image)

    OS->>UI: 键盘/滚轮/拖拽/拖放/对话框结果
    UI->>Core: dispatch(Command)
    Core-->>UI: Vec<Effect> (如 Decode{id, path} / SetFullscreen / OpenDialog)
    UI->>Worker: 提交有界解码请求 (丢弃过期排队任务)
    Worker->>Worker: rv-image::decode_path (EXIF/上限/catch_unwind)
    Worker-->>UI: DecodeCompleted(id, Result<DecodedImage, ImageError>)
    UI->>Core: on_decoded(id, result)
    Note over Core: 校验 id == active_load_id<br/>过期结果静默丢弃(防串图)
    Core-->>UI: 更新状态 (重置/应用 Viewport + Transform)
    UI->>UI: 读取 ViewSnapshot -> 必要时生成 RenderImage -> 绘制
```

### 3.2 `rv-core` 内部模块划分

1. **`model.rs`（跨边界不可变 DTO 与错误类型）**
   - `FormatKind`：**全项目唯一的扩展名/格式声明处**（消除 `rv-app::image_format_for` 与 `rv-ui::is_supported` 重复代码）。
   - `ImageError`：`Io` / `Unsupported` / `Decode` / `TooLarge` / `Cancelled`（语义清晰，供 UI 友好提示）。
   - `DecodedImage`：从 `rv-image` 上移至 `rv-core`（纯数据结构：`width: u32`, `height: u32`, `rgba8: Arc<[u8]>` 或 `Vec<u8>`, `format: FormatKind`），使 `rv-ui` 无需依赖 `rv-image` 即可消费解码像素，且用 `Arc` 避免跨线程/重绘时的大内存拷贝（24MP RGBA8 ≈ 96 MiB）。
   - `LoadId(u64)`：单调递增请求代际号，用于异步解码取消与防乱序覆盖。

2. **`navigation.rs`（纯内存列表 + 文件系统发现分离）**
   - `DocumentList::from_paths(files: Vec<PathBuf>, current: Option<usize>) -> Self`：纯内存构造，零磁盘 I/O；支持 `next`/`prev`/`first`/`last`/`step`/`jump`/`current`/`current_index`/`len`。
   - `collect_images(dir: &Path) -> Result<Vec<PathBuf>, ImageError>` 与 `DocumentList::from_file` / `from_dir`：作为文件系统适配器调用 `from_paths`。
   - **移除 `DocumentList::title()`**：改为提供结构化元数据（`file_name()`, `position() -> Option<(usize, usize)>`），彻底切断领域层与 UI 文案耦合。

3. **`viewport.rs`（视口状态机）**
   - 从 `rv-ui` 迁入 `rv-core`，保留 `ViewportState`、`ViewMode::{Fit, Free}`、`MIN_ZOOM`/`MAX_ZOOM`/`WHEEL_ZOOM_STEP`。
   - 删除冗余且规则分叉的 `ViewTransform`、`zoom_after_wheel`、`clamp_zoom` 独立函数，收口为单一权威逻辑。
   - 明确新增 `reset_for_new_image(&mut self, w: u32, h: u32)`（或支持切换策略：默认恢复 `Fit`，保留未来“锁定缩放”配置扩展口）。

4. **`transform.rs`（纯 D4 几何状态）**
   - 仅保留纯几何状态 `ImageTransform`（`rotation`, `flip_horizontal`, `flip_vertical`, `rotate_cw`, `rotate_ccw`, `flip_horizontal`, `flip_vertical`, `reset`, `is_identity`, `size_after`）。
   - 像素级执行函数 `transform_rgba8` 迁入 `rv-image::transform`（遵循分层原则：`rv-core` 不做像素循环，未来 GPU shader 旋转时直接消费 `ImageTransform` 元数据即可，不背负 CPU 像素拷贝包袱）。

5. **`command.rs`（统一命令面 — 为未来 250 条 `CMD_*` 打底）**
   ```rust
   #[derive(Debug, Clone, PartialEq)]
   pub enum Command {
       // 打开与文件来源
       OpenPath(PathBuf),
       RequestOpenFileDialog,
       // 目录导航
       NavNext,
       NavPrev,
       NavFirst,
       NavLast,
       NavStep(isize),
       NavJump(usize),
       // 视口操作
       ViewFit,
       ViewActualSize,
       ViewZoomAt { notches: f32, cursor_x: f32, cursor_y: f32 },
       ViewPanBy { dx: f32, dy: f32 },
       ViewResize { width: f32, height: f32 },
       // 几何变换
       RotateCw,
       RotateCcw,
       FlipHorizontal,
       FlipVertical,
       ResetTransform,
       // 窗口模式
       ToggleFullscreen,
       ExitFullscreen,
   }
   ```
   - 键鼠绑定、工具栏按钮、拖放、原生对话框、未来自定义快捷键表和 CLI `/cmdfile` 全部汇聚为 `Command`。

6. **`session.rs`（核心深模块：`ViewerSession`）**
   - **对外极小接口**：
     - `dispatch(&mut self, cmd: Command) -> Vec<Effect>`
     - `on_decoded(&mut self, id: LoadId, result: Result<Arc<DecodedImage>, ImageError>) -> bool`
     - `snapshot(&self) -> ViewSnapshot<'_>`
   - **内置硬不变量（全部由单元测试守护）**：
     - **切图不串图**：每次触发加载分配新 `LoadId`；`on_decoded` 收到非当前 `LoadId` 的结果直接返回 `false` 并丢弃。
     - **切图状态洁净**：切换图片或打开新路径时，自动重置 `ImageTransform` 为恒等、清空旧错误与旧图像尺寸、按策略重置 `ViewportState`，绝不把上一张图的旋转/缩放/错误残留到下一张图。
     - **变换与视口联动**：执行旋转 90°/270° 时，自动调用 `transform.size_after(raw_w, raw_h)` 更新 `ViewportState` 尺寸并保持 `Fit`/居中不变量。
     - **坏图可恢复**：加载/解码失败进入 `LoadState::Failed(ImageError)`，清空旧图尺寸但保留 `DocumentList`，用户按 `←`/`→` 立刻切到下一张图并恢复正常显示。

7. **`ports.rs`（真实 Seam 定义）**
   - **Seam 1 — `ImageDecoder`**（严格保持 **object-safe**，无泛型方法、不要求 `Self: Sized`）：
     ```rust
     pub trait ImageDecoder: Send + Sync {
         fn decode_path(&self, path: &Path) -> Result<DecodedImage, ImageError>;
         fn decode_bytes(&self, bytes: &[u8], declared: Option<FormatKind>) -> Result<DecodedImage, ImageError>;
     }
     ```
     - **静态分发优先，边界按需装箱**：单后端热路径与测试驱动优先使用泛型 `<D: ImageDecoder>`（静态分发、零虚表开销）；仅在跨线程共享工作器或未来 `CodecRegistry` 持有异构格式后端集合（`Vec<Box<dyn CodecBackend>>`）时，在 API 边界使用 `Arc<dyn ImageDecoder>` / `Box<dyn ...>`，不在结构体内部过早装箱。
     - 适配器 1：`rv-image::DefaultDecoder`（生产）
     - 适配器 2：`FakeDecoder`（测试：可精确注入延迟、错误分类、乱序完成）
     - 未来演进：扩展为 `CodecRegistry`（多格式 / FFI / 进程外解码），`ViewerSession` 零改动。

### 3.3 `rv-image` 与 `rv-ui` 关键桥接设计

1. **RGBA8 → GPUI BGRA8 渲染适配（`rv-ui::viewport_lite`）**
   - 现状障碍：GPUI `RenderImage::new(data: impl Into<SmallVec<[image::Frame; 1]>>)` 在 Windows D3D11 上期望 BGRA8 通道顺序的 `image::Frame`（已在 `Cargo.lock` 实证 workspace 与 `gpui 0.3.0` 共享唯一版本 `image = 0.25.10`，且 `gpui` 未 re-export `image::Frame`，因此 `rv-ui` 需依赖 `image` 仅使用 `Frame`/`RgbaImage` 载体类型；`Vec<image::Frame>` 可直接 `Into<SmallVec<[Frame; 1]>>`，无需引入 `smallvec`）。
   - 方案：在 `rv-ui` 内部封装单一私有适配函数 `decoded_to_render_image(img: &DecodedImage, transform: ImageTransform) -> Result<Arc<RenderImage>, ImageError>`：
     - 若 `transform.is_identity()`，仅做一次线性 RGBA→BGRA 通道重排（与 `gpui` 内部一致：`pixel.swap(0, 2)`，单遍写入 `RgbaImage::from_raw(w, h, bgra)` → `RenderImage::new(vec![Frame::new(buf)])`）；
     - 若有旋转/翻转，先通过 `rv-core` / 注入回调或像素缓冲完成几何变换，再单遍转 BGRA，并按 `(LoadId, ImageTransform)` 缓存 `Arc<RenderImage>`，确保拖拽/缩放/重绘期间 **零重复像素变换**。
   - **性能注意（守住 T-03 ≤ 1000ms）**：24MP（6000×4000）RGBA→BGRA 逐像素 swap 在 release 模式下为纯线性内存遍历（~96MB，约 10–25ms），但必须在切片 3 落地后通过 `s2-acceptance.ps1` 实测 T-03 中位与最差耗时确认无退化。

2. **后台解码与有界并发（消除 UI 主线程阻塞）**
   - 在 `rv-app` / `rv-ui` 装配轻量后台解码执行器：
     - 使用**单工作槽 / 最新覆盖（latest-wins）有界队列**（容量 1，新 `LoadId` 到达时直接覆盖尚未开始执行的旧请求，天然防背压与内存雪崩）。
     - 切图连按 10 次时，中间 9 张未开始解码的图自动跳过，只解码最新那张；若正在解码旧图，完成后因 `LoadId` 过期被 `ViewerSession::on_decoded` 静默丢弃。
     - `render()` 严格保持**纯读取 + 提交绘制**：不再在 `render()` 里做解码、读盘或无条件调用 `window.set_window_title`（标题仅在 `ViewSnapshot` 标题变化时更新）。

---

## 4. 3 个真实 Seam 的长期演进映射

> **版本与历史口径（2026-12-27）**：`v0.0.1`–`v0.2.0` 行保留早期架构演进设想（其中 `v0.2.0` 的 LibRaw shim 后续拆至 `v0.2.1`/`v0.2.3` 的 `rv-codec-host`）；`v0.3.0` 起按实际交付与 2026-12-27 方案 A 排期更新。完整排期、Backlog 映射与按需池以 [roadmap.md](./roadmap.md) 为唯一真相源。

| 阶段 | Seam 1：解码端口 (`ImageDecoder`) | Seam 2：列表来源 (`DocumentList`) | Seam 3：视口呈现 (`rv-ui`) |
|:---|:---|:---|:---|
| **v0.0.1 MVP** | `rv-image` 5 格式同步/单后台线程 | 本地一层目录 `collect_images` → `from_paths` | `RvViewportLite`（GPUI `RenderImage`） |
| **v0.1.0 日常可用** | 扩展 10 格式 + 动画帧 + 预取线程池 | 增加多窗口 / 书签 / 排序策略 | 替换为 `wgpu/D3D12` 子 HWND 视口（`rv-core` 零改动） |
| **v0.2.0 多格式** | `CodecRegistry` + C ABI FFI + LibRaw shim | 保持 `from_paths` 不变 | 大图 tile 金字塔 + LRU 缓存 |
| **v0.3.0 色彩/HDR（实际交付，2026-12-26）** | `DecodedImage` 采用单一 `PixelBuffer::{Rgba8, Rgba16F}` + `ColorInfo`（ICC/cICP）；`moxcms 0.8.2` 色彩管理（`Off`/`sRGB`/`Monitor`，4 MiB 上限/fail-closed sRGB） | `ViewSnapshot` 收敛、`navigation.rs` 拆分（`natural_sort`/`spread`）、`FileNavigator` `gpui::uniform_list` 虚拟滚动、4 弹窗懒加载子 `Entity` | `wgpu` 线性 `Rgba16Float` WGSL 管线（BT.2408/Reinhard/Clip HDR→SDR 映射），输出 SDR；`Image`/`Zoom` 面板；原生 HDR10 上屏改排 `v0.5.0` |
| **v0.4.0 日常文件操作、剪贴板与幻灯片** | 复用现有解码与滤镜管线，不改 `ImageDecoder`；`Ctrl+Alt+S` 另存当前可见图复用已解码/渲染结果 | 本地路径 `DocumentId`/文件操作与幻灯片状态扩展（`BL-030`） | 应用内右键快捷栏、剪贴板复制/粘贴、重命名、资源管理器定位、外部编辑器 `Ctrl+E`；`Slideshow` 定时/停止/重复/随机/翻页特效；经典右键 `RookieView >` 增量（`BL-036`） |
| **v0.5.0 原生 HDR10/PQ 上屏与色彩闭环** | 复用 `PixelBuffer::Rgba16F`/`ColorInfo`；评估 Ultra HDR Gain Map 及透明通道背景/独立 R/G/B 通道的色彩与像素路径 | 扩展 HDR/色彩设置（`HDR Settings`、透明通道开关、独立通道）与会话状态 | `NativeHdrPresenter: ViewportPresenter`（DXGI HDR10/PQ 或 scRGB 交换链 + `DisplayConfig`/`DXGIOutput6` 探测）+ `HDR Settings` 面板 + `BL-067`/`BL-068` 性能与缓存治理 |
| **v0.6.0 压缩包直看与高级排序** | 解码输入由 `Path` 泛化为 `EntrySource`（内置纯 Rust 宽松许可 ZIP/CBZ/7Z/CB7/TAR 流，含加密/嵌套；RAR/CBR 按方案 1 可选调用用户本机 `7-Zip`/`WinRAR` 只读独立进程管道，零随包非自由库） | `DocumentId` 扩展为本地路径或 `(ArchivePath, EntryKey)`；`Sort` 压缩包/文件夹切换与 Explorer 顺序（`BL-029` ②） | 直接浏览压缩包条目并复用查看/缩略图管线；压缩包格式关联增量（`BL-035`） |
| **v0.7.0 Webtoon 漫画模式与阅读/窗口增强** | 复用图像/动画解码与元数据探测（AI Prompt/动画信息） | 纵向流视图/书签管理与文件夹同步监听（刷新 `DocumentList`）；双页封面页状态 | `Webtoon` 纵向阅读 + 右下角悬浮 Minimap（`BL-029` ①）、双页封面页 `Shift+S`、拉伸小图、窗口边框/尺寸控制、书签管理器 `F3`、AI Prompt/动画信息 |
| **v0.8.0 批量图像转换器与 CLI 流水线** | 直接复用 `rv-image` 与 `rv-core`（零 `rv-ui`/GPUI 依赖），批量转换管线复用既有解码/滤镜 | 批处理文件列表（`BL-031`） | 独立 `Image Conversion` 窗口（队列、旋转/缩放、棋盘格实时预览与预估体积）+ 无头 CLI 批量流水线 + 经典右键转换入口（`BL-036` 增量） |
| **v0.9.0 Windows 深度 Shell 集成、壁纸与打印** | 复用 `rv-image` 解码与缩略图路径，不改 `ImageDecoder` 契约 | 不改变 `DocumentList` 主模型；Shell 集成与打印通过独立适配层接入 | `BL-036` Stage 2：`rv_shell.dll` COM（`IThumbnailProvider`、Win11 顶层 `IExplorerCommand`、MSIX Sparse Package 签名评估）；`BL-032` 壁纸与独立 `Print` 预览弹窗 |
| **v0.10.0 完整设置中心、Linux 桌面正式化与 RC 加固** | 不改变解码 Seam；收口 `BL-009` 持续/CI fuzz、`BL-042` 未维护依赖替换/薄封装、`BL-058`/`BL-005`/`BL-069` 性能与门禁 | 完整 `Configuration` 11–12 页签（`BL-033`/`BL-035`/`BL-036`：`Association`/`Context Menu` 开关、单实例、窗口吸附、边界行为、快捷键/鼠标自定义等） | Linux 桌面正式化（`BL-004`/`BL-024`/`BL-025`：`.deb/AppImage` 分发、窗口置顶、全量 K3 验收）+ RC 加固冻结 |
| **v1.0.0 BandiView v8.06 全功能等价稳定版（GA）** | 冻结 `ImageDecoder` 等公共契约 | 冻结 `DocumentList`/`DocumentId` 与配置 schema 公共契约 | 冻结视口/交互契约并发布 GA，`1.0.0` 起承诺公共契约稳定 |

---

## 5. Rust 工程不变式（结合项目特点与 Apollo 最佳实践）

1. **边界先行校验（Boundary-First Validation）**：所有外部输入（CLI 参数、拖放路径、文件字节、尺寸头、滚轮 `NaN`/`Inf`、越界索引）必须在模块入口拦截并返回结构化 `ImageError` 或 no-op，严禁在校验前污染内部状态；函数参数优先借用切片（`&Path`、`&str`、`&[u8]`），小 `Copy` 类型（≤24 字节，如 `ImageTransform`、`LoadId`）按值传递。
2. **所有权与零冗余拷贝（Minimal Allocations for Large Buffers）**：24MP 图像 RGBA8 达 ~96 MiB；解码结果使用 `Arc<DecodedImage>` 共享，状态快照 `ViewSnapshot<'a>` 返回借用而非 clone 像素，避免无意 `.clone()` 触发百兆内存尖峰（守住 512 MiB WorkingSet 目标）。
3. **有界并发与显式取消（Bounded Concurrency）**：后台解码队列严格有界（最新请求覆盖旧请求），结合 `LoadId` 代际号与未来 `Arc<AtomicBool>` 取消信号，严禁无界 `spawn` 线程或无上限预取。
4. **错误分层与生产代码零裸 `unwrap`/`expect`**：
   - 库 crate（`rv-core`、`rv-image`、`rv-ui`）只暴露强类型枚举错误（`rv-core` 当前零依赖手写 `Display`/`Error`，后续错误树扩张时统一用 `thiserror`；严禁在库边界使用 `anyhow` 或 `Box<dyn Error>`）；`anyhow` 若需引入仅限 `rv-app` binary 顶层。
   - 生产代码禁用裸 `unwrap()`/`expect()`（仅测试与断言允许），改用 `?`、`let ... else` 或 `ok_or_else`；第三方解码器与 FFI 边界一律 `catch_unwind`，错误全部转为 `ImageError`。
5. **类型安全收窄非法状态（区分 Enum 与 Type-State 边界）**：
   - 运行期动态切换的会话态采用 **`enum LoadState::{Empty, Loading(LoadId), Ready(Arc<DecodedImage>), Failed(ImageError)}`** 替代 4 个分散字段的隐式组合（不强上 Type-State 泛型，避免运行期状态机过度复杂；同时以 `Arc` 保持各变体尺寸均衡，避免触发 `large_enum_variant`）。
   - 仅对编译期强顺序约束的构建器/协议对象（如未来解码请求构建器或渲染管线初始化）按需采用 Type-State Pattern。
6. **Workspace 统一 Lints 与 `#[expect]` 纪律**：
   - 在根 `Cargo.toml` 集中配置 `[workspace.lints.rust]` 与 `[workspace.lints.clippy]`（各 crate 继承 `[lints] workspace = true`），重点开启：`redundant_clone`、`large_enum_variant`、`needless_collect`、`clone_on_copy`、`unwrap_used`（生产代码）；CI/本地校验使用 `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`。
   - 局部豁免统一使用 **`#[expect(clippy::..., reason = "...")]`** 替代 `#[allow(...)]`（当豁免不再成立时编译器自动告警，防止遗留死标注）。
   - 公共库 API 补齐 `///` 文档注释（含 `# Errors` 与可执行 doc-test 示例），对跨版本演进的公共枚举评估加注 `#[non_exhaustive]`。

---

## 6. 防范“TDD 测试击穿功能建设”的测试架构规范

### 6.1 测试金字塔配比与运行预算

| 层级 | 目标占比 | 位置与内容 | 速度预算 | 触发时机 |
|:---:|:---:|:---|:---:|:---|
| **L1 纯逻辑单测** | **≥80%** | `rv-core`（`ViewerSession`、`DocumentList`、`ViewportState`、`ImageTransform`）+ `rv-image` 快速格式/EXIF/坏输入单测 | 全量 **< 2s** | 每次 TDD 红-绿-重构循环 |
| **L2 无头集成 & 契约测试** | **~15%** | 真实 `rv-image` + 真实 fixture 驱动 `ViewerSession` 端到端闭环；表驱动 `Decoder Contract Suite`；64MiB 大内存/全前缀截断压力测试（可拆至独立测试目标） | 全量 **< 10s** | 提交前 / CI 必跑 |
| **L3 真实进程 GUI 冒烟** | **≤5%** | 收敛为 **1 套共享 PowerShell 公共 harness**，仅验证：启动建窗、首帧出图 + T-03 计时、关键键鼠能达 GPUI、进程无残留退出 | 30–60s | 阶段收口 / 发版前 |

### 6.2 5 条反“测试击穿”铁律

1. **测契约与不变量，不测实现细节**：断言“以 `(cx, cy)` 缩放后图像锚点坐标不变”、“旋转 4 次回归恒等”、“乱序返回的旧 `LoadId` 不覆盖新图”，而不是断言私有字段、日志正则或标题标点。**深模块行为测试优先放在 `tests/` 外部集成测试目录**，借 Rust 可见性规则在编译期物理阻断测试穿透私有实现；**内部重构导致测试失败但外部行为未变时，删除或重写该脆弱测试。**
2. **替换而非叠加（Replace, Don't Layer）**：高层 `ViewerSession` 覆盖了组合行为后，及时清理底层已被覆盖的重复/双轨浅层测试，保持测试集精干。
3. **表驱动契约测试套件 + 可读性优先**：新增图片格式或压缩包类型时，只向契约表注册正例/坏例 fixture，禁止复制粘贴测试文件。单个测试聚焦**单一行为**、按 `mod <unit>` 分组并采用可读命名（`should_<behavior>_when_<state>`）；**共享 setup helper，不把断言藏进抽象函数**；模式匹配断言优先使用 Rust 1.96+ 原生稳定的 `std::assert_matches::assert_matches!`（当前工具链 1.100.1 已支持），失败时自动输出实际值。
4. **快慢测试物理隔离**：把分配 64MiB 内存、逐字节截断穷举等重型测试放到独立集成测试文件（如 `stress_limits.rs`），保证日常 TDD `cargo test --lib` 始终秒级返回。
5. **组合根防旁路门禁**：任何模块必须接入真实主链路并通过 L2 集成测试才计入 DONE，不允许再出现“纯模块单测绿了但主程序未调用”的空心交付。

---

## 7. 从现状到方案 A 的渐进重构切片计划

每个切片均保证 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿，且不破坏已通过验收的 S2/S3 功能：

| 切片 | 目标 | 主要改动 | 验收门禁 |
|:---:|:---|:---|:---|
| **Slice 1** | 领域归位、Lints 门禁与死代码清理 | 根 `Cargo.toml` 启用 `[workspace.lints]`（`redundant_clone` / `large_enum_variant` / `needless_collect` 等）并把 `#[allow]` 改为 `#[expect]`；`ViewportState` / 纯 `ImageTransform` / `DecodedImage` 迁入 `rv-core`；`DocumentList::from_paths` 纯内存化并移除 `title()`；`transform_rgba8` 迁入 `rv-image`；删除 `ViewTransform` / `is_supported` / 冗余缩放函数 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 与 `cargo test --workspace` 全绿；`rv-core` 保持零外部依赖 |
| **Slice 2** | `Command` + `ViewerSession`（TDD） | 先写测试再实现：`Command`、`Effect`、`LoadState` 枚举状态机、`LoadId` 异步乱序防串图、切图重置、旋转与视口联动、坏图恢复；补 L2 无头真实解码集成测试 | 新增 `rv-core` 会话单测 + L2 无头集成测试全绿（< 2s） |
| **Slice 3** | 隔离 GPUI + 接通 `rv-image` 单一入口 | 将 GPUI 视图与 `RvViewportLite`（`RGBA8 → BGRA RenderImage` + 有界后台解码线程）迁入 `rv-ui`；删 `rv-app` 里的 `Image::to_image_data` 旁路与 `image_format_for`；`rv-app` 瘦身为组合根 | `local-check.ps1` 全绿；重跑 `s2-acceptance.ps1` + `s3-acceptance.ps1` **4/4 PASS 且实测 T-03 ≤ 1000ms** |
| **Slice 4** | 护栏固化与交接 E-05 | 抽取 `scripts/qa/` 公共函数库止住脚本膨胀；同步更新 `docs/project/README.md`、计划 Active Checkpoint、`docs/SHA256SUMS.txt`；随后在稳固骨架上顺滑落地 E-05（旋转/翻转 UI、Ctrl+O、拖放） | 断链校验通过；进入 E-05 开发 |
