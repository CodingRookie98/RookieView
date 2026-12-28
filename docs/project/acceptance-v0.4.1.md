# RookieView v0.4.1 验收记录

> **状态**：RELEASED-CANDIDATE（本地全量门禁 + R1/R2 独立红队终审 + Windows CUA + WSL2 K1/K3 全部通过；正在合并、推送、打 tag `v0.4.1` 并触发 GitHub Release，待 CI/Release 运行完毕后回填最终 Run ID 与发布产物 SHA-256）。
> **版本类型**：PATCH（纯缺陷修复 / 安全 / 性能加固，严格对齐 [ADR-0001](./decisions/0001-version-numbering.md) 与 [roadmap.md](./roadmap.md) 方案 A）。
> **基线与分支**：基于 `main @ adfc33e`（`v0.4.0` 发布收尾提交）切出 `fix/v0.4.1`，代码 HEAD `21ce932`，发布准备提交在本分支完成后合并至 `main` 并打 annotated tag `v0.4.1`。

---

## 1. 交付范围与提交清单

| 提交 | 事项 | 主要改动 | 结论 |
| :--- | :--- | :--- | :---: |
| `51156ed` | **BL-079** 重命名健壮性加固 | `rv-core/src/rename.rs` Unicode 校验 `CONIN$`/`CONOUT$`/`COM1-9`/`LPT1-9`/`COM¹⁻³`/`LPT¹⁻³`；`rv-app/src/platform/shell_ops.rs` 128-bit `ring::rand::SystemRandom` + `rename_no_clobber` 两步仅大小写改名（8 次重试）；`rv-ui/src/rename_flow.rs` + `dialogs/rename.rs` + 中英 FTL 非阻断扩展名变更警告；新增 `v041_bl079_rename.rs` | **PASS** |
| `4ce8e63` | **BL-078** 流式异步捕获与内存预算护栏 | `rv-ui/src/capture.rs` + `capture_primary.rs` 移除整图 `Vec<[f32; 4]>`，`None` 走 O(1) 流式，`Soften`/`SoftenAndSharpen` 改用 `<= 5` 行 `RollingRowRing`（与 `v0.4.0` 逐位一致），增加 `50 MP / 200 MB` 预算护栏；`shell_capture.rs` + `shell_daily_ops.rs` 卸载至 `background_executor()` 并保留直通 Alpha；新增 `v041_bl078_capture.rs` | **PASS** |
| `d5773d7` | **BL-080** 窄窗顶/底栏溢出折叠菜单 | `rv-ui/src/chrome/menubar.rs`（`>= 900px` 不变）与 `hover_bar.rs`（`>= 680px` 不变）新增 `...` 溢出菜单、画布非阻断点击关闭、`Esc`/热键与悬停宽限联动，复用既有双语 FTL 键；新增 `v041_bl080_narrow_chrome.rs` | **PASS** |
| `378dc60` | **T-7** 行数预算拆分（闭环 `t4`） | `capture.rs`（892→574）拆出 `capture_filter.rs`（336）；`menubar.rs`（730→507）拆出 `menubar_overflow.rs`（241）；`chrome/mod.rs` +1 行；未放宽 `widgets/mod.rs` 或 `v030_t5_meta_i18n.rs` 守卫断言 | **PASS** |
| `21ce932` | **T-9** R1 红队发现修复（F1–F5 + F6/F10） | F1 溢出菜单层级置于 `render_context_menu` 之前并隐藏打开时的 `slideshow_badge`；F2 回滚失败 `log::error!` + 错误透传滞留暂存路径；F3 `clipboard_copy_gen: Arc<AtomicU64>` 代次守卫；F4 `64 MiB` 行环预算 + `Vec::try_reserve_exact`；F5 `< 290px` 断点与 `MENU_W_HDR=78.0`；F6 `PermissionDenied`/`NotFound` 直传；F10 源图预算前置与 NaN f16 alpha 判透明 | **PASS** |
| *release-prep* | `v0.4.1` 版本与文档封装 | `Cargo.toml` / `Cargo.lock`（仅 6 个 workspace crate）/ `installer/windows/rookieview.iss` / `release-notes/v0.4.1.json` / `host_adapters.rs` / `test_generate_latest_json.py` / `CHANGELOG.md` / `README*.md` / `docs/**` | *Pending CI* |

---

## 2. 验证证据汇总

### 2.1 Windows Tier-0 全量门禁（`HEAD 21ce932`，NASM `2.16.03`）

