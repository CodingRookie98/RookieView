# v0.1.4 验收记录（维护补丁：4 项小债修复 + 超 1000 行生产文件拆分）

- **验收日期**: 2026-12-20
- **基线 / 分支**: 基于 `main` @ `3acf17f`；`fix/v0.1.4-maintenance` 4 个提交已合入 `main` 并打 annotated tag `v0.1.4` @ `4c73208`（cherry-pick 对应：`50769a3` / `0c82d3b` / `d027b84` / `4c73208`，已推送 `origin/main` 与 `tag: v0.1.4`；`..\RookieView-wt-v014` 已移除）
- **被测产物**: `target/release/rookieview.exe`（28,283,392 bytes，SHA-256 `A6DD1AAB99096B564A1D67C03144E9460B1EBFFB4078E43CA568881418BAA77`；构建时间 `2026-12-20T19:30:20+08:00`）
- **结论**: **通过（已合入并打 tag `v0.1.4` @ `4c73208`）** — 本地全量门禁、WSL2 `K1`、`v010-smoke.ps1`、`s3-acceptance.ps1`、Tier 1 聚焦桌面复测（含 `BL-045` 900/640/480/360px）与独立 R1 红队 + Scoped Delta R1 复核全部通过，无阻断项。GitHub Release workflow 产物及 `channels.json.sig` 验真结果**暂未归档（未验证）**。

---

## 1. 交付提交与文件体量控制

| 提交 | 内容 |
| :--- | :--- |
| `adaa054` | `fix(maintenance): resolve BL-039 BL-040 BL-045 and BL-011`（先红后绿修复 4 项小债） |
| `42d7271` | `refactor(structure): split oversized production modules`（纯搬运拆分 5 个超 1000 行生产 `.rs` 文件，零行为/公共 API 变更） |
| `e4d191d` | `chore(release): prepare v0.1.4 metadata`（升版 `0.1.4`、`rookieview.iss`、`CHANGELOG.md`、双语 `README`、`release-notes/v0.1.4.json`） |
| `25c1f4f` | `fix(maintenance): fail-closed last_seen_version update and harden R1 items`（修复 R1 P1 数据丢失回归 + 4 个 P3 硬化项） |

- 全部生产 `.rs` 文件已降至 **1000 行以内**（最高为既有的 `wgpu_engine.rs` 991 行；5 个拆分目标中最高 `shell.rs` 842 行、`shell_effects.rs` 772 行、`shell_actions.rs` ~650 行、`session.rs` ~604 行、`main.rs` ~593 行）。

---

## 2. 自动化门禁、性能冒烟与 WSL2 `K1`

| 检查项 | 结果 | 关键证据 |
| :--- | :---: | :--- |
| `scripts/ci/local-check.ps1`（`25c1f4f`） | **PASS（Exit 0）** | `fmt` / `clippy -D warnings` / `test --workspace --locked`（40 个结果块：**317 passed / 0 failed / 1 ignored GPU**）/ `release build` 全通过 |
| `cargo-deny 0.22.3 --locked check`（Windows 双目标） | **PASS（Exit 0）** | `advisories ok, bans ok, licenses ok, sources ok`（执行体回报，无依赖新增/升级） |
| `scripts/release/test_generate_latest_json.py` & notes 校验 | **PASS（Exit 0）** | 17 tests OK；`release-notes/v0.1.4.json` 通过 `--check-release-notes --version v0.1.4`（执行体回报） |
| `scripts/qa/v010-smoke.ps1 -Runs 3` | **PASS（Exit 0）** | T-03 median **921.1 ms** / worst **991.6 ms**（≤ 1000 / 1500）；T-05 Peak WorkingSet **363.59 MiB**（≤ 512）；T-06 GPU steady p95 **10.76 ms**（≤ 16.7；p95All 17.05 ms，19 帧/18 GPU，`cpu-fallback, Vulkan`）；zoom distinct=5、pan=6、Esc `exitCode=0`、残留 0 |
| `scripts/qa/s3-acceptance.ps1` | **PASS 4/4（Exit 0）** | fixtures 12/12；navigation 启动与 8 个导航键全 PASS；errorProtection 2/2；cleanup 残留 0 |
| WSL2 `ubuntu_dev` `K1`（原生 ext4 临时克隆 @ `25c1f4f`） | **PASS（Exit 0）** | `cargo test --workspace --locked`（**317 passed / 0 failed / 1 ignored**）；`cargo-deny 0.22.3 --locked check` 四项全 ok；临时克隆已清理 |

原始运行证据留存于本地 `.gitignore` 忽略目录 `qa-cua/runs/2026-12-20-v0.1.4-tier1/`（含 `report.md`、`tier1-desktop.json`、`v010-smoke.json`、`s3-acceptance.json`、`gate1/2/3*.log`、`shots/` 与 `wsl-k1/`）。

