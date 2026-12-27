# RookieView — 简体中文 (Simplified Chinese)
# SPDX-License-Identifier: GPL-3.0-only

## 空状态与窗口标题
empty-open-prompt = RookieView v{ $version } — 请打开图片文件或文件夹
empty-no-supported-images = 当前文件夹中没有受支持的图片

## 顶部菜单栏
menu-file = 文件
menu-exif = EXIF
menu-gps = GPS
menu-bookmarks = 书签
menu-group = 排序
menu-zoom = 缩放
menu-hdr-checked = HDR（开）
menu-hdr-unchecked = HDR
menu-image = 图像
menu-slideshow = 幻灯片
menu-copy-to = 复制到
menu-pin = 置顶
menu-open = 打开…
menu-open-logs = 打开日志文件夹
menu-check-updates = 检查更新
menu-settings = 设置…

## 顶部面板（标题、分组与控件）
panel-title-bookmarks = 书签
panel-title-copy-to = 复制到照片文件夹
panel-title-image = 图像与显示
panel-title-zoom = 缩放
panel-title-sort = 排序与分组
panel-title-slideshow = 幻灯片

panel-section-fit = 适应模式
panel-fit-window = 适应窗口 (9)
panel-fit-width = 适应宽度 (8)
panel-fit-height = 适应高度
panel-fit-actual = 原始大小 (0)
panel-fit-stretch = 拉伸小图 (Z)

panel-section-reading-window = 阅读与窗口
panel-mode-summary = 模式：{ $mode }
panel-mode-single = 单页
panel-mode-dual-ltr = 双页 从左到右
panel-mode-dual-rtl = 双页 从右到左
panel-mode-dual-ltr-key = 双页 从左到右 (7)
panel-mode-dual-rtl-key = 双页 从右到左 (6)
panel-mode-cover-sep = 封面独立显示 (Shift+S)
panel-spread-indicator = 跨页 [{ $group }/{ $total }]
panel-spread-none = 跨页 [—]

panel-section-window-chrome = 窗口与界面
panel-win-always-on-top = 窗口置顶 (Ctrl+A)
panel-win-mini-title = 迷你标题栏
panel-win-hide-chrome = 隐藏界面边框
panel-win-new-window = 新建窗口

panel-section-resample = 重采样滤镜
panel-resample-bilinear = 双线性
panel-resample-bicubic = 双三次
panel-resample-lanczos3 = Lanczos3

panel-section-transform = 图像变换
panel-transform-ccw = 逆时针
panel-transform-cw = 顺时针
panel-transform-180 = 180°
panel-transform-flip-h = 水平翻转
panel-transform-flip-v = 垂直翻转
panel-transform-reset = 重置

panel-zoom-current = 当前缩放：{ $pct }%
panel-zoom-fit = 适应窗口

panel-sort-name-asc = 名称 ↑
panel-sort-name-desc = 名称 ↓
panel-sort-modified-asc = 修改时间 ↑
panel-sort-modified-desc = 修改时间 ↓
panel-sort-taken-asc = 拍摄时间 ↑
panel-sort-taken-desc = 拍摄时间 ↓
panel-sort-created-asc = 创建时间 ↑
panel-sort-created-desc = 创建时间 ↓
panel-sort-size-asc = 大小 ↑
panel-sort-size-desc = 大小 ↓
panel-sort-type-asc = 类型 ↑
panel-sort-type-desc = 类型 ↓

panel-slideshow-playing = 正在播放：每 { $secs } 秒切换
panel-slideshow-stopped = 已停止
panel-slideshow-stop = 停止
panel-slideshow-interval = { $secs } 秒
panel-slideshow-badge = 幻灯片：{ $secs } 秒

## 底部悬停工具栏
hover-open = 打开
hover-select = 浏览
hover-lock = 锁定
hover-locked = 已锁定
hover-zoom-pct = { $pct }%

