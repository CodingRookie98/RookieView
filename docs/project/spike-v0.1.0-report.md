# RookieView v0.1.0 跨平台渲染与 Tile 金字塔技术原型报告（Spike Report）

> **文档控制**
> - **日期**: 2026-12-17
> - **状态**: PASS（已在本机 Windows 11 + GTX 1650 上全量实测通过，数据已锁定为 `ADR-0005` 决策依据）
> - **原型分支**: `spike/v0.1.0-wgpu-render`（提交 `f9ef598`，位于独立 worktree，未污染 `main`）
> - **关联决策**: [ADR-0005 v0.1.0 架构决策](./decisions/0005-v0.1.0-render-update-installer-arch.md) · [性能基线与目标](./performance-targets.md)

---

## 1. 预研目标与对应 P0 Gate

本次 Spike 针对 `v0.1.0` 架构中风险最高的 3 项技术未知数进行实证验证：

1. **S-02（跨平台 `wgpu 31` + `gpui 0.3.0` 桥接可行性）**：验证方案 R-A（离屏 `wgpu 31` Tile 渲染到视口尺寸 `Bgra8Unorm` 纹理 + Staging Readback → GPUI `RenderImage` + `window.drop_image` 回收）在同进程、双窗口、半透明浮层叠加下的稳定性、帧耗时与零 Airspace 遮挡效果。
2. **S-03（24MP / 536MP 超大图 Tile 金字塔 + LRU 显存预算 + WGSL 重采样性能）**：实测 512×512 Tile 切片与 `Bilinear` / `Bicubic (Catmull-Rom)` / `Lanczos3` 着色器在 1080p / 1440p / 4K 视口下的真实 p50/p95 耗时与峰值内存（守住 T-05 ≤ 512 MiB 与 T-06 1440p ≤ 16.7ms）。
3. **S-01（多窗口 + HiDPI + Linux 跨平台兼容性预检）**：实测双窗口并发与 150% DPI 物理像素换算；源码级核验 `gpui 0.3.0` 的 Windows/Linux 后端与 IME / 文件对话框 / 拖放支持现状。

---

## 2. 测试环境与原型代码范围

- **硬件与系统**：Intel Core i5-9300H (4C/8T)、16 GB DDR4-2667、NVIDIA GeForce GTX 1650 (4 GB VRAM)、Windows 11 Pro Build 26300、150% 系统 DPI 缩放。
- **工具链与依赖**：Rust `1.100.1` (edition 2024, `stable-x86_64-pc-windows-msvc`)、`gpui = "=0.3.0"`、`gpui_platform = "=0.3.0"`、`wgpu = "=31.0.1"`、`bytemuck = "1.25.2"`。
- **跨平台纯度**：`crates/rv-render` **零 `windows` crate、零 Win32 API、零 `unsafe` 平台分支**，Windows 走 DX12/Vulkan，Linux 走 Vulkan/GL，完全复用同一套 Rust + WGSL 代码。
- **静态与单测门禁**：
  - `cargo fmt --all -- --check` → **Exit 0**
  - `cargo clippy -p rv-render --all-targets -- -D warnings` → **Exit 0**（零警告、零裸 `unwrap`/`expect`）
  - `cargo test -p rv-render` → **3 passed, 0 failed**（`select_mip_level`、536MP 视口 Tile 裁剪、LRU 字节预算硬淘汰，0.00s）

---

## 3. Release 实测数据（2026-12-17，本机 GTX 1650）

### 3.1 `bench_tile_pipeline --release`（无头 GPU 渲染 + Staging Readback）

选定适配器：`NVIDIA GeForce GTX 1650` · 后端：`Vulkan` · 类型：`DiscreteGpu` · `max_texture_dimension_2d = 8192` · 首次冷初始化耗时：**`2785.69 ms`**。

#### A. 24MP（6000×4000 = 96 MiB RGBA8）热 Tile 缓存交互帧耗时（20 帧/组）

