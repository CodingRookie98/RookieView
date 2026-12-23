# RookieView 模块划分、接口重构与 UI 资源生命周期深度评估报告

> **文档控制**
> - **评估日期**: 2026-12-23
> - **评估基线**: Workspace `v0.2.1`（5-Crate 架构：`rv-core` / `rv-image` / `rv-render` / `rv-ui` / `rv-app`；`gpui = 0.3.0`、`wgpu = 31.0.1`、`image = 0.25.10`）
> - **关联基线文档**: [架构设计文档（方案 A）](../project/architecture.md) · [ADR-0004](../project/decisions/0004-architecture-and-testing-guardrails.md) · [ADR-0005](../project/decisions/0005-v0.1.0-render-update-installer-arch.md) · [ADR-0010](../project/decisions/0010-v0.2.0-codecs-safety-metadata-thumbnails.md) · [工程规范手册](../project/engineering-playbook.md)
> - **评估方法**: 静态代码规模与依赖拓扑扫描 + 深模块（Deep Module / Seam / Depth / Locality）接口审计 + GPUI 0.3.0 源码级资源生命周期核验（已逐一对照本地 `gpui-0.3.0` 源码）。

---

## 1. 执行摘要与健康度总评

### 1.1 代码库规模基线

截至 `v0.2.1`，主工作区（不含 `vendor/rav1d` 与 `fuzz/`）共包含 **111 个生产源文件（34,823 行）** 及 **14,716 行外部集成测试代码**：

| Crate | `src/` 文件数 | `src/` 行数 | 占比 | 外部 `tests/` 行数 | 最大单文件（行数） | 依赖边界健康度 |
| :--- | :---: | :---: | :---: | :---: | :--- | :--- |
| `rv-core` | 15 | 4,686 | 13.5% | 3,576 | `navigation.rs` (934) | 🟢 极佳（零第三方依赖，纯 `std`） |
| `rv-image` | 18 | 5,128 | 14.7% | 4,683 | `thumbnail.rs` (683) | 🟢 良好（零 UI/GPUI 依赖） |
| `rv-render` | 7 | 1,847 | 5.3% | 695 | `wgpu_engine.rs` (622) | 🟢 极佳（仅 `rv-core` + `wgpu` + `bytemuck`） |
| `rv-ui` | 44 | 15,276 | **43.9%** | 4,381 | `dialogs/settings.rs` (939) | 🟡 承压（入口过胖、存在同步磁盘 I/O 与 `unsafe` 渗漏） |
| `rv-app` | 27 | 7,886 | 22.6% | 1,381 | `persistence/store.rs` (928) | 🟢 良好（组合根清晰，局部大文件可拆） |
| **合计** | **111** | **34,823** | **100%** | **14,716** | 全仓 ≤ 1,000 行 | 宏观边界稳健，微观进入重构窗口期 |

### 1.2 核心结论

1. **宏观 5-Crate 拓扑非常稳健，无需推倒或增拆新 crate**：`ADR-0004` / `ADR-0005` 确立的依赖红线（`rv-core` 纯 `std`、`rv-render` 零 UI/平台依赖、`rv-ui` 与 `rv-image` 互不依赖、生产图零 `tokio`）目前全部守住。**不建议**当前拆出 `rv-updater`、`rv-i18n` 等新 crate（只会增加跨 crate 胶水成本）；仅在未来出现独立进程/构建产物边界时新增（如 `v0.2.2` 的 `rv-codec-host` 子进程、`v0.7.0` 的 `rv_shell` COM DLL）。
2. **模块与接口重构的主要收益在 `rv-ui` 与 `rv-core` 内部**：
   - `ViewerShell` 已膨胀至 **~60 个字段**，`ShellConfig` 暴露 **30 个字段（含 11 个独立闭包类型别名）**，属于典型的“浅接口/回调袋（callback soup）”问题；
   - `rv-ui` 中混入了**同步文件复制/移动、目录遍历、`unsafe ShellExecuteW` 以及仅为一段内嵌 JSON 引入的 `serde`/`serde_json`**；
   - 多个弹窗重复实现按钮/复选框辅助函数，`dialogs/settings.rs`（939 行）在迎接 `v0.8.0` 更多页签前已逼近 1,000 行红线。
3. **UI 资源生命周期呈现“懒加载做得较好、缓存复用与按需释放存在明显缺口”**：
   - **已做好的部分**：所有模态框与顶栏面板均按需渲染、后台 `PrefetchPool` / `ThumbnailPool` 用 `OnceLock` 延迟创建、`WgpuGpuContext` 延迟到首帧后再异步初始化、主图渲染通过 `SurfaceRenderKey` 记忆化且切图时正确调用 `window.drop_image` 与 `evict_image`。
   - **最紧迫的缺陷（P0）**：文件导航器缩略图胶片条（`file_navigator_strip.rs:183-240`）在**每次 `render()` 时都重新复制字节、转 BGRA 并构造新 `RenderImage`**（每次分配全新 `ImageId`），导致鼠标悬停/重绘期间持续向 GPUI 纹理图集重新上传 8 张纹理，且从未复用句柄或显式 `window.drop_image`。
   - **其他高价值缺口（P1–P2）**：缩略图 120ms 轮询在全部就绪后永动空转；`FileNavigator` 未接入 GPUI 0.3.0 内置的 `uniform_list` 虚拟滚动；重型弹窗未拆成懒创建/关闭即 Drop 的子 `Entity`；关闭导航器、空屏或最小化时，后台池（64 MiB + 128 MiB）与 4K 离屏 `OffscreenTarget`（~66 MiB）缺乏主动回收接口。

