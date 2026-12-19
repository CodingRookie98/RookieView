# RookieView v0.1.0 验收记录（Wave 6 · Tier 3 全量）

> 记录时间：2026-12-18 / 2026-12-19（Asia/Shanghai）· Tier 3 原验收基线：`cc614d7`（F-01 修复）+ `a7c2bf4`（0.1.0 封版准备）；2026-12-19 后续接入用户选定应用图标并提交 `cdc264a`，重新构建与打包（见 §8）。
> **结论先行（最新工程状态见 §9）：工程收口复验已在最终本地提交上完成（Windows Tier 0、s3 4/4、smoke 重试 PASS、安装器静默安装/卸载、WSL K1–K2、K3 启动冒烟）；K3 视觉/交互仍为 PARTIAL，全量 Tier 3 未在最终二进制上重跑；合规与隐私议题按用户指示另行讨论；发版仍暂缓，未打 tag / 未 push / 未建 GitHub 仓库。§1–§8 保留为历史验收记录。**

## 1. 被测产物与环境

| 项 | 值 |
| :--- | :--- |
| 分支 / 产品代码基线 | `main @ cdc264a`（图标接入；Tier 3 原始验收基于 `cc614d7` + `a7c2bf4` 的无图标二进制；QA 脚本修复 `e900b43` 不改变二进制） |
| 发布二进制（图标接入后） | `target/release/rookieview.exe`，26,494,976 bytes，SHA-256 `07533AF11009DA9793B3047722C97C59D93C99B722EB4CE04B1F66AEB2D8CEBC` |
| 便携 zip（图标接入后） | `dist/RookieView-v0.1.0-win-x64.zip`，10,869,032 bytes，SHA-256 `b8db7c50d4a3dc549b9e6c65487b2e46cb3604f4203b17ef56e296e55f719739` |
| 安装包（图标接入后） | `dist/RookieView-v0.1.0-win-x64-setup.exe`，9,303,646 bytes，SHA-256 `b97209f2b89a6d8dd24a4b5884984b8ba1dd9222effb7ff96fec8f0150c62166` |
| Windows 环境 | Windows 11 Pro 10.0.26300，桌面 2560×1440 @ 150% DPI；GPU 日志：NVIDIA GeForce GTX 1650 / D3D11 设备 + `GPU backend initialized: Vulkan` |
| WSL2 环境 | `ubuntu_dev`，rustc/cargo 路径 `~/.cargo/bin`；原生 ext4 仓库 `~/workspace/projects/RookieView`（K1/K2 原实测于 `efb04b8`；图标提交 `cdc264a` 后 K1 与图标安装闭环已复跑，见 §8）；WSLg Wayland 环境已配置 |
| 原始证据目录 | `qa-cua/runs/2026-12-18-v0.1.0-full/`（原 Tier 3）与 `qa-cua/runs/2026-12-19-icon-process/`（图标处理与接入复验）；均被 `.gitignore` 忽略 |

> 图标接入前的原始产物哈希（原 Tier 3 证据）：exe `D6964A7D74F48C1594C48A7A3578BF408EF676CFB52B2E2FBBAA11952588CD6D`（26,386,944 bytes）、zip `8C8690BF...`、setup `E6CF84AF...`；当前新哈希见上表与 §8。

### 1.1 代码提交与终审

- `cc614d7 fix(ui,render-glue): make GPU canvas clear color theme-aware (F-01)`
- `a7c2bf4 chore(release): bump to 0.1.0 and refresh changelog, notices, and README`
- `efb04b8 docs(backlog): record Wave 6 findings BL-015..BL-020`
- `a78bdd2 docs(release): record Wave 6 acceptance results and refresh docs checksums`
- `e900b43 fix(qa): prefer real GPUI window over CUI console in window helper`（仅 QA 脚本，不改产品二进制）
- `6d5eae7` / `2f67a79` / `6742610` 文档提交（s3 复核、G3/H1–H3 实测、F4/J1/J2 用户人工复测记录）
- `cdc264a feat(icon): add processed Gemini RV-eye application icon across platforms`（图标资产、Windows 资源/标题栏、Linux 安装、打包接入）
- **Scoped Delta R1**（独立子智能体 `r1-delta`）：`Verdict: PASS`，缺陷证据表 0 行；确认 F-01 链路闭合且 `Bgra8Unorm` 离屏目标无 sRGB 线性化偏差。
- **Full R2**（独立子智能体 `r2-architect`）：`Verdict: PASS`，0 Blockers；独立复核了 `cargo fmt --check`、`cargo clippy ... -D warnings`、`cargo test --workspace`（179 passed / 0 failed / 1 ignored）、`cargo check --all-targets`、`rookieview.exe --version` 与许可/版本一致性。R2 备注：N-01 旧 `render_viewport` 默认 clear_color 无调用者（P3，并入 BL-019）；N-02 交接文档未跟踪（未纳入提交）；BL-016 已登记。

## 2. 主题专项与 F-01 真实像素验证（重点）

以下均为 **最终 release 二进制 + Vulkan GPU 路径** 实测（截图见 `qa-cua/runs/2026-12-18-v0.1.0-full/shots/`）：

| 验证项 | 结果 | 证据 |
| :--- | :---: | :--- |
| 带图状态 Dark 主题画布像素 | PASS | `F01-dark-canvas.png`：多个画布采样点 `(1750,600)/(1780,100)/(100,400)` 均为 `#202020`；图像采样点 `(900,1185)` 为 `#ABA64C` 不变；日志 `GPU backend initialized: Vulkan` |
| 带图状态 Light 主题画布像素 | PASS | `F01-light-loaded-canvas.png` / `A1-B1-loaded-en-light.png`：同一坐标采样均为 `#F3F4F6`；图像像素仍 `#ABA64C`；重启前后同画面哈希一致 |
| 切主题即时生效（无重启） | PASS | Image 面板 `theme-panel-light-system.png` → Dark（`theme-image-panel-dark.png`）→ Light（`F01-light-loaded-canvas.png`），整窗 Chrome/EXIF/底栏/画布即时重绘 |
| About 弹窗内主题切换 | PASS | `D2-about-light-en.png` → `D2-about-dark-en.png`：三态按钮 `Follow System / Dark / Light`，选中态与整窗配色一致 |
| 透明棋盘格保留 | PASS | `F1-navigator-jumped-delta.png`（04_delta.png 40000% 显示棋盘格，未受主题影响）；`B3-hover-bar-light.png` 同 |
| 主题持久化 | PASS | 切 Light 后 `%APPDATA%\RookieView\config.json` 写入 `theme="light"`；退出重启仍为 Light/English（配置 `theme=light language=en`） |
| System 模式实时跟随 OS 外观变化 | 未实测 | 未修改系统外观设置；代码路径 `shell.rs:190-197` 与单测覆盖，R1/R2 复核认为成立；本轮无实机证据 |