| 物理视口分辨率 | 可见 512² Tiles | 重采样滤镜 | 首帧（含 Tile 上传） | **p50 (ms)** | **p95 (ms)** | max (ms) | 对标 60Hz (16.7ms) |
|:---|:---:|:---|---:|---:|---:|---:|:---:|
| 1920×1080 (1080p) | 15 | Bilinear | 17.21 ms | **3.80** | **3.90** | 4.05 | ✅ 4.3× 余量 |
| 1920×1080 (1080p) | 15 | Bicubic | 4.54 ms | **4.65** | **4.94** | 5.35 | ✅ 3.4× 余量 |
| 1920×1080 (1080p) | 15 | Lanczos3 | 6.02 ms | **5.81** | **6.02** | 6.03 | ✅ 2.8× 余量 |
| **2560×1440 (1440p, T-06)** | 24 | Bilinear | 14.10 ms | **6.26** | **6.68** | 7.47 | ✅ **2.5× 余量** |
| **2560×1440 (1440p, T-06)** | 24 | Bicubic | 7.64 ms | **7.76** | **8.27** | 8.28 | ✅ **2.0× 余量** |
| **2560×1440 (1440p, T-06)** | 24 | Lanczos3 | 9.26 ms | **9.24** | **9.98** | 11.23 | ✅ **1.67× 余量** |
| 3840×2160 (4K) | 45 | Bilinear | 50.93 ms | **13.28** | **14.06** | 16.92 | ✅ 稳 60Hz |
| 3840×2160 (4K) | 45 | Bicubic | 15.82 ms | **15.27** | **16.07** | 18.61 | ✅ 稳 60Hz |
| 3840×2160 (4K) | 45 | Lanczos3 | 18.90 ms | **19.19** | **19.74** | 20.06 | ⚠️ ~51fps（交互降级 Bilinear 兜底） |

#### B. 536MP（23,170×23,170，全量原图需 2.15 GiB）严格 64 MiB GPU LRU 连续跨 Tile 平移压测

| 指标 | 实测值 | 验收口径 |
|:---|:---|:---|
| 视口 & 滤镜 | 2560×1440 · Lanczos3 · 连续 30 帧每次跨 512px 触发新 Tile 上传与淘汰 | 极端冷迁移压力 |
| 单帧耗时 | **p50 = 13.97 ms · p95 = 16.88 ms** | 含实时 Tile 生成 + 上传 + Lanczos3 + Readback |
| GPU LRU 驻留 | `64 tiles` · **`64.00 / 64.00 MiB`**（`hits=873, misses=177, evictions=113`） | ✅ **严格零超预算** |
| 全进程峰值内存 | **PeakWorkingSet64 = 414.69 MiB**（含 96 MiB 24MP 原图 + 两个 wgpu 实例） | ✅ 远低于 T-05 512 MiB 红线 |

### 3.2 `gpui_bridge_smoke --release --auto-smoke`（真实双窗口 GPUI 0.3.0 + `wgpu 31`）

| 观测维度 | `main` 窗口 | `secondary` 窗口 | 结论 |
|:---|:---|:---|:---|
| 逻辑尺寸 × DPI → 物理尺寸 | `1280×720 × 1.50 → 1920×1080` | `800×500 × 1.50 → 1200×750` | ✅ 多窗口 HiDPI 换算精确 |
| 热缓存单帧（Lanczos3 + Readback + GPUI `RenderImage` + `drop_image`） | **7.79 ms** | **3.10 ms** | ✅ 远低于 16.7ms 60fps 预算 |
| 全动态换帧（16–17 帧每帧换新动画 ID 模拟 30fps+ 动画） | **p50 = 16.78 ms** | **p50 = 11.90 ms** | ✅ 零崩溃、主动 `drop_image` 零显存泄漏 |
| 半透明浮层叠加（左上 HUD + 底部悬浮条） | 原生 GPUI 绘制于图像之上 | 原生 GPUI 绘制于图像之上 | ✅ **彻底根治 Airspace 遮挡** |
| 双窗口全进程峰值内存 | **PeakWorkingSet64 = 419.86 MiB**（原型含 2 个独立 wgpu Device） | 共享单 `Arc<WgpuGpuContext>` 后预计再降 ~80–120 MiB | ✅ 守住 512 MiB 预算 |