## EXIF 浮层与剪贴板
exif-unknown-name = 未知文件
exif-secondary-header = 副图：{ $name }
exif-modified = 修改时间
exif-size = 大小
exif-info = 信息
exif-image-fallback = 图像
exif-zoom = 缩放
exif-make = 相机品牌
exif-model = 相机型号
exif-software = 软件
exif-taken = 拍摄时间
exif-exposure = 曝光时间
exif-aperture = 光圈
exif-iso = ISO
exif-focal = 焦距
exif-copied-toast = EXIF 元数据已复制到剪贴板
exif-copy-primary = 主图
exif-copy-secondary = 副图
exif-copy-file = 文件：{ $name }
exif-copy-size-bytes = 大小：{ $bytes } 字节
exif-copy-dimensions = 尺寸：{ $width }x{ $height }
exif-copy-make = 相机品牌：{ $make }
exif-copy-model = 相机型号：{ $model }
exif-copy-taken = 拍摄时间：{ $taken }
exif-copy-exposure = 曝光时间：{ $exposure }
exif-copy-aperture = 光圈：{ $aperture }
exif-copy-iso = ISO：{ $iso }
exif-copy-focal = 焦距：{ $focal }

## 右键菜单
ctx-sort-by-name = 按名称排序
ctx-rotate = 旋转
ctx-rotate-ccw = 逆时针
ctx-rotate-cw = 顺时针
ctx-image = 图像…
ctx-hdr = HDR
ctx-hdr-checked = HDR（开）
ctx-zoom = 缩放…
ctx-slideshow = 幻灯片…
ctx-bookmarks = 书签…
ctx-exif = EXIF 信息
ctx-show-chrome = 显示界面边框
ctx-hide-chrome = 隐藏界面边框
ctx-copy-path = 复制路径
ctx-path-copied-toast = 文件路径已复制到剪贴板
ctx-reveal-explorer = 在文件管理器中定位
ctx-open-external = 使用外部编辑器打开
ctx-copy-to-photo-folder = 复制到照片文件夹…
ctx-delete = 删除…
ctx-about = 关于
ctx-exit = 退出

## OSD 与提示条
osd-boundary-first = 已是第一张 — ↑ 上一文件夹
osd-boundary-last = 已是最后一张 — ↓ 下一文件夹
osd-zoom = 缩放：{ $pct }%
osd-reading-single = 阅读模式：单页
osd-reading-dual-ltr = 阅读模式：双页（从左到右）
osd-reading-dual-rtl = 阅读模式：双页（从右到左）
osd-slideshow-started = 幻灯片：{ $secs } 秒
osd-slideshow-stopped = 幻灯片已停止
osd-copied-to-folder = 已复制到 { $name }
osd-moved-to-folder = 已移动到 { $name }
osd-copied-with-companions-skipped = 已复制到 { $name }；伴生文件保持原位，未连带复制：{ $names }
osd-moved-with-companions-skipped = 已移动到 { $name }；伴生文件保持原位，未连带移动：{ $names }
gps-unavailable-toast = 当前图片没有 GPS 位置信息
osd-no-next-folder = 没有下一个图片文件夹
osd-no-prev-folder = 没有上一个图片文件夹

## 错误状态
error-open-image = 无法打开图片：{ $error }
error-decode-image = 无法解码图片：{ $error }
error-decode-hint = 请按 ←/→ 切换到其他图片
error-copy-failed = 复制失败：{ $error }
error-move-exists = 移动失败：目标文件夹中已存在同名文件
error-move-failed = 移动失败：{ $error }
error-window-title = RookieView 错误：{ $error }

## 弹窗与工具对话框
dialog-close = 关闭
dialog-cancel = 取消
dialog-open = 打开

dialog-about-title = 关于 RookieView
dialog-about-version = RookieView v{ $version }
dialog-about-author = 作者：{ $author }
dialog-about-repo = 开源仓库
dialog-about-license = 开源协议：GPL-3.0-only
dialog-about-stack = 技术栈：Rust + GPUI + wgpu
dialog-about-tagline = 纯净、高速的桌面图像浏览器。
dialog-about-open-logs = 打开日志文件夹

dialog-bookmarks-title = 书签
dialog-bookmarks-add = + 收藏当前图片
dialog-bookmarks-empty = 暂无已保存的书签。

dialog-filenav-title = 选择图片
dialog-filenav-count-empty = 0 个文件
dialog-filenav-count = [{ $current }/{ $total }]（共 { $total } 个文件）
dialog-filenav-list = 列表
dialog-filenav-grid = 网格
dialog-filenav-sort-name = 名称
dialog-filenav-sort-date = 日期
dialog-filenav-sort-size = 大小
dialog-filenav-sort-type = 类型
dialog-filenav-current = 当前
dialog-filenav-empty = 当前文件夹中没有图片。
dialog-filenav-showing = 显示第 { $start }–{ $end } 项，共 { $total } 项

