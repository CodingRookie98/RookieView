# v0.3.1 验收记录（缺陷修复版：BL-070 / BL-071 / BL-066 + BL-073 / BL-072 / BL-074 / BL-069 注释）

> **验收日期**：2026-12-26 · **基线提交**：`91bf516`（已完成 Windows Tier 0、Windows Tier 1 实机 CUA、WSL2 `0.3.1` 复验与独立 R1 红队审查；**尚未创建 git tag、未 push、未触发 GitHub Release**）
> **发布状态**：**待用户确认后打 tag 触发发布**（v0.3.1 版本号、双语发布说明、第三方许可文本/Notices、Backlog 与本文档已全部闭环）。
> **结论摘要**：Windows Tier 0 最终 `local-check.ps1` **exit 0**（76 个 test-result 块 / 0 failed，release 4m33s）与 `cargo deny --locked check` 四项 ok；Windows Tier 1 实机 CUA GUI 点检 **3 PASS / 0 FAIL / 0 BLOCKED**（`CUA-VER-01`、`CUA-BL070-01`、`CUA-BL073-01`）+ 便携实机 `BL-066` 防污染验证 **PASS**；WSL2 `ubuntu_dev` `0.3.1` 最终树增量复验全绿（`wayland`+`x11` 编入、`rv-app` 161/161 PASS、release `--version` = `RookieView 0.3.1`），叠加 `K2`/`K3`（Wayland `xdg_toplevel` + X11 窗口与 Esc 退出）实测通过；独立 R1 红队复核 **PASS（0 P0/P1 阻断）**；3 项低优后续已登记 `BL-075` / `BL-076` / `BL-077`。

---

## 1. 交付范围与版本对齐

| 项 | 修复/对齐内容（生产代码改动均经 T1–T4 完成与 T5 验证、T6 R1 复核） | 状态 |
| :--- | :--- | :---: |
| **BL-070** | 四个懒加载弹窗（FileNavigator / Settings / MetaInfo / Update）统一经 `forward_action_to_parent` + `window.defer` 异步转发非本地动作；`CloseModal` / `ConfirmFileNavJump` / `OpenModal` 经单次 `sync_modal_views` 清理缩略图缓存并立即释放 FileNavigator entity，消除 `view.update` 重入 panic | 已修复，自动化 + Windows Tier 1 CUA 实机 PASS（× / Cancel / Open 跳转均 0 crash） |
| **BL-071** | `crates/rv-app/Cargo.toml` 为 `cfg(target_os = "linux")` 的 `gpui_platform` 启用 `wayland` + `x11`（版本仍锁 `=0.3.0`）；`Cargo.lock` 仅新增 57 个 Linux 传递依赖（0 移除 / 0 现有 crate 版本变更 / 无新增 tokio）；CI/Release apt 与 playbook §1.2 增加 `libxkbcommon-x11-dev`、`libxcb-xkb-dev` | 已修复，WSL2 `0.3.1` 复验 + K3 实测 PASS |
| **BL-066** | `rv-core` 新增 `CliConfigOverrides` 与 `ViewerSession::{config_for_persistence,with_cli_profile_overrides,set_cli_profile_overrides,clear_cli_profile_overrides,has_cli_profile_overrides}`；CLI `--profile` 未编辑的 `input_profile`/`esc_action`/`nav_boundary` 在原样落盘时恢复磁盘基线，显式 Settings 命令仅解除自身掩码；`rv-app` 在主/启动错误/新窗口/回退 session 附属入口前基线；`rv-ui` 三处生产持久化改走 `config_for_persistence()` | 已修复，单测 + Windows 便携实机 `--profile=classic` 防污染 PASS |
| **BL-073** | 新增 generation-guarded 2200ms OSD 自动消退计时器：`Effect::ShowOsd` 与直接写 hint 的命令统一刷新，清空提示/新提示使旧 deadline 失效，渲染时 reconcile；`v031_fix_contracts` 与 `ui_actions` 回归通过 | 已修复，单测 + Windows Tier 1 CUA 实机 PASS（3.5s 后自动消失） |
| **BL-072** | `AppPaths.cache_dir` 保留为预留未来磁盘缓存路径（不创建目录/dummy 文件）；ADR-0006 §5 追加 v0.3.1 修订，安装指南 §2/§3/§5.3 与 verification-policy K2 统一为解码/缩略图/GPU tile 缓存仅内存、运行期不写盘；ADR-0006 §3.1 便携 `cache_dir` 行同步对齐为 `<exe_dir>\data\`（与 `paths.rs:34` 及向后兼容约束一致） | 文档与验收口径已对齐 |
| **BL-074** | `install-user.sh --uninstall` 在 `applications` 无其他 `*.desktop` 时移除 `mimeinfo.cache`（若存在）并安全 `rmdir` 空目录，不再调用 `update-desktop-database` 生成空 `[MIME Cache]` 存根；有其他应用 `.desktop` 时保留共享目录并刷新；`--dry-run` 预览同样动作 | 已修复并 WSL2 K2 验证 |
| **BL-069（注释）** | `crates/rv-render/tests/v030_perf_gate.rs:185` 由 “up to five 20-sample rounds” 改为 “up to four 20-sample rounds”，匹配 `TimingGate::rounds() == 4`；严格 quiet-GPU 门禁保持 `#[ignore]` 并继续在 Backlog 追踪 | 注释已修正，`BL-069` 保持 Open |

