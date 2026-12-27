# v0.4.0 验收记录（MINOR：日常文件操作、剪贴板与幻灯片完整版）

> **文档状态**：**已正式发布（`main` @ `4af29c1`，annotated tag `v0.4.0` @ `e098a3e`；GitHub Release、官方资产 SHA-256 与 `update-manifest` Ed25519 验签均已核验，见 §7）** · **建立日期**：2026-12-28 · **正式发布**：2026-12-27T18:01:48Z
> **版本目标**：`v0.4.0`（MINOR 功能版本；封版提交 `4af29c1a4da5daeee2a0747b49a7ee0697c32f2f`，annotated tag 对象 `e098a3ea8d0405e4d50f799b5ca11c65e8927086`；release-prep 起始 HEAD `553e61dfa86c036c4d11cb08d739ffc2cbbd48a7`）。
> **结论摘要**：T-1..T-5 实现提交已落盘；T-6 Windows 全量本地门禁 Exit 0（84 groups / 755 passed / 0 failed / 3 ignored）；T-7 独立只读红队终审 **PASS / Zero P0/P1**；Windows CUA Pass 1（8 PASS / 2 FAIL / 2 BLOCKED）发现 D-01 / D-02 / D-03 / O-2，修复提交 `02d3f5f` 后 3/3 定向复测 PASS（二进制 SHA-256 `ECBD521F6FC0C4C8045C15CB892E7CAC598579DFC31F5080099DE9F8DEB252FE`）；WSL2 `ubuntu_dev` K1/K2/K3 核心复验与 X11 功能冒烟 PASS（Linux 单行 `cfg` 修复 `553e61d`；84 groups / 758 passed / 0 failed / 3 ignored；WSLg 受限项标 BLOCKED）；release-prep 升版至 `0.4.0`、双语发布说明、文档同步与 Windows 打包门禁见 §3；GitHub Release run `52146602561` 全绿并发布 `v0.4.0`，官方资产与 `update-manifest`（`stable = 0.4.0`，Ed25519 验签通过）已核验；初始 CI run `52146598155` 的 Windows/Linux 通过，`License & Advisory Gate` 命中 `RUSTSEC-2026-0724`（`zbus 5.19.0` / `6.6.0`），已在 `main` 升级 `zbus 6.6.0 → 6.9.0`（`0ca5560`），并对剩余 `zbus 5.19.0` 按用户批准的 Option A 做有期限合规豁免（`BL-082`，§7）。

---

## 1. 变更范围与版本对齐

### 1.1 实现提交（T-1..T-5）

| 任务 | 提交 | 交付内容（基于提交摘要与计划记录） | 回归测试 |
| :--- | :--- | :--- | :--- |
| T-1 | `d387abe` | rv-core 契约与持久化：`SlideshowTransition` / `SlideshowAdvance`、`SlideshowState.repeat/shuffle/transition`（确定性 SplitMix64 Fisher–Yates 牌堆 + 可注入种子）、`OpenMemoryImage`、`validate_rename_filename` / `RenameFilenameError`、`DocumentList::rename_at` / `apply_rename_result`、`SetExternalEditorPath` 空路径归一化为 `None`、5 个新 `AppConfig` 字段持久化并保留旧配置默认值与未知字段 | `crates/rv-core/tests/v040_contracts.rs`（WSL2 实测 11 passed）、既有 core 测试 |
| T-2 | `18db195` | rv-image `encode_png_rgba8` / `encode_cf_dib_rgba8` / `encode_rgba8` / `save_rgba8_atomic`（PNG/JPEG/BMP/WebP/TIFF、同目录临时文件后 rename、失败清理）；rv-app 宿主剪贴板（Windows `PNG`+`CF_DIB(8)` 与 RAII HGLOBAL；Linux `wl-copy`/`xclip` stdin 管道）、`rename_file`（Windows `MoveFileExW` 不覆盖 + 仅大小写回退；Linux `renameat2(RENAME_NOREPLACE)` 回退）、`launch_external_editor`（唯一参数、无 shell、reaper）；`HostPlatform` 默认方法 | `crates/rv-image/tests/v040_encode.rs`（5 passed）、`crates/rv-app/tests/platform_shell_ops.rs`（22 passed） |
| T-3 | `0e97bdd` | rv-ui 日常文件操作 UI：7 图标右键快捷栏与 Copy image / Save visible image… / Paste from clipboard / Rename… 行、双 profile 快捷键（`Ctrl+C` / `Ctrl+Shift+C` / `Ctrl+V` / `Ctrl+Alt+S` / `F2` / `Ctrl+E`）、全分辨率与可见视图捕获（`capture.rs` / `shell_capture.rs`）、剪贴板分类优先级（图像字节 > 外部路径 > 存在的单行路径文本）、字符索引重命名编辑器 + 实时校验模态框、Settings → General 外部编辑器、save/external-link 图标与 en/zh-CN FTL 新增 | `crates/rv-ui/tests/v040_t3_contracts.rs`（19 passed） |
| T-4 | `8b7adbe` | rv-ui 幻灯片完整面板（1–9 s 间隔、Stop、Repeat、Shuffle、Transition None/Fade/Slide/Flip）与徽章选项；`slideshow_transition.rs`（260 ms cubic ease-in-out、Fade/Slide/Flip 图层、单次释放控制器）；`shell_render.rs` 经 `request_animation_frame` 驱动动画并在完成/取消/替换/错误时 `window.drop_image`；经 BL-075 OSD 通路反馈 | `crates/rv-ui/tests/v040_t4_contracts.rs`（19 passed） |
| T-5 | `10208ae` | `--slideshow`（持久化间隔）与 `--slideshow=<N>`（纯数字钳制 1..=9，非法值走未知参数 Exit 2）解析与启动规划，root mount 后经 `window.defer` 派发 `SlideshowStart`；安装器为全部 47 个 `SystemFileAssociations` 扩展别名 + `Directory` 增加本地化 `Start slideshow in RookieView` / `用 RookieView 幻灯片播放` 与 `--slideshow "%1"`（`Tasks: contextmenu`、`Flags: uninsdeletekey`）；QA 脚本断言 | `crates/rv-app/tests/v040_cli_slideshow.rs`（11 passed） |