### 1.3 建议行动项优先级总览

| 编号 | 优先级 | 维度 | 主题 | 预期收益 | 改动风险 | 建议窗口 |
| :--- | :---: | :--- | :--- | :--- | :---: | :--- |
| **U1** | **P0** | UI 资源 | 缓存缩略图胶片条 `Arc<RenderImage>` 并显式 `window.drop_image` | 消除导航器重绘时的纹理图集反复上传与 CPU 拷贝 | 低 | 立即可做（Wave A） |
| **U2** | **P1** | UI 资源 | 缩略图 120ms 轮询就绪即停（或改事件唤醒） | 消除导航器开启后的无意义主线程周期唤醒 | 低 | Wave A |
| **R2** | **P1** | 模块边界 | 将同步磁盘 I/O 与 `unsafe ShellExecuteW` 迁出 `rv-ui` 并异步化 | 消除大文件复制/切目录卡死 UI；`rv-ui` 回归 0 `unsafe` | 中 | Wave A/B |
| **R1** | **P1** | 接口深度 | 将 `ShellConfig` 11 个回调收敛为 3 个内聚 Seam Trait + `ViewerShell` 子状态分组 | 大幅缩小 `rv-ui ↔ rv-app` 接缝面，降低后续功能接线成本 | 中 | Wave B |
| **R3** | **P1** | 模块内聚 | 抽取 `rv-ui/src/widgets/` 公共原语并拆分 `dialogs/settings/` 目录 | 消除按钮/复选框三处重复；为 `v0.8.0` 12 页签设置腾出结构空间 | 低 | Wave B |
| **U3** | **P1** | GPUI 实践 | `FileNavigator` List/Grid 迁移至 GPUI `uniform_list` 真虚拟滚动 | 支持万级图片文件夹平滑滚轮浏览且保持 O(可见行) 内存 | 中 | Wave C（`v0.2.2`） |
| **U4** | **P1** | GPUI 实践 | 重型弹窗（Settings / FileNavigator / MetaInfo）改为懒创建子 `Entity` | 弹窗关闭即彻底 Drop 状态；弹窗交互不再触发整个 `ViewerShell` 重绘 | 中 | Wave C（`v0.2.2`–`v0.3.0`） |
| **U5** | **P2** | 内存回收 | 为 `ThumbnailPool` / `PrefetchPool` / `ViewportRenderSession::target` 增设 `trim`/`release` | 降低闲置、关弹窗与空屏时的常驻 RAM/VRAM（最高回收 ~250 MiB） | 低 | Wave C |
| **R4** | **P2** | 接口深度 | 治理 `ViewSnapshot`（56 字段）与 `Command`（58 变体）的平面膨胀 | 避免未来向 250 条 `CMD_*` 演进时快照与分发样板失控 | 中 | `v0.3.0` 前 |
| **R5** | **P2** | 代码整洁 | 零拷贝 `ThumbnailImage`、复用有界 LRU 骨架、删未接线旧 API、拆 `store.rs` | 减少跨层拷贝与维护重复 | 低 | 随相关迭代顺手清理 |

---

## 2. 第一部分：模块划分与接口重构评估

本节采用**深模块（Deep Module）**与**接缝（Seam）**视角评估现状：好的模块应当具备**小而稳定的接口（Interface）**与**高内聚的深实现（Implementation）**，避免透传包装与接口面爆炸。

### 2.1 当前 5-Crate 拓扑与边界评估

```mermaid
flowchart TD
    APP["rv-app (7.9k LOC · 组合根 / 平台 / 持久化 / 更新器)"]
    UI["rv-ui (15.3k LOC · GPUI 适配 / Chrome / Dialogs / i18n)"]
    IMG["rv-image (5.1k LOC · 解码注册表 / EXIF / 预取池 / 缩略图池)"]
    REN["rv-render (1.8k LOC · wgpu 31 瓦片金字塔离屏渲染)"]
    CORE["rv-core (4.7k LOC · 纯 std 领域模型与状态机)"]

    APP --> UI
    APP --> IMG
    APP --> REN
    APP --> CORE
    UI --> CORE
    IMG --> CORE
    REN --> CORE
```

- **结论**：5-Crate 划分与 `ADR-0004` / `ADR-0005` 高度一致。**现阶段不应继续拆 crate**：
  - `rv-app/src/updater/*`（~2.7k 行）与 `persistence/*`（~0.9k 行）仅被 `rv-app` 消费，没有第二个调用方或独立发布需求，保持为 `rv-app` 内部模块即可；
  - `rv-ui/src/i18n/*` 仅被 `rv-ui` 消费，且 `rv-core` 明确禁止耦合 UI 展示文案，留在 `rv-ui` 内部最自然。

### 2.2 六大高价值模块与接口重构机会

