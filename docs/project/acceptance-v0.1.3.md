# v0.1.3 验收记录（预览时删除当前图片）

- **验收日期**: 2026-12-20
- **基线 / 分支**: 基线 `main` @ `ab7eb17`；已合入 `main` @ `a7e4ed7`（annotated tag `v0.1.3`，发布记录 `3acf17f`；详见 §7）
- **结论**: **通过** — L0/L1 自动化门禁、WSL2 K1、L2 Windows 桌面实机验收与 `dual-round-review` Full 双轮终审均完成且无阻断项；仅余非阻断残余建议与全量 Tier 3 不在本版本范围。

## 1. 自动化门禁与依赖审计

| 检查 | 结果 | 说明 |
| :--- | :---: | :--- |
| `scripts/ci/local-check.ps1` | 通过 | `cargo fmt --all -- --check`、`clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`（304 passed / 0 failed / 1 ignored 既有 GPU 测试）、`cargo build --release -p rv-app --locked` 全部 Exit 0 |
| `cargo-deny 0.22.3 --locked check`（Windows 双目标） | 通过 | `advisories ok, bans ok, licenses ok, sources ok`；无 `tokio`、无外部 copyleft-only 依赖 |
| WSL2 `ubuntu_dev` 原生 ext4 K1 | 通过 | `cargo test --workspace --locked` 退出 0（40 个 `test result: ok` 块，含 Linux `FileSystem` 分类单测）；`cargo-deny --locked check` 四项 ok |
| 发布说明校验 | 通过 | `scripts/release/generate-latest-json.py --check-release-notes release-notes/v0.1.3.json --version v0.1.3` Exit 0 |

## 2. Windows 桌面实机验收（release 二进制 + CUA）

| 验收项 | 结果 | 实测证据 |
| :--- | :---: | :--- |
| 默认 `Delete` 文案、确认框、焦点取消 | 通过 | 中文界面按 `Delete` 弹出「移至回收站？」（文件：001-alpha.png，含“以后移至回收站时不再提示”勾选框，默认焦点「取消」）；按 `Enter`/`Esc` 关闭后文件仍在、画面不变 |
| 勾选不再提示 + 移至回收站 + 回收站还原 | 通过 | 勾选后确认：`001-alpha.png` 从目录消失，界面自动补位到 `002-beta.png [1/2]`；`config.json` 持久化 `confirm_delete_to_trash: false`；Shell.Application 枚举回收站确认 `DeletedFrom` 指向测试目录，执行 `Restore` 动词后文件回到原目录 |
| 关闭确认后直接删除 | 通过 | `confirm_delete_to_trash=false` 时按 `Delete` 无弹窗直接移入回收站，`002-beta.png` 消失并跳到 `003-gamma.png [2/2]` |
| Settings：删除方式与确认策略 | 通过 | **设置 → 查看与交互** 显示「默认删除方式：移至回收站 / 永久删除」与「移至回收站前确认」；切到「永久删除」后确认项变为置灰勾选并显示「永久删除始终需要确认，无法关闭。」；`config.json` 持久化 `delete_mode: permanent`；切回回收站后恢复可编辑 |
| 永久删除强制确认 | 通过 | `Shift+Delete`（回收站默认模式下）与 `Delete`（`delete_mode=permanent`）均弹出「永久删除此图片？」红色确认按钮，无“不再提示”；确认后 `003-gamma.png` 从磁盘移除且不在回收站中 |
| 双页仅删主图 | 通过 | 切 `7` 进入 Dual Page L→R，标题 `a.png [1/2]`、EXIF 显示主图 a.png / 副图 b.png；确认框仅指向 `a.png`；确认后目录保留 `b.png,c.png`，窗口显示 `b.png [1/1]`（新跨页 b+c） |
| 末张图回空屏 | 通过 | 删除唯一剩余的 `001-alpha.png` 后显示「当前文件夹中没有受支持的图片」，无残留图片/无 panic |
| 目标位置不支持回收站（UNC 路径） | 通过 | 通过 `\\localhost\C$\...\Temp\rv013-unc-*\unc-photo.png` 打开图片并确认移至回收站：弹出「无法移至回收站」说明并保留文件；按钮为「取消 / 改为永久删除」；点击「改为永久删除」单步直接删除（无二次弹框），文件确实从 UNC 路径移除 |
| 普通失败保留画面与可读错误 | 通过 | 用独占读共享锁持有 `locked.png` 后 `Shift+Delete` 永久确认：删除失败，当前图片仍显示，顶部 Toast 显示 `Delete failed: The process cannot access the file because it is being used by another process. (os error 32)` |
| 右键菜单 Delete… | 通过 | 右键菜单显示「删除…」及 `Del` 快捷键且高度未裁切；点击后弹出与快捷键同源的回收站确认框 |
| 中英切换与窄窗无裁切 | 通过 | 切换 English 后 Settings/确认框/TrashUnsupported 弹窗文案全部即时英文；窗口缩至 882×751 时 Settings 删除控件多行换行完整可见、确认框文字与按钮无裁切；中文全宽界面同样完整 |
| 测试后环境清理 | 通过 | 回收站中测试文件全部还原后随临时目录清理，回收站无测试残留；界面语言恢复 zh-CN，删除配置恢复为 `recycle_bin` + `confirm_delete_to_trash=true` |

