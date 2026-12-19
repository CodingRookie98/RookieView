# RookieView Wave 4 全量 GUI 黑盒验收总结与缺陷台账

> **文档定位**：固化 2026-12-18 Windows 实机 CUA 全量 UI / 布局 / 功能黑盒验收结果与源码级根因分析，作为 Wave 4.5（`V1-13a` / `V1-13b`）定向修复与 Tier 1 局部复测的权威输入。
> **原始证据包**：本地未跟踪临时交接目录 `tmp/rv-wave4-cu-handoff/`（含 `report.md`、`README.md`、65 份截图与 `manifest.sha256`，因二进制体积较大不提交入主仓 Git）。
> **被测二进制**：`target/release/rookieview.exe`（`24,908,800` bytes，SHA-256 `E3F033E2D74F95307940BB784550021D7C93C02F5D235C661B075FC30C57148E`，基线提交 `0fc8ee6` / `17af15c`）。

---

## 1. 总体结论

- **总计 23 项核对**：**17 PASS / 5 FAIL / 1 BLOCKED**（另含 24MP 大图补充加载 PASS，以及 1 项版本号展示偏差）。
- **核心判断**：主看图链路、自定义标题栏与全屏滑出四按钮、右键上下文菜单、EXIF 浮层与复制、130px 悬停底栏与锁栏、幻灯片、文件导航器、书签、置顶/多窗口与坏图恢复均运行稳定；但存在 **2 项 P0 交互阻断（`F3` Hide Chrome 死胡同、`E3` 封面分离错配）**、**1 项 P1 输入/反馈缺陷（`B4` 缩放 OSD 与 `Shift+滚轮`）**、**2 项 P2 视觉缺陷（`A3` 窄窗裁切与最小宽、`E4` 动画进度条缺间隙）**及 **1 项待补验（`F4` Explorer OLE 拖放）**。
- **放行裁决**：**不直接封版 `v0.1.0`**；先通过 Wave 4.5（`V1-13a`/`V1-13b`）根治全部 5 项 FAIL + 版本偏差并执行 **Tier 1 局部复测**，再按 [ADR-0006](./decisions/0006-v0.1.0-logging-update-channels-i18n-installer.md) 落地四大工程能力，最终以 **Tier 3 全量验收**（含补验 `F4`）封版 `v0.1.0`。

---

## 2. 全量 23 项核对结果总表

