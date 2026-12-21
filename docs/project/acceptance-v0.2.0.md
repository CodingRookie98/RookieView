# v0.2.0 验收记录（多格式解码 / 元数据弹窗 / 缩略图胶片条 / 同名分组）

- **验收日期**: 2026-12-21（UTC；本机实测跨 2026-12-21 23:45 – 2026-12-22 01:10 +08:00）
- **产品代码基线**: `main` @ `f19d38a`（E-1 `a776f2b`、E-2A `4e94f88`、E-2B `e24d3d8`、E-3 `0efe600`、E-4 `6e1624c`、R1 `858fc4a`、R2 `c1d389c` / `7194163`；R2 终审 **APPROVED，remaining P0/P1 = 0**）。E-5 本轮只新增 QA 脚本参数化与文档/截图提交，未改动生产 Rust 代码。
- **被测二进制**: `target/release/rookieview.exe`，37,119,488 bytes，SHA-256 `d1968a44f55f60f8276e6497d9d39826c7ee413896c07524c6e1b49cc571018e`（`rookieview-cli.exe` 402,944 B / `25781a7b…`；`rookieview-updater.exe` 587,776 B / `e67a097f…`）
- **环境**: Windows 11 Pro 10.0.26300，3840×2160 物理桌面 @ 150% DPI；GPU 日志 NVIDIA GeForce GTX 1650 + Vulkan 后端；WIC HEIF Decoder 系统扩展已安装（日志 `HEIF/HEIC runtime availability: SystemExtensionInstalled`）
- **Computer-Use**: 本次桌面验收使用会话 ACP 内建 `cua`（`cua_run_code`：窗口级键鼠、截图、UIA、Acronis 式系统输入拖拽）；仅在 `cua` 无法表达跨窗口拖放时用 Win32 `mouse_event` 补充真实系统拖拽，并如实标注。
- **原始证据目录**: `qa-cua/runs/2026-12-21-v0.2.0-full/`（`.gitignore` 忽略；含 `shots/` 112+ 张、`logs/`、各 `*.json`、v0.1.4 官方输入制品）
- **结论汇总**:
  - **Tier 0 无头门禁**：`local-check.ps1` PASS（fmt / clippy `-D warnings` / test 387 passed / 0 failed / 1 ignored / release build）；`cargo deny --locked check` 四项 ok；`cargo audit` exit 0（仅 2 个既有 unmaintained warning：`paste`、`ttf-parser`）；发布脚本 18 项单测 OK；release notes 校验 exit 0；WSL2 节点 2 / r2fix 复测证据按计划检查点归档（`K1` 275 passed、deny ok、fuzz 冒烟零崩溃）。
  - **Tier 3 Windows 桌面 + 新功能 + 安装/升级/性能**：A–F 23 项、G–J 专项、9 个新格式、元数据弹窗、胶片条、同名分组均完成取证；**1 个非阻塞 P3 缺陷登记 `BL-057`**、**1 个性能门禁告警登记 `BL-058`**、**1 个既有可测性限制登记 `BL-059`**；H1–H3 的“release 二进制运行本地签名 mock 清单”受生产公钥内嵌限制无法实机演示（单测覆盖），F4 的 (b) 文件夹拖放 / (c) 多选拖放未在本轮自动化复现（(a) 单图与 (d) 坏图 + `←/→` 恢复已实机通过），均在 §8 明确披露。
  - **结论**: **通过（带已知非阻塞遗留项，已完成发版打包；GitHub Release 结果见 §10 回填）**。

---

## 1. 自动化门禁（Tier 0 / L0–L2）