### 1.2 验证 / 修复 / 文档阶段

- **T-6（Windows 全量本地门禁，只读验证）**：`scripts/ci/local-check.ps1`（Windows PowerShell 5.1，NASM 2.16.03 前置 PATH）Exit 0，四步 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo build --release -p rv-app --locked` 全过；**84 groups / 755 passed / 0 failed / 3 ignored**。Release 工件 `target/release/rookieview.exe` 38,922,240 B，SHA-256 `f2201a56f7f2481c90eb8616008c393096076609324d258d71662035f51a3f8f`，`--version` 输出 `RookieView 0.3.2`（release-prep 升版前预期）；FTL `en`/`zh-CN` 各 491 键、missing 0 / extra 0 / duplicates 0；T-6 临时 ISCC 校验构建 `-DAppVersion=0.4.0` Exit 0（13,274,948 B，SHA-256 `6afc918e55f7eadc3612effd806387de864fd79052afd7b003c2e043b37a1211`，非 release 产物），静态确认 47/47 别名与 48 个幻灯片标签/命令（47 别名 + Directory）一致。**未运行**真实安装/卸载/注册表 harness（宿主已有 HKCU 安装）。
- **T-7（独立只读红队终审）**：**PASS / Zero P0/P1**，审阅 `git diff main..HEAD`（65 files，+8965/-230）9 个领域全部通过（Win32 剪贴板 HGLOBAL 所有权/CF_DIB 布局、重命名不覆盖与伴生文件、外部编辑器无 shell 注入、GPUI `window.drop_image` 生命周期、BL-075 OSD 计时、rv-core 纯 std、代码卫生、依赖许可/无新 crate、安装器/QA/FTL）；独立重跑 fmt / workspace clippy `-D warnings` / `cargo test --workspace --locked` 均 Exit 0. 非阻断低优观察登记为 `BL-078`（捕获在 UI 线程与 50MP 内存峰值）与 `BL-079`（仅大小写重命名暂存名可预测、保留名校验边角 `CONIN$`/`CONOUT$`/`COM¹²³`、改扩展名无提示）。
- **T-8（文档同步）**：计划 `docs/project/plans/2026-12-27-v0.4.0-plan.md`、`docs/project/ui-spec.md` §7 洁净室增补规格、`docs/project/backlog.md`（登记 `BL-078`/`BL-079`）与 `docs/project/plans/index.md` 同步；对修改文档运行 `check-doc-links.py` Exit 0 / 0 broken（既有 `docs/analysis/` 4 处历史断链不在本次范围）。
- **Windows CUA 修复提交 `02d3f5f`**：D-01 `Ctrl+C` 透明/半透明图像丢失 alpha（带 alpha 图改走直通 alpha CPU 捕获管线、opaque 图保留 GPU 快路径）；D-02 打开顶栏面板时隐藏幻灯片持久徽章、OSD 在徽章可见时下移至徽章底 + 8px 间隙；O-2 内存图窗口标题显示本地化 `Clipboard image` / `剪贴板图像`。回归：`v040_t3_contracts` 19 tests、`v040_t4_contracts` 19 tests。D-03（窄窗顶/底栏裁切，既有 menubar/hoverbar 行为）登记 **`BL-080`**，不在本轮修复范围。
- **Linux 编译修复提交 `553e61d`**：`crates/rv-app/tests/platform_shell_ops.rs` 的 Windows-only `rgba_sample` 辅助函数补 `#[cfg(target_os = "windows")]`（WSL2 首次 Linux 编译的 `dead_code` 告警）；同步 WSL2 复验记录到计划与 backlog（`BL-081`）。

### 1.3 版本与发布元信息（release-prep）

