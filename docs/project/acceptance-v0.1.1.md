# RookieView v0.1.1 验收记录 (Acceptance)

> 日期：2026-12-19 · 分支：`feat/v0.1.1` · 方案 B 全量范围：BL-026/010/012 + BL-034 + BL-035 首期 + BL-036 Stage 1 + BL-016/014
> 需求与决策真相源：[v0.1.1 实施计划](./plans/2026-12-19-v0.1.1-plan.md) · [v0.1.1 CUA 验收剧本](../../qa-cua/suites/v011-acceptance.md)

---

## 1. 交付制品与哈希

| 制品 | 大小 (bytes) | SHA-256 |
| :--- | ---: | :--- |
| `dist/RookieView-v0.1.1-win-x64.zip` | 11,280,783 | `22c343e1fc4996ce54cf29d10252891e6198c301023b9661857a29074e877b95` |
| `dist/RookieView-v0.1.1-win-x64-setup.exe` | 9,546,342 | `fef375ae53ea3400c1a800f51baa23ad4c5afe0bd3fbc974ef71b2e95e3b8131` |
| zip 内 `rookieview.exe` | 26,779,648 | `2df65e9391838a10f79ebab5eabf8583bd67f2c7c33976183c272c31fe0914bb` |

> 注：以上为最终 HEAD `84d4ed9` 的 release 构建重新打包后的最终制品（zip 内 `rookieview.exe` 哈希与 `target/release/rookieview.exe` 一致；含 HDR `HDR (On)` 文案的冒烟截图 `final-hdr-on.png`）；`dist/SHA256SUMS.txt` 与之一致；针对最终 setup 已重跑 `v011-shell-registration.ps1` 19/19 PASS。

