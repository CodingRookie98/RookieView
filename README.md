<p align="center">
  <img src="assets/icons/hicolor/128x128/apps/io.rookieview.RookieView.png" width="96" height="96" alt="RookieView icon" />
</p>

<h1 align="center">RookieView</h1>

<p align="center">
  A fast, lightweight, privacy-first local image viewer built with <strong>Rust + GPUI + wgpu</strong>
</p>

<p align="center">
  <strong>English</strong> | <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-v0.5.0-blue" alt="Version v0.5.0" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-blue" alt="License GPL-3.0-only" /></a>
  <a href="docs/LICENSE-CC-BY-4.0"><img src="https://img.shields.io/badge/docs-CC--BY--4.0-lightgrey" alt="Docs CC-BY-4.0" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="Platform Windows x64" />
  <img src="https://img.shields.io/badge/Linux-Experimental%20(Wayland%2FX11%20verified%20on%20WSL2)-orange" alt="Linux Experimental (Wayland/X11 verified on WSL2)" />
</p>

---

**RookieView** is an open-source local image viewer focused on fast startup, sharp GPU-accelerated rendering, keyboard-first workflows, and zero telemetry. Its long-term clean-room feature baseline targets **BandiView v8.06 Professional** (`Build 35311`, see [ADR-0007](docs/project/decisions/0007-parity-baseline-bandiview-v8.06.md)).

