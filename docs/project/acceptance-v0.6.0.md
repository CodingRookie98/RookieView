# RookieView v0.6.0 验收记录（`RELEASED` / 已发布）

> **状态**：**`RELEASED` / 已发布（2027-01-02）**。`main` merge commit `598c774` / CI 修复 `9a9b4a7`，annotated tag `v0.6.0`（tag object `104bb3a11211fcb80ba61400ba7a9734866c6f81` → commit `9a9b4a7501e88979eda883cc564f67574bb41cb1`）；GitHub Release <https://github.com/CodingRookie98/RookieView/releases/tag/v0.6.0>（`publishedAt: 2027-01-02T07:50:24Z`，`isDraft: false`，`isPrerelease: false`）与滚动 `update-manifest` 已核验发布（见 §4）。最终 CI Run [`53264003149`](https://github.com/CodingRookie98/RookieView/actions/runs/53264003149) 与最终 Release Run [`53266823559`](https://github.com/CodingRookie98/RookieView/actions/runs/53266823559) **全绿**；初始 CI Run `53261340642` 与 Release Run `53261339880` 因 `wave2c_rar_mock_cli.rs:814` 的宿主机 7-Zip 假定失败，已由 `9a9b4a7` 修复。Wave 4C 最终门禁证据已记录（见 §2.5、§4）；仍有明确边界：`real-RAR5-sample UNVERIFIED`、`R2` `T-03` `1295.2ms > 1000ms`（`BL-058`/`BL-005`）、物理 `>200 nits` 色度实测 `PARTIAL`、真实 `0.3.2 -> 0.6.0` 原地升级未演练、`BL-087` 仍 Open。`release-notes/v0.6.0.json` 的 `published_at` 为 `2027-01-02T00:00:00Z`，正文内容保持已验证内容不变；`README.md` / `README.zh-CN.md` 已重构为精简平台状态表 + `v0.6.0` 新亮点 + 6 大领域功能矩阵 + 精简 Roadmap。已合并的 6 个本地分支（`feat/v0.2.3`、`feat/v0.3.0`、`feat/v0.4.0`、`feat/v0.5.0-hdr-color`、`feat/v0.6.0-archives`、`fix/v0.4.1`）已删除。下一功能阶段为 **`v0.7.0`**（Webtoon 漫画模式 / Minimap / `BL-029` ① / `BL-084` / `BL-085`，见 [roadmap.md](./roadmap.md)）。
> **版本类型**：MINOR（独立功能阶段，严格对齐 [ADR-0001](./decisions/0001-version-numbering.md)、[ADR-0014](./decisions/0014-v0.6.0-archive-viewing-rv-archive-and-sort.md) 与 [roadmap.md](./roadmap.md) 方案 A）。
> **基线与分支**：基于 `main @ cf44235`（`v0.5.0` 已发布 @ `577889a`，`BL-082` 恢复 CI `52697488566` 全绿）切出 `feat/v0.6.0-archives`。

---

## 1. 交付范围与提交清单