| 检查 | 结果 | 关键证据 |
| :--- | :---: | :--- |
| `scripts/ci/local-check.ps1`（`f19d38a`，进程内前置 NASM 2.16.03） | **PASS（Exit 0）** | `cargo fmt --all -- --check`；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`；`cargo test --workspace --locked` **387 passed / 0 failed / 1 ignored**（既有 GPU smoke ignored）；`cargo build --release -p rv-app --locked`；`logs/local-check.log` |
| `cargo-deny 0.22.3 --locked check`（双目标） | **PASS（Exit 0）** | `advisories ok, bans ok, licenses ok, sources ok`；无 `tokio`/`lcms2`；`logs/cargo-deny.log` |
| `cargo-audit 0.23.0 audit` | **PASS（Exit 0，含既有告警）** | 0 vulnerabilities；2 个既有 unmaintained warning：`paste 1.0.15`（RUSTSEC-2024-0436）、`ttf-parser 0.25.1`（RUSTSEC-2026-0192）；`logs/cargo-audit.log` |
| 发布脚本单测 + release notes 校验 | **PASS（Exit 0）** | `python -m unittest scripts/release/test_generate_latest_json.py` → Ran 18 tests OK；`generate-latest-json.py --check-release-notes release-notes/v0.2.0.json --version v0.2.0` exit 0 |
| `cargo test -p rv-ui --test i18n_contracts --locked` | **PASS（Exit 0）** | 5 passed / 0 failed（AST 0 语法错、en/zh 键集合对齐、变量一致、无 Bidi 隔离符）；`logs/i18n-contracts.log` |
| `cargo test -p rv-app --test persistence_and_updater --locked updater` | **PASS（Exit 0）** | 12 passed / 0 failed（签名 fail-closed、v1/v2 清单、Stable/Preview 选版、Preview 不降级、Skip Version、24h 冷却、退避、防非 HTTPS/超限/超时）；`logs/updater-tests.log` |
| WSL2 `ubuntu_dev`（继承自 E-5 已归档节点，未在本轮重跑） | **PASS** | 节点 2 `5b30f52`：`K1` + `cargo-deny` + `cargo-fuzz` 30s/target 冒烟零崩溃（`qa-cua/runs/2026-12-21-linux-node2/report.md`）；`r2fix` `7194163` 复测：`cargo test -p rv-image -p rv-app -p rv-ui --locked` **275 passed / 0 failed**、deny ok、零 `tokio`/`lcms2`（`qa-cua/runs/2026-12-21-linux-r1fix/report.md`）。`K3` 仍按 `BL-024` 暂缓 |

## 2. Tier 3 桌面验收 A–F（ACP 内建 `cua`）

| 用例 | 结论 | 实测观察与证据（`shots/…`） |
| :--- | :---: | :--- |
| **A1** | PASS | 空屏启动：中文 `A1-empty-zh.png` 标题 `RookieView 0.2.0`、居中 `RookieView v0.2.0 — 请打开图片文件或文件夹`；英文 `A1-empty-en.png` `RookieView v0.2.0 — open an image path or folder`；均无 EXIF 残影、无裁切 |
| **A2** | PASS | 标题栏双平台逻辑：UIA 原生 `Maximize` invoke → bounds `0,0,3840×2088`（`A2-maximized.jpg`）；真实系统输入双击标题栏空白区还原 `1804×1202`；真实系统拖拽标题栏移动窗口成功（bounds 变化，随后恢复到 `(1018,439,1804×1202)`）；UIA `Minimize` → `isOnScreen=false` 最小化，`window.show()` 还原（`A2-after-minimize-restore.png`）；UIA `Close` → 进程退出、窗口数 0；全屏展开按钮实测见 C1/C2 |
| **A3** | PASS | 英文 850/680/520/360 逻辑宽（`A3-850w-en.png`、`A3-680w-en.png`、`A3-520w-en.png`、`A3-360w-en.png`）：850 隐藏 Bookmarks；680 再隐 Group/Zoom；520 仅余 Slideshow/Copy to/Pin；360 仅余 Zoom/Pin，标题尾部 `…` 截断；无折行/溢出/裁切 |
| **B1** | PASS | 标准看图态 `photos › 01-solstice-peaks.jpg [1/5] — RookieView 0.2.0`，EXIF 浮层、居中适配（`B1-standard-view.png`） |
| **B2** | PASS | EXIF 浮层三枚圆钮（关闭 / 复制 / 文档 `i`）：复制 → Toast `Metadata copied to clipboard`（`B2-exif-copy-toast.png`），剪贴板含 `File: 01-solstice-peaks.jpg / Size: 306767 bytes / Dimensions: 2560x1600 / Camera Make / Model / Taken At / ISO`；`✕` 隐藏（`B2-exif-hidden.png`），`Tab` 恢复且画面与原截图逐字节一致（`B2-exif-restored-tab.png`）；第三按钮打开完整 Meta Information 弹窗（§3） |
| **B3** | PASS | 鼠标进入窗口下缘 130px 区出现悬浮底栏（打开/选择/−/1:1/+/旋转/上张/下张/缩放滑块/Lock，`B3-hover-bar.png`）；按 `~` 后按钮变 `Locked`，移出鼠标仍常驻（`B3-hover-locked.png`）；再按 `~` 移出后隐藏（`B3-hover-unlocked-hidden.png`） |
| **B4** | PASS | 真实 `Ctrl+滚轮` 47%→57%→69%，右上蓝色 `Zoom: 69%` OSD（`B4-ctrl-wheel-osd.png`）；`Shift+滚轮` 1% 精调 69→70%（`B4-shift-wheel-1pct.png`）；放大后拖拽平移画面变化（`B4-before-pan.png` / `B4-after-pan.png`，`v010-smoke` 实测 pan events=6）；普通滚轮上/下、`PageUp`/`PageDown`、`Space`、`Home`/`End` 翻页正确；首/末张 `←`/`→` 边界出现蓝色 OSD（`B4-boundary-first.png` / `B4-boundary-last.png`）；左侧 48px 窄带点击 02→01（`B4-left-band-previous.png`）；双击画布最大化 `3840×2088` 并再次双击还原（`B4-double-click-maximized.jpg` / `B4-double-click-restored.png`） |
| **C1** | PASS | `F11` 进入全屏：bounds `0,0,3840×2160`，EXIF 浮层保持可见（`C1-fullscreen-exif.jpg`） |
| **C2** | PASS | 全屏顶缘（y≈8）滑出完整顶栏（标题栏+菜单栏，`C2-fullscreen-topbar-reveal.jpg`）；鼠标悬停展开按钮高亮，点击后退出全屏回窗口态（bounds 恢复 1804×1202）；最小化/最大化/关闭三枚原生按钮已由 A2 的 UIA invoke 实测真实响应 |
| **C3** | PASS | 全屏态双击画布中心退出全屏并回到 `1804×1202` 窗口态（`C3-after-doubleclick-exit-fullscreen.png`） |
| **D1** | PASS | 右键菜单顶部 7 个无文字快捷图标 + 3 组分隔线与全部菜单项（`D1-context-menu-center.png`）；窗口右下角 `(1750,1150)` 右键菜单完整钳位在窗口内（`D1-context-menu-clamped-bottomright.png`）；右键单击与双击均未出现异常/残留菜单 |
| **D2** | PASS | 右键旋转 4 项 `0 / CCW / CW / 180` 逐一点击：CW 竖排变横排、180 倒置、CCW 反向、`0` 复位后与原图逐字节一致（`D2-rotate-cw.png`、`D2-rotate-180.png`、`D2-rotate-ccw.png`、`D2-rotate-reset-0.png`）；`Copy path` 剪贴板得到完整路径并显示 Toast（`D2-copy-path-toast.png`、`logs/d2-copy-path-clipboard.txt`）；`Reveal in Explorer` 唤起系统默认文件处理器打开所在文件夹（Arke 日志 `Folder("…\rv-e5-v020\photos")`，`logs/d2-reveal-arke-tail.txt`）；`F1` About 显示 `RookieView v0.2.0` / 作者 / GPL-3.0-only / Rust+GPUI+wgpu，与标题栏一致（`D2-about-v020.png`）；`View Current Release Notes` 打开双语 `What's New in RookieView v0.2.0`（`D2-whats-new-v020-en.png`） |
| **D3** | PASS | `Esc` 分层：About 上 `Esc` 只关弹窗、窗口存活（`D3-about-open.png` → `D3-about-closed-alive.png`）；右键菜单 `Esc` 关闭后窗口存活；无浮层 `Esc` 退出（窗口数 0、进程 0）；`v010-smoke` 记 `escExitCode=0` |
| **E1** | PASS | `7` Dual Page L→R：标题 `[1/3]`，主图 01 在左、副图 02 在右，EXIF 同时列主图与 `Secondary: 02-tidal-atoll.jpg`，OSD `Reading mode: Dual Page (L→R)`（`E1-dual-lr.png`） |
| **E2** | PASS | `6` Dual Page R→L：主图在右、副图在左，EXIF 主副一致，OSD `Dual Page (R→L)`（`E2-dual-rl.png`） |
| **E3** | PASS | `Shift+S` 封面分离：首组单图居中 `[1/3]`（5 图 = 1 封面 + 2 双页组），`Right` → 组 2 `[2/3]` 主副正确（`E3-cover-rtl-group1.png` / `E3-cover-rtl-group2.png`）；`7` 切到 L→R 后主副仍零错配（`E3-cover-ltr-group2.png`）；关闭封面分离并回 Single 后恢复 `[1/5]` |
| **E4** | PASS（带基线已知限制） | ffmpeg 生成 6 帧动图 `anim.gif`：底部动画控制条 4 段清晰分隔进度条 + `2/2` + 暂停/前帧/后帧/倍速/关闭；暂停后 `II` 变播放三角（`E4-anim-running.png` → `E4-anim-paused.png`）；前帧 → `1/2` 且前 2 段高亮、画面切到另一帧（`E4-anim-prev-frame.png`）；后帧 → `2/2` 全段高亮并回原帧（`E4-anim-next-frame.png`）。注：流式解码器 `frame_count_hint()` 恒返回 `None`，`shell_effects.rs` 回退 `frame_count=2`，因此帧计数上限显示 `2/2`（与 v0.1.0 验收记录一致，属既有基线限制，非 v0.2.0 回归） |
| **E5** | PASS | `Ctrl+2` 启动 2s 幻灯片，右上蓝色 `Slideshow: 2s` 徽章（`E5-slideshow-start.png`），标题依次 `01-solstice-peaks [1/5]` → `03-harbor-at-dusk [3/5]` → `04-desert-starlight [4/5]` 自动推进；`Ctrl+0` 停止后等待 3s 保持 `04-desert-starlight [4/5]` 未继续推进（`E5-slideshow-stopped.png`） |
| **F1** | PASS | `Enter` 文件导航器：List/Grid 切换（`F1-navigator-open.png`、`F1-navigator-grid.png`）；Name/Date/Size/Type 四种排序逐一点击（`F1-navigator-sort-size.png`、`F1-navigator-sort-date.png`、`F1-navigator-sort-type.png`）；键盘 `Down` 移动选中到 03（`F1-navigator-keyboard-down.png`），`Enter` 跳转并关闭，标题 `03-harbor-at-dusk.jpg [3/5]`；**v0.2.0 新胶片条**：5 张缩略图全部加载、点击第 2 张同步列表与底部路径（`F1-navigator-thumb-click.png`），排序后胶片条顺序与列表同步（`F1-navigator-sort-size.png`） |
| **F2** | PASS | 书签面板（`F2-bookmarks-open.png`）→ `+ Bookmark Current` 写入 `portable/data/bookmarks.json` 并显示条目（`F2-bookmark-added.png`）；`Right` 到 04 后点击书签跳回 03（`F2-bookmark-jump-back.png`）；`×` 删除后回空列表（`F2-bookmark-removed.png`）；`Copy to` 面板点击照片文件夹槽位复制成功（`F2-copy-to-panel.png` / `F2-copy-to-done.png`），`export/03-harbor-at-dusk.jpg` 与源文件 SHA-256 完全相同（`917c95da…`），源文件保留 |
| **F3** | PASS | `Always on Top` 启用后 Win32 `GWL_EXSTYLE` 从 `0x…` 变为 `0x240108`（含 `WS_EX_TOPMOST=0x8`，`logs/f3-always-on-top-on.txt`；`F3-always-on-top.png`）；`Mini Title` 收起为单行标题栏（`F3-mini-title.png`）；`Hide Chrome` 后标题栏/菜单栏全隐（`F3-hide-chrome.png`），右键菜单项变为 `Show Chrome`（`F3-context-show-chrome.png`），点击恢复完整外框（`F3-show-chrome-restored.png`）；`New Window` 创建第二窗口（同进程独立 HWND），第二窗口 `Right` 从 `03-harbor [3/5]` 翻到 `04-desert [4/5]` 时主窗口保持 `03-harbor [3/5]`（`F3-new-window-initial.png` / `F3-new-window-paged.png` / `F3-main-window-independent.png`）；关闭第二窗口后主窗口存活且保持原状 |
| **F4** | PASS（部分子项未验证） | **(a) 单图**：真实系统拖拽 Arke 文件 `01-solstice-peaks.jpg` 到 RookieView → 标题 `mixed › 01-solstice-peaks.jpg [1/3]`（`F4-a-single-image-dropped.png`）；**(d) 坏图 + 恢复**：拖拽 `02_broken.jpg` → 居中红底 `!` + `Cannot decode image: decode error: content does not match declared format Jpeg` + `Use ←/→ to move to another image`（`F4-d-bad-image-dropped.png`），`Right` 立即恢复到 `03-beacon-at-blue-hour.jpg [3/3]`（`F4-d-bad-image-recovered-right.png`）。**(b) 文件夹拖放、(c) 多选 2–3 张拖放**：本轮 `mouse_event` 注入下 Arke 未能为文件夹/多选启动 OLE 拖拽（单图可用），标记 **未验证**；沿用 v0.1.0 用户人工复测通过记录；`shell.rs::on_drop_paths` 已支持多路径 `Command::OpenPaths` 并有单测覆盖 |

