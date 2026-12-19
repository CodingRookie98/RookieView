# RookieView S2 验收脚本（scripts/qa）

`s2-acceptance.ps1` 用于对已构建的 release `rookieview.exe` 做可重复的 S2 最小查看闭环本机验收：
`--version`、24MP JPEG 首帧（T-03）、真实滚轮输入缩放、进程清理；输出人类可读摘要与 JSON。
脚本只启动/结束自己创建的进程，不构建、不修改 `crates/`、`docs/`、`scripts/bench/`。

## 文件

- `scripts/qa/s2-acceptance.ps1`：验收脚本（ASCII 源码，Windows PowerShell 5.1 与 PowerShell 7 通用）
- `scripts/qa/README.md`：本说明
- `scripts/qa/.gitignore`：忽略 `out/`
- 默认结果：`scripts/qa/out/s2-acceptance.json`（不提交，运行结果只写入被忽略的 `out/`）

## 前置条件

- Windows x64，已构建的 release exe。脚本不调用 cargo、不自动构建；默认 `-Exe target/release/rookieview.exe`（相对仓库根）。
  worktree 没有 `target/` 时，用 `-Exe` 指向已有 release 产物，例如 main 的 `<repo-root>\target\release\rookieview.exe`。
  如需构建，先在仓库根激活 MSVC 再调用 cargo（见 `docs/project/spike-report.md`）：

  ```bat
  cmd.exe /d /c call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && %USERPROFILE%\.cargo\bin\cargo.exe build --release -p rv-app
  ```

- 默认样本 `-Sample docs/project/evidence/s0/sample_24mp.jpg`（6000x4000，24MP JPEG）必须存在。
- 必须在已解锁的交互式桌面会话中运行：脚本会激活被测窗口、把鼠标移到窗口客户区中心并注入滚轮事件；
  运行期间请勿移动鼠标或切换前台窗口。锁屏、服务会话、非交互会话或远程会话断开时无法注入真实输入，相关检查会 FAIL。

## 用法

在仓库根或任意目录运行（相对路径按仓库根解析）：

```powershell
# PowerShell 7
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/qa/s2-acceptance.ps1

# Windows PowerShell 5.1
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/qa/s2-acceptance.ps1

# worktree 没有 target 时，指向 main 的 release 产物
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/qa/s2-acceptance.ps1 `
  -Exe <repo-root>\target\release\rookieview.exe `
  -Sample docs/project/evidence/s0/sample_24mp.jpg `
  -Runs 3