---

## 4. 关键工程发现与反哺 `ADR-0005` 的 5 条硬设计约束

1. **`wgpu` 冷初始化耗时 2.79s（重大避坑）**：Windows 上首次枚举 Vulkan/DX12 Adapter 与创建 Device 耗时 `2785.69 ms`。正式版**严禁在主线程同步初始化 `wgpu`**；必须采用**全局单例 `Arc<WgpuGpuContext>` 后台线程异步初始化**，首帧在 GPU 未就绪前瞬时降级 `RvViewportLite` 守住 T-03 ≤ 1000ms，就绪后无缝热切换到 `rv-render`。
2. **`wgpu::Limits::default()` 默认 `max_texture_dimension_2d = 8192`**：即便高端 GPU 支持 16384，默认上限仍为 8192。512×512 Tile 金字塔是处理 10K+ 超大图与 23,170² 图像的硬必需品，不可省略。
3. **4K 视口下 Lanczos3 交互帧略超 16.7ms（19.19ms）**：引入 **Interactive Draft → Settle Refine** 策略——4K（像素数 > 4M）连续拖动/缩放时自动临时切为 `Bilinear`（13.28ms，稳 60fps），交互停止后 80ms 自动补绘 1 帧 `Lanczos3` 精修帧；1080p/1440p 直接全程 `Lanczos3` 即可稳过 60fps。
4. **多窗口必须共享单一 `WgpuGpuContext`**：原型中两窗口各自初始化 `WgpuOffscreenRenderer` 使进程内存达 419.86 MiB；正式版由 `rv-app` 持有单一共享 `Arc<WgpuGpuContext>`，各窗口只持有轻量 `ViewportRenderState`（含独立 `OffscreenTarget` 与共享/分片 `LruTileCache`）。
5. **`wgpu 31.0.1` 实证 API 差异记录**（供 `v0.1.0` 执行型智能体直接复用，零试错）：
   - `wgpu::Instance::new(InstanceDescriptor::new_without_display_handle())`（按值传递）
   - `RequestAdapterOptions` 需 `..Default::default()`（新增 `apply_limit_buckets`）
   - `TextureDescriptor` 需 `texture_binding_view_dimension: None`
   - `RenderPipelineDescriptor` 字段为 `multiview_mask: None`
   - `queue.submit(...)` 返回 `Option<SubmissionIndex>`，直接传入 `PollType::Wait { submission_index, timeout: None }`
   - `slice.get_mapped_range()` 返回 `Result<BufferView, MapRangeError>`（零 panic 映射）。

---

## 5. Linux 跨平台与 IME / 多窗口核验状态（诚实口径）

- **已源码核验（`gpui_platform_linux 0.3.0` + `gpui_renderer_wgpu 0.3.0`）**：
  - 支持 Wayland 与 X11；内置 `ashpd` 原生文件对话框（`prompt_for_paths`）与 `ExternalPaths` 拖放；
  - `gpui` 跨平台统一消费 `BGRA8` `RenderImage`（`gpui/src/platform.rs:3614`），`rv-render` 输出 `Bgra8Unorm` 帧在 Windows D3D11 与 Linux WGPU 下完全一致，无需平台条件分支；
  - Windows IME 由 `gpui_platform_windows` (`Win32_UI_Input_Ime`) 承载，Linux IME 由 `gpui_platform_linux` (`zed-xim` / Wayland text-input) 承载；本原型未包含文本输入框，中文 IME 实机输入验证将在 `v0.1.0` 引入路径/书签输入控件时同步纳入 L3 验收。
- **未验证（诚实标明）**：本机无原生 Linux 桌面环境，`x86_64-unknown-linux-gnu` 的实际编译与运行验证将在 `v0.1.0` Task P0-1 接入 GitHub Actions `ubuntu-latest` CI runner 后完成（含 `cargo check/clippy/test`）。
