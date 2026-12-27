# v0.3.2 验收记录（维护补丁：BL-075 / BL-076 / BL-077）

> **文档状态**：**已正式发布（tag `v0.3.2` @ `5a3b8cc`，GitHub Release & `update-manifest` 已核验）** · **建立日期**：2026-12-27 · **正式发布**：2026-12-27T09:11:53Z
> **版本目标**：`v0.3.2`（PATCH 维护补丁；封版提交 `5a3b8cc673444b7d5a04792357a722f271fc948b`，annotated tag 对象 `d3471f2addbbfcfc6cf53ecb569fbfc48e734f59`）。
> **结论摘要**：T8 首轮红队终审拦下 BL-076 跨窗口重发布旧显式选择的 P1 缺陷（F1）及伴随文档口径（F2）；T9 以 per-field 单调 `ChoiceRevisions` 修复 F1 并补齐三字段多窗口回归与文档同步；**T10 独立红队第 2 轮复审 `verdict=pass`（0 阻断项）**；修复后全量 `local-check.ps1`（683 passed / 0 failed / 3 ignored）与 `test_generate_latest_json.py`（20/20 OK）均经 T10 与 Captain 双方独立复跑 Exit 0；Windows 11 @ 150% DPI 实机 Tier 1 CUA 4/4 PASS（主智能体抽检 5 张关键截图像素）与 WSL2 `ubuntu_dev` 最终树复验（680 passed / 0 failed / 3 ignored）全部通过（§7）；GitHub Actions CI（run `52084574768`）与 Release（run `52084579580`）全绿，5 项官方资产哈希与 Ed25519 签名清单验签通过（§8）。

---

## 1. 变更范围与版本对齐

### 1.1 代码修复范围（T3 / T4）

| 待办 | 修复内容（基于工作树 diff 核实） | 实际改动文件 | 回归测试 | 当前状态 |
| :--- | :--- | :--- | :--- | :---: |
| **BL-075** | OSD 自动消退计时协调：删除路径停用活动幻灯片时以 `DeleteFollowUp.refresh_osd` 记录新 `SlideshowStopped` 提示，并在 `finish_delete_follow_up` 后续导航前调用 `refresh_osd_dismiss(cx)` 重臂代际保护 deadline；复制/移动伴随跳过后的两处直接 `clear_osd_hint()` 追加 `sync_osd_dismiss(cx)` 取消陈旧 timer/generation | `crates/rv-ui/src/shell_delete.rs`、`crates/rv-ui/src/shell_file_ops.rs` | `shell_delete.rs` 单测（弹窗与直接删除要求 `refresh_osd`；非活动幻灯片不刷新；刷新/清除后的 generation/deadline 同步）+ `crates/rv-ui/tests/v032_fix_contracts.rs` 中 `bl075_delete_slideshow_stop_refreshes_the_shared_osd_deadline`、`bl075_companion_skip_hint_clears_cancel_the_old_osd_timer` | **PASS**（T7/T10/Captain 全量门禁 + T8/T10 独立审查通过） |
| **BL-076** | 多窗口 CLI `--profile` 继承：`rv-core` 新增进程级 `SharedCliOverrides`（基线、剩余掩码、最新有效 profile 值）并按字段维护单调显式选择 revision（`clear_*` 在显式选择时分配 revision；`resolve_persisted_profile_values` 仅当本地 pending revision 大于已发布 revision 时发布一次 latest 并清 mask，之后无关保存只读取 `shared.latest`，旧窗口不得回写被取代的旧值）与共享 session 入口；`rv-app` 新增 `SharedWindowConfig` 跨窗口共享最新有效配置与持久化投影，New Window 继承显式选择，未编辑字段继续按 BL-066 显示 CLI 临时值并在保存其他设置时恢复磁盘基线；退出自动更新读取的 `live_config` 镜像保持较新 profile 值与 `update_mode` | `crates/rv-core/src/cli_overrides.rs`、`crates/rv-core/src/session_aux.rs`、`crates/rv-app/src/main.rs`、`crates/rv-app/src/persistence/mod.rs`、`crates/rv-app/src/persistence/window_config.rs`（新增） | `crates/rv-core/tests/v032_bl076_shared_cli_overrides.rs`（4 个集成测试，含三字段 `older_window_republish_never_reverts_newer_explicit_choice_in_any_profile_field`）、`crates/rv-app/tests/v032_bl076_multi_window_cli_profile.rs`（5 个集成测试，含三字段磁盘/shared_config/live_config 镜像 `older_window_republish_keeps_newer_explicit_choice_for_every_profile_field`）、`cli_overrides.rs`/`main.rs` 单测 | **PASS**（T8 F1/F2 → T9 修复 → T10 复审 PASS，外部复现器 `NOT_REPRODUCED`） |
| **BL-077** | What's New 弹窗视口约束：新增 `whats_new_modal_metrics(view_w, view_h)`（`WHATS_NEW_VIEWPORT_MARGIN=24`、`WHATS_NEW_CHROME_RESERVED=168`、`WHATS_NEW_BODY_MAX_HEIGHT=420`）；卡片 `max_h` 受视口约束并 `overflow_hidden()`，副标题/底栏 `flex_shrink_0()`，仅 `rv-whats-new-notes` 正文 `min_h_0()` + `max_h` + `overflow_y_scroll()`；模态调度传入 `view_h` | `crates/rv-ui/src/dialogs/update.rs`、`crates/rv-ui/src/dialogs/mod.rs` | `crates/rv-ui/tests/v032_fix_contracts.rs` 中 `bl077_whats_new_metrics_keep_the_card_and_notes_body_inside_the_viewport`（8 组视口尺寸）、`bl077_whats_new_scrolls_only_the_notes_region_between_pinned_chrome` | **PASS（静态/无头契约）**（真实高 DPI GUI 像素/CUA 未执行，见 §2） |

