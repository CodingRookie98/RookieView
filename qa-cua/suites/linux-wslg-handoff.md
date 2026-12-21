# CUA / 移植交接剧本：Linux 侧（WSL2 `ubuntu_dev` + WSLg）验收、允许自修边界与回传协议

> **适用角色**：在本地 WSL2 发行版 **`ubuntu_dev`** 中工作的 Linux 侧移植/验收智能体。
> **协作模式**：Windows 侧智能体完成关键里程碑后，由用户通知并派发本交接包至 WSL2 Linux 侧智能体；Linux 侧完成验收，**如遇 Linux 专属问题可在 §3 允许范围内自行修复**，最终向 Windows 侧交回「验收报告 + 修复与验收范围声明」。

---

## 1. 什么时候触发本交接（Windows 侧何时提醒用户）

Windows 侧主智能体在完成以下 **3 个节点** 时，必须主动提示用户派发给 WSL2 Linux 智能体：

| 节点 | 触发场景 | Linux 侧验收深度 | 预计耗时 |
| :---: | :--- | :--- | :---: |
| **节点 1** | **Wave 5A（`V1-14`）依赖与契约锁定后** | 轻量编译冒烟（仅 `K1`：`cargo check/test --locked`） | ~2 min |
| **节点 2** | **Wave 5C（`V1-19`）跨平台基础设施整合完成后** | **完整 Linux 移植、验收与自修窗口（`K1 + K2 + K3`）** | 10–20 min |
| **节点 3** | **Wave 6（`V1-20`）`v0.1.0` 正式封版前** | Tier 3 封版终验（`K1 + K2 + K3` + Linux `cargo metadata` 0 GPL 审计） | 10–15 min |

---

## 2. WSL2 环境准备与操作红线（必读）

1. **严禁在 `<windows-mount>/...` 共享 Windows `target/` 编译**！必须在 WSL2 原生 ext4 文件系统工作（约定唯一目录：`~/workspace/projects/RookieView`）：
   ```bash
   # 首次初始化（如尚未克隆）
   mkdir -p ~/workspace/projects && git clone <win-repo-path> ~/workspace/projects/RookieView
   cd ~/workspace/projects/RookieView && git remote rename origin win

   # 每次接单同步 Windows 最新 main 并切出 Linux 短命分支
   git fetch win main
   git checkout -B fix/linux-v010-port win/main
   ```
2. **确认系统构建包与字体**：
   ```bash
   sudo apt-get update && sudo apt-get install -y --no-install-recommends \
     build-essential pkg-config \
     libxkbcommon-dev libwayland-dev libxcb1-dev libfontconfig1-dev libvulkan-dev \
     xdg-utils fonts-noto-cjk
   ```

---

## 3. Linux 智能体「允许自修 vs 禁止越界」边界

验收过程中若发现 Linux 专属缺陷，Linux 侧智能体**无需每处等待跨系统往返，可直接在 `fix/linux-*` 分支自行修复并复测**，但必须严格遵守以下边界：

### ✅ 允许自行修复的范围
- `#[cfg(not(target_os = "windows"))]` 与 `#[cfg(target_os = "linux")]` 条件分支代码（如 `crates/rv-app/src/platform/paths.rs`、`crates/rv-app/src/main.rs` Linux 钩子、`crates/rv-ui/src/shell_actions.rs` `xdg-open`、`crates/rv-ui/src/chrome/titlebar.rs` 非 Windows 控制栏）；
- `installer/linux/**`（`install-user.sh`、`.desktop`、AppStream metainfo）；
- Linux 平台专属的编译错误、Clippy 告警或 Linux 测试断言修正；
- Linux 字体回退 / WSLg Wayland-X11 兼容性补丁（不破坏 Windows 路径）。

### ❌ 禁止越界修改的范围（一旦触发立刻停手上报，与 Windows 侧协同裁决）
- 严禁修改 `rv-core` 公共契约或 `#[cfg(target_os = "windows")]` 分支逻辑；
- 严禁升级或更改 `Cargo.toml` / `Cargo.lock` 锁定的核心依赖版本，严禁引入 `tokio` 或 GPL 依赖；
- 严禁修改 `installer/windows/**`、`docs/SHA256SUMS.txt` 或删除/弱化跨平台单元测试；
- 严禁直接向 Windows 侧 `main` 强推（仅推送短命分支 `git push win fix/linux-v010-port`，或输出补丁交由 Windows Lead Zero-Trust 复核后合并）。

