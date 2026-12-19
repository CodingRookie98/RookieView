# RookieView v0.1.2 验收记录（可扩展设置中心 + Ed25519 签名自更新 + 双语更新说明）

- **日期**：2026-12-19 / 2026-12-20（Asia/Shanghai）
- **版本**：`0.1.2`（Cargo workspace、Inno Setup `AppVersion`、`release-notes/v0.1.2.json`、README 徽章同步）
- **分支 / 基线**：`feat/v0.1.2` → 快进 `main`，基于 `14dd9a3`；实现提交 `5f9a760..76eaa68`，annotated tag `v0.1.2`
- **规格真相源**：[计划](./plans/2026-12-19-v0.1.2-plan.md) · [ADR-0009](./decisions/0009-v0.1.2-settings-signed-updater-whats-new.md) · [验证策略](./verification-policy.md)
- **结论**：**已发布**（Tier 0/3、Windows 安装/便携实机 QA、WSL2 Linux K1、Full 双轮隔离审查、GitHub Release 流水线与签名滚动清单均已完成并验证；见 `9）

---

## 1. 交付物与产物指纹

| 产物 | 字节数 | SHA-256 |
| :--- | ---: | :--- |
| `dist/RookieView-v0.1.2-win-x64-setup.exe` | 9,866,390 | `351228d75a7e0d599b21f06140446e4c7970621b1330a1108b1fe7cd52bf9a2f` |
| `dist/RookieView-v0.1.2-win-x64.zip` | 12,063,510 | `7b0bbfacd5c24ae9b98927237738ac148ca6bb1ab91cbb4fb31ee147c6a3e927` |
| `dist/SHA256SUMS.txt` | 198 | `2926a10d60a7cf5c2618b04bcfaca8500a0d1c981c3fdffc4169036b34110b83` |

便携 ZIP 清单实测包含：`rookieview.exe`、`rookieview-cli.exe`、`rookieview-updater.exe`、`portable.flag`、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`、`THIRD_PARTY_LICENSES.txt`、`ATTRIBUTION.md`。辅助进程 PE 子系统实测为 **2（Windows GUI）**，无 UPX 签名。

---

## 2. Tier 0：依赖门禁与自动化单测