| 提交 | 事项 | 主要改动 | 结论 |
| :--- | :--- | :--- | :---: |
| `b2dd252` | **Wave 0** 设计基线与文档同步 | 同步 `v0.5.0` / `BL-082` 状态、登记 `BL-085`、落盘 `ADR-0014`、`ui-spec.md §9`、`2026-12-30-v0.6.0-plan.md` 与 CUA 剧本；清理 `target/debug` 并启用 NTFS 压缩 | **PASS** |
| `a5bef4f` | **Wave 1A** 契约与双语词条 | 类型化 `DocumentRef`、`ImageErrorKind` 归档错误分类（30 项）、排序配置 DTO 与 `en`/`zh-CN` Fluent 词条 | **PASS** |
| `eed51be` | **Wave 1B** 会话/排序/端口接入 | `DocumentList`、`ViewerSession`、自然序与归档头元数据排序、`ArchiveSessionBackend` | **PASS** |
| `2d62b8d` | **Wave 2A** `rv-archive` 脚手架 | 新建 `crates/rv-archive`（零 C 绑定 / 零 `tokio`）、路径清洗、配额/炸弹安全原语与 D-06 门禁 | **PASS** |
| `9baa3ce` | **Wave 2B** 纯 Rust 内置后端 | `ZIP/CBZ`、`7Z/CB7`、`TAR/.tar.gz`（普通文件白名单）支持有限嵌套与双密码 | **PASS** |
| `cdf1b2f` | **Wave 2C** 外部 RAR/CBR 与固实缓存 | 方案 1 外部只读管道、14+ 项 mock CLI 套件、有界进程级固实 7Z 缓存与 Wave 2B 加固 | **PASS**（RAR5 为 **`MOCK-VERIFIED`**） |
| `aa4fc14` | **Wave 3C** 安装器关联（`BL-035`） | `rookieview.iss` 仅注册 6 个原生内置扩展名（`.zip`/`.cbz`/`.7z`/`.cb7`/`.tar`/`.tgz`），右键仅 `Open`、无 `Slideshow`、不注册 `.rar`/`.cbr`/通用 `.gz`、不抢默认应用 | **PASS**（契约级；真机安装/卸载待测） |
| `8438f53` | **Wave 3A** `rv-app` 运行时装配 | 挂载 `rv-archive`、`Job Object` 守护、Windows `StrCmpLogicalW` 与 `ArchiveServicePort` | **PASS** |
| `80cf1c7` | **Wave 3B** `rv-ui` 界面闭环 | 独立密码模态、固实进度与错误引导、高级排序 UI 与归档只读护栏；Zero-Trust 核查修复 6 处问题 | **PASS** |
| `fd39bc1` | **Wave 4** 依赖安全公告修复 | 升级 `zgvariant 2.1.0`、`zbus 5.19.3`/`6.12.0` 修复 `RUSTSEC-2026-0751`/`0752`，`cargo deny --locked check` 零豁免全绿 | **PASS** |
| `9eba438` | **Wave 4** 红队 H1–H3 / M1 / M3 与加固 | 注入 `PlatformNaturalComparator` 至会话与 `with_open_list_sorted`；外部 RAR/CBR stdout 接入 `read_bounded` 与压缩比限额并保留 `None` size；新增 `open_seq` 防过期回调、双页 decode cancel 分离、保留 `open_stack` 与外层格式、消除双重 `list_archive`、归档禁用磁盘 animation probe、动态注册表缓冲与 `RandomState` 缓存标签；修正 `wave2c` 超时测试计时位置 | **PASS** |
| *本轮 Wave 4A/4B 提交* | 版本与文档预备 | `Cargo.toml` / `Cargo.lock`（7 个 workspace crate）、`rookieview.iss`、`release-notes/v0.6.0.json`、`host_adapters.rs`、`test_generate_latest_json.py`、`CHANGELOG.md`、`README*.md`、`docs/**`（含登记 `BL-086`） | **PASS**（Win+WSL2 K1–K2 全绿；后经 `598c774` 合入 `main` 并打 tag `v0.6.0`） |

---

## 2. 验证证据汇总

### 2.1 Windows Tier-0 预备门禁（NASM `2.16.03`，静默宿主实跑）