### 1.2 版本与发布元信息封装（T5）

- `Cargo.toml` `[workspace.package] version = "0.3.2"`；`Cargo.lock` 仅 6 个 workspace crate（`rv-app` / `rv-codec-host` / `rv-core` / `rv-image` / `rv-render` / `rv-ui`）版本字段由 `0.3.1` 更新为 `0.3.2`，零第三方依赖新增/移除/升级。
- `installer/windows/rookieview.iss` `#define AppVersion "0.3.2"`。
- 新增双语发布说明 [release-notes/v0.3.2.json](../../release-notes/v0.3.2.json)（`version=0.3.2`，`published_at=2026-12-27T00:00:00Z`；`added=[]`，`changed` 含版本元信息升级，`fixed` 含 BL-075/BL-076/BL-077）；`crates/rv-app/src/host_adapters.rs` 内嵌路径切换为 `release-notes/v0.3.2.json` 且单测断言版本 `0.3.2` 与 `changed`/`fixed` 双语非空。
- `scripts/release/test_generate_latest_json.py` 版本一致性断言由 `0.3.1` 更新至 `0.3.2`。

### 1.3 方案 A 版本治理与文档同步（Stage 1 T1/T2 + Stage 2 T6）

- `docs/project/decisions/0001-version-numbering.md`：Append-Only 追加 2026-12-27 方案 A 修订（自 `v0.4.0` 起严格 SemVer；严禁向 PATCH 预排新功能；大功能各占独立 MINOR，可演进至 `0.10.0+`；PATCH 仅缺陷/安全/性能维护；`roadmap.md` 为唯一排期真相源）。
- `docs/project/decisions/0012-v0.3.0-linear-color-pipeline-wave0-and-hdr-staging.md`：文末 Append-Only 追加 2026-12-27 修订注记（原 `v0.3.1` 原生 HDR10/PQ 改排 `v0.5.0`，原架构接缝有效）；原文未改。
- `docs/project/roadmap.md`：重写为方案 A 完整排期（`v0.3.2` 维护补丁 → `v0.4.0`–`v0.10.0` 独立 MINOR → `v1.0.0` GA；RAR 待 `v0.3.2` 后专题讨论、On-Demand 池、Linux Experimental 矩阵）；当前状态标注 `v0.3.2` 本地验证待发版。
- `docs/project/backlog.md`：Open 项建议目标版本全部重映射方案 A；`BL-075`/`BL-076`/`BL-077` 从 Open 移入 Closed（附真实改动文件、回归摘要与待 T7/T8 验证提示）；`BL-028` ③、`BL-035`、`BL-036`、`BL-042` 等过期排期口径同步修正。
- `README.md` / `README.zh-CN.md`：版本徽章、阶段标注、`v0.3.2` 维护修复摘要、Roadmap 行、安装包/便携包/Linux tarball 示例名均同步至 `0.3.2`，并明确标注 `v0.3.2` 本地候选待发版、最新已发布仍为 `v0.3.1`。
- `CHANGELOG.md`：补齐 `[0.3.1] - 2026-12-26`、纠正 `[0.3.0]` 的 HDR 时点摘要，并新增 `[0.3.2] - 2026-12-27`（清晰列 BL-075/BL-076/BL-077 与方案 A 文档治理同步，标注本地候选未发布）。
- `AGENTS.md`、`docs/index.md`、`docs/project/README.md`、`docs/project/plans/index.md`、`docs/project/long-horizon-goal.md`、`docs/project/architecture.md`、`docs/project/ui-spec.md`、`docs/project/ui-survey-gate.md`、`docs/guides/installation-and-data.md`、`docs/project/decisions/index.md` 已同步方案 A 口径与历史归档提示。

