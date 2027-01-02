# RookieView 分级验收规范（Verification Policy — 所有智能体强制必读）

> **文档定位**：本规范是 RookieView 决定**「何时跑部分/局部验收」与「何时跑全量 GUI/布局/功能验收」**的唯一真相源（SSOT）。所有协调者（Lead）、编码智能体（Worker）与桌面验收智能体（CUA/QA）在发起或执行任何验证前，**必须先对照本表确定验收等级（Tier 0 – Tier 3）**。
> **核心目的**：杜绝“每次小改动都重跑 23 项全量桌面黑盒截图验收”造成的巨额时间与上下文消耗，同时守住关键发布节点的质量底线。
> **关联文档**：[工程与防踩坑手册](./engineering-playbook.md) · [多智能体蜂群协同手册](./agent-team-playbook.md) · [ADR-0004 防测试击穿](./decisions/0004-architecture-and-testing-guardrails.md) · [Wave 4 全量验收总结](./acceptance-wave4-summary.md)

---

## 1. 四级验收矩阵（Tier 0 – Tier 3）

| 验收等级 | 名称 | 典型耗时 | 适用场景（触发条件） | 必跑检查内容 | 严禁行为 |
| :---: | :--- | :---: | :--- | :--- | :--- |
| **Tier 0** | **提交级无头门禁** | `< 30 s` | **每一次代码修改 / 每一个原子 Task 提交**（必跑基线） | `cargo fmt --all -- --check`<br>`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`<br>`cargo test --workspace`（含全部 L1 单测、L2 集成测试与 FTL AST 契约测试） | 严禁跳过 `fmt`/`clippy`/`test` 直接汇报 DONE |
| **Tier 1** | **局部 / 增量桌面复测** *(Partial GUI)* | `2–5 min` | 1. 定向 Bug 修复（如 Wave 4.5 修复 5 个 FAIL）；<br>2. 单个 UI 控件、菜单项、快捷键、文案或单面板微调；<br>3. 不改变全局布局结构与渲染管线的局部迭代 | **Tier 0 全部** + **按 §2 映射表仅跑受影响的用例切片** + **1 条最小主链路冒烟**（打开 1 张图 → 翻页 → `Esc` 退出 `exitCode=0`） | **❌ 严禁为了局部修复启动 A–F 全 23 项全量截图验收！** |
| **Tier 2** | **跨切面专项验收** *(Focused Suite)* | `5–10 min` | 1. 新增或重构跨切面基础设施（日志/崩溃、双频道更新、i18n 多语言切换、配置迁移、安装器脚本）；<br>2. 影响多窗口/性能/内存 budgets 的底层变更（如 `rv-render` / `rv-image` 预取池改造） | **Tier 0 全部** + **对应专项清单（§3 `G`/`H`/`I`/`J`）** + `scripts/qa/v010-smoke.ps1`（核对 T-03/T-05/T-06 无显著退化） | **❌ 严禁顺带重跑无关 UI 分类（如改日志系统时不重测双页/动画/书签）** |
| **Tier 3** | **全量 GUI + 性能 + 安装器黑盒验收** *(Full Acceptance)* | `20–40 min` | **仅限以下 4 种高风险里程碑事件才允许触发**：<br>1. **正式发版封版前**（`v0.1.0`、`v0.2.0`、`RC`、`v1.0.0`）；<br>2. **底层 UI/渲染框架大升级**（升级 `gpui`、`wgpu` 或切换渲染呈现管线）；<br>3. **主窗口 Chrome 全局布局架构级重构**；<br>4. 距上次全量验收已累计 **≥ 2 个里程碑波次**且包含多处跨模块 UI 改动 | **Tier 0 全部** + **A–F 全 23 项 UI/功能核对** + **G–J 专项核对** + **T-01~T-08 性能基线** + **Windows 安装/卸载/便携版共存实测** + **补验此前所有 `BLOCKED` 项** | **❌ 严禁跳过正式发版前的 Tier 3，也严禁在日常开发中滥用 Tier 3** |