## 3. v0.2.0 新能力专项抽查

| 能力 | 结论 | 实测观察与证据 |
| :--- | :---: | :--- |
| **9 个新格式打开** | PASS | 在同一目录依次打开并截屏 9 个内置正例：`formats9/sample.avif [1/9]`、`sample.dds [2/9]`、`sample.exr [3/9]`、`sample.hdr [4/9]`、`sample.jp2 [5/9]`、`sample.jxl [6/9]`、`sample.pcx [7/9]`、`sample.psd [8/9]`、`sample.svg [9/9]`（`shots/new-format-0…8.png`）；日志逐项记录 `decoded image … dims=`：avif 32×24、dds 8×8、exr 32×24、hdr 32×24、jp2 32×24、jxl 32×24、pcx 32×24、psd 16×16、svg 20×20（`logs/new-formats-decode-log.txt`）；EXIF 浮层显示对应格式名与尺寸，画面真实渲染无错误态 |
| **Meta Information 弹窗** | PASS | EXIF 浮层第 3 按钮与右键 `元数据信息…` 两入口均可打开；中文界面 `new-grouping-main` 等截图；英文 `new-meta-dialog-zh.png` 显示 文件（名称/路径/大小/修改时间）、图像（2560×1600/Jpeg/8 位/RGB/色彩空间/方向）、拍摄 EXIF（相机、型号、镜头、软件、时间、曝光、光圈、ISO 等）；`Copy All` 后 Toast `Meta information copied to clipboard`（`meta-copied-toast.png`），剪贴板为 577 字符分类文本（`logs/meta-copy-all-clipboard.txt`）；`Close` 按钮与 `Esc` 均关闭；中文界面与双语 FTL 同步（§5 I2） |
| **导航器缩略图胶片条** | PASS（1 个 P3 缺陷 -> `BL-057`） | 见 F1：有界 5 张缩略图懒加载、当前项高亮、点击同步列表/路径、随排序重排、**mixed 目录**中坏图项的缩略图请求完成后槽位仍为空白底色（等待 4.5s 后 `new-navigator-filmstrip-broken-after-wait.png` 仍无破损图标）。根因：`shell_thumbnails.rs::poll_thumbnail_frames` 只缓存有效帧、不记录失败，`strip_tile_status(true, None)` 恒为 `Decoding` → `placeholder_tile` 的 `Unavailable` 破损图标分支不可达，偏离 `ui-spec §5.2`。已登记 `BL-057`（P3，排期 `v0.2.1`），不影响解码/导航/内存安全 |
| **同名文件分组** | PASS | Settings → 查看与交互勾选「合并同名配对文件（RAW+JPG / PSD+CLIP）」即时生效并持久化 `group_paired_files=true`（`new-grouping-enabled-zh.png`、`logs/config` 抽查）；`group/` 目录：EXIF 浮层显示 `JPG + CR2` 徽章（`new-grouping-main-badge-zh.png`）；导航器列表显示 `PSD + CLIP`、`伴生文件（.clip）：暂不支持预览`、`JPG + CR2`、普通 `zz_single.png` 无徽章，胶片条显示对应缩略图（`new-grouping-navigator-zh.png`）；对 `DSC_0001.JPG` 按 `Delete` → 确认框标题「删除当前图片（同名分组检查）？」并列出同组受影响文件 `DSC_0001.JPG`、`DSC_0001.CR2` 及「仅删除主显示图片，不会静默删除任何副文件」说明（`new-grouping-delete-dialog-jpg-zh.png`）；`Esc` 取消后 5 个文件全部原样保留；对 `ART_0002.psd` 同样弹出并列出 `ART_0002.psd`、`ART_0002.clip`（`new-grouping-delete-dialog-psd-zh.png`），取消后文件完好 |
| **WIC HEIF/HEVC 运行时探测** | PASS（诚实提示路径） | 便携与安装态日志均记录 `HEIF/HEIC runtime availability: SystemExtensionInstalled`；打开 `heic/sample.heic` 不出进程内解码、不崩溃：错误态明确显示 `Cannot decode image: unsupported image: Microsoft HEIF decoder extension is installed on this system, but RookieView v0.2.0 only probes Windows WIC availability and does not decode HEIC pixels in-process yet; no bundled HEVC decoder is included` + `Use ←/→…`（`heic-probe-sample-error.png`）；`crates/rv-app/src/platform/wic_heif.rs` 单测覆盖缺失扩展提示文案 |

