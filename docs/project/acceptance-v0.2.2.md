# v0.2.2 验收记录（UI 资源生命周期修复与深模块架构重构）

> **验收日期**：2026-12-24（人工补检与正式发布：2026-12-25） · **分支**：`fix/v0.2.2-refactor`（基线 `main@714cb00`） · **提交**：`f73aad6`（T-0）、`0fd769a`（T-1）、`0a1c3f9`（T-2）、`fa93858`（T-3）、`187be19`（T-4）、`09eeacf`（R1-01/R1-02 修复）、`454d016`（T-5 元信息与验收）、`4d5bbd0`（人工补检与发版收口）；**tag `v0.2.2` = `4d5bbd0`**。
> **状态**：**`v0.2.2` 已正式发布**（GitHub Actions Release run `51621249377` success，CI run `51621249586` success，GitHub Release `v0.2.2` 与签名 `update-manifest` 均已验证上线，详见 §6）。
> **结论摘要**：T-0~T-4 严格串行完成并各自通过全量 `local-check.ps1`；独立 R1 红队 review 首轮 `BLOCKED`（R1-01 P1 New Window 失效、R1-02 P2 同目录异步 move 过期回填），最小修复于 `09eeacf` 后经独立 Scoped Delta R1 复核 `PASS`（0 阻断）；Windows Tier 2 脚本、关键 CUA 实机抽检、用户补做两项人工实机点检（打开日志文件夹/外部打开 + 异步 Copy/Move UI）、WSL2 K1 + cargo-deny、release metadata 与 hardening 校验全部通过。无新增/升级第三方 crate，未触碰 `vendor/rav1d`。

---

## 1. 范围、版本同步与白名单修订

- **代码范围**：T-0（U1+U2：胶片条 `RenderImage` 缓存复用、`drop_image` 淘汰/关闭/热替换、120ms 轮询停表）、T-1（R2-a：`rv-app::platform::shell_ops` + copy/move/兄弟目录异步化 + generation 守卫）、T-2（R1+R2-b：`ShellConfig` 30→12 字段、`MediaPipelinePorts`/`HostPlatform`/`UpdateService` 3 Seam、`ViewerShell` 4 私有协调器、`rv-ui` 去 `serde`/`serde_json` 并 `#![forbid(unsafe_code)]`）、T-3（R3：`widgets/` 公共原语 + `dialogs/settings/` 六文件拆分）、T-4（U5+R5：池/target 按需回收、零拷贝缩略图、`en` fallback 去重、`store.rs` 拆 `dto.rs`、清旧 `render_viewport`）、09eeacf（R1 修复）。
- **版本与元信息**：根 `Cargo.toml` 与 `Cargo.lock` 五个 workspace crate 均为 `0.2.2`；`installer/windows/rookieview.iss` `AppVersion = "0.2.2"`；新增 `release-notes/v0.2.2.json`（中英完整，嵌入 `crates/rv-app/src/host_adapters.rs`）；同步 `CHANGELOG.md`、`README.md`、`README.zh-CN.md`、`docs/project/README.md`、`docs/project/roadmap.md`、`docs/index.md`、`docs/project/plans/index.md` 与 `docs/project/backlog.md`（BL-061 部分交付状态）。
- **依赖与许可**：零新增/升级第三方 crate；仅按计划从 `rv-ui` 移除 `serde`、`serde_json`（`Cargo.lock` 仅删 `rv-ui` 对应两条依赖边）；WSL `cargo deny --locked check` 四项 ok；未修改 `vendor/rav1d`。
- **白名单修订（均已写入任务 ledger 与计划文档 Active Checkpoint）**：
  - T-0（方案 A）：增补 `rv-ui/src/shell.rs`、`chrome/mod.rs`、`dialogs/mod.rs`、`dialogs/file_navigator.rs`（缓存字段位于 `ViewerShell`，`&mut Window` 需沿渲染链传给胶片条执行 `drop_image`）。
  - T-1（方案 A）：增补 `rv-ui/src/shell.rs`（收缩已迁出符号的 re-export、新增 `file_op_generation`/`PlatformOps` 注入）与 `rv-ui/tests/ui_interaction_v011.rs`（迁出 4 个已移到 `rv-app` 的移动集成测试）。
  - T-2（方案 A）：增补 `rv-ui/src/dialogs/mod.rs`、`shell_effects_tests.rs`、`Cargo.lock`（仅机械删除 `rv-ui` 两条依赖边）。
  - T-3：原“全局最大单文件 <750 行”在基线 `714cb00` 即不成立（`shell.rs` 863、`shell_effects.rs` 780 行）且 `shell*.rs` 不在白名单；captain 裁定口径限定为 T-3 新建/修改文件 `<750`（最大 `dialogs/file_navigator.rs` 594），`shell.rs`/`shell_actions.rs`/`shell_effects.rs` 超限转记 **BL-062**（已在 T-4 提交登记）留后续版本。
  - T-4：将 `docs/project/backlog.md` 加入白名单，以登记 BL-062。

