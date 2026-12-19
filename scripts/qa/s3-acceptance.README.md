# RookieView S3 验收脚本（scripts/qa）

`s3-acceptance.ps1` 对已构建的 release `rookieview.exe` 做 S3 目录导航/自然排序/标题/错误保护本机验收。
脚本不构建、不改源码；只在运行时创建 `%TEMP%\rookieview-s3-qa-<guid>\` 临时目录并清理，只写 `-OutFile`
（默认 `scripts/qa/out/s3-acceptance.json`，`out/` 已被 `.gitignore` 忽略）。
不修改 `scripts/qa/s2-acceptance.ps1` 或 `scripts/qa/README.md`。

## 文件

- `scripts/qa/s3-acceptance.ps1`：验收脚本（ASCII 源码，Windows PowerShell 5.1 与 PowerShell 7 通用）
- `scripts/qa/s3-acceptance.README.md`：本说明
- 默认结果：`scripts/qa/out/s3-acceptance.json`（不提交）

## 前置条件

- Windows x64，已解锁的交互式桌面会话。脚本会抢占前台、把鼠标移到被测窗口客户区中心并点击聚焦，
  然后发送真实键盘事件；运行期间请勿移动鼠标或切换前台窗口。锁屏、服务会话或远程断开时相关检查会 FAIL。
- 已有 release exe；脚本不调用 cargo、不自动构建。worktree 没有 `target/` 时，用 `-Exe` 指向已有产物，
  例如 main 的 `<repo-root>\target\release\rookieview.exe`。
- 运行前最好没有其他 `rookieview` 进程：脚本不会结束既有实例；任何名为 `rookieview` 的残留（包括既有实例）
  都会使 `cleanup` FAIL（与 S2 脚本一致）。

## 用法

在仓库根或任意目录运行（相对路径按仓库根解析）：

```powershell
# PowerShell 7
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/qa/s3-acceptance.ps1

# Windows PowerShell 5.1
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/qa/s3-acceptance.ps1

# worktree 没有 target 时，指向 main 的 release 产物
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/qa/s3-acceptance.ps1 `
  -Exe <repo-root>\target\release\rookieview.exe
```

## 参数

| 参数 | 默认值 | 说明 |
|:---|:---|:---|
| `-Exe` | `target/release/rookieview.exe` | 被测 release exe（相对仓库根或绝对路径） |
| `-OutFile` | `scripts/qa/out/s3-acceptance.json` | JSON 输出路径（相对仓库根或绝对路径；目录不存在会自动创建） |
| `-TimeoutMs` | `15000` | 启动/等待主窗口及初始标题的超时 ms |
| `-StepTimeoutMs` | `3000` | 每次按键后等待标题匹配期望的超时 ms |
| `-ErrorSettleMs` | `1000` | 错误路径启动后要求进程继续存活的观察窗口 ms |
| `-PollMs` | `25` | 轮询窗口句柄/标题/进程存活的间隔 ms |

## 临时测试夹与自然排序

运行时在 `%TEMP%\rookieview-s3-qa-<guid>\images` 创建 12 个可解码图片。若
`crates/rv-image/tests/fixtures/good/` 下 12 个源 fixture 全部存在，则复制 5 格式混合集，并按**非自然顺序**
`2, 10, 1, 12, 3, 11, 4, 9, 5, 8, 6, 7` 写入目录：

| 序号 | 文件名 | 格式 | 源 fixture |
|:---:|:---|:---|:---|
| 1 | `img1.jpg` | JPEG | `jpeg/rgb_blocks_32x24.jpg` |
| 2 | `img2.png` | PNG | `png/rgb_3x2.png` |
| 3 | `img3.bmp` | BMP | `bmp/rgb_3x2.bmp` |
| 4 | `img4.webp` | WebP | `webp/lossless_rgb_3x2.webp` |
| 5 | `img5.gif` | GIF | `gif/palette_3x2.gif` |
| 6 | `img6.png` | PNG | `png/rgba_3x2.png` |
| 7 | `img7.jpg` | JPEG | `jpeg/progressive_rgb_24x16.jpg` |
| 8 | `img8.bmp` | BMP | `bmp/palette_3x2.bmp` |
| 9 | `img9.webp` | WebP | `webp/lossy_blocks_16x16.webp` |
| 10 | `img10.gif` | GIF | `gif/transparent_2x2.gif` |
| 11 | `img11.jpeg` | JPEG | `jpeg/gray_blocks_16x24.jpeg` |
| 12 | `img12.png` | PNG | `png/palette_trns_2x2.png` |