#### R1 [P1]：`ViewerShell` 与 `ShellConfig` 回调袋（Callback Soup）收敛

- **现状证据**：
  - `crates/rv-ui/src/shell.rs:64-131`：`ViewerShell` 结构体平铺了 **59 个字段**，混合了会话、渲染状态、9 个异步 `Option<Task<()>>` 句柄、6 个 generation 计数器、更新状态锁、持久化回调、窗口控制回调与指针拖拽态。
  - `crates/rv-ui/src/shell_effects_types.rs:259-292`：`ShellConfig` 有 **30 个 `pub` 字段**，仅函数指针/闭包类型别名就定义了 **11 个**（`UpdateCheckerFn`、`StartUpdateDownloadFn`、`ApplyUpdateFn`、`RestartAppFn`、`PersistConfigFn`、`PersistBookmarksFn`、`DeleteFileFn`、`OpenLogsDirFn`、`SpawnWindowFn`、`SetAlwaysOnTopFn`、`ToggleMaximizeFn`），每次 `rv-app/src/main.rs:274-305` 构造窗口都要逐一装配 30 个字段。
- **问题诊断**：
  - 这是一个典型的**浅接缝（Wide/Shallow Interface）**：随着 `v0.3.0`（ICC/HDR 设置）、`v0.5.0`（剪贴板图片/重命名/外部编辑器）、`v0.7.0`（打印/设壁纸）的推进，如果继续沿用“每增一个 OS 能力就往 `ShellConfig` 加一个 `Option<Arc<dyn Fn(...)>>`”，`ShellConfig` 很快会突破 50 个字段，测试构造和阅读成本都会线性恶化。
- **重构建议（将 17 个零散注入项收拢为 3 个深 Seam Trait）**：
  1. **`MediaPipelinePorts`（结构体或 Trait）**：聚合 `decoder`、`transformer`、`prefetch_pool`、`thumbnail_pool`、`metadata_extractor`、`animation_opener`；
  2. **`HostPlatform` Trait（统一所有 OS/持久化副作用）**：合并 `persist_config`、`persist_bookmarks`、`delete_file`、`open_logs_dir`、`reveal_in_file_manager`、`open_external_target`、`copy_file`、`move_file`、`set_always_on_top`、`toggle_maximize`、`spawn_window`，并提供一个默认空实现 `NoopHostPlatform` 供 `rv-ui` 无头单测复用；
  3. **`UpdateService` Trait**：合并 `check_updates`、`start_download`、`apply_update`、`restart_app` 与 `auto_apply_on_exit` 判断（`rv-ui` 无需再直接感知 `ExitAutoApplyGate` 与 `Mutex<Option<UpdateInfo>>` 内部同步原语）；
  4. **`ViewerShell` 内部状态分组**：将 59 个平铺字段拆成 4 个私有子结构体——`RenderCoordinator`（`presenter` / `surface_poller` / `last_render_key` / `is_interacting` / `settle_task`）、`MediaJobTracker`（decode / metadata / anim / thumbnail tasks & generations）、`UpdateCoordinator`（update tasks / cancel / ready state）、`PointerInteraction`（`dragging` / `last_pointer` / `pointer_down_pos`）。

#### R2 [P1]：清除 `rv-ui` 的跨层渗漏（同步 I/O、`unsafe` FFI 与 `serde` 依赖）

- **现状证据**：
  1. **UI 线程同步阻塞 I/O**：
     - `crates/rv-ui/src/shell_actions.rs:295, 309`：`copy_file_to_dest_dir` 在 UI 线程直接调用 `std::fs::create_dir_all` + `std::fs::copy(src, &target)`，复制几十 MB 的 PSD/TIFF/RAW 或写入慢速 U 盘/网络盘时会直接冻结整个 GPUI 主线程；
     - `crates/rv-ui/src/shell_actions.rs:344` + `shell_file_ops.rs:81-155`：`move_file_to_dest_dir` 在跨磁盘分区移动时会同步执行逐块读写复制；
     - `crates/rv-ui/src/shell_actions.rs:622-660`：`find_sibling_image_folder` 在 UI 线程同步扫描父级全部兄弟目录并对每个候选目录调用 `rv_core::collect_images`；
     - `crates/rv-ui/src/dialogs/group_labels.rs:225`：`scan_paired_dirs` 在 `rv-ui/dialogs/` 中直接调用 `std::fs::read_dir`（虽然主路径已在 `shell_thumbnails.rs` 丢进后台线程，但 `companions_with_fallback` 仍可能触发单目录同步回退）。
  2. **平台原生 FFI 渗漏进 `rv-ui`**：
     - `crates/rv-ui/src/shell_actions.rs:677-717` 内联了 `#[link(name = "shell32")] unsafe extern "system" { fn ShellExecuteW(...) }` 以及 `explorer.exe` / `xdg-open` 启动逻辑。这导致全仓 `rv-ui` 唯一 2 处 `unsafe` 出现在这里，且与 `delete_file` / `open_logs_dir` 放在 `rv-app::platform` 的分层决策不一致。
  3. **多余的 `serde` / `serde_json` 依赖**：
     - `crates/rv-ui/Cargo.toml:15-16` 引入了 `serde` + `serde_json`，全 crate 仅有一处使用（`crates/rv-ui/src/dialogs/update.rs:13, 64` 解析内嵌的 `release-notes/v0.2.1.json`）。
