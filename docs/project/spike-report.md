# RookieView v0.0.1 — S0 技术预检报告（PASS，2026-12-16）

> 日期 2026-12-16 · 对应 [v0.0.1 计划 §2.1 / E-00](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)
> **结论：S0 完成，G0 PASS（Lead 在 main 复测）** → 下一步进入 S1 骨架收尾 / S2。

## 1. Rust 工具链检查 — PASS

| 项 | 值 |
|:---|:---|
| rustc | 1.100.1（20ddd0171 2026-11-25）|
| cargo | 1.100.1（3acc79c0c 2026-11-05）|
| rustup | 1.29.3（edbc831ce 2026-11-02）|
| toolchain | stable-x86_64-pc-windows-msvc（active/default）|
| installed target | x86_64-pc-windows-msvc |
| 安装位置 | %USERPROFILE%\.cargo\bin\（不在默认 PowerShell PATH 中）|
| MSVC | VS 2022 BuildTools 17.0；MSVC 14.44.35207；vcvars64.bat 可用 |

**激活方式**：先 `call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"`，再调 `%USERPROFILE%\.cargo\bin\cargo.exe`。不改 PATH 直接 rustc 会误用 coreutils 的 `link.exe`（报 `2 values required for '<FILES> <FILES>' but 34 were provided`）；激活后 `rustc hello.rs && hello.exe` 成功。

## 2. Workspace 与 S0 三条 lane 的整合结果

| Lane | 分支 / commit | 合并到 main（cherry-pick） | 交付 |
|:---|:---|:---|:---|
| s0-ci | `chore/s0-ci-baseline` 3dd5b5b | **a8d2af8** `chore(ci): add Windows verification workflow` | `.github/workflows/ci.yml` + `scripts/ci/*`（YAML/actionlint 通过；GitHub 未实跑） |
| s0-bench | `feat/s0-bench-harness` dc0df9f | **8eae0ef** `feat(s0): add reproducible local benchmark harness` | `scripts/bench/bench-s0.ps1` + README；PS7/PS5 均跑通 |
| s0-viewer | `feat/s0-viewer-smoke` 92cab0f | **4bac209** `feat(s0): add timing instrumentation and minimal wheel zoom` | `crates/rv-app/src/{main.rs,timing.rs}`、`crates/rv-ui/src/{lib.rs,viewport.rs}` |
| Lead | main | `eae1377` 格式化 bench example；`50b146b`/`84b43f4` 基线+checkpoint | 见 git log |

**main 门禁（2026-12-16，全部在 main 复跑）**：
- `cargo fmt --all -- --check` → exit 0（先修了基线 bench.rs 未格式化的真实失败 eae1377）
- `cargo clippy --workspace --all-targets -- -D warnings` → exit 0
- `cargo test --workspace` → exit 0：rv-ui 5 passed（zoom 数学）+ rv-image 1 passed，其余 0 tests
- `cargo build --release -p rv-app` → exit 0（合入 viewer 后增量 1m48s；exe 12,652,544 字节）

## 3. G0 证据（Lead 在 main 复测）

**样本**：`docs/project/evidence/s0/sample_24mp.jpg`（6000×4000，491,049 字节，PIL 渐变）。

### 3.1 24MP 首帧计时（release，`RV_TIMING=1`，3 次独立启动）

| Run | window_created | image_decoded | first_frame_with_image |
|:---:|:---:|:---:|:---:|
| 1 | 534.7ms | 198.5ms | **859.1ms** |
| 2 | 546.5ms | 210.1ms | **892.4ms** |
| 3 | 539.6ms | 195.5ms | **861.3ms** |
| 中位 / 最差 | 539.6 / 546.5 | 198.5 / 210.1 | **861.3 / 892.4ms** |

- 口径：`t=0` = 进入 `main()`（不含 Windows 加载器/CRT）；`first_frame_with_image` = 在 `window.on_next_frame` 回调记录（含图帧已 draw+present 后的下一帧请求开始，可靠近似、略偏上界）。**T-03 目标中位 ≤1.0s / 最差 ≤1.5s → PASS（861.3 / 892.4ms）**。
- 注：窗口句柄约 0.3s 出现早于解码（bench 口径）；本表是含图首帧的独立口径。

### 3.2 滚轮缩放（真实输入注入）

- `release/rookieview.exe` 打开 24MP，`RV_TIMING=1`；在窗口中心注入 wheel +120 ×4 → `[rv-zoom] zoom=1.331 → 1.772 → 2.358 → 3.138`；再 -120 ×8 → `2.358 → 1.772 → 1.331 → 1.000 → 0.751 → 0.564 → 0.424 → 0.319`；进程全程存活，无 panic/报错。
- 范围 [0.1, 4.0] 相对“适合窗口”；缩放为窗口中心锚定，**无拖动平移/1:1/重置**（属 S2/E-03，不在 S0）。

### 3.3 其他

- 原始计时/缩放日志：[g0-main-timing.txt](./evidence/s0/g0-main-timing.txt)。
- 首轮 debug 冒烟截图证据保留在 `docs/project/evidence/s0/screenshot_24mp.png`、`screenshot_24mp_crop.png`（图像已显示；现在 main 的 release 也可复现）。
- s0-bench 的 release 基线（harness）：无参热启动中位 329.4ms、24MP 启动→窗口句柄中位 295.5ms、decode 中位 133ms、PeakWorkingSet64 最大 249.5MiB（见 [performance-targets](./performance-targets.md)）。

## 4. G0 签字

- **PASS（Lead，2026-12-16）**：GPUI 窗口显示 24MP JPEG 不崩（首帧中位 861.3ms，目标 ≤1.0s）；滚轮缩放真实生效；fmt/clippy/test/build 全绿。
- 允许进入 **S1 骨架收尾**（E-01 已大部分完成：workspace/CI/version；S1 剩 CLI --version 等）→ 然后 S2 最小查看闭环。

## 4.1 S1 E-01 收尾（2026-12-16）

- 已加 `rookieview --version` / `-V`：输出 `RookieView 0.0.1`（exit 0）；fmt/clippy/test 全绿。

## 5. 已知限制与后续

1. 24MP 解码当前在首次 `render` 内**同步**调用 `Image::to_image_data`（走 GPUI 内置 image 解码，尚未接 `rv-image::decode_path`）；release 约 196–210ms（debug 约 6.3s）。S1/S2 改后台解码 + 占位图，接 rv-image 单一入口。
2. 计时 `t0` 是 main 入口不是 OS 进程创建；T-02 真冷启动（重启后）未可靠测，后续由 bench 外部计时补充。
3. `bench-s0.ps1` 口径到 MainWindowHandle，不是首帧；不要把两个口径混用。
4. 首个 CI workflow 未在 GitHub 托管 runner 实跑（本机无远端），本地门禁已全跑。

## 6. 文件与提交

- 计划：[v0.0.1 计划](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md) · 性能：[performance-targets](./performance-targets.md) · 协作：[team-coordination](./team-coordination.md)
- 代码：`crates/rv-app/src/{main.rs,timing.rs}`、`crates/rv-ui/src/{lib.rs,viewport.rs}`、`crates/rv-image/...`
- 工具：`scripts/bench/bench-s0.ps1`、`scripts/ci/local-check.ps1`、`.github/workflows/ci.yml`
- main 最新提交见 `git log`（S0 整合结束时的 viewer commit = 4bac209）