dialog-photofolders-title = 复制到照片文件夹
dialog-photofolders-empty = 请在 config.json 中配置 photo_folders
dialog-photofolders-move = 移动
dialog-photofolders-open = 打开

## 双频道更新提示
update-available = 发现新版本：v{ $version }
update-channel-stable = [稳定版]
update-channel-preview = [预览版]
update-release-notes = 查看发布说明
update-skip-version = 跳过此版本
update-dismiss = 关闭
update-check-now = 立即检查更新
update-include-preview = 接收预览版更新
update-status-checking = 正在检查更新…
update-status-up-to-date = 当前已是最新版本 (v{ $version })。
update-status-failed = 检查更新失败：{ $error }

## 设置与偏好
settings-language-label = 界面语言
settings-language-auto = 跟随系统
settings-language-en = English
settings-language-zh-cn = 简体中文
settings-theme-label = 界面主题
settings-theme-system = 跟随系统
settings-theme-dark = 深色
settings-theme-light = 浅色
settings-update-channel-label = 更新频道
settings-update-channel-stable = 正式版 (Stable)
settings-update-channel-preview = 预览版 (Preview)
settings-open-logs = 打开日志文件夹

## v0.1.2 设置弹窗
dialog-settings-title = 设置
settings-section-general = 通用
settings-section-view-input = 查看与交互
settings-section-photo-folders = 照片文件夹
settings-section-updates = 更新
settings-section-diagnostics = 诊断
settings-more-categories = 后续版本将提供更多分类
settings-slot-decoding = 解码（即将推出）
settings-slot-color-hdr = 色彩与 HDR（即将推出）
settings-slot-associations = 文件关联（即将推出）
settings-slot-context-menu = 右键菜单（即将推出）
settings-slot-shortcuts = 快捷键（即将推出）
settings-instant-apply-hint = 本页选项更改后立即生效。
settings-restart-required = 需重启生效
settings-restart-section = 启动期设置
settings-restart-now = 立即重启
settings-input-profile-label = 输入方案
settings-input-profile-default = BandiView 默认
settings-input-profile-classic = 经典缩放
settings-delete-mode-label = 默认删除方式
settings-delete-mode-recycle = 移至回收站
settings-delete-mode-permanent = 永久删除
settings-confirm-delete-to-trash = 移至回收站前确认
settings-confirm-delete-permanent-note = 永久删除始终需要确认，无法关闭。
settings-esc-action-label = Esc 键行为
settings-esc-exit-app = 退出应用
settings-esc-exit-fullscreen-only = 仅退出全屏
settings-esc-exit-fullscreen-then-app = 先退出全屏，再退出应用
settings-nav-boundary-label = 文件夹边界行为
settings-nav-boundary-stop = 停止并提示
settings-nav-boundary-wrap = 循环翻页
settings-photo-folders-count = 已配置文件夹：{ $count } / { $max }
settings-photo-folders-limit = 已达上限（20 个）
settings-photo-folders-add = 添加文件夹…
settings-photo-folders-empty = 尚未配置照片文件夹。
settings-update-mode-label = 更新自动化
settings-update-mode-check = 自动检查更新
settings-update-mode-download = 后台自动下载并校验更新
settings-update-mode-apply = 退出 RookieView 时自动应用已校验的更新
settings-update-mode-note = 按机器安装（Per-Machine）模式下，退出时自动应用会降级为提示，以避免意外弹出 UAC；下载仍会完成并提示安装。
settings-open-update-dialog = 打开更新详情
settings-update-advanced-show = 显示高级选项
settings-update-advanced-hide = 收起高级选项
settings-update-manifest-url = 更新清单 URL
settings-update-manifest-reset = 恢复官方 URL
settings-debug-log-label = 启用详细调试日志
settings-gpu-budget-label = GPU 瓦片缓存预算
settings-prefetch-budget-label = 预取缓存预算
update-status-up-to-date-settings = 当前已是最新版本。
update-downloading-progress = 正在下载 v{ $version }… { $percent }
update-ready-to-install = 更新 v{ $version } 已校验，可安装。
update-install-failed = 更新失败：{ $error }
update-view-details = 查看详情 / 更新