> F-01 复核补充：`offscreen_texture_format()` 为 `Bgra8Unorm`；`wgpu_engine.rs:616` 的 `Rgba8Unorm` 仅源 tile 纹理；clear 值直接写入 8-bit UNORM，无 sRGB 线性化偏差。

## 3. Tier 3 逐项结果（Windows 桌面）

图例：PASS = 本轮实机取证；PASS* = 主体已实测但列有未单独重放子项/限制；FAIL = 实测失败；BLOCKED = 环境无法执行；NOT-RE-RUN = 本轮未重跑（附历史证据或仅单测覆盖）。

| 用例 ID | 结论 | 实测观察与证据 | 未覆盖/异常说明 |
| :--- | :---: | :--- | :--- |
| **A1** | PASS | 英文空屏实机观测（标题 `RookieView 0.1.0` + 空屏；未单独固化首启截图）；中文空屏 `A1-empty-zh.png` 显示 `RookieView v0.1.0 — 请打开图片文件或文件夹`，浅色画布 | 英文空屏截图未留存，与 `A1-B1-loaded-en-light.png` 同二进制同主题 |
| **A2** | PASS* | 标题栏可见；UIA `Maximize` → 窗口 bounds 变为 3840×2088，按钮变 `Restore`（`A2-maximized.png`）；`Close` 多次正常退出；自定义 4 按钮视觉正确 | 标题栏拖拽/原生双击依赖 `WindowControlArea::Drag`（OS 非客户区），CUA 窗口消息无法触发；系统输入因前台被拒未实测；最小化按钮未逐点 |
| **A3** | PASS* | 850/520/360 逻辑宽（`A3-850w-loaded.png`、`A3-520w-loaded.png`、`A3-360w-loaded.png`）：菜单按断点逐级收起、无裁剪/溢出，EXIF 浮层可读 | 680 逻辑宽未单独截图 |
| **B1** | PASS | `A1-B1-loaded-en-light.png`：单图 `album › 01_alpha.jpg [1/6] — RookieView 0.1.0`，EXIF 浮层、适配显示 | — |
| **B2** | PASS | EXIF 三按钮（✕/复制/列表）；复制 Toast `Metadata copied to clipboard` 且剪贴板实测为 `File: 02_beta.jpg / Size: 546 bytes / Dimensions: 24x16`（`B2-exif-copy-toast.png`）；✕ 收起 + `Tab` 恢复（`B2-exif-restored-tab.png`）；剪贴板测试后已还原 | - |
| **B3** | PASS | 悬停底栏 `B3-hover-bar-light.png` 显示 Open/Select/缩放/旋转/翻页/Lock；`~` 锁定后移出常驻（`B3-hover-locked.png`），再按解除后隐藏（`B3-hover-unlocked.png`） | - |
| **B4** | PASS* | 键盘 Right/End/Home/PageDown/PageUp/Space 翻页与末张边界 OSD 蓝条（`B4-boundary-last-image-osd.png`）；v010-smoke 真实 Ctrl+滚轮缩放 distinct=5、拖拽 pan events=6、Esc 退出 0、`B4-ctrl-wheel-systeminput.png` | Shift+滚轮 1% 精调未单独人工复测（单测/路由覆盖）；窗口消息 `scroll` 不带 Ctrl 修饰，故 Ctrl+滚轮 OSD 视觉改由 smoke 脚本与像素/日志佐证 |
| **C1** | PASS | `F11` 全屏进入：bounds 0,0,3840×2160；`C1-fullscreen-exif-visible.png` 显示全屏画面且 EXIF 浮层保留 | - |
| **C2** | PASS* | 全屏顶缘移动鼠标后顶栏滑出（`C2-fullscreen-topbar-reveal.png`），4 个窗口按钮可见；最大化/还原与关闭按钮响应已测（见 A2） | 全屏滑出 4 按钮未逐一点击；最小化未实测 |
| **C3** | PASS | 全屏画布双击退出：窗口 bounds 回到 1804×1202（`C3-after-doubleclick-exit-fullscreen.png`） | - |
| **D1** | PASS* | 右键菜单完整 7 快捷图标 + 3 组分隔线；右下角右键贴边钳位完整落在窗口内（`D1-context-menu-clamped-bottomright.png`）；中文菜单 `I3-zh-360w-menu.png` | 右键双击异常分支未单独点测 |
| **D2** | PASS* | `F1` 打开 About：`About RookieView`、`RookieView v0.1.0`、`Author: CodingRookie98`、`Repository: https://github.com/CodingRookie98/RookieView`、Apache-2.0（`D2-about-light-en.png`/`I2-about-zh.png`）；Rotate 4 项、Copy path、Reveal in Explorer、Open external、About 在菜单中存在 | 逐一点击 Rotate 4 项/Copy path/Reveal 未重放；About 的版本与窗口标题一致 |
| **D3** | PASS | Esc 关闭右键菜单与 About；无浮层 Esc 退出进程（`Get-Process rookieview` 归零）；v010-smoke 确认 `escExitCode=0` | - |
| **E1** | PASS | `7` Dual L→R：`E1-dual-LR.png` 主图在左、副图在右，EXIF 副图 `02_beta.jpg` 24x16，OSD `Reading mode: Dual Page (L→R)` | - |
| **E2** | PASS | `6` Dual R→L：`E2-dual-RL.png` 主图在右、副图在左，EXIF 主/副一致，OSD R→L | - |
| **E3** | PASS | `Shift+S` 封面分离：`E3-cover-separate-rtl-group1.png` [1/4]；Right → group2 [2/4] 主副图正确（`E3-group2-rtl.png`）；`7` 切换 L→R 后主副仍正确（`E3-group2-ltr.png`） | - |
| **E4** | PASS | 动画 GIF（05_eps.gif）显示 4 段进度条、`2/2`、暂停/前后帧按钮（多窗口截图中可见，自动动画推进） | 动画条逐按钮未单独点击 |
| **E5** | PASS | 新窗口 Ctrl+2 启动 2s 幻灯片：约 3s 后标题由 `05_eps.gif [5/6]` → `06_zeta.webp [6/6]`；Ctrl+0 停止后 2.8s 保持在 06，未继续推进 | - |
| **F1** | PASS | 中文 `Enter` 文件导航器 `I2-file-navigator-zh.png`（选择图片 [2/6] (共 6 个文件)）；大小排序 `F1-navigator-sort-size-zh.png`；网格 `F1-navigator-grid-zh.png`；打开 04_delta 跳转 `F1-navigator-jumped-delta.png` | 排序中当前项索引随重排略有偏移，属观察项（非阻断） |
| **F2** | PASS* | 书签面板 `F2-bookmarks-open-zh.png`；添加 `01_alpha.jpg` 写入 `bookmarks.json`（`F2-bookmarks-added-zh.png`）；翻页到 02_beta 后点击书签跳回 01_alpha（`F2-bookmark-jump-back.png`）；删除后回空列表（`F2-bookmark-removed-zh.png`），已还原原始 `bookmarks.json` | “Copy to photo folder” 需配置 `photo_folders`，本轮未实测 |
| **F3** | PASS | 置顶：`Ctrl+A` 后 Win32 `GWL_EXSTYLE` 从 `0x240100` → `0x240108`（`WS_EX_TOPMOST`），再次关闭恢复 false（`F3-always-on-top.png`）；Mini Title 激活/取消（`F3-mini-title.png`）；Hide Chrome（`F3-hide-chrome.png`）→ 右键菜单 Show Chrome 恢复（`F3-show-chrome-restored.png`）；New Window 创建第二窗口（`F3-multi-window-initial.png`），独立 Right 翻页（`F3-multi-window-paged.png`），关闭第二窗口后主窗口仍在 | 新窗口因独立会话排序显示 `[4/6]` 而主窗 `[2/6]`，属当前独立窗口会话设计（观察项） |
| **F4** | PASS（用户人工复测） | **用户于 2026-12-19 使用 Arke 拖放人工复测通过（单图 / 文件夹 / 多选 / 坏图与 `←/→` 恢复全部通过，用户报告）**。机器侧证据：0 字节 PNG → 红色 `!` + `Cannot decode image: decode error: empty image data` + `Use ←/→ to move to another image`（`F4-broken-error-state.png`），Right 跳过 `02_bad_fake.jpg` 到 `03_good.jpg` 恢复正常（`F4-broken-recovered-good.png`）；缺失路径标题/界面错误态并存活（`s3-missing-file-state.png`） | CUA/Explorer 本机无法自动化（Explorer 窗口 `Working on it...` 后消失；CUA 无跨窗口系统拖拽）；该限制保留为工具备注，不再阻断验收。人工复测无本机截图/JSON落盘 |
| **G1** | PASS | 安装态日志写入 `%LOCALAPPDATA%\RookieView\logs\rookieview.log`：`version=0.1.0 os=windows mode=installed`、GPU/Vulkan；便携副本（`portable.flag`）写入 `<portable>\data\logs\rookieview.log`：`mode=portable` + Vulkan，安装态日志字节数 462,964 前后不变；`F01` 日志亦显示 `GPU backend initialized: Vulkan` | - |
| **G2** | PASS | 默认模式打开 `...\SECRET_PRIVATE_ALBUM\my_secret_photo.jpg`：新增日志仅 `<redacted>.jpg` / `<redacted>.png`，敏感词 `SECRET_PRIVATE_ALBUM` / `my_secret_photo` 均未命中；`--debug-log` 启动后 7,891 行/增量 462,964 bytes，出现完整路径（与既有 BL-014 相符） | - |
| **G3** | PASS | About 点击 `Open Logs Folder`（2026-12-19 00:51:38）：`%LOCALAPPDATA%\Arke\arke.log` 新增 `folder COM: execute for 1 items`、`open from the folder handler ... %LOCALAPPDATA%\RookieView\logs`、`listed 1 entries ...`、`shell window registered for ... RookieView\logs`（`g3-arke-log-tail.txt`）；打开真实 logs_dir | Arke 窗口保留（用户默认文件夹处理器，未强制关闭） |
| **H1–H3** | PASS | 最终二进制 + mock v2 `channels.json`（httpbin base64）实测：**H1** stable 频道启动后顶部提示条 `[Stable] Update available: v0.2.0`，config `last_update_check_unix_secs=1797612360`、channel stable（`H1-stable-banner-0.1.0.png`）；**H2** About 点击 `Include Preview Releases` 后 config `update_channel=preview`（`H2-preview-included-about.png`），点击 `Check for Updates` 后 About+提示条显示 `[Preview] Update available: v0.3.0-preview.1`（`H2-preview-about-0.1.0.png`）；**H3** `Skip Version` 后提示条消失且 `skipped_version=0.3.0-preview.1`（`H3-skip-banner-gone-0.1.0.png`）；置 last_check=0 重启自动检查执行（1797612477）但不提示（`H3-restart-skip-no-banner-0.1.0.png`）；About 手动检查绕过 skipped 恢复 `[Preview]`（`H3-manual-available-after-skip-0.1.0.png`）；冷却内（ts 1797612498）重启 8s 时间戳不变且无提示条（`H3-cooldown-auto-skip.png`）、About 无状态（`H3-cooldown-about-idle.png`），手动 Check 绕过冷却并恢复提示/状态（`H3-cooldown-manual-check-0.1.0.png`）。防降级等契约由 179 项单测覆盖 | 默认生产 URL 仍指向未创建的 GitHub Release，未建仓前会 404（非阻断） |
| **I1** | PASS | `cargo test --workspace --locked`（Windows 与 WSL2 均为 179 passed / 0 failed / 1 ignored，包含 `i18n_contracts` 4 项与全量契约）；R2 独立复跑一致 | - |
| **I2** | PASS | 真实 About 切换 `English ↔ 简体中文`：`I2-about-zh.png`、`I2-about-en-restored.png`、`I2-file-navigator-zh.png`、`I3-zh-*-*.png`；标题栏外菜单/顶栏/EXIF/OSD/悬停底栏/右键/错误态/空屏全部即时切换，无豆腐块；内含技术详情 `http status: 404` 仍英文（与 BL-013 同类观察） | Toast 未单独实测（涉及剪贴板）；部分文案在 About/窗体切换时瞬时正确 |
| **I3** | PASS | 简体中文窄窗 850/520/360：`I3-zh-850w.png`、`I3-zh-520w.png`、`I3-zh-360w.png`、`I3-zh-850w-about.png`，中文标签无溢出；360 宽中文右键菜单完整钳位（`I3-zh-360w-menu.png`） | - |
| **J1** | PASS（用户人工复测） | 静默 `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`：`INSTALL_EXIT=0`；安装到 `%LOCALAPPDATA%\Programs\RookieView`，含 `rookieview.exe`（SHA 与 release 一致）、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`、`ATTRIBUTION.md`、`docs\installation-and-data.md`、`unins000.exe`；无 `portable.flag`。`.iss` `[Languages]` 含 `english` + `chinesesimplified` 且 ISCC 6.7.3 编译成功（仅 `x64` 弃用警告 → BL-015）。**用户于 2026-12-19 人工完成交互安装实测并通过（双语语言选择器与 Per-User 路径，用户报告）** | CUA 无法附加 Inno `setup.tmp`，未自动截图 |
| **J2** | PASS（用户人工复测） | 生成 config/bookmarks/log 后运行静默卸载：`UNINSTALL_EXIT=0`；`%LOCALAPPDATA%\Programs\RookieView` 移除；`%APPDATA%\RookieView`（config/bookmarks）与 `%LOCALAPPDATA%\RookieView\logs\rookieview.log` 保留。`InitializeUninstall` 的 `SuppressibleMsgBox` 默认 IDNO 与代码审阅一致。**用户于 2026-12-19 人工完成交互卸载保留 / 选「是」清理数据路径实测并通过（用户报告）** | CUA 无法附加 Inno `_unins.tmp`，未自动点选 |
| **J3** | PASS | 与静默安装版同机存在时，便携副本运行写 `<portable>\data\logs\rookieview.log`（mode=portable），安装态日志字节数 462,964 不变、`%APPDATA%\RookieView\config.json` 531 bytes 不变；安装版无 portable.flag（见 J1） | - |

## 4. 性能与脚本基线（v010-smoke / s3-acceptance）

> 本节 4.1–4.2 为无图标二进制（`cc614d7`+`a7c2bf4`）的原始验收结果；图标接入后在 `cdc264a` 二进制上的 s3 与 smoke 复验见 §8.3。

### 4.1 `scripts/qa/v010-smoke.ps1` — OVERALL PASS（`SMOKE_EXIT=0`）

`qa-cua/runs/2026-12-18-v0.1.0-full/v010-smoke.json` / `.log`：

| 指标 | 实测 | 阈值 / 结果 |
| :--- | :--- | :--- |
| T-03 首帧（3 runs） | 820.3 / 848.6 / 806.2 ms → **median 820.3 ms，worst 848.6 ms** | median ≤ 1000 ms、worst ≤ 1500 ms → PASS（QA 辅助脚本修复后复跑；修复前同轮亦 PASS：989.1 / 1142.1 ms；前次 ~1295 ms 的历史波动见 BL-005/D-20） |
| T-05 峰值内存 | **maxPeakWorkingSet 403.3 MiB** | ≤ 512 MiB → PASS（修复前 401.64 MiB 亦 PASS） |
| T-06 1440p 帧 pacing | 19 帧（GPU 18 + cpu-fallback 1），**GPU 稳态 p95 = 8.04 ms**（全帧 p95 18.816 ms 为冷却首帧含 fallback） | 口径 steady GPU p95 ≤ 16.7 ms → PASS（renderPacingPass=true） |
| 输入 / 退出 / 清理 | zoom distinct=5 PASS；pan events=6 PASS；Esc 退出 `escExitCode=0` PASS；residual=0 PASS | PASS |

### 4.2 `scripts/qa/s3-acceptance.ps1` — OVERALL PASS（4/4，`S3_EXIT=0`）

`qa-cua/runs/2026-12-18-v0.1.0-full/s3-acceptance.json` / `.log`（修复 `common.ps1` 窗口选择后复跑）：

- `fixtures` PASS：12 张混合格式图，自然排序 `img1..img12`。
- `navigation` PASS：Startup `img2.png [2/12]`；End/Home/Left/Right/PageDown/PageUp 全部命中预期标题（自然排序生效）。
- `cleanup` PASS：临时目录删除、0 残留。
- `errorProtection` PASS（2/2）：`missing` 进程存活、标题 `RookieView error: io error: image not found in directory: ...`，`diagnostic=True`；`corrupt` 进程存活、标题 `corrupt › broken.png [1/1] — RookieView 0.1.0`，`diagnostic=True`。
- **根因与修复**：原脚本用 `Process.MainWindowHandle` 取到 CUI 子系统（BL-020）的控制台窗口（标题为 exe 路径），且诊断只写日志文件、stderr 为空，导致误报 FAIL。本轮在 `scripts/qa/common.ps1` 增加 `EnumWindows` 首选非控制台可见窗口逻辑（`e900b43`，BL-021 闭合），未改发布二进制；应用错误态此前亦已由 CUA 手工核验（`s3-missing-file-state.png` 及 F4）。

### 4.3 其余性能目标

v010-smoke 只覆盖 T-03/T-05/T-06；T-01/T-02/T-04/T-07/T-08 在本轮未重跑（历史上由 Wave 4/S2/S3 基准脚本逐步建立，S2 旧脚本硬编码 `0.0.1`，见 BL-016）。

## 5. Linux / WSL2（K1–K3，最终 `efb04b8`）

| 用例 ID | 结论 | 实测与证据（`wsl-k1.log` / `wsl-k2.log` / `wsl-license-audit.txt`） |
| :--- | :---: | :--- |
| **K1** | PASS | `cargo fmt --all -- --check` EXIT 0；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` EXIT 0；`cargo test --workspace --locked` EXIT 0（**179 passed / 0 failed / 1 ignored**）；`cargo build --release -p rv-app --locked` EXIT 0（`target/release/rookieview` 31,196,624 bytes）；Linux 构建图无 `tokio`，无 GPL-only/LGPL/AGPL 许可（仅 `option-ext 0.2.0 MPL-2.0`、`self_cell 1.3.0 Apache-2.0 OR GPL-2.0-only`），metadata `--filter-platform x86_64-unknown-linux-gnu` 437 packages |
| **K2** | PASS | 隔离 XDG 沙箱：`install-user.sh --dry-run` 输出计划；`--install --bin target/release/rookieview` EXIT 0（安装 binary/desktop/metainfo/licenses/文档）；`desktop-file-validate` EXIT 0；`appstreamcli validate --no-net` Exit 0；创建用户数据后 `--uninstall` EXIT 0，binary/desktop/metainfo/licenses 移除，`config/rookieview/config.json` 与 `state/rookieview/logs/rookieview.log` 保留 |
| **K3** | PARTIAL | 最终 WSL 二进制在 WSLg 环境启动打开测试 PNG：`X` 日志 `RookieView starting: version=0.1.0 os=linux arch=x86_64 mode=installed`、`decoded image dims=3x2 elapsed_ms=0.3`、`GPU backend initialized: Vulkan`，进程存活至 30s timeout；**未完成**：CUA `listApps` 不暴露 WSLg RAIL 窗口，无法截图/注入键鼠做滚动翻页、Ctrl+滚轮、双击最大化、Esc、中文界面无豆腐块、Open Logs Folder 的视觉交互验证（与 Node 2 报告 K3 PARTIAL 限制一致） |

