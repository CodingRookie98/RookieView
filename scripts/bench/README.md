# RookieView S0 本机性能基准 harness

`bench-s0.ps1` 用于在**本机**重复测量 release 版 `rookieview.exe` 的启动到主窗口句柄出现耗时、24MP 参数启动耗时与 `WorkingSet64`，并调用 `rv-image` 的 `bench` example 测量 24MP JPEG 解码耗时。

只依赖 Windows 自带的 PowerShell 5.1 或 PowerShell 7，不需要 Python 或第三方模块；脚本不构建、不修改 crates/docs。

> **口径边界（先看）**：这里的“启动耗时”只到 `MainWindowHandle != 0`，**不是首帧可见/显示完成时间**（T-03/T-04 仍需进程内 `Instant` 埋点）；内存是观察窗口内的 `WorkingSet64`/`PeakWorkingSet64` 读数，不是全生命周期峰值验收。

## 文件

- `scripts/bench/bench-s0.ps1`：基准脚本（ASCII 源码，PS 5.1 / PS 7 通用）
- `scripts/bench/README.md`：本说明
- `scripts/bench/.gitignore`：忽略 `out/`
- 结果默认写到 `scripts/bench/out/bench-s0.json`（已被忽略，运行结果不提交）

## 前置构建

脚本本身不调用 cargo，只使用已构建产物。Rust 工具链在 `%USERPROFILE%\.cargo\bin`（不在默认 PATH），且调用 cargo 前**必须先激活 MSVC**（见 `docs/project/spike-report.md`）：

```bat
rem release 主程序（产物：target/release/rookieview.exe）
cmd.exe /d /c call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && %USERPROFILE%\.cargo\bin\cargo.exe build --release -p rv-app

rem rv-image bench example（产物：target/release/examples/bench.exe）
cmd.exe /d /c call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && %USERPROFILE%\.cargo\bin\cargo.exe build --release -p rv-image --example bench
```

decode 段按 `-Exe` 所在目录寻找 `<Exe 目录>\examples\bench.exe`。若不存在，脚本**不会自动构建**：打印上面的构建命令、继续其余测量，并在 JSON 中记 `decode24mp.status = "missing"`。

## 用法

在仓库根目录（或任意目录，相对路径按仓库根解析）：

```powershell
# PowerShell 7
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/bench/bench-s0.ps1

# Windows PowerShell 5.1
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/bench/bench-s0.ps1

# 指定已构建的 release exe、样本与次数（例如 worktree 没有 target 时指向 main 的 release 产物）
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/bench/bench-s0.ps1 `
  -Exe <repo-root>\target\release\rookieview.exe `
  -Sample docs/project/evidence/s0/sample_24mp.jpg `
  -Runs 3
