# v0.3.0 验收记录（方案 A：Wave 0 收敛 + 线性 Rgba16F 色彩管线/ICC 与 SDR 色调映射 + BL-028 ①② + BL-065 截断 JPEG 守卫）

> **验收日期**：2026-12-26 · **分支 / 最终代码提交**：`feat/v0.3.0 @ 93faa9fdb33f3310dc0c2a62e009dc2a415dd32e`（生产代码与 `faf985d`/`ad47c5e` 相同；`faf985d..93faa9f` 仅改测试文件 `crates/rv-render/tests/v030_perf_gate.rs`）
> **发布标签 / 状态**：**已正式发布（Released）** — merge `a354477a42a7aad78f42c84da0d083405d57e903`（`main`，合并 `feat/v0.3.0 @ 07e3bd5`）已推送 annotated tag `v0.3.0`（tag 对象 `aad82d492d1ba552d3868be63fdae43e90d78eaf`）；GitHub Actions CI run [`51930737384`](https://github.com/CodingRookie98/RookieView/actions/runs/51930737384) 与 Release run [`51930778862`](https://github.com/CodingRookie98/RookieView/actions/runs/51930778862) 全绿；[`v0.3.0`](https://github.com/CodingRookie98/RookieView/releases/tag/v0.3.0)（`2026-12-26T10:11:06Z`，latest）与滚动签名更新清单已上线并核验，详见 §9。
> **结论摘要**：Windows 最终 `local-check` 72 套 **618 passed / 0 failed / 3 ignored**（2 个既有 local-GPU + 1 个显式 quiet-GPU strict 性能门禁）；WSL2 `ubuntu_dev` 原生 ext4 `K1` 全绿（**72 套 615 passed / 0 failed / 2 ignored**）+ release 构建 + `cargo deny` 四项 ok + `fuzz_icc_cicp` 30s **245,457 runs / 0 crash / 0 leak**；最终打包 SHA-256 与加固扫描通过；独立红队终审 **Zero Blockers**（`t17` @ `ad47c5e`，性能门禁复审 `t21` PASS @ `93faa9f`）。先前解锁桌面冒烟的 `T-05`（405.00 MiB ≤ 512）、`T-06`（`p95GpuSteady` 7.482 ms ≤ 16.7 ms）、`decode_ms`（106–113 ms）、Input/Esc/Cleanup 全部 PASS；`T-03` 在宿主高负载下超限，如实归因既有 `BL-058`/`BL-005` 并未宣称 PASS；新增发现 `BL-066`（临时 `--profile` 覆盖经自动更新检查落盘泄漏）已登记 Open。

---

## 1. 范围、提交链与依赖约束

- **交付范围（方案 A 第一阶段）**：
  - `BL-061`（Wave C）：`R4` `ViewSnapshot` 收敛为直接暴露 `&AppConfig` + 顶层字段 16 个（≤18），`navigation.rs` 拆出 `natural_sort.rs`/`spread.rs`；`U3` `FileNavigatorView` 使用 `gpui::uniform_list` 真虚拟滚动并通过 `WeakEntity` 驱动 `ThumbnailProvider::request_window`；`U4` `FileNavigator`/`Settings`/`MetaInfo`/`Update` 四个重型弹窗改为懒创建 `Option<Entity<...>>` 子实体，关闭即释放缓存/帧/轮询任务。
  - `BL-062`：`rv-ui` `shell.rs` / `shell_actions.rs` / `shell_effects.rs` 全部压回 ≤700 行，并拆分 `chrome/{panel_image,panel_zoom,panel_controls,osd_and_status}.rs`、`shell_{input,modals,decode_runtime,file_ops,thumbnails,update_runtime,effects_types,effects_tests}.rs` 等。
  - `BL-028` ①②：`Image` 面板（滤镜/色彩效果/步进调节/Reset/ICC 三档/HDR→SDR 色调映射/曝光 EV）与 `Zoom` 面板（±1%、25%–400% 预设、Fit 系、`Ctrl+K` Fix zoom level、Fix scroll position）；`Ctrl+Shift+I` 循环 ICC 模式 + 双语 OSD；`MetaInfo` 展示 RGBA8/RGBA16F、ColorInfo、ICC 模式、MaxCLL/MaxFALL 并纳入剪贴板。
  - 线性色彩管线：`rv-core::PixelBuffer::{Rgba8, Rgba16F}` + `ColorInfo` + `ImageAdjustments`（会话态，不落盘）+ `ZoomLockState`；`rv-image` 升格锁定 `moxcms =0.8.2`、`zune-jpeg =0.5.17`，ICC 4 MiB 上限/panic 隔离/fail-closed sRGB 回退，全格式 ICC/`cICP`/`colr`/`clli`/`mdcv` 提取与 HDR/EXR/10–12bit AVIF/浮点 JXL/`cICP` PNG 线性 `Rgba16F` 输出；`rv-render` `Rgba16Float` Tile + WGSL 线性光管线、`Soften`/`SoftenAndSharpen`、亮度/对比度/饱和度/伽马/反相/灰度/棕褐、`BT.2408`/Reinhard/Clip 色调映射 + 曝光、保留 `OutputColorSpace` 接缝（`HDR10 PQ`/`scRGB` 与 `HDR Settings` 面板明确留 `v0.3.1`）；`rv-app` Windows `GetICMProfileW` 查询 + 2s TTL `MonitorIccCache` 与非 Windows `Unsupported`→sRGB 安全回退，`WgpuSurfaceProvider` 与缩略图/预取直通 `Rgba16F`。
  - `BL-065`：`zune-jpeg` 缺 `EOI` 路径位流级 iMCU 行校验（有 `EOI` 快速放行；0 有效行报 `Decode`/`DecodeCorrupt`；部分有效或仅缺 `EOI` 记 `WARN` 放行；零像素猜测）+ `fuzz_icc_cicp`。
- **提交链（`feat/v0.3.0`，基于 `main @ 5174949`）**：
  - `46c72ac`（T-0a）→ `f81f39e`（T-0b）→ `5cd19e6`（T-1，`U3`/`U4`/`BL-062`）→ `15a4b4e`（T-2，`moxcms`/`zune-jpeg`/`BL-065`/`fuzz_icc_cicp`）→ `991e910`（T-3，`Rgba16Float` 管线）→ `7592fd2`（T-4，OS ICC/着色接线）→ `cb5ccac`（T-5，Image/Zoom/MetaInfo/FTL）→ `3c80d37`（T-6，0.3.0 元信息/安装器/发布说明）→ `d95612c`（检查点）→ `a86cfc3`（t12 修复轮 2）→ `212a913`（t14 修复轮 3）→ `ad47c5e`（t16 修复轮 4）→ `faf985d`（T-8 检查点）→ `4c740b5`（t18 真 20 样本 p95 + 双帧预热）→ `93faa9f`（t20 性能门禁拆分，最终代码 HEAD）。
  - 本地归档提交：本验收记录 + `backlog.md` + 本计划 Active Checkpoint 的 docs 提交（父提交 `93faa9f`）。
- **依赖与边界**：`Cargo.lock` 零新增第三方包（`moxcms 0.8.2`、`zune-jpeg 0.5.17`、`miniz_oxide 0.9.1` 均锁定既有版本；`windows-sys 0.61.2` 仅启用既有 feature）；`deny.toml` 未放宽；无 `lcms2`/`tokio`；`rv-ui` 保持 `#![forbid(unsafe_code)]` 与零 `serde`；`rv-core` 保持纯 `std`；`rv-render` 保持零平台/UI 依赖。

---

## 2. Windows 自动化门禁、最终打包与产物哈希

环境：Windows 11 Pro 10.0.26300，Intel i5-9300H（8 逻辑核），16 GB RAM；rustc/cargo 1.100.1，cargo-deny 0.22.3，cargo-audit 0.23.0，NASM 2.16.03，Inno Setup 6.7.1。

| 命令（最终 HEAD `93faa9f`） | Exit | 实测结果 |
| :--- | :---: | :--- |
| `scripts/ci/local-check.ps1`（前置 `nasm-2.16.03` 到 `PATH`） | 0 | `cargo fmt --all -- --check`；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`；`cargo test --workspace --locked` = **72 个 test-result 块 / 618 passed / 0 failed / 3 ignored**；`cargo build --release -p rv-app --locked`（4m45s）；末行 `All local CI checks passed.`。日志 `%TEMP%\rv-v030-t7d-local-check.log`，SHA-256 `bf80288b48ab870874bd183bf9f4c52d8b51beed71db9f370570ca8ef70cd064`。 |
| `cargo deny --locked check` | 0 | `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo audit` | 0 | 载入 1691 条 advisory，扫描 682 crate 依赖，**0 漏洞**，2 条允许的 `unmaintained` warning：`paste 1.0.15`（RUSTSEC-2024-0436）、`ttf-parser 0.25.1`（RUSTSEC-2026-0192） |
| `python -m unittest scripts/release/test_generate_latest_json.py` | 0 | `Ran 20 tests in 1.830s`，`OK` |
| `python scripts/release/generate-latest-json.py --check-release-notes release-notes/v0.3.0.json --version 0.3.0` | 0 | 中英双语 0.3.0 发布说明与版本号校验通过 |
| `scripts/release/package-win.ps1 -Version 0.3.0` | 0 | Inno Setup 6.7.1 `Successful compile (16.782 sec)`；生成最终 zip / setup.exe / `SHA256SUMS.txt` |
| `scripts/release/check-release-hardening.ps1`（独立复跑） | 0 | 生产更新公钥存在于 `rookieview.exe`；`rookieview.exe`、`rookieview-cli.exe`、`rookieview-updater.exe`、`rv-codec-host.exe` 4 个二进制零禁止调试标记 |
| `scripts/qa/s3-acceptance.ps1`（解锁桌面、刷新后 `93faa9f` 构建） | 0 | **OVERALL PASS 4/4**：12 夹具；标题均含 `RookieView 0.3.0`；8 项导航（含首尾环绕、PageDown/PageUp ±10）；missing/corrupt 错误保护 2/2 且诊断保持存活；cleanup 无残留、临时目录移除。JSON `scripts/qa/out/s3-acceptance.json`（`generatedAtUtc=2026-12-26T09:14:40Z`） |

### 2.1 最终发布产物（本地 `dist/`，未上传）

| 产物 | 字节数 | SHA-256 |
| :--- | ---: | :--- |
| `dist/RookieView-v0.3.0-win-x64.zip` | 17,135,248 | `f727364c59a7563decb86c8b7bcfd2cf6c6f7e5f61badc02ec13c4d8e42f1833` |
| `dist/RookieView-v0.3.0-win-x64-setup.exe`（ProductVersion `0.3.0`） | 13,130,034 | `861c6fa0f40b74ac6e7b4503e951cca544a0bb2af2875c1f41ae362a6549ed47` |
| `dist/SHA256SUMS.txt`（198 B） | 198 | `6223d89f9bbdcd55da9f8f8bd42ff99703876f6130daad8b133f3fe091aae5bd` |

- `SHA256SUMS.txt` 两行均独立重算一致；zip 共 **11 项**：`rookieview.exe`、`rookieview-cli.exe`、`rookieview-updater.exe`、`rv-codec-host.exe`、`raw_r.dll`、`portable.flag`（0 B）、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`、`THIRD_PARTY_LICENSES.txt`、`ATTRIBUTION.md`。
- zip 解包后的二进制/动态库哈希与 `target/release` 完全一致：
  - `rookieview.exe` **38,249,984 B**，SHA-256 `514a75c52da057393b5852fcc3c47bd0952740b490f8b303426420095d3f8571`（mtime 2026-12-26 17:12:34；`--version` exit 0 → `RookieView 0.3.0`）
  - `rookieview-cli.exe` 402,944 B，SHA-256 `4a698f4498b59862f6435935bd7502ada73395c0a765bc6b6f11e54840acbc06`（`--version` exit 0 → `RookieView 0.3.0`）
  - `rookieview-updater.exe` 1,819,648 B，SHA-256 `de0807ab3f27dc99e74f35032decafc64778fb3c929fb2bc931e564ddd5f310c`
  - `rv-codec-host.exe` 186,368 B，SHA-256 `d67cbebe82bcbf11df798d4c6f3f0473d0a0464a2f6d8fe3365c02705de01919`
  - `raw_r.dll` 1,154,560 B，SHA-256 `9b886639ca3ce37fb3630c85e70c98c28160b502bdcb3355ab6c093c4677468e`

### 2.2 生产文件行数审计（最终 HEAD `93faa9f`）

- 统计范围：一等生产 Rust 文件（`crates/*/src/**` + `crates/*/build.rs`，含 `src/` 内联 `#[cfg(test)]` 模块；不含 `vendor/`、`fuzz/`、`tests/`、`examples/`）共 **158 个**。
- **0 个文件超过 1000 行硬红线**（raw lines 与 non-empty lines 双重检查均无超限；最大 `crates/rv-codec-host/src/libraw_abi.rs` 920 raw / 843 non-empty）。
- 指定 ≤700 文件（raw / non-empty）：`crates/rv-ui/src/shell.rs` **656 / 617**；`shell_actions.rs` **384 / 373**；`shell_effects.rs` **317 / 296**；`chrome/menubar.rs` **470 / 457** — 全部 ≤700。
- 13 个文件位于 701–1000「目标带」（未破硬红线，作为后续拆减观察）：`libraw_abi.rs` 920、`surface_provider.rs` 914、`rv-image/src/color.rs` 837、`color_metadata.rs` 831、`host_adapters.rs` 803、`updater/apply.rs` 778、`codecs/avif.rs` 764、`thumbnail.rs` 746、`wgpu_engine.rs` 740、`surface_provider_tests.rs` 736、`updater/client.rs` 736、`updater/downloader.rs` 735、`main.rs` 716。

---

## 3. 性能冒烟（T-03 / T-05 / T-06）、门禁演进与 BL-058 / BL-066 披露

### 3.1 解锁桌面实测（`3c80d37` 构建，早于 T-8 修复轮；按 captain 范围未在 `93faa9f` 重跑 s2/v010）

| 脚本 | Exit | T-03 | T-05 | T-06 / Input / Cleanup |
| :--- | :---: | :--- | :--- | :--- |
| `scripts/qa/s2-acceptance.ps1` | 1（3/4 PASS） | **FAIL**：median **1673.5 ms** / worst **1860.5 ms**（runs 1661.7 / 1860.5 / 1673.5 ms；`window_created` 1317.6 / 1532.4 / 1360.5 ms；`decode_ms` 113.2 / 106.4 / 113.7 ms；6000×4000），limits median ≤1000 / worst ≤1500 ms | — | version PASS（`RookieView 0.3.0`）；zoom PASS：9 个不同值（`0.266, 0.354, 0.472, 0.628, 0.472, 0.354, 0.266, 0.2, 0.15, 0.113, 0.085, 0.064`），+4/−8 共 12 次注入，`windowWasForeground=true`、`injectionsWhileForeground=12`、`refocusAttempts=1`；cleanup PASS 无残留 |
| `scripts/qa/v010-smoke.ps1`（干净默认配置有效轮） | 1（仅 T-03 FAIL） | **FAIL**：median **2412.7 ms** / worst **2516.0 ms**（runs 2412.7 / 2300.5 / 2516.0 ms） | **PASS**：maxPeakWorkingSet **405.00 MiB ≤ 512 MiB**（三次 400.93 / 400.29 / 405.00 MiB） | **T-06 renderPass=True**：backends `cpu-fallback, Vulkan`，frames=19（gpu=18），`p95All=37.641 ms`、`p95Gpu=37.641 ms`、**`p95GpuSteady=7.482 ms ≤ 16.7 ms`**；Input zoomPass=True（distinct=5）、panPass=True（6 events）、**escPass=True（exit=0）**；cleanup PASS residual=0 |

- **其他解锁轮次（`3c80d37`）**：另两次 v010 运行 T-03 中位分别为 **1539.8 ms**（worst 1649.9）与 **1715.2 ms**（worst 1912.5）；T-05 分别 **401.38** / **401.62 MiB**；T-06 steady p95 分别 **4.854** / **5.373 ms**（renderPass=True）；zoom/pan 均 PASS。Esc 在配置被测试残留污染时曾为 False，恢复干净默认配置后 **escPass=True exit=0**（见 §3.3）。
- **锁定桌面无效尝试（discarded，不计入验收）**：锁屏时 s2 zoom `injectionsWhileForeground=0/12`、0 个 zoom 行，T-03 median 1952.6 ms；v010 Input 全失败、T-03 median 1768.1 ms、仅 2 帧（cpu-fallback）+1 GPU 帧 p95 17.563 ms。解锁后以上有效轮次覆盖。
- **口径与基线对照**：历史 `v0.2.3` 归档 T-05 `366.89 MiB`、T-06 `p95GpuSteady=8.275 ms`；本次 `T-05` 405.00 MiB 仍 ≤512 MiB 门限（较 `v0.2.3` +38.11 MiB，符合 `Rgba16F` 8 B/px 双缓冲/色彩缓存预期），`T-06` steady 7.482 ms 优于 `v0.2.3`。`p95All`/`p95Gpu` 37.641 ms 包含首帧 `cpu-fallback` 冷启动与宿主高负载；冒烟脚本按既定口径以 GPU steady p95 作为 `renderPass` 门限（与历史验收记录一致）。
- **T-03 未宣称 PASS**：全部解锁轮次首帧均超 1000/1500 ms 门限（中位 1.54–2.41 s），宿主当时持续高负载（CPU 采样 25–86%、375 个进程、空闲内存约 3.6–6.1 GB/16 GB，`node`/`msedge`/`dwm` 占用显著）。该现象与既有 **`BL-058`/`BL-005`** 启动抖动一致（`v0.2.3` 验收亦记录 s2 3/4 因 T-03 抖动；历史高负载曾见 1694 ms），非 `v0.3.0` 回归定论；如需严格 T-03 通过证据，须在静置宿主后复跑 `s2`/`v010-smoke`。

### 3.2 `v030_perf_gate` 宿主毛刺、纯测试修复与严格门禁说明

- 在 `faf985d` 上两次 `local-check.ps1` 因 `crates/rv-render/tests/v030_perf_gate.rs` 单个宿主毛刺样本失败（CPU 采样 49–86%）：
  1. 第 1 次：1080p PASS（p95 10.50 ms）；4K **FAIL** p95 **51.60 ms > 40.0 ms**，样本 `[36.2267, 36.457, 38.202, 39.1281, 51.6027]`（4/5 低于 40 ms），warm 1005.12 ms。
  2. 第 2 次：1080p **FAIL** p95 **17.60 ms > 16.7 ms**，样本 `[9.9281, 10.7330, 13.3114, 13.7868, 17.598]`（4/5 低于 16.7 ms），warm 370.12 ms；4K 未执行到。
- 修复严格限定在测试文件（零生产代码改动）：`t18` `4c740b5`（2 帧预热、20 样本、真最近秩 p95 与中位数，阈值不变 16.7/40.0 ms）；`t20` `93faa9f`（默认测试渲染并校验 1080p+4K 正确性/缓存命中/零驱逐，1080p 活跃门限取多轮最佳 median ≤16.7 ms + 50 ms p95 尾部合理性，4K 墙钟阈值移入 `#[ignore = requires quiet local GPU]` 的 `rest_state_1080p_and_4k_strict_p95_gate`，strict 门禁对两分辨率同时断言 median 与真 p95 ≤16.7/40.0 ms；Cpu/软件适配器跳过保留）。
- 最终 `93faa9f` 的 `local-check.ps1` 全绿（618 passed / 0 failed / 3 ignored；新增 ignored 即 strict quiet-GPU 测试）；`faf985d..93faa9f` diff 仅 `v030_perf_gate.rs`（+183/−33）。`t21` 复审 PASS / Zero Blockers，并独立运行默认门禁 5/5 连续 PASS（1080p medians 11.24/14.85/14.67/12.81/11.26 ms；4K 正确性与缓存断言通过）。
- **严格 ignored 门禁证据边界**：T-20 报告的静默宿主 `--release -- --ignored` 通过值为 1080p median 9.03 / p95 11.31 / max 13.85 ms、4K median 29.25 / p95 32.67 / max 34.81 ms（captain 转述，verifier 本轮未独立重跑 strict ignored 门禁）。`t21` 复核在约 83% CPU 并发负载下两次 strict ignored 运行出现 4K median 47.82 / 42.15 ms >40 ms（1080p strict p95 12.78/13.27 ms 通过），故该 strict 门禁对宿主负载敏感且默认 `cargo test` 不执行；发布放行后如遇静默宿主机会应显式复跑，已登记 `BL-069` 追踪。

### 3.3 `BL-066`：临时 CLI profile 覆盖经更新检查落盘泄漏（已登记 Open）

- 现象：在无既有配置的宿主上以 `--profile=classic` 运行 s2 后，`%APPDATA%\RookieView\config.json` 被写入 `input_profile=classic_zoom`、`esc_action=exit_fullscreen_only`、`nav_boundary=wrap`，导致随后默认启动的 `v010-smoke` 按设计不在 Esc 退出（`escPass=False`；Foreground 已确认）。
- 根因：`handle_update_check_result` 在启动自动更新检查完成后调用 `persist_config(session.config())`，把带临时 CLI 覆盖的会话配置整体落盘（`crates/rv-ui/src/shell_update_runtime.rs`，与 `v0.2.3` `shell_effects.rs` 相同代码路径，属历史潜伏缺陷，非 `v0.3.0` 回归）。
- 处置与验证：备份并移走测试生成的配置后，干净默认配置下 `v010-smoke` **escPass=True（exit=0）**；全部测试生成的配置备份保留于 `%TEMP%\rv-v030-t7-config-backups\`，AppData 已恢复测试前干净状态（`config.json` 不存在）。已登记 [backlog.md](./backlog.md) **BL-066**（Open，建议 `v0.3.1`/维护补丁修复）。

---

## 4. WSL2 `ubuntu_dev` 跨平台验证（原生 ext4）

- **环境**：WSL2 `ubuntu_dev`（VERSION 2，当前 Stopped 状态仅在未运行时观察），原生 ext4 工作区 `~/workspace/projects/RookieView`（分支 `verify/v0.3.0`，remote `win` → `/mnt/d/workspace/projects/RookieView`）；rustc/cargo 1.100.1、cargo-deny 0.22.3、cargo-fuzz 0.13.2、NASM 2.16.01，stable + nightly 均可用；未在 `/mnt/d` 或共享 Windows `target/` 构建，未与 Windows cargo 并发执行。

| 命令（`faf985d1d7d77778353b1ad26a0f78b4a3876982`） | Exit | 实测结果 |
| :--- | :---: | :--- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 通过（4.51s；仅 vendored `rav1d` 依赖自身警告，工作区零 `-D warnings` 报错） |
| `cargo test --workspace --locked` | 0 | **72 suites / 615 passed / 0 failed / 2 ignored**（仅 2 个既有 rv-render local-GPU 测试；较 Windows 少 3 个通过项为 Windows-only 测试） |
| `cargo build --release -p rv-app --locked` | 0 | 3m05s → `target/release/rookieview` **44,195,792 B**，SHA-256 `6905838058f62d3497458ab3df1d5f9a1d1ad7138c3558a3ca8015e31478578b`，`--version` → `RookieView 0.3.0` |
| `cargo deny --locked check` | 0 | `advisories ok, bans ok, licenses ok, sources ok` |
| `cd fuzz && cargo +nightly fuzz run fuzz_icc_cicp -- -max_total_time=30` | 0 | **Done 245457 runs in 31 second(s)**；final **cov: 2754 ft: 6317** `corp: 632/193Kb lim: 717 exec/s: 7917 rss: 492Mb`；`fuzz/artifacts/fuzz_icc_cicp` 为空 → **0 crash / 0 leak / 0 OOM**。WSL 端未跟踪 `fuzz/corpus/fuzz_icc_cicp` 语料由 fuzzer 自然扩充并保留在 ext4，未复制任何产物到 `/mnt/d` |

- **增量同步到最终 HEAD `93faa9fdb33f3310dc0c2a62e009dc2a415dd32e`（`faf985d..93faa9f` 仅 `v030_perf_gate.rs` 测试改动，完整 K1/deny/fuzz 仍有效）**：`cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` exit 0（5.95s）；`cargo test -p rv-render --test v030_perf_gate --locked` exit 0 = **1 passed（`rest_state_1080p_and_4k_frames_pass_lanczos3_soften_and_sharpen_gate`）/ 0 failed / 1 ignored（strict quiet local GPU）**，耗时 3.16s。
- **Linux 移植关注点复核**：`platform/display_icc.rs` 非 Windows 门控在 `ad47c5e` 修复后 WSL `clippy -D warnings` 与测试全通过；`rv-render` 软件适配器跳过逻辑在新 perf gate 中保留。
- **WSL2 交接清单（已交付 Linux 侧）**：原生 ext4 克隆对应 SHA（不得 `/mnt/d` 或复用 Windows `target/`）→ 安装 `libxkbcommon-dev libwayland-dev libxcb1-dev libfontconfig1-dev libvulkan-dev` + `build-essential pkg-config`、NASM 2.16.x、cargo-deny、cargo-fuzz + nightly → 顺序执行 `fmt` / `clippy --all-targets --all-features --locked -D warnings` / `test --workspace --locked` / `build --release -p rv-app --locked` / `cargo deny --locked check` / `cd fuzz && cargo +nightly fuzz run fuzz_icc_cicp -- -max_total_time=30` → 回传源 SHA、命令与退出码、测试数、产物大小/SHA-256/版本、deny 摘要与 fuzz runs/cov/ft/crash 计数；Linux 专属修复仅限 `#[cfg(not(target_os = "windows"))]`、`installer/linux/**` 或 Linux 测试，不自行 push/tag，由 Windows 侧复跑受影响门禁。
- **覆盖边界**：`K1` + deny + fuzz **PASS**；`K2`（XDG/`installer/linux/install-user.sh` 安装卸载）、`K3`（WSLg 基础 GUI/中文渲染/`xdg-open`）**本轮未执行**，不宣称通过（沿用 `BL-024` 口径或后续单独安排）。

---

## 5. 独立对抗审查与修复闭环

- **T-8 独立隔离只读红队终审（`dual-round-review`）**：经 4 轮「审查 → 修复 → 复审」闭环，最终 **`t17` `verdict=pass` / Zero Blockers @ `ad47c5e`**：
  - `t12` `a86cfc3`：修复主画布/CPU/缩略图 ICC 色彩管理接线、`Rgba16F` 精确峰值内存计费、PNG `iCCP` 有界预检、WGSL 滤镜邻域解耦与 1080p/4K 静止态性能门禁、Settings 状态持久化、`BL-065` `DecodeLimits` 传递与 16-bit SDR `MetaInfo` 文案；新增既有锁定 `miniz_oxide 0.9.1` 直接依赖边（零新包）。
  - `t14` `212a913`：修复 PNG 尾部字节绕过并消除 `decoder.icc_profile()` 无界读取、`WgpuSurfaceProvider` 色彩预处理缓存 + sRGB ICC 零拷贝快路径、`Rgba16F` `Off`/`Srgb`/`Monitor` 一致性、共享 2s TTL `MonitorIccCache`、软件适配器跳过与测试拆分。
  - `t16` `ad47c5e`：修复第 3 轮唯一 P1（`display_icc.rs` 非 Windows `dead_code`，以精确 `#[cfg(windows)]` 门控），经独立 Linux/Windows 编译探针与 72 套 618 测验证；`t17` 终审确认 Zero Blockers。
- **性能门禁复审（`t21`）**：`93faa9f` 上 **PASS / Zero Blockers**。独立验证 `cargo fmt --check`、默认 `v030_perf_gate` 5/5 连续通过（1080p medians 11.24/14.85/14.67/12.81/11.26 ms）、4K 正确性/缓存断言通过；strict ignored 门禁负载敏感说明见 §3.2。
- **非阻断审查备注（已登记后续跟踪）**：`BL-067` Monitor + `Rgba16F` 后置 CPU 区域变换每交互帧运行且无显式性能门禁；`BL-068` `PreparedColorCache` 在显示期保留完整转换缓冲，广色域/HDR 上图内存约翻倍；`BL-069` strict quiet-GPU 门禁对负载敏感、默认不执行及注释轮次文案（五轮 vs `rounds()=4`）需跟进。均不阻断 `v0.3.0` 发布。

---

## 6. CUA GUI 实机点检与覆盖边界（明确状态）

- **本轮未执行 `v0.3.0` 人工 CUA GUI 截图/交互点检**：计划 T-6 第 3 项的 GUI 实机清单（`FileNavigator` 大目录真实滚轮虚拟滚动、重型弹窗开关无闪烁/状态释放、Display P3/广色域 ICC `Off`/`Srgb`/`Monitor` 与 `Ctrl+Shift+I` 切换、`.hdr`/`.exr` 线性色调映射与曝光、滤镜/调色实时生效与 Reset、`Zoom ±1%`/`Ctrl+K` 翻页保缩放/固定滚动位置、1 KiB 截断 JPEG 中文结构化错误卡片）**未由独立 CUA 实机执行/截图取证，状态为未验证（NOT RUN）**。上述行为由无头 UI/领域/管线单元与集成测试及 `v030_*` 测试套件覆盖；不得据此宣称真实桌面视觉/交互已通过。
- **已执行的桌面级自动冒烟（非 CUA 人工点检）**：解锁桌面 `s3-acceptance.ps1` 在最终 `93faa9f` 构建 **4/4 PASS**；`s2-acceptance.ps1` 3/4（仅 T-03 既有抖动）、`v010-smoke.ps1` 的 T-05/T-06/Input/Esc/Cleanup 全 PASS（`3c80d37` 构建，见 §3.1）。
- **WSLg / Linux GUI**：`K2`/`K3` 未执行（见 §4）；本轮 WSL2 仅无头 Linux 构建/测试/deny/fuzz。
- **建议**：用户如需要在发布前补齐视觉点检，可在放行前或发布后按计划 T-6 清单做一次人工/CUA 抽检；本轮自动化测试为已取证范围。

---

## 7. 已知遗留、风险与后续项

- **Open / 遗留**：`BL-058`/`BL-005`（T-03 启动抖动，本次高负载下更明显，未宣称 PASS）；`BL-066`（临时 CLI profile 覆盖落盘泄漏，历史潜伏缺陷，已登记 Open）；`BL-067`/`BL-068`/`BL-069`（审查非阻断性能/内存/门禁观察）；`BL-009`（持续/CI 化 fuzz 仍 Open；本次 `fuzz_icc_cicp` 30s 冒烟 PASS）；`BL-028` 仅余 ③ `HDR Settings` 与原生 HDR10/PQ 交换链上屏归 `v0.3.1`（按 `ADR-0012` 明确非目标）。
- **已由本次闭环登记**：`BL-061`（Wave C 全部 `R4`/`U3`/`U4`）、`BL-062`（`shell*.rs`/`menubar.rs` ≤700）、`BL-065`（截断 JPEG 位流守卫）均移入 `backlog.md` §3 已闭合表。
- **未验证项（发布后仍保留的覆盖边界）**：`v0.3.0` 人工 CUA GUI 视觉/交互点检；WSL2 `K2`/`K3`。GitHub Actions `ci.yml`/`release.yml` 在 `v0.3.0` 提交上的远端执行、`v0.3.0` tag / GitHub Release / 滚动更新清单签名与上传已在用户放行后完成并核验，见 §9。
- **风险结论**：自动化门禁、跨平台 K1/deny/fuzz、最终打包与加固、独立红队均 Zero Blockers；无阻断发布的新缺陷。残留风险为既有 T-03 启动抖动（BL-058）、strict quiet-GPU 门禁负载敏感性（BL-069）、未执行的 CUA/WSLg 视觉检查，以及 BL-066 临时覆盖落盘（不影响默认无 CLI profile 的普通使用，但维护补丁应修复）。

---

## 8. 用户放行与发布执行

- **授权**：2026-12-26 用户就“确认发布”回复“进行发布流程”，授权按既定顺序执行 `main` 合并、推送、annotated tag `v0.3.0` 与 GitHub Actions Release。
- **执行顺序与结果**：
  1. 切回 `main`（`5174949`）并 `git merge --no-ff feat/v0.3.0` → merge `a354477a42a7aad78f42c84da0d083405d57e903`（父 `5174949` + `07e3bd5`），合并树与 `feat/v0.3.0` 完全一致；
  2. `git push origin main` → `origin/main = a354477`，触发 CI run [`51930737384`](https://github.com/CodingRookie98/RookieView/actions/runs/51930737384)，全部作业 success；
  3. 在 `a354477` 上创建 annotated tag `v0.3.0`（tag 对象 `aad82d492d1ba552d3868be63fdae43e90d78eaf`，解引用 → `a354477`）并 `git push origin v0.3.0`，触发 Release run [`51930778862`](https://github.com/CodingRookie98/RookieView/actions/runs/51930778862)，全部作业 success，发布 GitHub Release 与签名更新清单。
- **发布前本地验收产物（仅作本地验证记录）**：`dist/RookieView-v0.3.0-win-x64.zip`（17,135,248 B / `f727364c…1833`）、`dist/RookieView-v0.3.0-win-x64-setup.exe`（13,130,034 B / `861c6fa0…9ed47`）、`dist/SHA256SUMS.txt`（`6223d89f…a5bd`）。Release workflow 在干净 runner 上重新构建，官方资产哈希以 §9 为准。

---

## 9. GitHub Actions CI / Release 与正式发布核验

- **CI 流水线（`main @ a354477`，run [`51930737384`](https://github.com/CodingRookie98/RookieView/actions/runs/51930737384)）**：**全绿 success**（创建 `2026-12-26T09:51:37Z`，结束 `10:09:21Z`）：`Windows x64`（`09:51:40Z`–`10:09:21Z`）、`Linux x64`（`09:58:46Z` 成功）、`License & Advisory Gate`（21s）全部 success。
- **Release 流水线（tag `v0.3.0 @ a354477`，run [`51930778862`](https://github.com/CodingRookie98/RookieView/actions/runs/51930778862)）**：**全绿 success**（`09:52:01Z`–`10:11:12Z`）：`Windows x64 release artifacts`（`10:10:32Z` 成功）、`Linux x64 release tarball`（`10:02:14Z` 成功）、`Publish GitHub release and rolling update manifest`（`10:11:11Z` 成功）全部 success。
- **GitHub Release**：[`v0.3.0`](https://github.com/CodingRookie98/RookieView/releases/tag/v0.3.0)，`published_at = 2026-12-26T10:11:06Z`，`draft=false`、`prerelease=false`，经 GitHub `releases/latest` 确认 `v0.3.0` 为当前 latest。官方 5 项资产全部下载到本地：逐项复算 SHA-256 且与 GitHub API `digest`、`size` 及 `SHA256SUMS.txt` 4 条记录一致：
  - `RookieView-v0.3.0-win-x64.zip`（17,121,250 B）：`4b9d91d2609d590b40f138688794a925b3ca28ababa96f742b5e215b85f73c47`
  - `RookieView-v0.3.0-win-x64-setup.exe`（13,105,654 B）：`77e87a40ce8625767756ed9b30ced1bba1cf7dfc30d6ad144eaf179f801bdebd`
  - `RookieView-v0.3.0-linux-x64.tar.gz`（17,576,224 B）：`acc1f605dcc137048975e49eb3858cec1baafbfbecd70959e63064ba42bafa4f`
  - `LibRaw-0.22.3.tar.gz`（612,705 B）：`7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c`（与 `native/THIRD_PARTY_NATIVE.json` 的 `source_sha256` 一致）
  - `SHA256SUMS.txt`（386 B）：`5174fc537bbe7d80e155e2e7e5a2eacf240b7732e16e896dc730dd6980fc17ea`（4 条校验记录）
- **滚动更新清单（`update-manifest`）**：`channels.json`（13,404 B，SHA-256 `c79b217e5ce70208f9bfd226eb15d2aa35cccb17518bedee824f74e650daab04`，`generated_at=2026-12-26T10:11:07Z`）`schema_version: 2`、仅 `stable` 通道、`stable.version = 0.3.0`；三个平台条目 `windows-x64-installer` / `windows-x64-portable` / `linux-x64-tarball` 的 URL / 大小 / SHA-256 与 Release 资产一致，`en` 与 `zh-CN` 更新说明存在。`channels.json.sig`（89 B 文件，base64 解码为 64 B Ed25519 签名）使用仓库内置生产公钥 `fWo0IMuKQCYcGpcfGgIRSOiCPOqe9Xbmhsk2/zUV0SM=`（`crates/rv-core/src/update.rs`）经 Node.js 26 `node:crypto` Ed25519 验证 → **通过**；两条清单资产大小/摘要也与 GitHub API 一致。
- **验证环境与边界**：核验使用从 GitHub 下载的官方资产（不是本地 `dist/` 旧产物）；以上为发布产物完整性与流水线结果核验，不替代 §6 的人工 CUA GUI 点检或 WSL2 `K2`/`K3`。