## v0.1.2 更新弹窗与 What's New
dialog-update-title = RookieView 更新
update-dialog-heading = RookieView v{ $version } { $channel }
update-dialog-size = 下载大小：{ $size }
update-size-unknown = 未知
update-notes-unavailable = 此版本没有可用的更新说明，请打开发布页面查看详情。
release-notes-added = 新增
release-notes-changed = 变更
release-notes-fixed = 修复
update-download-and-install = 下载并安装
update-download-progress = { $percent } — { $downloaded } / { $total }
update-preparing-download = 正在准备下载…
update-cancel-download = 取消下载
update-restart-and-update = 重启并更新
update-later = 稍后
update-retry-download = 重试下载
whats-new-title = RookieView v{ $version } 新功能
whats-new-title-generic = RookieView 新功能
whats-new-subtitle = 本次更新亮点：
whats-new-got-it = 知道了
whats-new-full-changelog = 查看完整更新日志
whats-new-banner = 已更新至 v{ $version }
whats-new-view-changes = 查看变更
whats-new-dismiss = 忽略
dialog-about-open-settings = 打开设置
dialog-about-whats-new = 查看当前版本变更

## v0.1.3 删除当前图片
delete-dialog-title-trash = 移至回收站？
delete-dialog-title-permanent = 永久删除此图片？
delete-dialog-file-line = 文件：{ $name }
delete-dialog-message-trash = 图片将移至系统回收站，可随时从回收站还原。
delete-dialog-message-permanent = 此操作会从磁盘永久删除该文件，且无法恢复。
delete-dialog-dont-ask = 以后移至回收站时不再提示
delete-dialog-confirm-trash = 移至回收站
delete-dialog-confirm-permanent = 永久删除
delete-dialog-trash-unsupported-title = 无法移至回收站
delete-dialog-trash-unsupported-message = 当前位置不支持系统回收站（例如可移动驱动器、网络位置，或禁用了回收站的卷）。文件尚未删除。你可以取消，或选择永久删除。
delete-moved-to-trash-toast = 已移至回收站
delete-permanently-toast = 已永久删除
delete-failed-toast = 删除失败：{ $error }

## v0.2.0 E-3 元数据信息
meta-dialog-title = 元数据信息
meta-section-file = 文件
meta-section-image = 图像
meta-section-exif = 拍摄 / EXIF
meta-section-notes = 版权与备注
meta-label-file-name = 名称
meta-label-file-path = 路径
meta-label-file-size = 大小
meta-label-file-modified = 修改时间
meta-label-dimensions = 宽 × 高
meta-label-format = 格式
meta-label-bit-depth = 位深
meta-label-pixel-format = 像素格式
meta-label-color-space = 色彩空间
meta-label-orientation = 方向
meta-label-camera-make = 相机制造商
meta-label-camera-model = 相机型号
meta-label-lens-model = 镜头型号
meta-label-software = 软件
meta-label-taken = 拍摄时间
meta-label-exposure = 曝光时间
meta-label-aperture = 光圈
meta-label-iso = ISO
meta-label-focal = 焦距
meta-label-exposure-program = 曝光程序
meta-label-metering-mode = 测光模式
meta-label-flash = 闪光灯
meta-label-white-balance = 白平衡
meta-label-artist = 作者
meta-label-copyright = 版权
meta-label-gps = GPS
meta-value-missing = —
meta-value-dimensions = { $width } × { $height }
meta-value-bit-depth = { $bits } 位
meta-copy-all = 复制全部
meta-copied-toast = 元数据信息已复制到剪贴板
meta-open-in-map = 在地图中打开
meta-copy-section = [{ $title }]
meta-copy-row = { $label }：{ $value }
ctx-meta-info = 元数据信息…

## v0.2.0 E-3 同名文件分组
group-badge-label = { $primary } + { $companions }
group-sidecar-not-previewable = 伴生文件（{ $ext }）：暂不支持预览
settings-group-paired-label = 同名文件分组
settings-group-paired-files = 合并同名配对文件（RAW+JPG / PSD+CLIP）
settings-group-paired-note = 开启后，配对文件会显示轻量组标签；伴生 .clip 文件暂不支持预览，删除确认框会始终列出所有同组文件。
delete-dialog-grouped-title = 删除当前图片（同名分组检查）？
delete-dialog-grouped-files-label = 同组受影响文件：
delete-dialog-grouped-preserve-note = 同组伴生文件（如 RAW 或 .clip）将安全保留：当前仅删除主显示图片，不会静默删除任何副文件。

