# v0.2.1 验收记录（纯加固、大文件瘦身与可测性闭环）

> **验收日期**：2026-12-22 · **分支**：`fix/v0.2.1-hardening`（基线 `main@7b24db0`） · **实现提交**：`f672827`（T-0）、`80c3c1a`（T-1）、`4b3caf0`（T-2）、`67a4781`（T-3）、`2961b82`（T-4）、`1fa9f1c`（T-5 元数据/文档/验收）、`f8c626a`（BL-060 vendored rav1d 修复）；**tag `v0.2.1` = `f8c626a`**。
> **结论摘要**：Tier 0、Windows 局部实机（BL-057 / BL-053 + v0.2.0 §8 / BL-051 / BL-059 H1–H3）、打包与 v0.2.0→v0.2.1 升级、WSL2 K1/cargo-deny 均通过；独立 R1 审查发现 2 个 P1（R1-1 缩略图失败态 UI 锁死、R1-2 AVIF mono+alpha 估算不足）与 1 个 P2（R1-3 JXL 输出缓冲低估）已在 T-5 修复并经 Scoped Delta 复核 PASS。**WSL2 fuzz 修复 selector 种子后暴露的 `BL-060`（`rav1d 1.1.0` 上游 abort/96B 泄漏）**已按用户批准以 vendored 同版本 `rav1d` 补丁闭环（独立 Delta 复核 PASS）：WSL2 30s fuzz **Exit 0**（10,788 runs、cov 19910、0 crash/leak），原 crash/leak 产物单独执行均 Exit 0。**已按用户确认合入 `main`（`f8c626a`）、打 annotated tag `v0.2.1` 并推送**；GitHub Actions Release run `51103644070` success，GitHub Release `v0.2.1` 已发布（https://github.com/CodingRookie98/RookieView/releases/tag/v0.2.1），CI run `51103642874` success；详见 §8。

---

## 1. 范围与版本同步

- 版本：工作区 `Cargo.toml` 与 `Cargo.lock` 中 5 个 workspace crate 均为 `0.2.1`；外部依赖版本零新增/零升级。经用户批准突破本轮“零升级”约束但保持同版本修补：`vendor/rav1d` 为 crates.io `rav1d 1.1.0`（BSD-2-Clause）加两处有记录补丁，根 `Cargo.toml` 与 `fuzz/Cargo.toml` 通过 `[patch.crates-io]` 指向该目录；`Cargo.lock` 仅移除 `rav1d` 的 source/checksum，版本与依赖树未变。补丁见 `vendor/rav1d/PATCHES.md`：回移上游 commit `6c6f463`（#1497 `frame_hdr` 错误路径 abort）并本地修复 #1522（`dav1d_picture_unref` / 失败 `dav1d_get_picture` 的 96B `itut_t35` Arc 泄漏）。
- 安装器：`installer/windows/rookieview.iss` `AppVersion = "0.2.1"`。
- 公开文档：`CHANGELOG.md` 新增 `[0.2.1]` 并修正 `[0.2.0]` JXL 措辞；`README.md` / `README.zh-CN.md` 徽章升至 `v0.2.1`、LibRaw 排期改为 `v0.2.2`；`release-notes/v0.2.1.json` 中英完整并已嵌入 `update.rs`；`scripts/release/test_generate_latest_json.py` 仓库一致性断言更新至 `0.2.1`。
- 跨平台修正：`crates/rv-app/tests/persistence_and_updater/persistence.rs` 的 `Path` import 仅在 `#[cfg(target_os = "windows")]` 下引入，修复 WSL2 clippy 的 `unused import`（Windows 行为不变）。

## 2. 自动化门禁

### 2.1 Windows Tier 0 与发布门禁