- `Cargo.toml` `[workspace.package] version = "0.4.0"`；`Cargo.lock` 仅 6 个 workspace crate（`rv-app` / `rv-codec-host` / `rv-core` / `rv-image` / `rv-render` / `rv-ui`）版本行 `0.3.2` → `0.4.0`，零第三方依赖新增/移除/升级。
- `installer/windows/rookieview.iss` `#define AppVersion "0.4.0"`。
- 新增双语发布说明 [release-notes/v0.4.0.json](../../release-notes/v0.4.0.json)（`version=0.4.0`，`published_at=2026-12-28T00:00:00Z`；`en`/`zh-CN` 各 7 added / 2 changed / 4 fixed）；`crates/rv-app/src/host_adapters.rs` 内嵌路径切换为 `release-notes/v0.4.0.json` 且单测断言版本 `0.4.0`；`scripts/release/test_generate_latest_json.py` 仓库版本一致性断言由 `0.3.2` 更新至 `0.4.0`。
- `CHANGELOG.md` 新增 `## [0.4.0] - 2026-12-28`；`README.md` / `README.zh-CN.md` 更新版本徽章、阶段、v0.4.0 能力摘要、精简 Roadmap 表与安装/便携/Linux 说明；`docs/project/backlog.md` 将 `BL-030` 移至 Closed 并更新 `BL-036` 状态；`docs/project/roadmap.md` `v0.4.0` 行状态改为 `待发版（release-prep 已就绪 @ feat/v0.4.0）`；`AGENTS.md`、`docs/index.md`、`docs/project/README.md`、`docs/project/plans/index.md`、`docs/project/ui-spec.md` 与计划 Active Checkpoint 同步至 `acceptance-v0.4.0.md` / release-prep 完成状态。全部文档当时标注**未合并、未 push、未 tag、未发布**（release-prep 收口时状态；正式发布后的最终状态见 §7 与本次 docs(release) 提交）。

---

## 2. 验证证据

### 2.1 T-6 / T-7 基线