## v0.2.3 结构化错误本地化、RAW 优先分组与诊断包导出
error-kind-io-not-found = 找不到该图片文件
error-kind-io-permission-denied = 没有读取该文件的权限
error-kind-io-other = 文件读取失败
error-kind-unsupported-format = 不支持的图片格式
error-kind-heif-wic-installed = 暂不支持解码 HEIF/HEIC（已检测到系统 WIC 扩展）
error-kind-heif-wic-missing = 打开 HEIF/HEIC 需要安装系统 HEIF/HEVC 图像扩展
error-kind-heif-unsupported-platform = 当前平台不支持 HEIF/HEIC 解码
error-kind-raw-plugin-missing = RAW 解码组件（LibRaw）缺失或不可用
error-kind-raw-host-timeout = RAW 解码子进程超时
error-kind-raw-host-crashed = RAW 解码子进程异常退出
error-kind-too-large-file = 文件体积超出安全限制
error-kind-too-large-dimensions = 图片宽高尺寸超出最大限制
error-kind-too-large-pixels = 图片总像素数超出安全限制
error-kind-too-large-memory = 图片解码所需内存超出安全预算
error-kind-decode-empty = 图片文件内容为空
error-kind-decode-format-mismatch = 文件内容与扩展名格式不匹配
error-kind-decode-corrupt = 图片数据已截断或损坏
error-kind-decode-unsupported-variant = 不支持的图片色彩模式、位深或压缩子格式
error-kind-cancelled = 已取消加载该图片

settings-grouping-pref-label = RAW+JPEG 主图优先
settings-grouping-pref-jpeg-first = JPEG 优先
settings-grouping-pref-raw-first = RAW 优先

settings-export-diagnostics = 导出脱敏诊断包
diagnostics-export-success-toast = 已导出脱敏诊断包：{ $file }
diagnostics-export-success-debug-toast = 已导出诊断包（{ $file }）。当前已开启详细调试日志，分享前请先复核压缩包内的文件路径信息。
diagnostics-export-failed-toast = 导出诊断包失败：{ $error }

panel-section-filter = 图像滤镜
panel-filter-none = 无
panel-filter-soften = 柔化
panel-filter-soften-sharpen = 柔化并锐化
panel-section-color-adjust = 色彩效果与精细调整
panel-color-invert = 反相
panel-color-normal = 原色
panel-color-grayscale = 灰度
panel-color-sepia = 棕褐
panel-adjust-brightness = 亮度
panel-adjust-contrast = 对比度
panel-adjust-saturation = 饱和度
panel-adjust-gamma = 伽马
panel-adjust-exposure = 曝光 EV
panel-adjust-decrease = -
panel-adjust-increase = +
panel-adjust-reset = 重置色彩调整
panel-section-color-management = 色彩管理与 HDR 色调映射
panel-icc-mode = ICC 色彩管理模式
panel-icc-off = 关闭
panel-icc-srgb = sRGB
panel-icc-monitor = 显示器色彩空间
panel-icc-monitor-fallback = 显示器模式使用当前显示器 ICC 配置；不可用时安全回退至 sRGB。
panel-tone-map = HDR → SDR 色调映射
panel-tone-map-bt2408 = BT.2408
panel-tone-map-reinhard = Reinhard
panel-tone-map-clip = 裁切
panel-zoom-section-fine = 精细缩放步进
panel-zoom-minus = -1%
panel-zoom-plus = +1%
panel-zoom-section-presets = 快捷倍率与适应
panel-zoom-preset-25 = 25%
panel-zoom-preset-50 = 50%
panel-zoom-preset-100 = 100%
panel-zoom-preset-150 = 150%
panel-zoom-preset-200 = 200%
panel-zoom-preset-400 = 400%
panel-zoom-fit-width = 适应宽度
panel-zoom-fit-height = 适应高度
panel-zoom-section-locks = 翻页锁定
panel-zoom-fix-level = 固定缩放级别（Ctrl+K）
panel-zoom-fix-scroll = 固定滚动位置
osd-color-mode-off = ICC 色彩管理模式：关闭
osd-color-mode-srgb = ICC 色彩管理模式：sRGB
osd-color-mode-monitor = ICC 色彩管理模式：显示器（无可用 ICC 时安全回退 sRGB）
osd-fix-zoom-on = 固定缩放级别：开启
osd-fix-zoom-off = 固定缩放级别：关闭
meta-label-icc-mode = ICC 色彩管理模式
meta-label-max-cll = MaxCLL（最大内容亮度）
meta-label-max-fall = MaxFALL（最大帧平均亮度）
meta-value-pixel-format-rgba8 = RGBA8
meta-value-pixel-format-rgba16f = RGBA16F 线性光
meta-value-color-srgb = sRGB
meta-value-color-icc = { $name }（ICC）
meta-value-color-embedded-icc = 嵌入 ICC 配置
meta-color-primaries-bt709 = Rec.709
meta-color-primaries-display-p3 = Display P3
meta-color-primaries-adobe-rgb = Adobe RGB
meta-color-primaries-dci-p3 = DCI-P3
meta-color-primaries-bt2020 = Rec.2020
meta-color-primaries-unknown = sRGB
meta-color-transfer-pq = PQ
meta-color-transfer-hlg = HLG
meta-value-color-linear-hdr = 线性 { $primaries }（HDR）
meta-value-color-hdr-cicp = { $primaries } { $transfer }（cICP）
meta-value-color-hdr = { $primaries }（HDR）
meta-value-icc-mode-off = 关闭
meta-value-icc-mode-srgb = sRGB
meta-value-icc-mode-monitor = 显示器色彩空间
meta-value-nits = { $value } cd/m²
meta-value-color-linear-sdr = 线性 { $primaries }

