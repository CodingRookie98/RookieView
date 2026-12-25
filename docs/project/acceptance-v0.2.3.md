# v0.2.3 验收记录（主包分发 LibRaw 进程隔离 + 日志日轮转/诊断包 + 结构化错误本地化）

> **验收日期**：2026-12-25 · **发布标签 / 提交**：`v0.2.3`（`main @ e7e9d98`，合入 `feat/v0.2.3 @ 5ff4860` 后追加 Linux CI 可执行位修复 `e7e9d98`） · **提交链**：`cb1cd7e`（T-1）、`b1af6a0`（T-2）、`66de490`（`build-libraw.sh` stderr 修复）、`d4e511d`（Linux clippy 修复）、`c3fa2e2`（T-3 + 选项 A `libraw_abi.rs` 修复）、`fd2c1e6`（T-4）、`feb1429`（T-5）、`e6fd83d`（T-6 初版验收）、`4515706`（`BL-064` 同名分组副文件折叠修复）、`479be06`（`diagnostics.rs` 优先保留活跃 `rookieview.log`）、`2ff0f07` / `5ff4860`（验收与 CUA 复测归档）、`e7e9d98`（`build-libraw.sh` `+x` 与 `bash` 调用修复）
> **状态**：**已正式发布（Released）** — GitHub Release [`v0.2.3`](https://github.com/CodingRookie98/RookieView/releases/tag/v0.2.3)（2026-12-25T14:20:59Z）与滚动签名更新清单 `update-manifest/channels.json`（`stable = 0.2.3`）均已上线并核验通过。
> **结论摘要**：新增独立隔离 crate `crates/rv-codec-host` 并随主包分发可替换 `LibRaw 0.22.3`（`LGPL-2.1-only`，双端统一源码编译且零额外外部 DLL/SO 依赖）；端到端实测 64×64 合成 Bayer DNG 解码与畸形 RAW/超时/崩溃隔离全绿；`BL-063` 按日+5 MiB 留 14 份日志轮转、`BL-006` 脱敏诊断包 `.zip`、`BL-013` 19 类错误双语本地化、`BL-043` 删图停幻灯片测试与 Linux 回收站错误细分、`BL-035` 19 RAW 安装器关联与 `BL-009` IPC fuzz 全部交付。零新增外部第三方 Rust crate，`deny.toml` 全局宽松策略零放宽。

---

## 1. 范围、版本同步与白名单修订

- **代码与功能范围**：
  - `T-1`（`cb1cd7e`）：`FormatKind::Raw`（19 扩展名共享常量）、`AppConfig::grouping_preference`、`ImageErrorKind`（19 变体）、`BL-063` `Criterion::AgeOrSize(Age::Day, 5 MiB)` + `KeepLogFiles(14)`、`BL-006` `export_sanitized_diagnostics_zip`、`BL-043` Linux `trash::Error` 分类细化。
  - `T-2`（`b1af6a0` + `66de490` + `d4e511d`）：新建第 6 个 workspace crate `crates/rv-codec-host`（`RVCH`/`RVCR` 二进制 IPC、Windows `LoadLibraryExW` / Linux `dlopen` 加固加载、`LibRaw` 稳定 C ABI、Windows Job Object / Linux `RLIMIT_AS=768 MiB` + `RLIMIT_CORE=0`、超时强杀）、双端 `scripts/native/build-libraw.{ps1,sh}` 与 `native/THIRD_PARTY_NATIVE.json` + 原文 `LICENSE.LGPL`/`COPYRIGHT`。
  - `T-3`（`c3fa2e2`）：`RawHostDecoder`（非 RAW 100% 透传零子进程、`128 MiB` 文件上限）、`RawMetadataExtractor`、RAW 缩略图串行快速路径、`HostPlatform::export_diagnostics_bundle` 接缝、便携更新白名单追加 `rv-codec-host.exe` 与 `raw_r.dll`、3 份畸形 RAW 夹具与 64×64 合成 Bayer DNG 端到端测试、`fuzz/fuzz_targets/fuzz_codec_host_protocol.rs`。
  - `T-4`（`fd2c1e6`）：`BL-013` 19 类错误中英 FTL 映射（`error_format.rs`）、`BL-047` `Settings → 查看与交互` `JPEG 优先 / RAW 优先` 切换与 `PairedIndex`/删除联动、`BL-006` `Settings → 诊断`「导出脱敏诊断包」异步按钮与 Toast、`BL-043` `handle_delete_effect` 停幻灯片无头回归测试。
  - `T-5`（`feb1429`）：升版 `0.2.3`、`release-notes/v0.2.3.json`、`rookieview.iss`（UTF-8 with BOM，打包 `rv-codec-host.exe` + `raw_r.dll` 与 19 RAW 关联）、`package-win.ps1`、`check-release-hardening.ps1`（4 二进制扫描）、`v011-shell-registration.ps1`（20 ProgID / 47 扩展名）、`.github/workflows/{ci,release}.yml`（含 Release 附带 `LibRaw-0.22.3.tar.gz` 源码包）、`THIRD_PARTY_LICENSES.txt`/`NOTICES`、`CHANGELOG`/`README`/`installation-and-data.md` 与 `ADR-0006` 文末修订注记。
- **白名单修订记录**：
  - `T-2`（Lead 批准）：在 `deny.toml` `[licenses].exceptions` 仅追加 1 行 `{ allow = ["GPL-3.0-only"], name = "rv-codec-host" }`（对应新增第 6 个自有 workspace crate，全局 `allow` 零放宽）。
  - `T-3`（Lead 批准选项 A）：增补 `crates/rv-codec-host/src/libraw_abi.rs`，修复真实合成 DNG 端到端测试暴露的 `libraw_adjust_sizes_info_only` 置位导致 `libraw_unpack` 返回 `LIBRAW_OUT_OF_ORDER_CALL (-4)` 的状态机缺陷，拆分 `open_buffer_only` 并按 `max(iwidth, raw_width)` / `max(iheight, raw_height)` 做解包前内存预检。

---

## 2. 自动化门禁与跨平台验证

### 2.1 Windows Tier 0、原生构建与发版打包校验

| 命令 | Exit Code | 结果摘要 |
| :--- | :---: | :--- |
| `scripts/native/build-libraw.ps1` | 0 | 校验 `LibRaw-0.22.3.tar.gz`（SHA-256 `7edf96c5…`）与 `LibRaw-cmake`（`3cd218bf…`），产出 `target/native-libraw/raw_r.dll`；`dumpbin /dependents` 仅 14 个 Windows 系统 + MSVC CRT DLL（零 `lcms2`/`libz`/`jasper`/`jpeg`/`gomp`） |
| `scripts/ci/local-check.ps1`（前置 `nasm-2.16.03`） | 0 | `fmt` / `clippy --workspace --all-targets --all-features --locked -- -D warnings` / `test --workspace --locked` / `build --release -p rv-app --locked` 全部通过 |
| `cargo build --release -p rv-codec-host --locked` | 0 | 产出 `target/release/rv-codec-host.exe` |
| `cargo test -p rv-app --test raw_host_integration --locked -- --nocapture` | 0 | 6/6 PASS：`LibRaw 0.22.3-Release (isolated)` 端到端解出 64×64 DNG (`16384 B RGBA8`)、非 RAW 零子进程、超时/崩溃/超限帧与 3 畸形 RAW 全部隔离 |
| `cargo test -p rv-codec-host --locked` | 0 | 9 unit + 6 integration = 15/15 PASS |
| `cargo test -p rv-ui --locked` | 0 | 全 15 套件 157/157 PASS（含 `i18n_contracts` 5/5、`theme_contracts` 2/2、`icons_contracts` 8/8、`v023_t4_ui` 5/5、`shell_delete` 停幻灯片 3/3） |
| `scripts/release/check-release-hardening.ps1 -BinDir target/release` | 0 | `rookieview.exe` 含生产公钥；4 个二进制（含 `rv-codec-host.exe`）零调试标记 |
| `scripts/release/package-win.ps1 -Version 0.2.3` | 0 | `BL-064` + `479be06` 修复后最新产物：`RookieView-v0.2.3-win-x64.zip`（SHA-256 `0ce0e50f9ee058a8bda010495f352440a2d974a15295fa5f6b732e568f2ab089`，扁平 11 文件）；`RookieView-v0.2.3-win-x64-setup.exe`（SHA-256 `a874cd67d12f1736832999801a0fcee44b6e9ed868528f53dbb5e84e81233e88`） |
| `python -m unittest scripts/release/test_generate_latest_json.py` | 0 | 20 tests OK（含 `LibRaw-0.22.3.tar.gz` 混入 `SHA256SUMS.txt` 兼容测试） |
| `python scripts/release/generate-latest-json.py --check-release-notes release-notes/v0.2.3.json --version 0.2.3` | 0 | 双语发布说明与版本号校验通过 |
| `cargo deny --locked check` & `cargo audit` | 0 | `advisories ok, bans ok, licenses ok, sources ok`；`cargo audit` 0 漏洞（2 个既有 `paste`/`ttf-parser` unmaintained warning） |

### 2.2 WSL2 `ubuntu_dev` 节点 1 与节点 2（原生 ext4）

- **LibRaw 0.22.3 源码构建（`scripts/native/build-libraw.sh`）**：Exit 0，产出 `target/native-libraw/libraw_r.so`（`1,394,544 B`），`ldd` 仅系统运行库，零禁用第三方库。
- **节点 2 全量门禁（`check/v0.2.3-node2 @ feb1429`）**：
  - `cargo fmt --all -- --check`：Exit 0
  - `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`：Exit 0
  - `cargo test --workspace --locked`：Exit 0（含 Linux `rv-codec-host` `rlimit`/`dlopen` 真实 `libraw_r.so` 探测与 Linux `platform::delete` 7/7）
  - `cargo build --release -p rv-app -p rv-codec-host --locked`：Exit 0
  - `cargo deny --locked check`：Exit 0
  - `cargo +nightly fuzz run fuzz_codec_host_protocol -- -max_total_time=30`：**Exit 0 — `4,956,341 runs in 31s`，`cov: 147 ft: 184`，0 crash / 0 leak（`WSL2_FUZZ_PASS`）**。

### 2.3 Windows Tier 2 实机冒烟脚本（`target/release/rookieview.exe`）

产物位于本地忽略目录 `qa-cua/runs/2026-12-25-v0.2.3-t6-windows/`：

| 脚本 | 结果 | 关键实测 |
| :--- | :---: | :--- |
| `scripts/qa/s3-acceptance.ps1` | **PASS 4/4** | 版本 `RookieView 0.2.3`；12 图导航 8 项键位全通；missing/corrupt 错误保护 2/2；cleanup 无残留 |
| `scripts/qa/s2-acceptance.ps1` | **3/4 PASS（T-03 既有 `BL-058` 抖动）** | 版本 `RookieView 0.2.3`、zoom（9 distinct/+4/-8）、cleanup 全 PASS；WSL2 刚停复跑 `first_frame = 1017.4 / 974.4 / 1023.7 ms`（median `1017.4 ms`，`window_created = 821–834 ms`，`decode_ms = 97.1–113.2 ms` 正常无退化，与历史 `BL-058`/`BL-005` 一致；首轮 WSL2 高负载期 median `1694 ms`） |
| `scripts/qa/v010-smoke.ps1` | **T-05/T-06/Input/Cleanup 全 PASS（T-03 既有抖动）** | `T-05` maxPeak **`366.89 MiB`**（≤ 512 MiB，优于 `v0.2.2` `370.36 MiB`）；`T-06` `renderPass=True`、`p95GpuSteady = 8.275 ms`（≤ 16.7 ms）；Input zoom/pan/Esc(exit=0) 与 cleanup(residual=0) 全 PASS；复跑 T-03 median `1111.3 ms`（属既有 `BL-058`） |

---

## 3. 独立对抗审查（`dual-round-review` Full + Scoped Delta）

- **R1 红队深审**（独立隔离只读 subagent，范围 `1f9b042..feb1429`）：**`Verdict: PASS`**（0 P0/P1 阻断项）。
- **R2 元架构师终审**（独立隔离只读 subagent，针对 IPC 管道读写线程防死锁、Job Object / `rlimit` 句柄与上限、`LibRawProcessedImage` 16B 偏移布局、`release.yml` 源码拷贝路径、便携白名单与回滚、`RawFirst` 分组、19 类本地化错误及删除停幻灯片路径逐项独立复核）：**`Verdict: PASS`**（🔴 Blocker `0` · 🟡 Suggestion `0` · ⚪ Dismissed `4`）。
- **Scoped Delta 复核（`BL-064` 修复 `e6fd83d..4515706`）**：独立隔离只读 subagent 复核 **`Verdict: PASS`**（0 阻断），确认 `ViewerSession::source_files` + `collapse_paired_files` 根治分组折叠缺口且在启动预解、排序、书签、双页、导航器与删除联动中零次生回归。

---

## 4. CUA 实机 GUI 点检与未覆盖项

- **已通过的 CUA 实机点检**（本地 `qa-cua/runs/2026-12-25-v0.2.3-gui/report.md`）：
  - ① **设置 → 诊断 → 导出脱敏诊断包**：**PASS**（两次导出成功、中文 Toast、ZIP 含 `summary.txt` / `config-sanitized.json` / `logs/rookieview.log`、`LibRaw Status: LibRaw 0.22.3-Release (isolated)`、路径脱敏 `<redacted>.CR2`/`.jpg`、敏感词零命中）；
  - ② **真实相机 RAW 打开 + RawFirst 折叠复测**：**PASS**——Canon EOS 350D `.CR2` 经隔离 LibRaw 解出 `3456×2304 (RAW)`（~1582 ms）且中文 EXIF 正常；`BL-064` 修复后用最新 `dist/RookieView-v0.2.3-win-x64.zip`（SHA-256 `0ce0e50f…`）复测：分组 OFF `02_pair.CR2 [2/4]`/导航器 4 行（CR2、JPG 并列）→ 开启分组 `JPEG 优先` 自动转 `02_pair.JPG [2/3]`、导航器 3 行仅 `02_pair.JPG`（`→` 跳过隐藏 CR2）→ `RAW 优先` 自动重解码 `02_pair.CR2 [2/3]`、导航器 3 行仅 `02_pair.CR2`（`→` 跳过隐藏 JPG）→ 切回 JPEG 优先恢复 JPG 单行、取消分组恢复 4 行基线；`group_paired_files` / `grouping_preference` 便携配置同步持久化，复测期间诊断导出脱敏快检仍 PASS。证据：本地 `qa-cua/runs/2026-12-25-v0.2.3-gui-recheck/report.md`；
  - ③ **损坏图中文结构化报错**：**PASS**（文本伪装 JPG →「文件内容与扩展名格式不匹配」，16 B 截断 CR2 →「图片数据已截断或损坏」，`→` 恢复有效图）。
  - 边界观察 `BL-065`（1 KiB 截断 JPEG 由既有 `image`/`zune-jpeg` 容错解成纯灰）已登记 Open 留后续版本评估，不阻塞 `v0.2.3`。
- **其余未自动覆盖项**：
  1. **`scripts/qa/v011-shell-registration.ps1` 实机注册表安装/卸载**：本机存在用户自用安装版，未覆盖宿主现用安装。
  2. **本机空闲态 `T-03` 复测**：紧随 WSL2 满载后 `decode_ms`（`97–113 ms`）、`T-05`（`366.89 MiB`）与 `T-06`（`8.275 ms`）均无退化。

---

## 5. GitHub Actions CI / Release 与正式发布核验

- **CI 流水线（`main @ e7e9d98`）**：Run [`51792589095`](https://github.com/CodingRookie98/RookieView/actions/runs/51792589095) **全绿通过**（`Windows x64` 10m42s、`Linux x64` 7m1s、`License & Advisory Gate` 18s）。
- **Release 流水线（`tag v0.2.3 @ e7e9d98`）**：Run [`51796157139`](https://github.com/CodingRookie98/RookieView/actions/runs/51796157139) **全绿通过**（21m15s，`Windows x64 release artifacts`、`Linux x64 release tarball`、`Publish GitHub release and rolling update manifest` 全部 `success`）。
- **正式发布产物核验**（[`v0.2.3`](https://github.com/CodingRookie98/RookieView/releases/tag/v0.2.3)，`2026-12-25T14:20:59Z`）：
  - `RookieView-v0.2.3-win-x64.zip`（`16,825,773 B`）：SHA-256 `ed6490bebf51122b853e83495f2777711cee8c5f887e885e90495f5ec0a59a1f`
  - `RookieView-v0.2.3-win-x64-setup.exe`（`12,911,182 B`）：SHA-256 `74f9372c83585bc56b59394a9af9364daffd083cc213ad140175b66a88a23b70`
  - `RookieView-v0.2.3-linux-x64.tar.gz`（`17,304,384 B`）：SHA-256 `c0532249827c6135a17d4f17d5c65bb491f2cbebb40d325131c8d5fbc458cd15`
  - `LibRaw-0.22.3.tar.gz`（`612,705 B`）：SHA-256 `7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c`（与 `native/THIRD_PARTY_NATIVE.json` 锚定值完全一致）
  - `SHA256SUMS.txt`（`386 B`）：已发布；滚动更新清单 `update-manifest/channels.json`（`schema_version: 2`, `stable.version: "0.2.3"`，三平台 URL/大小/SHA-256 一致，双语更新说明与便携升级提示完整）与 64B Ed25519 签名 `channels.json.sig` 已同步上线。