| 证据项 | 结果 |
| :--- | :--- |
| T-6 `local-check.ps1`（Windows，NASM 2.16.03） | **PASS / Exit 0**：fmt、clippy `--workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、release build 四步全过；84 groups / 755 passed / 0 failed / 3 ignored |
| T-6 发布说明/安装器静态校验 | FTL 491/491 对等；T-6 临时 ISCC 构建 Exit 0；47/47 别名与 48 个幻灯片标签/命令一致；QA 脚本 AST 0 错、ASCII-only |
| T-7 独立红队终审 | **PASS / Zero P0/P1**；独立重跑 fmt / clippy / workspace test Exit 0；低优观察 → `BL-078` / `BL-079` |

### 2.2 Windows Tier 2 CUA：Pass 1 与定向复测

- **Pass 1**（2026-12-27，`feat/v0.4.0` @ `ea56556`，被测二进制 38,922,240 B / SHA-256 `F2201A56F7F2481C90EB8616008C393096076609324D258D71662035F51A3F8F`）：报告 `qa-cua/runs/2026-12-27-v040-cua/report.md`（本地产物，不入 Git）。**PASS 8 / FAIL 2 / BLOCKED 2**：`V040-CUA-01/03/04/05/06/07/08/10` PASS；`02`、`09` FAIL（D-01 alpha 丢失；D-03 窄窗顶/底栏裁切）；`11` 的注册表/安装器部分与 `12` BLOCKED（延后至 release-prep，保护宿主 HKCU 安装）；`13` 性能基线不在本轮范围。发现缺陷 D-01、D-02（徽章与 OSD/面板叠层）、D-03（→ `BL-080`）、O-2（内存图标题无标签）。
- **定向复测**（2026-12-28，`feat/v0.4.0` @ `02d3f5f`，二进制 38,922,240 B / SHA-256 `ECBD521F6FC0C4C8045C15CB892E7CAC598579DFC31F5080099DE9F8DEB252FE`）：报告 `qa-cua/runs/2026-12-28-v040-cua-retest/report.md`，**3/3 PASS（0 FAIL / 0 BLOCKED）**：
  - **D-01 / V040-CUA-02 PASS**：Windows 剪贴板含 `PNG` + `DeviceIndependentBitmap`（+ `Bitmap`、`Format17`）；剪贴板 PNG 解码为 400×300 `Format32bppArgb`，alpha 直方图与源一致（`0:59606 / 140:56394 / 255:4000`），与源逐像素 **0/120,000 差异**；半透明中心 `ARGB(140,0,209,220)` 直通色未变暗；DIB 原始 BGRA 同样带 0/255/140 alpha。
  - **D-02 / V040-CUA-07 PASS（EN + zh-CN）**：面板关闭时徽章 `y=88..131`、OSD `y=145..187` → **13 px 净距、零重叠**；播放中打开面板后面板标题与关闭按钮完整可见、徽章隐藏（像素带扫描无徽章蓝像素），播放继续。
  - **O-2 / V040-CUA-03 PASS（EN + zh-CN）**：Win32 标题与自绘标题栏一致，EN `Clipboard image — RookieView 0.3.2`、zh-CN `剪贴板图像 — RookieView 0.3.2`。
  - 复测仅覆盖 3 个定向项，不是全量 Tier 套件重跑；配置已按字节还原、测试进程归零、仓库跟踪文件未被修改。

### 2.3 WSL2 `ubuntu_dev` Linux 复验（2026-12-28，基线 `02d3f5f` + 单行修复）

- 报告：`qa-cua/runs/2026-12-28-linux-v040/report.md`（本地产物，不入 Git）。环境：WSL 2 + WSLg 1.0.79、rustc/cargo 1.100.1、Wayland 会话 `wayland-0` / `DISPLAY=:0`、Vulkan llvmpipe。自修分支 `fix/linux-v040` @ `d1b4dcd507523dcfdca536cf92f515fbe10e861e`（1 文件 +1 行），随后集成至 `feat/v0.4.0` @ `553e61dfa86c036c4d11cb08d739ffc2cbbd48a7`。
- **K1 PASS**：`cargo fmt --all -- --check` Exit 0；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` Exit 0（修复后）；`cargo test --workspace --locked` **84 groups / 758 passed / 0 failed / 3 ignored**（v040 各组：core 11、image 5、app `platform_shell_ops` 22、`v040_cli_slideshow` 11、ui `v040_t3_contracts` 19、`v040_t4_contracts` 19）；`cargo build --release -p rv-app --locked` Exit 0（5m45s）；`./target/release/rookieview --version` → `RookieView 0.3.2`（release-prep 前预期）；Linux 二进制 55,905,152 B，SHA-256 `853d9f02be9c6c204624d3b9300048ec9ac462d1b05f2609b15632075eb19680`。
- **K2 PASS**：`installer/linux/install-user.sh --dry-run` / `--install` / `--uninstall` 全 Exit 0；安装二进制哈希与源一致，desktop entry/metainfo/8 个图标/6 个许可文档齐全；无其他 `.desktop` 时卸载后 `mimeinfo.cache` 与空目录被清理（BL-074），共享桌面数据库场景保留其他条目并移除 rookieview 条目；`$XDG_CACHE_HOME/rookieview` 运行/安装期均未创建（BL-072）；用户数据保留。
- **K3 PASS（核心）**：默认 Wayland 存活 22s+、`xdg_toplevel`/`wl_buffer` 正常；默认日志 6,335 B、秘密目录全路径 0 命中、`<redacted>.png` 2 命中、0 panic/crash 文件；`--debug-log` 按设计输出全路径；便携模式存活 20s+（均以 SIGTERM 结束，非崩溃）。**WSLg 受限标 BLOCKED**：滚轮翻页、`Ctrl+滚轮` 缩放、双击最大化、UI 语言切换、Open Logs Folder 等指针/桌面集成项。
- **v0.4.0 Linux 新功能冒烟**：`L-CLIP-01` PASS（xclip 核心路径：`Ctrl+C` 写出带 alpha PNG）；`L-RENAME-01` PASS（部分：合法 GUI 重命名 + Linux API 测试）；`L-EDITOR-01` PASS（部分：唯一 argv 启动 + 配置读取，含空格/中文路径）；`L-SLIDESHOW-01` PASS（部分：启停/间隔/重复）；`L-CLI-01` PASS；**`L-SAVE-01` BLOCKED**（系统无 `xdg-desktop-portal`，Portal 保存对话框不可用）；**`L-MENU-01` BLOCKED**（WSLg 无鼠标注入）；X11 强制会话验证 `Ctrl+C` 保透明 PNG、`Ctrl+V` 内存图/路径、`F2` 改名、`Ctrl+E` 中文空格路径唯一 argv、`Ctrl+2`/`Ctrl+0` 幻灯片与中文无豆腐块均 PASS。X11 偶发屏外落位登记 **`BL-081`**（`v0.10.0` Linux 正式化阶段复查）。

---

## 3. Release-prep 最终验证与打包（2026-12-28，`feat/v0.4.0`）

