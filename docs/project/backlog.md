# RookieView 长期需求与待办台账（Backlog — 唯一权威登记表）

> **定位**：所有跨会话、跨智能体期间冒出的**新想法、延后优化、非当前波次范围的缺陷、社区反馈项与技术债**的唯一登记处。
> **强制纪律**（见根目录 `AGENTS.md`）：遇到不在当前原子任务卡白名单内的好点子或远期改进，**严禁口头忽略或私自插队**——立即按下方格式追加一行并标明来源与建议排期，当前任务继续按计划推进。
> **历史归档**：早期 `v0.0.1` 暂存表 [backlog-v0.0.1.md](./backlog-v0.0.1.md) 保留作只读归档，其未闭合项已迁入本表。

---

## 1. 活跃待办列表（Open）

| ID | 登记日期 | 领域 | 待办内容 | 来源 | 建议目标版本 | 状态 |
| :--- | :---: | :--- | :--- | :--- | :---: | :---: |
| **BL-048** | 2026-12-21 | 解码 / 安全加固 | `avif.rs` 当前仅在解码前预检 `ispe` box 尺寸（`avif_decode` 无尺寸回调）；若畸形样本将 `ispe` 伪造为极小值而 AV1 比特流实际分辨率超大，仅在解码后复检 `check_dimensions`。待 WSL2 节点 2 `cargo-fuzz` 实跑压测并评估上游/解析层补强 | `v0.2.0` E-2A 合并审查 | `v0.2.1+` | Open |
| **BL-049** | 2026-12-21 | 缩略图 / 性能 | `ThumbnailPool` 的 `rv-thumb-*` 工作线程未调用 OS 级线程优先级降级，且 `touch_lru` / `get_if_ready` 在持有 `Mutex` 期间执行 `fs::metadata`（本地盘无碍；网络盘/慢速介质场景可移出锁外并按需降优先级） | `v0.2.0` E-2B 合并审查 | `v0.2.1+` | Open |
| **BL-047** | 2026-12-21 | 解码 / 原生插件 | `LibRaw`（`CDDL-1.0 OR LGPL-2.1`，禁 Demosaic Pack）可选原生动态插件包 + 完整 **`rv-codec-host` 进程外子进程隔离**（Windows Job Object / Linux `rlimit` / 超时 / 共享内存或管道协议 / 插件目录加固）+ 统一双端 `LibRaw` 版本（E-0 实测 vcpkg `0.22.3` vs Ubuntu `0.21.2`）+ `THIRD_PARTY_NATIVE.json` 原生第三方许可与源码镜像校验。E-0 实测 10MP CR2 为 1.0–1.3s（对 `T-03` 有显著风险），故按 `ADR-0010` `D-RAW=A` 从 `v0.2.0` 拆出 | `v0.2.0` `E-0` Spike 实证 | `v0.2.1` | Open |
| **BL-046** | 2026-12-20 | HDR / 测试环境 | 本机外接屏 `XMI300C`（4K@60Hz，EDID 申报 HDR400/PQ/BT.2020）当前走 HDMI 2.0（`18 Gbps`，无法 `4K@60Hz 10-bit RGB 4:4:4`）。① `SDRWhiteLevel` 已于 2026-12-20 由 `6000`（480 nits）调回 **`2250`（`180 nits` / 25%）**；② 待 DP / Type-C 视频线材到位配置后，重新检测链路协议、`bits_per_channel`、色度采样与 `DisplayConfig` 并回填 [performance-targets.md §1.1](./performance-targets.md)（实机 HDR 测试前须过 [verification-policy.md §3 L](./verification-policy.md) 确认门禁） | 用户要求（2026-12-20） | `v0.3.0` 前置 | Open（① 已完成） |
| **BL-042** | 2026-12-20 | 文件操作 / 依赖维护 | `trash 5.4.2` 上游标注 unmaintained（最终计划版本，无后续安全修复）；当前锁定精确版本并隔离在 `rv-app/src/platform/delete.rs`（Windows 经 `ITransferSource::RecycleItem` 只做回收、Linux 走 Freedesktop），通过 `deny.toml` 与零 `tokio` 门禁。后续评估在 `v0.2.0+` 切换至维护中的实现或本地薄封装以消除未维护依赖 | v0.1.3 E-0 依赖评估（A-05） | `v0.2.0+` | Open |
| **BL-043** | 2026-12-20 | 测试 / 跨平台删除文案 | v0.1.3 R2 终审残余建议（非阻断）：① 为 `ViewerShell::handle_delete_effect` 停止幻灯片并清空 tick task 的接线补一个极薄 GPUI 可测注入点或状态断言（当前仅纯状态机/代码走查覆盖）；② Linux 删除错误细分：`trash::Error::Unknown` 中明确属于回收站能力缺失的场景（缺 HOME/XDG、无法读取挂载表）可归入 `TrashUnsupported`，无权限/只读导致的失败可区分源端权限与回收站不可用文案（选择永久删除仍安全失败，无数据丢失路径） | v0.1.3 R2 元架构师终审（2026-12-20） | `v0.2.0+` | Open |
| **BL-001** | 2026-12-17 | 构建 / 分发 | 评估绿色发布包是否需要 `+crt-static` 静态链接 `VCRUNTIME140.dll`（当前 `/MD` 有利于 `v0.2.0` 起接入 C/C++ FFI 解码库；待开源后视用户裸机无运行库需求再定） | 迁自 `backlog-v0.0.1.md` | 开源后按需 | Open |
| **BL-003** | 2026-12-18 | 国际化 (i18n) | 开源发布后通过 GitHub Issues / Discussions 收集用户词条纠错与新语言呼声（不接收外部翻译 PR），由维护者 + AI 团队按需生成第三语言（如繁中 `zh-TW`、日语 `ja`、韩语 `ko`）并沿用 `locales/<bcp47>/main.ftl` + AST 门禁 | 用户要求（2026-12-18，Closed-PR 模式校准） | `v0.2.0+` | Open |
| **BL-004** | 2026-12-18 | Linux 移植 | 评估并完善 Linux（X11/Wayland）下「窗口置顶 `Always on Top`」以及 `.deb`（`cargo-deb`）/ AppImage 官方分发包制作 | ADR-0005 / WSL2 移植规划 | `v0.2.0` / `v0.6.0` | Open |
| **BL-005** | 2026-12-18 | 性能 | 调查 `v010-smoke.ps1` 中 `T-03` 首帧中位 ~1.29s（Wave 4 1.29s / Wave 5C Tier 2 1295.5ms，基线一致）中 `gpui_platform::application().run()` ~1s 启动耗时的根因与优化空间（对比历史空闲基线 879ms） | Wave 4 / Tier 2 实测记录 | `v0.1.x` / `v0.2.0` | Open |
| **BL-006** | 2026-12-18 | 诊断与支持 | 评估在基础日志目录入口之外，是否增加「一键导出脱敏诊断包（`.zip`）」方便社区在 GitHub Issue 附带系统环境与最近日志 | ADR-0006 方案对比 | `v0.2.0+` | Open |
| **BL-009** | 2026-12-18 | 安全 / 质量 | `v0.2.0` 引入 C/C++ FFI 解码器（`libheif`/`LibRaw`/`PSD` 等）时，同步建立畸形图样本回归库与 `cargo-fuzz` 安全门禁，防范原生代码内存破坏/UB（注：纯 Rust 阶段 32 正例+坏例样本及独立 `fuzz/` 脚手架已随 `v0.2.0` `E-2A` 交付，待 WSL2 节点 2 实跑 `cargo-fuzz` 冒烟） | Solo + AI 整体工程评估（2026-12-18） | `v0.2.0` | Open（脚手架已就绪） |
| **BL-013** | 2026-12-18 | 国际化 (i18n) | 中文错误态主文案已本地化，但 `{ $error }` 插入的 `ImageError` 解码器技术详情（如 `decode error: empty image data`）仍为英文，后续可结构化映射多语言 | Wave 5C Tier 2 观察 | `v0.2.0` | Open |
| **BL-019** | 2026-12-18 | 主题 / 渲染缓存 | 主题色存在多个独立消费点（GPUI 元素、GPU 清屏色、渲染缓存键），缺少统一的「主题变化 → 缓存失效」契约测试；需定期审计全仓硬编码色值，防止再出现 `F-01` 类遗漏 | Wave 6 R1 复盘（交接 §5） | `v0.1.x` | Open |
| **BL-024** | 2026-12-19 | 验收 / 平台 | `v0.1.0` 暂缓官方 Linux 支持并豁免 K3（已在 README / 安装指南披露为实验性）；后续若重启 Linux 支持，需补测 K3 交互/视觉（WSLg 下中文渲染、翻页缩放、Open Logs Folder）；另确认 Windows 最终二进制是否补跑全量 Tier 3 | 2026-12-19 用户决策 | `v0.6.0` 或按需重启 | Open |
| **BL-025** | 2026-12-19 | 发布自动化 / Linux 分发 | 核心清单安全项已随 `v0.1.2` `E-1` 交付（区分无资产/下载失败、publish 并发互斥、单版本 Release Notes、强制签名 fail-closed）；余下 Linux tarball 可按需补齐 `install-user.sh`/desktop/metainfo/图标并说明直接运行方式，及 workflow 其他加固项在后续发布迭代复核 | R2 终审建议（2026-12-19） / `ADR-0009` | `v0.2.0` | Open（核心项已随 v0.1.2 交付） |
| **BL-027** | 2026-12-19 | 解码 / 元数据 / 导航器（截图对标） | ① `Group RAW+JPG / PSD+CLIP` 同名分组面板与联动删除/重命名/复制（注：RAW 解码本身按 `E-0` 实证拆至 `BL-047`/`v0.2.1`）；② `Meta information` 完整元数据弹窗（EXIF 浮层第 3 按钮，Artist/Copyright/曝光/测光/焦距/像素格式全表）；③ 文件导航器顶部真实缩略图胶片条（带当前选中框） | BandiView 官方 20 截图核对（图 7/12/19） | `v0.2.0` | Open |
| **BL-028** | 2026-12-19 | 图像效果 / 缩放面板（截图对标） | ① `Image` 控制面板：插值算法切换（Bilinear/Bicubic/Lanczos）、基础滤镜（无/柔化/柔化+锐化）、色彩效果（反相/伽马滑块/亮度滑块/灰度/棕褐）、`Stretch Small Images`、`Fit to Width/Height`；② `Zoom` 高级面板：`-1%/+1%` 步进、`Page/Zoom size`、`Fix zoom level (Ctrl+K)`、`Fix scroll position`；③ `HDR Settings` 面板（显示峰值亮度/SDR 白电平/图像 HDR 信息） | BandiView 官方 20 截图核对（图 13/14/15/16） | `v0.3.0` | Open |
| **BL-029** | 2026-12-19 | 漫画 / 压缩包（截图对标） | ① `Webtoon` 纵向阅读视图补齐右下角悬浮缩略图小地图（Minimap + 当前视口指示框）；② `Sort` 补齐压缩包/文件夹间切换排序（`Name` / `Date modified` / `Descending`）与按资源管理器顺序排序 | BandiView 官方 20 截图核对（图 4/10） | `v0.4.0` | Open |
| **BL-030** | 2026-12-19 | 文件操作 / 幻灯片（截图对标） | ① 右键菜单补全顶部 7 图标快捷栏、剪贴板复制/粘贴图片（`Ctrl+C`/`Ctrl+V`）、重命名（`F2`；注：删除当前图片与删除确认已拆出至 `BL-041` / `v0.1.3`）、在资源管理器中显示、外部编辑器（`Ctrl+E`）；② `Slideshow` 面板补齐 `Ctrl+1~9`（1–9s）/`Ctrl+0` 停止、重复/随机、翻页特效（无/翻转/淡入/滑动） | BandiView 官方 20 截图核对（图 9/17） | `v0.5.0` | Open |
| **BL-031** | 2026-12-19 | 批量转换器（截图对标） | 独立 `Image Conversion` 窗口：文件队列、旋转/缩放（`Fit to Width` 等）、棋盘格背景实时预览框及输出像素/文件名/预估体积信息 | BandiView 官方 20 截图核对（图 5） | `v0.6.0` | Open |
| **BL-032** | 2026-12-19 | 系统集成 / 打印（截图对标） | 独立 `Print` 打印预览弹窗（打印机选择、属性、实时页边距预览、份数、四周边距、缩放、旋转 90°、适应纸张）及设为桌面壁纸 | BandiView 官方 20 截图核对（图 8/9） | `v0.7.0` | Open |
| **BL-033** | 2026-12-19 | 设置中心（截图对标） | 完整 `Configuration` 11–12 页签弹窗（含 `ESC` 行为、单实例开关、删除确认、窗口吸附 Snap window、首尾图/压缩包边界行为、更新设置、快捷键/鼠标自定义等）；注：`v0.1.2` 先交付轻量可扩展 `Settings` 弹窗迁出 `About` 并露出既有 `AppConfig`（`ADR-0009`），完整 11–12 页签与 `UI-4` 仍留本项 | BandiView 官方 20 截图核对（图 20） | `v0.8.0` – `v0.9.0` | Open |
| **BL-035** | 2026-12-19 | 系统集成 / 格式关联 | 分阶段落地 OS 格式关联与「打开方式（`Open with >`）」注册（**不强抢用户默认应用**，安装器 `ChangesAssociations=yes` + 可选 `[Tasks]`、卸载完整清理，便携版零写注册表）：① **`v0.1.1`–`v0.1.2`（首期，纯注册表）**：写入 `Applications\rookieview.exe`（`SupportedTypes`/`FriendlyAppName`/`DefaultIcon`/`shell\open\command`）、`RookieView.Image.<ext>` ProgID、`Capabilities\FileAssociations`、`RegisteredApplications` 与 `OpenWithProgids`（支持 Per-User `HKCU` / Per-Machine `HKLM`），首批**仅注册当前已解码的 10 种格式**（含 `.jpg`/`.jpeg`/`.tif`/`.tiff` 等常见别名），使其出现在 `Open with >` 与 Windows「设置 → 默认应用」；② **`v0.2.0` / `v0.4.0`（增量）**：随 P3 解码器与 P5 压缩包上线增量扩展 HEIC/AVIF/JXL/EXR/RAW/PSD/CBZ/CBR 等关联候选（严禁虚标）；③ **`v0.8.0`（设置页）**：在 `Configuration` → `Association` 页签提供按类型开关与跳转 `ms-settings:defaultapps`（联动 `BL-033`；若 Linux `BL-024` 重启则同步核验 `.desktop` `MimeType=`） | 用户需求与 `Open with >` 截图（2026-12-19） | `v0.2.0`+（余下增量/设置页） | Open（首期 v0.1.1 已交付，见 acceptance-v0.1.1） |
| **BL-036** | 2026-12-19 | 系统集成 / 资源管理器右键 | 分两阶段落地 Windows 资源管理器右键集成（与 `BL-030` 应用内右键菜单区分；安装器可选 `[Tasks]`、卸载干净移除、便携版零污染）：① **Stage 1（`v0.1.2`–`v0.2.0`，纯注册表静态级联菜单）**：通过 `SystemFileAssociations` / 已支持扩展名及 `Directory\shell` + `MUIVerb` + `Icon` + `SubCommands`/`CommandStore`，在 **Win10 主右键菜单与 Win11 `More options >`** 实现带图标的 `RookieView >` 级联子菜单（零 COM 注入、零 Explorer 崩溃风险、无需 MSIX），首期仅挂当前真实可用动作（用 RookieView 打开 / 浏览文件夹等），后续随版本渐进挂入 `v0.5.0` 幻灯片或外部动作、`v0.6.0` 批量转换、`v0.7.0` 设为壁纸/打印；② **Stage 2（`v0.7.0`，P7 深度 Shell）**：`rv_shell.dll`（in-proc COM DLL）实现 **Win11 顶层原生右键菜单 `IExplorerCommand`** 与 **`IThumbnailProvider` 缩略图**（按格式开关、快速路径隔离防崩）、配套 MSIX Sparse Package 身份包与签名评估；`v0.8.0` 在 `Configuration` → `Context Menu` 页签提供逐项开关（联动 `BL-033`） | 用户需求与 `More options >` 截图（2026-12-19） | `v0.7.0`（Stage 2） | Open（Stage 1 v0.1.1 已交付，见 acceptance-v0.1.1） |
---