## 4. G–J 基础设施专项

| 用例 | 结论 | 实测观察与证据 |
| :--- | :---: | :--- |
| **G1** | PASS | **安装态**（`%TEMP%\rv-e5-v020\installed-test`，无 `portable.flag`）启动：日志写入 `%LOCALAPPDATA%\RookieView\logs\rookieview.log`（截图 `G1-installed-mode-dark-zh.png`），含 `RookieView starting: version=0.2.0 os=windows arch=x86_64 mode=installed debug=false`、`HEIF/HEIC runtime availability: SystemExtensionInstalled`、`Using GPU: NVIDIA GeForce GTX 1650`、`GPU backend initialized: Vulkan`；日志由 50,105 → 50,689 bytes（`logs/g1-installed-mode-log-tail.txt`）。**便携态**：日志只写 `<portable>\data\logs\rookieview.log` 且 `mode=portable`（全程便携验收期间安装态日志字节数未变，仅 G1 安装态启动后增加） |
| **G2** | PASS | 便携默认日志打开 `%TEMP%\rv-e5-v020\SECRET_PRIVATE_ALBUM\my_secret_photo.jpg` 与 0 字节 `secret_broken.png`（`G2-secret-default-en.png` / `G2-secret-broken-error-en.png`）：全文匹配 `SECRET_PRIVATE_ALBUM` / `my_secret_photo` / `secret_broken` 均 **0 命中**，仅 `path=<redacted>.jpg` / `path=<redacted>.png`（`logs/g2-default-redaction-check.txt`）；以 `--debug-log` 启动后日志出现 `debug=true` 与完整路径 `C:\…\SECRET_PRIVATE_ALBUM\my_secret_photo.jpg`（`logs/g2-debug-log-fullpath.txt`） |
| **G3** | PASS | 右键菜单 `Open Logs Folder` 点击后系统文件夹处理器 Arke 日志记录 `open from the folder handler … C:\Users\hui\AppData\Local\Temp\rv-e5-v020\portable\data\logs`、`listed 1 entries`、`shell window registered for …\portable\data\logs`（`logs/g3-arke-open-logs-tail.txt`）；`Reveal in Explorer` 同样成功定位到图片所在目录（§2 D2） |
| **H1–H3** | **BLOCKED（实机签名 mock）** / 契约层 PASS | `release` 二进制编译期内嵌生产 Ed25519 公钥，`UpdateChecker::with_public_key_b64` 仅在测试构建可用、无本地测试公钥或清单注入入口，无法为 H1–H3 实机构造可验签的 mock `channels.json` 来演示提示条/切换频道/Skip/冷却 UI（与 v0.1.4 验收同一边界，已登记 `BL-059`）。替代证据：`persistence_and_updater` **12 项测试全绿**，覆盖 `updater_v2_stable_channel_ignores_preview_and_selects_stable`、`updater_v2_preview_channel_picks_higher_of_stable_and_preview`、`updater_preview_never_downgrades_to_older_stable`、`updater_skipped_version_suppresses_auto_check_until_newer_release`、`updater_24h_cooldown_skips_network_unless_manual`、`updater_fails_closed_on_missing_tampered_or_wrong_key_signatures` 等；`logs/updater-tests.log` |
| **I1** | PASS | `i18n_contracts` 5 passed / 0 failed（§1）；新增 FTL 键（元数据弹窗、分组徽章/确认框、设置分组项）全部通过 AST 对齐与变量检查 |
| **I2** | PASS | 在 Settings → General 运行时点击 `简体中文`（无需重启）：标题栏、顶栏（书签/排序/缩放/HDR/图像/幻灯片/复制到/置顶）、EXIF 浮层（大小/信息/相机品牌…）、右键菜单、About、设置面板、元数据弹窗、规律说明全部即时切换且无豆腐块/漏翻（`I2-settings-general-zh.png`、`I2-main-zh.png`、`I2-context-menu-zh.png`、`I2-about-zh.png`、`I2-whats-new-v020-zh.png`、`I2-settings-view-input-zh.png`、`new-grouping-*`）；`What's New v0.2.0` 中文六条新增 + 两条变更与 `release-notes/v0.2.0.json` 一致；`config.json` 持久化 `language="zh-CN"` |
| **I3** | PASS | 简体中文 + 已载入图片 + 分组徽章/伴生说明，850/520/360 逻辑宽（`I3-zh-850w.png`/`I3-zh-850w-menu.png`、`I3-zh-520w.png`/`I3-zh-520w-menu.png`、`I3-zh-360w.png`/`I3-zh-360w-menu.png`）：菜单逐级隐藏、360 标题 `…` 截断符合预期、中文标签/说明换行完整无溢出；右键菜单在各宽度下自动钳位并完整可读 |
| **J1** | PASS（脚本静默）/ 交互向导未复点 | `scripts/qa/v011-shell-registration.ps1`（v0.2.0 setup）**19/19 PASS（Exit 0）**：Per-User 静默安装 `exit=0`，安装 `rookieview.exe`/`rookieview-cli.exe`/`unins000.exe` 且无 `portable.flag`；`Applications\rookieview.exe` + **19 ProgIDs** + **28 SupportedTypes 别名** + **28 OpenWithProgids** + Capabilities + **28 文件级联右键菜单** + Directory 级联菜单全部正确；28 个扩展名默认值（HKCR 与 HKCU\Classes）安装后未改变；`reg.exe query` 可见（`logs/v020-shell-registration.log`、`v020-shell-registration.json`）。交互式语言选择器与卸载可选清理路径沿用 v0.1.0 用户人工实测 |
| **J2** | PASS（脚本静默） | 同一脚本卸载：`unins000.exe /VERYSILENT` exit 0，全部 RookieView 键/值清理、28 个默认值不变、`%APPDATA%` 与 `%LOCALAPPDATA%` 哨兵数据保留、可执行文件与卸载器移除。`v012-updater-and-installer.ps1` 再次验证静默卸载移除程序并保留 `config.json` 哨兵 |
| **J3** | PASS | 便携版 `rookieview-cli.exe --version` 输出 `RookieView 0.2.0` 且运行前后 `HKCU\Software\RookieView` 与 `Applications\rookieview.exe` 均不存在；便携 `--version`/正常启动零注册表写入；安装态与便携态配置/日志目录互不污染（G1） |