| 命令 | Exit Code | 结果摘要 |
| :--- | :---: | :--- |
| `pwsh -NoProfile -File scripts/ci/local-check.ps1`（nasm 2.16.03 前置） | 0 | fmt/clippy `-D warnings`/workspace tests（含 R1 与 rav1d 回归；1 个既有 GPU smoke ignored）/release build 全部通过；R1 修复及 vendored rav1d 补丁后分别复跑 Exit 0（最终 release `rookieview.exe` 37,270,528 bytes，SHA-256 `cf5f839e3da778b53f434f6828f3c18e4354f982e0bbf2b262b8fb547d98475f`；vendored rav1d 上游源码保留其既有 rustc warnings，workspace clippy Exit 0） |
| `cargo build -p rv-app --features test-update-override --locked`（经 vcvars64） | 0 | debug override 二进制可构建；`updater_test_override` 单测 9 passed |
| `cargo check --release -p rv-app --features test-update-override --locked` | 101（预期） | `compile_error!("feature ... must never be enabled in release builds")` 命中，release 反向门禁有效 |
| `pwsh -File scripts/release/check-release-hardening.ps1 -BinDir target/release` | 0 | `rookieview.exe` 含生产公钥 `fWo0IMuKQCYcGpcfGgIRSOiCPOqe9Xbmhsk2/zUV0SM=`；三个二进制均无 debug override 标记；负向自测（注入标记/删公钥）均 Exit 1 |
| `cargo-deny --locked check` | 0 | `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo-audit audit` | 0 | 0 漏洞；2 条既有 allowed unmaintained 警告：`paste`（RUSTSEC-2024-0436）、`ttf-parser`（RUSTSEC-2026-0192） |
| `python -m unittest scripts/release/test_generate_latest_json.py` | 0 | Ran 19 tests，OK（含 release workflow 禁止 `--features` 静态断言） |
| `python scripts/release/generate-latest-json.py --check-release-notes release-notes/v0.2.1.json --version v0.2.1` | 0 | 中英双语、版本与发布说明校验通过 |

说明：首次发布打包时 `check-release-hardening.ps1` 实际拦截了内嵌 release notes 中出现的调试环境变量/feature 名（`release-notes/v0.2.1.json` 文本随二进制内嵌），已改为不含敏感标记的表述后重编，扫描 Exit 0；这正是 T-4 双重门禁的价值验证。

### 2.2 WSL2 `ubuntu_dev`（K1 + cargo-deny + fuzz）

- 环境：WSL2 Ubuntu 24.04，`rustc/cargo 1.100.1`，`NASM 2.16.01`，`cargo-deny`，`cargo-fuzz` + nightly 1.103.0；在原生 ext4 `/home/hui/workspace/projects/RookieView` 上，基于 `2961b82` + T-5 工作树补丁验证。
- `cargo fmt --all -- --check`：Exit 0。
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`：首次因 `persistence.rs` 在非 Windows 下 `Path` 未使用 Exit 101；按 `#[cfg(target_os = "windows")]` 修正后 Exit 0（0 warning）。
- `cargo test --workspace --locked`：Exit 0（50 个 test result 段全部 ok，0 failed；含 R1 回归）。
- `cargo build --release -p rv-app --locked`：Exit 0（R1 修复后最终 ELF `target/release/rookieview` 42,886,928 bytes，SHA-256 `63ed8279920cb8a2221471754c60413a79f3295497f074d7a0c47cf7433aa47e`）。
- `cargo deny --locked check`：Exit 0（四项 ok）。
- 注：R1 修复后按 `sync-r1-and-run-k1.sh` 复跑 fmt/clippy/test/release build/deny，全部 Exit 0。
- `cargo +nightly fuzz run decode_bytes ... -- -max_total_time=30 ...`（vendored rav1d 补丁前历史证据）：
  - 首次（默认 LSan）Exit 1：`LeakSanitizer: 96 byte(s) leaked in 2 allocation(s)`（`dav1d_picture_unref` 默认 `itut_t35` Arc，`leak-f031209bd7eb721a440ded3b6390a063aef990a5`）。
  - 二次（`-detect_leaks=0`）Exit 1：`#13 INITED cov: 14305 ft: 14304`，378 units 后 `rav1d-1.1.0/src/decode.rs:4997` `on_error` `Option::unwrap() on None` → 跨 `extern "C"` non-unwinding SIGABRT（`crash-16eaa11ec5490b51c3e2785c6195aa64bb3e1168`）；正常 unwind probe 同样 abort。历史日志 `fuzz_decode_bytes.log`、`fuzz_decode_bytes_noleak.log`、`probe_crash.log` 保留。
