# RookieView — English (Source of Truth)
# SPDX-License-Identifier: GPL-3.0-only

## Empty & Window Title
empty-open-prompt = RookieView v{ $version } — open an image path or folder
empty-no-supported-images = No supported images in this folder

## Menubar
menu-file = File
menu-exif = EXIF
menu-gps = GPS
menu-bookmarks = Bookmarks
menu-group = Group
menu-zoom = Zoom
menu-hdr-checked = HDR (On)
menu-hdr-unchecked = HDR
menu-image = Image
menu-slideshow = Slideshow
menu-copy-to = Copy to
menu-pin = Pin
menu-open = Open…
menu-open-logs = Open Logs Folder
menu-check-updates = Check for Updates
menu-settings = Settings…

## Top Panels (Titles, Sections & Controls)
panel-title-bookmarks = Bookmarks
panel-title-copy-to = Copy to Photo Folder
panel-title-image = Image & Display
panel-title-zoom = Zoom
panel-title-sort = Sort & Group
panel-title-slideshow = Slideshow

panel-section-fit = Fit Policy
panel-fit-window = Fit (9)
panel-fit-width = Width (8)
panel-fit-height = Height
panel-fit-actual = 1:1 (0)
panel-fit-stretch = Stretch (Z)

panel-section-reading-window = Reading & Window
panel-mode-summary = Mode: { $mode }
panel-mode-single = Single
panel-mode-dual-ltr = Dual L→R
panel-mode-dual-rtl = Dual R→L
panel-mode-dual-ltr-key = Dual L→R (7)
panel-mode-dual-rtl-key = Dual R→L (6)
panel-mode-cover-sep = Cover Page Separate (Shift+S)
panel-spread-indicator = Spread [{ $group }/{ $total }]
panel-spread-none = Spread [—]

panel-section-window-chrome = Window / Chrome
panel-win-always-on-top = Always on Top (Ctrl+A)
panel-win-mini-title = Mini Title
panel-win-hide-chrome = Hide Chrome
panel-win-new-window = New Window

panel-section-resample = Resample Filter
panel-resample-bilinear = Bilinear
panel-resample-bicubic = Bicubic
panel-resample-lanczos3 = Lanczos3

panel-section-transform = Transform
panel-transform-ccw = CCW
panel-transform-cw = CW
panel-transform-180 = 180°
panel-transform-flip-h = Flip H
panel-transform-flip-v = Flip V
panel-transform-reset = Reset

panel-zoom-current = Current zoom: { $pct }%
panel-zoom-fit = Fit

panel-sort-name-asc = Name ↑
panel-sort-name-desc = Name ↓
panel-sort-modified-asc = Modified ↑
panel-sort-modified-desc = Modified ↓
panel-sort-taken-asc = Taken ↑
panel-sort-taken-desc = Taken ↓
panel-sort-created-asc = Created ↑
panel-sort-created-desc = Created ↓
panel-sort-size-asc = Size ↑
panel-sort-size-desc = Size ↓
panel-sort-type-asc = Type ↑
panel-sort-type-desc = Type ↓

panel-slideshow-playing = Playing every { $secs }s
panel-slideshow-stopped = Stopped
panel-slideshow-stop = Stop
panel-slideshow-interval = { $secs }s
panel-slideshow-badge = Slideshow: { $secs }s

## Bottom Hover Bar
hover-open = Open
hover-select = Select
hover-lock = Lock
hover-locked = Locked
hover-zoom-pct = { $pct }%

## EXIF Overlay & Clipboard
exif-unknown-name = Unknown
exif-secondary-header = Secondary: { $name }
exif-modified = Modified
exif-size = Size
exif-info = Info
exif-image-fallback = Image
exif-zoom = Zoom
exif-make = Make
exif-model = Model
exif-software = Software
exif-taken = Taken
exif-exposure = Exposure
exif-aperture = Aperture
exif-iso = ISO
exif-focal = Focal
exif-copied-toast = Metadata copied to clipboard
exif-copy-primary = Primary
exif-copy-secondary = Secondary
exif-copy-file = File: { $name }
exif-copy-size-bytes = Size: { $bytes } bytes
exif-copy-dimensions = Dimensions: { $width }x{ $height }
exif-copy-make = Camera Make: { $make }
exif-copy-model = Camera Model: { $model }
exif-copy-taken = Taken At: { $taken }
exif-copy-exposure = Exposure: { $exposure }
exif-copy-aperture = Aperture: { $aperture }
exif-copy-iso = ISO: { $iso }
exif-copy-focal = Focal Length: { $focal }

