# RookieView 工程基础设施社区成熟方案调研报告（更新 / 日志 / i18n / 安装）

> **调研日期**：2026-12-18
> **适用范围**：为 [ADR-0006](../project/decisions/0006-v0.1.0-logging-update-channels-i18n-installer.md) 与 [Wave 4.5–6 实施计划](../project/plans/2026-12-18-v0.1.0-polish-and-infra-plan.md) 提供开源社区实证依据、依赖选型对比与真实避坑清单。
> **硬约束基线**：遵循 [ADR-0003](../project/decisions/0003-open-source-license.md)（Apache-2.0 兼容、0 GPL/LGPL/AGPL）与 [ADR-0005](../project/decisions/0005-v0.1.0-render-update-installer-arch.md)（零 `tokio`、Windows 主力 + Linux 同步架构兼容、`rv-core` 保持纯 `std`）。

---

## 1. 本仓现有 `Cargo.lock` 可直接复用依赖核查

调研前核查 `Cargo.lock` 确认以下关键 crate **已随现有依赖图锁定在仓库中**，可直接提升或复用而不会引入平行重复依赖：

| Crate | 当前锁定版本 | 许可 | 复用意图 |
| :--- | :---: | :--- | :--- |
| `dirs` | `6.0.0` | `MIT OR Apache-2.0` | 跨平台配置/数据/缓存/状态目录（含 Linux `dirs::state_dir()`） |
| `log` | `0.4.35` | `MIT OR Apache-2.0` | Rust 标准轻量日志 Facade，与 `flexi_logger` 无缝衔接 |
| `sys-locale` | `0.3.2` | `MIT OR Apache-2.0` | 跨平台自动检测 OS 语言（Win/Linux/macOS） |
| `backtrace` | 已锁定 | `MIT OR Apache-2.0` | （生产代码优先直接用标准库 `std::backtrace::Backtrace::force_capture()`，零新增 crate） |

---

## 2. 专题一：双频道更新机制（Stable + Preview）

### 2.1 社区标杆实践（Tauri Updater / Velopack / Zed / VS Code）

- 成熟开源桌面应用普遍避免在客户端直调 GitHub REST API（匿名限流 60 次/小时且缺少内嵌 SHA-256），而是采用**静态 JSON 清单 + HTTPS + SHA-256/签名校验**。
- **社区关键避坑（GitHub `/releases/latest/download/` 陷阱）**：
  - GitHub 的永久重定向 URL `https://github.com/<owner>/<repo>/releases/latest/download/latest.json` **硬编码仅解析最新的非预发布（`prerelease: false`）Release**。
  - 若项目发布预发布版本（如 `v0.2.0-preview.1`，标记 `prerelease: true`），`/releases/latest/download/` **不会指向该预发布 Release**，导致试图从 `/latest/` 读取预览版清单的客户端完全失效。
  - 同时，GitHub Releases 背后的 Fastly CDN 对覆写同名资产存在约 5–10 分钟边缘缓存，属于预期延迟。

### 2.2 RookieView 采纳方案（零后端运维 + 向下兼容 v1）

1. **固定滚动锚点托管 `channels.json`（Schema v2）**：
   - 推荐默认锚点：GitHub 专用固定 Tag `https://github.com/<owner>/RookieView/releases/download/update-manifest/channels.json`（或 GitHub Pages `https://<owner>.github.io/RookieView/channels.json`），同时在 `config.json` 支持 `update_manifest_url` 自定义镜像覆盖。
   - 每次发布 Stable（如 `v0.1.0`）时，发版流水线同时更新该 Release 下的 `latest.json`（保持 Schema v1 兼容）并刷新 `channels.json` 的 `channels.stable` 节点；发布 Preview（如 `v0.2.0-preview.1`）时，仅刷新 `channels.json` 的 `channels.preview` 节点。
2. **频道比较与防降级铁律**：
   - `UpdateChannel::Stable`（默认）：仅比较 `channels.stable.version > local_version`。
   - `UpdateChannel::Preview`：取 `stable` 与 `preview` 中 SemVer 更高者与 `local_version` 比较；**严格禁止向运行 `0.2.0-preview.1` 的用户提示“更新”到更低版本的 `0.1.0`（永不降级）**。
3. **防打扰护栏**：
   - 启动延迟 3s + **24 小时冷却节流**（持久化 `last_update_check_unix_secs`），手动点击「检查更新」绕过冷却并显式反馈 `UpToDate` / `Available` / `Unavailable`；
   - 支持 `skipped_version`（点击「跳过此版本」后写入 `config.json`，直至出现更高版本才再次提示）。

---

## 3. 专题二：本地日志与崩溃采集系统

### 3.1 社区方案对比（零 `tokio` 桌面 GUI 场景）