---

## 2. Tier 1 局部复测映射表（改哪里，只验哪里）

编码或协调智能体在完成局部修改后，按 `git diff --name-only` 命中的路径对照下表挑选**最小充分实机用例集**，严禁扩大测试范围：

| 修改范围（路径 / 子系统） | 对应桌面复测切片（仅测所列 ID） | 说明 |
| :--- | :--- | :--- |
| 窗口尺寸 / 标题栏 / 窄窗响应式（`main.rs` 窗口选项、`titlebar.rs`、`menubar.rs`） | `A1`, `A2`, `A3` | 不测双页/动画/弹窗 |
| 单图浏览 / 标题格式 / EXIF 浮层 / 130px 底栏（`title.rs`、`exif_overlay.rs`、`hover_bar.rs`） | `B1`, `B2`, `B3` | 仅复核改动对应子项 |
| 缩放 / 滚轮 / 快捷键 / 边界 OSD / 平移（`input.rs`、`viewport.rs`、`session.rs`、`osd_and_status.rs`） | `B4` | 需同时确认 `Shift+滚轮` 与右上百分比 OSD |
| 全屏与全屏滑出标题栏（`shell.rs` 全屏分支、`titlebar.rs`） | `C1`, `C2`, `C3` | 仅在触碰全屏逻辑或标题栏命中测试时跑 |
| 右键菜单 / 旋转 / `Esc` 分层 / `About`（`context_menu.rs`、`dialogs/about.rs`） | `D1`, `D2`, `D3` | 若仅改 `About` 版本号，只跑 `D2`（About）+ `D3` |
| 双页 LTR/RTL / 封面分离（`navigation.rs`、`reading.rs`、`tile_cache.rs`、`mode_controls.rs`） | `E1`, `E2`, `E3` | 必须覆盖「开启封面分离 → 翻组 → 切换 L→R/R→L」防回归 |
| 动画控制条 / 幻灯片（`animation_bar.rs`、`slideshow_badge.rs`、`rv-image/animation`） | `E4` 或 `E5` | 改动画只跑 `E4`，改幻灯片只跑 `E5` |
| 文件导航器 / 书签 / Copy to / 置顶 / Hide Chrome / 多窗口（`dialogs/*`、`chrome/mod.rs`、`main.rs` Win32 钩子） | `F1` / `F2` / `F3`（按改哪个跑哪个） | 例如修 `Hide Chrome` 恢复仅跑 `F3` + `D3` |
| OLE 拖放 / 坏图解码恢复（`shell.rs` `on_drop`、`rv-image`） | `F4` | 坏图错误态可命令行直开复测；OLE 拖放需真实桌面环境 |
| 归档内置容器（`rv-archive` 与 `DocumentRef` 产物、`crates/rv-archive/src/**`、`crates/rv-core/src/**`、`crates/rv-app/src/main.rs`） | `v060-archives` `S1`–`S2` | 内置路径无需外部解压器；安全/预算/错误回退需与核心契约单测联合核对 |
| 高级排序与归档↔文件夹切换（`SortOrder`、`AppConfig`、`Sort` 面板） | `v060-archives` `S3` | 旧配置默认语义不退化；归档成员用头部元数据，不用宿主 `fs::metadata` |
| RAR/CBR 外部管道与路径/版本引导（`rv-archive` 进程适配器、Settings） | `v060-archives` `S4` | mock 与真实 CLI 分开；未安装真机 `7-Zip 26.x`（或适用 `UnRAR`/Linux `7zz`）时只能记 `MOCK-VERIFIED / real-CLI UNVERIFIED` |
| `BL-035` 压缩包关联增量（`installer/windows/rookieview.iss`、候选 ProgID） | `v060-archives` `S5` | 仅在隔离/备份 `HKCU` 下实测；不抢默认，便携零写键，不注册 `.rar`/`.cbr`/通用 `.gz` |
| 归档与排序的 FTL/窄窗（`locales/{en,zh-CN}`、新弹窗/面板） | `v060-archives` `S6` | 联动 `I1`/`I3`；新密码/状态/排序模块独立，避免碰贴线 `rv-ui` 文件 |
| HDR 跨屏修复 `cbc5272` / Ultra HDR 完整合成 `BL-084` | `v060-archives` `R1`（`cbc5272`） | `cbc5272` 先按 §3 L `HDR Pre-Flight Gate` 真机复测；`BL-084` 延后 `v0.7.0+`，本轮不声称 HDR 合成交付 |