- **重构建议**：
  - 将 `ShellExecuteW`、`reveal_in_file_manager`、`open_directory_in_os`、`move_file_without_overwrite` 全部收口到 `rv-app/src/platform/`，通过 `R1` 的 `HostPlatform` Seam 暴露给 `rv-ui`；
  - 将 `copy_file`、`move_file` 与 `find_sibling_image_folder` 移入 `cx.background_executor().spawn(...)` 异步执行，完成后通过 `WeakEntity::update` 回填 Toast / 刷新列表；
  - 将 `EMBEDDED_RELEASE_NOTES_JSON` 解析上移至 `rv-app`（启动时延迟提供 `Option<UpdateNotes>`），移除 `rv-ui` 对 `serde` / `serde_json` 的依赖，同时让 `rv-ui` 可开启 `#![forbid(unsafe_code)]`。

#### R3 [P1]：抽取 `rv-ui/src/widgets/` 公共原语并拆分 `dialogs/settings.rs`

- **现状证据**：
  - 按钮/图标按钮/复选框辅助函数在至少 3 个模块重复定义，风格细节（边框、padding、hover、事件冒泡拦截）已有轻微漂移：
    - `crates/rv-ui/src/chrome/mod.rs:132, 174`：`action_button`、`icon_action_button`；
    - `crates/rv-ui/src/dialogs/file_navigator.rs:102, 144`：`action_button`、`icon_action_button`；
    - `crates/rv-ui/src/dialogs/settings.rs:84, 132, 177`：`option_button`、`icon_button`、`checkbox_row`。
  - `crates/rv-ui/src/dialogs/settings.rs` 已达 **939 行**（全项目最大生产文件，距 1,000 行规范红线仅差 61 行），而 `RESERVED_SETTINGS_SLOTS` 已预留了 5 个后续版本页签（解码 / 色彩与 HDR / 文件关联 / 右键菜单 / 快捷键）。
  - 同理，`crates/rv-ui/src/chrome/menubar.rs`（697 行）、`dialogs/file_navigator.rs`（700 行）、`dialogs/update.rs`（688 行）也已偏重。
- **重构建议**：
  - 新建 `crates/rv-ui/src/widgets/`，沉淀 4 个无业务耦合的纯视觉原语模块：`button.rs`（统一主/次/激活/图标按钮）、`checkbox.rs`、`modal_frame.rs`（统一半透明遮罩、点击外部关闭、标题栏 + 关闭按钮 + 响应式宽高压限）、`section.rs`；
  - 将 `dialogs/settings.rs` + `dialogs/settings_view_input.rs` 规整为目录模块 `dialogs/settings/{mod.rs, general.rs, view_input.rs, photo_folders.rs, updates.rs, diagnostics.rs}`，与 `SETTINGS_SECTIONS` 注册表一一对应。

#### R4 [P2]：`rv-core` 宽面模型治理（`ViewSnapshot` / `Command` / `navigation.rs`）

- **现状证据**：
  - `crates/rv-core/src/snapshot.rs:76-196`：`ViewSnapshot<'a>` 包含 **56 个平铺公开字段**，其中 18 个字段直接复制/引用自 `AppConfig`（`fit_policy`、`stretch_small`、`resample_filter`、`nav_boundary`、`input_profile`、`esc_action`、`gpu_tile_budget_mib`、`prefetch_budget_mib`、`language`、`theme`、`update_channel`、`update_mode`、`update_manifest_url`、`last_seen_version`、`skipped_version`、`debug_log`、`delete_mode`、`confirm_delete_to_trash`、`group_paired_files`）。每次在 `AppConfig` 加一个配置项，都要同步改 `settings.rs`、`snapshot.rs`、`session.rs::snapshot()`、`store.rs` DTO 等多处。
  - `crates/rv-core/src/command.rs:16-184`：`Command` 已有 **58 个扁平变体**，向 BandiView v8.06 基线演进时预计会扩至 120–250 条命令；`session.rs`（609 行）+ `session_aux.rs`（497 行）已合计 1,106 行。
  - `crates/rv-core/src/navigation.rs` 达 **934 行**，混杂了自然排序算法、目录遍历适配器、排序条目构建、双页 spread 索引计算与 `DocumentList` 核心数据结构。
- **重构建议**：
  - `ViewSnapshot<'a>` 直接暴露 `pub config: &'a AppConfig` 与 `pub chrome: ChromeFlags`（或按 `document` / `spread` / `playback` / `config` 分组），将顶层字段从 56 个缩减至 ~15 个；
  - `session.rs` 按子域将 `dispatch` 拆分到私有文件（`session/nav.rs`、`session/view.rs`、`session/settings.rs`、`session/update.rs`）；待命令数突破 ~80 时再按子枚举分组（避免过早破坏大量现有测试签名）；
  - `navigation.rs` 拆出 `natural_sort.rs`（纯字符串比较）与 `spread.rs`（单/双页 spread 分组逻辑），使 `DocumentList` 本体回落至 ~450 行。

#### R5 [P2]：`rv-image`、`rv-render`、`rv-app` 局部接口收口