---

## 3. Tier 1 聚焦桌面复测（便携隔离目录，150% DPI）

| 用例 | 结果 | 实测观察 |
| :--- | :---: | :--- |
| 主链路：打开图 → 翻页 → `Esc` 退出 | **PASS** | `01.png [1/3] → 02.png [2/3]`，翻页 43 ms；`Esc` 退出 `exitCode=0`，无 panic |
| `BL-045` · `900px` 逻辑宽（What's New 横幅） | **PASS** | 横幅可见；EXIF top 逻辑 `108.0`，垂直间隙 **`8.0px`**，重叠面积 `0` |
| `BL-045` · `640px` 逻辑宽（What's New 横幅） | **PASS** | 横幅 y 逻辑 `66.0–99.33`；EXIF top `108.0`，垂直间隙 **`8.0px`**，重叠面积 `0` |
| `BL-045` · `480px` 逻辑宽（What's New 横幅） | **PASS** | 横幅 y 逻辑 `66.0–99.33`；EXIF top `144.0`，垂直间隙 **`44.0px`**，重叠面积 `0` |
| `BL-045` · `360px` 逻辑宽（What's New 横幅） | **PASS** | 横幅 y 逻辑 `66.0–99.33`；EXIF top `180.0`，垂直间隙 **`80.0px`**，重叠面积 `0` |
| `last_seen_version` 落盘副作用顺查 | **PASS** | 每次置 `last_seen_version: null` 带图启动触发 `Updated to v0.1.4` 横幅，首帧后正确写回 `0.1.4`；4 次均 `Esc` `exitCode=0` |
| 更新提示条 + What's New 双横幅叠加 | **未验证** | release 二进制内嵌生产 Ed25519 公钥，无本地私钥/公钥覆盖入口，无法在本地 mock 构造 `UpdateState::Available`；由纯函数单测 `top_banner_clearance_handles_both_banners_across_mid_and_narrow_widths` 覆盖 |

测试后临时便携目录已删除、残留进程 `0`、用户真实 `%APPDATA%` / `%LOCALAPPDATA%` 配置指纹前后一致。

---

## 4. 独立红队审查（`dual-round-review` 定向单轮 + Delta 复核）

- **首轮 R1**（基于 `3acf17f..e4d191d`）：`Verdict: BLOCKED` — 报出 1 个 **P1**（`store.rs:109-122` `record_last_seen_version` 遇非 `NotFound` 暂态读错或坏 JSON 时改名 `.bak` 并回写默认值，存在数据丢失回归）与 4 个 **P3**（`live_config` 持锁做 I/O、`ExitAutoApplyGate` 空槽提前消耗门闩、`FileStamp.modified == None` 退化、`enqueue_retry` 无界重排）。`BL-045`、`C-2` 纯搬运拆分与 `C-3` 元数据全部静态通过。
- **返修与 Scoped Delta R1**（仅审增量 `25c1f4f`）：**`Verdict: PASS`**（Still open: 无；New finding: 无）：
  - 原 P1（fail-closed raw JSON object patch + 3 组故障单测）：**Confirmed-fixed**
  - 原 P3-1（独立 `io_lock` → `live_config` 统一锁序，保存失败仍 `log::warn!`）：**Confirmed-fixed**
  - 原 P3-2（先确认 `Some(info)` 再 `try_claim()`，空槽/锁中毒不消耗门闩）：**Confirmed-fixed**
  - 原 P3-3 / P3-4（`modified: None` 不信任/不缓存 + `MAX_RETRIES_PER_REQUEST = 1` 与 `reset_retry_budget` 仅在新请求时调用）：**Confirmed-fixed**
  - 零新回归、无新增生产 `.unwrap()` / `.expect()` / `#[allow(clippy::...)]`：**Confirmed-fixed**

---

## 5. 未覆盖边界与发布前置

- 本次为维护补丁版，按 `verification-policy.md` 执行 Tier 1 聚焦复测，未重跑全量 Tier 3（23 项 GUI/安装器）；未重拍 `docs/assets/` 展示截图；未在本机执行 `package-win.ps1` 打包与真实升级演练（将由 GitHub Release workflow 产物及发布后校验覆盖）。
- `更新提示条 + What's New 双横幅叠加` 实机态为 **未验证**（由纯函数单测覆盖）。
- 同戳/同长度或 TOCTOU 的极端文件替换场景不在 `BL-011` 本次范围（若后续出现需求再评估内容指纹）。
- **已执行**：4 个提交已合入 `main` @ `4c73208`、已打 tag `v0.1.4` 并推送 `origin`，`..\RookieView-wt-v014` 已移除。
- **未归档 / 待回填（未验证）**：GitHub Release workflow 完成状态、官方下载资产 SHA-256 校验以及签名 `channels.json.sig` 验真结果尚未回填本文件。