## Context Menu
ctx-sort-by-name = Sort by name
ctx-rotate = Rotate
ctx-rotate-ccw = CCW
ctx-rotate-cw = CW
ctx-image = Image…
ctx-hdr = HDR
ctx-hdr-checked = HDR (On)
ctx-zoom = Zoom…
ctx-slideshow = Slideshow…
ctx-bookmarks = Bookmarks…
ctx-exif = EXIF info
ctx-show-chrome = Show Chrome
ctx-hide-chrome = Hide Chrome
ctx-copy-path = Copy path
ctx-path-copied-toast = File path copied to clipboard
ctx-reveal-explorer = Reveal in Explorer
ctx-open-external = Open in external editor
ctx-copy-to-photo-folder = Copy to photo folder…
ctx-delete = Delete…
ctx-about = About
ctx-exit = Exit

## OSD & Toast Hints
osd-boundary-first = First image — ↑ Prev folder
osd-boundary-last = Last image — ↓ Next folder
osd-zoom = Zoom: { $pct }%
osd-reading-single = Reading mode: Single Page
osd-reading-dual-ltr = Reading mode: Dual Page (L→R)
osd-reading-dual-rtl = Reading mode: Dual Page (R→L)
osd-slideshow-started = Slideshow: { $secs }s
osd-slideshow-stopped = Slideshow stopped
osd-copied-to-folder = Copied to { $name }
osd-moved-to-folder = Moved to { $name }
osd-copied-with-companions-skipped = Copied to { $name }; companion files kept in place and were not copied: { $names }
osd-moved-with-companions-skipped = Moved to { $name }; companion files kept in place and were not moved: { $names }
gps-unavailable-toast = No GPS location data in this image
osd-no-next-folder = No next image folder
osd-no-prev-folder = No previous image folder

## Error States
error-open-image = Cannot open image: { $error }
error-decode-image = Cannot decode image: { $error }
error-decode-hint = Use ←/→ to move to another image
error-copy-failed = Copy failed: { $error }
error-move-exists = Move failed: a file with the same name already exists in the destination folder
error-move-failed = Move failed: { $error }
error-window-title = RookieView error: { $error }

## Modals & Utility Dialogs
dialog-close = Close
dialog-cancel = Cancel
dialog-open = Open

dialog-about-title = About RookieView
dialog-about-version = RookieView v{ $version }
dialog-about-author = Author: { $author }
dialog-about-repo = Repository
dialog-about-license = License: GPL-3.0-only
dialog-about-stack = Stack: Rust + GPUI + wgpu
dialog-about-tagline = Clean-room, high-speed image viewer.
dialog-about-open-logs = Open Logs Folder

dialog-bookmarks-title = Bookmarks
dialog-bookmarks-add = + Bookmark Current
dialog-bookmarks-empty = No bookmarks saved yet.

dialog-filenav-title = Select Image
dialog-filenav-count-empty = 0 files
dialog-filenav-count = [{ $current }/{ $total }] ({ $total } files)
dialog-filenav-list = List
dialog-filenav-grid = Grid
dialog-filenav-sort-name = Name
dialog-filenav-sort-date = Date
dialog-filenav-sort-size = Size
dialog-filenav-sort-type = Type
dialog-filenav-current = Current
dialog-filenav-empty = No images in current folder.
dialog-filenav-showing = Showing { $start }–{ $end } of { $total }

dialog-photofolders-title = Copy to Photo Folder
dialog-photofolders-empty = Configure photo_folders in config.json
dialog-photofolders-move = Move
dialog-photofolders-open = Open