1. **消除缩略图跨层缓冲拷贝**：`crates/rv-image/src/thumbnail.rs:40` 的 `ThumbnailImage::rgba8` 当前为 `Vec<u8>`，导致 `crates/rv-app/src/thumbnail_provider.rs:70, 84` 每次 `get_if_ready`/`get_outcome` 都要执行 `Arc::from(thumbnail.rgba8.as_slice())` 复制整张缩略图字节。将 `ThumbnailImage::rgba8` 改为 `Arc<[u8]>` 后，`rv-app` 适配器只需 `Arc::clone` 即可零拷贝转交 `rv-ui`。
2. **复用 `rv-image` 有界 LRU 队列骨架**：`rv-image/src/prefetch.rs`（444 行）与 `thumbnail.rs`（683 行）各自维护一套 `VecDeque<CacheEntry>` + `cached_bytes` + `budget_bytes` + `FileStamp` 失效逻辑（且目前 `lru.iter().position(...)` 是线性查找）。可抽取私有 `BoundedStampLru<V>`，同时**严格保持两个池拥有独立线程池与内存预算**（绝不合并线程，保护 `T-03` 首帧）。
3. **清理 `rv-render` 废弃接口**：`crates/rv-render/src/wgpu_engine.rs:344-376` 的 `render_viewport` 已被源码注释明确标注为“未接线的旧 API，默认灰色清屏”，可在 `v0.3.0` 前直接清理或迁至测试辅助模块，减少公开 API 噪音。
4. **拆分 `rv-app/src/persistence/store.rs`（928 行）**：将 Serde DTO（`AppConfigDto`、`BookmarkEntryDto` 及自定义反序列化）拆入同目录 `dto.rs`，使 `store.rs` 专注原子落盘、锁序与故障备份逻辑。

#### R6：明确不做的事（防过度设计红线）

- **不拆分更多 Workspace Crate**：当前 5-Crate 边界清晰、编译并行度好；盲目拆出细碎 crate 只会增加 `Cargo.toml` 与 DTO 重复翻译成本。
- **不把 `CodecRegistry` 改成动态 `Vec<Box<dyn Codec>>`**：`crates/rv-image/src/codecs/mod.rs` 当前使用封闭 `match FormatKind` 静态分发，编译期穷举检查保证每新增格式不会遗漏 `decode` / `probe_header` / `supports` 分支，比动态注册表更安全；待 `v0.2.2` 引入可选进程外原生插件（`BL-047`）时，仅需在 `CodecRegistry` 末端加一个插件 fallback 槽位即可。

---

## 3. 第二部分：UI 懒加载、资源生命周期与技术栈最佳实践审计

### 3.1 当前资源懒加载与按需释放全景矩阵

