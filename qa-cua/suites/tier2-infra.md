# CUA 剧本：Tier 2 — Wave 5C 工程基础设施专项验收（G / H / I / J）

> **适用时机**：`V1-19`（日志/崩溃、双频道更新、Fluent 中英双语、双语安装卸载全接线）合入 `main` 后。
> **耗时预算**：5–10 分钟（仅验基础设施专项 `G/H/I/J` + `scripts/qa/v010-smoke.ps1`，不重跑无关的 A–F 常规功能）。

---

## 专项核对清单

### G. 本地日志、路径脱敏与崩溃入口
- **`G1` 标准目录落盘**：分别在安装态（无 `portable.flag`）与临时便携副本（同目录放空文件 `portable.flag`）启动程序；确认日志文件分别写入 `%LOCALAPPDATA%\RookieView\logs\rookieview.log` 与 `<portable_dir>\data\logs\rookieview.log`，包含版本/OS/GPU 启动摘要。
- **`G2` 隐私脱敏核验**：在临时目录建含特征词的路径如 `%TEMP%\rv-cua-w5c\SECRET_PRIVATE_ALBUM\my_secret_photo.jpg` 及 0 字节坏图 `secret_broken.png` 并依次打开；全文检索默认日志文件，确认 **`SECRET_PRIVATE_ALBUM`、`my_secret_photo`、`secret_broken` 均未出现**（仅扩展名与错误类型）；以 `--debug-log` 重启打开同一文件，确认诊断模式可记录路径。
- **`G3` 一键打开日志目录**：在 `About` 弹窗或顶栏 `File` 菜单点击「打开日志文件夹 / Open Logs Folder」，确认系统唤起文件管理器指向真实 `logs_dir`。

### H. 双频道更新机制（Stable / Preview）
- **`H1` Stable 频道**：配置临时测试用本地/HTTPS Mock `channels.json`（或通过 `V1-16`/`V1-19` 集成测试与 UI 状态注入），当 Stable 为 `0.2.0`、Preview 为 `0.3.0-preview.1` 时，默认 `Stable` 频道仅显示 `0.2.0` 与 `[Stable]` 标签。
- **`H2` Preview 频道与防降级**：开启「包含预览版 / Include Preview Releases」后提示 `0.3.0-preview.1` 与 `[Preview]` 标签；验证预览版绝不提示降级回旧稳定版。
- **`H3` 跳过版本与手动检查**：点击「跳过此版本 / Skip Version」后提示条消失且 `config.json` 写入 `skipped_version`，重启后不再提示；点击「立即检查更新 / Check for Updates」绕过 24h 冷却并展示清晰状态反馈。

### I. 专业化中英双语（Fluent i18n）
- **`I1` AST 门禁复核**：确认 `cargo test -p rv-ui --test i18n_contracts` 全绿（0 语法错、键集合与 `$var` 100% 一致、无 `\u{2068}`/`\u{2069}` 隔离符）。
- **`I2` 即时动态切换**：在界面切换 `English` ↔ `简体中文`，抽查空屏、标题栏、顶栏菜单、悬停底栏、EXIF 浮层、右键菜单、OSD/Toast、坏图错误态、更新通知条、About / 文件导航器 / 书签 / 照片文件夹弹窗——全部即时切换，无漏翻英文与乱码。
- **`I3` 中文窄窗布局**：在 `简体中文` 模式下测试 `850px / 520px / 360px` 窗口及右键菜单，确认中文文案无异常溢出、重叠或截断。

### J. 双语安装器与卸载数据保留（若本机装有 `ISCC.exe` 则执行，否则标 `BLOCKED` 移交 Wave 6 必测）
- **`J1` 双语 Per-User 安装**：运行 `RookieView-v*-win-x64-setup.exe`，确认语言选择含 `English` 与 `简体中文`；默认免 UAC 装入 `%LOCALAPPDATA%\Programs\RookieView`，无 `portable.flag`，合规文件齐全。
- **`J2` 卸载保留与可选清理**：先启动生成 `config.json` 与日志：① 交互卸载选默认「否」→ 程序卸载、用户配置与日志保留；② 再次安装并卸载选「是」→ `%APPDATA%\RookieView` 与 `%LOCALAPPDATA%\RookieView` 完整清空；③ `/VERYSILENT /SUPPRESSMSGBOXES` 静默卸载不卡弹窗且保留用户数据。
- **`J3` 便携版共存**：与绿色 `.zip` 同机运行，配置与日志互不污染。

### 性能回归护栏
- 运行 `scripts/qa/v010-smoke.ps1`：确认 `T-05` PeakWS ≤ 512 MiB、`T-06` 1440p p95 ≤ 16.7 ms。