## Dual-Channel Update UI
update-available = Update available: v{ $version }
update-channel-stable = [Stable]
update-channel-preview = [Preview]
update-release-notes = Release Notes
update-skip-version = Skip Version
update-dismiss = Dismiss
update-check-now = Check for Updates
update-include-preview = Include Preview Releases
update-status-checking = Checking for updates…
update-status-up-to-date = You are up to date (v{ $version }).
update-status-failed = Update check failed: { $error }

## Settings & Preferences
settings-language-label = Language
settings-language-auto = Auto
settings-language-en = English
settings-language-zh-cn = 简体中文
settings-theme-label = Theme
settings-theme-system = Follow System
settings-theme-dark = Dark
settings-theme-light = Light
settings-update-channel-label = Update Channel
settings-update-channel-stable = Stable
settings-update-channel-preview = Preview
settings-open-logs = Open Logs Folder

## v0.1.2 Settings dialog
dialog-settings-title = Settings
settings-section-general = General
settings-section-view-input = View & Input
settings-section-photo-folders = Photo Folders
settings-section-updates = Updates
settings-section-diagnostics = Diagnostics
settings-more-categories = More categories in future versions
settings-slot-decoding = Decoding (coming soon)
settings-slot-color-hdr = Color & HDR (coming soon)
settings-slot-associations = File Associations (coming soon)
settings-slot-context-menu = Context Menu (coming soon)
settings-slot-shortcuts = Shortcuts (coming soon)
settings-instant-apply-hint = Changes in this dialog apply immediately.
settings-restart-required = Restart required
settings-restart-section = Startup settings
settings-restart-now = Restart now
settings-input-profile-label = Input Profile
settings-input-profile-default = BandiView Default
settings-input-profile-classic = Classic Zoom
settings-delete-mode-label = Default delete action
settings-delete-mode-recycle = Move to Recycle Bin
settings-delete-mode-permanent = Delete permanently
settings-confirm-delete-to-trash = Ask before moving to Recycle Bin
settings-confirm-delete-permanent-note = Permanent deletion always requires confirmation and cannot be turned off.
settings-esc-action-label = Escape Key Action
settings-esc-exit-app = Exit Application
settings-esc-exit-fullscreen-only = Exit Fullscreen Only
settings-esc-exit-fullscreen-then-app = Exit Fullscreen, Then Application
settings-nav-boundary-label = Folder Boundary Behavior
settings-nav-boundary-stop = Stop With Hint
settings-nav-boundary-wrap = Wrap Around
settings-photo-folders-count = Configured folders: { $count } / { $max }
settings-photo-folders-limit = Folder limit reached (20)
settings-photo-folders-add = Add Folder…
settings-photo-folders-empty = No photo folders configured yet.
settings-update-mode-label = Update Automation
settings-update-mode-check = Check for updates automatically
settings-update-mode-download = Download and verify updates in the background
settings-update-mode-apply = Apply verified updates when RookieView exits
settings-update-mode-note = On per-machine installs, exit-time auto-apply is disabled to avoid an unexpected UAC prompt; downloads still finish and prompt you to install.
settings-open-update-dialog = Open Update Details
settings-update-advanced-show = Show Advanced
settings-update-advanced-hide = Hide Advanced
settings-update-manifest-url = Update Manifest URL
settings-update-manifest-reset = Reset to Official URL
settings-debug-log-label = Verbose debug logging
settings-gpu-budget-label = GPU tile budget
settings-prefetch-budget-label = Prefetch budget
update-status-up-to-date-settings = You are up to date.
update-downloading-progress = Downloading v{ $version }… { $percent }
update-ready-to-install = Update v{ $version } is verified and ready to install.
update-install-failed = Update failed: { $error }
update-view-details = View Details / Update