## 3. 独立对抗审查（dual-round-review Full）

- **R1 红队**: `BLOCKED` — R1-1（P1）确认框等待期间幻灯片推进 `current_index`，确认时回读导致补位跳图；R1-2（P2）Linux `trash::Error::FileSystem` 失败未映射 `TrashUnsupported`。
- **修复**: 请求入口同步捕获 `DeleteTarget`（path / mode / ordered_files / current_index / source_dir）并随弹窗与确认全程传递；打开弹窗与执行前调用 `stop_slideshow_for_delete()` 停止幻灯片并清空 tick task；`TrashUnsupported` 仅将 mode 切为 `Permanent` 并保留列表上下文；Linux 只读/无权限/跨设备 `FileSystem` 失败归类 `TrashUnsupported`。
- **Scoped Delta R1**: `PASS`（0 阻断）。
- **R2 元架构师终审**: `PASS`（🔴 Blocker 0 · 🟡 Suggestion 0 · ⚪ Dismissed 2 均 Confirmed-fixed）。
- **非阻断残余**: R2 建议补一个极薄 GPUI 测试注入点以自动化覆盖停表接线，并细化 Linux `Unknown`/源端权限错误文案；已登记 `BL-043`。`trash 5.4.2` 上游 unmaintained 的后续替换跟踪登记 `BL-042`。

## 4. 边界与未覆盖项

- 本次按 v0.1.3 删除功能清单执行 L2 聚焦验收；未重跑全量 Tier 3（23 项 GUI/性能/安装器）。
- Linux 仅完成 K1（原生 ext4 编译 + workspace tests + cargo-deny）；WSLg K3 视觉/交互仍按 `BL-024` 暂缓。
- 物理 U 盘、映射网络盘与注册表禁用回收站策略未逐个覆盖，以 UNC 路径代表“无回收站位置”。
- 只读属性文件在 Windows 下 `std::fs::remove_file` 仍被系统允许删除（`IsReadOnly=true` 测试实际删除成功），因此未复现只读拒绝提示；已改用被占用文件验证普通失败保留画面 + 错误 Toast 分支。
- “删除成功后回收站还原”与“取消后不删除”等行为仍不写入无条件自动化测试（避免测试污染真实回收站），由本次 CUA 实机验收覆盖。

## 5. 后续核实补记：EXIF 浮层（2026-12-20，提交后跟进）