- **BL-060 修复后（最终）**：`cargo +nightly fuzz run decode_bytes ... -- -max_total_time=30 -timeout=25 -rss_limit_mb=2048 -print_final_stats=1` **Exit 0**（重编日志确认 `Compiling rav1d v1.1.0 (.../vendor/rav1d)`）：
  - `#15 INITED cov: 14240 ft: 14256`（仍显著高于历史 `98`）；`#10788 DONE cov: 19910 ft: 31820 corp: 846/173Kb exec/s: 348 rss: 280Mb`；`number_of_executed_units: 10788`、`average_exec_per_sec: 207`、`new_units_added: 1094`、`peak_rss_mb: 280`；**0 crash / panic / LeakSanitizer / OOM / timeout**。
  - 原始 `crash-...` 与 `leak-...` 产物单独 `decode_bytes -runs=1` 各 **Exit 0**（`artifact_crash_fixed.log`、`artifact_leak_fixed.log`）；证据 `qa-cua/runs/2026-12-22-v0.2.1-t5-wsl/fuzz_decode_bytes_fixed.log`。
  - patched `rav1d` 工作树还包含新增回归夹具 `crates/rv-image/tests/fixtures/bad/avif_rav1d_frame_error.avif`（原 crash 产物去首字节 selector）与 `avif_strict_obu.rs` 断言返回 `ImageError::Decode` 而非 abort；5/5 通过。
  - `BL-060` 已在 `docs/project/backlog.md` 移入 Closed；根与 fuzz 工作区补丁一致性经独立 Delta 复核 PASS。

## 3. Windows 局部实机验收（CUA）

证据截图位于 `qa-cua/runs/2026-12-22-v0.2.1-t5-windows/shots/`（隔离 portable 副本，未修改用户主配置）。

### 3.1 BL-057（胶片条失败态 + 热替换）

- 打开含 `broken.png`（无效内容）与 `valid.png` 的目录，按 `Enter` 打开文件导航器：坏图槽位显示 Unavailable/破损图片图标而非空白，合法槽位显示真实缩略图（`02-thumbs-broken-unavailable.png`）。
- 初版实机中把 `broken.png` 热替换为 `valid.png` 字节，关闭并重开导航器后恢复彩色缩略图（`03-thumbs-hot-replaced.png`）；R1-1 指出仅轮询时 `thumbnail_failures` 会跳过已失败路径导致同窗口不恢复。修复后（poll 不再跳过 failure，`Pending` 时按当前 generation 重新 `request_window`）在**最终 release 二进制**上重跑：保持导航器打开、不关闭不重开，热替换后 3s 内槽位自动恢复彩色缩略图（`22-r1-live-broken-placeholder.png`、`23-r1-live-hot-replaced-recovered.png`）。

### 3.2 BL-053 + v0.2.0 §8 观察

- `sample.jp2`：EXIF 浮层与 Meta Information 均显示规范名 `JPEG 2000`（`04-meta-jpeg2000.png`）；`format_test.jpg` 显示 `JPEG`（`05-meta-jpeg.png`）。
- 缩至 240×180 逻辑尺寸（物理窗口 364×272，150% DPI + 边框）：Meta Information 弹窗自适应在窗内、无溢界（`06-meta-small-240x180.png`、`07-small-window-before-meta.png`）。
- 坏图 `broken.png` 错误态 EXIF 浮层显示 `Modified 2026-12-22 13:08:05 UTC`，不再出现 `unix:<秒>`（截图中可见）。
- 开启同名分组后执行 Copy to：toast 单条显示 `Copied to copy_dest; companion files kept in place and were not copied: photo.cr2`，位于 Copy to 面板左侧、不遮挡面板标题；目标目录仅写入 `photo.jpg`（`08-copy-panel-grouped.png`、`09-copy-companion-skipped-toast.png`）。

### 3.3 BL-051（异步 PairedIndex / 分组交互）

- 开启 `group_paired_files` 打开 `group/photo.jpg`：导航器立即显示 `JPG + CR2` 与 `PSD + CLIP` 徽章、CLIP 伴生提示，排序/打开无卡顿（`12-navigator-en-badges.png`）。
- 设置中切换 English → 简体中文：设置页即时切换，导航器徽章保持语言无关（`JPG + CR2` / `PSD + CLIP`）且伴生提示中文化（`10-settings-zh-instant.png`、`11-navigator-zh-badges.png`）。
- `Delete` 删除确认强制列出 `photo.jpg` 与 `photo.cr2` 并说明仅删除主图、伴生文件安全保留（`13-delete-confirm-paired.png`）；按 `Esc` 取消未删除任何文件。
- Copy to 与 Move 均验证：Copy 保留源伴生文件；Move 将主图移至目标并保留源 `photo.cr2`，toast 单条显示 `已移动到 copy_dest；伴生文件保持原位，未连带移动：photo.cr2`（`09-copy-companion-skipped-toast.png`、`14-move-companion-skipped-toast-zh.png`）。