---

## 2. 覆盖边界与未验证项（截至 T10 终审与 Captain 复验）

1. **独立验证状态**：T7（修复前全量门禁 PASS）→ T8（独立红队终审 `needs_revision`，发现 F1/F2）→ T9（修复 F1/F2 并补三字段回归）→ **T10（独立红队第 2 轮复审 `verdict=pass`，0 阻断项，并独立重跑修复后 `local-check.ps1` 683 passed/0 failed/3 ignored 与 `unittest` 20/20 OK）** → **Captain Zero-Trust 终验**（独立复跑 `local-check.ps1` Exit 0、`rookieview-cli.exe --version = RookieView 0.3.2`、`unittest` 20/20 OK、`Cargo.lock` 仅 6/6 workspace 行、`git diff --check` Exit 0）。
2. **发布流水线与官方资产（已完成核验，见 §8）**：已推送 `origin main`（`5a3b8cc`）与 annotated tag `v0.3.2`（`d3471f2`），CI run `52084574768` 与 Release run `52084579580` 全部 success，5 项官方资产本地复算 SHA-256 逐项匹配，滚动 `update-manifest`（`stable.version = 0.3.2`）通过编译期内置 Ed25519 公钥验签（篡改负对照拒绝）。
3. **Windows Tier 1 CUA 实机复测（已完成，见 §7.1）与剩余边界**：`CUA-VER-02`、`CUA-BL077-01`（1804×1202 @ 150% DPI 与 1182×711 短窗口实测 notes 独立滚动与固定头尾）、`CUA-BL075-01`（`Ctrl+Shift+I`、`Ctrl+K`、幻灯片启动后按 `Delete` 触发 `Slideshow stopped` OSD 于 +3.5s 消退）与 `CUA-BL076-01`（`--profile=classic` 便携防污染 + 实机 New Window 继承 classic 覆盖）均已 PASS；copy/move 伴随跳过路径与 Settings 跨窗口重发布路径由无头集成测试与外部复现器覆盖，本轮 CUA 未另行模拟。
4. **WSL2 `ubuntu_dev` 最终树复验（已完成，见 §7.2）与剩余边界**：已完成 `cargo tree`（`wayland`+`x11`）、`cargo check`、`cargo test --workspace --locked`（680 passed / 0 failed / 3 ignored，13 项新 v032 测试全过）、`cargo build --release -p rv-app --locked` 与 `./target/release/rookieview --version`（`RookieView 0.3.2`）；本补丁未改动 Linux 窗口后端与安装脚本，WSLg K2/K3 实机交互未重复运行。
5. **依赖与安全检查范围**：T7 仅审计 `Cargo.lock` 变更与生产代码卫生；未重新运行 `cargo deny` / `cargo audit` / WSL2 fuzz（如需要由 T7/captain 明确追加）。
6. **既有非阻断项**：`BL-067`/`BL-068`/`BL-069` 等既有 Open 项与 `backlog.md` Closed 表历史列数既有偏差（HEAD 已存在）不属于本补丁修复范围。

---

## 3. T7 独立实测：Windows 全量本地门禁实测证据

> 以下为 T7 对 **T9 修复前快照** 的独立实跑记录（2026-12-27 15:42:01–15:50:12）。T9 修复后自测另见本节末尾注记；最终独立复核以 T10 为准。

