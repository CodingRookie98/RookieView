# RookieView 性能基线与测试目标（当前机器，2026-12-16）

> 依据：本机实测（WMI / .NET Screen / Rust release 测量）· 适用：v0.0.1 所有性能验收 · 机器变更时重测此表

## 1. 当前机器配置（实测）

| 项 | 配置 |
|:---|:---|
| 机型 / OS | HP OMEN by HP Laptop 15-dc1xxx · Windows 11 Pro 10.0.26300（Build 26300）|
| CPU | Intel Core i5-9300H @ 2.40GHz · 4 核 / 8 线程 · L3 8 MB |
| 内存 | 16,576,628 KB 可见（约 15.8 GiB）· 2× 8GB Samsung DDR4-2667 |
| GPU | NVIDIA GeForce GTX 1650 · AdapterRAM 4,293,918,720（4GB）· 驱动 32.0.16.2147；Intel UHD Graphics 630 · 1GB · 驱动 31.0.101.2134 |
| 主显示器 | 2560×1440 @ (0,0)（System.Windows.Forms.Screen 实测）· 型号 Mi Monitor（XMI）；DisplayConfig advanced_color supported/enabled、bits_per_channel=8、SDR white raw 6000（12-13 同机证据）|
| 磁盘 | C: 467 GB 用 / 43 GB 空；D: 447 GB 用 / 65 GB 空；F: 790 GB 用 / 209 GB 空 |

**定位**：2019 年的中端游戏本（4 核 8 线程 + GTX 1650 4GB）。不是现代高端台式机；**所有目标按这台机器定，换机器必须重测并重填本表**。

## 2. 本轮已测基线（release 构建，main 已合入 s0-bench harness）

基准工具：`pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/bench/bench-s0.ps1 -Exe <repo-root>\target\release\rookieview.exe -Runs 3`（2026-12-16，s0-bench 后 Lead 复跑；输出见 `scripts/bench/out/bench-s0.json`，已 gitignore）。

| 指标 | 实测 | 备注 |
|:---|:---|:---|
| `cargo build --release -p rv-app` | 8m21s（首次全量） | 只是构建，不是运行目标 |
| release 无参启动→窗口句柄出现（热） | 355.4 / 329.4 / 313.3 ms → 中位 **329.4ms**，最差 355.4ms | harness 3 次；与早先手工 0.30–0.31s 一致 |
| 首次启动（刚构建后手工） | 2.77s | 含 OS 文件缓存冷；harness 的 coldFirst=361.4ms 不是 OS 冷启动，别混用 |
| release 带 24MP JPEG→窗口句柄出现 | 285.2 / 332.0 / 295.5 ms → 中位 **295.5ms**，最差 332.0ms | 窗口句柄早于图像加载，不是首帧 |
| `rv-image::decode_path` 24MP（6000×4000）| 131 / 133 / 139 ms → 中位 **133ms**，最差 139ms | release，bench.exe；早先 100–124ms 同量级 |
| 24MP 启动后的 WorkingSet | PeakWorkingSet64 最大 **249.5 MiB**；settle 后约 242.6–243.3 MiB | harness 3 次；debug 首轮 239.1MB 量级一致 |
| 24MP 完整首帧（main S2，release，`RV_TIMING=1`）| 3 次：**798.9 / 803.1 / 805.9ms** → 中位 **803.1ms**，最差 **805.9ms**；decode_ms 169.8–210.9ms | S2 QA 实测（[s2-report](./s2-report.md)）；T-03 PASS |
| 缩放/平移帧率 | 滚轮缩放已实测（S0 G0，zoom 1.331→3.138→0.319）；帧率未测 | T-06 需 S2 正式视口再测；当前 RvViewportLite 不做 60fps 承诺 |
## 3. 按这台机器设定的 v0.0.1 目标（可验收）

> 测法：同一台机（本机）、`release` 构建、已温盘；每项 3 次取中位（p95 取最差一次）；测试时接电源、性能模式、关闭无关程序。当前已测项会先在 `spike-report` 更新。

| ID | 指标 | 目标 | 依据 / 当前 |
|:---|:---|:---|:---|
| T-01 | 热启动→空白主窗口 | **中位 ≤0.8s** | 当前中位 0.329s；最差 0.355s → 2.25× 余量 |
| T-02 | 首次（磁盘冷）启动→主窗口 | **≤3.0s** | 当前 2.77s（刚构建完首次） |
| T-03 | 24MP JPEG 首帧可见（从 `main()` 入口算）| **中位 ≤1.0s，最差 ≤1.5s** | **已实测 PASS（S2）：中位 803.1ms / 最差 805.9ms**（QA，口径不含 OS loader） |
| T-04 | 8MP JPEG 首帧 | **≤0.5s** | 24MP 的1/3；先登记待测 |
| T-05 | 24MP 图像加载后的峰值 WorkingSet | **≤512MB；全进程峰值 ≤1GB** | 当前 PeakWorkingSet64 249.5MiB；余量 >2× |
| T-06 | 2560×1440 下缩放/平移 | **60Hz 满帧：p95 帧间隔 ≤16.7ms，p99 ≤33ms** | 功能已实现（fit/1:1/锚点缩放/拖动平移，S2 PASS）；**帧率未测**，待 S2+ 性能采样 |
| T-07 | 加载后空闲 CPU | **<3% 单核（无忙等）** | 仅记录，不卡门 |
| T-08 | 50 图语料逐张打开 | **全部成功 + 无崩溃；总耗时 ≤15s** | 平均 ≤300ms/张，参考 T-03 |

**说明/边界**：T-03/T-04 的“首帧”口径现为 `main()` 入口→`on_next_frame`（含窗口/解码/上屏后的下一帧请求；不含 Windows loader，略偏保守上界），**不是窗口句柄时间**。T-03 已实测 PASS；T-04 尚未测。**这些是 v0.0.1 的验收线，不是官方的 BandiView 数字**。初版不设 100MP/4K 因为 CPU/GPU 属中端笔记本：100MP 列为 0.1.0 的 stretch（≤2.5s，可再议）。

## 4. 执行要求（写入验收）

- 验收表 `docs/project/acceptance-v0.0.1.md` 的 #8 引用本表编号，逐项填 result/测量值。
- 性能只认 `release` + 本机；环境变了先重跑 §2 基线再改 §3。
- 达不到时：不得放宽目标，先记录在 spike-report 的“未通过”；按计划 S0 判 G0 不过或留待 S1 修复。