- **版本对齐**：`Cargo.toml` `[workspace.package] version = "0.3.1"`；`Cargo.lock` 6 个 `rv-*` 成员均为 `0.3.1`；`installer/windows/rookieview.iss` `#define AppVersion "0.3.1"`；`crates/rv-app/src/host_adapters.rs` 内嵌 `release-notes/v0.3.1.json`（含测试断言版本字面量 `0.3.1`）；`scripts/release/test_generate_latest_json.py` 期望版本字面量 `0.3.1`。第三方 `gpui` / `gpui_platform` 版本锁保持 `=0.3.0` 未动。
- **发布说明**：新增 `release-notes/v0.3.1.json`（`en` / `zh-CN` 双语，`published_at = 2026-12-26T00:00:00Z`），通过 `python scripts/release/generate-latest-json.py --check-release-notes release-notes/v0.3.1.json --version 0.3.1`（exit 0）。
- **第三方许可**：`THIRD_PARTY_LICENSES.txt` 经 `scripts/release/generate-third-party-licenses.py` 重新生成（559 个 crate 版本、311 份去重文本、24 个缓存内无本地许可文件的 crate 标记 `NO-LOCAL-FILE-FOUND`，生成器 exit 0）；`THIRD_PARTY_NOTICES.md` 按真实 `cargo metadata/tree --locked` 重算（Windows 407 / Linux 532 / 全锁文件 733 个第三方 crate；Linux 清单新增 85 行、移除 0 行；0 unspecified / 0 copyleft-only / 0 active tokio）。
- **独立复核（T6 R1）**：`verdict=pass`，**0 个 P0/P1 阻断项**，确认 BL-070/073/066/071/072/074/069 修复无回归；R1 指出的中优发布门禁缺口（新 Linux 依赖未进入许可文本/Notices）已在本轮补齐；R1 提出的 2 项低优后续未在本轮修改 Rust 代码，已登记 `BL-075`（直写/清除 `osd_hint` 绕过 `refresh_osd_dismiss`）与 `BL-076`（多窗口 New Window 与 CLI `--profile` 覆盖掩码边界）。

---

## 2. 最终 Windows Tier 0 门禁（v0.3.1 版本提升后）

| 命令 | Exit | 实测结果 |
| :--- | :---: | :--- |
| `scripts/ci/local-check.ps1`（前置 NASM 2.16.03 到 `PATH`） | 0 | `==> cargo fmt` / `==> cargo clippy` / `==> cargo test` / `==> cargo build` 全部通过；**76 个 `test result:` 块 / 0 failed / 0 `^error` 行**；`Finished release profile [optimized] target(s) in 4m 33s`；末行 `All local CI checks passed.`（日志 `target/t7-local-check.out`，exit 文件 `target/t7-local-check.exit` = `exit=0`） |
| `cargo deny --locked check` | 0 | `advisories ok, bans ok, licenses ok, sources ok`（`target/t7-deny.out`） |
| `python scripts/release/generate-latest-json.py --check-release-notes release-notes/v0.3.1.json --version 0.3.1` | 0 | 双语 0.3.1 发布说明 schema/版本校验通过 |
| `python -m unittest scripts/release/test_generate_latest_json.py` | 0 | `Ran 20 tests ... OK`（包含仓库版本 ↔ 发布说明 ↔ 安装器 ↔ 内嵌路径一致性测试） |
| `python scripts/release/generate-third-party-licenses.py` | 0 | `Wrote THIRD_PARTY_LICENSES.txt (1015726 bytes): 559 crates, 311 unique texts, 24 missing local license files.`；`THIRD_PARTY_NOTICES.md` 同步重算（1153 行 / 137,729 bytes） |
| `target\release\rookieview-cli.exe --version` | 0 | `RookieView 0.3.1`（`rookieview.exe` 为 GUI 子系统，版本以 `rookieview-cli.exe` 与控制台输出为准） |