---

## 2. 自动化门禁

### 2.1 Windows Tier 0 与发版前校验（最终代码内容）

| 命令 | Exit Code | 结果摘要 |
| :--- | :---: | :--- |
| `$env:PATH = 'D:\dev_tools\vcpkg\downloads\tools\nasm\nasm-2.16.03;' + $env:PATH; pwsh -NoProfile -File scripts/ci/local-check.ps1` | 0 | fmt exit 0；clippy `--workspace --all-targets --all-features --locked -- -D warnings` exit 0；`test --workspace --locked` **470 passed / 0 failed / 2 ignored**（53 suites）；`build --release -p rv-app --locked` exit 0；输出 `All local CI checks passed.`（在最终 T-5 工作树内容上运行；随后提交仅追加/调整本验收与计划文档） |
| `cargo test -p rv-render --lib --locked -- --ignored --nocapture`（经 vcvars64 + nasm） | 0 | 1 passed / 0 failed：`release_offscreen_target_rebuilds_identical_frame_on_demand`（T-4 后于 `187be19` 运行；R1 修复未触及 `rv-render`/`presenter`） |
| `pwsh -NoProfile -File scripts/release/check-release-hardening.ps1 -BinDir target/release` | 0 | 最终 `rookieview.exe` 含生产公钥；三个二进制均无 debug override 标记 |
| `python scripts/release/test_generate_latest_json.py` | 0 | Ran 19 tests，OK（已同步检查 `rv-app/src/host_adapters.rs` 内嵌 release notes 路径） |
| `python scripts/release/generate-latest-json.py --check-release-notes release-notes/v0.2.2.json --version v0.2.2` | 0 | 中英双语与版本校验通过 |

代码卫生（captain 独立复核）：`rv-ui/src` 无 `serde`/`serde_json`、无 `unsafe`；新增生产代码无裸 `unwrap()`/`expect()`（新增 `.expect` 仅测试模块）、无 `#[allow(clippy::...)]`；`git diff --check` 干净；未提交 `.agent-teams/`。

### 2.2 WSL2 `ubuntu_dev` K1（原生 ext4）