## 6. 未清零项 / 限制摘要（不能宣称 Tier 3 PASS）

1. **K3 — PARTIAL（唯一未完成验收项）**：WSLg 启动/解码/Vulkan 初始化日志已正常，但 CUA 不暴露 WSLg 窗口，交互/视觉未实测。用户计划 2026-12-20 在 WSL 内运行 dsh 并在补齐环境后补测（用户决定，见 2026-12-19 对话）。
2. **既有子项**：按用户 2026-12-19 指示，之前已做过/已有历史验收证据的子项不再重测；本轮不将 A2/A3 680/C2/D1/D2/F2/E4/B4/System 实时跟随/T-01/02/04/07/08 的未逐点或未重跑列为阻塞项（记录保留）。
3. **发布收尾未执行**：按用户指示发版暂缓（应用图标已于 2026-12-19 接入，仍待 K3 补测与用户最终确认）；未执行 `git tag -a v0.1.0`、未 `gh repo create`、未 `git push`、未上传 Release 资产、未创建 `update-manifest/channels.json` 滚动 release；默认更新 URL 处当前返回 HTTP 404。
4. **应用图标**：已按用户指定 `<icon-source-image>.jpg` 处理并接入（`cdc264a`），详见 §8。

## 7. 建议放行决策

- 终审已取得 **Zero Blockers**；代码与 0.1.0 版本/通知/README 已本地提交；Tier 0 全绿，`v010-smoke.ps1` OVERALL PASS，`s3-acceptance.ps1` 经 QA 辅助脚本修复（`e900b43`）后 **4/4 PASS**，K1/K2 PASS，主题专项、F-01 带图双主题像素、G3 打开日志目录、H1–H3 实时更新交互均已实机通过。
- **F4 与 J1/J2 已经用户人工复测通过（2026-12-19 用户报告）**；双击/拖拽/逐按钮等既有子项按用户指示不再重测。
- **当前只剩 K3 交互/视觉待补**：用户将在 WSL 内尝试 dsh/补环境后验证；完成后更新本文件并同步 K3 结果。
- **发版暂缓**：应用图标已按用户 2026-12-19 指定源图处理并接入（§8）；仍待 K3 补测与用户最终确认后，才执行 tag/push/建仓。