- `rookieview-cli.exe --version` → `RookieView 0.1.1`（exit 0）。
- zip 内容：`rookieview.exe`、`rookieview-cli.exe`、`portable.flag`、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`、`THIRD_PARTY_LICENSES.txt`、`ATTRIBUTION.md`。
- setup 由 Inno Setup 6.7.3 编译（`scripts/release/package-win.ps1 -Version 0.1.1`，Exit 0）；默认 `AppVersion=0.1.1`、`ChangesAssociations=yes`。

---

## 2. Tier 0 无头门禁（Windows）

- `pwsh scripts/ci/local-check.ps1`（fmt → clippy `--workspace --all-targets --all-features --locked -D warnings` → `cargo test --workspace --locked` → `cargo build --release -p rv-app --locked`）：**Exit 0**（E-2 后一次、图标 Phase 2 + 语言包清理后一次、R1 修复后 `cc9497d` 一次、最终 HEAD `84d4ed9` 一次）。
- 测试汇总：**225 passed / 0 failed / 1 ignored**（ignored 为 `gpu_smoke_bgra8_channel_ordering_and_dual_page_d4_render`，原因 `requires local GPU`）。
- 新增覆盖：`rv-core/tests/sort_and_move_osd.rs`（8）、`rv-image/tests/date_taken_provider.rs`（3）+ `date_taken.rs` 单测、`rv-ui/tests/ui_interaction_v011.rs`（17，含 8 线程同名目标并发 Move 竞态）、`crates/rv-ui/src/shell_actions.rs` 单测（5：neighbor_after_move / copy_file_exclusive 不覆盖与缺源清理）、`rv-ui/tests/icons_contracts.rs`（8）、locale 符号扫描与 HDR/CCW 文案断言、rv-app logging spec 单测与 rv-image 真实 EXIF 静态 fixtures（JPEG/TIFF，含 GPS/DateTimeOriginal/非法日期/损坏 APP1）。

---

## 3. Windows Shell 注册表真机 QA

执行：`pwsh scripts/qa/v011-shell-registration.ps1`（针对最终 `dist/RookieView-v0.1.1-win-x64-setup.exe` 与 0.1.1 二进制）→ **Exit 0，19/19 PASS**；JSON：`scripts/qa/out/v011-shell-registration.json`（gitignored）。

覆盖断言：
- 静默 Per-User 安装 Exit 0；`rookieview.exe` / `rookieview-cli.exe` / `unins000.exe` 存在且无 `portable.flag`。
- `Applications\rookieview.exe`（FriendlyAppName/DefaultIcon/open command + 16 个 SupportedTypes 别名）；10 个 `RookieView.Image.<fmt>` ProgID；16 个扩展名 `OpenWithProgids`；`RegisteredApplications\RookieView`；`Capabilities` 与 16 条 FileAssociations。
- 16 个扩展名默认值安装前后**完全不变**（不劫持默认应用）；`HKCR` 与 `HKCU\Software\Classes` 双视角核对。
- `SystemFileAssociations\.ext\shell\RookieView` 16 个级联菜单 + `Directory\shell\RookieView`；`reg.exe query` 实际可见。
- 静默卸载 Exit 0；RookieView 写入的键/值全部移除，既有 sibling 值与扩展名默认值保留；用户数据哨兵保留；安装目录移除。
- 便携零写入：`rookieview-cli.exe --version` 输出 `RookieView 0.1.1`，运行前后 `HKCU\Software\RookieView` 与 `Applications\rookieview.exe` 均不存在。

未实测项：Per-Machine（`/ALLUSERS`、需要管理员/UAC）与 `/TASKS=` 子集选择未实跑（依赖 Inno 标准 `HKA`/`Tasks:` 语义）；Explorer 右键菜单真实桌面视觉见 §5 R2。

---

## 4. 真实窗口交互验收（Win32 验收脚本替代 CUA 工具）

> 说明：`cua.getApp` 对 `rookieview` 的访问审批超时（APP_ACCESS_TIMED_OUT，未获授权），依本地执行约定改用仓库既有 `scripts/qa/common.ps1` 的 Win32 辅助（`EnumWindows`/`SetCursorPos`/`mouse_event`/`keybd_event`）对被测便携版进行真实窗口输入与窗口截图。测试载体：`%TEMP%\rv-cua-v011\portable`（`portable.flag` + `data/config.json` 配置一个 Photo Folder 槽位指向 `%TEMP%\rv-cua-v011\photo-dest`）；截图位于 `qa-cua/runs/2026-12-19-v011-cua/shots/`（gitignored）。

| 用例 | 结果 | 实测证据摘要 |
| :--- | :---: | :--- |
| P1 启动/标题/图标 | PASS | `rookieview.exe album\01-paris-2021.jpg` → 标题 `album › 01-paris-2021.jpg [1/6] — RookieView 0.1.1`；截图 `p1-start.png`：顶栏 File/EXIF/GPS、标题栏 4 按钮与 EXIF 浮层 3 钮图标正常、EXIF 显示 `Taken 2021-03-01 10:00:00` |
| P2 GPS 按钮 | PASS | 有 GPS 图点击 GPS → 前台窗口标题 `OpenStreetMap 和另外 11 个页面 - 个人 - Microsoft Edge`（浏览器打开 OSM）；切到 `02-tidal-2020.jpg [2/6]` 点击 GPS → 右上 toast `No GPS location data in this image`（`p2b-no-gps-toast.png`），未打开新页 |
| P3 Scrubber | PASS | 悬停底缘出现进度条；拖拽 60→1760px：`06-animated.gif [6/6]`；点击 x=897：`03-harbor-2023.jpg [3/6]`（与 `scrubber_index_from_x` 期望一致）；动画条新图标正常（`p3-after-drag.png`）。**R1-4 修复后复测**：NameDesc 5 图列表中点点击 x=911 → `04-desert-2019.jpg [3/5]`（索引 2，fill 刻度与点击一致，`r1fix-scrubber-mid2.png`） |
| P4 Sort 日期升降序 | PASS（Created 仅面板存在性） | 点击 `Taken ↑` 当前图 03-harbor 从 `[3/6]`→`[5/6]`（EXIF 日期升序正确）；`Taken ↓` → `[1/6]`；`Created ↑/↓` 按钮可见且可点击，顺序语义由 rv-core 单测覆盖（Created 单测使用 60ms 间隔临时文件） |
| P5 Photo Folder | PASS | 点击 Move：03-harbor 从 album 消失、dest 出现、标题刷新为 `01-paris-2021.jpg [2/5]`、toast `Moved to photo-dest`（`p5-after-move.png`）；行点击 Copy：dest 新增 01-paris，源保留，toast `Copied to photo-dest`；再次 Move 同图 → 错误 toast `Move failed: a file with the same name already exists in the destination folder` 且源/目标不变；Open → 文件管理器前台窗口 `photo-dest - Arke`（随后已关闭该窗口）。**R1-1/R1-2 修复后复测（最终 zip）**：切到 Name↓ 后 `01-paris-2021.jpg [6/6]`，Move 后 album 剩 5 文件、dest 出现 `01-paris-2021.jpg`、标题为当前降序相邻的 `02-tidal-2020.jpg [5/5]`（`r1fix-after-move.png`）；并发不覆盖由 8 线程单测覆盖 |
| P6 BL-010 OSD 复位 | PASS | 点底栏 `+` → 画面放大、右上蓝色 `Zoom: 54%` OSD（`p6-zoom-osd.png`）；点底栏百分比（ViewFit）→ 回到 `47%` 适配，OSD 消失（`p6-after-fit.png`） |
| P7 BL-012 窄窗避让 | BLOCKED（真实提示条不可离线触发） | 缩窄到 560×800 后 EXIF 浮层顶栏/底栏/图标布局正常（`p7-narrow-exif.png`、`p7-narrow-hover.png`）；更新提示条需 `UpdateState::Available`，离线无法触发，未实拍重叠场景。逻辑由 `update_notice_clearance_shifts_exif_only_when_notice_visible_and_narrow` 单测覆盖 |
| P8 图标全覆盖/主题 | PASS | 右键菜单 7 快捷图标（浅色 `p8-context-menu.png`）与 Image 面板（`p8-image-panel.png`）；切 `Dark` 后顶栏/面板图标随主题变浅色且可读（`p8-theme-dark.png`）；复回 `Follow System` 正常；动画条图标见 P3 截图 |
| P9 Esc 退出与回归 | PASS | 新启动便携版打开 `02-tidal-2020.jpg`，按 Esc 后进程退出码 `0`；无残留 `rookieview` 进程 |
| R2 Explorer 级联菜单目视 | BLOCKED | 未在 Explorer 桌面 UI 中实际展开右键级联（Win11 菜单视觉与点击未肉眼验证）；注册表键/值与 `reg query` 由 §3 脚本 19/19 验证，经典 `SubCommands`+内联 `shell` 结构按 Windows Shell 规范写入 |

补充：窄窗 560px 下底栏横向内容被裁切（无换行、右侧按钮不可见）为既有 v0.1.0 布局行为，本轮未修改；不影响本轮验收项。

---

## 5. 跨平台 WSL2 K1（ubuntu_dev）

- WSL2 原生 ext4 仓库 `/home/hui/workspace/projects/RookieView` 依次同步并验证 `0a9d728`（216 passed）→ `cc9497d`（225 passed）→ 最终 `84d4ed9`（detached；未改 main，未 push）。
- 最终提交 `84d4ed9` 上：`cargo fmt --all -- --check` Exit 0；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` Exit 0；`cargo test --workspace --locked` Exit 0（**225 passed / 0 failed / 1 ignored**）；`cargo build --release -p rv-app --locked` Exit 0。
- 过程记录：`cc9497d` 首轮最终 K1 暴露 `ui_interaction_v011.rs` 两行超长未 rustfmt（fmt Exit 1，其余三项通过）；Windows 侧 `cargo fmt --all` 修正后提交 `84d4ed9`，WSL 复跑四项全绿。
- 未测：WSLg GUI/GPU 视觉（`gpu_smoke_*` ignored）、Linux 安装器/桌面集成（按 v0.1.0 决策仍为实验性，BL-024）。