| 证据项 | 命令 / 检查 | 实测结果 |
| :--- | :--- | :--- |
| 全量本地门禁（最终树） | 前置 NASM 2.16.03 后 `powershell -NoProfile -Command "$env:PATH = \"$env:LOCALAPPDATA\vcpkg\downloads\tools\nasm\nasm-2.16.03;\" + $env:PATH; & .\scripts\ci\local-check.ps1"` | **PASS / Exit 0**：`==> nasm -v: NASM version 2.16.03 compiled on Apr 17 2024`；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo build --release -p rv-app --locked` 四步全过；`All local CI checks passed.`；**84 个 `test result:` 块 / 762 passed / 0 failed / 3 ignored / 0 non-ok**；日志 `%TEMP%\rv-v040-release-prep-local-check.log` |
| 版本输出 | `target\release\rookieview.exe --version`（`Start-Process -RedirectStandardOutput` 捕获）与 `rookieview-cli.exe --version` | **PASS / Exit 0**：GUI 二进制 stdout 输出 `RookieView 0.4.0`（17 B 输出，stderr 空）；控制台伴随程序同样输出 `RookieView 0.4.0` |
| Release 二进制 | 本地 `cargo build --release`（NASM 前置）与 `cargo build --release -p rv-codec-host --locked`（MSVC `vcvars64.bat` + NASM 前置） | `rookieview.exe` **38,926,848 B**，mtime `2026-12-28T01:32:46.6283829+08:00`，SHA-256 `a58575b8a827a4ecdcb7647e75af4eca91881deb2eeb595a3e43869370e2d196`；`rv-codec-host.exe` 186,368 B，SHA-256 `34165a02f1f9a4b0627138c07dc832653b2a419c45a092eabd739e24a4c30d2b`；`rookieview-cli.exe` 402,944 B，SHA-256 `0bd4abe0c8dbc8749ed7da7e21759d923e3aba33c77b8d8f378468a60be77700`；`rookieview-updater.exe` 1,819,648 B，SHA-256 `d0e8e644ad4d5d43f7125121fcd1853d2509732b853311f4353a688f4d478245`；`raw_r.dll` 1,154,560 B，SHA-256 `9b886639ca3ce37fb3630c85e70c98c28160b502bdcb3355ab6c093c4677468e` |
| 发布说明校验 / 发布脚本单测 | `python -m unittest discover -s scripts/release -p "test_*.py"`；`generate-latest-json.py --check-release-notes release-notes/v0.4.0.json --version 0.4.0` | **PASS / Exit 0**：`Ran 20 tests`、`OK`（含仓库版本一致性 0.4.0）；v0.4.0 说明通过 schema 校验（`en`/`zh-CN` 各 7 added / 2 changed / 4 fixed，`published_at=2026-12-28T00:00:00Z`） |
| Windows 打包 | `scripts/release/package-win.ps1 -Version 0.4.0`（NASM 前置） | **Exit 0**：Inno Setup 6.7.1 编译成功（12.141 s）；生成 zip / setup / `SHA256SUMS.txt`；setup 文件版本 `ProductVersion=0.4.0` |
| Release hardening | `scripts/release/check-release-hardening.ps1`（NASM 前置） | **PASS / Exit 0**：`production key present in rookieview.exe; no debug override markers in 4 binaries` |
| 打包产物 | `Get-Item` / `Get-FileHash` / `SHA256SUMS.txt` 逐行复算 / zip 条目检查 | zip `RookieView-v0.4.0-win-x64.zip` **17,381,876 B**，SHA-256 `244c1d5c36dc51a75f219d6815b14a7c491d0588ccbc3069fdc4c4e4f945e4e2`；setup `RookieView-v0.4.0-win-x64-setup.exe` **13,280,022 B**，SHA-256 `d7f457dd7ebb616598323965db4e49e5261a328072736c8992909367cc14d806`；`SHA256SUMS.txt` 198 B，SHA-256 `09976119e3f97202aea0c2a9f502ea9dfa500fdf3416f194a597da38e1575ad5`；两行摘要逐项 **MATCH**；zip 含 `portable.flag`、`rookieview.exe`、`rookieview-cli.exe`、`rookieview-updater.exe`、`rv-codec-host.exe`、`raw_r.dll` 与 5 个合规文档 |
| 文档断链门禁 | `python .agents\skills\doc-governance\scripts\check-doc-links.py --root docs --dir ...`（8 个修改/新增 docs 文件）；另 `--root .` 检查 `README.md` / `README.zh-CN.md` / `CHANGELOG.md` / `AGENTS.md` | **Exit 0**：docs 8 文件 0 断链；根级 4 文件 0 断链 |
| `Cargo.lock` 审计 | `git diff -- Cargo.lock` | **PASS**：仅 6 行版本 `0.3.2` → `0.4.0`（6 insertions / 6 deletions），无第三方条目新增/移除/升级 |
| `dist/` 入库检查 | `git check-ignore -v dist` / `git status --short` | `dist/` 命中 `.gitignore:6:dist/`，未入库；提交前仅未跟踪 `.agent-teams/` |

**打包与提交红线**：未执行 `git push`、未创建/推送 tag、未发布 GitHub Release、未合并 `main`；未新增或升级任何第三方 crate（`Cargo.lock` 仅 6 个 `rv-*` 版本行）；全部发布说明/文档明确标注 `v0.4.0` 处于 release-prep 完成、等待用户放行的未发布状态。（以上为 release-prep 提交时的历史状态；正式发布与发布后修复见 §7。）


---

## 4. 覆盖边界与延后项（未验证项均不宣称通过）

| 项目 | 状态 | 说明 |
| :--- | :---: | :--- |
| 真实宿主 HKCU 安装/卸载、安装器/注册表 harness、`v011-shell-registration.ps1`、J1–J3 | **未执行 / 延后** | 为保护宿主既有 HKCU RookieView 安装与用户配置，未在 release-prep 运行（CUA-11 安装器/注册表部分、CUA-12 仍为 BLOCKED）；需在备份并隔离后由用户授权执行 |
| Windows CUA-13 性能基线 / `v010-smoke.ps1` / `s3-acceptance.ps1` | **未执行** | 不在本轮 Pass 1/定向复测范围；既有 T-03 启动波动 `BL-005` / `BL-058` / `BL-069` 未重新基线化 |
| 50MP 捕获内存峰值 / 响应性 | **未实测** | CUA-10 仅测 24MP：基线 WorkingSet 417.9 MiB、复制/另存后 WorkingSet 543.1–543.4 MiB、PeakWorkingSet64 733.6 MiB、Responding=True、无 OOM；50MP 最坏峰值（`BL-078` 估算）未实测，CUA-13 性能基线未跑 |
| WSLg Portal 保存对话框、指针注入与 `wl-copy` GUI 路径 | **BLOCKED** | 系统无 `xdg-desktop-portal` / WSLg 无鼠标注入；已在 §2.3 如实记录；对应功能由 Windows CUA 与 Linux API/CLI 路径覆盖 |
| GitHub Actions CI / Release、`update-manifest`、官方资产签名 | **已执行（§7）** | Release run `52146602561` **success** 并发布 5 项官方资产（本地复算 SHA-256 与 `SHA256SUMS.txt` / GitHub digest 一致）；`update-manifest` `channels.json`（`stable = 0.4.0`）与 `.sig` 通过生产公钥 Ed25519 真实验签；初始 CI run `52146598155` 的 Windows/Linux 通过，`License & Advisory Gate` 因 `RUSTSEC-2026-0724` 失败，已修复 `zbus 6.6.0 → 6.9.0`（`0ca5560`）并以 `BL-082` 临时豁免剩余 `zbus 5.19.0` |
| merge `feat/v0.4.0` → `main`、push、tag、GitHub Release | **已完成（§7）** | `main` 封版提交 `4af29c1`（merge），annotated tag `v0.4.0`（对象 `e098a3e`），GitHub Release 发布于 2026-12-27T18:01:48Z；发布后未移动/未删除 tag |
| `BL-078` / `BL-079` / `BL-080` / `BL-081` | **Open（Post-v0.4.0）** | 捕获 UI 线程与 50MP 峰值、重命名边角加固、窄窗顶/底栏响应式裁切、X11 偶发屏外落位；均登记于 [backlog.md](./backlog.md) |
| `BL-036` Stage 2（`rv_shell.dll` COM / `IExplorerCommand` / `IThumbnailProvider`） | **Open（`v0.9.0`）** | v0.4.0 经典右键幻灯片增量已完成并记录于 `BL-036`；COM 仍按方案 A 归 `v0.9.0` |
| `.psb` / `.clip` 解码、HEIC/HEIF 内置解码 | **不在本版** | 与 v0.3.x 相同，继续按 On-Demand 池与 Windows WIC 探测提示处理 |

- **CUA-04 边界**：带 alpha 图的“可见保存”输出为不透明棋盘格合成（输出 alpha 全 255），按“可见视口合成”口径判 PASS；若要求输出必须保留透明通道，需产品另行澄清。
- **CUA-08 边界**：260 ms 转场短于 CUA 截图往返，未截到 `Ctrl+0` 生效瞬间动画中间帧；以停止后立即/后续帧均为单层无残留为证；未覆盖过渡途中粘贴内存图/切换图片的瞬时复合操作。
- **代码卫生**：T-7 审阅 9 个生产领域零新增裸 `.unwrap()`/`.expect()`/`#[allow(clippy::...)]`；release-prep 仅改版本号与文档/测试断言（`host_adapters.rs` 仅路径与版本断言，无新增生产逻辑）。