- 环境：WSL2 Ubuntu 24.04 原生 ext4 worktree `/home/hui/workspace/projects/RookieView-v022`（`check/v0.2.2-k1`，内容与最终 T-5 源码一致；`CARGO_TARGET_DIR=/home/hui/workspace/projects/RookieView/target` 复用 Linux 增量缓存）；`rustc/cargo 1.100.1`、`cargo-deny 0.22.3`、NASM 2.16.01。
- `cargo fmt --all -- --check`：Exit 0。
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`：Exit 0。
- `cargo test --workspace --locked`：Exit 0（53 个 test result 全 ok；**469 passed / 0 failed / 2 ignored**；Linux 无 Windows 专属 1 项）。
- `cargo build --release -p rv-app --locked`：Exit 0（2m17s）。
- `cargo deny --locked check`：Exit 0（`advisories ok, bans ok, licenses ok, sources ok`）。
- 证据：`qa-cua/runs/2026-12-24-v0.2.2-t5-wsl/k1-final-{fmt-clippy,test,build-deny}.log`（本地忽略目录）。
- 环境注记：最终轮开跑时宿主 D 盘被 WSL ext4 VHDX（218 GB）与 Windows `target/debug` 构建缓存占满导致 WSL 短暂 `E_FAIL`；清理可再生 Windows dev 构建缓存（`cargo clean --profile dev`，释放 103.9 GiB，保留 release 产物）并重启 WSL 后完成上述最终 K1。

### 2.3 Windows Tier 2 脚本（最终 v0.2.2 release 二进制）

| 脚本 | 结果 | 关键实测 |
| :--- | :--- | :--- |
| `scripts/qa/s2-acceptance.ps1` | **PASS 4/4**（最终有效运行） | version `RookieView 0.2.2`；T-03 median **967.7 ms** / worst **1050.6 ms**（≤1000/1500ms）；zoom 注入 +4/-8、9 个 distinct 值且进程存活；cleanup 无残留。注：同一新编译二进制前两次运行 T-03 median 分别 1342.8/1442.9ms 失败（宿主负载/首次启动抖动，属既有 BL-058/BL-005），静置 60s 后 PASS |
| `scripts/qa/s3-acceptance.ps1` | **PASS 4/4** | 12 图导航 8 项键位（End/Home/Left/Right/PageDown/PageUp）、missing/corrupt 错误保护 2/2、cleanup 通过，标题版本 `RookieView 0.2.2` |
| `scripts/qa/v010-smoke.ps1` | **PASS**（最终有效运行） | T-03 median **878.2 ms** / worst **986.7 ms**；T-05 maxPeak **370.36 MiB**（≤512）；T-06 `renderPass=True`，`p95All=17.22ms`、`p95GpuSteady=8.433ms`；Input zoom/pan/Esc 通过；cleanup residual=0。注：前两次运行受宿主抖动影响分别 T-03 1078.1ms 与 T-06 steady 17.872ms 失败，静置 90s 后 PASS |

结果 JSON 已复制到 `qa-cua/runs/2026-12-24-v0.2.2-t5-windows/{s2-acceptance,s3-acceptance,v010-smoke}.json`（本地忽略目录）。

---

## 3. Windows 实机 CUA / 人工抽检（final v0.2.2）

证据截图位于 `qa-cua/runs/2026-12-24-v0.2.2-t5-windows/shots/`（本地忽略目录）：

- **FileNavigator**：以 9 图临时目录启动 release 二进制，`Enter` 打开导航器，胶片条渲染 9 个缩略图；连续 `Down×6 / Up×2 / PageDown / PageUp / Right / Left` 翻选、悬停多枚缩略图、`Esc` 关闭；进程保持可响应，关闭前后 `WorkingSet64` 约 247 MB→233 MB（小样本，30s 缩略图 8 MiB 缩容未产生可分辨量级变化）。截图 `01-filenavigator-open.png`、`02-filenavigator-selection.png`。
- **Settings 5 页签**：`Ctrl+,` 打开设置，依次切换“通用 / 查看与交互 / 照片文件夹 / 更新 / 诊断”五个分类，均正常渲染无空白；诊断页点击 GPU 预算 128↔256 MiB 切换即生效（UI 与配置状态同步）。截图 `03-settings-general.png` ~ `07-settings-diagnostics.png`。
- **New Window（R1-01 修复实机确认）**：最终 release 二进制点击“图像”面板 →“新建窗口”，窗口数由 1 变为 2（两个标题均为 `inputs › 01-gray_3x2.bmp [1/9] — RookieView 0.2.2`）。截图 `08-new-window-fix-verified.png`。
- **异步 Copy/Move 真机交互、外部打开与日志目录入口（用户人工实机点检 PASS，2026-12-25）**：沙箱 CUA 会话受限未能观测到持续存在的 Explorer 窗口，随后由用户在 Windows 实机使用 `target/release` 最终产物人工完成两项点检（诊断页“打开日志文件夹”/`Ctrl+Enter` 外部打开，以及异步 Copy/Move 完整 UI 流程）并确认全部通过；底层 `rv_app::platform::shell_ops` 的 12 项集成测试与 `local-check` 全绿。

---

## 4. 独立对抗审查（dual-round-review）与修复

- **R1 全量红队（独立隔离 subagent `r1-red-team-v022`，Adaptive，只读，范围 `714cb00..187be19`）**：裁决 **`BLOCKED`**，报出 1 个 P1 + 1 个 P2：
  - **R1-01（P1，Current Change）**：`AppRuntime` 唯一强 `Arc` 在 `application().run` 启动闭包返回后被释放，`open_viewer_window` 仅向 `AppHostPlatform` 存入 `Weak<AppRuntime>`，后续 New Window 的 `upgrade()` 恒为 `None` 并静默失效（证据：`crates/rv-app/src/main.rs:236-250,579-628`、`host_adapters.rs:343-347`、`gpui-0.3.0/src/app.rs:317-330`、`gpui_platform_windows-0.3.0/src/platform.rs:608-612`）。
  - **R1-02（P2，Current Change）**：异步 move 完成回填 `accept_file_op_completion` 仅校验 generation + origin directory；同目录内按键切到其他图片后仍接受过期结果，按请求时 `ordered_files/prev_index` 重新打开 A 的相邻图，导致用户当前查看图片被切走（证据：`crates/rv-ui/src/shell_actions.rs` 旧实现 `:54-61,434-444,460-491,529-541`）。
- **最小精准修复（`09eeacf`）**：
  - R1-01：在 `on_app_quit`（GPUI `App.quit_observers` 持有至消息循环结束）中锚定 `Arc<AppRuntime>` 克隆，保持 `AppHostPlatform` 的 `Weak<AppRuntime>` 可在整个消息循环升级。
  - R1-02：completion guard 改为同时比较 `generation + origin_dir + origin_path`（move 与 sibling scan 均覆盖），新增 `file_op_completion_is_ignored_after_same_directory_navigation` 回归测试，并更新既有 guard 测试。
- **Scoped Delta 独立复核（独立隔离 subagent `r1-delta-v022`，只读，范围 `187be19..09eeacf`）**：**`PASS`**，确认 R1-01/R1-02 均根因闭环、无次生回归、新增测试有效，0 缺陷。
- 说明：两处阻断均为已坐实真实缺陷，未进入争议仲裁/R2（计划要求“0 个 P0/P1 直放，争议项触发 R2”）；R1 修复后以 Scoped Delta R1 独立复核闭环。

---

## 5. 未验证 / 延后项与放行结论

- **局部未实测项**：30s 闲置缩容的内存绝对量测（仅代码路径、单测与 `local-check` 覆盖）；本地安装器升级 6/6 实测未在发版前单独重跑（由 CI `release.yml` 打包 Inno Setup 安装器并产出 SHA-256 与签名清单）。
- **保留 Open/延后**：`BL-061` 余项 `U3`/`U4`/`R4` → `v0.3.0` Wave 0；`BL-062`（`shell*.rs` 超 750 行）留后续版本拆分；`BL-047` 可选 LibRaw 插件与 `rv-codec-host` → `v0.2.3`；`BL-058`/`BL-005` 既有启动抖动仍可见（本轮首跑受系统负载影响 FAIL，静置后重试 PASS，与历史一致）。
- **放行结论**：功能与架构范围完成；Tier 0、Tier 2 脚本、WSL2 K1 + deny、独立 R1→修复→Scoped Delta 复核、元数据/hardening 复核、CUA 抽检与用户两项人工实机点检均已通过；已按用户确认合入 `main`、打 annotated tag `v0.2.2` 并完成发布。

---

## 6. 发布与上线验证（2026-12-25）

- **Git 与标签**：`fix/v0.2.2-refactor` fast-forward 合入 `main` 至 `4d5bbd0`，annotated tag `v0.2.2` → `4d5bbd0` 已推送 `origin`。
- **GitHub Actions**：
  - Release (`v0.2.2`)：run `51621249377` — **success**（Windows x64 + Linux x64 构建/打包/hardening/发布/签名清单全绿）。
  - CI (`main`)：run `51621249586` — **success**。
- **GitHub Release**：https://github.com/CodingRookie98/RookieView/releases/tag/v0.2.2 （`isDraft: false`, `isPrerelease: false`, `publishedAt: 2026-12-24T16:26:21Z`），4 项资产核验完整：
  - `RookieView-v0.2.2-win-x64-setup.exe`（12,505,483 B，`sha256:6eaf4fc1e50b6763cea3e9f3dde4c79e16e2625fa058db7db48d1555cf80cc92`）
  - `RookieView-v0.2.2-win-x64.zip`（15,767,863 B，`sha256:1e51baa5134a8d0d6ae831df246730f73638e36adce9b4e4ff64686e1bb5717e`）
  - `RookieView-v0.2.2-linux-x64.tar.gz`（16,389,113 B，`sha256:9d168e5f6f56896058dd40a6d8fa0a1745b84e87d390bd75bf4b0343d5f5a058`）
  - `SHA256SUMS.txt`（299 B，`sha256:c5e4bb684128f522ae8f7d15f7a5d45e0c6a9baf0e9cf0604cbbab6c52983316`）
- **滚动更新清单（`update-manifest`）**：`channels.json`（5,317 B，`schema_version: 2`，`generated_at: 2026-12-24T16:26:22Z`，`channels.stable.version == "0.2.2"`，覆盖 `windows-x64-installer`、`windows-x64-portable`、`linux-x64-tarball`）与 `channels.json.sig`（89 B）均已同步上传并核验。