---

## 6. 独立对抗审查 (dual-round-review)

- **R1 独立红队（隔离上下文，高推理档，范围 `4c7d1b8..0a9d728`）：Verdict `BLOCKED`**，报 2 个 P1 + 2 个 P2：
  - `R1-1` P1：`move_file_without_overwrite` 先检查再 rename/copy 的 TOCTOU——并发出现同名目标时会被 rename/copy 覆盖并删除源文件；
  - `R1-2` P1：移动成功后按 `DocumentList::from_dir` 自然名升序选邻居，破坏了 `NameDesc/TakenDesc` 等当前排序的相邻语义；
  - `R1-3` P2：locale 仍有 `panel-transform-ccw`（`↺`）与 `menu-hdr-checked`（`[✓]`）符号残留；
  - `R1-4` P2：Scrubber 填充比例 `(index+1)/len` 与点击映射 `index/(len-1)` 刻度不一致。
- **处置**：全部采纳并修复（`cc9497d`：R1-1 改为 `hard_link` / `create_new` 原子 no-replace + 独占复制回退并加 8 线程并发测试；R1-2 改为从当前排序快照选邻并抽 `neighbor_after_move` 单测；R1-3/R1-4 一并修正并补测试；Lead 追加把 HDR 开启态改为纯文字 `HDR (On)` / `HDR（开）` 以保留状态区分）。R2 未触发：P1 无争议且本次非架构重写/鉴权/交易类高危 Full 审查。
- **R1 Scoped Delta 复核（`cc9497d`）：Verdict `PASS`（0 个 P0/P1）**——R1-1/R1-2/R1-3/R1-4 逐项确认根治；新增 1 个 P2 `R1-5`：`copy_file_exclusive` 回退路径未复制源文件权限位/属性（内容与“不覆盖”语义正确）。`R1-5` 不阻断，登记为 `BL-038`（`v0.1.x` 下次触碰 Move）。**Zero Blockers 达成。**