| 证据项 | 命令 / 检查 | 通过标准 | 实测结果（T7） |
| :--- | :--- | :--- | :--- |
| 全量本地门禁 | 前置 NASM 2.16.03 后运行 `scripts/ci/local-check.ps1` | Exit 0：`cargo fmt --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo build --release -p rv-app --locked` 全部通过 | **PASS**：NASM 2.16.03；`LOCAL_CHECK_EXIT=0` / `LOCAL_CHECK_OK=True` / 490.7s；fmt、clippy `-D warnings`、`cargo test --workspace --locked`、release build 四步全过；79 个 `test result:` 块全部 ok（680 passed / 0 failed / 3 ignored）；`target\release\rookieview-cli.exe --version` → `RookieView 0.3.2`（exit 0）。完整日志见 T7 记录（`rv-v032-t7-local-check.log`，190,009 B / 3,391 行）。 |
| 发布脚本单测 | `python -m unittest scripts/release/test_generate_latest_json.py` | Exit 0，全部测试通过（含 0.3.2 版本/发布说明一致性） | **PASS**：Python 3.14.4，Ran 20 tests in 1.199s，`OK`，exit 0。 |
| `Cargo.lock` 审计 | `git diff -- Cargo.lock` + tomllib 逐包对比 HEAD 与工作树 | 仅 6 个 workspace crate 版本行；零第三方 crate 新增/移除/升级 | **PASS**：diff 仅 6 个 `rv-*` 版本行（12 insertions / 12 deletions）；739→739 packages，第三方 733→733 零变化（added/removed/thirdPartyChanges 均为 0）；仅 `rv-app`/`rv-codec-host`/`rv-core`/`rv-image`/`rv-render`/`rv-ui` 由 0.3.1→0.3.2。 |
| 生产代码卫生 | 审阅生产代码 diff（含新增 `window_config.rs`） | 零新增 `.unwrap()` / `.expect()` / `#[allow(clippy::...)]` | **PASS**：10 个生产 `.rs` 的新增行命中 0；仅 `crates/rv-ui/tests/v032_fix_contracts.rs` 非生产测试断言有 8 处 `.expect`。 |
| 变更范围审计 | `git diff --name-only` / `git status --short` / `git diff --check` | 仅预期源码、测试、版本元信息与文档；无越界文件 | **PASS**：T7 验证过程未改动受控文件，`git diff --check` exit 0；验证前为 30 tracked modified + 6 既有 untracked 交付文件；T9 修复另增改动见 §6。 |

> **T9 修复后自测（非独立复审）**：nasm 2.16.03 前置后运行 `.\scripts\ci\local-check.ps1` exit 0（首次全量约 401.5s，文档收尾后最终树复跑 48.0s 缓存命中、同 79 blocks/683 passed/0 failed/3 ignored；`cargo fmt --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、release build 全过；79 个 `test result:` 块全部 ok：683 passed / 0 failed / 3 ignored，较 T7 +3 为新增三字段回归/单测）；`target\release\rookieview-cli.exe --version` → `RookieView 0.3.2`；`python -m unittest scripts/release/test_generate_latest_json.py` Ran 20 tests OK；`cargo test -p rv-core -p rv-app --locked` exit 0；新增生产代码行零 `.unwrap()` / `.expect()` / `#[allow(clippy::...)]`；`Cargo.lock` 未被本修复触碰。以上为 T9 实现者自测，不替代 T10 独立复审。

---

## 4. T8 首轮红队终审结论（T9 修复后待 T10 复审）

> T8 独立审查 T3/T4/T5/T6 全量 diff 与 T7 实测证据后给出 `needs_revision`（1 个 P1 阻塞 F1 + 1 个伴随文档失实 F2）。以下如实记录首轮结果；**T9 修复后最终 verdict 以 T10 复审为准，不预填 pass**。

