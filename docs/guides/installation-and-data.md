# RookieView 安装、目录布局与卸载指南

本文档说明 RookieView 在 Windows 与 Linux 上的安装方式、配置文件/书签/缓存/日志目录位置、默认日志脱敏原则以及卸载时的数据保留策略。

---

## 1. Windows 安装与运行模式

RookieView 在 Windows（64 位 `x86_64`）上提供三种互不冲突的部署方式：

### 1.1 默认安装版（Per-User，无需管理员权限）
- **默认安装路径**：`%LOCALAPPDATA%\Programs\RookieView\`
- **特点**：无需 UAC 提权，安装与更新均在当前用户空间完成；安装器支持**简体中文**与 **English** 双语向导。v0.1.2 起应用内更新会静默下载并校验安装包至 `%LOCALAPPDATA%\RookieView\updates\`，再以 `/CURRENTUSER` 静默参数重启安装。
- **运行库**：依赖 Microsoft Visual C++ 2015–2022 Redistributable (x64)。若系统尚未安装，安装向导会弹出提示并引导打开微软官方下载页。

### 1.2 全机安装版（Per-Machine，可选）
- **安装路径**：`C:\Program Files\RookieView\`
- **启用方式**：在安装向导权限选择对话框中切换为「为所有用户安装」（需 UAC 管理员权限）。
- **用户数据隔离**：即便程序安装在全机目录，各 Windows 用户的配置、书签、缓存与日志仍按登录用户独立存放在各自的 `%APPDATA%` 与 `%LOCALAPPDATA%` 中。
- **更新注意**：全机安装的手动更新需要管理员权限（按 UAC 提示确认一次）；`AutoApplyOnExit` 模式在全机安装下会自动降级为「下载完成后提示手动重启」，不会在退出时突然弹出 UAC。

### 1.3 绿色便携版（Portable 模式）
- **启用方式**：将可执行文件解压到任意目录 `<exe_dir>\`，并在同一目录下创建一个名为 `portable.flag` 的空文件即可激活便携模式。
- **互不干扰约束**：官方安装器（`.exe` 安装包）**故意不创建** `portable.flag`，因此安装版与绿色便携版可以在同一台电脑上安全共存，彼此配置与日志完全隔离。
- **便携版更新（v0.1.2 / v0.2.3）**：官方便携 ZIP 额外包含 `rookieview-updater.exe`、`rv-codec-host.exe` 与 `raw_r.dll`。应用内下载的 ZIP 仅会暂存在 `<exe_dir>\.update\`（绝不写入 `%TEMP%`）；校验与解压到 `<exe_dir>\.update\staged\` 后，由辅助进程等待旧进程退出，按白名单仅替换程序、原生动态库与合规文档文件（`rookieview.exe`、`rookieview-cli.exe`、`rookieview-updater.exe`、`rv-codec-host.exe`、`raw_r.dll`、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`、`THIRD_PARTY_LICENSES.txt`、`ATTRIBUTION.md`），失败自动回滚。**绝不触碰** `portable.flag`、`data\` 目录或任何用户文件；若目录只读则禁用原地更新并回退为打开 Release 页面。
  - **一次性升级过渡说明（`v0.2.2 → v0.2.3`）**：由于 `v0.2.2` 旧版便携自更新白名单不含新增的 `rv-codec-host.exe` 与 `raw_r.dll`，`v0.2.2` 便携版从应用内升级到 `v0.2.3` 时会安全拒绝并提示前往 Releases 页面手动覆盖更新一次；Windows 安装版升级及 `v0.2.3 → v0.2.4+` 便携版升级均支持应用内无缝更新。

### 1.4 可选 Shell 集成（Open with 候选与经典右键菜单）
安装向导在「附加任务」页提供两个**默认勾选、可取消**的任务（静默安装可用 `/TASKS=` 控制；它们属于同一「系统集成 / Shell integration」分组）：
- **`associations`（注册 Open with / 默认应用候选，不改变当前默认值）**：写入 `Applications\rookieview.exe`、`RookieView.Image.<fmt>` ProgID（20 类已支持格式，含 `RookieView.Image.raw`）、47 个扩展名别名（含 19 个相机 RAW 扩展名）的 `OpenWithProgids`、`RegisteredApplications` 与 `Capabilities\FileAssociations`。**绝不修改任何扩展名的默认关联值**；RookieView 只会出现在「打开方式」与 Windows「设置 → 默认应用」候选中。`.heic`/`.heif`/`.psb`/`.clip` 不注册。
- **`contextmenu`（经典 RookieView 级联右键菜单）**：为全部 47 个已支持扩展名与文件夹添加静态级联菜单 `RookieView >`（`Open with RookieView` / `Browse folder in RookieView`）；Windows 11 中位于「显示更多选项（More options）」，Windows 10 位于主右键菜单。不注册任何未实现的菜单动作。
- **Per-User / Per-Machine 根键**：`[Registry]` 使用 Inno Setup `HKA`，默认 Per-User 安装写入 `HKCU\Software\...`，全机 Per-Machine 安装写入 `HKLM\Software\...`。
- **便携版零写入**：绿色便携版不写任何注册表键（`portable.flag` 解压即用）。
- **卸载清理**：由 RookieView 写入的键/值在卸载时完整移除（共享的 `.ext` 键与既有其他应用的 `OpenWithProgids` 值不受影响），详见 §5.1。

### 1.5 应用内更新、Ed25519 验签与发布说明（v0.1.2）

- **更新模式**（设置 → 更新，或 `config.json` 的 `update_mode`）：
  - `manual`：仅手动检查；
  - `check_only`（默认，兼容旧 `update_auto_check: true`）：自动检查（24 小时冷却），由用户确认下载与安装；
  - `auto_download`：自动检查并在后台下载、验签，完成后提示「重启并更新」；
  - `auto_apply_on_exit`：在 `auto_download` 基础上，退出最后一个窗口时自动应用已校验更新（仅便携版与 Per-User 安装生效；Per-Machine 自动降级为提示）。
- **签名与完整性（Fail-Closed）**：客户端内置 Ed25519 公钥，强制拉取并校验 `channels.json.sig`（签名覆盖 `channels.json` 的原始字节）；签名缺失、格式非法、公钥不匹配或验签失败一律拒绝应用内更新，仅保留打开 Release 页面的手动回退。签名通过后再执行 SemVer/频道选择、HTTPS 域名白名单（逐跳校验重定向，含 `github.com`、`objects.githubusercontent.com`、`release-assets.githubusercontent.com` 及清单自身主机）、资产大小精确匹配与 SHA-256 校验。私钥仅存于 GitHub Actions Secret `RV_UPDATE_SIGNING_KEY`，发布流水线缺失密钥时直接失败。
- **失败退避**：自动检查遇到网络错误、404 或验签失败后按 `1 小时 → 6 小时 → 24 小时` 退避；手动检查立即绕过冷却与退避，成功时清零失败计数。
- **更新说明**：`release-notes/vX.Y.Z.json` 为中英双语单一真相源；编译期内嵌当前版本摘要，因此离线也可在更新弹窗与升级后 What's New 中查看。升级后首次启动仅在空屏或 `--post-update` 启动时弹出 What's New；带图片参数启动仅显示不阻塞的顶部提示条；全新安装不弹出。
- **签名证书与 SmartScreen**：当前 Windows 可执行文件**未购买代码签名证书**，首次运行或更新后可能触发 SmartScreen / 杀毒软件启发式提示；请从官方 GitHub Releases 下载并核对 `SHA256SUMS.txt`。更新包不使用 UPX 加壳。

### 1.6 预览时删除当前图片（v0.1.3）

- **默认行为**：按 `Delete`（或右键菜单「删除…」）将当前图片移至系统回收站。首次删除前会弹出确认框，可勾选「以后移至回收站时不再提示」，确认后持久化为 `confirm_delete_to_trash = false`；也可在**设置 → 查看与交互**中重新开启。
- **临时永久删除**：按 `Shift+Delete` 会忽略默认回收站设置，对该图片执行一次性永久删除；永久删除始终弹出确认框且没有「不再提示」选项，`Backspace` 不绑定删除以防误触。
- **默认删除方式**：`config.json` 的 `delete_mode` 可为 `recycle_bin`（默认）或 `permanent`，与 `confirm_delete_to_trash` 均可在**设置 → 查看与交互**中修改。旧版本配置缺失这两个字段时自动按 `recycle_bin` 且 `confirm_delete_to_trash = true` 迁移。
- **双页与补位**：仅删除当前主图（双页模式不删副页，也不做 `RAW+JPG` 联动）；删除后按当前排序补位邻图，删除最后一张后回到空屏。
- **回收站不可用**：若目标位置（可移动驱动器、网络位置、禁用回收站的卷等）不支持回收站，RookieView 绝不静默降级为永久删除，而是弹窗说明原因并提供「取消」与「改为永久删除」两个按钮（选择永久删除直接执行，不再二次弹框）。权限不足、文件被占用或文件不存在时保留当前图片并显示错误提示。
- **日志脱敏**：删除日志继续遵循 §4，默认只记录 `<redacted>.<ext>`，仅在显式启用 `--debug-log` / `RV_LOG=debug` / `debug_log = true` 时记录完整路径。

---

## 2. Linux 用户级安装（Rootless / XDG，实验性 / Experimental）

> **支持状态提示（`v0.3.1`）**：Linux 现为**实验性**支持并随 CI/WSL2 持续演进。`v0.3.1` 已启用 Wayland/X11 窗口后端并完成 WSL2 真窗口验证（Wayland `xdg_toplevel`/`wl_buffer` 与 X11 窗口 Esc 干净退出）；以下用户级安装/卸载脚本已完成 XDG K2 验证，实验性发布压缩包为 `RookieView-v0.3.1-linux-x64.tar.gz`。全量 GUI 视觉/交互验收（全量 K3）与 `.deb/AppImage` 官方分发计划在 `v0.10.0` 完成并正式 GA，此前仍非正式支持发行版。

Linux 版本通过仓库内置的用户级安装脚本 [`installer/linux/install-user.sh`](../../installer/linux/install-user.sh) 部署，无需 `root` 权限：

```bash
# 安装（默认自动查找同目录或 target/release/rookieview，也可显式指定 --bin）
./installer/linux/install-user.sh --install --bin ./rookieview