## 5. 性能与导航脚本

| 脚本 / 指标 | 结果 | 实测 |
| :--- | :---: | :--- |
| `scripts/qa/s2-acceptance.ps1 -Runs 3` | **PASS 4/4（Exit 0）** | `--version` → `RookieView 0.2.0`；24MP 6000×4000 首帧 T-03：854.2 / 919.6 / 986.7 ms → **median 919.6 ms（≤1000）、worst 986.7 ms（≤1500）**；缩放注入 12 步/9 个不同值；残留 0（`s2-acceptance.json`、`logs/s2-acceptance.log`） |
| `scripts/qa/s3-acceptance.ps1` | **PASS 4/4（Exit 0）** | 12 张混合格式自然排序 fixtures；Startup `img2.png [2/12]`；End/Home/Left/Right/PageDown(+10)/PageUp(-10) 全命中；missing/corrupt 错误保护 2/2 存活且诊断标题可读；清理残留 0（`s3-acceptance.json`、`logs/s3-acceptance.log`） |
| `scripts/qa/v010-smoke.ps1 -Runs 3`（默认） | **FAIL（仅 T-03）** | 连续 3 次尝试：T-03 中位 **1290.1 / 1168.1 / 1107.8 ms**（限 ≤1000）FAIL；每次首启 863.6–879.1 ms 正常、第 2/3 次 1107.8–1296.0 ms；其余全绿。证据 `v010-smoke.json`、`v010-smoke-retry.json`、`v010-smoke-attempt3.json` 及对应日志 |
| `scripts/qa/v010-smoke.ps1 -Runs 5`（扩展采样） | **PASS（Exit 0）** | 首帧 861.1 / 1203.1 / 1108.1 / 925.3 / 872.0 ms → **median 925.3 ms（≤1000）、worst 1203.1 ms（≤1500）**；T-05 PeakWorkingSet **370.36 MiB（≤512）**；T-06 Vulkan 19 帧（GPU 18 + 1 cpu-fallback）**GPU 稳态 p95 8.153 ms（≤16.7）**；`Ctrl+滚轮` distinct=5、拖拽 pan events=6、`Esc` exitCode=0、Cleanup residual=0（`v010-smoke-runs5.json`、`logs/v010-smoke-runs5.log`） |
| 对照：官方 `v0.1.4` 同机同脚本 | PASS | `-Runs 3`：902.5 / 1250.1 / 894.8 → median 902.5 ms（worst 1250.1）；`-Runs 5`：880.3 / 945.0 / 940.2 / 885.1 / 836.7 → median 885.1 ms，worst 945.0；说明本机存在同类启动尖峰，但 v0.2.0 的第 2/3 次连续启动慢样本更集中（`v010-smoke-v014-control*.json`） |
| T-01/02/04/07/08 | 未重跑 | 沿用历史基线；本次实测覆盖 T-03/T-05/T-06 |