| 审查项 | 预期 | 结论 / 证据（T8 首轮） |
| :--- | :--- | :--- |
| 最终 verdict | `pass` 且 0 个 P0/P1 阻断项 | **`needs_revision`（未通过，不得放行发版）**：F1 severity high/P1（`crates/rv-core/src/cli_overrides.rs`：永久 `explicit_choices` 使较早窗口再次持久化时重发布旧显式选择覆盖较新选择）；F2 severity medium（release-notes/CHANGELOG/双语 README/backlog 的 BL-076 宣称与 F1 实现不符）。T8 用仓库外临时 Rust 复现器实跑确认 F1；未发现其它阻断。 |
| BL-075 根因闭环 | 三处 OSD 路径与共享计时协调无遗漏、无旧 deadline 误清新提示/无残留 timer 风险 | **通过（静态审计）**：活动幻灯片停止时 `was_active` 与 core 条件一致；`DeleteFollowUp.refresh_osd` 经 present/prepare/execute 传递并在 `finish_delete_follow_up` 导航前 `refresh_osd_dismiss`；copy/move 两处直接 clear 后 `sync_osd_dismiss` 取消并递增 generation；其余路径经 `Effect::ShowOsd`/reconcile；T7 单测与 v032 4 tests 通过。 |
| BL-076 多窗口共享 | 显式覆盖继承、等于 CLI 值/基线的显式保存、旧窗口不覆盖新选择、未编辑字段 BL-066 隔离均无回归 | **阻断 — F1**（复现输出：older 显式 BandiViewDefault → newer 显式 ClassicZoom → older 再次持久化得到 BandiViewDefault，新窗口也退回 BandiViewDefault）；未编辑字段保底、新窗口继承、退出 `live_config.update_mode` 常规路径未见其它阻断。T9 已改为 per-field 单调 revision 发布并补三字段回归，待 T10 复审。 |
| BL-077 弹窗约束 | 高 DPI/短窗口下卡片受视口约束、仅 notes 区垂直滚动、标题栏与底栏固定可点击 | **通过（静态核验）**：`view_h` 由 render→chrome→modal 完整透传；150% DPI 逻辑 1203×801 下 card `max_h=777`、body `max_h=420`，最坏固定 chrome 约 134px < 168 预留；title_bar/subtitle/footer `flex_shrink_0`，仅 `rv-whats-new-notes` 带 `min_h_0().max_h().overflow_y_scroll()`；4 项 v032 tests 通过。边界：未做真实高 DPI GUI 像素/CUA 复测。 |
| 版本与文档一致性 | 版本元信息、`release-notes/v0.3.2.json`、CHANGELOG、双语 README、backlog、roadmap、AGENTS 与验收事实一致，未越权宣称已发布/已 push/tag | **F2 未通过**：数值与发布状态一致（HEAD 仍 `62445d1`，未 commit/push/tag，无 `v0.3.2` tag；版本元信息均 0.3.2，18 篇 md/374 相对链接 0 断链，backlog Open 20 目标列无已发布版本，README 双语 9 行 parity=true）；但 BL-076 “latest effective/旧窗口不覆盖较新选择”宣称被 F1 实测推翻。T9 已同步文档口径，待 T10 复核。 |
| T7 证据可信度 | 命令真实复跑、结果与声明同宽、无弱化断言 | **通过**：T7 实测记录可信（local-check 490.7s exit 0，79 blocks / 680 passed / 0 failed / 3 ignored；unittest 20 OK；Cargo.lock 739→739 仅 6 个 rv-* 版本、733 第三方零变化；生产新增行 unwrap/expect/allow(clippy) 0）。证据仅对修复前快照有效，功能覆盖缺口见 F1。 |

---

### 4.1 T10 独立红队第 2 轮复审与 Captain Zero-Trust 复验（PASS）

| 审查 / 复验项 | 执行方 | 结果与实测证据 |
| :--- | :---: | :--- |
| **T10 最终裁决** | `qa-reviewer`（独立，Reviewer ≠ Author） | **`verdict=pass`（0 blocking findings）**，任务 `t10` completed（`attempt_id=25df30d3-6754-40d4-bfb3-b2ac6fd76c1d`） |
| **F1 外部复现器验证** | `qa-reviewer` | 原仓库外复现器重跑（path 依赖修复后 `rv-core`）：older 显式选 `BandiViewDefault` → newer 显式选 `ClassicZoom` → older 再次持久化投影=`ClassicZoom`、新窗口=`ClassicZoom`，输出 **`NOT_REPRODUCED`**（Exit 0） |
| **修复后定向 + 全量门禁** | `qa-reviewer`（T10） + Captain（Zero-Trust） | T10 实跑：`cli_overrides` 8 passed、`v032_bl076_shared_cli_overrides` 4 passed、`v032_bl076_multi_window_cli_profile` 5 passed；`local-check.ps1` 47.1s Exit 0（79 blocks / **683 passed / 0 failed / 3 ignored**）；`unittest` 20/20 OK；`Cargo.lock` 733 第三方 crate 逐记录零变化、仅 6 个 `rv-*` 版本 `0.3.2`；10 个生产 `.rs` 新增行 0 处 `.unwrap()`/`.expect()`/`#[allow(clippy::...)]`。Captain 终验复跑：`local-check.ps1` 43s Exit 0、`target\release\rookieview-cli.exe --version = RookieView 0.3.2`、`unittest` 20/20 OK、`Cargo.lock` numstat `6/6`、`git diff --check` Exit 0 |
| **F2 文档与链接一致性** | `qa-reviewer`（T10） | `release-notes/v0.3.2.json`、`CHANGELOG.md`、双语 README、`backlog.md` 均已同步 per-field 修订号准确口径；18 篇 Markdown / 368 条相对链接 0 断链；Backlog Open 20 目标列无已发布历史版本；HEAD 仍 `62445d1`，无 `v0.3.2` tag、未越权宣称已发版 |