| 资源 / 子系统 | 所在位置 | 是否懒加载（按需创建） | 不需要时是否及时释放 | 现状评级与具体发现 |
| :--- | :--- | :---: | :---: | :--- |
| **模态框 & 顶栏面板元素树** | `rv-ui/src/dialogs/mod.rs:64`<br>`rv-ui/src/chrome/mod.rs:78` | ✅ 是（仅打开时构造元素） | ✅ 元素随帧销毁；🟡 状态留在 `ShellUiState` | GPUI 即时模式天然不建隐藏树；但弹窗状态挂在全局 `ShellUiState` |
| **主图 GPUI `RenderImage`** | `rv-ui/src/presenter.rs:110-275`<br>`rv-ui/src/shell_render.rs:110-165` | ✅ 是（按 `SurfaceRenderKey` 缓存） | ✅ 是（替换/空屏时调用 `window.drop_image`） | 静态帧零重复上传；切图与空屏均正确回收旧纹理 |
| **GPU 瓦片纹理缓存（LRU）** | `rv-render/src/wgpu_engine.rs:425`<br>`rv-ui/src/shell.rs:347, 488` | ✅ 是（仅上传可见视口 tiles） | ✅ 切图调用 `evict_image(old_id)`；受 256 MiB LRU 上限约束 | 瓦片金字塔按需 mip + 视口裁剪上传，设计扎实 |
| **wgpu 全局上下文与离屏 Target** | `rv-app/src/main.rs:549-584`<br>`rv-render/src/wgpu_engine.rs:463-522` | ✅ 是（`WgpuGpuContext` 延迟到首帧后异步初始化） | ❌ **未释放**：`OffscreenTarget`（4K 纹理 + staging buffer ≈ 66 MiB）在空屏/最小化后常驻 | 缺少 `release_target()` / `trim_memory()` 接口 |
| **文件导航器缩略图胶片条 `RenderImage`** | `rv-ui/src/dialogs/file_navigator_strip.rs:183-240`<br>`rv-ui/src/shell_thumbnails.rs:95-190` | ✅ 仅开导航器时请求可见窗口 8+4 项 | ❌ **严重缺陷（P0）**：**每帧 `render()` 重建新 `RenderImage`（新 `ImageId`）且未调用 `window.drop_image`** | 鼠标悬停/任意重绘即重复拷贝 RGBA→BGRA 并向 GPUI 图集灌入新纹理 |
| **缩略图轮询任务** | `rv-ui/src/shell_thumbnails.rs:124-175` | ✅ 仅开 `FileNavigator` 时启动 | 🟡 关弹窗时通过 generation 退出；❌ **开弹窗且全就绪后仍每 120ms 永动空转** | `poll_thumbnail_frames` 恒返回 `true`，无谓唤醒主线程 |
| **后台 `ThumbnailPool`（64 MiB + 2 线程）** | `rv-app/src/thumbnail_provider.rs:14`<br>`rv-image/src/thumbnail.rs:23, 300` | ✅ 是（`OnceLock` 首次开导航器才建池） | ❌ **未回收**：关导航器仅清 UI 侧 12 帧，后台 64 MiB LRU 与 2 线程永驻进程生命周期 | `ThumbnailProvider` 缺少 `trim()` / `clear()` 接口 |
| **后台 `PrefetchPool`（128–192 MiB + 2 线程）** | `rv-app/src/main.rs:146-176`<br>`rv-image/src/prefetch.rs:14` | ✅ 是（`OnceLock` 首次请求邻图才建池） | ❌ **未主动清理**：切到无关目录、删末图回空屏或长时闲置时，旧目录大图滞留直至被新图顶出 | `NeighborPrefetcher` 缺少 `clear()` / `trim()` 接口 |
| **多帧动图流 `ActiveAnimation`** | `rv-ui/src/shell_effects_types.rs:407-489` | ✅ 是（仅 GIF/WebP/APNG 异步探测开启，单帧流式保活） | ✅ 切图/空屏调用 `clear_animation_state()` 立即丢弃流与定时任务 | 内存占用恒定为 1 帧，实现良好 |
| **同名分组扫描 `PairedIndex`** | `rv-ui/src/shell_thumbnails.rs:42-93` | ✅ 是（仅 `group_paired_files == true` 时后台扫描） | ✅ 关闭分组选项时立即 `clear()` | 已做目录集合去重与 generation 防竞态 |
| **静态资源（SVG 图标 / FTL / 发布说明 / App 图标）** | `rv-ui/src/icons.rs` · `i18n/translator.rs` · `dialogs/update.rs` · `chrome/titlebar.rs` | 🟡 `ReleaseNotes` / `app_icon` 用 `OnceLock`；SVG/FTL 编译期嵌入（体积很小） | 🟡 `Translator::new("en")` 解析并常驻**两份完全相同的 `en` `FluentBundle`** | 建议 `fallback_en` 仅在非 `en` 语言下按需构建（或设为 `Option`） |

### 3.2 五大核心缺口深度剖析（附源码依据）

#### U1 [P0 缺陷级]：缩略图胶片条每帧重建 `RenderImage`，引起 GPUI 纹理图集反复上传

- **代码定位**：`crates/rv-ui/src/dialogs/file_navigator_strip.rs:183-240`
  ```rust
  fn thumbnail_render_image(frame: &ThumbnailFrame) -> Option<std::sync::Arc<gpui::RenderImage>> {
      if !frame.is_valid() { return None; }
      let mut bytes = frame.rgba8.to_vec(); // 每帧为最多 8 个瓦片分配并拷贝内存
      crate::viewport_lite::rgba_to_bgra_in_place(&mut bytes); // 每帧 CPU 逐像素通道交换
      crate::presenter::bgra8_to_render_image(frame.width, frame.height, bytes).ok() // 新 ImageId！
  }
  ```
- **GPUI 0.3.0 底层实证**（核验自本机 Cargo 缓存 `gpui-0.3.0/src/`）：
  - `assets.rs:61-68`：`RenderImage::new(...)` 每次都会执行 `NEXT_ID.fetch_add(1, SeqCst)` 分配**全局唯一的 `ImageId`**；
  - `window.rs:1228, 1245-1330`：GPUI 0.3.0 的 `WindowImageAtlasCache` 虽然有 `MAX_INACTIVE_IMAGE_ATLAS_BYTES = 64 MiB` 的失活清理兜底（因此不会无限 OOM），但因为每次 `render()` 都塞入 8 个全新 `ImageId`，GPUI 根本无法命中已上传的纹理图集槽位——**只要用户在文件导航器里晃动鼠标触发 hover 重绘、或 120ms 轮询触发 `cx.notify()`，就会反复触发 8 次 CPU 拷贝 + 8 次 GPU 纹理上传 + 周期性图集清理与碎片化**。
- **修复方案**：
  - 在 `ViewerShell`（或未来的 `FileNavigatorView` 子 `Entity`）维护 `thumbnail_render_cache: BTreeMap<PathBuf, (usize /* Arc::as_ptr(&frame.rgba8) */, Arc<RenderImage>)>`；
  - 仅在 `ThumbnailFrame` 首次到达或指针变化（热替换）时构建一次 `Arc<RenderImage>`，渲染阶段直接 `Arc::clone` 复用同一个 `ImageId`；
  - 当路径滑出当前窗口或关闭 `FileNavigator` 时，遍历被移除的条目显式调用 `window.drop_image(old)`，让 GPUI 立即回收图集槽位（与 `GpuiFramePresenter` 保持一致纪律）。

#### U2 [P1]：缩略图 120ms 定时器在窗口已就绪后永动空转