- **红队修复提交 `9eba438` 门禁（2027-01-01）**：
  - `cargo fmt --all -- --check`：PASS
  - `cargo deny --locked check`：PASS（零豁免：`advisories ok, bans ok, licenses ok, sources ok`）
  - `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 与 `cargo clippy -p rv-archive --tests --locked -- -D warnings`：PASS
  - 分 crate 串行 `cargo test --locked`：`rv-core`、`rv-archive`、`rv-image`、`rv-codec-host`、`rv-render`、`rv-ui`（含行数预算与双语门禁）、`rv-app` 全绿
- **版本号升至 `0.6.0` 后全量复跑（`pwsh-c6aaa6ad142f46ff`，exit code 0）**：
  - `scripts/ci/local-check.ps1`：`All local CI checks passed.`（含 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked` 共 **103 组 / 930 passed / 0 failed / 3 ignored**，`cargo build --release -p rv-app --locked` 耗时 `7m 54s`，产出 `target\release\rookieview.exe` `40,793,600` bytes、`target\release\rookieview-cli.exe` `402,944` bytes）。（注：此前与 WSL2 并行编译争抢 CPU 时 `v030_perf_gate` 曾触达 `41.58ms > 16.7ms`，静默宿主复跑已通过；`rv-codec-host.exe` 为 `2026-12-28` 旧产物，打包阶段需按发布脚本重编。）
  - `cargo deny --locked check`：PASS（零豁免：`advisories ok, bans ok, licenses ok, sources ok`）
  - `python scripts/release/test_generate_latest_json.py`：**20/20 OK**（`3.137s`）
  - Markdown 相对链接校验（10 份修改/新增文档）：**355 checked / 0 broken**
  - `Cargo.lock` 核查：仅更新 7 个 workspace crate（`rv-app`、`rv-archive`、`rv-codec-host`、`rv-core`、`rv-image`、`rv-render`、`rv-ui`）为 `0.6.0`，零第三方依赖变动。

### 2.2 独立红队审计（`r1-redteam`，基于 `cf44235..fd39bc1` 静态只读）

- **BLOCKER / HIGH（3 项）**：全部已在 `9eba438` 修复并补回归测试：
  - `H1`（自然排序比较器未接入活动会话）→ `set_natural_comparator` + `with_open_list_sorted` + `viewer_session_with_open_list_sorted_uses_injected_comparator`
  - `H2`（外部 RAR/CBR stdout 缺压缩比/配额上限与 `size: None` 伪造为 `0`）→ `read_bounded` + `ratio_cap` + `missing_size_is_preserved_as_none` + `stdout_over_compression_ratio_kills_child_and_reports_bomb`
  - `H3`（异步打开/密码状态机缺 generation token、双页取消冲突、失败丢栈）→ `open_seq` + `primary_decode_cancel`/`secondary_decode_cancel` + `pending_parent_frame`/`pending_pop_parent` + `clear_session_secrets_bumps_open_seq_and_clears_navigation_state`
- **已顺手闭环 MEDIUM / LOW**：`M1`（消除双重 `list_archive`）、`M3`（归档禁用磁盘 animation probe）、`host_adapters.rs` 透传配置 `ArchiveLimits`、`archive_platform.rs` 注册表缓冲按 `ERROR_MORE_DATA` 动态扩容（上限 64 KiB）、`solid_cache.rs` 改用 `RandomState` 哈希标签。
- **延后登记至 [`BL-086`](./backlog.md)**（非阻断）：会话级累计 512 MiB `SessionQuota` 跨成员共享、`rar_discovery.rs:193` 库内 `eprintln!`、`zip_backend.rs:751` `validate_selected_zip_entry_consistency` 空实现、`archive_flow.rs:561` 内存图只读判断偏宽、`navigation.rs:661-677` 归档分组排序细节。

### 2.3 WSL2 `ubuntu_dev` K1–K3 Linux 复验

- **K1–K2 无头复验（`pwsh-50a909027cf149b9`，原生 ext4 `/home/hui/workspace/RookieView-v060`，exit code 0）**：
  - `cargo deny --locked check`：PASS（零豁免：`advisories ok, bans ok, licenses ok, sources ok`）
  - `cargo fmt --all -- --check`：PASS
  - `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`：PASS
  - `cargo test --workspace --locked`：**103 组 / 925 passed / 0 failed / 3 ignored**（`5` 项差异为 Windows 专属单测）
  - `python3 scripts/release/test_generate_latest_json.py`：**20/20 OK**（`0.261s`）
- **K3 WSLg 桌面 GUI 冒烟与真实 `7zz` RAR5 E2E**：尚未执行（`ubuntu_dev` 未安装 `7zz`），诚实标注 **`UNVERIFIED`**。

### 2.4 Wave 4C Tier 3 CUA 与修复复验