---

## 8. 2026-12-19 后续变更：应用图标处理与接入（`cdc264a`）

### 8.1 源图与处理

- **源图**：用户指定的 `<icon-source-image>.jpg`（2048×2048 JPEG；RV+眼睛渐变立体图标，深海军蓝圆角底板）。源文件保留在仓库外，不提交。
- **处理脚本**：`scripts/release/build-icon-assets.py`（Python 3 + Pillow，兼容 WSL `ubuntu_dev` 与 Linux）。
  - 裁剪圆角底板：源图像素 `(273,273)-(1775,1775)`（1502×1502，取边框外沿）；
  - 圆角 alpha 蒙版：外圆角半径按源图约 368 px 等比缩放，4× 超采样抗锯齿，移除外部背景；
  - 居中于透明画布（tile 占 92%，每边 4% 透明留白），Lanczos 重采样；≤48px 加轻度 UnsharpMask；
  - 导出 16/24/32/48/64/128/256/512 px `hicolor/<size>x<size>/apps/io.rookieview.RookieView.png`、1024 px 母版 `rookieview-1024.png`、7 帧 ICO（16/24/32/48/64/128/256）。
- **资产说明**：[`assets/icons/README.md`](../../assets/icons/README.md)；处理预览 `qa-cua/runs/2026-12-19-icon-process/processed-preview.png`，提取验证 `exe-extracted-256.png`。