```

输出：控制台的人类可读表格 + `-OutFile` 指定的 JSON 文件（默认 `scripts/bench/out/bench-s0.json`，目录自动创建，`out/` 被 gitignore）。

## 参数

| 参数 | 默认值 | 说明 |
|:---|:---|:---|
| `-Exe` | `target/release/rookieview.exe` | 待测 release exe（相对仓库根或绝对路径） |
| `-Sample` | `docs/project/evidence/s0/sample_24mp.jpg` | 24MP JPEG 样本（相对仓库根或绝对路径） |
| `-Runs` | `3` | 无参热启动运行次数 + 24MP 参数启动运行次数（1..100）；冷启动固定只测首次 1 次；decode example 自身固定循环 3 次，不受此项影响 |
| `-OutFile` | `scripts/bench/out/bench-s0.json` | JSON 输出路径（相对仓库根或绝对路径） |
| `-PollMs` | `10` | 轮询间隔 ms：每轮 `$process.Refresh()` 后检查 `MainWindowHandle` |
| `-TimeoutMs` | `30000` | 单次启动等待窗口句柄的超时 ms；超时或进程提前退出则报错并以非零码退出 |
| `-SettleMs` | `2000` | 首次观察到窗口句柄后继续采样内存的时长 ms，**不计入** `windowMs`；`0` 表示命中后立即结束 |

## 测什么 / 怎么测

### 1. 无参启动（JSON `noArgStart`）

- `coldFirst`：本次脚本调用中的**第一次**无参启动，`n=1`，单独记 `coldFirstMs`（不参与中位数）。
- `warmRuns`：随后连续 `-Runs` 次无参启动，逐次保留原始值，并给出 `warmMedianMs` / `warmMinMs` / `warmMaxMs`。
- 计时：`Stopwatch` 在 `Start-Process -PassThru` **之前**启动；每 `PollMs`（默认 10ms）调用 `Refresh()` 并检查 `MainWindowHandle != 0`。包含 `Start-Process` 调用开销；受轮询粒度限制（Windows 定时器粒度通常约 10–16ms）。
- 每次运行在 settle 结束后 `Kill()` 并等待退出，避免残留进程影响下一次。

### 2. 24MP 参数启动（JSON `image24mpStart`）

- 等价于 `rookieview.exe "<Sample 绝对路径>"`（程序把第一个参数当图片路径，见 `crates/rv-app/src/main.rs`）。
- 只计时到 `MainWindowHandle != 0`；运行 `-Runs` 次，输出 `medianMs` / `minMs` / `maxMs`。
- 每次运行记录（JSON 中内存字段单位均为字节）：
  - `workingSet64AtWindowBytes`：首次观察到非零窗口句柄时的 `WorkingSet64`；
  - `workingSet64PeakSampledBytes`：整个观察期（含 settle）按 `PollMs` 采样到的 `WorkingSet64` 最大值；
  - `peakWorkingSet64Bytes`：settle 结束时读取的 `Process.PeakWorkingSet64`（OS 记录的进程启动以来峰值）；
  - `workingSet64AfterSettleBytes`：settle 结束时的 `WorkingSet64`；
  - `privateMemorySize64AfterSettleBytes`：settle 结束时的 `PrivateMemorySize64`（参考）。
- `image24mpStart` 汇总里给出各次 `workingSet64AtWindowBytes` / `peakWorkingSet64Bytes` / `workingSet64AfterSettleBytes` 的最大值（`*MaxBytes`）。

### 3. 24MP decode（JSON `decode24mp`）

- 直接执行 `<Exe 目录>\examples\bench.exe "<Sample 绝对路径>"`。当前 `crates/rv-image/examples/bench.rs` 固定循环 3 次 `rv_image::decode_path`，每次打印 `run i: WxH <ms> ms`。
- 解析每行得到 `width` / `height` / `ms`，输出 `medianMs` / `minMs` / `maxMs`。`ms` 是 example 用 `as_millis()` 打印的整数毫秒。
- 若 `bench.exe` 不存在：打印构建命令，JSON 记 `status: "missing"`，脚本仍以 0 退出（其余测量仍有效）。

中位数：排序后取中间值；偶数个样本取中间两数平均。所有原始样本保留在 JSON 的 `runs` / `iterations` 数组中。

## 不测什么 / 不要拿来宣称什么

- **不测首帧可见/显示完成时间**（T-03/T-04）。`MainWindowHandle != 0` 只说明窗口句柄已出现；24MP 启动到句柄的时间**不能**当作“首帧”或“display time”。
- **不测**缩放/平移帧率（T-06）、空闲 CPU（T-07）、50 图语料（T-08）、8MP（T-04）。
- **不测全生命周期/内核级峰值 WorkingSet**：只在观察窗内按 10ms 采样；`PeakWorkingSet64` 是 settle 结束时的读数，之后仍可能增长；采样峰值可能漏掉两次采样之间的瞬时尖峰。不能直接签 T-05。
- **不清理 OS 文件缓存**：`coldFirst` 只是“本次 harness 调用第一次”，若 exe 刚运行过或被系统缓存则可能不冷；严格“磁盘冷”需重启后首跑并保持机器状态一致。
- **不控制环境**：不切换电源计划、不关闭后台程序、不锁频；结果依赖本机负载，不能直接跨机器比较，也不是 BandiView 官方数字。
- **不测端到端上屏**：`bench.exe` 是独立进程，只测 `rv_image::decode_path`（读文件 + 解码 + RGBA 转换），不包含窗口/上屏。
- **不构建**：脚本不调用 cargo，不修改任何源文件。

## 与 performance-targets 的对应关系（口径）

- **T-01 热启动→空白主窗口**：`noArgStart.warmMedianMs` 可作参考，但脚本只断言 `MainWindowHandle != 0`，未验证窗口内容已经绘制；签 T-01 仍需画面证据。
- **T-02 首次（磁盘冷）→主窗口**：`noArgStart.coldFirstMs`（单次；需真冷机器状态）。
- **T-03 / T-04**：**未测**（需要进程内首帧可见时间）。
- **T-05 24MP 峰值 WorkingSet**：提供 `image24mpStart` 的观察窗口内 WorkingSet / `PeakWorkingSet64` 数据作为参考，但不等同完整验收。
- **T-06 / T-07 / T-08**：未测。

## 验证

已在 2026-12-16 于本机用 PowerShell 7.6.11 与 Windows PowerShell 5.1 对同一 release `rookieview.exe` 实跑通过（exit 0，3 次采样正常、JSON 正常写出）；另验证了 `-Runs 1`、`-SettleMs 0`、样本路径含空格，以及 `bench.exe` 缺失时打印构建命令并记 `status: "missing"` 的分支。运行结果只写入被忽略的 `out/`，不进入版本库。

## JSON 结构（`schema: "rookieview-bench-s0/v1"`）

```jsonc
{
  "schema": "rookieview-bench-s0/v1",
  "generatedAtUtc": "...",
  "host": { "machineName": "...", "osVersion": "...", "osCaption": "...", "psVersion": "...", "logicalProcessors": 8, "totalVisibleMemoryBytes": 0, "is64BitProcess": true },
  "parameters": { "exe": "...", "exeBytes": 0, "exeLastWriteTimeUtc": "...", "sample": "...", "sampleBytes": 0, "runs": 3, "pollMs": 10, "timeoutMs": 30000, "settleMs": 2000, "outFile": "..." },
  "noArgStart": {
    "definition": "...",
    "coldFirst": { "index": 1, "mode": "cold", "windowMs": 0, "mainWindowHandle": 0, "workingSet64AtWindowBytes": 0, "workingSet64PeakSampledBytes": 0, "peakWorkingSet64Bytes": 0, "workingSet64AfterSettleBytes": 0, "privateMemorySize64AfterSettleBytes": 0, "exitedDuringSettle": false, "processExitCode": null },
    "coldFirstMs": 0,
    "warmRuns": [ "...同结构 mode=warm..." ],
    "warmCount": 3, "warmMedianMs": 0, "warmMinMs": 0, "warmMaxMs": 0
  },
  "image24mpStart": {
    "definition": "...",
    "runs": [ "...同结构 mode=image24mp..." ],
    "count": 3, "medianMs": 0, "minMs": 0, "maxMs": 0,
    "workingSet64AtWindowMaxBytes": 0, "peakWorkingSet64MaxBytes": 0, "workingSet64AfterSettleMaxBytes": 0
  },
  "decode24mp": { "status": "ok", "benchExe": "...", "buildCommand": "...", "exitCode": 0, "rawOutput": [ "run 0: 6000x4000 124 ms" ], "stderr": [], "iterations": [ { "run": 0, "width": 6000, "height": 4000, "ms": 124 } ], "count": 3, "medianMs": 0, "minMs": 0, "maxMs": 0 },
  "notes": [ "..." ]
}
```

`decode24mp.status` 为 `"missing"` 时 `iterations` 为空数组、`medianMs/minMs/maxMs` 为 `null`，`buildCommand` 给出构建命令。