---

## 5. 发版前检查表（截至 T10 PASS & Captain 终验）

- [x] 全量 Windows 本地门禁 `local-check.ps1` Exit 0（修复后最终树：T10 与 Captain 双方独立复跑 PASS，683 passed / 0 failed / 3 ignored，`rookieview-cli.exe --version = RookieView 0.3.2`）。
- [x] `python -m unittest scripts/release/test_generate_latest_json.py` Exit 0（20/20 OK，T10 与 Captain 双方复跑）。
- [x] `Cargo.lock` 审计确认仅 6 个 workspace crate 版本行（`6/6`）、733 个第三方依赖逐记录零变化。
- [x] 生产代码 diff 零新增 `.unwrap()` / `.expect()` / `#[allow(clippy::...)]`。
- [x] 独立红队终审 `verdict=pass`、0 P0/P1 阻断（T8 首轮拦下 F1/F2 → T9 修复 → T10 复审 PASS，见 §4.1）。
- [x] 复核 CHANGELOG / README.md / README.zh-CN.md / backlog.md / roadmap.md / AGENTS.md 与本验收一致（全量相对链接 0 断链，明确标注本地候选未发版）。
- [x] Windows 实机 Tier 1 CUA（150% DPI，`BL-077`/`BL-075`/`BL-076`/`CUA-VER-02` 4/4 PASS，Captain 抽检 5 张关键截图像素）与 WSL2 `ubuntu_dev` 最终树复验（680/0/3 PASS）已全部完成（§7）。
- [x] 已执行 commit / push `origin main`（`5a3b8cc`）/ annotated tag `v0.3.2`（`d3471f2`），CI（`52084574768`）与 Release（`52084579580`）全绿，官方发布资产 SHA-256 与 `update-manifest` Ed25519 验签结果已回填至 §8。

---

## 6. 附：实现阶段自测回报（转引自任务结果，非独立验收）

> 以下仅为实现任务执行体的回报摘要，供 T7/T8/T10 复核时定位；**不得作为本验收通过或已发版的依据**。

- **T3（rv-ui，BL-075/BL-077）**：回报 `cargo test -p rv-ui --locked` exit 0（lib 69 passed + `v032` 4 passed，其余集成测试全绿）；`cargo clippy -p rv-ui --all-targets --locked -- -D warnings` exit 0；fmt check exit 0；新增 `v032_fix_contracts.rs` 4 tests 并扩展 `shell_delete` 单测；仅改范围内 5 个文件。
- **T4（rv-core + rv-app，BL-076）**：回报新增跨窗口共享测试通过、`rv-core` + `rv-app` 测试与 clippy `-D warnings` exit 0；生产代码无 `.unwrap()`/`.expect()`/`#[allow(clippy::...)]`；无依赖变更。
- **T5（版本封装）**：回报 `python -m unittest scripts/release/test_generate_latest_json.py` 20 tests OK、`cargo test -p rv-app --locked` exit 0；工作区/安装器/内嵌说明/脚本单测升至 `0.3.2`；未执行 push/tag。
- **T6（文档）**：本文件及 CHANGELOG/双语 README/Backlog/Roadmap/AGENTS 同步；仅文档改动，无源码变更，待 T7/T8 独立核验。
- **T9（修复轮 2，F1/F2）**：`SharedCliOverrides` 改为 per-field 单调显式选择 revision（`published_revisions`/`next_revision`）；`clear_*` 仅在显式选择时分配 revision，`resolve_persisted_profile_values` 仅当本地 pending revision 大于已发布 revision 时更新一次 `shared.latest` 并清 mask，之后无关保存只读 `shared.latest`；新增 rv-core 三字段回归 `older_window_republish_never_reverts_newer_explicit_choice_in_any_profile_field` 与 rv-app 三字段回归 `older_window_republish_keeps_newer_explicit_choice_for_every_profile_field`（磁盘 config.json、shared_config 快照、live_config 镜像及退出自动更新 `update_mode`）、以及 `cli_overrides.rs` 单元回归；同步 `release-notes/v0.3.2.json`、`CHANGELOG.md`、双语 README、backlog BL-076 与本验收稿。T9 自测结果：`cargo test -p rv-core -p rv-app --locked` exit 0（rv-core `cli_overrides` 单测 +1、`v032_bl076_shared_cli_overrides` 4 passed；rv-app `v032_bl076_multi_window_cli_profile` 5 passed、binary 40 passed）；`cargo clippy -p rv-core -p rv-app --all-targets --locked -- -D warnings` exit 0；修复后 `local-check.ps1` exit 0（约 401.5s，79 blocks / 683 passed / 0 failed / 3 ignored）；release 单测 20 tests OK；`Cargo.lock` 未改动。