## v0.4.0 日常文件操作、剪贴板、重命名与外部编辑器
ctx-copy-image = 复制图像
ctx-save-visible = 另存可见图…
ctx-rename = 重命名…
ctx-paste = 从剪贴板粘贴
clipboard-image-copied-toast = 图像已复制到剪贴板
clipboard-image-pasted-toast = 已从剪贴板粘贴图像
clipboard-empty-toast = 剪贴板为空
clipboard-unsupported-toast = 剪贴板中没有图像或存在的文件路径
clipboard-path-unavailable-toast = 剪贴板图像没有可复制的文件路径
error-copy-image-failed = 复制图像失败：{ $error }
error-clipboard-decode-failed = 解码剪贴板图像失败：{ $error }
visible-image-saved-toast = 已保存可见图：{ $name }
error-save-visible-failed = 保存可见图失败：{ $error }
clipboard-pasted-image-label = 剪贴板图像
rename-dialog-title = 重命名图像
rename-dialog-label = 新文件名
rename-dialog-confirm = 重命名
rename-dialog-hint = Enter 确认重命名 · Esc 取消
rename-succeeded-toast = 已重命名为 { $name }
rename-succeeded-companions-skipped-toast = 已重命名为 { $name }；伴生文件保留原名：{ $names }
rename-unavailable-toast = 剪贴板图像需先保存后才能重命名
error-rename-failed = 重命名失败：{ $error }
rename-error-empty = 文件名不能为空
rename-error-dot-entry = 文件名不能为“.”或“..”
rename-error-separator = 文件名不能包含路径分隔符
rename-error-invalid-char = 文件名包含无效字符：{ $char }
rename-error-trailing = 文件名不能以点或空格结尾
rename-error-reserved = 这是 Windows 保留设备名
external-editor-unconfigured-toast = 尚未配置外部编辑器，请在“设置 → 通用”中选择可执行文件。
external-editor-clipboard-image-toast = 剪贴板图像需先保存后才能用外部编辑器打开
error-external-editor-failed = 外部编辑器启动失败：{ $error }
settings-external-editor-label = 外部编辑器（Ctrl+E）
settings-external-editor-none = 未配置
settings-external-editor-choose = 选择编辑器…
settings-external-editor-clear = 清除
settings-external-editor-hint = 按 Ctrl+E 会用所选程序直接打开当前图片路径（不经过命令行解释器）。
osd-slideshow-repeat-on = 幻灯片重复：开
osd-slideshow-repeat-off = 幻灯片重复：关
osd-slideshow-shuffle-on = 幻灯片随机：开
osd-slideshow-shuffle-off = 幻灯片随机：关
osd-slideshow-transition-none = 幻灯片翻页特效：无
osd-slideshow-transition-fade = 幻灯片翻页特效：淡入
osd-slideshow-transition-slide = 幻灯片翻页特效：滑动
osd-slideshow-transition-flip = 幻灯片翻页特效：翻转