- **Author**: `CodingRookie98` · **Repository**: [https://github.com/CodingRookie98/RookieView](https://github.com/CodingRookie98/RookieView)
- **Stage**: `v0.5.0` released (`2026-12-30`, `main` @ `577889a`, annotated tag `v0.5.0`); `v0.6.0` pre-release candidate on `feat/v0.6.0-archives` (direct archive viewing, optional external RAR/CBR read-only pipe, advanced sorting, and `BL-035` native archive associations — pending Tier 3 CUA, optional real RAR5 CLI, and `cbc5272` HDR retest; the `0.x` line evolves through independent MINOR feature releases until `1.0.0` stability)

---

## Screenshots

<p align="center">
  <img src="docs/assets/preview-dark.png" width="880" alt="RookieView dark theme with EXIF overlay and hover toolbar" />
  <br />
  <sub><em>Dark theme: EXIF overlay (<code>Tab</code>) and floating bottom hover bar on the demo album</em></sub>
</p>

<p align="center">
  <img src="docs/assets/preview-dual-page.png" width="49%" alt="RookieView dual-page reading mode in light theme" />
  <img src="docs/assets/preview-navigator-zh.png" width="49%" alt="RookieView file navigator modal with thumbnail filmstrip in Simplified Chinese" />
  <br />
  <sub><em>Left: Light theme Dual-Page (L→R) reading mode &nbsp;·&nbsp; Right: Simplified Chinese File Navigator (Grid view) with the new top thumbnail filmstrip</em></sub>
</p>

<p align="center">
  <img src="docs/assets/preview-meta-info-zh.png" width="49%" alt="RookieView Meta Information dialog in Simplified Chinese (dark theme)" />
  <img src="docs/assets/preview-settings-zh.png" width="49%" alt="RookieView Settings View and Input page with paired-file grouping in Simplified Chinese (dark theme)" />
  <br />
  <sub><em>New in v0.2.0: Meta Information dialog &nbsp;·&nbsp; Settings → View &amp; Input with the same-name paired-file grouping option (Simplified Chinese, dark theme)</em></sub>
</p>

---

## Platform Support Status

| Platform | Status | Notes |
| :--- | :---: | :--- |
| **Windows 10 / 11 (`x86_64`)** | **Supported (Primary)** | Per-User/Per-Machine installers, portable zip, CLI companion, 19 built-in formats + 19 camera RAW extensions (`rv-codec-host` + `LibRaw 0.22.3`), and shell registration. `v0.3.0` delivered the linear RGBA16F color/HDR pipeline with Image/Zoom panels; `v0.3.1`/`v0.3.2` delivered maintenance fixes `BL-070`–`BL-077`. `v0.4.1` hardens capture memory/responsiveness (`BL-078`), F2 rename validation/staging (`BL-079`), and narrow-window overflow menus (`BL-080`). `v0.5.0` (released 2026-12-30, `577889a`) delivers native DX12 HDR output, GPU 3D LUT, cache governance, transparency backdrops, RGBA channel inspection, and read-only Ultra HDR probing. Physical `>200 nits` visual quality remains `PARTIAL` (no instrument measurement), and the `cbc5272` cross-monitor probe fix has only unit/contract coverage (real-hardware `AUO20ED ↔ XMI300C` CUA retest pending, tracked for `v0.6.0` Tier 3; see [acceptance record](docs/project/acceptance-v0.5.0.md)) |
| **Linux (`x86_64`)** | **Experimental (Wayland/X11 verified on WSL2)** | `v0.3.1` enables the Wayland + X11 window backends and was verified on WSL2 for real Wayland/X11 windows and XDG install/uninstall (`BL-071` / `BL-072` / `BL-074`; tracked by `BL-024`). Linux remains experimental and evolves with CI/WSL2; full GA is planned for `v0.10.0` after `.deb`/AppImage packaging and full K3 acceptance. Core/image/render crates stay cross-platform (non-Windows monitor ICC safely falls back to sRGB); full GUI visual acceptance is not yet complete |
| **macOS** | **Not yet supported** | No test hardware yet; core crates (`rv-core` / `rv-image`) remain pure Rust and platform-free |

---

## Implemented Features (`v0.5.0`)

### v0.5.0 Native HDR Output & Color Closure (2026-12-30, released @ `577889a`)

- **Native Windows DX12 HDR output (`BL-028` ③)**: Route A unowned `WS_POPUP` DX12 underlay (`NativeHdrPresenter`) preferring `scRGB (Rgba16Float / ExtendedSrgbLinear)` with `HDR10/PQ (Rgb10a2Unorm / Bt2100Pq)` fallback, dynamic `Transparent`/`Opaque` main-window switching, `DisplayConfig` + `DXGIOutput6` telemetry, and `Backends::DX12` preference on Windows.
- **`HDR Settings` panel (`Alt+H`)**: read-only display/source HDR status, persisted `HdrOutputMode` (`Off`/`Auto`/`On`), peak and SDR-white override presets with reset, `ToneMapOperator`, and session-only `Exposure EV`; top-bar HDR indicator highlights strictly when a native HDR pipeline is active.
- **GPU `33³` 3D monitor LUT & cache governance (`BL-067`, `BL-068`)**: replaced interactive CPU `moxcms` region color transforms with a cached 287 KiB GPU 3D LUT applied only to the foreground; moved 3×3 gamut matrices into WGSL (`Rgba16F` zero extra CPU copy), fixed eviction cleanup, and bounded `PreparedColorCache` to `256 MiB`.
- **Transparency backdrops & RGBA channel inspection**: persisted 4-mode `Checkerboard`/`Black`/`White`/`ThemeBg` and session-only 5-mode `RGB`/`R`/`G`/`B`/`A` (Alpha bypasses EOTF/LUT/backdrops); `Ctrl+C` and `Ctrl+Alt+S` match what you see.
- **Ultra HDR / ISO 21496-1 read-only probe**: zero-new-dependency parser surfaced in Meta Information when present (full linear-light Gain Map compositing deferred to `v0.7.0+`, tracked in `BL-084`).

### v0.4.1 Maintenance Patch (2026-12-28)

- **Streaming async capture & memory budget guard (`BL-078`)**: replaced full-image `f32` convolution buffers with O(1) streaming (`None`) and a bounded `<= 5`-row `RollingRowRing` (`Soften` / `SoftenAndSharpen`), enforced `50 MP / 200 MB` and `64 MiB` row-ring limits with `Vec::try_reserve_exact`, and offloaded CPU capture/transforms/color/I/O to `background_executor()` with straight-alpha preservation and a `Ctrl+C` generation guard.
- **F2 rename hardening (`BL-079`)**: Unicode validation for `CONIN$`/`CONOUT$`/`COM1–9`/`LPT1–9`/`COM¹⁻³`/`LPT¹⁻³`, 128-bit `SystemRandom` no-clobber two-step case-only renames with rollback diagnostics, and a non-blocking extension-change warning.
- **Narrow-window overflow menus (`BL-080`)**: top menubar and bottom hover bar fold hidden controls into viewport-clamped `...` popovers down to `240 px` (`< 290 px` breakpoint), layered above update/What's New banners, OSD/toasts, and the slideshow badge.

### v0.4.0 Daily File Operations, Clipboard & Slideshow (2026-12-28)

- **Upgraded context menu & daily file operations (`BL-030`)**: the image context menu opens with a 7-icon quick bar (Image, Copy, Save, Rename, External editor, Reveal in Explorer, Close) and adds `Copy image` (`Ctrl+C`), `Save visible image…` (`Ctrl+Alt+S`), `Paste from clipboard` (`Ctrl+V`) and `Rename…` (`F2`) rows; disk-only actions stay disabled on in-memory clipboard images and the menu clamps inside narrow viewports.
- **Clipboard copy/paste**: `Ctrl+C` writes both `PNG` and `CF_DIB` and preserves straight alpha for transparent/semi-transparent images (0/120,000 differing pixels in the pre-release 400×300 alpha retest); `Ctrl+Shift+C` copies the current file path; `Ctrl+V` pastes external images as in-memory images (localized `Clipboard image` / `剪贴板图像` title) or opens pasted single/multiple file paths, with localized feedback for empty, plain-text and corrupt clipboard content.
- **Save visible image (`Ctrl+Alt+S`)**: writes the current visible viewport (layout, zoom/pan, filters, color, HDR tone mapping, background; no menus/OSD) to PNG, JPEG, BMP, WebP or TIFF with an atomic same-directory temp file; default name `{stem}-visible.png`.
- **Rename modal (`F2`)**: pre-selects the main filename, validates input live (illegal characters, reserved names, trailing dots/spaces, unchanged names, existing targets), never overwrites, supports case-only renames on Windows, and reports paired companion files that keep their original names.
- **External editor (`Ctrl+E`)**: choose or clear an external editor in **Settings → General**; the executable is launched directly with the image path as its only argument (no shell), with localized feedback for unconfigured editors, in-memory images and missing/non-executable paths.
- **Complete slideshow panel, `--slideshow` CLI & classic context-menu increment (`BL-030`, `BL-036` Stage 1)**: 1–9 s interval buttons, Stop, Repeat, Shuffle and Transition (None / Fade / Slide / Flip) persisted in config; `Ctrl+1..9` / `Ctrl+0`; 260 ms Fade/Slide/Flip transitions with cancellation-safe release; badge/OSD separation; `rookieview --slideshow[=<N>]` startup; the installer's classic `RookieView >` menu adds localized `Start slideshow in RookieView` entries for all 47 file-type aliases and `Directory` (removed on uninstall, no registry writes from the app or portable builds). Verified pre-release on WSL2 and Windows Tier 2 CUA (including the 3-item targeted retest).

### v0.3.2 Maintenance Fixes (2026-12-27)

- **OSD auto-dismiss coordination (`BL-075`)**: stopping an active slideshow from the delete dialog or direct delete path now re-arms the shared generation-guarded OSD dismiss deadline via `refresh_osd_dismiss`; clearing the hint after skipped copy/move companions cancels the stale timer via `sync_osd_dismiss`.
- **Multi-window CLI `--profile` inheritance (`BL-076`)**: explicit `input_profile` / `esc_action` / `nav_boundary` choices are shared across windows through `SharedCliOverrides` (with per-field monotonic revisions) and `SharedWindowConfig`, so New Window inherits the latest effective configuration and remaining masks and a later unrelated save from an older window cannot republish a superseded choice; unedited fields keep showing temporary CLI values and restore the on-disk baseline on persistence.
- **What's New viewport scrolling (`BL-077`)**: the dialog is constrained to the viewport height at high DPI; only the notes body scrolls vertically while the title bar and bottom action buttons stay visible.

### v0.3.1 Maintenance Fixes (2026-12-26)

- **Stability & Linux**: restored real Linux desktop windows with Wayland/X11 backends (`BL-071`); fixed lazy-dialog re-entrancy panics (`BL-070`), transient OSD hints never auto-dismissing (`BL-073`), CLI `--profile` overrides leaking into `config.json` (`BL-066`), and stale empty `mimeinfo.cache` left by Linux uninstall (`BL-074`); aligned the XDG cache contract (`BL-072`) and perf-gate comment (`BL-069`).

### Image Decoding & Browsing
- **19 built-in image formats + 19 camera RAW extensions**: the original 10 formats — PNG, JPEG (`.jpg` / `.jpeg`), BMP, WebP, GIF, TIFF, ICO, TGA, QOI, and PNM (via `image 0.25.10`) — nine pure-Rust decoders added in `v0.2.0` (**Radiance HDR**, **OpenEXR**, **DDS**, **JPEG XL**, **PSD**, **SVG**, **JPEG 2000**, **PCX**, and **AVIF**), plus **19 camera RAW extensions** (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.arw`, `.srf`, `.sr2`, `.orf`, `.rw2`, `.raf`, `.pef`, `.srw`, `.3fr`, `.erf`, `.kdc`, `.dcr`, `.mrw`, `.x3f`) decoded out-of-process by the sandboxed `rv-codec-host` binary via bundled replaceable `LibRaw 0.22.3` (`LGPL-2.1-only`, lazy-started only for RAW files, 128 MiB file cap, embedded-thumbnail fast path). Every path validates magic bytes, enforces pre-decode dimension/pixel/memory limits, and contains panics/crashes; automatic **EXIF orientation** correction and structured bilingual (`en` / `zh-CN`) errors apply across formats.
- **Format limits & honest boundaries**: AVIF accepts only a single reduced still-picture sequence header with strict size-delimited OBU framing; JPEG XL applies conservative working-set limits to all encodings, including Modular/lossless (VarDCT 32 B/px, Modular 24 B/px, 32 B/px fallback), plus decoded output-buffer headroom. **HEIC/HEIF** pixels are not decoded in-process and no HEVC soft decoder is bundled — on Windows a WIC runtime probe reports whether the Microsoft HEIF Decoder extension is installed and returns a readable hint. `.psb` and `.clip` are not decoded in `v0.4.0`.
- **Fast directory browsing**: Single-level directory scanning with natural filename sorting, `Left`/`Right`, `Home`/`End`, `PageUp`/`PageDown`, native `Ctrl+O` file dialog, and drag-and-drop opening.
- **Instant File Navigator (`Enter`) with thumbnail filmstrip**: List/Grid view toggle, sorting by Name, Date, Size, or Type, and quick jump, plus a bounded top filmstrip backed by an isolated 64 MiB `ThumbnailPool` (160x120 fitted thumbnails, click-to-select synchronization, file-stamp cache invalidation on hot replacement). In `v0.3.0`, `gpui::uniform_list` virtual scrolling keeps large directories bounded to the visible rows and their expanded window while closures capture only a weak child entity.
- **Meta Information dialog**: read-only categorized modal opened from the EXIF overlay's third document button or the context menu; lists file, image, capture/EXIF, and copyright/notes fields (bit depth, pixel format, color space, orientation, lens, exposure program, metering, flash, white balance, artist, copyright, GPS when present) and offers one-click **Copy All**. In `v0.3.0` the Image group reports the actual decoded pixel format (`RGBA8` / `RGBA16F Linear`), color-space/ICC summary (such as `Display P3 (ICC)`, `Rec.2020 PQ (cICP)`, `Linear Rec.709 (HDR)` or `sRGB`), active ICC mode, and `MaxCLL` / `MaxFALL` HDR light levels when present.
- **Optional same-name paired-file grouping (`JPEG First` / `RAW First`)**: off by default (`group_paired_files`); when enabled pairs same-directory same-stem `RAW+JPG` and `PSD+CLIP` files, lets you pick `JPEG First` or `RAW First` under **Settings → View & Input**, shows lightweight group badges in the navigator and EXIF overlay, marks `.clip` companions as not previewable, and lists every affected member in delete confirmation while deleting only the displayed primary image and preserving companion files.
- **Bookmarks & Photo Folders**: Local bookmarks panel (`Ctrl+B`) and `Copy to Photo Folder` (`1..=20` configurable slots) with per-slot **Move** and **Open folder** actions.
- **Navigation polish**: Top-bar `GPS` button opens the current photo's EXIF coordinates in OpenStreetMap; a draggable bottom **Scrubber** jumps across large folders; the Sort panel adds `Date taken` / `Date created` ascending and descending (images without a date sort last).

- **Safe image deletion (`Delete` / `Shift+Delete`)**: `Delete` moves the current primary image to the system Recycle Bin by default and opens a confirmation dialog with an optional **Don't ask again** checkbox; `Shift+Delete` requests a one-off permanent deletion with mandatory confirmation. Configure the default action and confirmation preference under **Settings → View & Input**. Dual-page mode deletes only the primary image and refills from the next image in the active sort order; locations without a Recycle Bin show an explicit **Cancel / Delete Permanently** choice instead of silently deleting. `Backspace` is intentionally unbound.

### Color Management, HDR Pipelines & Effects (`v0.3.0`)

- **Linear RGBA16F GPU pipeline**: HDR (Radiance HDR, OpenEXR), 10-bit HDR AVIF, high-bit-depth/float JPEG XL and cICP HDR PNG sources decode to linear `Rgba16F` pixels (`PixelBuffer::{Rgba8, Rgba16F}` + `ColorInfo`). The WGSL pipeline renders linear light with exact sRGB EOTF/OETF, unclipped Bicubic/Lanczos3 highlights, Soften/Soften+Sharpen filters, Invert, Normal/Grayscale/Sepia, linear brightness/contrast/saturation/gamma, Exposure EV and BT.2408/Reinhard/Clip HDR→SDR tone mapping, with an identity SDR fast path. Embedded ICC and cICP/cLLI/mDCV metadata is extracted from PNG, JPEG, WebP, TIFF, GIF, JPEG XL and AVIF.
- **ICC color management `Off` / `sRGB` / `Monitor`**: moxcms 0.8.2 transforms with a 4 MiB profile cap, panic-isolated parsing and fail-closed sRGB fallback for missing, oversized or corrupt profiles. Windows discovers the active monitor ICC profile through `GetICMProfileW` and reports availability in diagnostics with strictly redacted paths; non-Windows safely degrades to sRGB. Thumbnails and prefetch preserve `Rgba16F`, GPU surfaces upload it without 8-bit downsampling, and Monitor mode converts thumbnails to the display profile.
- **Image & Zoom panels, shortcuts and sessions**: the **Image** panel keeps Fit/Reading/Resample/Transform/Theme and adds persisted Filter (None/Soften/Soften+Sharpen), session-only Color Effects & Adjustments (Invert, Normal/Grayscale/Sepia, Brightness/Contrast/Saturation/Gamma step controls with clickable tracks, Reset Adjustments and a non-default indicator dot on the Image button), persisted ICC Mode, HDR→SDR Tone Map and Exposure EV; **Zoom** adds −1%/+1% fine steps, 25/50/100/150/200/400% presets, Fit/FitWidth/FitHeight and Fix zoom level (`Ctrl+K`) / Fix scroll position. `Ctrl+Shift+I` cycles ICC mode with a localized OSD; `Ctrl+K` toggles Fix zoom level with a localized OSD. `AppConfig` persists `image_filter`, `color_management_mode` and `tone_map_operator`, while visual adjustments and zoom/scroll locks remain session-only and are never written to `config.json`. `v0.3.0` outputs through the linear pipeline to SDR surfaces; native HDR10 display output and the `HDR Settings` panel were not included in `v0.3.1` (which shipped as a defect-fix maintenance release) and, under the 2026-12-27 Option A replan, are scheduled for `v0.5.0` ([roadmap](docs/project/roadmap.md)).
- **Truncated JPEG guard (BL-065)**: JPEG decoding validates complete iMCU rows; partially truncated frames with at least one complete row decode with a warning, complete frames missing EOI are accepted, and zero-row or malformed truncated streams return structured decode errors instead of mis-rendered images.

### Reading Modes, Interaction & Rendering
- **GPU-accelerated viewport (`wgpu`)**: linear Rgba16Float / Rgba8 offscreen pipeline with Lanczos3 / Bicubic resampling and background pre-decode prefetch pool.
- **Viewport controls & transforms**: Fit-to-window (`0`), `1:1` actual size (`1`), cursor-anchored mouse wheel zoom, click-and-drag panning, 90°/180° rotation, horizontal/vertical flip, and fullscreen (`F11` / double-click, `Esc` to exit).
- **Dual-Page reading mode**: `L→R` / `R→L` spread view, separate cover toggle (`cover_separate`), and page swap (`7`).
- **Animation & Slideshow**: GIF / animated image playback bar (Play/Pause, speed controls, segmented progress bar) and slideshow mode with progress badge.
- **Input presets**: Switchable `BandiViewDefault` and `ClassicZoom` keyboard/mouse profiles.

### Chrome, Themes & Localization
- **Extensible Settings center (`Ctrl+,` / File menu / context menu)**: Category sidebar (`General`, `View & Input`, `Photo Folders`, `Updates`, `Diagnostics`) with reserved future extension slots; exposes theme, language, input profile, Esc action, boundary policy, visual `photo_folders` management (20-slot cap), update channel/automation, debug logging, GPU/prefetch budgets, advanced manifest URL reset, and Restart required badges with Restart now. `About` (`F1`) is slimmed to metadata plus Open Settings and View Current Release Notes.
- **Borderless adaptive shell**: 32px titlebar + 34px responsive menubar, Hide Chrome (`Space`), Mini Titlebar (`Alt+Enter`), and full-screen edge auto-show floating bottom bar (with lock & exit grace timer).
- **Themes**: `System` (live OS appearance sync, default), `Dark` (`#202020`), and `Light` (`#f3f4f6`).
- **Overlays & feedback**: Toggleable EXIF/file metadata corner overlay (`Tab`) with three round buttons (close, copy metadata, open Meta Information), top-right zoom percentage & boundary folder jump OSD (`↑`/`↓`), and context menu.
- **Bilingual UI (Fluent)**: Built-in **English** and **简体中文** with `Auto` OS locale detection and instant runtime switching; `v0.3.0` adds complete entries for every new Image/Zoom panel control, OSD, MetaInfo color row and Monitor fallback note.
- **Lazy modal entities & modular shell (`v0.3.0`)**: FileNavigator, Settings, MetaInfo and Update dialogs are lazily created child entities that release their caches on close and repaint locally (e.g. update progress ticks); `ViewSnapshot` is a compact grouped projection, and `shell.rs` / `shell_actions.rs` / `shell_effects.rs` / `chrome/menubar.rs` each stay within 700 lines.
- **Application icon**: Transparent rounded RV-eye icon assets embedded across the Windows executable, taskbar, titlebar, and installer.
- **Monochrome SVG icon set**: All chrome and dialog glyphs use embedded Lucide (ISC) outline SVGs tinted by the active Dark/Light palette, with an aligned menu quick bar and hover states.

### Deployment, CLI, Updates & Privacy
- **Three Windows modes**: Per-User default installer (no UAC), Per-Machine installer (optional), and portable `.zip` (`portable.flag`) — installed and portable copies coexist without mixing state.
- **Dual executables**: `rookieview.exe` (GUI subsystem, no console flash on Explorer launch) + `rookieview-cli.exe` (console subsystem companion for scripted `--version` capture and exit-code forwarding).
- **Privacy-first diagnostics & updates**: Zero telemetry; default log redaction (`<redacted>.<ext>`), daily + 5 MiB rotating logs keeping 14 files (`rookieview.log`), standalone `crash-*.log` reports, and one-click local export of a sanitized diagnostics `.zip` bundle under **Settings → Diagnostics** (`--debug-log` only elevates `rv_*` targets); HTTPS dual-channel (`Stable` / `Preview`) update checker with 24h cooldown and `Skip Version`.
- **Ed25519-signed in-app updates (Windows)**: Fail-Closed signature verification of `channels.json.sig`, per-hop HTTPS host allow-list, exact size + SHA-256 checks, streaming progress/cancel, `UpdateMode` four-level automation (default `CheckOnly`, with 1h → 6h → 24h failure backoff), silent installer updates (`/CURRENTUSER` / `/ALLUSERS`) and portable whitelist rename-swap via `rookieview-updater.exe` with rollback (`v0.2.2 → v0.2.3` portable copies need a one-time manual update because `rv-codec-host.exe` and `raw_r.dll` were added to the whitelist); Per-Machine exit-time auto-apply downgrades to a prompt instead of popping UAC.
- **Bilingual What's New**: Embedded offline `release-notes/vX.Y.Z.json` highlights in English/Simplified Chinese shown in the update dialog and once after an upgrade (modal on empty/`--post-update` launch, non-blocking banner when launched with an image; fresh installs never see it).
- **Windows shell integration (installer tasks)**: Classic `RookieView >` cascading context menu for files and folders (v0.4.0 adds localized `Start slideshow in RookieView` entries for all 47 aliases and `Directory`), plus `Open with` / Default Apps candidate registration for all 19 built-in formats and 19 camera RAW extensions (`RookieView.Image.raw`, totaling 20 ProgIDs and 47 extension aliases) — never changes your current default apps, fully removed on uninstall, and portable builds never write the registry. `.psb`, `.clip`, and HEIC/HEIF are not registered.

> Full changelog: [CHANGELOG.md](CHANGELOG.md).

---

## Roadmap (Planned Features)

`v0.5.0` (2026-12-30, tag `v0.5.0` @ `577889a`) delivered native Windows DX12 HDR output (`BL-028` ③), the `HDR Settings` panel, GPU `33³` 3D LUT (`BL-067`), `PreparedColorCache` governance (`BL-068`), transparency backdrops, RGBA channel inspection, and read-only Ultra HDR probing. The follow-up `BL-082` dependency upgrade (`cf44235`) restored the zero-exemption advisory gate. `v0.4.1` (2026-12-28) hardened capture memory/responsiveness (`BL-078`), F2 rename validation/staging (`BL-079`), and narrow-window overflow menus (`BL-080`). `v0.4.0` (2026-12-28, tag `v0.4.0` @ `4af29c1`) delivered daily file operations, clipboard copy/paste, save visible image, the F2 rename modal, the configurable external editor, the complete slideshow panel with transitions, the `--slideshow` CLI and the classic context-menu slideshow increment. `v0.3.2` (2026-12-27) delivered the maintenance fixes for `BL-075` / `BL-076` / `BL-077`. The next development milestone is `v0.6.0` ([implementation plan](docs/project/plans/2026-12-30-v0.6.0-plan.md)). The Option A SemVer schedule (PATCH strictly for fixes; each feature milestone gets an independent MINOR) is authoritative in [docs/project/roadmap.md](docs/project/roadmap.md):

| Target Milestone | Theme | Planned Scope |
| :--- | :--- | :--- |
| **`v0.3.2`** (PATCH, released 2026-12-27) | Maintenance patch | `BL-075` OSD timer coordination, `BL-076` multi-window CLI `--profile` inheritance, `BL-077` What's New viewport scrolling |
| **`v0.4.1`** (PATCH, 2026-12-28) | Maintenance patch | `BL-078` streaming async capture & budget guard, `BL-079` rename hardening, `BL-080` narrow-window overflow menus |
| **`v0.4.0`** (MINOR, released 2026-12-28) | File operations, clipboard & slideshow | Implemented: `BL-030` in full (7-icon context menu, image/path clipboard, F2 rename, reveal, `Ctrl+E` external editor, complete 1–9 s / Stop / Repeat / Shuffle / None·Fade·Slide·Flip slideshow) + `Ctrl+Alt+S` save visible image + `BL-036` classic context-menu increment + `--slideshow` CLI |
| **`v0.5.0`** (MINOR, released 2026-12-30 @ `577889a`) | Native HDR10/PQ output & color closure | Delivered: `BL-028` ③ `NativeHdrPresenter` + `HDR Settings` (`Alt+H`) + 4-mode transparency backdrops + 5-mode R/G/B/A channels + Ultra HDR read-only probe + `BL-067` / `BL-068` |
| **`v0.6.0`** (MINOR, next development milestone) | Archive viewing & advanced sorting | Planned, in progress: built-in pure-Rust permissive ZIP/CBZ/7Z/CB7/TAR direct viewing (encryption/nesting) + optional user-installed external `7-Zip`/`WinRAR` read-only pipe for RAR/CBR (zero bundled non-free UnRAR) + `BL-029` ② + `BL-035` increment + `cbc5272` real-hardware CUA retest (see [plan](docs/project/plans/2026-12-30-v0.6.0-plan.md)) |
| **`v0.7.0`** (MINOR) | Webtoon & reading/window enhancements | `BL-029` ① + dual-page cover page `Shift+S` + stretch small images + window border/size controls + bookmark manager `F3` + folder sync watching + AI Prompt/animation info |
| **`v0.8.0`** (MINOR) | Batch image converter & CLI pipeline | `BL-031` + `BL-036` increment |
| **`v0.9.0`** (MINOR) | Deep Windows Shell integration, wallpaper & print | `BL-036` Stage 2 + `BL-032` |
| **`v0.10.0`** (MINOR) | Full Settings center, Linux desktop GA & RC hardening | `BL-033` / `BL-035` / `BL-036` + Linux formalization `BL-004` / `BL-024` / `BL-025` + `BL-009` / `BL-042` / `BL-058` / `BL-005` / `BL-069` |
| **`v1.0.0`** (MAJOR) | BandiView v8.06 parity stable GA | Full BandiView `v8.06` feature-equivalence stable release after RC freezes the public contract |

**On-Demand / Post-1.0 pool** (outside the committed `v0.4.0`–`v1.0.0` schedule): `BL-001`, `BL-003`, cross-platform independent HEIC decoding, full `.clip`/`.psb` parsing, and the macOS port. See [docs/project/roadmap.md](docs/project/roadmap.md) for details.

---

## Installation & Quick Start (Windows x64)

- **Requirements**: Windows 10 / Windows 11 (`x86_64`) with **Microsoft Visual C++ 2015–2022 Redistributable (x64)** (`VCRUNTIME140.dll`); setup detects missing runtime and guides you to Microsoft's official download page.
  - *Why dynamic CRT (`/MD`)?* Most Windows PCs already have it installed, and keeping `/MD` avoids cross-DLL heap conflicts with the MSVC runtime toolchain and any future out-of-process native plugin companion binaries.
- **Installer** (`RookieView-v0.5.0-win-x64-setup.exe`): Bilingual English / Simplified Chinese Inno Setup 6 wizard, Per-User default (`%LOCALAPPDATA%\Programs\RookieView\`), preserves user data by default on uninstall, and upgrades previous installations in place with config preserved. **Shell integration** tasks (enabled by default) add the classic `RookieView >` cascading context menu (including `Start slideshow in RookieView` for all aliases and folders) and register RookieView as an `Open with` / Default Apps candidate for 20 formats (47 extension aliases, including 19 camera RAW extensions); existing default associations are never taken over. The binary is not code-signed yet, so Windows SmartScreen may warn on first run.
- **Portable** (`RookieView-v0.5.0-win-x64.zip`): Unzip anywhere; ships with `portable.flag`, `rookieview-updater.exe`, `rv-codec-host.exe`, and `raw_r.dll` so config, cache, logs, and update staging stay inside `<exe_dir>\data\` / `<exe_dir>\.update\` — and it never writes registry entries. (Note: `v0.2.2` portable users need a one-time manual download to `v0.2.3` or later; `v0.2.3+` portable copies—including `v0.5.0`—update seamlessly in-app because no new executable binaries were added.)
- **Scripted version check**: Use `rookieview-cli.exe --version`.

Full directory layout, log redaction rules, and uninstall behavior: [docs/guides/installation-and-data.md](docs/guides/installation-and-data.md).

> **Linux users**: Linux is **Experimental** (`v0.3.1` verified real Wayland/X11 windows and XDG install/uninstall on WSL2; `v0.3.2` verified the full WSL2 build and test suite; `v0.4.0` and `v0.5.0` were verified on WSL2 `ubuntu_dev` with K1/K2/core K3 smoke — WSLg-blocked portal/pointer items remain untested there). The release workflow produces `RookieView-v0.5.0-linux-x64.tar.gz`; `installer/linux/install-user.sh` remains available for XDG user installs and source builds. Full Linux desktop GA (`.deb/AppImage` packaging plus full K3 acceptance) is planned for `v0.10.0`; until then Linux is not yet generally available and full GUI visual acceptance is not complete.

---

## Privacy & Security

- **Local-only & zero telemetry**: Images, bookmarks, and logs never leave your device.
- **Default log redaction**: File and folder names are logged as `<redacted>.<ext>` unless `--debug-log` / `RV_LOG=debug` is explicitly enabled.
- **Signed updates**: Update manifests are verified with a compiled-in Ed25519 public key and fail closed; downloads require HTTPS allow-listed hosts, exact size, and SHA-256 before staging or applying. The signing private key lives only in GitHub Actions Secret `RV_UPDATE_SIGNING_KEY`.
- **Security reports**: Please follow [SECURITY.md](SECURITY.md) instead of opening public vulnerability issues.

---

## Building from Source & Checks

On Windows, run the repository verification script (loads MSVC `vcvars64.bat` automatically):

```powershell
.\scripts\ci\local-check.ps1
```

This runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --locked`, and `cargo build --release -p rv-app --locked`. To also build the bundled `LibRaw 0.22.3` dynamic library and isolated codec host:

```powershell
.\scripts\native\build-libraw.ps1
# Then build rv-codec-host via MSVC vcvars64.bat + nasm-2.16.03 on PATH:
cargo build --release -p rv-app -p rv-codec-host --locked
```

Dependency license and advisory audit:

```powershell
cargo deny --locked check
cargo audit
```

---

## Governance: Open Source, Closed External PRs

RookieView follows the **Open Source, Closed External PRs** model (similar to SQLite and Litestream):
- Source code is open source under **`GPL-3.0-only`**; feel free to audit, build, and fork under its terms.
- The project is maintained by a solo maintainer with an AI agent fleet and **does not accept external code or translation Pull Requests**.
- Bug reports (with version and redacted logs), translation corrections, new language requests, and feature discussions are welcome via **GitHub Issues / Discussions** (see [CONTRIBUTING.md](CONTRIBUTING.md)).

---

## License, Attribution & Docs

- **Source code license**: [`GPL-3.0-only`](LICENSE) (see [ADR-0008](docs/project/decisions/0008-relicense-gpl-3.0-only.md), [`NOTICE`](NOTICE), and [`ATTRIBUTION.md`](ATTRIBUTION.md); separate closed-source commercial licensing may be requested from the maintainer)
- **Documentation license**: Original project docs use [`CC-BY-4.0`](docs/LICENSE-CC-BY-4.0) (scope details in [docs/index.md](docs/index.md))
- **Third-party notices & texts**: [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) · [`THIRD_PARTY_LICENSES.txt`](THIRD_PARTY_LICENSES.txt) (third-party dependencies remain strictly permissive / GPL-3.0-compatible; permissive branch elected for dual-licensed crates)
- **Trademarks & icon provenance**: [`TRADEMARK.md`](TRADEMARK.md) · [`assets/icons/README.md`](assets/icons/README.md)
- **More docs**: [docs/index.md](docs/index.md) · [CHANGELOG.md](CHANGELOG.md) · [docs/project/README.md](docs/project/README.md) · [docs/project/roadmap.md](docs/project/roadmap.md)