**判定**：T-05/T-06 与输入/清理全部达标；T-03 在 `-Runs 5` 中位与 `s2-acceptance` 中位均 ≤1000ms，但默认 `-Runs 3` 连续 3 次失败，表现为连续启动场景的启动抖动/疑似轻度回退（非稳定 PASS）。已登记 **`BL-058`** 并要求 `v0.2.1` 排查；作为发布已知性能风险显式披露，不宣称“T-03 已稳定零抖动通过”。

## 6. 打包、安装/卸载/关联与 v0.1.4 → v0.2.0 升级实测

### 6.1 本机 Windows 制品（`scripts/release/package-win.ps1 -Version 0.2.0`，Exit 0）

| 产物 | 字节数 | SHA-256 |
| :--- | ---: | :--- |
| `dist/RookieView-v0.2.0-win-x64-setup.exe`（Inno Setup 6） | 12,475,100 | `e0aa15c8b01594866fa4ddd7337d450507c8cf754e6c3c28692b89983ab3efc3` |
| `dist/RookieView-v0.2.0-win-x64.zip` | 15,731,029 | `ea127e400359b5248a604642d09773293919d73c0ce492c92767dae5c409a24d` |
| `dist/SHA256SUMS.txt` | 198 | `b3009c77310effbec88f33c9146fca42312b76e2bd99d8d904a4bb392a45331c` |

- setup 日志显示成功编译并包含双语语言文件、合规文档与指南；zip 便携包含 `rookieview.exe`、`rookieview-cli.exe`、`rookieview-updater.exe`、`portable.flag`、`LICENSE`、`NOTICE`、`THIRD_PARTY_NOTICES.md`、`THIRD_PARTY_LICENSES.txt`、`ATTRIBUTION.md`（`logs/package-win.log`）。
- 本机制品为当前 `main @ f19d38a` 产品代码构建；GitHub Actions 构建的官方发布资产哈希以 §10 为准。

### 6.2 安装/卸载/关联：`scripts/qa/v011-shell-registration.ps1` — **PASS 19/19**

见 §4 J1–J3；使用 `dist/RookieView-v0.2.0-win-x64-setup.exe` 与 `target/release/rookieview-cli.exe`，输出 `v020-shell-registration.json`。

### 6.3 静默升级与便携更新：`scripts/qa/v012-updater-and-installer.ps1` — **PASS 6/6**

- QA 脚本由本提交参数化：新增 `-OldVersion/-NewVersion`（默认 `0.1.4` → `0.2.0`）并将旧/新版本字符串、`--version` 参数、`last_seen_version` 与 `update-status.json` 断言改为动态（纯 ASCII、PowerShell 5.1/7 语法解析 0 错误）。
- 输入：官方 GitHub Release `v0.1.4` 制品（下载后与发布清单核对一致）：`RookieView-v0.1.4-win-x64-setup.exe` 9,910,072 B / `a7df6f270105c108455aaa10b3ff45fad14464cd11fc1250ea5af11e9d00ea44`；`RookieView-v0.1.4-win-x64.zip` 12,118,877 B / `e1c501b15b250f079306ff451594c5b1b638b2b36d167a8fdb776655d8891aa5`；新版本为 §6.1 本机 v0.2.0 制品。
- 实测结果（`logs/v020-updater-and-installer.log`、`v020-updater-and-installer.json`）：
  1. `v0.1.4` 静默 Per-User 安装到隔离临时目录 `exit=0`，其 `rookieview-cli.exe --version` 输出 `RookieView 0.1.4`；
  2. `/CURRENTUSER /VERYSILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS /RVPOSTUPDATE=1` 原地升级 `exit=0`，安装器自动重新启动应用；CLI 输出 `RookieView 0.2.0`；重命名前写入的 `config.json` 哨兵、未知字段 `future_unknown` 保留，重启后 `last_seen_version` 写为 `0.2.0`；安装的 exe 含 `RookieViewSingleMutex` AppMutex 名；`unins000.exe` 存在；
  3. `/VERYSILENT` 卸载 exit=0，程序文件/卸载器移除，用户 `config.json` 哨兵保留；
  4. 便携 zip 含 PE 子系统 2（GUI）且无 UPX 签名的 `rookieview-updater.exe`，含 `portable.flag`；
  5. 真实 `rookieview-updater.exe --version 0.2.0` 白名单替换 `rookieview.exe`：替换后哈希等于新制品，`portable.flag`、`data/library.db`、`user-note.txt` 哈希不变，`.old` 与 staged 白名单文件清理完成，新 exe 以 `--post-update` 启动成功。