| 分类 | 用例 ID | 结论 | 关键实测观察 |
| :--- | :--- | :---: | :--- |
| **A. 启动与窗口** | `A1` 空屏启动 | PASS | 空屏文案、蓝色 `R` 徽标、自定义标题栏四按钮、顶栏左右全部入口齐全，左上无 EXIF 浮层 |
| | `A2` 标题栏拖拽/最大化/还原/最小化 | PASS | 拖拽、双击、`□`/`❐`/`—` 全部真实生效 |
| | `A3` 窄窗响应式裁剪 | **FAIL** | 850/680/520px 整项隐藏无折行 PASS；但最小宽度卡在 484px（360px 不可达），≤502px 时空屏提示文字左右裁切 |
| **B. 单图与导航** | `B1` 标准看图态与标题栏 | PASS | 标题精确为 `album › 01.jpg [1/5] — RookieView 0.0.1`，不含分辨率/缩放比 |
| | `B2` EXIF 浮层与复制 | PASS | 顶部 3 枚圆钮齐全；复制触发右上 Toast 且剪贴板可读；`Tab` 与顶栏 `ⓘ EXIF` 开关正常 |
| | `B3` 130px 悬停底栏与锁栏 | PASS | 下缘 130px 出现、移出 ≤500ms 隐藏；`~` 锁定变蓝常驻，再按解锁恢复自动隐藏 |
| | `B4` 缩放/翻页/边界/窄带/平移/双击 | **FAIL** | 翻页、边界蓝色 OSD、左窄带、拖拽平移、双击最大化均 PASS；但 `Ctrl+滚轮` 无右上百分比 OSD，`Shift+滚轮` 无 1% 精调反应 |
| **C. 全屏模式** | `C1` 全屏且 EXIF 保持 | PASS | `F11` 全屏顶栏隐藏，左上 EXIF 保持可见 |
| | `C2` 全屏滑出标题栏四按钮 | PASS | 移至上缘滑出；`—`/`⤢`/`□`/`✕` 全部真实响应，无画布拖拽冒泡 |
| | `C3` 全屏双击画布退出 | PASS | 双击画布中央恢复原窗口尺寸 |
| **D. 菜单与退出** | `D1` 右键菜单钳位/结构/双击 | PASS | 贴边钳位不越界、顶部 7 图标与 3 组分隔线齐全、右键双击无异常 |
| | `D2` 菜单动作 | PASS *(附注)* | Rotate CW/CCW/180/0、Copy path、Reveal、About 均有效；**附注**：About 显示 `v0.1.0`，与标题栏 `0.0.1` 不一致 |
| | `D3` Esc 分层退出 | PASS | 浮层/弹窗开启时 `Esc` 仅关浮层；无浮层时 `Esc` 直接退出（`exitCode=0`） |
| **E. 阅读模式** | `E1` 双页 L→R | PASS | `7` 切换 `[1/3]`，主副并排与虚线分隔 EXIF 一致 |
| | `E2` 双页 R→L 信息对应 | PASS | `6` 左右槽对调，EXIF 主副文件名/大小/格式与画面一致 |
| | `E3` 封面分离 | **FAIL** | `Shift+S` 后首页靠右未居中且计数仍 `[1/3]` 非 `[1/4]`；翻到第 2 组再按 `7` 切 `L→R` 后主副标题与 EXIF 严重错配 |
| | `E4` 动画控制条 | **FAIL** | 播放/暂停/单步/首尾帧同步全部正常；进度条视觉呈连续单条而非 4 段分隔 |
| | `E5` 幻灯片 | PASS | `Ctrl+2` 出现蓝色 `Slideshow: 2s` 徽章并按 2s 推进，`Ctrl+0` 停止并显示 OSD |
| **F. 弹窗与系统** | `F1` 文件导航器 | PASS | `Enter` 弹窗、List/Grid、Name/Date/Size/Type 排序、方向键选图与跳转均 PASS |
| | `F2` 书签与 Copy to | PASS | 书签增/跳/删正常；未配置槽位时提示配置 `photo_folders` |
| | `F3` 置顶/极简/隐藏 Chrome/多窗口 | **FAIL** | Always on Top（真 `WS_EX_TOPMOST`）、Mini Title、多窗口独立翻页均 PASS；**Hide Chrome 后无可见恢复入口**，右键点 `Image…` 面板也不出现 |
| | `F4` OLE 拖放 a–d | **BLOCKED** | 测试环境内 Windows Explorer 打开约 1 秒后自动销毁，无法获取可拖拽图标（**未验证，非产品失败**） |
| | `F4` 坏图错误态与恢复（命令行直开） | PASS | 空文件与伪装 JPEG 均显示居中红色 `!` + 错误原因 + 切图指引，按 `←` 立即恢复 |

- **24MP 大图补充实测**：打开 `docs/project/evidence/s0/sample_24mp.jpg`（`6000×4000`）正常响应，`WorkingSet ≈ 473 MiB`（≤ 512 MiB 目标）。

---

## 3. FAIL 与偏差项源码级根因台账（Wave 4.5 精确输入）

