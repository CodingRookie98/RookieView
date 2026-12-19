# RookieView 安装、目录布局与卸载指南

本文档说明 RookieView 在 Windows 与 Linux 上的安装方式、配置文件/书签/缓存/日志目录位置、默认日志脱敏原则以及卸载时的数据保留策略。

---

## 1. Windows 安装与运行模式

RookieView 在 Windows（64 位 `x86_64`）上提供三种互不冲突的部署方式：

### 1.1 默认安装版（Per-User，无需管理员权限）
- **默认安装路径**：`%LOCALAPPDATA%\Programs\RookieView\`
- **特点**：无需 UAC 提权，安装与更新均在当前用户空间完成；安装器支持**简体中文**与 **English** 双语向导。
- **运行库**：依赖 Microsoft Visual C++ 2015–2022 Redistributable (x64)。若系统尚未安装，安装向导会弹出提示并引导打开微软官方下载页。

### 1.2 全机安装版（Per-Machine，可选）
- **安装路径**：`C:\Program Files\RookieView\`
- **启用方式**：在安装向导权限选择对话框中切换为「为所有用户安装」（需 UAC 管理员权限）。
- **用户数据隔离**：即便程序安装在全机目录，各 Windows 用户的配置、书签、缓存与日志仍按登录用户独立存放在各自的 `%APPDATA%` 与 `%LOCALAPPDATA%` 中。

### 1.3 绿色便携版（Portable 模式）
- **启用方式**：将可执行文件解压到任意目录 `<exe_dir>\`，并在同一目录下创建一个名为 `portable.flag` 的空文件即可激活便携模式。
- **互不干扰约束**：官方安装器（`.exe` 安装包）**故意不创建** `portable.flag`，因此安装版与绿色便携版可以在同一台电脑上安全共存，彼此配置与日志完全隔离。

### 1.4 可选 Shell 集成（Open with 候选与经典右键菜单）
安装向导在「附加任务」页提供两个**默认勾选、可取消**的任务（静默安装可用 `/TASKS=` 控制；它们属于同一「系统集成 / Shell integration」分组）：
- **`associations`（注册 Open with / 默认应用候选，不改变当前默认值）**：写入 `Applications\rookieview.exe`、`RookieView.Image.<fmt>` ProgID（10 种已支持格式）、16 个扩展名别名的 `OpenWithProgids`、`RegisteredApplications` 与 `Capabilities\FileAssociations`。**绝不修改任何扩展名的默认关联值**；RookieView 只会出现在「打开方式」与 Windows「设置 → 默认应用」候选中。
- **`contextmenu`（经典 RookieView 级联右键菜单）**：为全部 16 个已支持扩展名与文件夹添加静态级联菜单 `RookieView >`（`Open with RookieView` / `Browse folder in RookieView`）；Windows 11 中位于「显示更多选项（More options）」，Windows 10 位于主右键菜单。不注册任何未实现的菜单动作。
- **Per-User / Per-Machine 根键**：`[Registry]` 使用 Inno Setup `HKA`，默认 Per-User 安装写入 `HKCU\Software\...`，全机 Per-Machine 安装写入 `HKLM\Software\...`。
- **便携版零写入**：绿色便携版不写任何注册表键（`portable.flag` 解压即用）。
- **卸载清理**：由 RookieView 写入的键/值在卸载时完整移除（共享的 `.ext` 键与既有其他应用的 `OpenWithProgids` 值不受影响），详见 §5.1。

---

## 2. Linux 用户级安装（Rootless / XDG，暂缓 / 实验性）

> **支持状态提示（`v0.1.0`）**：`v0.1.0` **暂不提供官方 Linux 桌面支持**。以下脚本与构建产物仅完成编译与 XDG 安装/卸载验证（K1/K2），GUI 视觉与交互验收（K3）已暂缓豁免，仅供开发者自行源码编译体验。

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

---

## 3. 跨平台数据、配置、缓存与日志目录总表

| 平台与形态 | 程序位置 | 配置文件 (`config_dir`) | 用户数据/书签 (`data_dir`) | 缓存 (`cache_dir`) | 日志与崩溃报告 (`logs_dir`) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Windows 安装版（Per-User 默认）** | `%LOCALAPPDATA%\Programs\RookieView\` | `%APPDATA%\RookieView\` | `%APPDATA%\RookieView\` | `%LOCALAPPDATA%\RookieView\cache\` | `%LOCALAPPDATA%\RookieView\logs\` |
| **Windows 安装版（Per-Machine 可选）** | `C:\Program Files\RookieView\` | `%APPDATA%\RookieView\` | `%APPDATA%\RookieView\` | `%LOCALAPPDATA%\RookieView\cache\` | `%LOCALAPPDATA%\RookieView\logs\` |
| **Windows 绿色便携版（`portable.flag`）** | `<exe_dir>\` | `<exe_dir>\data\` | `<exe_dir>\data\` | `<exe_dir>\data\cache\` *(兼容既有 `<exe_dir>\data\`)* | `<exe_dir>\data\logs\` |
| **Linux 用户安装版（XDG）** | `~/.local/bin/rookieview` | `$XDG_CONFIG_HOME/rookieview`<br/>*(默认 `~/.config/rookieview`)* | `$XDG_DATA_HOME/rookieview`<br/>*(默认 `~/.local/share/rookieview`)* | `$XDG_CACHE_HOME/rookieview`<br/>*(默认 `~/.cache/rookieview`)* | `$XDG_STATE_HOME/rookieview/logs`<br/>*(默认 `~/.local/state/rookieview/logs`)* |

### 各目录存放内容说明
- **`config_dir`**：主配置文件 `config.json`（界面语言、更新频道偏好、视图设置等）。若配置文件意外损坏，启动时会自动备份为 `.bak` 并回退至安全默认值。
- **`data_dir`**：本地书签、收藏及持久化应用状态数据。
- **`cache_dir`**：缩略图与解码缓存（可安全随时清理，不影响设置与书签）。
- **`logs_dir`**：
  - 常规运行日志 `rookieview.log`（按 `5 MiB` 自动轮转，最多保留 `5` 份，总占用上限约 `25 MiB`）；
  - 崩溃诊断文件 `crash-YYYYMMDD-HHMMSS.log`（遇到未捕获异常时同步落盘，自动保留最近 `10` 份）。
  - 可在应用顶部 **File（文件）** 菜单或 **About（关于）** 窗口点击 **Open Logs Folder（打开日志文件夹）** 直达此目录。

---

## 4. 日志隐私与默认路径脱敏原则

RookieView 坚持**纯本地运行、零自动上传、零云端遥测**：

1. **默认严格脱敏**：在默认日志级别（`INFO` / `WARN` / `ERROR`）下，所有涉及本地图片或文件夹的路径都会经过脱敏处理，仅记录 `<redacted>.<ext>`（无扩展名时记为 `<redacted>`），**绝不写入原始目录名或文件名**，防止无意泄露隐私路径。
2. **按需开启诊断路径**：仅当用户主动传入 `--debug-log`、设置环境变量 `RV_LOG=debug` 或在配置中设置 `debug_log = true` 时，才会记录详细诊断路径以便本地排错（启动日志顶部会给出明显提示）。`--debug-log` 仅将 RookieView 自身的 `rv_*` 目标提升为 `Debug`，第三方依赖（`wgpu`/`naga` 等）仍保持 `Warn`，避免日志膨胀。
3. **反馈建议**：在 [GitHub Issues](https://github.com/CodingRookie98/RookieView/issues) 提交问题报告时，建议附上相关时间段的 `rookieview.log` 或 `crash-*.log`，并在上传前再次确认未手动开启 `--debug-log` 或已剔除敏感路径信息。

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
- **默认保留**以下四个 XDG 用户数据目录，以免误删个人设置与书签：
  - `~/.config/rookieview`（或 `$XDG_CONFIG_HOME/rookieview`）
  - `~/.local/share/rookieview`（或 `$XDG_DATA_HOME/rookieview`）
  - `~/.cache/rookieview`（或 `$XDG_CACHE_HOME/rookieview`）
  - `~/.local/state/rookieview`（或 `$XDG_STATE_HOME/rookieview`）
- 如确认不再需要，可按需手动删除上述目录。