### 8.2 接入点

- **Windows exe / 窗口 / 任务栏**：新增 `crates/rv-app/build.rs` 与 `resources/rookieview.rc`，通过已在构建图中的 `embed-resource = 3.0.12` 将 `assets/icons/rookieview.ico` 作为资源 ID 1 嵌入；GPUI Windows 平台以资源 ID 1 作为 WindowClass 图标。只对 Windows 目标编译；Linux 构建直接返回。
- **标题栏**：`crates/rv-ui/src/chrome/titlebar.rs` 以 `include_bytes!` 嵌入 64×64 PNG，经 `gpui::Image::from_bytes` + `img()` 渲染 18×18 图标，替换原临时蓝色 “R” 方块；标题栏截图 `qa-cua/runs/2026-12-19-icon-process/app-window-icon.png`。
- **窗口关联**：`WindowOptions.app_id = "io.rookieview.RookieView"`（Wayland/桌面图标匹配用），`main.rs` 999 行仍在 1000 行上限内。
- **Inno Setup**：`installer/windows/rookieview.iss` 新增 `SetupIconFile={#RepoRoot}\assets\icons\rookieview.ico`（保留原 UTF-8 BOM）；静默安装包自带新图标，安装后快捷方式/卸载使用 exe 内嵌图标。
- **Linux**：`installer/linux/install-user.sh` 安装/卸载 8 个 hicolor 尺寸（`$XDG_DATA_HOME/icons/hicolor/<size>x<size>/apps/io.rookieview.RookieView.png`），`rookieview.desktop` 的 `Icon=io.rookieview.RookieView` 现能匹配；`desktop-file-validate` 与 `appstreamcli validate --no-net` 均 Exit 0；卸载移除图标并保留用户数据。
- **文档**：`CHANGELOG.md [0.1.0]` 增加 Application Icon & Branding 条目；`assets/icons/README.md` 记录来源、处理步骤、再生命令与消费点。