---

## 7. 未验证 / 遗留项

1. `BL-012` 真实更新提示条 + EXIF 窄窗重叠的实拍（离线无法构造 `Available`）；仅有单测与代码审查。
2. Explorer 中 `RookieView >` 级联菜单的真实桌面视觉/点击与 Windows 11“更多选项”位置（注册表契约已由 QA 脚本断言）。
3. Per-Machine `/ALLUSERS` 安装写 HKLM、`/TASKS=` 子集选择、交互式安装器向导语言选择的新任务文案未实跑（静默默认任务与中文任务文案曾实测）。
4. 顶层 `cua` 工具因访问审批超时未使用；已用 Win32 输入/截图脚本替代并留存截图。
5. README / README.zh-CN 展示截图仍为 v0.1.0 旧图标时代素材 → 已登记 `BL-037`（v0.1.2 / 下次素材刷新）。
6. 窄窗下底栏按钮横向裁切为既有布局限制（未在本轮处理）。
7. `R1-5`（P2，非阻断）：跨卷/不支持硬链接回退路径未保留源权限位/属性 → 已登记 `BL-038`。
8. `BL-015` 等旧账不在本轮范围；`BL-035` ②/③ 与 `BL-036` Stage 2 仍留在 backlog 后续版本。

---

## 8. 文档与清单同步

- 已同步：README.md / README.zh-CN.md、docs/project/roadmap.md、docs/project/backlog.md（闭合 BL-010/012/014/016/026/034，BL-035/036 标注首期/Stage 1 已交付，登记 BL-037、BL-038）、docs/guides/installation-and-data.md（§1.4 Shell 集成、§4 `--debug-log` 范围、§5.1 卸载清理）、CHANGELOG.md、docs/project/plans/2026-12-19-v0.1.1-plan.md（DONE）、docs/project/acceptance-v0.1.1.md、qa-cua/suites/v011-acceptance.md、docs/SHA256SUMS.txt。
- 未 push、未打 tag、未创建 GitHub Release（用户未要求）。

---

## 9. GitHub 发布记录（2026-12-19）

- **发布提交 / Tag**：`75acecd` / annotated `v0.1.1`（已推送至 `origin/main` 与 `origin/tags/v0.1.1`）。
- **GitHub Release**：https://github.com/CodingRookie98/RookieView/releases/tag/v0.1.1 （published `2026-12-19T13:34:48Z`，非 prerelease）。
- **Release 工作流**：run [50492651159](https://github.com/CodingRookie98/RookieView/actions/runs/50492651159) — **success**（Windows x64 / Linux x64 / Publish GitHub release and rolling update manifest 全绿）。
- **main CI 工作流**：run [50492646899](https://github.com/CodingRookie98/RookieView/actions/runs/50492646899) — **success**（Windows x64 / Linux x64 / License & Advisory Gate）。
- **发布资产（CI 构建；SHA-256 与 Release 的 `SHA256SUMS.txt` 及滚动清单一致）**：

  | 资产 | 大小 (bytes) | SHA-256 |
  | :--- | ---: | :--- |
  | `RookieView-v0.1.1-win-x64.zip` | 11,272,968 | `190103cf8e56177bced4b5e7ebe3d274773594cd56a7ed2a8866207d5e646889` |
  | `RookieView-v0.1.1-win-x64-setup.exe` | 9,537,935 | `3671757828bcfe68ba8545f22bc6ac92b10a1cf1d7496d323ab4d2d473a9e7a4` |
  | `RookieView-v0.1.1-linux-x64.tar.gz` | 12,057,724 | `a72ce827f595cfa8525395ab0da753ff58f37c3332e7c2bc74e6f16563aec339` |
  | `SHA256SUMS.txt` | 299 | `71ed04bbd5803cda4fb879d739f4555381477234cab89be7ac6817bd9dfb92b6` |

  - 说明：CI 重建资产的哈希/大小与本地 `dist/` 不同属预期（构建环境与工具链版本差异）；对外分发以 GitHub Release 资产为准。
- **滚动更新清单**：`update-manifest` 的 `channels.json` 已更新为 `stable.version = 0.1.1`，三个资产 URL / SHA-256 / 大小与 Release 一致；`min_supported_version = 0.0.1`；当前仅 stable 频道（Preview 未发布）。