### 3.4 BL-059（debug feature 二进制 H1–H3 实机）

使用 `target/debug/rookieview.exe`（`--features test-update-override`）+ 本地测试 Ed25519 私钥签名的 `channels.json` / `channels.json.sig`，经 `RV_TEST_UPDATE_PUBLIC_KEY_B64` 与 `RV_TEST_UPDATE_MANIFEST_FILE` 注入；配置 URL 保持合法 `https://` 占位。

- **H1 Stable 不提示 Preview**：manifest stable `0.2.1` + preview `0.3.0-preview.1`；Stable 自动检查后 Settings 显示 `You are up to date.`、无更新横幅；`last_update_check_unix_secs` 更新、`update_fail_count=0`（`15-h1-stable-up-to-date.png`）。
- **H2 Preview 与防降级**：切换 Preview 后手动检查（绕过 24h 冷却）显示 `[Preview] Update available: v0.3.0-preview.1` 横幅及 Settings 状态（`17-h2-preview-banner.png`）；将 manifest 的 preview 改为旧版 `0.1.9`、stable 为 `0.2.1` 后重启自动检查：无更新提示、无降级（`19-h2-no-downgrade.png`）。
- **H3 Skip Version 与 24h 冷却**：点击 `Skip Version` 后横幅消失，`config.json` 写入 `"skipped_version": "0.3.0-preview.1"`（`18-h3-skip-before.png`）；在 24h 冷却窗口内重启不提示（`21-h3-restart-before-manual.png`）；点击 Settings → `Check for Updates` 手动检查绕过冷却（`last_update_check_unix_secs` 从 `1797945756` 更新到 `1797945855`）并再次显示 Preview 横幅，反馈清晰（`20-h3-manual-bypass.png`）。注：手动检查按设计绕过 `skipped_version`（`client.rs` `if !manual && skipped...`）。

## 4. 性能、导航与 T-4 启动分段

### 4.1 T-4 诊断（`RV_TIMING=1`，release 0.2.0 阶段构建，Case 2 证据）

- `v010-smoke.ps1 -Runs 5`（默认 Cooldown 0）：median `797.6ms`，worst `1195.1ms`；`-CooldownMs 1000`：median `799ms`，worst `840ms`；`s2-acceptance.ps1 -Runs 5`：median `799.8ms`，worst `808.9ms`（全部通过）。
- 分段：`initial_decode_done decode_ms=80–94` 在 `app_run_entered` 之前完成；`before_app_run → app_run_entered` 约 `570–610ms`（GPUI `application().run` 内部）；`window_created → first_frame_with_image` 约 `90–160ms`；`first_render_gate` 后 `wgpu_init_start` 才启动，未与 `initial_decode` 重叠。冷启动首次 `wallSpawnToFirstFrameMs` 5336.4ms vs in-process 1195.1ms（差 4141.3ms，OS 加载/Defender 类抖动），其余 `wall - firstFrame` 约 47–85ms。
- 结论：不满足 Case 1（wgpu_init_start 早于 first_frame_with_image 且与 initial_decode 重叠）；按计划不修改 GPUI 内部/不放宽 1000ms 门限，保留 BL-005/BL-058 Open 并原样记录。

### 4.2 T-5 性能与导航脚本（v0.2.1 release）

- `v010-smoke.ps1 -Runs 5` 首次：**FAIL** T-03 median `1051.7ms` / worst `1306.6ms`（runs 998.5 / 948.8 / 1051.7 / 1306.6 / 1154.1）；T-05 maxPeak `368.45 MiB` PASS；T-06 `renderPass=True`（`p95GpuSteady=7.218ms`，`p95All=20.575ms`）；Input/Cleanup PASS。短休后重跑：**PASS** T-03 median `896.9ms` / worst `999.8ms`；T-05 `368.95 MiB`；T-06 `p95GpuSteady=9.319ms`（`p95All=20.146ms`）。该抖动与 BL-058 一致，仍保留 Open。
- `s2-acceptance.ps1 -Runs 3`：**PASS 4/4**，version `RookieView 0.2.1`；first-frame median `949.7ms` / worst `1048.2ms`；zoom/cleanup 通过。
- `s3-acceptance.ps1`：**PASS 4/4**，12 图导航 8 项键位（End/Home/Left/Right/PageDown/PageUp）、missing/corrupt 错误保护、cleanup 全部通过；含打开图→翻页→Esc 退出 0 的最小主链路。