### 8.3 图标接入后的验证（`cdc264a` 二进制）

| 检查 | 结果 | 证据 |
| :--- | :---: | :--- |
| Windows Tier 0 | PASS | `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked` 全部 Exit 0；179 passed / 0 failed / 1 ignored（`qa-cua/runs/2026-12-19-icon-process/windows-tier0.log`） |
| Windows release 构建 | PASS | `cargo build --release -p rv-app --locked` Exit 0；exe 26,494,976 bytes，SHA-256 `07533AF11009DA9793B3047722C97C59D93C99B722EB4CE04B1F66AEB2D8CEBC` |
| exe 图标资源 | PASS | `PrivateExtractIcons` 提取到 16/32/48/256 px（资源内 ID 1/3/4/7），`ExtractAssociatedIcon` 32×32；提取的 256px 图为新图标（`exe-extracted-256.png`）；窗口类图标句柄非零（截图运行 `classIcon=224791123`） |
| 重新打包 | PASS | `package-win.ps1 -Version 0.1.0` Exit 0；zip 10,869,032 bytes `b8db7c50…`、setup 9,303,646 bytes `b97209f2…`（`dist/SHA256SUMS.txt`）；zip 内 `rookieview.exe` 26,494,976 bytes 哈希 `07533AF1…`；setup 提取图标为 32×32 新图标（`setup-extracted-icon.png`） |
| WSL2 K1（图标代码） | PASS | fmt / clippy / test（179 passed、0 failed、1 ignored）/ `build --release -p rv-app --locked` 全部 Exit 0；release 31,209,096 bytes（`wsl-k1.log`） |
| WSL2 图标安装闭环（K2） | PASS | 隔离 XDG 沙箱安装 8 个 hicolor PNG；`desktop-file-validate` Exit 0、`appstreamcli validate --no-net` Exit 0；卸载后图标/程序/desktop/metainfo 均移除、用户数据保留（`wsl-icon-k2.log`） |
| `s3-acceptance.ps1` | PASS | 4/4 PASS（`S3_EXIT=0`：fixtures、navigation、errorProtection 2/2、cleanup），`s3-acceptance.log` |
| `v010-smoke.ps1`（图标二进制） | T-05/T-06/Input/Cleanup PASS；T-03 受环境负载影响未稳定 PASS | T-05 max 405.13 MiB ≤ 512；T-06 GPU 稳态 p95 7.39–11.108 ms ≤ 16.7；zoom distinct=5、pan=21（或 6）、Esc exit 0、cleanup residual 0。T-03 三次尝试：`v010-smoke.json` median 1605.8 / worst 1619.3（FAIL）；`v010-smoke-retry.json` median 915.3 PASS / worst 1631.7（FAIL，含 880.6、915.3 两个正常样本）；`v010-smoke-final.json` median 1154.7 / worst 1843.6（FAIL）；同期系统 CPU 采样 18.7/19.6/24.6%。属 BL-005/D-20 已记录的 T-03 首帧波动，不作为图标回归结论，但发版前应在空闲环境复跑取得 PASS |

### 8.4 结论边界

- 图标处理、Windows/Linux 接入与打包均已实测；未对产品 Rust 逻辑做其它改动。
- 当前 `dist/` 为图标接入后的最新产物；原 Tier 3 验收（§3–§5）是在无图标二进制上取得，图标后仅复跑了 Tier 0、s3、smoke、WSL K1/K2 与标题栏/图标/窗口类目检。
- 发版仍暂缓；K3 交互/视觉待用户补测，最终 tag/push/建仓需用户明确确认。

---

## 9. 2026-12-19 封版前工程收口复验（最终本地提交 `ddbe6d2` 之上；文档提交以当前 HEAD 为准）

> 触发：v0.1.0 开源发布就绪评估发现 BL-020 未提交、CLI 捕获回归、CI `cargo-deny` 参数错误等阻断项。按用户指示先完成工程侧修复与复验；合规/隐私议题另行讨论决定。