- **代码定位**：`crates/rv-ui/src/shell_thumbnails.rs:124-175`
- **根因**：`start_thumbnail_poll_task` 启动了一个 `loop { timer(120ms).await; ... }`，`poll_thumbnail_frames` 只要模态框还是 `FileNavigator` 就固定返回 `true`——即使当前窗口 12 张缩略图早已全部 `Ready`/`Failed`，定时器依然每秒唤醒主线程 ~8.3 次（持续消耗 CPU 与电池）。
- **修复方案**：
  - **轻量修复**：在 `poll_thumbnail_frames` 内统计 `has_pending`；若 `request_range` 内全部条目都已落入 `thumbnail_frames` 或 `thumbnail_failures`，立即返回 `false` 终止轮询，仅在用户翻选触发 `refresh_thumbnail_strip` 时重新启动；
  - **彻底方案（最佳实践）**：由 `ThumbnailPool` 在解码完成时向一个轻量通知通道（或原子版本号 + 回调）发信号，UI 侧完全告别轮询。

#### U3 [P1]：`FileNavigator` 未利用 GPUI 0.3.0 内置 `uniform_list` 实现真虚拟滚动

- **代码定位**：`crates/rv-ui/src/dialogs/file_navigator.rs:23-56, 200-350`
- **现状问题**：当前通过 `compute_file_nav_window(total, selected, 40)` 静态切出以 `selected` 为中心的 40 行（或 Grid 24 格），虽然把单次渲染元素数控成了 `O(1)`，但用户**无法用鼠标滚轮平滑滚动浏览包含数千张图片的完整目录**，必须依赖键盘上下移动选中项来拖动切片窗口。
- **GPUI 0.3.0 最佳实践**：
  - `gpui-0.3.0/src/elements/uniform_list.rs:22` 原生提供 `gpui::uniform_list(id, item_count, move |range, window, cx| ...)`；
  - 仅对视口内可见的 `range` 构造 `AnyElement`（真正的虚拟列表），支持平滑滚动、滚动条拖动和 `UniformListScrollHandle::scroll_to_item(idx)`；
  - **GPUI 闭包避坑**：`uniform_list` 的渲染回调只捕获轻量句柄（如 `WeakEntity` 或 `Entity`），绝不 clone 整个 `Vec<PathBuf>` 或 `ThumbnailFrame` 进闭包；结合 `range` 变化直接驱动 `ThumbnailProvider::request_window`（只解码当前可视行 ± 缓冲行）。

#### U4 [P1]：单一 `ViewerShell` 实体与粗粒度全树重绘

- **代码定位**：`crates/rv-ui/src/shell.rs` & `shell_render.rs`
- **现状问题**：整个窗口只有一个 GPUI `Entity<ViewerShell>`。任何局部交互（鼠标滑过底部栏、Settings 切换一个复选框、Update 下载进度每 40ms 更新一次、Toast 消失）都会调用 `cx.notify()`，导致 `ViewerShell::render()` 重跑完整根视图树，连带重新构造顶栏、菜单栏、EXIF 浮层、底栏并反复调用 `translator.t(...)` 分配大量临时 `String`。
- **GPUI 0.3.0 最佳实践**：
  - 将重型独立弹窗（`SettingsModal`、`FileNavigatorModal`、`MetaInfoModal`、`UpdateModal`）重构为独立的**懒创建子 `Entity<T>`**，在 `ViewerShell` 中以 `Option<Entity<...>>` 持有：
    - **打开时创建**：`self.file_nav_entity = Some(cx.new(|cx| FileNavigatorView::new(...)))`；
    - **关闭时释放**：`self.file_nav_entity = None`（连同其专属状态、滚动句柄、`RenderImage` 缓存一并 Drop 释放，无需在 `ShellUiState` 里永久堆叠几十个弹窗字段）；
    - **局部刷新**：弹窗内部状态变更只 `cx.notify()` 子 `Entity`，不触发 `ViewerShell` 主画面与其余 Chrome 重建。

#### U5 [P2]：后台缓存与 GPU 离屏目标缺少闲置/场景切换回收机制

- **内存占用估算（最坏叠加上限）**：
  - 主图 `DecodedImage`（24MP）≈ **96 MiB**（双页 ×2 ≈ 192 MiB）
  - `PrefetchPool` 默认预算 ≈ **128–192 MiB**
  - `ThumbnailPool` 默认预算 ≈ **64 MiB**
  - `ViewportRenderSession` GPU Tile 缓存 ≈ **256 MiB** + 4K 离屏 `OffscreenTarget`（纹理 + staging buffer）≈ **66 MiB**
  - 当用户仅打开过一次 `Enter` 导航器后关闭，或切换到空屏/小图目录、或长时间最小化窗口时，`ThumbnailPool`（64 MiB）、旧目录 `PrefetchPool`（128 MiB）与 `OffscreenTarget`（66 MiB）仍保持满额分配，**无任何主动缩容路径**。