> **示例（Wave 4.5 定向修复 `V1-13a` + `V1-13b`）**：
> 本次仅修复 `A3`, `B4`, `D2 (About)`, `E3`, `E4`, `F3`，因此只执行 **Tier 1 局部复测**：`A3`, `B4`, `D2 (About)`, `E1–E3`, `E4`, `F3` + 1 条 `Esc` 退出冒烟（共 ~8 项，耗时 ~3 分钟），**明确跳过** `A1/A2/B1/B2/B3/C1–C3/D1/E5/F1/F2/F4`！

---

## 3. Tier 2 跨切面专项验收清单（`G` / `H` / `I` / `J`）

随 `ADR-0006` 新增的 4 项工程基础设施对应以下独立专项用例组（既可单独用于 Tier 2 验收，也会纳入发版前 Tier 3 全量清单）：

### G. 日志与崩溃采集专项（Logging & Crash）
- `G1` **标准路径与轮转**：分别以安装模式和便携模式（含 `portable.flag`）启动，确认日志写入预期 `logs_dir`（Win `%LOCALAPPDATA%\RookieView\logs\` / 便携 `<exe_dir>\data\logs\`），包含启动环境摘要（版本、OS、GPU 后端），单测验证 5 MiB × 5 轮转清理。
- `G2` **隐私脱敏核验**：打开含中文/敏感词路径的图片与损坏图片，核对默认日志文件内**不出现完整文件路径与原始文件名**（仅扩展名/尺寸/错误类型）；开启 `--debug-log` 后才出现诊断路径。
- `G3` **Panic 崩溃落盘与一键打开目录**：通过受控测试钩子/单元测试验证 `panic::set_hook` 写出独立 `crash-*.log`（含版本 + 线程名 + panic 位置 + Backtrace）；点击菜单/About「打开日志文件夹」成功定位到真实 `logs_dir`。

### H. 双频道更新机制专项（Stable / Preview Updater）
- `H1` **Stable 频道行为**：通过本地/Mock `channels.json`（同时含更高 Stable 与更高 Preview）验证 Stable 频道只提示稳定版，不提示预览版；展示 `[Stable]` 标识。
- `H2` **Preview 频道与永不降级**：切换至 Preview 频道后收到更高预览版提示并带 `[Preview]` 标识；当前版本为 `0.2.0-preview.1` 而稳定版为 `0.1.0` 时，绝不提示降级。
- `H3` **跳过版本、24h 节流与手动检查**：点击「跳过此版本」后重启不再提示该版本，但更高版本仍正常提示；24h 内重复启动不重复请求网络；手动点击「检查更新」绕过冷却并反馈 `UpToDate` / `Available` / `Unavailable`。

### I. 专业化多语言 i18n 专项（English / 简体中文）
- `I1` **FTL AST 完整性门禁**：`cargo test -p rv-ui --test i18n_contracts` 全绿（0 语法错、`en` 与 `zh-CN` 键集合 100% 对齐、`$var` 变量名一致、无 Unicode Bidi 隔离符 `\u{2068}`/`\u{2069}` 泄漏）。
- `I2` **自动检测与动态切换**：`Auto` 跟随系统 Locale；手动在 `English` ↔ `简体中文` 间切换，标题栏、顶栏菜单、悬停底栏、EXIF 浮层、右键菜单、OSD/Toast、错误态、更新提示条、About/文件导航/书签/照片文件夹弹窗全部即时切换，无漏翻英文与乱码。
- `I3` **中文窄窗布局无溢出**：在 `简体中文` 模式下抽查 `850px / 520px / 360px` 窄窗与右键菜单/弹窗，确认文字不溢出、不截断重叠。

### J. 安装目录、双语安装器与卸载数据保留专项（Installer & Directories）
- `J1` **Per-User 默认安装与目录核验**：编译并运行 `RookieView-v*-win-x64-setup.exe`，核验语言选择器含 `English` 与 `简体中文`，默认免 UAC 装入 `%LOCALAPPDATA%\Programs\RookieView`，安装目录不含 `portable.flag`，合规文档齐全。
- `J2` **卸载数据保留与可选清理**：先生成 `config.json`、`bookmarks.json` 与日志文件；① 交互卸载选择「否（默认）」→ 程序目录移除，用户数据保留；② 再次安装并交互卸载选择「是」→ `%APPDATA%\RookieView` 与 `%LOCALAPPDATA%\RookieView` 完整清理；③ `/VERYSILENT /SUPPRESSMSGBOXES` 静默卸载不卡死且默认保留用户数据。
- `J3` **便携版共存隔离**：与绿色 `.zip`（含 `portable.flag`）同机运行，确认两者配置与日志互不污染。

### K. Linux 跨平台验证专项（WSL2 `ubuntu_dev` · 跨侧协同与自修闭环）
- **何时触发（Windows 侧主智能体须主动提醒用户派发给 WSL2 Linux 智能体）**：
  - 日常 Windows 侧纯 UI/单模块修复（Tier 0 / Tier 1）：**无需**每次拉起 WSL2；
  - 仅在以下 **3 个节点**触发：① **节点 1**：`V1-14` 依赖/契约锁定后（仅跑 `K1` 轻量编译冒烟，~2 min）；② **节点 2**：`V1-19` 跨平台基础设施整合完成后（**核心 Linux 移植、验收与自修窗口**，跑 `K1+K2+K3`）；③ **节点 3**：`V1-20` 正式封版 Tier 3 前（终验 `K1+K2+K3` + Linux 0 GPL 审计）。
- **跨侧自修与回传闭环**（完整剧本、允许自修白名单与双清单回报模板见 `qa-cua/suites/linux-wslg-handoff.md`）：
  1. Linux 智能体在 WSL2 原生 ext4 独立短命分支（如 `fix/linux-v010-port`）验收；若发现 Linux 专属缺陷，**允许在 `#[cfg(not(target_os = "windows"))]`、`installer/linux/**` 与 Linux 测试断言范围内自行修复**，严禁越界修改 Windows 代码、`rv-core` 公共契约或锁定的依赖版本；
  2. 完成后向 Windows 侧回传**「验收报告 + 修复与验收范围声明」**（含分支/SHA、改动文件、Linux 重跑结果及建议 Windows 侧复跑范围），由 Windows 侧 Lead 做 Zero-Trust 复核后合入 `main`。