---

## 5. 发版前检查表

- [x] 全量 Windows 本地门禁 `local-check.ps1`（NASM 2.16.03）Exit 0（release-prep 最终树结果见 §3）。
- [x] `python -m unittest discover -s scripts/release -p "test_*.py"` Exit 0（20 tests OK，含 0.4.0 版本/发布说明一致性）。
- [x] `Cargo.lock` 审计：仅 6 个 workspace crate 版本行 `0.3.2` → `0.4.0`，零第三方依赖变化（`git diff` 6 insertions / 6 deletions）。
- [x] `rookieview.exe --version` 输出 `RookieView 0.4.0`（见 §3）。
- [x] `release-notes/v0.4.0.json` 双语文案与 `host_adapters.rs` 内嵌单测一致；`CHANGELOG.md` / 双语 README / backlog / roadmap / AGENTS / docs 索引导航全部同步。
- [x] 修改/新增文档断链检查 `check-doc-links.py` Exit 0 / 0 broken（见 §3）。
- [x] Windows Tier 2 CUA Pass 1 + 修复 `02d3f5f` + 3/3 定向复测 PASS；WSL2 `ubuntu_dev` K1/K2/K3 核心与 Linux 新功能冒烟 PASS（受限项 BLOCKED 已列明）。
- [x] 独立红队终审 PASS / Zero P0/P1（T-7）。
- [x] `dist/RookieView-v0.4.0-win-x64.zip`、`dist/RookieView-v0.4.0-win-x64-setup.exe`、`dist/SHA256SUMS.txt` 已生成并复算 SHA-256（见 §3；`dist/` 已 gitignore，不入库）。
- [ ] 真实宿主安装/卸载/注册表 harness、CUA-11 注册表部分与 CUA-12 — **延后**，未宣称通过。
- [x] GitHub Actions CI / Release 与官方发布资产 — Release run `52146602561` success；初始 CI run `52146598155` 的 Windows/Linux 通过，License & Advisory Gate 命中 `RUSTSEC-2026-0724` 后已修复（`0ca5560` + `BL-082` 豁免）；官方资产 SHA-256 与 `update-manifest` Ed25519 验签见 §7。
- [x] merge 到 `main` / push / annotated tag / GitHub Release — 已完成（`4af29c1` / tag `v0.4.0` 对象 `e098a3e` / Release `v0.4.0` 已发布）。

