# RookieView v0.0.1 验收表（已签收封版）

> 对应 [v0.0.1 实施方案 §1.1](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)。封版基线：`e550966`（2026-12-17；`dual-round-review` 终审 `PASS`，0 Blockers；用户于 2026-12-17 确认封版）。各条目严格按“宣称与取证同宽”填写，未实测项明确标为 `PARTIAL` 与未验证说明。

| # | 验收项 | 结果 | 证据与实测说明 |
|:---:|:---|:---:|:---|
| 1 | 三种打开入口 | **PARTIAL** | CLI 传参（`rookieview.exe <path>`）与无参启动（`bench-s0.ps1` 建窗 + `LoadState::Empty` 欢迎文）实机通过；`Ctrl+O` 原生对话框与 `ExternalPaths` 拖放已在 `crates/rv-ui/src/shell.rs` 接线并由单测 `open_path_in_session_builds_sibling_list_for_file_and_handles_dir_and_fallback` / `map_keystroke` 覆盖，**真实弹出 Windows 文件对话框与跨进程 OLE 拖放动作未实机自动化注入** |
| 2 | 五格式 | **PASS** | `cargo test --workspace`（`rv-image` `formats` 6/6、`orientation` 3/3、`session_integration` 2/2）与解压版 50 图 5 格式语料实窗遍历（PNG/JPEG/BMP/WebP/GIF 首帧 + EXIF 1–8）全部通过 |
| 3 | 同目录浏览 | **PASS** | `e550966` 复跑 `scripts/qa/s3-acceptance.ps1` **4/4 PASS**（自然排序 `img1..img12`、`←/→`、`Home/End`、`PageUp/PageDown`）；`Command::NavJump` 列表点击跳转 UI 入口按门禁延后至 `v0.1.0` |
| 4 | 缩放/平移 | **PASS** | `ViewportState` 单测 + `rv-core/tests/session.rs` + `s2-acceptance.ps1` `[zoom] PASS`（`distinct=8`、`injected=+4/-8`、缩放到 `0.1` 下限进程存活） |
| 5 | 变换/全屏/标题 | **PASS** | `crates/rv-image/tests/transform.rs`（D4 8 态全覆盖）+ 解压版实窗 `e5-s4-verify` PASS（`Alt+Right` + 3×`Ctrl+R` 使 `32x24`→`24x32`→`32x24`→`24x32`→`32x24`、`Alt+Down`/`Alt+Up`/`Ctrl+F`/`Ctrl+M` 存活、`F11` 全屏 `3840x2160` + `Esc` 退全屏回到 `windowW=1822` 不退出进程） |
| 6 | 错误保护 | **PASS** | `rv-image` `bad_inputs`/`stress_limits` + `s3-acceptance.ps1` `[errorProtection] PASS`（missing/corrupt）+ 解压版 15 个 `bad/*` 坏输入实窗启动 `15/15` 建窗存活、0 panic |
| 7 | 发布形态 | **PARTIAL** | 已打包 `dist/RookieView-v0.0.1-win-x64.zip`（`5,740,841` bytes，SHA-256 `935a212feb8fc22409cf1d18b0f9213bb6e2b6f1b15285b9d9b21857b0eb0d33`，含 `rookieview.exe`、`README.md`、`CHANGELOG.md`、`LICENSE`、`NOTICE`、`ATTRIBUTION.md`、`TRADEMARK.md`、`THIRD_PARTY_NOTICES.md` 及 `.sha256`）并在隔离临时目录解压运行 `--version` 与 50 图/15 坏图 PASS（`rookieview.exe` 未重编）；**2026-12-17 用户拍板保持 `/MD` 动态链接（`VCRUNTIME140.dll`），已在 `README.md` 明确标注需 VC++ 2015–2022 x64 运行库；待含运行库干净 VM 复测后决定是否打 `v0.0.1` tag** |
| 8 | 性能（[performance-targets](./performance-targets.md) T-01..T-08） | **PARTIAL** | 当前高负载实测（本机 CPU ~68% 并发负载下）：`24MP PeakWS = 334.4–334.7 MiB`（≤512 MiB PASS）、`rv-image decode 24MP = 106.0 ms`（`bench.exe`）、`冷启动 = 2767.8 ms`（≤3000 ms PASS）；但 `s2-acceptance.ps1` T-03 24MP 首帧中位 `1343.7 ms`（>1000 ms，历史较空闲基线 `66c4306` 曾实测 `879.4 ms`）、`no-arg warm launch = 2652.4 ms`（>800 ms）；`T-06 60fps` 未测 |