## 2. 登记规范（供所有智能体遵循）

1. **编号递增**：新条目使用 `BL-NNN` 顺序编号，不复用已关闭编号。
2. **严禁顺手改排期**：新增 Backlog 只记录「建议目标版本」，未经用户确认不得擅自拉入当前正在执行的 Wave。
3. **关闭留痕**：当某项被正式纳入某个计划/ADR 或完成交付时，将其移入下方「已闭合（Closed）」表并附上对应 ADR / 计划 / Commit SHA。

---

## 3. 已闭合（Closed）

| ID | 闭合日期 | 内容摘要 | 闭环依据 |
| :--- | :---: | :--- | :--- |
| **BL-011** | 2026-12-20 | `PrefetchPool` 增加 `FileStamp { len, modified }` 校验，拒绝 `modified: None` 不可信戳，并限制持续变化文件重试上限（`MAX_RETRIES_PER_REQUEST = 1`）；热替换/不可信/上限单测与 WSL2 `K1` 通过（待随 `v0.1.4` 合入 `main` 发布） | `v0.1.4` (`adaa054`/`25c1f4f`)；[验收](./acceptance-v0.1.4.md) |
| **BL-039** | 2026-12-20 | `record_last_seen_version` 改为 fail-closed raw JSON object patch（保留已知/未知字段、不写临时 `--profile`、坏 JSON/非 object/非 `NotFound` 错误严禁改名 `.bak` 或覆写），独立 `io_lock` → `live_config` 统一锁序；3 组故障单测与 Delta R1 `PASS`（待随 `v0.1.4` 合入 `main` 发布） | `v0.1.4` (`adaa054`/`25c1f4f`)；[验收](./acceptance-v0.1.4.md) |
| **BL-040** | 2026-12-20 | 新增共享 `ExitAutoApplyGate`（`attempt_exit_auto_apply` 先确认 `Some(info)` 再 `try_claim()`，空槽/锁中毒不消耗门闩），确保同一退出周期 `AutoApplyOnExit` 最多执行 1 次；单测与 Delta R1 `PASS`（待随 `v0.1.4` 合入 `main` 发布） | `v0.1.4` (`adaa054`/`25c1f4f`)；[验收](./acceptance-v0.1.4.md) |
| **BL-045** | 2026-12-20 | 新增 `top_banner_exif_clearance`（断点 `1184px`），同时避让更新提示与 What's New 横幅（保留旧函数兼容）；900/640/480/360px 实机零重叠通过（双横幅叠加由纯函数单测覆盖、实机标未验证；待随 `v0.1.4` 合入 `main` 发布） | `v0.1.4` (`adaa054`)；[验收](./acceptance-v0.1.4.md) |
| **BL-008** | 2026-12-20 | 文档治理减负：① 入口索引（`docs/index.md`、`docs/project/README.md`、`plans/index.md`、`long-horizon-goal.md`）已分层隔离“当前活跃”与“历史只读快照”，原位保留历史文件以防破坏已 `Accepted` ADR 链接；② **正式停用活跃文档的 `docs/SHA256SUMS.txt` 手工同步税**（Git 原生哈希已覆盖文档完整性，仅保留发版产物 `dist/SHA256SUMS.txt` 与只读 `docs/analysis/SHA256SUMS.txt`），已同步修订 `agent-team-playbook.md`（原 `docs/SHA256SUMS.txt` 暂保留为冻结快照，不删文件） | 2026-12-20 裁决（用户授权）；[agent-team-playbook](./agent-team-playbook.md) |
| **BL-041** | 2026-12-20 | 预览时删除当前图片：`Delete` 默认移至系统回收站并确认（可勾选不再提示），`Shift+Delete` 临时永久删除（强制确认、不绑 `Backspace`）；`Settings → 查看与交互` 与右键菜单接入；双页仅删主图并按当前排序补位、末张回空屏；`TrashUnsupported` 单步「取消 / 改为永久删除」且绝不静默降级；`AppConfig` 向后兼容迁移、版本升至 0.1.3；L0/L1（304 passed/0 failed/1 ignored）、WSL2 K1、L2 Windows CUA 实机验收与 `dual-round-review` Full（R1-1 P1 已修复，R2 PASS 0 blockers）全部通过；已发布 GitHub Release `v0.1.3`（tag `a7e4ed7`，资产/签名清单复核通过） | `v0.1.3` E-0–E-3；[计划](./plans/2026-12-20-v0.1.3-delete-image-plan.md)；[验收](./acceptance-v0.1.3.md) |
| **BL-044** | 2026-12-20 | 空状态 EXIF 浮层残影：`render_exif_overlay` 原仅判断 `exif_visible && has_list`，修复为 `exif_overlay_visible = exif_visible && has_list && current_path.is_some()`，删除末张图回空屏 / 空目录列表不再渲染“未知文件/Unknown”卡片；新增 `exif_overlay_hides_for_empty_list_and_shows_for_current_image` 红→绿回归测试（空列表隐藏、有当前图显示、关闭 EXIF 隐藏）；`local-check.ps1`（fmt / clippy / workspace tests / release build）、WSL2 K1/deny 与 release CUA 删除末张图空屏实机均通过 | `v0.1.3` 封版前修复；[验收](./acceptance-v0.1.3.md) §5 |
| **BL-023** | 2026-12-19 | 更新器接入生产级闭环：Ed25519 Fail-Closed 验签、HTTPS 白名单逐跳校验、流式下载进度/取消、精确大小 + SHA-256、Windows 安装版/便携版更新与自动回滚；连续失败按 `1h → 6h → 24h` 持久化退避，手动检查绕过冷却并在成功时清零 | `v0.1.2` E-0/E-2/E-3/E-5；acceptance-v0.1.2 |
| **BL-037** | 2026-12-19 | 按 v0.1.2 新界面、深色/浅色主题与单色 SVG 图标重拍 README/README.zh-CN 展示截图（深色 EXIF+悬浮栏、双页、中文文件导航器网格、中文设置中心），同步更新双语 README 与 `docs/SHA256SUMS.txt` | `v0.1.2` C-1；acceptance-v0.1.2 |
| **BL-038** | 2026-12-19 | `copy_file_exclusive` 复制成功后保留源文件权限/只读属性位；跨卷 move 回退在移除源文件前按需清除只读属性，并补只读/可写单测 | `v0.1.2` E-4；acceptance-v0.1.2 |
| **BL-002** | 2026-12-18 | 全仓仓库 URL 统一替换为 `https://github.com/CodingRookie98/RookieView`（作者 `CodingRookie98`） | `D-17` / Wave 5D (`V1-19b`) |
| **BL-021** | 2026-12-19 | `scripts/qa/common.ps1` 的窗口选择改为经 `EnumWindows` 首选真实 GPUI 窗口并跳过 `ConsoleWindowClass`，使 `s3-acceptance.ps1` 的 `errorProtection` 在 CUI 子系统下不再误取控制台窗口；复跑 s3 4/4 PASS、v010-smoke 仍 OVERALL PASS | `e900b43`（QA 脚本修复；未改产品二进制，BL-020 仍留待后续） |
| **BL-020** | 2026-12-19 | Windows 发布版改为 GUI 子系统（PE=2），Explorer 启动无控制台窗口；新增控制台子系统伴随 `rookieview-cli.exe`（PE=3，转发参数/退出码）保障脚本捕获 `--version`；`platform/console.rs`/`win32_window.rs` 拆分；ICO <256 px 帧改 32-bit DIB（256 PNG）；最终 exe `d52cdb6e…`、cli `2b691344…`、zip `e132fbc5…`、setup `f5b419dc…`；已提交并完成收口复验 | `4430ddf`（ICO DIB）+ `d367f7d`（GUI/CLI/打包）+ `d9d52d7`（CI）+ `ddbe6d2`（R1 修复）；acceptance §9 |
| **BL-007** | 2026-12-19 | 新增 `.github/workflows/release.yml`（tag/手动触发：Win 构建+Inno 打包、Linux tar.gz、合并 SHA256SUMS、GitHub Release、滚动 `channels.json`）、3 份 Issue 表单 + `config.yml` 与 `SECURITY.md`；GitHub Actions 首次实跑仍需建仓后进行 | `d9d52d7`；release workflow 待建仓后验证 |
| **BL-015** | 2026-12-19 | Inno Setup `ArchitecturesAllowed` / `InstallIn64BitMode` 由 `x64` 改为 `x64compatible`；ISCC 6.7.3 编译成功且无弃用警告 | `d367f7d`；acceptance §9.2/§9.3 |
| **BL-017** | 2026-12-19 | 4 处仓库外 `../bandiview-craft/...` 链接改为仓库外资料说明；默认参数文档断链检查扫描 57 个 Markdown、0 断链 | `fedddbb`；acceptance §9.3 |
| **BL-018** | 2026-12-19 | 本机补装并实跑 `cargo-deny 0.22.3`（`cargo deny --locked check` 四项全 ok）与 `cargo-audit 0.23.0`（0 漏洞，2 个未维护 warning：paste、ttf-parser）；CI 调用参数修正为 `cargo deny --locked check` | `d9d52d7`；acceptance §9.3；首次 GitHub CI 仍待建仓后实跑 |
| **BL-022** | 2026-12-19 | 按方案 A 完成合规与隐私清零：移除 S0 整屏截图、脱敏仓库内本地路径与用户名；补 `docs/LICENSE-CC-BY-4.0` 正文并界定适用范围；补 `installer/windows/languages/ChineseSimplified.LICENSE.txt`（MIT，kirakira）并修正 `THIRD_PARTY_NOTICES.md`；补充 `assets/icons/README.md` 品牌/非 Apache-2.0 授权边界；新增 `scripts/release/generate-third-party-licenses.py` 与 `THIRD_PARTY_LICENSES.txt` 并纳入 Windows/Linux 发布打包；公开文档将“零 GPL”精确化为“仅 Apache-2.0 兼容依赖（无 copyleft-only GPL/LGPL/AGPL）”；基于干净内容创建 orphan 分支 `clean-main`（原 `main` 保留作本地备份） | 2026-12-19 方案 A 合规收口 |
| **BL-010** | 2026-12-19 | `ViewFit`/`ViewActualSize` 后清除残留 `OsdHint::ZoomPercent`；单测与 Win32 实机（缩放 54% OSD → 点击 Fit 后消失）均通过 | `7e63e74`；acceptance-v0.1.1 |
| **BL-012** | 2026-12-19 | 窄窗（≤640px）更新提示条可见时 EXIF 浮层按保守高度下移的纯函数 + 单测（`update_notice_exif_clearance`）；离线无法触发 Available 提示条，真实窄窗重叠留待有真实更新提示时复验 | `612229b`；ui_interaction_v011 |
| **BL-014** | 2026-12-19 | `--debug-log`/`RV_LOG` debug 仅 `rv_*` 目标 Debug，第三方依赖保持 Warn；单测 + rv-app 测试 | `98dfd1a` |
| **BL-016** | 2026-12-19 | `s2-acceptance.ps1` 动态读取 `Cargo.toml` `[workspace.package] version`，README 同步；PS5.1/7 helper 实测 | `98dfd1a` |
| **BL-026** | 2026-12-19 | 顶栏 `GPS` 按钮（OpenStreetMap）、底栏 Scrubber 点击/拖拽、Photo Folder Copy/Move/Open（重名不覆盖、刷新相邻图）、Sort 拍摄/创建日期升降序全部交付；Tier 0 全绿 + Win32 实机验收通过 | `7e63e74` + `612229b`；acceptance-v0.1.1 |
| **BL-034** | 2026-12-19 | chrome/dialogs/modes 符号替换为 25 个 Lucide(ISC) 单色 SVG（`icons.rs` 内嵌、主题调色板着色）、菜单快捷栏/行高/按钮态精修、FTL 前缀清理、许可登记与契约测试；README 预览重拍另记 BL-037 | `f1d809a` + `80a1a3c` + `b869a9f`；acceptance-v0.1.1 |