## v0.1.2 Update dialog & What's New
dialog-update-title = RookieView Update
update-dialog-heading = RookieView v{ $version } { $channel }
update-dialog-size = Download size: { $size }
update-size-unknown = unknown
update-notes-unavailable = Release notes are not available for this version. Open the release page for details.
release-notes-added = Added
release-notes-changed = Changed
release-notes-fixed = Fixed
update-download-and-install = Download & Install
update-download-progress = { $percent } — { $downloaded } / { $total }
update-preparing-download = Preparing download…
update-cancel-download = Cancel Download
update-restart-and-update = Restart & Update
update-later = Later
update-retry-download = Retry Download
whats-new-title = What's New in RookieView v{ $version }
whats-new-title-generic = What's New in RookieView
whats-new-subtitle = Highlights of this update:
whats-new-got-it = Got it
whats-new-full-changelog = View Full Changelog
whats-new-banner = Updated to v{ $version }
whats-new-view-changes = View Changes
whats-new-dismiss = Dismiss
dialog-about-open-settings = Open Settings
dialog-about-whats-new = View Current Release Notes

## v0.1.3 Delete Current Image
delete-dialog-title-trash = Move to Recycle Bin?
delete-dialog-title-permanent = Permanently delete this image?
delete-dialog-file-line = File: { $name }
delete-dialog-message-trash = The image will be moved to the system Recycle Bin and can be restored from there.
delete-dialog-message-permanent = This will permanently delete the file from disk. This action cannot be undone.
delete-dialog-dont-ask = Don't ask again when moving to Recycle Bin
delete-dialog-confirm-trash = Move to Recycle Bin
delete-dialog-confirm-permanent = Delete Permanently
delete-dialog-trash-unsupported-title = Cannot move to Recycle Bin
delete-dialog-trash-unsupported-message = This location does not support the Recycle Bin (for example a removable drive, a network location, or a volume with the Recycle Bin disabled). The file has not been deleted. You can cancel, or delete it permanently instead.
delete-moved-to-trash-toast = Moved to Recycle Bin
delete-permanently-toast = Permanently deleted
delete-failed-toast = Delete failed: { $error }

## v0.2.0 E-3 Meta Information
meta-dialog-title = Meta Information
meta-section-file = File
meta-section-image = Image
meta-section-exif = Capture / EXIF
meta-section-notes = Copyright & Notes
meta-label-file-name = Name
meta-label-file-path = Path
meta-label-file-size = Size
meta-label-file-modified = Modified
meta-label-dimensions = Dimensions
meta-label-format = Format
meta-label-bit-depth = Bit Depth
meta-label-pixel-format = Pixel Format
meta-label-color-space = Color Space
meta-label-orientation = Orientation
meta-label-camera-make = Camera Make
meta-label-camera-model = Camera Model
meta-label-lens-model = Lens Model
meta-label-software = Software
meta-label-taken = Taken At
meta-label-exposure = Exposure Time
meta-label-aperture = Aperture
meta-label-iso = ISO
meta-label-focal = Focal Length
meta-label-exposure-program = Exposure Program
meta-label-metering-mode = Metering Mode
meta-label-flash = Flash
meta-label-white-balance = White Balance
meta-label-artist = Artist
meta-label-copyright = Copyright
meta-label-gps = GPS
meta-value-missing = —
meta-value-dimensions = { $width } x { $height }
meta-value-bit-depth = { $bits }-bit
meta-copy-all = Copy All
meta-copied-toast = Meta information copied to clipboard
meta-open-in-map = Open in Map
meta-copy-section = [{ $title }]
meta-copy-row = { $label }: { $value }
ctx-meta-info = Meta Information…

## v0.2.0 E-3 Paired File Grouping
group-badge-label = { $primary } + { $companions }
group-sidecar-not-previewable = Companion file ({ $ext }): preview not supported yet
settings-group-paired-label = Paired File Grouping
settings-group-paired-files = Group same-name RAW+JPG / PSD+CLIP files
settings-group-paired-note = When enabled, paired files show a lightweight group label; companion .clip files are not previewed yet and delete confirmation always lists every grouped file.
delete-dialog-grouped-title = Delete current image with paired group?
delete-dialog-grouped-files-label = Affected files in the same group:
delete-dialog-grouped-preserve-note = Companion files (such as RAW or .clip) are safely preserved: only the primary displayed image will be deleted, and no companion file is removed silently.