- `scripts/ci/local-check.ps1`：**Exit 0**（`fmt` OK；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` OK，`crates/` 0 警告；`81` 个测试二进制 **787 passed / 0 failed / 3 ignored** + `6` doc suites 0/0/0；`cargo build --release -p rv-app --locked` OK）。
- `cargo deny --locked check`：**Exit 0**（仅既有 `RUSTSEC-2026-0724` 临时豁免提示，跟踪见 `BL-082`）。
- `cargo audit --ignore RUSTSEC-2026-0724`：**Exit 0**（5 条允许的 `unmaintained` 警告）。
- `python -m unittest scripts/release/test_generate_latest_json.py`：**Exit 0**（20/20 OK）。
- 生产 Rust 卫生审计：17 个修改的 `src/*.rs` 新增行 **0 命中**（零 `.unwrap()` / `.expect()` / `#[allow(` / `clippy::` / `unsafe` / 调试宏）。

### 2.2 独立只读红队终审（R1 → R2）

- **R1（`t5`）**：裁决 `needs_revision`（0 blocker / 1 high / 4 medium / 6 low），精准拦截 F1–F5 及 F6/F10。
- **R2（`t10`，针对 `21ce932`）**：裁决 **`verdict=pass`**（0 blocker / 0 high / 0 medium 遗留；F1–F5 与 F6/F10 全部核验关闭）。

### 2.3 Windows CUA 实机视觉与交互复验（Tier 1，便携隔离目录）

- 证据目录：`qa-cua/runs/2026-12-28-v041-cua/`（`report.md` + 36 张截图，`.gitignore` 本地保留）。
- **结论：3/3 PASS / 0 FAIL / 0 BLOCKED**
  - **BL-080 / F1 / F5**：`< 290px` 断点实测（150% DPI 下请求 240 逻辑宽对应 364 外框物理宽，`Pin`/`置顶` 折入 `...`）、`320/360/560px` 中英文顶/底栏溢出折叠清晰无裁切、`rv-menu-overflow-menu` 位于绿色更新横幅之上并真实点击展开图像面板、底栏溢出菜单 `Esc` 关闭不误退、拉宽恢复正常。
  - **BL-079**：`CONIN$.png` / `CONOUT$` / `COM1.txt` / `LPT¹` 均红字拦截禁用确认；扩展名变更蓝字非阻断警告允许提交；`02_case_test.png → 02_CASE_TEST.png` 纯大小写改名成功且零残留 `*.tmp`。
  - **BL-078**（预设 `SoftenAndSharpen`）：`800×600` RGBA 与 `4000×3000`（12MP）下 `Ctrl+C` / `Ctrl+Alt+S` 响应流畅（`saved_visible*.png` 为 `Format32bppArgb`）；`8000×6500`（52MP > 50MP）优雅拦截无崩溃/OOM。
- 未测细节：仅使用 SDR PNG，未触发激活态 `HDR（开）` 标签实机显示。

### 2.4 WSL2 `ubuntu_dev` K1 & K3 复验（`HEAD 21ce932`，原生 ext4）

- 证据目录：`qa-cua/runs/2026-12-28-v041-linux/`（`k1-report.md` + `k3-report.md` + 窗口截图）。
- **K1 全量无头门禁：PASS** — `fmt` / `clippy -D warnings` / `cargo test --workspace --locked`（**783 passed / 0 failed / 3 ignored**）/ `cargo build --release -p rv-app --locked` / `python3 unittest`（20/20）全部 Exit 0；`shell_ops.rs` 零 Windows 专属导入泄漏。
- **K3 WSLg GUI 冒烟：PASS** — Wayland 窗口正常映射、透明通道棋盘格正常、翻页 / `Ctrl+滚轮`（295%）/ 双击最大化 / `Esc` 退出 `exitCode=0`、中英文渲染清晰零豆腐块（`fonts-noto-cjk`）、默认日志 **0 路径泄露**（11 处 `<redacted>`）且未意外创建 `cache_dir`。
- 环境与 Harness 边界：`msrdc` RAIL 合成鼠标点击未触发标签页/右键点击（`Open Logs Folder` 底层 `xdg-open` 经 `Ctrl+Enter` 与直调验证）；WSL2 未注册 `inode/directory` 故 `xdg-open` 回退 Edge（已清理）；新发现微小 Linux 项（`xdg-open` 子进程未 reap 暂存 `<defunct>`）已登记至 `BL-083`。

---

## 3. 延后低危备注与架构约束

- **F7 [low]**：`shell_ops.rs:484` 回退令牌同线程两次 `RandomState::new()`（主路径已用 `ring::rand::SystemRandom`）。
- **F8 [low]**：`shell_delete.rs:123` 直接调用 `CloseOverlays` 而非 `close_overflow_menus`（该文件为 `5a3b8cc` 起未改动的既有 711 行，`< 750`，登记为 `v0.4.1` 基线豁免）。
- **F9 [low]**：溢出菜单打开时点击兄弟工具栏按钮未自动收起（可选 UX 润色）。
- **F11 [low]**：`shell_ops.rs` 总计 1089 行（783 生产 + 306 单测，略超 1000 行软规范）。
- **架构约束**：`shell_daily_ops.rs:45` 因 `ViewerShell` 内 `presenter` 为 `!Send`，GPU 回读与 HDR Monitor ICC 仍须在 UI 线程触发（已由 `clipboard_copy_gen` 保护）。
- **新增 Backlog**：`BL-083`（Linux `xdg-open` 子进程未 reap）。

---

## 4. CI / Release 运行与发布产物哈希（发布后回填）

- **Merge Commit / Tag**：*待推送后回填*
- **GitHub Actions CI / Release Runs**：*待运行完成后回填*
- **Published Assets SHA-256**：*待 Release 生成后回填*

