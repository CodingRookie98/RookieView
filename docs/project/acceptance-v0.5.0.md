# RookieView v0.5.0 验收记录

> **状态**：**RELEASED**（2026-12-30，`main` merge commit `577889a` / annotated tag `v0.5.0`，Release Run `52687771979` 全绿，GitHub Release 与滚动 `update-manifest` 已核验发布；CI Run `52687756866` 的 `Windows x64` / `Linux x64` 全绿，`License & Advisory Gate` 因 RustSec 新增 `RUSTSEC-2026-0740`/`0741` 失败，后续 `BL-082` 依赖补丁 `cf44235` 已合入 `main` 并恢复 CI `52697488566` 全绿，零豁免）。
> **版本类型**：MINOR（独立功能阶段，严格对齐 [ADR-0001](./decisions/0001-version-numbering.md)、[ADR-0013](./decisions/0013-v0.5.0-native-hdr-3d-lut-and-ultrahdr-probe.md) 与 [roadmap.md](./roadmap.md) 方案 A）。
> **基线与分支**：基于 `main @ ad41a3d`（`v0.4.1` 已发布 @ `1a921cd`，tag `v0.4.1`）切出 `feat/v0.5.0-hdr-color`。

---

## 1. 交付范围与提交清单

| 提交 | 事项 | 主要改动 | 结论 |
| :--- | :--- | :--- | :---: |
| `0551865` / `793dfd4` | 文档与设计基线 | 调研报告、`ADR-0013`、`v0.5.0` 实施计划、`ui-spec.md §8`、登记 `BL-084` | **PASS** |
| `d41fc19` | **Wave 1A** HDR Spike | 独立 `examples/hdr_presenter_spike.rs` 验证路线 A/B 与 `scRGB`/`HDR10 PQ` | **PASS** |
| `1aa087c` / `9c6d68b` | **Wave 0** 低危清理 | 拆分 `platform/shell_ops/` 目录模块（`F11`）；清理 `v0.4.1` 低危备注 `F7`/`F8`/`F9` | **PASS** |
| `dea70a8` | **Wave 1A** HDR 数学修复 | 修正 `shader.wgsl` `Hdr10Pq`（Rec.709→Rec.2020 + ST.2084 / `10,000 nits`）与 `ScRgbLinear`（`sdr_white_nits / 80.0`，去 `1.0` 上限）及目标格式参数化 | **PASS** |
| `2082d17` | **Wave 2A** `rv-core` 契约 | `HdrOutputMode`、`HdrDisplayCapabilities`、`ActiveHdrPipeline`、`TransparencyBgMode`、`ColorChannelView`、`GainMapInfo` | **PASS** |
| `34372bf` | **Wave 2B** Ultra HDR 探测 | 纯 Rust 零新依赖有界探测 APP1 XMP `hdrgm:*`、APP2 MPF、APP2 ISO/TS 21496-1（`rv-image/src/gain_map.rs`） | **PASS** |
| `5d07c71` | **Wave 2C** `rv-render` 管线 | `33³` 3D LUT、3×3 色域矩阵、透明背景 4 档、R/G/B/A 5 档通道与 `Alpha` 绕过 | **PASS** |
| `5777546` | **Wave 2D** `BL-067` / `BL-068` | 移除交互帧 CPU `moxcms` 区域变换改为 `33³` 3D LUT；`PreparedColorCache` 清理钩子 + `256 MiB` 上限 + `try_reserve_exact` + 按 Tile 回退；`DisplayConfig` HDR 探测 | **PASS** |
| `7e6c986` | **Wave 3A** `NativeHdrPresenter` | 路线 A 无归属 `WS_POPUP` Underlay + `SetWindowSubclass` + `rv-ui/src/presenter.rs` 桥接 + `render_scene_to_view` | **PASS** |
| `f9f0d09` | **Wave 3B** UI 与双语闭环 | `chrome/panel_hdr.rs`（`Alt+H`）、`panel_image_color.rs`、透明根底色镂空、`compose_visible_cpu_with_bg`、通道捕获对齐、`MetaInfo` Gain Map 行、`en`/`zh-CN` 47 条新词条 | **PASS** |
| `2807486` | **R1 红队 9 项修复** | 3 P1（`Arc` 回收、最小化隐藏 Underlay、HDR 线性背景与 `clear_color` + `v050_hdr_backdrop_regression`）+ 5 P2（`HMONITOR` TTL、推迟预处理/去重/`LoadingOnly`、`Lost` 先置 `None`、`Auto` 仅看 `color.is_hdr`、单通道源色彩空间顺序）+ P3 #9 | **PASS** |
| `8b75bfc` | **Windows CUA 实机 3 项修复** | Windows 优先 `Backends::DX12`（回退 `PRIMARY`）+ 隐藏态 `probe_surface_caps()`；`hdr_button_is_active` 仅在原生 HDR 激活时高亮；`top_panel_metrics` + `rv-top-panel-scroll` 与 `meta_info` footer `flex_shrink_0` | **PASS** |
| `cbc5272` | **跨屏峰值刷新修复** | `sync_geometry_for_probe()` 在 `probe_surface_caps()`/`sync_and_render()` 查询 DXGI `surface_max_nits()` 前对齐隐藏 Underlay 几何，修复 `AUO20ED ↔ XMI300C` 往返读到旧 `300 nits`；补结构契约单测 | **PASS**（见 §2.5 未重跑 CUA 边界） |
| `c6095f9` | `v0.5.0` 版本与文档封装 | `Cargo.toml` / `Cargo.lock`（仅 6 个 workspace crate）/ `installer/windows/rookieview.iss` / `release-notes/v0.5.0.json` / `host_adapters.rs` / `test_generate_latest_json.py` / `CHANGELOG.md` / `README*.md` / `docs/**` | **PASS** |
| `577889a` | Merge & Tag `v0.5.0` | `--no-ff` 合并 `feat/v0.5.0-hdr-color` 至 `main` 并打 annotated tag `v0.5.0` | **RELEASED** |