# 仅演练（不修改任何文件）
./installer/linux/install-user.sh --dry-run --bin ./rookieview

# 卸载程序与桌面条目（默认保留全部用户数据）
./installer/linux/install-user.sh --uninstall
```

安装后程序与桌面集成文件位于：
- **可执行文件**：`${XDG_BIN_HOME:-~/.local/bin}/rookieview`
- **桌面条目（Desktop Entry）**：`${XDG_DATA_HOME:-~/.local/share}/applications/rookieview.desktop`
- **AppStream 元数据**：`${XDG_DATA_HOME:-~/.local/share}/metainfo/io.rookieview.RookieView.metainfo.xml`
- **许可证与本指南**：`${XDG_DATA_HOME:-~/.local/share}/licenses/rookieview/`

> **缓存说明（`v0.3.1`，BL-072）**：当前版本的解码、缩略图与 GPU tile 缓存均为**进程内存缓存**，不会在磁盘创建应用缓存；`$XDG_CACHE_HOME/rookieview`（`AppPaths.cache_dir`）仅作为预留的未来磁盘缓存路径，详见 §3。

---

## 3. 跨平台数据、配置、缓存与日志目录总表

| 平台与形态 | 程序位置 | 配置文件 (`config_dir`) | 用户数据/书签 (`data_dir`) | 缓存路径 (`cache_dir`，预留，当前不创建) | 日志与崩溃报告 (`logs_dir`) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Windows 安装版（Per-User 默认）** | `%LOCALAPPDATA%\Programs\RookieView\` | `%APPDATA%\RookieView\` | `%APPDATA%\RookieView\` | `%LOCALAPPDATA%\RookieView\cache\`<br/>*(预留，当前不创建)* | `%LOCALAPPDATA%\RookieView\logs\` |
| **Windows 安装版（Per-Machine 可选）** | `C:\Program Files\RookieView\` | `%APPDATA%\RookieView\` | `%APPDATA%\RookieView\` | `%LOCALAPPDATA%\RookieView\cache\`<br/>*(预留，当前不创建)* | `%LOCALAPPDATA%\RookieView\logs\` |
| **Windows 绿色便携版（`portable.flag`）** | `<exe_dir>\` | `<exe_dir>\data\` | `<exe_dir>\data\` | `<exe_dir>\data\`<br/>*(当前解析值；预留，当前不创建)* | `<exe_dir>\data\logs\` |
| **Linux 用户安装版（XDG）** | `~/.local/bin/rookieview` | `$XDG_CONFIG_HOME/rookieview`<br/>*(默认 `~/.config/rookieview`)* | `$XDG_DATA_HOME/rookieview`<br/>*(默认 `~/.local/share/rookieview`)* | `$XDG_CACHE_HOME/rookieview`<br/>*(默认 `~/.cache/rookieview`；预留，当前不创建)* | `$XDG_STATE_HOME/rookieview/logs`<br/>*(默认 `~/.local/state/rookieview/logs`)* |

### 各目录存放内容说明
- **`config_dir`**：主配置文件 `config.json`（界面语言、更新频道偏好、视图设置等）。若配置文件意外损坏，启动时会自动备份为 `.bak` 并回退至安全默认值。
- **`data_dir`**：本地书签、收藏及持久化应用状态数据。
- **`cache_dir`**：**预留的未来磁盘缓存路径**（可安全随时清理，不影响设置与书签）。截至 `v0.3.1`，解码、缩略图与 GPU tile 缓存全部是**进程内存缓存**，随进程退出自动释放；运行期**不会创建 `cache_dir` 目录**，也不会在磁盘上生成任何应用缓存文件（GPU 驱动如 Mesa 自行维护的着色器缓存不属于 RookieView 应用缓存）。`AppPaths.cache_dir` 仅用于路径解析契约与未来磁盘缓存接入（便携模式当前解析为 `<exe_dir>\data\`，安装态解析为各平台表中路径）；未来启用真实磁盘缓存时会在发布说明与 ADR 修订中声明。
- **`logs_dir`**：
  - 常规运行日志 `rookieview.log`（`v0.2.3` 起升级为**按日 + `5 MiB` 双维度自动轮转**，最多保留 **`14` 份**历史分片，总占用上限约 `70 MiB`）；
  - 崩溃诊断文件 `crash-YYYYMMDD-HHMMSS.log`（遇到未捕获异常时同步落盘，自动保留最近 `10` 份）；
  - 一键脱敏诊断包 `rookieview-diagnostics-YYYYMMDD-HHMMSS.zip`（可在**设置 → 诊断**点击「导出脱敏诊断包」在本地后台生成，包含环境摘要、脱敏后的配置摘要（不含 `photo_folders` 原始路径）以及最近 14 份运行日志与 10 份崩溃报告，绝不联网上传）。
  - 可在应用顶部 **File（文件）** 菜单、**设置 → 诊断** 或 **About（关于）** 窗口点击 **Open Logs Folder（打开日志文件夹）** 直达此目录。

---

## 4. 日志隐私与默认路径脱敏原则

RookieView 坚持**纯本地运行、零自动上传、零云端遥测**：

1. **默认严格脱敏**：在默认日志级别（`INFO` / `WARN` / `ERROR`）下，所有涉及本地图片或文件夹的路径都会经过脱敏处理，仅记录 `<redacted>.<ext>`（无扩展名时记为 `<redacted>`），**绝不写入原始目录名或文件名**，防止无意泄露隐私路径。
2. **按需开启诊断路径**：仅当用户主动传入 `--debug-log`、设置环境变量 `RV_LOG=debug` 或在配置中设置 `debug_log = true` 时，才会记录详细诊断路径以便本地排错（启动日志顶部会给出明显提示）。`--debug-log` 仅将 RookieView 自身的 `rv_*` 目标提升为 `Debug`，第三方依赖（`wgpu`/`naga` 等）仍保持 `Warn`，避免日志膨胀。
3. **反馈建议与脱敏诊断包**：在 [GitHub Issues](https://github.com/CodingRookie98/RookieView/issues) 提交问题报告时，可使用**设置 → 诊断**的「导出脱敏诊断包」或附上相关时间段的 `rookieview.log` / `crash-*.log`，并在上传前再次确认未手动开启 `--debug-log` 或已剔除敏感路径信息。导出功能纯本地打包 `.zip`，自动剔除 `photo_folders` 原始路径且跳过符号链接。
4. **网络访问范围**：除更新检查/下载（访问 GitHub Releases 与配置的 HTTPS 清单地址）外，RookieView 不发送任何遥测、统计或崩溃上报数据；更新状态与退避仅保存在本地 `config.json`。

---

## 5. 卸载与用户数据清理行为

### 5.1 Windows 安装版卸载
- **交互式卸载**：卸载程序启动时会弹出确认提示，**默认选项为「否（No）」**：
  - 选择 **「否 / No」**（默认）：仅卸载程序本体与快捷方式，**完整保留** `%APPDATA%\RookieView` 与 `%LOCALAPPDATA%\RookieView` 中的配置、书签、缓存与日志，便于重装或升级后无缝恢复。
  - 选择 **「是 / Yes」**：在程序卸载完成后，精确清理 `%APPDATA%\RookieView` 与 `%LOCALAPPDATA%\RookieView` 两个用户数据目录（安装器不使用通配符清理程序目录，避免误删用户自建文件）。
- **静默卸载**（`/SILENT` 或 `/VERYSILENT`）：自动采用默认安全策略（等同于选「否」），**始终保留**全部用户数据。
- **Shell 集成清理**：卸载时自动移除安装器写入的 `Open with` 候选、ProgID、Capabilities 与 `RookieView >` 级联键/值；不删除共享 `.ext` 键，也不影响其他应用的既有值或当前默认关联。

### 5.2 Windows 绿色便携版卸载
- 绿色便携版不写入注册表与系统目录，直接删除 `<exe_dir>` 文件夹即可完成卸载；若仅需重置设置与日志，删除 `<exe_dir>\data\` 即可。

### 5.3 Linux 用户安装版卸载
执行 `./installer/linux/install-user.sh --uninstall` 时：
- 仅移除 `~/.local/bin/rookieview`、`.desktop` 桌面条目、`.metainfo.xml` 元数据以及 `${XDG_DATA_HOME:-~/.local/share}/licenses/rookieview`；
- 桌面数据库清理（`v0.3.1`，BL-074）：若 `${XDG_DATA_HOME:-~/.local/share}/applications` 中不再残留其他应用的 `*.desktop` 条目，卸载脚本不再调用会产生空 `[MIME Cache]` 存根的 `update-desktop-database`，而是移除 `mimeinfo.cache`（如存在）并尝试删除已空的 `applications` 目录；若仍有其他应用的 `.desktop` 条目，则保留共享目录并照常刷新桌面数据库。`--dry-run` 会预览同样的计划动作而不修改任何文件；
- **默认保留**以下四个 XDG 用户数据目录，以免误删个人设置与书签：
  - `~/.config/rookieview`（或 `$XDG_CONFIG_HOME/rookieview`）
  - `~/.local/share/rookieview`（或 `$XDG_DATA_HOME/rookieview`）
  - `~/.cache/rookieview`（或 `$XDG_CACHE_HOME/rookieview`；预留路径，当前版本运行期不会创建）
  - `~/.local/state/rookieview`（或 `$XDG_STATE_HOME/rookieview`）
- 如确认不再需要，可按需手动删除上述目录。