## v0.2.3 Structured Image Errors, RawFirst Grouping & Diagnostics Export
error-kind-io-not-found = image file could not be found
error-kind-io-permission-denied = permission denied while reading the file
error-kind-io-other = failed to read the file
error-kind-unsupported-format = unsupported image format
error-kind-heif-wic-installed = HEIF/HEIC decoding is not enabled yet (system WIC codec detected)
error-kind-heif-wic-missing = HEIF/HEIC requires the Windows HEIF/HEVC Image Extensions
error-kind-heif-unsupported-platform = HEIF/HEIC decoding is not supported on this platform
error-kind-raw-plugin-missing = RAW decoder library (LibRaw) is missing or unavailable
error-kind-raw-host-timeout = RAW decoder process timed out
error-kind-raw-host-crashed = RAW decoder process terminated unexpectedly
error-kind-too-large-file = file size exceeds the safety limit
error-kind-too-large-dimensions = image dimensions exceed the maximum supported size
error-kind-too-large-pixels = total pixel count exceeds the safety limit
error-kind-too-large-memory = decoded image requires more memory than the safety budget allows
error-kind-decode-empty = the file is empty
error-kind-decode-format-mismatch = file contents do not match its file extension
error-kind-decode-corrupt = image data is truncated or corrupted
error-kind-decode-unsupported-variant = unsupported image color mode, bit depth, or compression variant
error-kind-cancelled = image loading was cancelled

settings-grouping-pref-label = RAW + JPEG Primary Preference
settings-grouping-pref-jpeg-first = JPEG First
settings-grouping-pref-raw-first = RAW First

settings-export-diagnostics = Export Sanitized Diagnostics
diagnostics-export-success-toast = Diagnostics exported: { $file }
diagnostics-export-success-debug-toast = Diagnostics exported ({ $file }). Debug logging is on — review paths in the archive before sharing.
diagnostics-export-failed-toast = Failed to export diagnostics: { $error }

panel-section-filter = Image Filter
panel-filter-none = None
panel-filter-soften = Soften
panel-filter-soften-sharpen = Soften + Sharpen
panel-section-color-adjust = Color Effects & Adjustments
panel-color-invert = Invert
panel-color-normal = Normal
panel-color-grayscale = Grayscale
panel-color-sepia = Sepia
panel-adjust-brightness = Brightness
panel-adjust-contrast = Contrast
panel-adjust-saturation = Saturation
panel-adjust-gamma = Gamma
panel-adjust-exposure = Exposure EV
panel-adjust-decrease = -
panel-adjust-increase = +
panel-adjust-reset = Reset Adjustments
panel-section-color-management = Color Management & Tone Mapping
panel-icc-mode = ICC Mode
panel-icc-off = Off
panel-icc-srgb = sRGB
panel-icc-monitor = Monitor
panel-icc-monitor-fallback = Monitor mode uses the active display ICC profile; safe fallback to sRGB when unavailable.
panel-tone-map = HDR → SDR Tone Map
panel-tone-map-bt2408 = BT.2408
panel-tone-map-reinhard = Reinhard
panel-tone-map-clip = Clip
panel-zoom-section-fine = Fine Zoom Step
panel-zoom-minus = -1%
panel-zoom-plus = +1%
panel-zoom-section-presets = Presets & Fit
panel-zoom-preset-25 = 25%
panel-zoom-preset-50 = 50%
panel-zoom-preset-100 = 100%
panel-zoom-preset-150 = 150%
panel-zoom-preset-200 = 200%
panel-zoom-preset-400 = 400%
panel-zoom-fit-width = Fit Width
panel-zoom-fit-height = Fit Height
panel-zoom-section-locks = Page-turn Locks
panel-zoom-fix-level = Fix zoom level (Ctrl+K)
panel-zoom-fix-scroll = Fix scroll position
osd-color-mode-off = ICC mode: Off
osd-color-mode-srgb = ICC mode: sRGB
osd-color-mode-monitor = ICC mode: Monitor (sRGB fallback when ICC is unavailable)
osd-fix-zoom-on = Fix zoom level: On
osd-fix-zoom-off = Fix zoom level: Off
meta-label-icc-mode = ICC Mode
meta-label-max-cll = MaxCLL
meta-label-max-fall = MaxFALL
meta-value-pixel-format-rgba8 = RGBA8
meta-value-pixel-format-rgba16f = RGBA16F Linear
meta-value-color-srgb = sRGB
meta-value-color-icc = { $name } (ICC)
meta-value-color-embedded-icc = Embedded ICC
meta-color-primaries-bt709 = Rec.709
meta-color-primaries-display-p3 = Display P3
meta-color-primaries-adobe-rgb = Adobe RGB
meta-color-primaries-dci-p3 = DCI-P3
meta-color-primaries-bt2020 = Rec.2020
meta-color-primaries-unknown = sRGB
meta-color-transfer-pq = PQ
meta-color-transfer-hlg = HLG
meta-value-color-linear-hdr = Linear { $primaries } (HDR)
meta-value-color-hdr-cicp = { $primaries } { $transfer } (cICP)
meta-value-color-hdr = { $primaries } (HDR)
meta-value-icc-mode-off = Off
meta-value-icc-mode-srgb = sRGB
meta-value-icc-mode-monitor = Monitor
meta-value-nits = { $value } cd/m²
meta-value-color-linear-sdr = Linear { $primaries }