### 6.4 环境还原

- 验收前备份了用户既有 `v0.1.3` 安装（程序目录、`config.json`、日志、开始菜单快捷方式与注册表导出，位于 `qa-cua/runs/2026-12-21-v0.2.0-full/backup/`）。
- 安装器 QA 期间临时卸载既有 `v0.1.3` 以隔离注册表前置条件；全部实测后已用官方 `v0.1.3` 安装包（SHA-256 `2bc39a17…` 与 v0.1.3 发布清单一致）恢复默认安装并还原 `config.json`（哈希与备份一致 `e9c2e355…`）与日志（34,058 B），确认 `rookieview-cli.exe --version` → `RookieView 0.1.3`、卸载项/关联/开始菜单快捷方式存在；测试临时目录、QA 进程与临时便携目录已清理，无残留 `rookieview` 进程。`D:\Demo\RookieViewPhotos` 演示相册保留供截图复现。

## 7. 文档、截图与双语 README 核查

- `docs/assets/` 重拍（均只截应用窗口、使用无版权演示图与干净路径 `D:\Demo\RookieViewPhotos\`，无个人用户名路径）：
  - `preview-dark.png`（深色主题 v0.2.0、EXIF 三按钮浮层、底部悬浮栏）
  - `preview-dual-page.png`（浅色双页 L→R）
  - `preview-navigator-zh.png`（简体中文文件导航器网格 + 新缩略图胶片条）
  - `preview-meta-info-zh.png`（新增：元数据信息弹窗）
  - `preview-settings-zh.png`（设置 → 查看与交互，含同名文件分组开关）
- `README.md` 与 `README.zh-CN.md` 已同步至 `v0.2.0`：版本徽章/阶段、平台状态、截图与说明文字、19 种内置格式与限制边界（AVIF/JXL/HEIC/RAW）、元数据弹窗、胶片条、同名分组、19 ProgID/28 扩展名 shell 集成、新版安装包/便携包文件名、Roadmap 与 `v0.2.1` 行、Linux 暂缓说明。
- `CHANGELOG.md` 新增 `[0.2.0]`；`docs/project/roadmap.md`、`docs/index.md`、`docs/project/README.md` 更新状态与链接；`docs/project/backlog.md` 新增 `BL-057`–`BL-059`、闭合 `BL-027` 并标注 `BL-035` v0.2.0 增量交付；`docs/SHA256SUMS.txt` 刷新。
- 新增/更新链接均指向仓库内存在文件；`release-notes/v0.2.0.json` 的中英双语条目与本记录一致。

## 8. 独立审查、未覆盖边界与遗留项

- **独立审查**：产品代码的 `dual-round-review` Full 已在 E-5 上一阶段完成——R1 红队发现 `P0-1` PSD sanitize、`P1-1` AVIF 首轮加固；R2 元架构师首轮 `BLOCKED`（AVIF `P1-A` 残留绕过 + JXL `P2-A` 回归），二轮终审 **`APPROVED (remaining P0/P1 = 0)`**（详见 [计划](plans/2026-12-20-v0.2.0-plan.md) 检查点与 `qa-cua/runs/2026-12-21-linux-r1fix/report.md`）。本轮 E-5 仅改动 QA 脚本参数化、文档与截图，未新增/修改生产 Rust 代码，因此未重新触发完整双轮审查；修改后的 QA 脚本已独立实跑通过 6/6。
- **未验证 / 限制（不宣称 PASS）**：
  1. **H1–H3 实机签名 mock 频道 UI**：release 二进制内嵌生产公钥、无本地注入，仅单测覆盖（`BL-059`）。
  2. **F4 (b) 文件夹拖放 / (c) 多选拖放**：本轮系统注入未能让 Arke 对文件夹/多选启动 OLE 拖拽；(a) 单图与 (d) 坏图 + 恢复已实测。沿用 v0.1.0 用户人工复测记录。
  3. **J1/J2 交互式安装向导语言选择与卸载“是/否”交互路径**：本轮为静默安装/卸载脚本与升级自动重启实测；交互向导沿用历史人工验收。
  4. **Linux `K3` 视觉/交互**：按 `BL-024` 暂缓；WSL2 仅 `K1`/`K2`/fuzz 冒烟。`K1` 与 fuzz 为本轮之前已归档节点证据，未在最终提交重新启动 WSL2。
  5. **T-01/02/04/07/08** 未重跑；**T-03 默认 3-run 连续失败 3 次**（`BL-058`），`-Runs 5` 与 `s2-acceptance` 中位通过。
  6. **E4 帧计数 `2/2`** 为既有流式解码提示缺失限制（v0.1.0 基线已有），未在 `v0.2.0` 修复。
- **新登记遗留项（Open，`v0.2.1`）**：
  - `BL-057`（P3）：导航器胶片条失败缩略图不显示破损图标（空白占位）。
  - `BL-058`（性能）：`v010-smoke -Runs 3` T-03 中位 1107.8–1290.1ms 三次失败；`-Runs 5` 中位 925.3ms 通过；与 `BL-005` 同类连续启动抖动，需排查。
  - `BL-059`（可测性）：release 更新器无法注入本地测试签名清单。
  - 原有 `BL-047`（RAW 拆 `v0.2.1`）、`BL-049`–`BL-056` 保持 Open，按计划排期。
- **非阻断观察**：① 错误态 EXIF 浮层显示原始 `Modified unix:<秒>` 而非本地时间（`new-mixed-broken-error.png`、`new-navigator-filmstrip-with-broken-thumb.png`），信息可读但不友好；② `Copy to` 成功后 Toast 与面板内提示重叠短暂遮挡面板标题（`F2-copy-to-done.png`）；③ 暗色/亮色下默认 `theme=system` 跟随系统浅色外观，按需切 Dark/Light 正常。

## 9. 结论与放行建议

- Tier 0 自动化门禁全绿、双轮独立审查对产品代码已签出 Zero Blockers；v0.2.0 新格式、元数据弹窗、胶片条、同名分组、WIC 探测、安装器关联/升级/便携更新、双语与文档截图均实机通过。
- 遗留为 **1 个 P3 UI 缺陷（`BL-057`）、1 个既有启动抖动类性能告警（`BL-058`）、1 个测试可注入性限制（`BL-059`）** 与少量受工具/历史边界限制的未复测子项（§8），均不影响解码正确性、数据安全、许可证合规与安装升级主链路；建议按计划以已知遗留项发布 `v0.2.0` 并在 `v0.2.1` 优先处理 `BL-057`/`BL-058`。
- 正式封版：`main` 提交本验收记录与文档/截图提交后打 annotated tag `v0.2.0` 并推送；后续回填 §10。

## 10. GitHub Release 发布记录（2026-12-22 回填）

- **提交 / Tag**：发布内容提交 `main` @ `9ab9d16`（`docs(release): record v0.2.0 E-5 acceptance…`）；annotated tag `v0.2.0`（tag object `adfc1e7` → commit `9ab9d16`），已推送 `origin/main` 与 `origin/tag: v0.2.0`。
- **CI 修复提交**：首次 tag 触发的 Release run [50855256533](https://github.com/CodingRookie98/RookieView/actions/runs/50855256533) 与 CI run 50855251603 中，Windows x64 与 License Gate 成功，但 Linux x64 作业在 `Install NASM 2.16.x` 步骤失败（Ubuntu 托管 runner 的 apt `nasm` 已升级为 `3.01-1`，不满足版本断言 `NASM version 2.16.`；与本产品代码无关）。随后提交 `5d9fed0`（`fix(ci): build pinned NASM 2.16.03 from verified source on Linux runners`）在 `ci.yml` 与 `release.yml` 的 Linux 作业中改为下载官方 `nasm-2.16.03.tar.xz`（SHA-256 `1412a1c760bbd05db026b6c0d1657affd6631cd0a63cddb6f73cc6d4aa616148`）校验后在 `RUNNER_TEMP` 源码构建并加入 `GITHUB_PATH`；Windows 作业继续固定 Chocolatey NASM 2.16.3。旧 run 保留为失败历史，未删除/改写 tag。
- **最终 CI**：[run 50856101999](https://github.com/CodingRookie98/RookieView/actions/runs/50856101999)（`push main` @ `5d9fed0`）结论 **success**（Windows x64、Linux x64、License & Advisory Gate 全成功）。
- **最终 Release workflow**：从 `main` @ `5d9fed0` 通过 `workflow_dispatch` 传入 `tag=v0.2.0`（检出 tag 的源码 `9ab9d16`，使用已修复的 workflow 定义）：[run 50856155528](https://github.com/CodingRookie98/RookieView/actions/runs/50856155528) 结论 **success** — `Windows x64 release artifacts`、`Linux x64 release tarball`、`Publish GitHub release and rolling update manifest` 三作业均成功。
- **GitHub Release**：<https://github.com/CodingRookie98/RookieView/releases/tag/v0.2.0>（`draft=false`、`prerelease=false`，发布时间 `2026-12-21T17:34:27Z`）。

| 官方发布资产（CI 构建，以此为准） | 字节数 | SHA-256 |
| :--- | ---: | :--- |
| `RookieView-v0.2.0-win-x64-setup.exe` | 12,471,039 | `441ecb5c6d90fb67611ce2ef9464fa44e5918b446b055c4a9901b4107df11ff7` |
| `RookieView-v0.2.0-win-x64.zip` | 15,723,678 | `dd61405a4335011066abcef48c467f6896232864f5a38e10ae0ca1e4c2e93e25` |
| `RookieView-v0.2.0-linux-x64.tar.gz` | 16,259,783 | `08fc669dc27c0900b0466283883e5e30203fc4776f0b584dedf00a6999d5d3bc` |
| `SHA256SUMS.txt` | 299 | `7db13442ada4303d5553f11aa5e4f865b357ea94b2540fe4d25fa29d5456b491` |

- **资产复核**：下载全部 v0.2.0 Release 资产到 `qa-cua/runs/2026-12-21-v0.2.0-full/release-verify/v020/`，按 `SHA256SUMS.txt` 逐项校验 → **三条全部 match=True**；GitHub API `assets[].digest` 与上表一致。本机 §6.1 指纹为本地 Inno Setup 构建，官方资产以本表为准。
- **滚动更新清单复核**：下载 `update-manifest` 的 `channels.json`（6,791 bytes）与 `channels.json.sig`（89 bytes base64 → 64 bytes 二进制）：`schema_version=2`、`generated_at=2026-12-21T17:34:28Z`，`stable` 通道 `version=0.2.0`（无 preview 条目），`assets` 三项 `windows-x64-installer` / `windows-x64-portable` / `linux-x64-tarball` 的 URL、size 与 SHA-256 与上表逐一一致；使用 `crates/rv-core/src/update.rs` 编译期内嵌公钥（`fWo0IMuKQCYcGpcfGgIRSOiCPOqe9Xbmhsk2/zUV0SM=`）构造 PEM 执行 `openssl pkeyutl -verify -pubin -rawin` → **`Signature Verified Successfully`**（`release-verify/sig-verify.txt`、`release-verify/update-manifest/`）。
- **说明**：验收期间实测的官方 `v0.1.4` 输入制品哈希（§6.3）与 v0.1.4 发布清单一致；`v0.2.0` 标签未移动，CI 修复与本文档回填作为 tag 之后的 `main` 提交保留。