---

## 6. 附：实现阶段自测与修复轮记录（非独立验收）

- **T-6（verifier）**：`local-check.ps1` Exit 0、84 groups / 755 passed / 0 failed / 3 ignored、FTL 491/491、ISCC 静态/临时构建 Exit 0；真实安装/卸载 harness 未运行。
- **T-7（reviewer）**：独立只读终审 PASS、Zero P0/P1；独立重跑 fmt/clippy/test Exit 0；低优观察 → `BL-078` / `BL-079`。
- **Windows CUA Pass 1（2026-12-27 @ `ea56556`）**：8 PASS / 2 FAIL / 2 BLOCKED；D-01/D-02/D-03/O-2 登记；修复 `02d3f5f`；定向复测 3/3 PASS（@ `02d3f5f`，二进制 `ecbd521f…252fe`）。
- **WSL2 `ubuntu_dev`（2026-12-28，基线 `02d3f5f`）**：K1/K2/K3 核心与 `L-CLIP-01` / `L-RENAME-01` / `L-EDITOR-01` / `L-SLIDESHOW-01` / `L-CLI-01` PASS（部分项按 WSLg 限制标 BLOCKED）；自修 `fix/linux-v040` @ `d1b4dcd5…` 1 行，集成 `553e61d`；`L-SAVE-01` / `L-MENU-01` BLOCKED；`BL-081` 登记。
- **release-prep（2026-12-28，本提交）**：版本元信息、双语发布说明、CHANGELOG/双语 README/backlog/roadmap/AGENTS/计划与索引、本验收归档、最终 local-check/打包/单测/断链门禁（结果见 §3）；未执行 merge/push/tag/Release。
- **正式发布（2026-12-28，`main`）**：merge `4af29c1`；annotated tag `v0.4.0`（对象 `e098a3e`）；Release run `52146602561` 全绿并发布 5 项官方资产；`update-manifest` `stable = 0.4.0` 经生产公钥 Ed25519 验签通过；发布后 `0ca5560` 升级 `zbus 6.6.0 → 6.9.0`，剩余 `zbus 5.19.0` 经用户批准临时豁免并登记 `BL-082`（§7）。

---

## 7. GitHub Actions CI / Release、正式发布与验签核验（2026-12-27/28）

- **发布标识**：
  - `main` 封版提交：`4af29c1a4da5daeee2a0747b49a7ee0697c32f2f`（`merge: integrate v0.4.0 feature branch for release`；含 release-prep `cd152bb`、CUA 修复 `02d3f5f`、Linux clippy 单行修复 `553e61d`）。
  - annotated tag `v0.4.0` 对象：`e098a3ea8d0405e4d50f799b5ca11c65e8927086`（指向封版提交 `4af29c1`；全流程未移动、未删除）。