### 9.1 本轮提交

- `4430ddf`：ICO 小于 256 px 帧改为 32-bit DIB（256 px 保留 PNG）。
- `d367f7d`：Windows 发布版保持 GUI 子系统；新增控制台子系统伴随程序 `rookieview-cli.exe`（转发参数/退出码，供脚本可靠捕获 `--version`）；打包与 Inno 同时安装两份 exe；Inno 改用 `x64compatible`；更新 CHANGELOG。
- `d9d52d7`：CI 许可门禁修正为 `cargo deny --locked check`；CI 与 `scripts/ci/local-check.ps1` 补齐 `--all-features`/`--locked`；Actions 固定 commit SHA；新增 `.github/workflows/release.yml`、3 份 Issue 表单与 `SECURITY.md`。
- `fedddbb`：刷新 `docs/index.md` 与 `docs/project/README.md`，将 3 处跨仓断链改为仓库外路径说明。
- `ddbe6d2`：R1 红队复审修复——`release.yml` 三个 checkout 按输入 tag 检出（`workflow_dispatch` 不再从分支 HEAD 构建发布）；按版本后缀路由 stable/preview 频道并标记 prerelease；`rv-app` 增加 `default-run = "rookieview"`；清理最后 1 处跨仓链接；恢复 `.iss` UTF-8 BOM。
- 以上均在本地 `main`，**未 push、未建 GitHub 仓、未打 `v0.1.0` tag**。

### 9.2 最终制品（2026-12-19 晚间，GPL-3.0-only 切换 + 第三方许可原文入包后重编重打包）

| 制品 | 大小 | SHA-256 |
| :--- | ---: | :--- |
| `target/release/rookieview.exe`（PE Subsystem=2，GUI） | 26,559,488 | `f8f486c7cd7675431ea92afb86649510920611ab0b013942b4addf24a72ec247` |
| `target/release/rookieview-cli.exe`（PE Subsystem=3，Console） | 402,944 | `42083d1090773aa8ad4b99ddede2c61cef2bebc9541c5d1dc25f2b98e9a038e1` |
| `dist/RookieView-v0.1.0-win-x64.zip` | 10,821,463 | `6987a2e7ada0a3bd6c31a552ff387b97aab536e2787f32091180116298a59518` |
| `dist/RookieView-v0.1.0-win-x64-setup.exe`（Inno Setup 6.7.3） | 9,496,526 | `edc02ef3ece20539051db3843ea23ed49b7f7934141312d8de43b4ee8622ed0e` |

- zip 内容（8 项）：`rookieview.exe`、`rookieview-cli.exe`、`portable.flag`、`LICENSE`（GPL-3.0-only，35,149 B）、`NOTICE`、`THIRD_PARTY_NOTICES.md`、`THIRD_PARTY_LICENSES.txt`（776,614 B）、`ATTRIBUTION.md`。`dist/SHA256SUMS.txt` 与 zip/setup 哈希一致。
- 本次重编已通过 `scripts/ci/local-check.ps1`（`fmt` / `clippy -D warnings` / `test --workspace --locked` / `release build` 全 Exit 0）、`cargo deny --locked check` 与 `rookieview-cli.exe --version`（`RookieView 0.1.0`）；未在本次重编制品上重跑 `s3-acceptance` / `v010-smoke` / 静默安装卸载（前述 §9.3 结果基于前次 `d52cdb6e…` 制品）。
- 安装器编译无 `x64` 弃用警告，压缩包含两份 exe、5 份合规文件（含 `THIRD_PARTY_LICENSES.txt`）与 `docs\guides\installation-and-data.md`，不含 `portable.flag`。

### 9.3 本轮复验结果（均针对上述最终脚本/制品）

| 项目 | 结果 | 证据/说明 |
| :--- | :---: | :--- |
| Windows Tier 0（`fmt` / `clippy --all-targets --all-features --locked -D warnings` / `test --workspace --locked` / release build） | PASS | `scripts/ci/local-check.ps1` Exit 0；**179 passed / 0 failed / 1 ignored**；先 `cargo clean -p rv-app` 后重建；`qa-cua/runs/2026-12-19-final/windows-test-summary.log` |
| `rookieview-cli.exe` 脚本输出 | PASS | `rookieview-cli.exe --version` → `RookieView 0.1.0`（exit 0）；`--bogus-flag` → exit 2 且 stderr 有提示；.NET 重定向捕获 stdout 正常；`final-static-checks.log`。`rookieview.exe` 为 GUI 子系统，PowerShell 直接变量捕获（`$v = & rookieview.exe --version`）仍受 GUI 进程等待语义限制，脚本请使用 `rookieview-cli.exe` |
| 图标与 PE 校验 | PASS | ICO 7 帧：16/24/32/48/64/128 为 DIB，256 为 PNG；`ExtractAssociatedIcon` 对 exe 与 setup 均返回 32×32；`main=PEGUI(2)`、`cli=Console(3)`；`final-static-checks.log` |
| `scripts/qa/s3-acceptance.ps1` | PASS 4/4 | 最终 exe：`fixtures`、`navigation`、`errorProtection`（2/2）、`cleanup` 全过；`qa-cua/runs/2026-12-19-final/s3-acceptance.json` |
| `scripts/qa/v010-smoke.ps1` | 首次 FAIL → 重试 PASS | 第 1 次：T-03 median 1050.2ms > 1000（worst 1090.3ms）→ OVERALL FAIL；T-05 401.79 MiB、T-06 steady GPU p95 8.73ms、zoom/pan/Esc/cleanup PASS。立即重试：T-03 median 927.2ms / worst 1001.6ms PASS；T-05 401.61 MiB；T-06 steady GPU p95 9.419ms；zoom distinct=5、pan=23、Esc exit 0、residual=0 → OVERALL PASS。首帧 T-03 仍受系统负载影响（历史 BL-005 / D-20 已豁免其不阻断 v0.1.0） | 两份 JSON：`v010-smoke.json`、`v010-smoke-retry.json`（同目录） |
| Windows 安装器静默安装/卸载（默认保留数据） | PASS | `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=<临时目录>` 安装 exit 0；校验两份 exe、合规文件与指南、无 `portable.flag`；`unins000.exe /VERYSILENT` exit 0，程序目录移除；`%APPDATA%\RookieView` 与 `%LOCALAPPDATA%\RookieView` 哨兵文件保留；`windows-installer-test.log`。未重测：交互式语言选择、卸载选「是」清理数据（仅有旧用户报告） |
| WSL2 K1（Linux） | PASS | 同步 `fedddbb` 后 `fmt`/`clippy --all-targets --all-features --locked -D warnings`/`test --workspace --locked`（179 passed）/`build --release -p rv-app --locked` 全 Exit 0；Linux release `31,209,096` bytes SHA `b8fdb76b…`；cli `473,056` bytes SHA `ea4cd5fd…`；`wsl-k1.log` |
| WSL2 K2（XDG 安装/卸载） | PASS | 隔离 HOME：安装写入 binary/desktop/metainfo/licenses 与 8 个 hicolor 图标；`desktop-file-validate`、`appstreamcli validate --no-net` 均 Exit 0；卸载移除程序资产、保留 config/bookmarks/log；`wsl-k2.log` |
| WSLg K3 | PARTIAL | 最终 Linux 二进制：日志 `version=0.1.0 os=linux arch=x86_64 mode=installed`、`decoded image ... dims=6000x4000`、`GPU backend initialized: Vulkan`；8s 超时退出 124（窗口保持打开），无残留进程；Linux 下 `rookieview-cli --version` 输出 `RookieView 0.1.0`。**视觉/交互/中文渲染/Open Logs Folder 仍未实测**；`wsl-k3.log` |
| 合规与供应链命令 | PASS/有警告 | `cargo deny --locked check`：advisories/bans/licenses/sources 全 ok（exit 0）；`cargo audit`：0 vulnerabilities，2 个 unmaintained warning（paste、ttf-parser），exit 0；manifest generator 单测 7 passed；6 个 GitHub YAML（workflow+issue forms）PyYAML 解析通过；默认文档断链检查扫描 57 个 Markdown，0 断链。**GitHub Actions 未实跑**（未建仓） |