```

## 参数

| 参数 | 默认值 | 说明 |
|:---|:---|:---|
| `-Exe` | `target/release/rookieview.exe` | 被测 exe（相对仓库根或绝对路径） |
| `-Sample` | `docs/project/evidence/s0/sample_24mp.jpg` | 24MP JPEG 样本（相对仓库根或绝对路径） |
| `-Runs` | `3` | 首帧计时独立启动次数（1..100）；每次都是新进程，全部计入中位/最差，不做预热剔除 |
| `-OutFile` | `scripts/qa/out/s2-acceptance.json` | JSON 输出路径（相对仓库根或绝对路径；目录不存在会自动创建） |
| `-TimeoutMs` | `30000` | 单次启动等待 `--version` 退出、等待 `first_frame_with_image`、等待首帧+窗口句柄的超时 ms |
| `-ZoomTimeoutMs` | `8000` | 滚轮注入完成后等待至少 2 个不同 `[rv-zoom]` 值的超时 ms |
| `-PollMs` | `10` | 轮询 stderr 文件与进程存活/窗口句柄的间隔 ms |

## 检查项与判定

### 1. version

- 运行 `-Exe --version`，分别捕获 stdout/stderr 与退出码，并等待其退出（超时则结束并 FAIL）。
- 仅当退出码为 0 且 **stdout 含精确子串 `RookieView <version>`** 时 PASS；否则 FAIL 并给出原因；其中 `<version>` 从仓库根 `Cargo.toml` 的 `[workspace.package]` `version` 动态读取（例如 `RookieView 0.1.1`），读取失败时脚本以清晰错误终止。
- JSON 记录 `exitCode`、`stdout`、`stderr`、`durationMs`。

### 2. first-frame T-03

- 每次运行启动一个新的 `-Exe "<Sample 绝对路径>"` 进程，仅在子进程环境设置 `RV_TIMING=1`（启动后恢复原值）。
- stdout/stderr 重定向到临时文件并持续读取；stderr 全文保留在 JSON 的 `rawStderr`，不丢弃。
- 轮询 stderr，直到出现匹配 `[rv-timing] first_frame_with_image ... t=<数值>ms` 的行，或进程提前退出/超时。
- 解析该行 `t=` 为 `firstFrameMs`；同时解析并记录 `main_entry`、`image_bytes_read`、`window_created`、
  `image_decoded`（`imageDecodedMs`、`decode_ms`、`size=宽x高`）等埋点（`timingEvents` 保留原始行）。
- 观察到首帧行后稍等片刻捕获完整输出，随即结束该进程并等待退出，再开始下一次运行；超时/提前退出也记录原因。
- 对 `-Runs` 次的 `firstFrameMs` 计算：`medianMs`（偶数个取中间两数平均）、`worstMs`（最大值）、`minMs`。
- **PASS 条件**：所有 `-Runs` 次都产出 `first_frame_with_image`，且 `medianMs <= 1000ms`、`worstMs <= 1500ms`。
  任一运行失败、缺次或任一阈值超限均 FAIL；`reason` 列出失败运行与超限项。
- 口径：`t=0` 是应用进入 `main()`（不含 Windows loader/CRT），`first_frame_with_image` 在带图帧绘制后的下一帧回调记录，
  与 `docs/project/performance-targets.md` 的 T-03 一致；不是窗口句柄时间，也不是 harness 的外部墙钟计时。

### 3. zoom

- 单独启动一个新的 `-Exe "<Sample 绝对路径>"` 进程（`RV_TIMING=1`，独立于首帧计时的 Runs 次）。
- 等待 stderr 出现 `first_frame_with_image` 且 `MainWindowHandle` 非 0；失败则记录原因。
- 用 user32 `GetWindowRect`/`GetClientRect` + `ClientToScreen` 取**窗口客户区中心**作为注入点，
  记录窗口矩形、客户区矩形、屏幕坐标 `centerScreen`。
- 注入前把鼠标移到该中心点；按顺序调用 `SetCursorPos` + `mouse_event(MOUSEEVENTF_WHEEL)`：
  先 `+120` 共 4 次，再 `-120` 共 8 次，每次间隔 100ms（总共 12 次）。
- 每次注入前检查前台窗口；若目标不在前台，尝试 `SetForegroundWindow`，仍失败时用 `AttachThreadInput` 附加前台/目标线程后 `BringWindowToTop`+`SetForegroundWindow` 恢复，
  并记录 `refocusAttempts`、`injectionsWhileForeground`。`windowWasForeground` 仅在 12 次事件全部在目标为前台时发送才为 true。
- 注入后从 stderr 解析所有 `[rv-zoom] zoom=<数值>` 行，得到 `zoomValues` 与去重后的 `distinctZoomValues`；
  等待至出现至少 2 个不同值或 `-ZoomTimeoutMs` 超时；再静置 250ms 检查进程存活。
- **PASS 条件**：注入次数完整（`injectedPlus=4` 且 `injectedMinus=8`）、至少 2 个不同 zoom 值、
  注入后与静置后进程均存活；否则 FAIL。
- 只验证缩放是否变化与进程是否存活，**不假设具体 zoom 数值/步进/上下限/锚点**（后续 S2 视口实现可以不同）；
  但日志格式需保持 `[rv-zoom] zoom=<数值>` 与 `[rv-timing] first_frame_with_image ... t=<数值>ms`。

### 4. cleanup

- 所有由脚本启动的进程（`--version`、每次首帧运行、zoom 运行）均按 PID 记录到 `trackedProcessIds`，
  各检查结束时会 Kill 并等待退出；最终清理检查再次兜底结束仍在运行的 tracked PID。
- 结束时枚举名为 `rookieview` 的进程并检查 tracked PID：
  **PASS 条件**：`residualRookieviewProcessIds` 为空且 `residualTrackedProcessIds` 为空；否则 FAIL。
- 启动前快照的既有 `rookieview` 进程记录在 `preexistingRookieviewProcessIds`，脚本**不会主动结束**它们；
  若它们仍然存在，cleanup 会 FAIL 并在 `reason` 标明（因此验收应在没有其他 rookieview 实例的干净桌面运行）。

## 退出码

| 退出码 | 含义 |
|:---:|:---|
| `0` | 四项检查全部 PASS（`overall.status = "pass"`） |
| `1` | 至少一项检查 FAIL（`overall.status = "fail"`）：如 exe/样本缺失、版本不符、T-03 超阈、超时、进程提前退出、zoom 无变化、进程崩溃、残留进程 |
| `2` | harness 内部错误：JSON 写入失败（检查结果仍会打印摘要） |

单个检查失败不会阻止其余检查执行（例如 exe 缺失时 version/firstFrame/zoom 均以 `status: "fail"` 和 `reason` 记录，
cleanup 仍执行）；只要 exe 存在但样本缺失，version 仍会正常检查。只要脚本能写出 JSON，失败场景也会写 JSON 并返回非 0。

## JSON 结构（`schema: "rookieview-s2-acceptance/v1"`）

```jsonc
{
  "schema": "rookieview-s2-acceptance/v1",
  "generatedAtUtc": "...",
  "host": { "machineName": "...", "osVersion": "...", "psVersion": "...", "logicalProcessors": 8, "is64BitProcess": true, "osCaption": "...", "totalVisibleMemoryBytes": 0 },
  "parameters": {
    "exe": "...", "exeExists": true, "exeBytes": 0, "sample": "...", "sampleExists": true, "sampleBytes": 0,
    "runs": 3, "timeoutMs": 30000, "zoomTimeoutMs": 8000, "pollMs": 10, "outFile": "...",
    "thresholds": { "t03MedianMs": 1000, "t03WorstMs": 1500, "zoomMinDistinctValues": 2 },
    "wheelInjection": { "plusCount": 4, "plusDelta": 120, "minusCount": 8, "minusDelta": -120, "delayMs": 100, "zoomReadyDelayMs": 200, "zoomSettleMs": 250 }
  },
  "overall": { "status": "pass", "exitCode": 0, "checksTotal": 4, "checksPassed": 4 },
  "checks": {
    "version": { "status": "pass", "reason": null, "exitCode": 0, "stdout": "RookieView <version>\n", "stderr": "", "durationMs": 0, "expectedSubstring": "RookieView <version>" },
    "firstFrame": {
      "status": "pass", "reason": null,
      "thresholds": { "medianMs": 1000, "worstMs": 1500 },
      "runsRequested": 3, "runsCompleted": 3, "medianMs": 0, "worstMs": 0, "minMs": 0,
      "medianPass": true, "worstPass": true,
      "runs": [
        { "index": 1, "status": "pass", "reason": null, "firstFrameMs": 0, "windowCreatedMs": 0, "imageDecodedMs": 0,
          "decodeMs": 0, "decodedWidth": 6000, "decodedHeight": 4000, "imageBytesReadMs": 0, "mainEntryMs": 0,
          "observedAtMs": 0, "timedOut": false, "exitedBeforeFirstFrame": false, "exitCode": null,
          "processAliveWhenObserved": true, "terminatedByHarness": true,
          "timingEvents": [ { "label": "first_frame_with_image", "tMs": 0, "raw": "[rv-timing] first_frame_with_image t=0.0ms" } ],
          "rawStderr": [ "..." ], "rawStdout": [] }
      ]
    },
    "zoom": {
      "status": "pass", "reason": null, "firstFrameMs": 0, "windowHandle": 0,
      "windowRect": { "left": 0, "top": 0, "right": 0, "bottom": 0, "width": 0, "height": 0 },
      "clientRect": { "left": 0, "top": 0, "right": 0, "bottom": 0, "width": 0, "height": 0 },
      "centerScreen": { "x": 0, "y": 0 }, "foregroundBeforeInjection": 0, "foregroundAfterInjection": 0,
      "windowWasForeground": true, "refocusAttempts": 0, "injectionsWhileForeground": 12,
      "injectedPlus": 4, "injectedMinus": 8, "cursorSetAllSucceeded": true,
      "processAliveAfterInjection": true, "processAliveAtEnd": true, "exitCode": null,
      "timedOutWaitingReady": false, "exitedBeforeReady": false, "terminatedByHarness": true,
      "zoomLineCount": 12, "zoomValues": [ 1.331 ], "distinctZoomValues": [ 1.331 ],
      "rawStderr": [ "..." ], "rawStdout": []
    },
    "cleanup": { "status": "pass", "reason": null, "trackedProcessIds": [ 0 ], "preexistingRookieviewProcessIds": [], "residualRookieviewProcessIds": [], "residualTrackedProcessIds": [] }
  },
  "notes": [ "..." ]
}
```

每个检查均有 `status`（`pass`/`fail`）；失败时 `reason` 为可读原因（成功时为 `null`）。
`firstFrame.runs[].rawStderr/rawStdout` 与 `zoom.rawStderr/rawStdout` 保存完整捕获行，便于审计；临时文件在脚本结束时清理。

## 口径与限制

- **只测 S2 最小闭环**：不测 T-01/T-02/T-04..T-08、内存峰值、帧率、拖拽平移、1:1/适配重置、缩放中心锚定或缩放范围；也不验证五种格式解码或错误提示。
- **T-03 口径**为应用内 `main()` 入口到带图帧之后的下一帧回调，不含 Windows loader/CRT；不是完整外部上屏时间。
- **负载敏感**：不控制电源计划/后台负载、不清理 OS 文件缓存、不做预热剔除；结果依赖当前机器状态。脚本不会放宽 1000/1500ms 阈值。
- **真实输入注入**：依赖已解锁交互桌面与 user32；会移动鼠标并激活窗口。共享桌面上其他进程抢占前台时脚本会逐次尝试恢复并记录 `refocusAttempts`；
  若其他窗口始终覆盖注入点或无法恢复前台，滚轮事件可能丢失并导致 zoom FAIL（原因会带 `injectionsWhileForeground`）。
- **残留检查严格**：任何名为 `rookieview` 的进程残留（包括不是本次脚本启动的既有实例）都会使 cleanup FAIL；脚本只结束自己跟踪的 PID。
- 不构建 exe，不修改源文件；仅写 `-OutFile` 与 `%TEMP%` 下本次运行的临时捕获文件（结束时清理）。

## 实测验证（2026-12-16，本机，main release 产物）

以下为 2026-12-16 对当时 main 基线 `b0f06ce` 的历史实测记录；其中 stdout 的 `RookieView 0.0.1` 是当时产物的实际输出。当前脚本的期望版本已改为从仓库根 `Cargo.toml` 动态读取（`RookieView <version>`）。

被测 exe：`<repo-root>\target\release\rookieview.exe`（main 基线 `b0f06ce` 的已构建产物，含 S0 zoom 与 `--version`）。

- **PowerShell 7.6.11**：exit 0，4/4 PASS。
  - version：PASS，exit 0，stdout `RookieView 0.0.1`。
  - T-03：3/3 次完成，`first_frame_with_image` = 781.0 / 794.9 / 839.8 ms → 中位 **794.9ms**，最差 **839.8ms**；
    `window_created` = 456.1 / 494.0 / 526.1 ms，`decode_ms` = 181.7 / 173.0 / 180.6 ms，解码尺寸 6000x4000。
  - zoom：PASS；注入 +120×4、-120×8，12 条 `[rv-zoom]` 行、9 个不同值：
    `1.331, 1.772, 2.358, 3.138, 2.358, 1.772, 1.331, 1.000, 0.751, 0.564, 0.424, 0.319`；注入后与静置后进程存活。
  - cleanup：PASS；tracked PIDs 均已退出，无残留 `rookieview`。
- **Windows PowerShell 5.1**：exit 0，4/4 PASS。
  - version：PASS，exit 0，stdout `RookieView 0.0.1`。
  - T-03：3/3 次完成，`first_frame_with_image` = 767.2 / 788.4 / 798.8 ms → 中位 **788.4ms**，最差 **798.8ms**；
    `window_created` = 474.9 / 497.1 / 501.3 ms，`decode_ms` = 162.2 / 168.9 / 169.4 ms，解码尺寸 6000x4000。
  - zoom：PASS；12 条 `[rv-zoom]` 行、9 个不同值（同上）；进程存活；cleanup PASS 无残留。
- **失败路径实测**：
  - `-Exe target/release/does-not-exist.exe` → exit 1，JSON `overall=fail`（1/4 PASS：仅 cleanup）；version/firstFrame/zoom 均为 `fail`，reason 为 `executable not found: ...`。
  - 真实 exe + 不存在的样本 → exit 1，JSON `overall=fail`（2/4 PASS：version 与 cleanup）；firstFrame/zoom 均为 `fail`，reason 为 `sample image not found: ...`。
- **并发负载提示**：验证期间同机并发构建/测试负载高时，曾测得 T-03 中位 1134.7ms、最差 1195.8ms，脚本严格判 `FAIL`（exit 1）；
  负载回落后复跑通过（上表）。这体现阈值被真实执行，也说明本机单次数字不能跨负载/跨机器直接比较。