| 缺陷 ID | 严重度 | 精准代码位置 | 根因说明 | 明确修复要求 | 回归验证等级 |
| :--- | :---: | :--- | :--- | :--- | :---: |
| **BUG-W4-01 (`F3`)** | **P0** | `crates/rv-ui/src/chrome/mod.rs` (`render_chrome_layers`), `crates/rv-ui/src/chrome/context_menu.rs` | `render_active_top_panel` 被包在 `if top_visible` 内，开启 `Hide Chrome` 后 `top_visible == false`，导致通过右键菜单点击 `Image…` / `Zoom…` / `Bookmarks…` 等全部无法渲染；且右键菜单无直接恢复 Chrome 的切换项 | ① 将 `render_active_top_panel` 移出 `if top_visible`（或隐藏 Chrome 时从顶部安全偏移渲染）；② 在右键菜单增设 `Show Chrome` / `Hide Chrome` 直接切换行（`Command::ToggleHideChrome`）；③ 保持 `Esc` 分层逻辑 | Tier 1 (`F3`, `D3`) + `rv-ui` 单测 |
| **BUG-W4-02 (`E3`)** | **P0** | `crates/rv-core/src/navigation.rs`, `crates/rv-core/src/session.rs`, `crates/rv-render/src/tile_cache.rs`, `crates/rv-app/src/main.rs`, `crates/rv-ui/src/input.rs`, `crates/rv-ui/src/title.rs` | ① 封面单页未居中（仍按双页半槽绘制）；② 封面分离组数统计未统一使用含 `cover_separate` 的总组数公式（5 张图应为 4 组：`[0], [1,2], [3,4]`）；③ `input.rs` 中快捷键 `6`/`7` 硬编码 `cover_separate: false` 丢失封面状态，且切换 `DualRtl <-> DualLtr` 时未清空/同步重拉主副页元数据导致 `02.png` 套 `01.jpg` EXIF | ① 在 `rv-core` 统一暴露 `spread_group_count` 与 `spread_group_index`（5 张图封面分离 = `[1/4]`）；② 当双页模式下 `secondary == None`（封面单页或末页落单）时，渲染器居中于整视口绘制单页；③ `6`/`7` 快捷键保留当前 `cover_separate`（复用 `dual_mode_preserving_cover`）；④ `set_reading_mode` 切方向时强制同步刷新主/副页 `LoadId` 与元数据，彻底杜绝张冠李戴 | Tier 1 (`E1`–`E3`) + `rv-core` / `rv-render` 单测 |
| **BUG-W4-03 (`B4`)** | **P1** | `crates/rv-core/src/session.rs` (`dispatch_viewport`), `crates/rv-ui/src/shell.rs` (`on_wheel`) | ① `Command::ViewZoomAt` 执行后未设置 `zoomed = true`，不会写入 `OsdHint::ZoomPercent(pct)`；② Windows 平台按住 `Shift + 鼠标滚轮` 时系统会将纵向滚轮转为横向滚动（`delta.x != 0, delta.y == 0`），`on_wheel` 仅取 `delta.y` 导致直接丢弃 | ① `ViewZoomAt` 成功改变缩放时置 `zoomed = true` 发出 `OsdHint::ZoomPercent`；② `on_wheel` 在 `shift && delta_y == 0.0 && delta_x != 0.0` 时回退使用 `delta_x` 映射到 `InputRouter::map_wheel`（附纯函数单测） | Tier 1 (`B4`) + `rv-core` / `rv-ui` 单测 |
| **BUG-W4-04 (`A3`)** | **P2** | `crates/rv-app/src/main.rs` (`window_min_size`), `crates/rv-ui/src/shell.rs` (空屏占位文本) | ① `window_min_size = size(px(320.0), px(240.0))` 在 150% Windows DPI 下被放大至物理 ~484px（若用户目标是物理 360px 窄窗不可达，需明确按逻辑宽 ≤ 240px 或文档约定逻辑像素基准）；② 空屏居中提示文字未设 `max_w_full` + 居中换行导致窄窗左右裁切 | ① 空屏提示容器增加 `max_w_full`、`px_4`、`text_center` 与允许换行（或拆两行：主标题 + 副提示），在 360px 宽下绝不左右裁切；② 核验 GPUI Windows `window_min_size` 逻辑像素语义，调整为 `240×180` 逻辑像素（在 150% DPI 下允许缩至 360px 物理宽） | Tier 1 (`A3`) |
| **BUG-W4-05 (`E4`)** | **P2** | `crates/rv-ui/src/modes/animation_bar.rs` (`progress_row`) | `progress_row` 使用 `flex_row()` 渲染 4 个等宽 `progress_segment` 但未设置 `gap`，4 个色块无缝紧贴导致视觉和像素扫描呈现连续单条 | 为 `progress_row` 增加 `.gap(px(2.0))`（各段宽度扣除间隙或用 `flex_1()` 均分）并移除无间隙假设的视觉歧义，补单测断言段间分隔 | Tier 1 (`E4`) + `rv-ui` 单测 |
| **BUG-W4-06 (`D2` 附注)** | **P2** | `crates/rv-ui/src/dialogs/about.rs` | 第 74 行硬编码 `"RookieView v0.1.0"`，与标题栏读取 `env!("CARGO_PKG_VERSION")`（当前 `0.0.1`）不一致 | `render_about_modal` 接收 `version: &str`（与标题栏同源，来自 `ShellConfig.version` / `CARGO_PKG_VERSION`），严禁任何 UI 文件硬编码版本号 | Tier 1 (`D2`) + `rv-ui` 单测 |

---

## 4. 未验证项追踪（放行前必补）

| 项 | 原因 | 计划补验阶段 |
| :--- | :--- | :--- |
| **`F4` Windows Explorer OLE 拖放（a–d）** | CUA 测试环境内 Explorer 窗口 1 秒自动退出 | Wave 6（`V1-20`）Tier 3 全量验收时在正常 Windows 桌面环境人工或无阻断会话补验单图/文件夹/多选/坏图拖入 |