## v0.4.0 Daily File Operations, Clipboard, Rename & External Editor
ctx-copy-image = Copy image
ctx-save-visible = Save visible image…
ctx-rename = Rename…
ctx-paste = Paste from clipboard
clipboard-image-copied-toast = Image copied to clipboard
clipboard-image-pasted-toast = Pasted image from clipboard
clipboard-empty-toast = Clipboard is empty
clipboard-unsupported-toast = Clipboard does not contain an image or an existing file path
clipboard-path-unavailable-toast = Clipboard images have no file path to copy
error-copy-image-failed = Copy image failed: { $error }
error-clipboard-decode-failed = Failed to decode clipboard image: { $error }
visible-image-saved-toast = Saved visible image: { $name }
error-save-visible-failed = Failed to save visible image: { $error }
clipboard-pasted-image-label = Clipboard image
rename-dialog-title = Rename Image
rename-dialog-label = New file name
rename-dialog-confirm = Rename
rename-dialog-hint = Enter to rename · Esc to cancel
rename-succeeded-toast = Renamed to { $name }
rename-succeeded-companions-skipped-toast = Renamed to { $name }; companion files kept their original names: { $names }
rename-unavailable-toast = Clipboard images must be saved before they can be renamed
error-rename-failed = Rename failed: { $error }
rename-error-empty = File name cannot be empty
rename-error-dot-entry = File name cannot be "." or ".."
rename-error-separator = File name cannot contain path separators
rename-error-invalid-char = File name contains an invalid character: { $char }
rename-error-trailing = File name cannot end with a dot or a space
rename-error-reserved = This is a reserved Windows device name
external-editor-unconfigured-toast = No external editor configured. Choose one in Settings → General.
external-editor-clipboard-image-toast = Save the clipboard image before opening it in an external editor
error-external-editor-failed = External editor failed: { $error }
settings-external-editor-label = External Editor (Ctrl+E)
settings-external-editor-none = Not configured
settings-external-editor-choose = Choose Editor…
settings-external-editor-clear = Clear
settings-external-editor-hint = Ctrl+E launches this executable directly with the current image path (no shell).
osd-slideshow-repeat-on = Slideshow repeat: On
osd-slideshow-repeat-off = Slideshow repeat: Off
osd-slideshow-shuffle-on = Slideshow shuffle: On
osd-slideshow-shuffle-off = Slideshow shuffle: Off
osd-slideshow-transition-none = Slideshow transition: None
osd-slideshow-transition-fade = Slideshow transition: Fade
osd-slideshow-transition-slide = Slideshow transition: Slide
osd-slideshow-transition-flip = Slideshow transition: Flip