---

## 7. 封版前追加实测证据（2026-12-27）

### 7.1 Windows 11 实机 Tier 1 CUA 点检（`qa-cua/runs/2026-12-27-v032-pre-release/`，PASS 4 / FAIL 0 / BLOCKED 0）

- **被测程序**：`target/release/rookieview.exe` 隔离便携副本（38,264,320 B，SHA-256 `DED575F9ED86E59544CD75F9182C2E24AD2DEA48902F483D569320294B226197`；`rookieview-cli.exe --version` → `RookieView 0.3.2`）。
- **测试环境**：Windows 11 Pro `10.0.26300` x64，系统缩放 **150%**（`AppliedDPI=144`、`GetDpiForWindow=144`），默认窗口 `1804×1202`，GPU Vulkan / NVIDIA GTX 1650。
- **`CUA-VER-02`（PASS）**：标题显示 `album › 01-solstice-peaks.jpg [1/6] — RookieView 0.3.2`，顶部绿色横幅 `Updated to v0.3.2`；点击 `View Changes` 展示 `v0.3.2` 更新内容（Changed 1 条 + Fixed 3 条），点击 `Got it` 后弹窗与横幅均正常消失，0 crash。
- **`CUA-BL077-01`（PASS）**：默认 `1804×1202 @ 150%` 下弹窗标题、`×`、副标题、正文与底部 `Got it` / `View Full Changelog` 全部完整无裁切（`02-whatsnew-modal.png`）；经 UIA 缩小至 `1182×711` 触发溢出后（`02b-whatsnew-short-window-1200x720.png`），标题栏/副标题/底栏按钮依然固定可见，窗口滚轮仅滚动正文区至底部 `BL-077` 段落（`03-whatsnew-scrolled.png`），缩窗下点击 `Got it` 正常关闭；**主智能体已亲自审阅 `02` / `02b` / `03` 原始截图像素**。
- **`CUA-BL075-01`（PASS）**：`Ctrl+Shift+I` 与 `Ctrl+K` 均即时显示 OSD 并在 +3.5s 后自动消退；**`BL-075` 对应路径**：`Ctrl+2` 启动幻灯片 → 548ms 后按 `Delete` → +766ms（`13-bl075-timed-delete-immediate.png`）同时显示右上 `Slideshow stopped` OSD 与 `Move to Recycle Bin?` 确认窗 → +3.517s（`14-bl075-timed-3.5s.png`）确认窗保持打开、OSD 已完全消失 → 点 `Cancel` 返回基线，相册 6 文件原样未改，0 crash；**主智能体已亲自审阅 `13` / `14` 原始截图像素**。
- **`CUA-BL076-01`（PASS）**：独立便携实例 `app-bl076` 预置 `bandi_view_default` / `exit_app` / `stop_with_hint` / `last_seen_version: "0.3.1"` 并以 `--profile=classic` 启动：+2.64s 更新 `last_seen_version: "0.3.2"`，+10.76s 落盘自动更新检查（906 B），`input_profile` / `esc_action` / `nav_boundary` 全程保持基线零污染；窗口内 `Esc` 不退出、首图按 `Left` 环绕到 `[6/6]`；从 `Image` 面板点击 `New Window` 打开同 PID 第二窗口（`26413436`），新窗口同样继承 `classic` 行为（`Esc` 不退出、`Left` 环绕至 `[6/6]`）且磁盘 `config.json` 保持基线 906 B；关闭双窗后残留进程 0、临时目录已清理。

### 7.2 WSL2 `ubuntu_dev` 最终 `0.3.2` 树复验（PASS）