- 说明：`gpui` / `gpui_platform` 的 workspace 依赖锁仍为 `=0.3.0`（与 `Cargo.lock` 一致），本次仅提升 `rv-*` 工作区版本至 `0.3.1`。

---

## 3. WSL2 `ubuntu_dev` 跨平台验证（T5）

> **证据边界**：K1/K2/K3 在 T5 于原生 ext4 工作区 `~/workspace/projects/RookieView`（独立于 Windows `target/`）执行，当时代码包含 T1–T4 全部修复、版本字符串为 `0.3.0`；T7 之后仅追加版本提升（0.3.1）、双语发布说明、许可/Notices、Backlog 与 ADR 行对齐（无生产逻辑改动），未在 T7 重跑 WSL K1。最终版本提升后的编译/测试由 §2 Windows 门禁覆盖。

| 阶段 | Exit | 实测结果 |
| :--- | :---: | :--- |
| **K1** `cargo fmt --all -- --check` | 0 | 通过 |
| **K1** `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 通过 |
| **K1** `cargo test --workspace --locked` | 0 | 全部 `test result:` 行为 ok / 0 failed |
| **K1** `cargo build --release -p rv-app --locked` | 0 | Linux release 二进制构建成功（含 wayland/x11 后端，53 MB / 55,204,808 bytes） |
| **K2** `installer/linux/install-user.sh --install --bin <release>` | 0 | 全新隔离 XDG 根：安装 `bin/rookieview`（打印 `RookieView 0.3.0`）、`applications/rookieview.desktop`、`metainfo/io.rookieview.RookieView.metainfo.xml`、8 个 hicolor 图标、6 份许可/文档；桌面数据库生成 `mimeinfo.cache`（335 B） |
| **K2** `--uninstall --dry-run` / `--uninstall` | 0 / 0 | dry-run 仅预览 `rm mimeinfo.cache` + `rmdir applications` 且不修改文件；真实卸载后二进制/desktop/metainfo/licenses/8 图标全部移除，`applications/` 与 `mimeinfo.cache` **均不存在**（零空 `[MIME Cache]` 残留），预置的 `config.json` / `bookmarks.json` / `rookieview.log` 完整保留；另有其他应用 `other.desktop` 时保留条目并刷新共享 `mimeinfo.cache`（13 B） |
| **K3（默认 Wayland）** WSLg `WAYLAND_DISPLAY=wayland-0` 启动 release 打开 `docs/assets/demo/03-harbor-at-dusk.jpg` | 143（验证后测试脚本 SIGTERM） | 真实窗口出现：`wl_surface@16` + `xdg_surface@17.get_toplevel(xdg_toplevel@18)`，`set_app_id("io.rookieview.RookieView")`，`set_title("demo › 03-harbor-at-dusk.jpg [3/5] — RookieView 0.3.0")`，`ack_configure(2)`，`set_window_geometry(0,0,1200,800)`，`wl_surface.attach(wl_buffer@59,0,0)` + `damage_buffer` + `commit`（及第二帧 `wl_buffer@61`）；GPU 选择 `llvmpipe` Vulkan 并 `GPU backend initialized: Vulkan`，解码 1600×2400（263.4 ms）；0 个 crash 文件、0 条 panic/ERROR 日志 |
| **K3（强制 X11 回退）** 取消 `WAYLAND_DISPLAY`、`DISPLAY=:0` | 0（Esc 干净退出） | X11 窗口 `0x600001` 标题 `demo › 03-harbor-at-dusk.jpg [3/5] — RookieView 0.3.0`，`WM_CLASS=io.rookieview.RookieView`，1200×800，`WM_STATE Normal`，`WM_PROTOCOLS` 含 `WM_DELETE_WINDOW` / `_NET_WM_SYNC_REQUEST`；`xdotool windowfocus`（focus=6291457）+ XTEST Escape → `app_exit_code=0`，0 crash / 0 panic-ERROR |

**WSLg 环境注意事项（如实披露，不夸大）**：
- WSLg 使用 CPU `llvmpipe` Vulkan，启动较慢（热缓存约 20 s；冷启动/宿主高负载时 19–89 s 才完成映射）；
- Wayland 验证运行在确认首个/后续缓冲提交后由测试脚本以 SIGTERM 结束（exit 143，无 crash/panic）；X11 回退路径通过 Esc 实现了 exit 0 干净退出；
- ImageMagick `import -window` 无法读取 XWayland 窗口（`Resource temporarily unavailable`），故未保存像素截图，K3 证据基于 Wayland 协议轨迹与 X11 窗口属性/几何；WSLg XWM 报告的根坐标系存在 `-32768` 偏移怪异值；
- 仅有良性警告：`fontdb` 无法加载 `/mnt/c/Windows/Fonts/mstmc.ttf`（malformed）、zbus portal `Settings` 属性警告、X11 libEGL DRI3 警告。
- K2/K3 观察：`$XDG_CACHE_HOME` 下仅出现 `mesa_shader_cache/`（GPU 驱动自维护），未创建 `rookieview` 应用缓存目录，符合 BL-072 文档口径。
- 证据日志已复制到 `target/t5-wsl-evidence/`（`k2-run.log`、`k3-wayland-*.log`、`k3-x11-*.log/txt` 等，均为 gitignored 构建目录产物）；WSL 临时目录与证据目录已清理，无残留 `rookieview` 进程。

---

## 4. Backlog、ADR 与文档同步

- `docs/project/backlog.md`：`BL-070`、`BL-071`、`BL-072`、`BL-073`、`BL-074`、`BL-066` 从 Open 移入 Closed 并附修复摘要与实测证据；`BL-069` 更新注释已在 v0.3.1 修正但保持 Open（静默宿主门禁评估保留）；`BL-028` 明确 ③ HDR Settings / 原生 HDR10 仍 Open 并顺延至下一功能版本（未丢弃）；新增 Open 项 `BL-075`、`BL-076`（R1 低优后续）及 `BL-077`（CUA 发现的 What's New 长内容高度溢出无滚动条）。
- `docs/project/decisions/0006-v0.1.0-logging-update-channels-i18n-installer.md`：§5 追加 v0.3.1 修订说明（cache_dir 预留/内存缓存语义 + Linux 卸载清理）；§3.1 便携 `cache_dir` 行对齐为 `<exe_dir>\data\`（与 `paths.rs:34` 和原向后兼容约束一致）。
- `docs/guides/installation-and-data.md`、`docs/project/verification-policy.md`（K2）、`docs/project/engineering-playbook.md`（§1.2 apt 列表）已同步；`.github/workflows/ci.yml` 与 `release.yml` 的 Linux apt 依赖同步。

---

## 5. 未执行项 / 待最终确认（不得视为已验证）

1. **Windows Tier 1 实机复测（已完成，见 §7）与剩余边界** — `CUA-VER-01`、`CUA-BL070-01`（6 项素材 × / Cancel / Open 跳转）、`CUA-BL073-01`（`Ctrl+Shift+I` & `Ctrl+K` 3.5s 后消退）与便携实机 `BL-066` 均已 PASS；3000 项超大目录场景本轮未另行重跑（虚拟滚动逻辑未改动，且 `BL-070` 根因为弹窗转发重入，与目录条目数无关）。
2. **WSL2 `0.3.1` 最终树复验（已完成，见 §7）** — 最终 `0.3.1` 树在 WSL2 原生 ext4 复跑 `cargo tree`（`wayland`+`x11`）、`cargo check --workspace --all-targets --locked`、`cargo test -p rv-app --locked`（161/161 PASS）、`cargo build --release -p rv-app --locked` 与 `./target/release/rookieview --version`（`RookieView 0.3.1`）全部 Exit 0；`K2`/`K3` 实机交互由 T5 同代码树覆盖，未在版本升至 0.3.1 后重复运行。
3. **发布产物打包与发版动作：待用户放行** — 尚未执行 `git push`、`git tag v0.3.1`、本地 `package-win.ps1` / Inno 打包或 GitHub Release 发布流水线。
4. **许可文件缓存缺口** — 生成器报告 24 个 crate 在本地 registry 缓存中无许可文件（旧版 17 个 → 新版 24 个，+7，其中含新解析的 Linux crate），按既有行为在 `THIRD_PARTY_LICENSES.txt` 标记 `NO-LOCAL-FILE-FOUND` 并保留 SPDX 索引，未阻断生成（沿用既往处理口径）。

---

## 7. 封版前追加实测证据（2026-12-26）

### 7.1 Windows Tier 1 实机 CUA 与便携防污染复验（`qa-cua/runs/2026-12-26-v031-tier1-cua/`）
- **被测二进制**：`target/release/rookieview.exe` 隔离便携副本（38,254,592 B，SHA-256 `7eb6090120d025af229bd64c988538c8b5ce30dfa0a94fc2b71a3cf969ad0411`）。
- **`CUA-VER-01`（PASS）**：标题显示 `… — RookieView 0.3.1`，顶部绿色横幅 `Updated to v0.3.1`，点击 `View Changes` 展示 `v0.3.1` 变更内容，按 `Esc` 干净关闭，0 crash；顺带发现长内容在 150% DPI / `1804×1202` 下无滚动条致上下边缘裁切，已记入 `BL-077`。
- **`CUA-BL070-01`（PASS）**：`Enter` 打开 FileNavigator（6 项素材）→ 点击右上角 `×` 关闭（进程存活、0 crash）→ 重开点 `Cancel` 关闭（存活、0 crash）→ 重开选中第 4 项 `04_jpeg_both.jpg` 点 `Open` 跳转渲染成功并关闭弹窗（存活、0 crash）；主智能体已抽检 `02-filenav-open.png`、`03-filenav-closed-x.png` 原图像素。
- **`CUA-BL073-01`（PASS）**：`Ctrl+Shift+I` 后即时截图（+1.374s / +1.209s）清晰显示右上角蓝色 ICC OSD，静置 3.5s 后截图 OSD 完全消失；`Ctrl+K` 后即时截图（+0.572s）显示 `Fix zoom level: On`（且 Zoom 按钮出现蓝点），+4.356s 截图 OSD 完全消失且蓝点保留；主智能体已抽检 `06-osd-icc-immediate.png`、`07-osd-icc-after-3.5s.png` 原图像素。
- **`BL-066` 便携实机防污染（PASS）**：预置 `bandi_view_default` / `exit_app` / `stop_with_hint` / `last_seen_version: "0.3.0"` 并以 `--profile=classic` 启动：+8s 仅更新 `last_seen_version: "0.3.1"`，+12s 后台自动更新检查落盘 `last_update_check_unix_secs`（897 B），但 `input_profile` / `esc_action` / `nav_boundary` / `theme` 均保持原值零污染，0 crash。

### 7.2 WSL2 `ubuntu_dev` 最终 `0.3.1` 树复验（PASS）
- Windows 最终工作树只读同步至 `/home/hui/workspace/projects/RookieView`（校验 `NO_DIFFERENCES`）：
  - `cargo tree -p gpui_platform -e features -i gpui_platform_linux --locked` → **exit 0**（`rv-app v0.3.1` 启用 `wayland` + `x11`）；
  - `cargo check --workspace --all-targets --locked` → **exit 0**（12.94s）；
  - `cargo test -p rv-app --locked` → **exit 0**（**161 passed / 0 failed**）；
  - `cargo build --release -p rv-app --locked` → **exit 0**（3m14s；55,204,096 B，SHA-256 `e23e15e663cd3b88d04771759e3da505c65d16c0beafcbe98bb41ccbc580591f`）；
  - `./target/release/rookieview --version` → **exit 0**（`RookieView 0.3.1`）。

---

## 6. 环境与清理

- Windows 11 宿主：rustc/cargo 1.100.1，cargo-deny 0.22.3，NASM 2.16.03，与既有 `local-check.ps1` 工具链一致；T5/T7 的临时批处理与日志仅位于 gitignored `target/`。
- WSL2 `ubuntu_dev`：原生 ext4 工作区，系统库 `xkbcommon`/`xkbcommon-x11`/`wayland-client`/`fontconfig`/`xcb`/`xkb`/`vulkan` 的 pkg-config 版本均已核验；未在 `/mnt/d` 共享 `target/` 构建。
- 进程与临时目录：WSL 临时脚本/证据根目录与 `/tmp/t5-*` 已清理；`pgrep -a rookieview` 为空；Windows 无残留 `rookieview`/`cargo` 进程。`git diff --check` 对源码/文档/清单无空白问题；重新生成的 `THIRD_PARTY_LICENSES.txt` 中原样保留的上游许可文本自带行尾空白（如 Apache-2.0 / MPL-2.0 原文），生成器按原文输出，未做手工裁剪。