## 5. 打包与 v0.2.0 → v0.2.1 升级实测

- `pwsh -NoProfile -File scripts/release/package-win.ps1 -Version 0.2.1`：Exit 0；自动调用 `check-release-hardening.ps1` 通过；生成：
  - `dist/RookieView-v0.2.1-win-x64-setup.exe`（vendored rav1d 补丁后最终重打包：12,515,894 bytes，SHA-256 `bf1c86fe2e7ba1d0ca2e3741997c46b2c235ff761a58e591e238b8f5c376893a`）
  - `dist/RookieView-v0.2.1-win-x64.zip`（15,788,966 bytes，SHA-256 `937c414036a85af5a8b5eb05eb3b02e99b463fa6486e977a29a9f5f6464fb98f`）
- `v012-updater-and-installer.ps1 -OldVersion 0.2.0 -NewVersion 0.2.1`：**PASS 6/6**（旧安装/静默升级与配置保留/卸载保留用户数据/便携 helper PE GUI 无 UPX/便携白名单替换与旧文件清理）；R1 修复后与 BL-060 补丁后最终制品均重跑 PASS 6/6；输出 `scripts/qa/out/v021-updater-and-installer.json`。

## 6. 独立 R1 审查（dual-round-review）

- **R1（独立红队，`r1-red-team`）**：首轮裁决 `BLOCKED`，报出 3 项确凿缺陷：
  - `R1-1`（P1，T-1 引入）：`shell_thumbnails.rs` 的 `poll_thumbnail_frames` 对 `thumbnail_failures` 直接 `continue`，刷新窗口时 failure 集合被保留，导致坏图热替换后即使 pool 已解码 Ready，UI 仍永久显示 Unavailable，直到关闭/滚出窗口。
  - `R1-2`（P1，T-2 新增估算）：`avif_native_bytes_per_pixel` 的 `out_bpp` 先命中 `meta.monochrome`，monochrome+alpha 主图按 Gray 1/2 B/px 而非 RGBA 4/8 B/px 估算；合法 12-bit 单色+alpha 高分辨率图可超 512 MiB 预算。
  - `R1-3`（P2，T-2 估算遗漏）：JXL 预检只按 working_bpp + 4 B/px RGBA8，未计入 `JxlDecoder::color_type()` 的 Rgba16/Rgba32F 输出缓冲与渲染缓冲并存，4300×4400 Modular 等合法高位深图可超预算。
- **修复**：
  - R1-1：新增 `apply_thumbnail_outcome` 状态迁移（Ready/Failed/Pending），poll 不再跳过 failure 路径；failure 路径返回 Pending 时以当前 generation 重新 `request_window`；补 2 个单测；最终 release 实机验证同窗口热替换 3s 内自动恢复（截图 22/23）。
  - R1-2：调整 `out_bpp` 分支顺序（alpha 平面 1/2、monochrome+alpha 4/8、monochrome 无 alpha 1/2 B/px）；单测补 12-bit mono+alpha=10、无 alpha=4、alpha 平面=4。
  - R1-3：预检前构造 `JxlDecoder` 查询 `color_type().bytes_per_pixel()`，按 `output_bpp.saturating_sub(4)` 加入输出缓冲余量（Rgba16 +4、Rgba32F +12、Rgba8 +0）；新增 `output_extra_bytes_per_pixel` 单测与 32×32 Modular Rgba16/Rgba32F JXL 夹具及 `max_decode_alloc=30000` 拒绝回归（默认限额可解码）；同步 release notes/README/CHANGELOG 输出缓冲说明。