自然排序预期（按文件名数字段升序）：`img1.jpg, img2.png, img3.bmp, img4.webp, img5.gif, img6.png,`
`img7.jpg, img8.bmp, img9.webp, img10.gif, img11.jpeg, img12.png`。脚本启动 `-Exe <images>\img2.png`。

任一源 fixture 缺失时退化为 `embedded-png` 模式：用内嵌最小合法 PNG bytes（3x2 RGB PNG）生成
`img1.png`..`img12.png`，启动文件仍为 `img2.png`；此时不混 5 格式，但保留 12 个可解码文件与自然排序检查。
错误用例放在独立子目录 `bad\missing\missing.png`（不存在）与 `bad\corrupt\broken.png`（ASCII 非图片内容），
互不干扰，也不会污染 12 图目录。脚本结束时删除整个临时目录（失败重试后记录 `tempDirectoryRemoved`）。

## 键位假设与测试序列

默认键位全部集中在脚本顶部 `$script:KeyBindings` 表；如最终 S3 键位不同，只需改该表（必要时同步改
`$script:NavigationSequence` 的期望索引）。当前假设：

| Action | 键 | VirtualKey | ScanCode | Extended | 语义假设 |
|:---|:---|:---|:---|:---:|:---|
| `Last` | End | `0x23` | `0x4F` | 是 | 跳到自然排序最后一张 |
| `First` | Home | `0x24` | `0x47` | 是 | 跳到自然排序第一张 |
| `Next` | Right | `0x27` | `0x4D` | 是 | 下一张；末张循环到首张 |
| `Previous` | Left | `0x25` | `0x4B` | 是 | 上一张；首张循环到末张 |
| `NextTen` | PageDown | `0x22` | `0x51` | 是 | 索引 +10 |
| `PreviousTen` | PageUp | `0x21` | `0x49` | 是 | 索引 -10 |

测试序列（启动在 `img2.png [2/12]`）：

| 步骤 | 键 | 期望索引/文件 | 覆盖点 |
|:---:|:---|:---|:---|
| startup | 无 | 2/12 `img2.png` | 初始文件与标题 |
| 1 | End | 12/12 `img12.png` | 末张；自然排序最后一张 |
| 2 | Home | 1/12 `img1.jpg` | 首张；自然排序第一张 |
| 3 | Left | 12/12 `img12.png` | 上一张首尾循环 |
| 4 | Right | 1/12 `img1.jpg` | 下一张首尾循环 |
| 5 | Right | 2/12 `img2.png` | 下一张常规步进 |
| 6 | Left | 1/12 `img1.jpg` | 上一张常规步进 |
| 7 | PageDown | 11/12 `img11.jpeg` | +10（从 1 到 11） |
| 8 | PageUp | 1/12 `img1.jpg` | -10（从 11 到 1） |

说明：±10 只在 1→11→1 的无边界歧义区间验证，不假设 PageDown/PageUp 在边界是循环还是截断；
Right/Left 的首尾循环则被显式验证。标题只要求包含**精确当前文件名**和可解析的 `[i/12]`（i 与 12 均匹配），
不强制额外检查 `宽x高` 字段或标题前后缀顺序；原始标题全部记录到 JSON 便于审计。

## 检查项与判定

1. **fixtures**：12 个文件均创建成功、非空、文件头签名与扩展名匹配；否则 FAIL 并给出逐文件原因。
2. **navigation**：启动窗口标题含 `img2.png [2/12]`；随后每个键步骤在 `-StepTimeoutMs` 内通过 user32 `GetWindowText`
   读到含期望文件名与期望 `[i/12]` 的标题；进程全程存活、无 panic 标记；否则 FAIL 并记录观测标题与原因。
   输入前用 `ForceForeground` 恢复前台并点击客户区中心聚焦；每个键用 `keybd_event` 发送（含扩展键标志）。
3. **errorProtection**：分别用不存在的 `bad\missing\missing.png` 和损坏的 `bad\corrupt\broken.png` 启动。
   每个用例必须：创建主窗口；在 `-ErrorSettleMs` 内保持存活不提前退出；stderr/stdout 无 panic 标记；
   且可观察到可读错误诊断——stderr 含非 `[rv-timing]/[rv-zoom]/[rv-pan]` 的 `rookieview:` 行或错误关键词，
   或窗口标题含缺失文件名/错误关键词。否则 FAIL 并说明缺失的观测证据。