---

## 4. Linux 专项验收清单（`K1` – `K3`）

| 用例 ID | 检查内容 | 明确 PASS 标准 |
| :--- | :--- | :--- |
| **`K1` 构建与无头门禁** | 在 WSL2 原生 ext4 目录依次运行：<br>1) `cargo fmt --all -- --check`<br>2) `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`<br>3) `cargo test --workspace`<br>4) `cargo build --release -p rv-app --locked`<br>5) （节点 3 必跑）`cargo metadata --format-version 1 --locked --filter-platform x86_64-unknown-linux-gnu` 审计许可 | 全部命令 **Exit Code 0**，0 warnings，0 GPL / 0 `tokio` |
| **`K2` XDG 与安装脚本** | 1) 验证 `installer/linux/install-user.sh --dry-run` 与真实 `--install` / `--uninstall`；<br>2) 安装态启动验证配置/数据/缓存/日志准确落盘于 `$XDG_CONFIG_HOME/rookieview`、`$XDG_DATA_HOME/rookieview`、`$XDG_CACHE_HOME/rookieview`、`$XDG_STATE_HOME/rookieview/logs`；<br>3) 便携态（放空 `portable.flag`）验证全部数据落于 `<exe_dir>/data/` | 脚本完整闭环、卸载无残留、XDG 四目录与便携隔离 100% 符合 `ADR-0006` |
| **`K3` WSLg GUI 冒烟** | 在 WSLg 下启动 `./target/release/rookieview` 打开测试图：<br>1) 正常渲染图像、滚轮翻页、`Ctrl+滚轮` 缩放、双击最大化、`Esc` 退出 `exitCode=0`；<br>2) 切换 `English ↔ 简体中文`，确认中文字体清晰无豆腐块；<br>3) 触发 `Open Logs Folder` / `Reveal`（`xdg-open`）无崩溃，默认日志 0 泄露路径 | 功能全部可用、进程零崩溃零残留（**注：WSLg 虚拟 GPU 帧率不作为 T-06 60fps 否决门禁**） |

---

## 5. 回传给 Windows 侧的标准双清单模板

完成后将报告与关键截图保存至 `<win-repo-path>/qa-cua/runs/<YYYY-MM-DD>-linux-<node>/report.md`（不提交该 `runs/` 产物入 Git），并按以下结构回报给用户 / Windows 侧 Lead：

```markdown
[LINUX WSL2 ACCEPTANCE & FIX HANDOFF]
- Node / Baseline Commit: <节点 1/2/3> @ <win/main short SHA>
- WSL2 Environment: ubuntu_dev (WSL 2 + WSLg), rustc <ver>
- Acceptance Summary: K1=<PASS/FAIL> | K2=<PASS/FAIL/SKIP> | K3=<PASS/FAIL/BLOCKED>
- Self-Fix Performed?: <No | Yes — 详见下方修复与验收范围>

## 1. 验收结果与命令输出
- fmt / clippy / test / build --release Exit Codes & test counts
- XDG 路径实测与 install-user.sh 结果
- WSLg 观察与截图路径（`qa-cua/runs/.../shots/`）

## 2. 修复与验收范围声明（若执行了自修）
- Branch / Commit SHA: `fix/linux-...` @ `<sha>`（已推送至 `win` remote 的短命分支，未碰 `main`）
- Files Changed（精确列表）: <仅限 §3 允许范围>
- Root Cause & Fix Summary: <简述根因与改法>
- Re-verified on Linux: <自修后在 WSL2 重跑的全部命令与结果>
- Required Windows Regression Scope: <明确告诉 Windows Lead 合并后需在 Windows 侧复跑的范围：仅 Tier 0 或 Tier 0 + 某 Tier 1 项>

## 3. 遗留项 / 新增 Backlog
- 若发现超出自修边界的问题或 Linux 远期改进项，列明建议追加至 `docs/project/backlog.md` 的条目。
```