| 候选方案 | 大小轮转 | 自动删旧文件 | Panic 尾部可靠性 | 依赖体积与 `tokio` | 结论 |
| :--- | :---: | :---: | :---: | :--- | :---: |
| `tracing-subscriber` + `tracing-appender` | ❌ 仅时间轮转 | ❌ 需手写清理线程 | ⚠️ 异步 `WorkerGuard` 需防崩溃丢尾 | 偏重（服务/异步向） | 不选 |
| **`log` (已有) + `flexi_logger`** | ✅ 原生按字节轮转 | ✅ 原生 `KeepLogFiles(N)` | ✅ 同步直写/立即刷盘 | 轻、`MIT OR Apache-2.0`、零 `tokio` | **采纳** |
| 纯手写 `BufWriter` | 手动实现 | 手动实现 | 可控 | 零依赖，但易在并发写/锁/轮转边界出 bug | 不选 |

### 3.2 跨平台日志目录规范（Windows Known Folders & Linux XDG）

社区与 Freedesktop.org XDG 规范对桌面日志目录已形成清晰共识：
- **Windows 安装版**：`%LOCALAPPDATA%\RookieView\logs\` —— 明确置于 **Local** 而非 Roaming（`%APPDATA%`），避免日志随域账户/OneDrive 漫游同步。
- **Linux 安装版**：`$XDG_STATE_HOME/rookieview/logs/`（未设置时回落 `~/.local/state/rookieview/logs/`，对应 `dirs::state_dir()`）—— 遵循 XDG Base Directory Spec：**日志属于跨启动保留的运行态记录（State），而非可随时清空的临时缓存（`XDG_CACHE_HOME`）**。
- **绿色便携版（`portable.flag`）**：`<exe_dir>/data/logs/` —— 完全自包含，不写用户目录。

### 3.3 崩溃捕获与隐私脱敏红线

1. **Panic Hook 独立落盘**：`std::panic::set_hook` 捕获未预期 panic，使用标准库 `std::backtrace::Backtrace::force_capture()` 写出独立文件 `crash-YYYYMMDD-HHMMSS.log`（保留最近 10 份），内容包含：应用版本、便携/安装模式、OS/架构、GPU 后端、线程名、panic 位置与 payload、Backtrace。
2. **隐私脱敏铁律**：桌面看图软件高频打开用户私人图片，**默认日志级别（`INFO`）严禁记录图片绝对路径与原始文件名**，仅记录扩展名（如 `<redacted>.jpg`）、像素尺寸、格式族与 `ImageError` 分类；仅在用户显式传入 `--debug-log` 或开启诊断配置时记录完整路径，并输出隐私提醒横幅。
3. **第三方解码 `catch_unwind` 边界不变**：`rv-image` 内部已拦截坏图导致的解码器 panic，按可恢复错误 `WARN` 记入常规日志，**不触发**应用级崩溃文件。

---

## 4. 专题三：专业化多语言（i18n）管理

### 4.1 社区方案对比（Rust GUI + 开源社区本地化）

| 方案 | 代表组件 | 许可证 | 社区 TMS 生态（Weblate / Crowdin） | 综合评估 |
| :--- | :--- | :--- | :---: | :--- |
| **Mozilla Fluent 轻量直连 *(采纳)*** | `fluent-bundle 0.16` + `unic-langid 0.9` + `sys-locale 0.3.2` + `include_str!` | 全 `MIT OR Apache-2.0` | ⭐⭐⭐⭐⭐（Weblate 原生支持 Fluent AST 与变量检查） | **最优**：零 proc-macro 编译开销、复数/插值专业、编译期单文件打包、可直接用 `fluent-syntax` 写 `cargo test` AST 校验 |
| `i18n-embed` + `i18n-embed-fl` + `rust-embed` | COSMIC Desktop 常用 | `MIT` | ⭐⭐⭐⭐⭐ | 成熟，但引入整套 `rust-embed` + proc-macro 链，对当前 ~160 条 UI 文案略重 |
| 扁平 JSON/TOML + 自研宏 | `rust-i18n` 等 | `MIT` | ⭐⭐⭐ | 早期快，但扩展俄语/波兰语/阿拉伯语复杂复数与性别语法时缺乏专业表达力 |
| GNU Gettext (`.po/.mo`) | `gettext-rs` | `MIT` / LGPL 风险（C 链） | ⭐⭐⭐⭐ | Windows MSVC 构建依赖外部 gettext 工具链，体验不如纯 Rust Fluent |

### 4.2 社区实证 2 条核心避坑

1. **GPUI / 自绘引擎必须关闭 Unicode Bidi 隔离符**：
   - Mozilla Fluent 默认在每个变量插值前后包裹 `\u{2068}`（FSI）与 `\u{2069}`（PDI）。在 Iced/egui/GPUI 等自绘桌面渲染器中极易渲染出豆腐块 `□` 或异常空白宽度。
   - **强制规范**：构造 `FluentBundle` 后**必须调用 `bundle.set_use_isolating(false)`**，并写入单元测试防止回归。
2. **零外部工具的 CI 翻译门禁（`cargo test` 内置 FTL AST 契约测试）**：
   - 借助 `fluent-bundle` 自带的 `fluent-syntax` 解析器，在 `crates/rv-ui/tests/i18n_contracts.rs` 中编写纯单测：
     - 解析 `locales/*/main.ftl` 全部文件，断言 **0 语法错误**；
     - 以 `locales/en/main.ftl` 为唯一权威源（SSOT），断言 `zh-CN` 及所有已注册语言 **无缺失键、无多余僵尸键**（未来接入社区半成品语言时，可按白名单区分为“完整核心语言（CI 严苛失败）”与“社区孵化语言（允许回退 `en`，但严禁语法错与变量名不匹配）”）；
     - 断言每个消息引用的变量名（如 `$version`, `$count`, `$name`）与 `en` **100% 一致**。
   - 未来对接 Weblate / Crowdin 时，配置「未翻译条目留空不导出英文副本」，既确保运行时自动回退英文，又保留准确的翻译进度统计。

---

## 5. 专题四：Windows Inno Setup 6 安装目录与卸载规范

### 5.1 目录分层（业界现代桌面标准：VS Code / Obsidian / Discord 模式）

| 形态 | 程序可执行目录 | 用户配置与书签 | 缓存与日志 | 权限要求 |
| :--- | :--- | :--- | :--- | :--- |
| **Windows 安装版（默认 Per-User）** | `%LOCALAPPDATA%\Programs\RookieView\` | `%APPDATA%\RookieView\` | `%LOCALAPPDATA%\RookieView\{cache,logs}\` | **免 UAC** |
| **Windows 安装版（可选 Per-Machine）** | `C:\Program Files\RookieView\` | `%APPDATA%\RookieView\`（按各用户隔离） | `%LOCALAPPDATA%\RookieView\{cache,logs}\` | 管理员 |
| **Windows 绿色便携版（`.zip` + `portable.flag`）** | 任意解压目录 | `<exe_dir>\data\` | `<exe_dir>\data\{cache,logs}\` | **免安装/免 UAC** |
| **Linux 用户安装版（`install-user.sh`）** | `~/.local/bin/rookieview` | `$XDG_CONFIG_HOME/rookieview` / `$XDG_DATA_HOME/rookieview` | `$XDG_CACHE_HOME/rookieview` / `$XDG_STATE_HOME/rookieview/logs` | **免 root** |

### 5.2 Inno Setup 6 社区实证 3 条必避暗坑

1. **`ChineseSimplified.isl` 不在 Inno Setup 6 官方安装包内**：
   - 官方安装器（含 GitHub Actions `windows-latest` runner）仅随包附带约 20+ 官方语言，**不含简体中文**。若在 `.iss` 写 `compiler:Languages\ChineseSimplified.isl`，本地和 CI 均会编译失败。
   - **标准解**：随仓库托管 `installer/windows/languages/ChineseSimplified.isl`（取自 Inno Setup 官方社区译文归档，核验其宽松许可并登记于 `THIRD_PARTY_NOTICES.md`），`.iss` 使用相对路径 `MessagesFile: "languages\ChineseSimplified.isl"`。
2. **卸载询问用户数据必须用 `SuppressibleMsgBox`**：
   - 在 `InitializeUninstall()` 中必须使用 `SuppressibleMsgBox(CustomMessage('DeleteUserDataPrompt'), mbConfirmation, MB_YESNO, IDNO)`，**禁止使用普通 `MsgBox`**——确保 `/VERYSILENT /SUPPRESSMSGBOXES` 自动化卸载不卡死且默认安全保留用户配置（`IDNO`）。
   - `CurUninstallStepChanged(usPostUninstall)` 仅精确删除 `{userappdata}\RookieView` 与 `{localappdata}\RookieView`，**绝不对 `{app}` 使用通配符 `[UninstallDelete]`**，防止误删用户自行存放在安装目录的文件。
3. **脚本编码与本地化文案隔离**：
   - 所有中文/英文提示统一放在 `[CustomMessages]`，禁止把非 ASCII 中文写死在 `[Code]` Pascal 脚本里；
   - `installer/windows/rookieview.iss` 必须显式保存为 **UTF-8 with BOM**，否则 Inno Setup 6 编译器会将中文字符按系统 ANSI 代码页错解为乱码。