| 检查 | 命令 | 结果 |
| :--- | :--- | :--- |
| 工作区全量门禁 | `pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/ci/local-check.ps1` | **exit 0**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo build --release -p rv-app --locked` 全通过 |
| 许可证/漏洞/来源门禁 | `cargo-deny --locked check` | **exit 0**：`advisories ok, bans ok, licenses ok, sources ok`（Windows `x86_64-pc-windows-msvc` + Linux `x86_64-unknown-linux-gnu` 双目标） |
| 发布清单脚本单测 | `python -m unittest scripts/release/test_generate_latest_json.py`（PATH 含 OpenSSL 3.5.7） | **17 tests OK**（notes 校验/嵌入、单版本 Markdown、OpenSSL Ed25519 签名往返、篡改拒绝、缺密钥 fail-closed、无部分产物） |
| 发布说明校验 CLI | `python scripts/release/generate-latest-json.py --check-release-notes release-notes/v0.1.2.json --version 0.1.2` | **exit 0** |
| 新增核心契约测试 | `crates/rv-core/tests/v012_contracts.rs`、`crates/rv-app/src/updater/*`、`crates/rv-app/tests/persistence_and_updater.rs`、`crates/rv-ui/tests/v012_ui_contracts.rs` | 全通过：Ed25519 缺签/篡改/错钥拒绝与 OpenSSL↔ring 互操作向量、退避 1h→6h→24h+手动清零、配置未知字段/旧 `update_auto_check` 迁移、白名单 ZIP 防 Zip-Slip/symlink/重复/超限、下载重定向白名单与取消清理、便携 swap 回滚、版本比较与状态门禁、Settings 注册表/3 级联动/内嵌双语 notes |

关键依赖：新增 `ring 0.17.14`、`base64 0.23.1`、`zip 9.10.0`（`default-features=false, deflate-flate2`）、`url 2.5.9` 与 Windows 专用 `windows-sys` 特性；`rv-core` 仍为纯 `std`，`rv-render` 无 UI/平台依赖。

---

## 3. WSL2 Linux K1 预检

- 环境：WSL2 `ubuntu_dev`，原生 ext4 目录 `~/rv-v012-k1`（源工作区同步，排除 `target`/`.git`/`dist`），`CARGO_TARGET_DIR=~/.cache/rv-v012-k1-target`，Rust 1.100.1。
- 结果：`cargo fmt --check` / `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` / `cargo test --workspace --locked` / `cargo build --release -p rv-app --locked` 均 **exit 0**（首次完整 Linux 构建 7m51s 成功；最终同步后增量复跑再次通过）。
- 说明：Linux GUI 交互/视觉（K3）仍按 `BL-024` 暂缓豁免；Linux 不支持应用内更新（回退打开 Release 页）。

---

## 4. Windows 打包与实机安装/便携 QA

### 4.1 打包

`pwsh -File scripts/release/package-win.ps1 -Version 0.1.2` → **exit 0**；portable ZIP 含更新辅助进程；Inno Setup 6.7.3 编译成功（含 `AppMutex=RookieViewSingleMutex`、`CloseApplications=yes`、`RestartApplications=yes` 与 `/RVPOSTUPDATE=1` 静默更新后重启逻辑）。

### 4.2 `scripts/qa/v012-updater-and-installer.ps1`（6/6 PASS，exit 0）

| 检查 ID | 结果 | 证据摘要 |
| :--- | :---: | :--- |
| `inputs.present` | PASS | v0.1.1/v0.1.2 安装包与便携 ZIP 齐全 |
| `install.v011_silent_per_user` | PASS | v0.1.1 静默安装到临时目录，`rookieview-cli --version` = `RookieView 0.1.1` |
| `install.v012_silent_upgrade_and_config_preserved` | PASS | 以 `/CURRENTUSER /VERYSILENT /SUPPRESSMSGBOXES /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS /RVPOSTUPDATE=1` 升级；安装器自动重启新版本；CLI = `RookieView 0.1.2`；`config.json` 哨兵、未知字段与 `last_seen_version=0.1.2` 均保留；二进制含 `RookieViewSingleMutex` |
| `uninstall.silent_files_removed_userdata_kept` | PASS | 静默卸载移除程序文件并保留用户配置哨兵 |
| `portable.zip_helper_pe_gui_no_upx` | PASS | ZIP 含 `rookieview-updater.exe`，PE 子系统=2（GUI），无 UPX 特征 |
| `portable.whitelist_swap_data_preserved_and_old_cleaned` | PASS | 辅助进程 exit 0、`update-status.json` = `applied/replaced 8 files`、`rookieview.exe` 哈希替换为新版；`portable.flag`/`data/library.db`/用户文件哈希不变；`--post-update` 稳定首帧后 `.old` 与白名单暂存文件清理，无关暂存文件保留 |

原始 JSON 报告：`scripts/qa/out/v012-updater-and-installer.json`（被 `.gitignore` 忽略的本地运行证据）。

---

## 5. Win32 真实窗口验收

> 说明：本环境 CUA 原生应用授权请求超时（`APP_ACCESS_TIMED_OUT`），按环境返回改用仓库既有 Win32 前台/输入/截屏方式（同 `scripts/qa` 验收路线）操作真实 `rookieview.exe` 窗口；截屏保存于本地忽略目录 `qa-cua/runs/2026-12-19-v012-ui/shots/`。

### 5.1 实际应用窗口（portable v0.1.2，1200×800 @150%）

| 场景 | 结果 | 证据 |
| :--- | :---: | :--- |
| 全新安装空屏启动 | PASS | 仅空屏提示，无 What's New（`fresh`） |
| `Ctrl+,` 打开 Settings | PASS | 左栏 5 分类 + 5 个预留扩展槽位、右栏 General 表单（`03-settings-general.png`） |
| 设置各分组 | PASS | View & Input（按钮组即时生效）、Photo Folders（0/20 + Add Folder… + 空态）、Updates（频道、3 级联动勾选、说明、状态、Show/Hide Advanced 与清单 URL 重置）、Diagnostics（重启徽章、预算预设、Open Logs Folder）（`04`–`09` 截图） |
| 语言即时切换 | PASS | 切换简体中文后标题/菜单栏/Settings/About 即时更新；后续再次启动保持 zh-CN（`10-settings-zh-general.png`） |
| 主题即时切换 + 需重启徽章 | PASS | 深色主题立即生效并持久化；Diagnostics 显示“需重启生效 / 立即重启”与固定设置项（`14-settings-zh-dark-fixed.png`） |
| About 瘦身（`F1`） | PASS | 仅保留版本/作者/仓库/协议/技术栈/标语 +「打开设置」「查看当前版本变更」「关闭」（`12-about-zh-dark.png`、`15-about-zh-dark.png`） |
| What's New 弹窗（从 About 打开） | PASS | 双语内嵌说明完整可读，底部按钮可见（初测发现 zh 长文案在 520px 高度被裁剪，已移除高度上限并重测通过：`16-whats-new-zh-dark-fixed.png`） |
| 升级后空屏启动 | PASS | 将配置 `last_seen_version` 清空模拟 v0.1.1→v0.1.2 升级，空屏启动自动弹出 What's New（`17-upgrade-modal.png`） |
| 升级后带图片参数启动 | PASS | 打开 `01-solstice-peaks.jpg` 正常显示 24MP 图片与 EXIF 浮层，仅顶部显示非阻塞绿色提示条「已更新至 v0.1.2 / 查看变更 / 忽略」（`18-upgrade-image-banner.png`） |
| 更新提示条 → 统一更新弹窗 / 下载进度 / 取消 / ReadyToInstall / 应用回调 | PASS（独立临时演示二进制，未随包发布，已删除） | 通过真实 `ViewerShell` + `ShellConfig` 回调注入：Available 弹窗展示标题/频道/大小/双语说明/操作按钮（`20-update-dialog-available.png`）；下载中进度条与百分比/Cancel（`21-update-downloading.png`、`25-update-downloading-mid.png`）；点击 Cancel 后回到 Available（`26-update-cancelled-after.png`，事件日志 `download-started → download-cancelled`）；下载完成进入 ReadyToInstall（`22-update-ready.png`）；点击「重启并更新」触发 apply 回调（`demo-events.log: apply-called`） |
| 配置持久化/迁移 | PASS | 实测 UI 修改后生成 `config.json` 同时写入 `update_mode` 与兼容 `update_auto_check`；QA 中未知字段与旧字段经真实应用首帧保存后保留 |

### 5.2 未在本机实测的部分（显式标注）

- **真实生产签名清单的应用内下载/安装全链路**：`v0.1.2` 尚未推送/发布，无法从真实 Release 拉取由生产私钥签发的 `channels.json.sig`；Ed25519 验签成功/失败、篡改/缺签/错钥拒绝与 OpenSSL↔ring 互操作已由单测覆盖，真实 app 在默认清单不可达时按 Fail-Closed 进入 `Unavailable` 状态（Settings 显示 “Update check failed: timeout: global”）。
- **Per-Machine 真实 UAC 提权更新**：参数构造（`/ALLUSERS`）、`requires_elevation`、退出自动应用降级与安装器 `ExecAsOriginalUser` 重启路径已由单测/代码路径与 Per-User 实机验证；未在真实管理员 UAC 交互下执行 Per-Machine 安装升级。
- **GitHub Actions 首次远端运行**：`release.yml`/`ci.yml` 已通过 YAML 解析、bash 语法与伪造 `gh` 模拟分支测试（E-1 证据），实际 Secrets/Release 上传需推送后验证。
- **代码签名 / SmartScreen**：未采购证书，属计划明确排除项，文档已披露。

---

## 6. Full 双轮隔离对抗审查（`dual-round-review`）

### 6.1 R1 红队（独立上下文，只读）

结论：**BLOCKERS — P0=0，P1=1，P2=6，P3=2**。

- **R1-01 [P1]** 安装版重启更新未可靠重启且未传 `--post-update`（静默 `[Run]` 跳过、应用先于 Restart Manager 退出）。
- **R1-02 [P2]** 多窗口手动更新仅关一个窗口 → helper 等待父进程超时；`AutoApplyOnExit` 可能双 helper。
- **R1-03 [P2]** `--post-update` 在最早启动阶段清理 `.old`，早于新版本首帧。
- **R1-04 [P2]** 首启即回写配置会持久化临时 `--profile` 覆盖，并在展示前标记 What's New 已读；`!=` 判断会在降级时误弹。
- **R1-05 [P2]** 注册表安装类型探测把空 `InstallLocation` 当匹配并可能误判 Per-Machine。
- **R1-06 [P2]** `AutoApplyOnExit` 仅挂在 `Effect::ExitApp`，原生关窗（Alt+F4/最后窗口关闭）不触发。
- **R1-07 [P2]** 更新检查结果可覆盖 Downloading/ReadyToInstall；下载缺少互斥可并发写同一 `.part`。
- **R1-08 [P3]** 清单 URL 带查询串时 `.sig` 拼接错误。
- **R1-09 [P3]** 便携版初始进度总大小误用安装包尺寸。

### 6.2 Lead 修复摘要

1. 安装器新增 `/RVPOSTUPDATE=1`：`apply_update` 为静默升级追加该参数，Inno `CurStepChanged(ssPostInstall)` 通过 `ExecAsOriginalUser` 启动 `rookieview.exe --post-update`；QA 实机验证升级后自动重启并写入 `last_seen_version`。
2. 手动应用/重启改为清空 ready 槽后直接 `cx.quit()`，多窗口也整进程退出；共享 ready 槽 `take()` 防重复 helper。
3. `cleanup_after_update` 与 `mark_seen` 移至 `ViewerShell::render` 首次渲染（所有路径含空屏/加载/错误）后的后台延时任务（400ms/200ms）；移除启动最早期清理与回写。
4. 标记 seen 使用未叠加 CLI profile 覆盖的磁盘配置且保留未知字段；`should_show_whats_new` 改用 `version_is_newer`（SemVer 升降级/预发布比较），同版或降级不弹。
5. 安装类型探测改为仅匹配非空且规范化后与 exe 目录完全一致的 `InstallLocation`（HKLM→PerMachine、HKCU→PerUser），移除 DisplayName 兜底并补单测。
6. 新增全局 `cx.on_app_quit` 钩子，按共享的实时持久化配置与 ready 槽触发 `AutoApplyOnExit`，覆盖原生关窗/系统退出；UI `ExitApp` 路径保留并清槽防双触发。
7. `rv-core` 在 Downloading/ReadyToInstall 状态拒绝新的检查/下载命令；UI 结果处理忽略该期间的覆盖并持久化退避元数据；下载器与设置按钮增加互斥/隐藏；补状态机测试。
8. `.sig` URL 基于路径追加并保留 query、去除 fragment，且过 allow-list；初始下载总大小置 0 并显示本地化「正在准备下载…」。

### 6.3 R2 元架构师终审（Full 模式）

**裁决：Zero Blockers — Full review 放行。**

- R2 逐项复核 R1-01..R1-09 全部判定“已修复”，并给出对应 `file:line` 证据（见本轮 R2 只读报告）。
- 新发现遗留仅 2 条 **P3（非阻断）**，已登记为 `BL-039`（mark-seen 200ms 窗口可能覆盖同瞬设置写入）与 `BL-040`（AutoApplyOnExit 失败路径在全局 quit 钩子重试两次、外链可能打开两次）；不影响 v0.1.2 放行。
- R2 同时确认：手动 Apply/Restart 成功路径先清空共享 ready 槽再 `cx.quit()`，全局 `on_app_quit` 不会重复拉起 installer/helper；GPUI 0.3.0 默认 `QuitMode` 在 Windows 最后窗口关闭时触发 quit observers，原生关窗路径成立。

---

## 7. 文档同步与收口

- 更新：`CHANGELOG.md`（[0.1.2] 完整 Added/Changed/Fixed）、`README.md` / `README.zh-CN.md`（版本徽章、v0.1.2 功能、截图重拍、安全/部署说明）、`docs/guides/installation-and-data.md`（更新模式、Ed25519/SHA-256、便携暂存、未签名 SmartScreen 提示、网络访问范围）。
- 关闭待办：`BL-023`、`BL-037`、`BL-038` → 已闭合；`BL-025` 核心清单安全项已随 v0.1.2 交付，余下 Linux 分发/后续加固保留 Open。
- 截图：`docs/assets/preview-dark.png`、`preview-dual-page.png`、`preview-navigator-zh.png` 按 v0.1.2 新主题/单色 SVG 图标重拍；新增 `preview-settings-zh.png`（简体中文设置中心）。
- `docs/SHA256SUMS.txt` 已按变更后的 docs 文件重新生成。

---

## 9. GitHub 发布记录（2026-12-19 / 2026-12-20）

- **发布提交 / Tag**：`76eaa68` / annotated `v0.1.2`（已推送至 `origin/main` 与 `origin/tags/v0.1.2`；发布前代码提交 `5f9a760..76eaa68`）
- **GitHub Release**：https://github.com/CodingRookie98/RookieView/releases/tag/v0.1.2 （published `2026-12-19T16:52:49Z`，非 prerelease）
- **Release 工作流**：run [50512640936](https://github.com/CodingRookie98/RookieView/actions/runs/50512640936) — **success**（Linux x64 release tarball 7m53s、Windows x64 release artifacts、Publish GitHub release and rolling update manifest 17s 全绿）
- **main CI 工作流（发布提交）**：run [50512641042](https://github.com/CodingRookie98/RookieView/actions/runs/50512641042) — **success**（Windows x64 / Linux x64 / License & Advisory Gate 全绿）
- **发布资产（CI 构建；SHA-256 与 Release 的 `SHA256SUMS.txt` 及滚动清单一致）**：

  | 资产 | 大小 (bytes) | SHA-256 |
  | :--- | ---: | :--- |
  | `RookieView-v0.1.2-win-x64.zip` | 12,054,288 | `4c428c181233791c9e791676c530adaeb4615f0467d8886aee3ce1db99cebd8e` |
  | `RookieView-v0.1.2-win-x64-setup.exe` | 9,867,096 | `04eea296c2946675967ae0740fee027337c8549c0ab5f6d02cd590cd22e98ab7` |
  | `RookieView-v0.1.2-linux-x64.tar.gz` | 12,397,007 | `5fcdee34bdf8dceb1d6f64e07eeb804df0046f308a79f0f5cc6cfb8681956503` |
  | `SHA256SUMS.txt` | 299 | `820d9e888e8534e9a70e0e1dcfa3958e5becf7bbc61d4abd6ae7e72b9fee8e4f` |

  - 说明：CI 重建资产的哈希/大小与本地 `dist/` 不同属预期（构建环境与工具链版本差异）；对外分发以 GitHub Release 资产为准。
- **滚动更新清单**：`update-manifest` 的 `channels.json` 已更新为 `stable.version = 0.1.2`，三个资产 URL / SHA-256 / 大小与 Release 一致，内嵌 `en` 与 `zh-CN` 更新说明；`channels.json.sig`（89 字节 Base64，64 字节 Ed25519 签名）已用仓库内置生产公钥（SPKI 由 raw 32B `7d6a3420...3515d123` 构造）经 OpenSSL `pkeyutl -verify -rawin` 验证通过（`Signature Verified Successfully`）。当前仅 stable 频道（Preview 未发布）。
- **官方 Release 资产复验**：下载 GitHub Release 三个资产 + `SHA256SUMS.txt` 校验全 OK；以官方 `setup.exe` / `zip` 参数重跑 `scripts/qa/v012-updater-and-installer.ps1` → **6/6 PASS, exit 0**（JSON：`qa-cua/runs/2026-12-20-v012-release/v012-release-qa.json`，本地忽略目录）。