- **建议增加的轻量生命周期接口**：
  1. `ThumbnailProvider::trim_to(&self, max_bytes: usize)`（或 `clear(&self)`）：关闭 `FileNavigator` 后启动一个可取消的延迟定时器（如 30 秒内未再次打开则将 `ThumbnailPool` 缩容至 8 MiB 或 0，既兼顾短时间反复按 `Enter` 的热命中，又避免永久占 64 MiB）；
  2. `NeighborPrefetcher::clear(&self)`：当 `ViewerSession` 切换到**全新目录**（`parent_dir` 改变）或进入 `LoadState::Empty` 时，立即清空旧目录的预取缓存，避免旧图白占 128 MiB；
  3. `ViewportSurfaceProvider::release_offscreen_target(&mut self)`：在进入 `LoadState::Empty` / 窗口最小化超过一定时间后释放 `ViewportRenderSession::target`（4K ~66 MiB 显存+内存），下次 `render_frame` 时 `ensure_target` 会自动按需重建；
  4. `Translator::new` 优化（`crates/rv-ui/src/i18n/translator.rs:75-85`）：当 `active_spec.code == "en"` 时，`fallback_en` 置为 `None`，避免把英文 FTL 解析存储两遍。

---

### 3.3 基于当前技术栈（GPUI 0.3.0 + wgpu 31 + Rust）的 6 条最佳实践守则

建议在后续迭代中固化为团队编码共识（可补充进 [engineering-playbook.md](../project/engineering-playbook.md)）：

1. **`RenderImage` 严禁在 `render()` 内临时构造**：凡经 `RenderImage::new` 创建的纹理句柄，必须保存在状态缓存中按数据版本复用，并在淘汰/关弹窗/切图时显式调用 `window.drop_image(old)`，杜绝每帧分配新 `ImageId`。
2. **长列表默认用 `gpui::uniform_list`，拒绝手工静态切片替代虚拟滚动**：配合轻量 `Entity`/`WeakEntity` 回调与可视区 `range` 驱动异步解码窗口。
3. **重型模态框走“懒创建子 `Entity` + 关闭即置 `None` Drop”模式**：既实现状态与内存的按需生灭，又隔离 `cx.notify()` 脏区范围。
4. **UI 线程零同步文件 I/O，后台任务零永动轮询**：所有文件复制/移动、目录遍历、元数据读取一律走 `cx.background_executor().spawn(...)`；后台池回传优先用事件/channel 驱动，若采用轮询必须在全部条目 settled 时立刻退出循环。
5. **后台内存池遵循“延迟初始化（Lazy Init）+ 场景切换清空（Context Evict）+ 闲置缩容（Idle Trim）”三段式生命周期**：不能只做 `OnceLock` 懒创建而不做释放。
6. **尊重 `wgpu 31 → GPUI 0.3.0` 离屏回读边界，严守 `SurfaceRenderKey` 记忆化**：在 GPUI 0.3.0 未开放跨平台零拷贝 `wgpu::Texture` 直接合成前，继续用 `SurfaceRenderKey` 保证静态帧 0 回读；同时在连续交互态保持 Bilinear 降级 + 80ms 静止切 Lanczos3 策略，并在空屏/最小化时主动释放离屏 `OffscreenTarget`。

---

## 4. 建议演进路线图（渐进落地，不阻塞业务里程碑）

遵循“每次提交小步可编译、全量 `fmt`/`clippy`/`test` 零警告”的工程铁律，建议分 3 个低风险波次推进，而非一次性大停工重写：

- **Wave A — 缺陷止血与去阻塞（约 1–2 天，高 ROI，可纳入 `v0.2.2` 前置清理）**
  1. 修复 **U1**：为 `file_navigator_strip` 增加 `RenderImage` 缓存并在滑出窗口/关弹窗时调用 `window.drop_image`；补无头单测验证同一帧不重建 `ImageId`；
  2. 修复 **U2**：缩略图轮询全部 settled 即停止；
  3. 落地 **R2（前半）**：将 `copy_file_to_dest_dir`、`move_file_to_dest_dir`、`find_sibling_image_folder` 移入 `background_executor()` 异步执行。
- **Wave B — 接口深化与 UI 去重（约 2–3 天，为 `v0.3.0` / `v0.8.0` 铺路）**
  1. 落地 **R1**：将 `ShellConfig` 11 个回调收敛为 `HostPlatform` + `UpdateService` + `MediaPipelinePorts`，并将 `ViewerShell` 内部字段分组为 4 个私有协调器；
  2. 落地 **R2（后半）**：将 `ShellExecuteW` 与 OS 启动逻辑迁入 `rv-app::platform`，移除 `rv-ui` 的 `serde`/`serde_json` 与 `unsafe`；
  3. 落地 **R3**：抽 `rv-ui/src/widgets/` 统一按钮/复选框/弹窗外框；将 `dialogs/settings.rs` 拆为目录模块。
- **Wave C — 虚拟化与精细内存治理（随 `v0.2.2` / `v0.3.0` 特性演进）**
  1. 落地 **U3**：`FileNavigator` 迁移至 `gpui::uniform_list`；
  2. 落地 **U4**：重型弹窗迁为懒创建子 `Entity`；
  3. 落地 **U5 + R4 + R5**：补齐池与离屏 `OffscreenTarget` 主动回收、`ThumbnailImage` 零拷贝、`ViewSnapshot` 嵌套收敛、`navigation.rs` 与 `store.rs` 拆分。