- 最终工作树只读 `rsync` 镜像至原生 ext4 `/home/hui/workspace/projects/RookieView`（前后 `--dry-run --checksum` 均为 0 差异，`Cargo.toml` / `Cargo.lock` / `release-notes/v0.3.2.json` / `cli_overrides.rs` SHA-256 与 Windows 完全一致）：
  - `cargo tree -p gpui_platform -e features -i gpui_platform_linux --locked` → **Exit 0**（2.36s；确认 `rv-app v0.3.2` 仍启用 `wayland` + `x11`）；
  - `cargo check --workspace --all-targets --locked` → **Exit 0**（25.16s）；
  - `cargo test --workspace --locked` → **Exit 0**（126.72s；**680 passed / 0 failed / 3 ignored**；新增 13 项 `v0.3.2` 测试全绿：rv-core 4 + rv-app 5 + rv-ui 4）；
  - `cargo build --release -p rv-app --locked` → **Exit 0**（3m46s；55,214,256 B，SHA-256 `83bf406674ca8b23210dfaf1c5ef8d74e38fdeb5d73d2f63ca51da1c609bef1d`）；
  - `./target/release/rookieview --version` → **Exit 0**（`RookieView 0.3.2`）；`pgrep -a rookieview` 为空，Windows 仓库零改动。

---

## 8. GitHub Actions CI / Release 与正式发布核验（2026-12-27）

- **发布标识**：
  - `main` 封版提交：`5a3b8cc673444b7d5a04792357a722f271fc948b`（`fix(release): prepare v0.3.2 maintenance release (BL-075/076/077)`；前置方案 A 治理提交 `13167cd`）
  - annotated tag `v0.3.2` 对象：`d3471f2addbbfcfc6cf53ecb569fbfc48e734f59`（本地与 `origin` 一致）
- **CI 流水线（`main @ 5a3b8cc`，run [`52084574768`](https://github.com/CodingRookie98/RookieView/actions/runs/52084574768)）**：**success**（总耗时 20m26s，UTC `08:56:50Z → 09:17:16Z`）
  - `Windows x64`（`161048975439`，20m22s）：success
  - `Linux x64`（`161048975654`，7m44s）：success
  - `License & Advisory Gate`（`161048975783`，19s）：success
- **Release 流水线（tag `v0.3.2`，run [`52084579580`](https://github.com/CodingRookie98/RookieView/actions/runs/52084579580)）**：**success**（总耗时 15m07s，UTC `08:56:53Z → 09:12:00Z`）
  - `Windows x64 release artifacts`（`161048990777`，14m37s）：success
  - `Linux x64 release tarball`（`161048991069`，11m22s）：success
  - `Publish GitHub release and rolling update manifest`（`161054233812`，19s）：success
- **GitHub Release [`v0.3.2`](https://github.com/CodingRookie98/RookieView/releases/tag/v0.3.2)**（`publishedAt = 2026-12-27T09:11:53Z`，`releases/latest = v0.3.2`，`isDraft = false`，`isPrerelease = false`）：

| 资产文件 | 精确字节数 | 本地独立复算 SHA-256（与 `SHA256SUMS.txt` / GitHub digest 一致） |
| :--- | :---: | :--- |
| `RookieView-v0.3.2-win-x64-setup.exe` | 13,117,325 | `186996ffc5dd92f383cd5076050456e720266ffcb9a92c86b2aa32bd3ccc0c8d` |
| `RookieView-v0.3.2-win-x64.zip` | 17,141,573 | `2ded08603899de255511d7803390b6317c867b92b0f0172a66a39b4fe8b35261` |
| `RookieView-v0.3.2-linux-x64.tar.gz` | 21,550,033 | `fbed8754a4adca6b06350df8823f97a36c0cd3923bbcf1a724b88770d2f636d2` |
| `LibRaw-0.22.3.tar.gz` | 612,705 | `7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c` |
| `SHA256SUMS.txt` | 386 | `45eb926c36570cdd8be6ff99faf6e7651af078324029d3b76c5901d1f2be5631` |

- **滚动更新清单 [`update-manifest`](https://github.com/CodingRookie98/RookieView/releases/tag/update-manifest)**（API `updated_at = 2026-12-27T09:11:57Z`）：
  - `channels.json`（5,449 B，SHA-256 `278880473fc6f9eaa6b6998afdbd59c348a50598e7eadf80a8bb0c7ffab65d02`）：`schema_version = 2`，`stable.version = "0.3.2"`，Windows installer / portable 与 Linux tarball 的 URL、精确字节数、SHA-256 全部匹配 `v0.3.2` Release；
  - `channels.json.sig`（89 B，Base64 解码 64 B Ed25519 签名，SHA-256 `9e6afaf18a0a2272b3d282c0d16cecbbb7a30d948d44b40f37ece4ecc035d28e`）：使用 `crates/rv-core/src/update.rs` 编译期内置公钥 `fWo0IMuKQCYcGpcfGgIRSOiCPOqe9Xbmhsk2/zUV0SM=` 对 `channels.json` 精确字节验签 **`verified = true`**（篡改尾字节负对照返回 **`false`**）。