4. **cleanup**：所有 tracked PID 已退出；无名为 `rookieview` 的残留进程；临时目录已删除。
   启动前既有 `rookieview` 进程记录在 `preexistingRookieviewProcessIds`，脚本不会结束它们；若仍存在则 cleanup FAIL。

## 输出与退出码

- 退出码 `0`：4 项检查全部 PASS（`overall.status = "pass"`）。
- 退出码 `1`：任一检查 FAIL，或 JSON 写入失败（`overall.status = "fail"`）。
- 标准输出打印人类可读摘要（每项状态、观测标题/错误原因）；JSON 默认写入 `scripts/qa/out/s3-acceptance.json`，
  `schema = "rookieview-s3-acceptance/v1"`，包含 `host`、`parameters`（含集中键位表与测试序列）、`overall`、
  `checks.{fixtures,navigation,errorProtection,cleanup}` 与 `notes`。

## 口径与限制

- 只覆盖 S3 的 E-04/E-06 子集：12 图自然排序、首/末/左右/±10 键位、标题文件名与 `[i/12]`、
  缺失/损坏启动路径的基本保护、无残留进程/临时目录清理。
- 不验证：列表项点击跳转、旋转/翻转、F11/双击全屏、Esc、拖放、Ctrl+O、50 图语料、15 坏输入全集、
  切图取消、权限失败、超大图、toast 的像素/文案可读性，以及标题中的 `宽x高` 尺寸字段。
- GPUI 的窗口内容不是 Win32 子控件；`GetWindowText` 只读取顶层窗口标题，UIA 树在基线 release 中也不暴露文本。
  因此错误保护以“窗口存活 + 无 panic + stderr/标题可读诊断”为自动化代理，不 OCR 截图。
  若 S3 只在窗口内绘制 toast 且既不写 stderr、标题也不含错误/文件名，`errorProtection` 会按设计 FAIL；
  需在 S3 实现中补充一行 stderr 错误日志，或经约定后调整脚本判定。
- 真实键鼠注入依赖已解锁交互桌面与前台焦点；其他窗口抢占前台时脚本会逐次 `ForceForeground` 并记录
  `refocusAttempts`，仍失败则该步骤 FAIL。
- 清理判定严格：任何 `rookieview` 残留（含非本次启动的既有实例）都会使 cleanup FAIL。
- 脚本不构建 exe，不改源码；只写 `-OutFile` 与 `%TEMP%` 下本次运行的临时目录（结束时清理）。

## 实测记录（2026-12-17，本机，main release 基线）

- 被测 exe：`<repo-root>\target\release\rookieview.exe`（S2 main release；本 worktree 无 `target/`）。
- 语法检查：PowerShell 7.6.11 `Parser.ParseFile` 0 errors；Windows PowerShell 5.1.26100.10248 亦 0 errors；源码 ASCII-only。
- 基线运行（PS7）：`pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/qa/s3-acceptance.ps1 -Exe <main release>`
  → exit **1**，`OVERALL: FAIL (2/4 checks passed)`，JSON 已写出。
  - `fixtures` PASS：`copied-mixed`，12/12 文件创建并签名校验通过。
  - `navigation` FAIL（预期）：启动标题观测为空，期望 `img2.png [2/12]`；End/Home/Left/Right/PageDown/PageUp 共 8 步均超时，
    观测标题为空。基线尚无 S3 目录导航与标题实现。
  - `errorProtection` FAIL（1/2）：`missing` FAIL——进程存活但 stderr 无错误诊断、标题为 exe 路径，说明缺失文件被静默忽略；
    `corrupt` PASS——stderr 有 `rookieview: failed to decode image: creating image decoder`。
  - `cleanup` PASS：3 个 tracked PID 均已退出，无残留 `rookieview`，`tempDirectoryRemoved = true`。
- 开发期间用临时 WinForms mock（实现自然排序、标题与上述 6 键，且错误路径写 stderr/标题；未提交）自检正向路径：
  无并发 `rookieview` 时曾 `OVERALL: PASS (4/4 checks passed)`，exit 0；最终修订复测时 `fixtures`/`navigation`/`errorProtection`
  均 PASS，`cleanup` 因并发出现的外部 debug `rookieview` 进程按设计 FAIL（不是脚本残留）。验证键位注入与断言在符合契约时可通过。
- 结论：当前 main 基线对 S3 的标题/导航与缺失文件诊断预期 FAIL；待 Lead 集成 S3 实现后复跑。