- **初始 CI 流水线（`main @ 4af29c1`，run [`52146598155`](https://github.com/CodingRookie98/RookieView/actions/runs/52146598155)）**：**failure**（2026-12-27T17:40:23Z 创建，18:07:13Z 结束）
  - `Windows x64`（`161247584572`，26m47s）：success
  - `Linux x64`（`161247584265`，9m08s）：success
  - `License & Advisory Gate`（`161247584606`，16s）：**failure** — `cargo deny --locked check` 报 `RUSTSEC-2026-0724`（“A message with an unknown header field can cut a program off from D-Bus”，2026-12-27 发布，patched `>=6.9.0`，CVSS 5.5 MEDIUM），同时命中 `zbus 5.19.0` 与 `zbus 6.6.0`；其后的 `cargo audit` 因前一步失败未执行。
- **发布后合规修复（`main`）**：
  - `0ca5560`（`fix(deps): update zbus to 6.9.0 for RUSTSEC-2026-0724`）：`cargo update -p zbus@6.6.0` → `zbus` / `zbus_macros` `6.6.0 → 6.9.0`、新增 `zoter 0.3.0`（MIT）；`Cargo.lock` 28 insertions / 17 deletions（另含 resolver 对 `errno` / `rustix` / `rustls-platform-verifier` / `tempfile` / `winapi-util` 宽范围 `windows-sys` 与 `tempfile` `getrandom` 的既有版本归并；无新增 copyleft、无新增 `tokio`）。本地 MSVC `vcvars64` + NASM 2.16.03 下 `cargo fmt --all -- --check` Exit 0、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` Exit 0、`cargo test -p rv-app --locked` Exit 0（全部 test binary ok，195 passed / 0 failed）。
  - `zbus 5.19.0` 仍存在：由最新且精确锁定的 `gpui_platform_linux 0.3.0`（`gpui_platform = "=0.3.0"`）→ `ashpd 0.13.13`（zbus `^5.13`，0.13.x 最新）与 `accesskit_unix 0.22.1`（zbus `^5.5`，兼容线最新；全局最新 0.24.2 超出 gpui `^0.22`）→ `atspi 0.29.0`（zbus `^5.5`）引入；`cargo update -p zbus@5.19.0` lock 0 packages（5.x 无上游修复），Windows 不链接 `zbus`。
  - 经用户批准 Option A：`deny.toml` `[advisories] ignore` 临时忽略 `RUSTSEC-2026-0724`（附理由注释），`.github/workflows/ci.yml` 的 `cargo audit` 改为 `cargo audit --ignore RUSTSEC-2026-0724`，`docs/project/backlog.md` 新增 `BL-082` 追踪上游 `gpui_platform_linux` 迁移至 `zbus >= 6.9.0` 后移除豁免。本地 `cargo deny --locked check` → **Exit 0**（`advisories ok, bans ok, licenses ok, sources ok`）；`cargo audit --ignore RUSTSEC-2026-0724` → **Exit 0**（5 个未维护 warning 按默认策略允许）。
  - 合规豁免与文档提交推送 `main` 后触发的新 CI run 验证 `Windows x64` / `Linux x64` / `License & Advisory Gate` 三 job（run ID 与结论见交付回报）。
- **Release 流水线（tag `v0.4.0` @ `4af29c1`，run [`52146602561`](https://github.com/CodingRookie98/RookieView/actions/runs/52146602561)）**：**success**（2026-12-27T17:40:25Z → 18:01:53Z）
  - `Windows x64 release artifacts`（`161247597507`，21m07s）：success
  - `Linux x64 release tarball`（`161247598004`，10m45s）：success
  - `Publish GitHub release and rolling update manifest`（`161255737569`，12s）：success
- **GitHub Release [`v0.4.0`](https://github.com/CodingRookie98/RookieView/releases/tag/v0.4.0)**（`publishedAt = 2026-12-27T18:01:48Z`，`isDraft = false`，`isPrerelease = false`）：

| 资产文件 | 精确字节数 | 本地独立复算 SHA-256（与 `SHA256SUMS.txt` / GitHub digest 一致） |
| :--- | :---: | :--- |
| `RookieView-v0.4.0-win-x64-setup.exe` | 13,264,710 | `3018df7e103cb2f1728af1b68d99050ac348a183f3c60ab8ae98bda6f09a5067` |
| `RookieView-v0.4.0-win-x64.zip` | 17,367,399 | `593f222ca46dfbffae23ee3918d4549b375c5009b8e674d50dbddf725151683c` |
| `RookieView-v0.4.0-linux-x64.tar.gz` | 21,816,629 | `393cd7fc9e2c3ae4a3e71ae1d1ab9f829e29882d60a3ddddc5fe4d0900951a21` |
| `LibRaw-0.22.3.tar.gz` | 612,705 | `7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c` |
| `SHA256SUMS.txt` | 386 | `f802e56b061a2535ab3fe1376f90264af714e4debf0ad75c23e509782f4a2a1b` |

- **滚动更新清单 [`update-manifest`](https://github.com/CodingRookie98/RookieView/releases/tag/update-manifest)**（API `updated_at = 2026-12-27T18:01:51Z`）：
  - `channels.json`（14,076 B，SHA-256 `a4c2009e2f3b39aa8589d6325a9846f3372f72ac8346130db11ad58f22c3d260`）：`schema_version = 2`，`channels` 仅 `stable`，`stable.version = "0.4.0"`，`published_at = 2026-12-27T18:01:49Z`；Windows installer / portable 与 Linux tarball 的 URL、精确字节数与 SHA-256 全部匹配 `v0.4.0` Release。
  - `channels.json.sig`（89 B，SHA-256 `ef35744edd83b981a814f78a5e98b6a7e79fe420dc4e58d33137282a7891ffe0`）：Base64 解码为 64 B Ed25519 签名（签名本身 SHA-256 `627b55a51956465a383c16b01a789be3b1495698bdb3184380e554928707dd3b`）。
  - **Ed25519 验签（真实密码学验证，非长度检查）**：生产公钥取自 `crates/rv-core/src/update.rs` 的 `UPDATE_SIGNING_PUBLIC_KEY_B64 = "fWo0IMuKQCYcGpcfGgIRSOiCPOqe9Xbmhsk2/zUV0SM="`（与 `crates/rv-app/src/updater/signing.rs` 编译期引用及单测断言的 32 B raw key 一致）；对 GitHub 下载的 `channels.json` 精确字节与 `.sig` Base64 解码后的 64 B 签名，Python `cryptography 51.0.1` 的 `Ed25519PublicKey.from_public_bytes(raw).verify(sig, msg)` → **通过**；同一数据经 Node.js v26.15.0 内置 OpenSSL `crypto.verify(null, msg, spkiKey, sig)` 独立复验 → **VALID**；以 `signing.rs` 内置 OpenSSL 互操作向量自测通过；负对照（篡改 `channels.json` 末字节、篡改签名末字节）均被 **拒绝**（`InvalidSignature` / `false`）。验证后已删除全部 `%TEMP%` 验证文件。