---

## 2. 验证证据汇总

### 2.1 Windows Tier-0 封版前全量门禁（NASM `2.16.03`）

- 封版前门禁结果（`local-check.ps1`、`cargo deny --locked check`、`cargo audit --ignore RUSTSEC-2026-0724`、`test_generate_latest_json.py`、Markdown 相对链接检查）详见本次 Commit 2 汇报与最终 CI 记录。**旧口径说明**：`cargo audit --ignore RUSTSEC-2026-0724` 为发布前历史临时豁免；现行 `BL-082` / `cf44235` 已移除豁免，`deny.toml` `[advisories] ignore = []`，CI `52697488566` 恢复零豁免全绿。
- 此前 `8b75bfc` 已通过 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`（95 test groups，**832 passed / 0 failed / 3 ignored**）与 `cargo build --release -p rv-app --locked`；`--release` 版 DX12 `v030_perf_gate` 1080p median `8.33ms` / p95 `9.27ms`、4K median `29.70ms` / p95 `31.17ms`。

### 2.2 独立只读红队审查（R1 → Scoped Delta）

- **R1（针对 `ad41a3d..f9f0d09`）**：`NEEDS_REVISION`（3 个 P1 + 5 个 P2 + 4 个 P3）。
- **Scoped Delta（针对 `f9f0d09..2807486`）**：**`PASS`**（0 个 P0/P1 阻断项；3 P1、5 P2、P3 #9 全部核验根治，2 条非阻断 P3 备注供后续迭代参考）。**归档边界**：2 条非阻断 P3 备注的原文未在仓内归档，仅存计数，本记录不补写其内容。

### 2.3 Wave 1B 实机 HDR Spike（`XMI300C` + `AUO20ED`）

- **结论：4/4 PASS** — 在双显卡混合环境（`Intel UHD 630 + NVIDIA GTX 1650`）实机验证路线 A 无归属 `WS_POPUP` DX12 Underlay 与 `scRGB`/`HDR10 PQ` 交换链协商。

### 2.4 WSL2 `ubuntu_dev` K1 / K2 / K3 复验

- **结论：K1 / K2 / K3 核心全绿，零 Linux 缺陷**（注：`8b75bfc` 与 `cbc5272` 的跨屏探测及 DX12 优先级均为 Windows 路径，非 Windows 分支保持零行为变更）。

### 2.5 Windows CUA 首轮 + 定向复测与权威口径说明

- **首轮（`2807486`）**：`V050-CH-04` 与 `V050-GM-05` PASS；检出 3 项真机问题（混合 GPU 默认选 Vulkan 致 Underlay 失败与峰值 `—`、`HdrOutputMode::Off` 误显 `HDR (On)`、`360px` 物理宽顶栏面板向左溢出），已全部在 `8b75bfc` 修复并经定向复测验证。
- **DXGI 运行时权威口径（2026-12-30）**：独立调用 `IDXGIOutput6::GetDesc1` 测得 `XMI300C` **`MaxLuminance = MaxFALL = 450.0 nits`**（对比标称 EDID `400 nits`；运行时 DXGI 读数为权威口径，已回填 [performance-targets.md §1.1](./performance-targets.md)）。
- **物理观感边界（`PARTIAL`）**：无色彩分析仪/亮度计，`>200 nits` 高光物理观感与绝对 ΔE/nit 认证如实标注为 **`PARTIAL`**。
- **未验证边界声明**：Commit 1（`cbc5272`，5 行 `sync_geometry_for_probe()` 跨屏峰值刷新修复）已随 `v0.5.0` 发布并通过单元/结构契约测试（`v050_hdr_presenter` 4/4），但**尚未在真机 `AUO20ED ↔ XMI300C` 上重跑 Windows CUA 实机复测**（已排入 `v0.6.0` Tier 3 前补验）。

---

## 3. 已知局限与后续项

- **Ultra HDR / ISO 21496-1 完整合成**：`v0.5.0` 仅交付零新依赖只读探测与 `MetaInfo` 展示；完整线性光解码与动态 headroom 联动跟踪见 **`BL-084`**（`v0.6.0` 已确认顺延，建议目标 `v0.7.0+`，需先对照 `libultrahdr` 逐字节核验 ISO 21496-1 `flags` 与 signedness）。
- **`IDXGISwapChain4::SetHDRMetaData`**：`wgpu 31` 尚未暴露该接口，HDR10 静态元数据下发留待后续依赖升级评估。
- **Linux**：仍为实验性（Experimental），正式 GA 规划于 `v0.10.0`。

---

## 4. CI / Release 运行与发布产物哈希

- **Merge Commit / Tag**：`main` @ `577889a0685a3b9a3f64f3ea24348642db5ef9ed`（`577889a`）/ annotated tag `v0.5.0`
- **GitHub Release**：<https://github.com/CodingRookie98/RookieView/releases/tag/v0.5.0>（`publishedAt: 2026-12-30T06:00:25Z`，`isDraft: false`，`isPrerelease: false`）
- **Release Run**：[`52687771979`](https://github.com/CodingRookie98/RookieView/actions/runs/52687771979) — `Windows x64 release artifacts`: `success`、`Linux x64 release tarball`: `success`、`Publish GitHub release and rolling update manifest`: `success`
- **CI Run**：[`52687756866`](https://github.com/CodingRookie98/RookieView/actions/runs/52687756866) — `Windows x64`: `success`（27m41s）、`Linux x64`: `success`（9m52s）、`License & Advisory Gate`: `failure`（17s，RustSec 数据库新增 `RUSTSEC-2026-0740` / `RUSTSEC-2026-0741` 命中 Linux 传递依赖 `zbus 5.19.0`/`6.9.0` 与 `zvariant 5.15.1`，同时既有 `RUSTSEC-2026-0724` 已发布 5.x 补丁）；后续 `BL-082` 依赖补丁 `cf44235` 已合入 `main`，升级 `zbus`/`zvariant` 并移除临时豁免，CI `52697488566` 全绿。
- **Rolling `update-manifest`**：`channels.json`（`schema_version: 2`，`stable.version: "0.5.0"`，`generated_at: 2026-12-30T06:00:27Z`，`11,540` bytes，SHA-256 `e90bca0a5e54fc21ce86efba4930d05559dd6125b378bf6e43ff2c3cf82d6c8d`）与 `channels.json.sig`（`89` bytes，SHA-256 `1530e4a85d5b6a3e00871942c42f2d2e3fe89103084c3de06aab2d39e64fc598`）已签名发布，三项平台资产大小与哈希与 `SHA256SUMS.txt` 完全一致。

| 发布产物 | 大小 (Bytes) | SHA-256 |
| :--- | ---: | :--- |
| `RookieView-v0.5.0-win-x64-setup.exe` | 13,368,723 | `2bc9a1306f49499311f5f1d7b61bf5f2d7b21ef42eccc25d01b9090a31dfb440` |
| `RookieView-v0.5.0-win-x64.zip` | 17,507,053 | `e47ce6cb0569dbf1e4ea2e9b2ff53635c80633e0381999933bc445d0459ea174` |
| `RookieView-v0.5.0-linux-x64.tar.gz` | 21,881,192 | `b6fef24368a8e1e4024cf13f6ddf04862524e36d6dd9e9288a5bb9765f64f782` |
| `LibRaw-0.22.3.tar.gz` | 612,705 | `7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c` |
| `SHA256SUMS.txt` | 386 | `a1034528ce743905694880a5d71f64297e2593c28b52d00f76a735aba3c18d9c` |