- **双页模式 EXIF 复核**: 使用非界面截图的干净 EXIF 样例图在 Dual Page L→R 下实测，浅色/深色主题均正确显示主图 + 副图信息，未与菜单栏/OSD/底栏重叠，配色随主题正常切换。此前 CUA 截图中“EXIF 重叠/主题色异常”系测试图片使用了 RookieView 自己的旧界面截图（`docs/assets/preview-*.png`），实时浮层叠在图片内嵌 UI 上导致，非产品逻辑缺陷。
- **确认缺陷 `BL-044`（已在本版本 `v0.1.3` 修复并验证）**: 空状态曾仍渲染 EXIF 浮层。`rv-ui/src/chrome/exif_overlay.rs` 原仅判断 `exif_visible && has_list`，删除末张图回空屏（或空目录列表）时 `has_list=true` 但无当前文件，左上角显示“未知文件/Unknown”卡片；深/浅主题、中/英文均实机复现，`main` 基线已存在。修复为提取 `exif_overlay_visible()` 并要求 `current_path.is_some()`（`exif_visible && has_list && current_path.is_some()`）；先写失败回归测试 `exif_overlay_hides_for_empty_list_and_shows_for_current_image` 再转绿。`local-check.ps1`、WSL2 K1/deny 复跑全通过；release 二进制 CUA 实测删除唯一图片后空屏仅显示空目录提示与“已永久删除”Toast，不再出现“未知文件”卡片。`release-notes/v0.1.3.json` 与 `CHANGELOG.md` 已补 Fixed 条目。
- **代码级风险 `BL-045`（建议下个版本 `v0.2.0`，可提前）**: `update_notice_exif_clearance` 仅在 `view_w <= 640` 时避让更新提示条（`osd_and_status.rs:72-80`），且 What's New 横幅未纳入 EXIF 避让；中窄宽度下更新提示/升级后横幅可见时理论上可能与 EXIF 卡重叠。属 `v0.1.2` 既有布局逻辑，本次未触发对应运行时状态、未实机复现；仅 UI 布局风险，不涉及数据安全，可随 `v0.2.0` 统一顶部浮层避让模型一并处理。

## 6. 发版前增量 QA 与制品指纹（2026-12-20）

### 6.1 自动化与安装/升级专项

| 检查 | 结果 | 证据摘要 |
| :--- | :---: | :--- |
| `scripts/qa/s3-acceptance.ps1`（`target/release/rookieview.exe`） | PASS 4/4 | 12 张混合格式图 natural sort，`End/Home/Left/Right/PageDown/PageUp` 全部命中预期标题；missing/corrupt 错误保护 2/2 存活并诊断；残进程 0、临时目录已清理 |
| `scripts/qa/v010-smoke.ps1 -Runs 3` | PASS | T-03 median 772.6ms / worst 839.7ms（≤1000/1500）；T-05 Peak WorkingSet 368.87 MiB（≤512）；T-06 steady GPU p95 8.331ms（≤16.7）；zoom/pan/Esc 全 PASS、残进程 0 |
| `scripts/qa/s2-acceptance.ps1 -Runs 3` | PASS 4/4 | `--version` = `RookieView 0.1.3`；T-03 median 765ms / worst 801.1ms（6000×4000 24MP）；缩放注入 12 步/9 个不同值；残进程 0 |
| `scripts/qa/v011-shell-registration.ps1`（v0.1.3 setup） | PASS 19/19 | silent Per-User 安装/卸载退出 0；`Applications\rookieview.exe` + 10 ProgID + 16 OpenWithProgids + Capabilities + 16 文件级联菜单 + Directory 级联菜单注册正确；默认关联未改；卸载清理全部键并保留用户数据 sentinel；便携 CLI 输出 `RookieView 0.1.3` 且零注册表写入 |
| v0.1.2→v0.1.3 升级与便携更新 QA（由 `v012-updater-and-installer.ps1` 在临时副本按版本替换后运行） | PASS 6/6 | v0.1.2 静默安装成功；`/CURRENTUSER /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS /RVPOSTUPDATE=1` 静默升级到 0.1.3 并自动启动、写入 `last_seen_version=0.1.3`，配置 sentinel/未知字段保留，AppMutex 存在；静默卸载移除程序并保留用户数据；便携 zip 含 PE 子系统 2 且无 UPX 的 updater；白名单替换后 exe 哈希更新、`portable.flag/data/user-note` 哈希不变、`.old` 与 staged 清理完成 |
| 本地最终门禁（`7808d7e` 内容） | PASS | `local-check.ps1` 全通过（305 passed / 0 failed / 1 ignored GPU）；双目标 `cargo-deny --locked check` 四项 ok；WSL2 `cargo test --workspace --locked` 退出 0（40 块 ok）+ deny ok；`cargo-audit` 退出 0（2 个既有 unmaintained warning：`paste`、`ttf-parser`）；发布清单生成器单测 17 tests OK |

### 6.2 Windows 制品（本机 Inno Setup 6.7.1 构建，未提交 `dist/`）