- **Scoped Delta 复核 1（R1 修复，同一独立 `r1-red-team`）**：裁决 **PASS（0 个 P0/P1，未发现新缺陷）**，确认 R1-1/R1-2/R1-3 全部闭环。
- **Scoped Delta 复核 2（BL-060 vendored rav1d 补丁，同一独立 `r1-red-team`）**：裁决 **PASS（0 个 P0/P1）**。核验结论：`vendor/rav1d` 与 crates.io 1.1.0 仅 `src/decode.rs`、`src/lib.rs` 两处不同；C ABI 生命周期无 double-free/UAF，`dav1d_get_picture` 成功移动、失败丢弃并写全零 `Dav1dPicture::default()`，`dav1d_picture_unref` 先归还旧引用再写全零结构；`on_error` 时序与 `rav1d_decode_frame_exit` 一致；根与 fuzz 工作区补丁生效且依赖树未变；回归夹具确为原 crash 产物去 selector 且断言 `Decode` 错误。

## 7. 未覆盖边界、遗留与放行结论

- **BL-060（已闭环，Closed）**：`rav1d 1.1.0` 上游畸形 AVIF abort（非 unwind 跨 FFI）与合法 AVIF 96B LSan 泄漏，已按用户批准以 vendored 同版本 `rav1d` 两处补丁修复（见 §1、§2.2、§6）；WSL2 fuzz 30s 冒烟与两个原始产物均通过，不再阻塞发布。
- **保留 Open**：`BL-058` / `BL-005`（T-03 启动抖动仍可复现，T-5 首轮 FAIL/重试 PASS；T-4 已定位主要在 GPUI 内部入口）；`BL-047`（LibRaw 插件按计划推迟 `v0.2.2`）；`BL-009`（持续/CI fuzz 门禁）；其余既有 Open 项未在本次范围。
- **放行结论**：独立 R1、R1 修复 Delta 与 BL-060 补丁 Delta 均 0 P0/P1；`BL-060` 已 Closed；T-5 验证矩阵通过。**验收通过并已发布**：已按用户确认完成合入 `main`（`f8c626a`）、打 annotated tag `v0.2.1` 与 `git push`；GitHub Release 已发布，见 §8。
- **发布后/遗留**：`BL-058`/`BL-005` 启动抖动与 `BL-047`（LibRaw `v0.2.2`）保留 Open；`BL-060` 上游若发布含修复版本，可再切换回 crates.io 源并移除 vendor。
- **已执行的提交**：`f672827`、`80c3c1a`、`4b3caf0`、`67a4781`、`2961b82`、`1fa9f1c`、`f8c626a`；发布后的 §8 回填提交仅更新文档，不改变 tag `v0.2.1` 内容。

## 8. GitHub Release 发布记录（2026-12-23 回填）

- **发布 commit / tag**：发布代码提交 `f8c626a` 已合入 `main` 并打 annotated tag `v0.2.1`；`origin/main` 与 `origin` tag 已推送同步（之后仅追加文档回填提交，不改变 tag `v0.2.1` 指向）。
- **GitHub Actions**：Release run `51103644070`（push tag `v0.2.1`）**success**（Linux x64 / Windows x64 / Publish GitHub release and rolling update manifest 全部 success）；CI run `51103642874`（push main）**success**。
- **GitHub Release**：https://github.com/CodingRookie98/RookieView/releases/tag/v0.2.1 （published `2026-12-22T16:17:31Z`，非 draft / non-prerelease，release notes 3861 字符）：
  - `RookieView-v0.2.1-win-x64-setup.exe`：12,509,754 bytes，SHA-256 `69fc85ec81d4fb8b36f884e792d733caf86a8451d6fc0841bcf56ab619cb79fe`
  - `RookieView-v0.2.1-win-x64.zip`：15,780,250 bytes，SHA-256 `bbb5c0c46832d65b76212a40f5dfde40225bd73bee503fd4993f6e152124fc5d`
  - `RookieView-v0.2.1-linux-x64.tar.gz`：16,314,286 bytes，SHA-256 `0dc747959f9d1a95c7720dd3a6a2483ca319b9e65ed1b12412eb7b42d1939755`
  - `SHA256SUMS.txt`：299 bytes（已下载核对上述资产哈希）。
- **滚动更新清单**：`update-manifest` release 的 `channels.json`（8,432 bytes，`channels.stable.version = 0.2.1`，`generated_at = 2026-12-22T16:17:32Z`）与 `channels.json.sig`（89 bytes）已更新并由发布工作流生成；https://github.com/CodingRookie98/RookieView/releases/tag/update-manifest 。