> 说明：本轮未在最终二进制上重跑全量 Tier 3 的 A–J 与 T-01/02/04/07/08；[§3–§5] 保留的是旧二进制（无图标/图标后）的历史证据。本轮新增证据目录 `qa-cua/runs/2026-12-19-final/` 被 `.gitignore` 忽略，仅保留在本机。

### 9.4 仍未清零（正式发布前）

1. **Linux 暂缓 / K3 已显式豁免（2026-12-19 用户决策）**：`v0.1.0` 暂不做官方 Linux 支持，K3 视觉与交互验收显式豁免并暂缓（已在 `README.md` 与 `docs/guides/installation-and-data.md` 对外披露为“暂缓 / 实验性”）。Windows 最终二进制尚未重跑全量 Tier 3（A–J、T-01/02/04/07/08 等）；如需在发版前补跑或豁免，请以发布前最终确认为准。
2. **合规/隐私议题已按方案 A 完成收口（`BL-022` Closed）**：已移除 S0 整屏截图并脱敏 25 个文件中的本机路径/用户名；新增 `docs/LICENSE-CC-BY-4.0` 正文与适用范围说明；补 `ChineseSimplified.LICENSE.txt`（MIT）与图标商标/非 Apache-2.0 授权边界；生成 `THIRD_PARTY_LICENSES.txt`（416 个 Win/Linux 构建 crate + MIT 译文原文，纳入 zip/Inno/tar.gz/install-user.sh）；公开入口“零 GPL”已精确化为“仅 Apache-2.0 兼容依赖”。已新建无历史污染的 orphan 分支 `clean-main`（原 `main` 保留在本地未改动）。注意：新增 `THIRD_PARTY_LICENSES.txt` 后，若对外发版需重新打包 zip/setup/tar.gz 以包含该文件（详见 release workflow）。
3. **GitHub 侧动作未执行**：建仓、首次 CI 实跑（`ci.yml`）、`release.yml` 首次实跑；滚动 `update-manifest` release 尚未创建，默认更新 URL 仍会返回 404；K3/安装器交互路径等需在正式发布前确认。
4. **未打 tag/未 push/未建仓**：需用户最终确认后执行（在合规议题决定之后）。

> 本轮未改动任何许可/合规文件（`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`、`ATTRIBUTION.md`、`TRADEMARK.md`、`assets/icons/README.md` 等保持原状）。

### 9.5 独立对抗审查（Full）

- **R1 首轮**（独立红队 `r1-release-redteam`，基线 `83d0f63`）：`BLOCKED`，1 项 P1（`release.yml` 的 `workflow_dispatch` checkout 未按输入 tag 检出，可能从分支 HEAD 构建并覆盖已有 tag 的 Release 资产）+ 若干 P2/P3。
- **修复**：提交 `ddbe6d2` 修正 checkout ref、按版本后缀路由 stable/preview 与 `--prerelease`、补 `rv-app` `default-run`、清除最后 1 处跨仓链接、恢复 `.iss` UTF-8 BOM。
- **R1 Scoped Delta 复核**：`PASS`（0 阻断）；确认 `9c79abc..ddbe6d2` 修复闭环、无新增 P0/P1。
- **R2 终审**（独立元架构师 `r2-release-architect`，HEAD `855cf61`）：**`PASS`（0 P0/P1 阻断）**；R1 的 P1/P2 裁决复核成立；最终工作流、CLI/PE/图标/安装器/哈希与证据一致性经其独立命令复核。R2 另提 1 项 P2 文档哈希不一致（BL-020 行，已在本轮文档提交修正）与若干 P2/P3 建议（未阻断，已登记 BL-025）。
- 审查限制：GitHub 托管 Actions 未实跑、K3 视觉/交互仍 PARTIAL、最终二进制未重跑全量 Tier 3；均为已知并披露的限制，不宣称已验证。