| 产物 | 字节数 | SHA-256 |
| :--- | ---: | :--- |
| `dist/RookieView-v0.1.3-win-x64-setup.exe` | 9,904,743 | `96f6bfa823e14a79af4d498eaf726a19c072110154cdb9e0c81ddd193ebbd4d9` |
| `dist/RookieView-v0.1.3-win-x64.zip` | 12,112,651 | `c1e933b96bcae59fc10c2c7e54c64714c5f5672088543702034ae9c93cb95c3d` |
| `dist/SHA256SUMS.txt` | 198 | `c5ca8d87652892928312a47ae8c3906df8080cc3e64e8b01a147aba00c31dbb5` |

- `package-win.ps1 -Version 0.1.3` 退出 0；setup `ProductVersion=0.1.3`；portable ZIP 清单 9 项：`rookieview.exe`(28,264,960)、`rookieview-cli.exe`(402,944)、`rookieview-updater.exe`(587,776)、`portable.flag`(0)、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`、`THIRD_PARTY_LICENSES.txt`、`ATTRIBUTION.md`。

### 6.3 验收范围说明

- 本次为 `v0.1.3` 补丁版本，按本计划 §5 的定向门禁执行：L0/L1、删除流程 L2/L3 场景、WSL2 K1、双轮独立对抗审查均已清零；未逐项重跑 Tier 3 `A–F` 23 项手工清单，相关未改行为以 `v0.1.2` 基线验收与本次自动化/单元契约覆盖。未在本机重跑的项目包括：`F4` 真实 Explorer OLE 拖放、`A2` 标题栏拖拽四按钮、`C` 全屏滑出标题栏、`F1–F3` 完整交互、`G3` 点击打开日志目录、`H1–H3` 真实频道 UI（由单测与既有 v0.1.2 验收覆盖）、Linux WSLg `K3`（`BL-024` 既定豁免）。
- `v0.1.3` 为补丁发布，未重拍 `docs/assets/` 展示截图；双语 README 的版本徽章、阶段、删除功能与路线图文字已同步，展示截图为 v0.1.2 基线。

## 7. GitHub Release 发布记录（2026-12-20）

- **提交 / Tag**：`main` @ `a7e4ed7`，annotated tag `v0.1.3`（已推送 `origin/main`、`origin/tags/v0.1.3`）。
- **Release workflow**：[run 50600599441](https://github.com/CodingRookie98/RookieView/actions/runs/50600599441) 结论 **success**（Linux x64 release tarball、Windows x64 release artifacts、Publish GitHub release and rolling update manifest 三作业均通过）；`main` CI run 50600576638（a7e4ed7）与 50599468555（c61a7aa）均为 **success**。
- **GitHub Release**：<https://github.com/CodingRookie98/RookieView/releases/tag/v0.1.3>（非 draft、非 prerelease，发布时间 2026-12-20T08:28:29Z）。

| 官方发布资产 | 字节数 | SHA-256 |
| :--- | ---: | :--- |
| `RookieView-v0.1.3-win-x64-setup.exe` | 9,899,556 | `2bc39a17091edfd4f25f73ed2a54b39356836911d074d595468bbee5c0271529` |
| `RookieView-v0.1.3-win-x64.zip` | 12,104,519 | `1e5713688cebc7df28ff460f80010eb0b228cf2ba2b82015861650d192fba12d` |
| `RookieView-v0.1.3-linux-x64.tar.gz` | 12,468,990 | `685b0be555253519b292fc05ea1b053a676cdd7304c3df7c11a4fe23a5311873` |
| `SHA256SUMS.txt` | 299 | `438783744ac04b5aca580175b431c1864c8001e6926256632a1766901685d10a` |

- **资产复核**：下载全部 v0.1.3 Release 资产并逐项校验 `SHA256SUMS.txt` → 三条命中；滚动 `update-manifest` 的 `channels.json`（4748 bytes）已更新 `stable` 通道至 `0.1.3`（含 `windows-x64-installer` / `windows-x64-portable` / `linux-x64-tarball`），`channels.json.sig`（89 bytes base64）经内置 Ed25519 公钥 `openssl pkeyutl -verify` 判定 `Signature Verified Successfully`。
- **说明**：§6.2 为本机 Inno Setup 6.7.1 构建的本地指纹，CI 生成的官方发布资产因构建环境不同具备独立指纹（上表为准）。