> 说明：`qa-cua/runs/**` 已被 `.gitignore` 忽略，以下运行报告用行内代码路径记录，不作相对 Markdown 链接；所有完成度严格与取证范围同宽。**状态为 `RELEASED` / 已发布（2027-01-02）**，Run ID、正式发布资产哈希与边界口径见 §4。

- **Round 1 Tier 3 CUA（`qa-cua/runs/2027-01-01-v060/report.md`，HEAD `aaa5491`）**：发现 `CUA-01`、`CUA-02`、`CUA-03`、`CUA-05`、`CUA-04`。
- **`R2` `scripts/qa/v010-smoke.ps1 -Runs 3`**：
  - `T-05` **PASS**（`388.48 MiB ≤ 512 MiB`）
  - `T-06` **PASS**（`gpuSteady p95 = 9.816ms`，zoom/pan/`Esc`/cleanup 全绿）
  - `T-03` **FAIL**（`median 1295.2ms`、`worst 2205.3ms > 1000ms`，耗时集中在 `app_run_entered`，与已知 `BL-058` / `BL-005` 一致）
- **Wave 4C 修复提交（本提交）**：修复 `CUA-01`、`CUA-02`/`02b`、`CUA-03`、`CUA-03b`、`CUA-04`（label + Settings scroll）、`CUA-05`，并补 `sevenz_backend.rs::detect_encoded_header` seek 边界修复（Windows/Linux 面对超大伪造 `next_header_offset` 的行为一致）。
- **独立 Delta 审计**：`r2-delta` **`PASS WITH NOTES`**（0 blockers）；`r3-delta` **`PASS WITH NOTES`**（0 blockers，覆盖全部 33 处 `DocumentRef::ArchiveMember`）。
- **复测 CUA（`qa-cua/runs/2027-01-01-v060-retest/report.md`）**：`CUA-01`、`CUA-02`/`02b`、`CUA-03` 普通路径、`too_deep_4_layers`、`CUA-04`（`Sort` + Settings scroll）、`CUA-05`（`zh-CN` `sample.cbr`）、日志脱敏（5 个密码 0 明文命中）、夹具不可变性、清理（`PORTABLE_RESIDUAL=0`）全部 **PASS**。`CUA-03b` 已在单测/集成层修复并验证（Windows `rv-archive` `58/58` + `rv-ui` + `rv-app`；WSL2 `wave2b_builtin_backends` `19/19`），但**实时 GUI 重截图 `BLOCKED / UNVERIFIED`（`APP_ACCESS_TIMED_OUT`）**。
- **WSL2 `ubuntu_dev`**：`K1–K2` 在 `CUA-03b` 修复前 **103 组 / 933 passed**；`K3` WSLg Wayland（`basic_album.cbz`、`enc_zip_aes.cbz`、`sample.cbr`）**`exit=124`（0 panics）**；修复后 `wave2b_builtin_backends` **19/19 PASS**。
- **最终重建 `target\release\rookieview.exe`**：`40,865,280` bytes，SHA-256 `F708E380F61384853AFACEC8758CE197B7B3654A9A8D5749DA80F629D8E029C1`（注：`rv-codec-host.exe` 仍为 `2026-12-28` 产物，待打包阶段重编）。
- **剩余用户门控项（正式发布前已闭环或保留为边界，`RELEASED` 后按诚实边界保留）**：
  - `R1` `cbc5272` HDR Pre-Flight Gate（`XMI300C` 当前 `sdrWhiteNits=80`，需 `180–220 nits`）
  - `S4-03` 真实 RAR5 CLI（`MOCK-VERIFIED / real-CLI UNVERIFIED`）
  - `S5` `BL-035` 真实 `HKCU` 安装/卸载（既有 `%LOCALAPPDATA%\Programs\RookieView\` 安装未触碰）
  - `CUA-03b` 实时 GUI 重截图（等待 CUA 应用审批）
- **非阻断打磨项**：已登记 [`BL-087`](./backlog.md)（`Open`，`v0.7.0+`）。

### 2.5 Wave 4C 最终门禁结果（2027-01-02，HEAD `3c54db1` + 本提交；`RELEASED`）

> 说明：`qa-cua/runs/**` 已被 `.gitignore` 忽略，以下运行产物用行内代码路径记录，不作相对 Markdown 链接；`PASS` 与 `UNVERIFIED` 同行并列，完成度与取证范围同宽。

- **`CUA-03b`（`nested_double_pw.cbz`）实时 GUI：LIVE PASS**，运行于 `rookieview.exe` `F708E380F61384853AFACEC8758CE197B7B3654A9A8D5749DA80F629D8E029C1`（5 张截图 `qa-cua/runs/2027-01-02-v060-gates/shots/cua-03b-*.png`）：外层密码提示 → 红色 `outer_open.png [1/1]` → `inner_locked.cb7` pill → 内层加密头提示 → 蓝色 `inner_secret_01.png [1/1]` → `Go Up` 返回外层红色图；`TOTAL_PW_LEAKS=0`、`PORTABLE_RESIDUAL=0`。
- **`R1` `cbc5272` HDR 跨屏往返：LIVE PASS**（截图 `qa-cua/runs/2027-01-02-v060-gates/shots/r1-hdr-*.png`）：预检实测 `XMI300C` DP 1.4 `10 bpc RGB 59.997Hz`、`hdrEnabled=True`、`sdrWhiteRaw=2500 (200 nits)`、`wideColorEnforced=False (0x3)`（对比 2026-12-25 的 `0x7`）、`AUO20ED` 扩展屏 SDR `6 bpc 80 nits`；`XMI300C (HDR On)` 显示 `Mi Monitor / HDR Enabled / 450 nits / 200 nits / scRGB Linear (Rgba16F)` → 切到 `AUO20ED` 为 `SDR Only / — / 80 nits / SDR sRGB Fallback` → 返回 `XMI300C` 恢复 **`450 nits / 200 nits / scRGB Linear (Rgba16F)`**；`PORTABLE_RESIDUAL=0`。仍保留边界：物理 `>200 nits` 色度实测仅 `PARTIAL`。
- **`S4-03` 外部 CLI（`7-Zip 26.07`）**：**`real-7z-CLI VERIFIED / real-RAR5-sample UNVERIFIED`**。经 `winget` 安装 `7-Zip 26.07 (x64)`（SHA-256 `bb01856d2733130c4ab11c24b102963f18c55d8da331cba117e2b46255f6d99f`），位于注册表路径 `D:\workspace\projects\bandiview-craft\.goal-loop\tools\7zip\7z.exe`（`HKLM`/`HKCU\Software\7-Zip`）。已实测：`7z i` 列出 `Rar`/`Rar5`；真实 `-slt`/`-so`/错误密码/空密码协议与 `rar_list_parse.rs`、`external_rar.rs` 一致；实时 `rookieview.exe` 经注册表自动发现 `7z.exe`（`sample.cbr` 由 `ExternalToolMissing` 变为 `Corrupt`）。含字面双引号密码的 CLI 解析限制已记入 `BL-087`。本机无真实 `.rar5` 样本、无 WinRAR，故真实 RAR5 样本端到端仍为 **`UNVERIFIED`**。
- **`S5` `BL-035` 真实 `HKCU` 安装/卸载：22/22 PASS**（证据 `qa-cua/runs/2027-01-02-v060-gates/v011-shell-registration-patched.json`，48 个 `.reg` 备份位于 `hkcu-backup/`）：校验 53 个 `SupportedTypes` / 23 个 ProgID / 47 个图片 + 6 个归档级联菜单（仅 `Open`，零 `slideshow`）/ 零 `.rar,.cbr,.gz,.heic,.heif,.psb,.clip` / 53 个默认值未动 / 干净卸载 / 便携版零写入；既有 `0.3.2` 安装与 `HKCU` 键完全恢复，15 个被跟踪键 `0` 差异、`UserChoice` 哈希未变。注：`scripts/qa/v011-shell-registration.ps1` 第 601 行 PS 5.1 字符串算术缺陷已在本提交修复。
- **打包产物**（`scripts/release/package-win.ps1 -Version v0.6.0`，exit 0；加固扫描 PASS，ISCC 6.7.1，重编 `rv-codec-host.exe` SHA-256 `94024BC7…099C`）：
  - `dist/RookieView-v0.6.0-win-x64-setup.exe`：`13,839,806` 字节，SHA-256 `957B8D9C0B2046E69B7E572BC5B0CD45B243EFB00E008FE20F3FABB38F7DA51F`
  - `dist/RookieView-v0.6.0-win-x64.zip`：`17,561,171` 字节，SHA-256 `7A11602FF0C62DE1DAE66BFC256F04CADFD0A5C1F4FF14FBD54C48380775EBB1`
  - `dist/SHA256SUMS.txt`：`198` 字节，SHA-256 `BABAF9389ABC2EBFC3DABF685AF91D15A191C9B45943929814EDE48095CD6EA3`
- **仍保留的诚实边界**：`real-RAR5-sample UNVERIFIED`；`R2` `T-03` `1295.2ms > 1000ms`（`BL-058`/`BL-005`）；物理 `>200 nits` 色度实测 `PARTIAL`；真实 `0.3.2 -> 0.6.0` 原地升级未演练；`BL-087` 仍 Open。发布动作（合并 / 推送 / 打 tag / GitHub Release）已按用户 go-ahead 完成，正式产物与 Run ID 见 §4。

---

## 3. 未验证边界与 Wave 4C 最终门禁边界

- **RAR5 真实 CLI 端到端**：真实 `7-Zip 26.07` CLI 协议与自动发现已在 §2.5 验证（**`real-7z-CLI VERIFIED`**）；但本机无真实 `.rar5` 样本、无 WinRAR，故真实 RAR5 样本端到端仍为 **`real-RAR5-sample UNVERIFIED`**。含字面双引号密码的 CLI 解析限制见 `BL-087`；WSL2 `ubuntu_dev` 仍未安装 `7zz`。
- **`cbc5272` 跨屏峰值刷新真机复测**：**LIVE PASS**（见 §2.5，预检 `wideColorEnforced=False (0x3)`、`sdrWhiteRaw=2500`、`XMI300C` HDR↔`AUO20ED` SDR 往返恢复 `scRGB Linear (Rgba16F)`）；物理 `>200 nits` 色度实测仍只标 **`PARTIAL`**。
- **`BL-035` 安装器/卸载系统级实测**：**22/22 PASS**（见 §2.5，含 48 个 `.reg` 备份、`UserChoice` 哈希未变、`0.3.2` 既有安装完全恢复）；真实 `0.3.2 -> 0.6.0` 原地升级仍未演练（见 §4）。
- **Tier 3 CUA 剧本（`v060-archives` S1–S6）与 `v010-smoke.ps1`**：`CUA-03b` 及 `R1`/`S4-03`/`S5` 已闭环（§2.5）；`R2` `T-03` 首帧 `1295.2ms > 1000ms` 仍记 `BL-058`/`BL-005`。
- **Ultra HDR 完整合成（`BL-084`）与归档原始字节导出（`BL-085`）**：均已确认顺延至 `v0.7.0+`（下一功能阶段 `v0.7.0`，见 [roadmap.md](./roadmap.md)）。
- **`BL-087`**：仍为 `Open`（非阻断打磨项，`v0.7.0+`）。
- **发布操作边界**：发布已按用户 go-ahead 完成——合并 `main`（`598c774`）、CI 修复（`9a9b4a7`）、annotated tag `v0.6.0`、GitHub Release 与滚动 `update-manifest` 均已核验（见 §4）；上述诚实边界不因发布而改变。

---

## 4. CI / Release 运行与发布产物哈希（2027-01-02 `RELEASED`）

- **Merge Commit / Tag**：`main` merge commit `598c774`（`--no-ff` 集成 `v0.6.0` 压缩包直看、外部 RAR/CBR 管道与高级排序）/ CI 修复 `9a9b4a7`（`test(rv-archive): handle preinstalled host 7-Zip in discovery test`，HEAD `9a9b4a7501e88979eda883cc564f67574bb41cb1`）；annotated tag `v0.6.0` object `104bb3a11211fcb80ba61400ba7a9734866c6f81` → commit `9a9b4a7501e88979eda883cc564f67574bb41cb1`。
- **GitHub Release**：<https://github.com/CodingRookie98/RookieView/releases/tag/v0.6.0>（`publishedAt: 2027-01-02T07:50:24Z`，`isDraft: false`，`isPrerelease: false`）
- **CI Run（最终，`9a9b4a7` 之后）**：[`53264003149`](https://github.com/CodingRookie98/RookieView/actions/runs/53264003149) — **ALL GREEN**：`Windows x64`、`Linux x64`、`License & Advisory Gate` 全绿（零 advisory 忽略）。
- **Release Run（最终，tag `v0.6.0` @ `9a9b4a7`）**：[`53266823559`](https://github.com/CodingRookie98/RookieView/actions/runs/53266823559) — **ALL GREEN**：`Linux x64 release tarball`（12m01s）、`Windows x64 release artifacts`（16m07s）、`Publish GitHub release and rolling update manifest`（18s）全部 `success`。
- **初始失败记录**：初始 CI Run `53261340642` 与初始 Release Run `53261339880` 均因 `wave2c_rar_mock_cli.rs:814` 的宿主机 7-Zip 假定失败（Release 的 publish 跳过）；由 `9a9b4a7` 修复上述测试后重新触发，最终 CI/Release 均全绿。
- **Rolling `update-manifest`**：`channels.json`（`10,436` bytes，SHA-256 `27cf1a338abaca23c2f61dce24dd6b262c78a39ff2f7940e33ee49abc510807b`，`schema_version: 2`，`generated_at: "2027-01-02T07:50:25Z"`，`stable.version: "0.6.0"`，三个 stable 资产 SHA-256 与大小与 `SHA256SUMS.txt` 完全一致）与 `channels.json.sig`（`89` bytes，SHA-256 `fd2a31e84ec3b300fb4cd51c94414bafb2be30bb873acd444a660239fc46d6d7`）已签名发布。
- **发布资产**（大小与 SHA-256 均对照 `SHA256SUMS.txt` + GitHub digests 核验）：

| 发布产物 | 大小 (Bytes) | SHA-256 |
| :--- | ---: | :--- |
| `RookieView-v0.6.0-win-x64-setup.exe` | 13,835,421 | `6040251f58ffccea447e7df2e13f2ea91f1d7723ee6a6a46e695f52d09bfc5c3` |
| `RookieView-v0.6.0-win-x64.zip` | 18,179,944 | `6179e5a38a293319705bc08e6651bec317a1e7736d0785fe22e5e7390eb8e9ab` |
| `RookieView-v0.6.0-linux-x64.tar.gz` | 22,526,794 | `b475cd542f9a73b219a645384c55b3b860a952a6454e4a244fbbff826036a0fb` |
| `LibRaw-0.22.3.tar.gz` | 612,705 | `7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c` |
| `SHA256SUMS.txt` | 386 | `33642b02a7f9be23d7c1f517f331e763c020a79a8ba4bad97eb3db5d2f43cc57` |

- **已合并的本地分支清理（6 个）**：`feat/v0.2.3`、`feat/v0.3.0`、`feat/v0.4.0`、`feat/v0.5.0-hdr-color`、`feat/v0.6.0-archives`、`fix/v0.4.1` 已合并并删除。
- **发布后仍保留的诚实边界**：`real-RAR5-sample UNVERIFIED`；`R2` `T-03` `1295.2ms > 1000ms`（`BL-058`/`BL-005`）；物理 `>200 nits` 色度实测 `PARTIAL`；真实 `0.3.2 -> 0.6.0` 原地升级未演练；`BL-087` 仍 `Open`。
- **下一里程碑**：**`v0.7.0`**（Webtoon 漫画模式 / Minimap / `BL-029` ① / `BL-084` / `BL-085`，见 [roadmap.md](./roadmap.md)）。