- **核对项**：
  - `K1` **Linux 工具链与全量无头门禁**：WSL2 原生 ext4 工作区跑通 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace`、`cargo build --release -p rv-app --locked` 全部 Exit 0。
  - `K2` **XDG 路径与用户安装脚本**：验证 `installer/linux/install-user.sh --install` / `--uninstall`（含 `--dry-run` 只读预览）、配置/数据/日志准确落盘于 `$XDG_CONFIG_HOME/rookieview` / `$XDG_DATA_HOME/rookieview` / `$XDG_STATE_HOME/rookieview/logs`（便携模式落 `<exe_dir>/data/` 与 `<exe_dir>/data/logs/`）。**缓存口径（`v0.3.1` 起，BL-072）**：`AppPaths.cache_dir` 是**预留的未来磁盘缓存路径**（安装态 `$XDG_CACHE_HOME/rookieview`，便携态 `<exe_dir>/data`），当前解码/缩略图/GPU tile 缓存均为**进程内存缓存**，运行期不得创建该目录或写入任何应用缓存文件；K2 须校验 `AppPaths.cache_dir` 路径解析结果正确（安装/便携/XDG 三态），并确认启动与基本使用后 `cache_dir` 及 XDG 配置/数据/状态目录下**零非预期写入**（预期写入仅 `config.json`、`bookmarks.json`、`logs/`；GPU 驱动如 Mesa 自行维护的着色器缓存不计入 RookieView 应用缓存）。卸载（BL-074）：若 `$XDG_DATA_HOME/applications` 中已无其他 `*.desktop` 条目，须无残留 `mimeinfo.cache`（含空 `[MIME Cache]` 存根）与空 `applications` 目录；若仍有其他应用 `.desktop`，则共享桌面数据库照常刷新。
  - `K3` **WSLg 基础 GUI 冒烟**：在 WSLg 下启动 `rookieview` 打开测试图，验证窗口正常渲染、翻页/缩放不崩溃、`English ↔ 简体中文` 无缺字豆腐块、`xdg-open` 打开日志目录可用（**不以 WSLg 虚拟 GPU 帧率作 T-06 60fps 否决门禁**）。

### L. HDR 显示与色彩专项前置确认门禁（HDR Pre-Flight Gate — 强制硬停）
- **`v0.6.0` 触发提醒**：Wave 4C Tier 3 前补验 `cbc5272` 仍触发本门禁，主协调者须先向用户确认 `XMI300C`/HDR 开关/SDR 内容亮度 `25%–35%`（约 `180–220 nits`，严禁 100%）/DP 1.4 10 bpc RGB 4:4:4 链路并记录 `HDREnabled` 与 `SDRWhiteLevel`。纯归档/排序离屏单测不触发；`BL-084` 完整合成延至 `v0.7.0+`，不得把 `v0.5.0` 的探测/历史报告当成本期新证据。
- **适用范围**：凡即将执行依赖真实显示器呈现/观感的 HDR 测试（如 `v0.3.0` `S-HDR` Spike、HDR10/scRGB 交换链上屏、高光层次核对、双屏 HDR⇄SDR 拖移）的智能体。**纯离屏/无头数值单测（如 `Rgba16Float`/PQ/BT.2020 转换断言）不受本门禁阻塞。**
- **硬停铁律（HARD STOP）**：开工前**必须先向用户发出下述配置确认清单，明确说明需设置到的目标程度，并等待用户回复确认已设置就绪后，方可启动 HDR 实机测试**；严禁默默沿用未知或不当的系统 HDR 状态直接开测。
- **给用户的标准确认清单（派发/执行前逐条提醒）**：
  1. **目标测试屏**：确认 HDR 测试屏（如本机外接 `XMI300C`）已连接并设为活动测试屏；若含 HDR⇄SDR 双屏拖移，确认 SDR 副屏（如 `AUO20ED`）处于扩展模式；
  2. **Windows HDR 开关**：明确本轮需要 **开启**（`Win + Alt + B` 或「系统 → 显示 → HDR」）还是配合做 **开/关对照**；
  3. **SDR 内容亮度滑块（必查）**：结合显示器峰值亮度（本机 `XMI300C` 为 **`400 nits`**），提醒设为 **`25%–35%`（约 `180–220 nits`，注册表 `2250–2750`）** 以留足高光余量，**严禁在 `100%`（`480 nits`）下做 HDR 层次测试**；若测其他白电平场景，显式给出目标百分比/nits；
  4. **视频链路与色深**：提醒确认当前接口（HDMI 2.0 vs DP 1.4）与 NVIDIA 控制面板输出色深/色度采样（如 `10 bpc RGB 4:4:4` 或受限于 HDMI 2.0 时的实际模式；本机线材升级后见 `BL-046`）；
  5. **干扰项清理（可选）**：提醒临时关闭 Windows 夜间模式、第三方色温/屏幕调节工具；若已用 Windows HDR Calibration 生成校准 ICC，请一并告知；
  6. **记录与等待**：收到用户回复“已设置好”（或显式调整/豁免）后再启动测试，并在验收记录中如实写入实测时的显示器型号、链路/位深、`HDREnabled` 与 `SDRWhiteLevel`（nits）。

---

## 4. 派单与回报硬规则（防过度验收 & 防漏验）

1. **派单必标 Tier**：协调者在向任何编码或 CUA 智能体派单时，必须在任务卡显著写明 `Verification Tier: Tier X` 与精确用例 ID 列表（例如 `Tier 1: A3, B4, D2(About), E1-E3, E4, F3`）。
2. **证据粒度与目录匹配 Tier**（CUA 剧本统一位于仓库根目录 `qa-cua/suites/`，实机截图产物统一输出至 `.gitignore` 忽略的 `qa-cua/runs/<YYYY-MM-DD>-<slug>/`）：
   - `Tier 0`：仅贴命令与 Exit Code（0 截图）。
   - `Tier 1`：套用 `qa-cua/suites/tier1-*.md`，仅针对本次复测的 FAIL/改动项留 6–10 张关键截图。
   - `Tier 2`：套用 `qa-cua/suites/tier2-*.md`（或 Linux `linux-wslg-handoff.md`），按对应专项项留关键截图/日志摘录。
   - `Tier 3`：套用 `qa-cua/suites/tier3-full.md`，生成完整结构化报告并由 Lead 精炼归档至 `docs/project/acceptance-v<ver>.md`（重型原始截图目录留存本地 `qa-cua/runs/` 不入主仓 Git）。
3. **宣称与取证同宽**：未实测或因环境受阻的项一律显式标为 `BLOCKED / 未验证`，严禁推断为 `PASS`；任何 `Tier 3` 正式封版前必须清零或经用户显式豁免所有 `BLOCKED` 项。
4. **大/小版本发布前 README 与展示截图排查**：每次发布新的 MINOR / MAJOR 版本（如 `0.2.0`、`0.10.0`、`1.0.0`），只要界面 UI、图标、主题或主要布局发生可见变化，须在封版前排查并按需重拍 `docs/assets/` 下的展示截图（仅截应用窗口、使用无版权演示图与无个人用户名路径），并同步检查双语 `README.md` 与 `README.zh-CN.md` 的已实现功能/路线图说明。
5. **HDR 实机测试前置确认**：派发任何涉及真实显示器呈现的 HDR 测试任务卡时，必须引用 §3 L `HDR Pre-Flight Gate`，要求智能体先向用户确认具体 HDR 设置并获回复后再开测。

### M. 洁净室 UI 采集触发提醒（`v0.6.0`–`v0.10.0`，按开工节点触发）
- **`v0.6.0`**：**无阻塞 `PENDING` 门禁**。[`ui-spec §9`](./ui-spec.md) 已直接洁净室编写为 `READY-CLEAN-ROOM`；如需原版对齐精修，可随时可选补采，不等待采集才开工。ADR-0014 固化归档/排序规格；本轮不做 `BL-084` 完整合成。
- **`v0.7.0` 开工前**：提醒用户**可选**做 `UI-2` Webtoon/Minimap 复核（当前 `READY`）。可复制提示词（本轮不用执行）：“请在 Windows 实机用 Computer-Use 只做 RookieView v0.7.0 开工前的 UI-2 可选复核：查看基线版本中 Webtoon 纵向阅读与右下悬浮 Minimap 的布局、显隐、滚动衔接、窄窗行为和键鼠入口；仅记录公开行为与差异，不复制品牌/图标/原话，不修改原版安装；回报证据与是否需要精修 §2。”
- **`v0.8.0` 开工前**：**强制提醒**用户 `UI-3`（`PENDING`）批量转换器 GUI 采集并提供可复制提示词；不阻塞 `rv-conv`/`rv-cli` 纯核心开发。提示词：“请在 Windows 实机用 Computer-Use 采集 UI-3 批量转换器界面：入口、任务队列/添加/移除、格式与质量选项、输出目录、覆盖策略、开始/取消/进度/错误反馈、空/运行/完成态、焦点键盘与 850/680/520/360 px 窄窗；用脱敏样本，只抽象功能与状态，不抄原版文案/图标/商标，回报脱敏观察与规格缺口。”
- **`v0.10.0` 开工前**：**强制提醒**用户 `UI-4`（`PENDING`）12 页完整设置中心与全量菜单采集并提供可复制提示词；不阻塞 i18n/fuzz/ARM64。提示词：“请在 Windows 实机用 Computer-Use 采集 UI-4 的 12 页设置中心与全量菜单：逐页记录分组、控件与依赖/禁用态、搜索/导航/恢复默认/确认取消与持久化反馈，覆盖四档窄窗、双语、快捷键冲突和菜单溢出；仅抽象公开行为，不复制品牌、图标或原话，回报脱敏截图索引与缺口。”
- **`v0.6.0` RAR5 与原生关联联动提醒**：Wave 4C 前显式提醒用户可选安装官方 `7-Zip 26.x`（以及可选 WSL2 `7zz`）补齐真机 RAR5；无该环境仅能 `MOCK-VERIFIED / real-CLI UNVERIFIED`。`BL-035` 仅原生内置格式注册，不依赖 RAR CLI；Windows 安装/卸载实测必须先备份 `HKCU` 并确认不抢默认/零 `.rar`、`.cbr`、通用 `.gz`。
- 时间表在本轮记录的中文提示词由 Lead 在对应开工节点再次贴出，不作为本轮跨版本动作；执行纪律与切片见 [v0.6.0 实施计划](./plans/2026-12-30-v0.6.0-plan.md)。

### N. v0.6.0 归档与排序验证门禁

- **Wave 0 清理与无头纪律**：`clean-dev-cache.ps1 -CleanProfileDev -CompressNtfs` 先于开发构建（实测结果由清理任务回报）；本阶段不引入产品实现证据。Windows `cargo` 必须前置 NASM `2.16.03` 并经 MSVC `vcvars64.bat`，Wave 1–3/4B 的 Windows cargo 在单一 D 盘工作区串行复用 `target/`，不可并行运行多个 Rust worktree。
- **Wave 2A 依赖与性能门禁**：Win+Linux `cargo tree`、`cargo deny --locked check`、`cargo audit` 及真实固实 7z 冒烟基准/畸形头是合并 `sevenz-rust2=0.30.0` 等锁定依赖的必要实测；若延迟/内存预算或审计不通过，按 [ADR-0014 D-06](./decisions/0014-v0.6.0-archive-viewing-rv-archive-and-sort.md) 路由可选外部 `7-Zip` 或降级带取消/进度的顺序流。不得将 `cargo check` 通过等同门禁通过。
- **安全与只读边界**：`ArchiveLimits` 初始单成员 ≤64 MiB、单会话累计 ≤512 MiB、≤20,000 条目、嵌套 ≤3；另限制头元数据/文件名、异常压缩比熔断；单飞密码重试退避与取消，日志不得泄密；归档内禁删/改名/原地移动，保留像素级 `Ctrl+C` 与 `Ctrl+Alt+S`；原始字节复制/移动 `BL-085` 延后 `v0.7.0+`。
- **RAR5 双轨口径**：Wave 2C 以 fake/mock CLI 全量验证协议、并发排空 `stderr`、退出码、超时取消、特殊密码、版本拒绝；Wave 4C 前告知可选安装官方 `7-Zip 26.x`（WSL2 可选 `7zz`）。未实跑真机标 `MOCK-VERIFIED / real-CLI UNVERIFIED`，不可算作真实解压 E2E 通过。
- **验证入口**：[v060-archives.md](../../qa-cua/suites/v060-archives.md) 的 S1–S6、`cbc5272` HDR 补测和 `v010-smoke.ps1`；归档/排序切片与 §2 路径映射按最小充分 Tier，不可动辄全量运行。Wave 4C 前执行 §3 L HDR 门禁；`BL-084` 完整合成顺延 `v0.7.0+`。
