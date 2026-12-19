# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - 2026-12-19

Feature and polish release adding interactive navigation refinements, a monochrome SVG icon set, optional Windows Explorer integration, and quieter diagnostics.

### Added

- **Navigation & File Management (`rv-core`, `rv-ui`, `rv-app`)**:
  - Top-bar **GPS** button that opens the current image's GPS coordinates in OpenStreetMap in the default browser (toast hint when the image has no GPS data).
  - Draggable bottom **Scrubber** progress bar for jumping to any image in the current directory without disturbing existing transport controls.
  - **Photo Folder** panel supports **Copy / Move / Open** per slot: Move relocates files without overwriting duplicate names, refreshes the list to an adjacent image, and Open reveals the destination folder in the system file manager.
  - **Sort** panel adds **Date taken** (EXIF DateTimeOriginal, falling back to DateTimeDigitized) and **Date created**, each in ascending and descending order; images without a date sort last and ties stay natural-name ascending while keeping the current selection.
- **Monochrome SVG Icon Set (`rv-ui`, `assets/icons/ui`)**:
  - Replaced colored emoji and symbol glyphs across chrome with theme-colored monochrome line SVG icons (Lucide, ISC), and refined the menu quick-action bar, row height alignment and button states.
- **Windows Shell Integration (`installer/windows/rookieview.iss`)**:
  - Optional installer tasks register RookieView as an **Open with** / Default apps candidate for the 10 decoded image formats (aliases included, never overriding existing defaults) and add classic cascading **RookieView >** context-menu entries (`Open with RookieView` on files, `Browse folder in RookieView` on folders); uninstall removes the keys and portable mode writes nothing to the registry.

### Changed

- **Narrow-Window Chrome Layout (`rv-ui`)**: The update notice bar and the EXIF overlay no longer overlap at window widths of 640 px or less.
- **Diagnostics (`rv-app`)**: `--debug-log` / `RV_LOG=debug` now keeps third-party targets (`wgpu`, `naga`, etc.) at `Warn` while raising only `rv_*` targets to `Debug`; normal mode remains `Info` and `RV_LOG` keeps its existing debug-enable override semantics.
- **QA Tooling (`scripts/qa`)**: `s2-acceptance.ps1` reads the expected `RookieView <version>` substring from the workspace `Cargo.toml` `[workspace.package]` `version` instead of hard-coding an old version; the QA README reflects the dynamic version check.
- **Workspace Version**: Bumped the Cargo workspace version to `0.1.1`.

### Fixed

- **OSD Reset (`rv-ui`)**: `ViewFit` / `ViewActualSize` now clear a stale zoom-percentage OSD hint instead of leaving the previous zoom value on screen.

## [0.1.0] - 2026-12-18

First feature-complete release of **RookieView** targeting clean-room feature parity with **BandiView v8.06 Professional** (`Build 35311`, [ADR-0007](./docs/project/decisions/0007-parity-baseline-bandiview-v8.06.md)).

### Added

- **BandiView-Aligned Shell, Chrome & Navigation (`rv-core`, `rv-ui`, `rv-app`)**:
  - Borderless dark/light adaptive titlebar (`32px`) & responsive menubar (`34px`) with Hide Chrome toggle (`Space`), Mini Titlebar (`Alt+Enter`), and full-screen edge auto-show (`130px` hover bottom bar with lock & exit grace timer).
  - Keyboard/mouse profile switcher (`BandiViewDefault` vs `ClassicZoom`), instant `Enter` File Navigator modal (List & Grid views, Name/Date/Size/Type sorting), `Ctrl+B` Bookmarks panel, and `Copy to Photo Folder` (`1..=20` configurable slots).
  - Dual-Page reading modes (`DualLtr` / `DualRtl`) with separate cover toggle (`cover_separate`), spread alignment, and swap (`7`), plus automatic animation playback bar (GIF/animated formats, Play/Pause, `-`/`+` speed, segmented frame progress bar) and slideshow mode with progress badge.
  - Persistent corner EXIF/file metadata overlay (`Tab`), context menu, top-right percentage OSD + boundary folder jump hints (`↑`/`↓`), and persistent config/bookmarks (`config.json`, `bookmarks.json`, portable mode via `portable.flag`).
- **GPU-Accelerated Viewport Rendering (`rv-render`, `rv-image`)**:
  - High-quality `wgpu` Lanczos3/Bicubic viewport resampling (`rv-render`), pre-decode prefetch pool, and EXIF orientation normalization (`kamadak-exif`).
- **Theme System & About Metadata (`rv-core`, `rv-ui`)**:
  - `System` (OS appearance live sync via GPUI `observe_window_appearance`, default) / `Dark` (`#202020`) / `Light` (`#f3f4f6`) color palettes covering both window chrome and canvas background.
  - `About` dialog displays version, author (`CodingRookie98`), clickable GitHub repository link (`https://github.com/CodingRookie98/RookieView`), language/theme/update-channel controls, and `Open Logs Folder`.
- **Application Icon & Branding**:
  - Processed the user-supplied Gemini RV-eye artwork into transparent rounded icon assets (1024 master, 16–512 px hicolor PNGs, multi-frame Windows ICO), embedded it in the Windows executable / taskbar / titlebar and installer, and installed it through the Linux hicolor/desktop flow (`scripts/release/build-icon-assets.py`).
- **Localization (`locales/en`, `locales/zh-CN`)**:
  - Embedded Mozilla Fluent (`fluent-bundle`) English & Simplified Chinese localization with `Auto` OS locale detection, instant runtime switching, zero BiDi isolation leakage, and AST parity verification tests.
- **Local Diagnostics & Dual-Channel Update Checker (`rv-app`)**:
  - Rotating local logs (`5 MiB × 5`) with default path/filename redaction (`--debug-log` / `RV_LOG=debug` opt-in), standalone `crash-*.log` panic reports (last 10 retained), and zero-telemetry local diagnostics.
  - Privacy-first HTTPS updater (`channels.json` v2 + v1 fallback) supporting `Stable` / `Preview` channels, downgrade protection, 24h auto-check cooldown, `Skip Version`, and SHA-256 verification helpers.
- **Installers & Cross-Platform Support (`installer/`, `docs/guides/`)**:
  - Bilingual (`English` / `简体中文`) Inno Setup 6 Windows installer supporting Per-User (default, zero-UAC) and Per-Machine installs, optional user data cleanup on uninstall, plus Linux `x86_64` build & XDG user install script (`installer/linux/install-user.sh`).

### Changed

- **Licensing (`ADR-0008`)**: Switched project source code license from `Apache-2.0` to **`GPL-3.0-only`** prior to first public release (`docs/` original documentation remains `CC-BY-4.0`). Third-party dependencies remain strictly permissive (`Apache-2.0`/GPL-3.0-compatible; no external copyleft-only GPL/LGPL/AGPL crates) to preserve clean solo-maintainer copyright lineage.

### Fixed

- **Windows Launches, CLI & Icon Compatibility**: The main `rookieview.exe` release executable now uses the Windows GUI subsystem, so launching from Explorer no longer opens an accompanying console window. A console-subsystem companion `rookieview-cli.exe` ships beside it for reliable scripted output (`rookieview-cli.exe --version`); it forwards arguments and relays the child exit code. Sub-256 px ICO frames are now stored as 32-bit DIBs (256 px stays PNG) for broader Windows shell/installer compatibility.

## [0.0.1] - 2026-12-17

Initial MVP release of **RookieView** — a minimal Windows x64 GPUI-based local image viewer.

### Added

- **Image Decoding & EXIF Orientation (`rv-image`)**:
  - First-frame decoding for **PNG**, **JPEG** (`.jpg` / `.jpeg`), **BMP**, **WebP**, and **GIF** into unified `Rgba8` buffers.
  - Automatic **EXIF Orientation** correction on load.
  - Graceful error handling for corrupted, unsupported, empty, or oversized inputs without crashing.
- **Same-Directory Browsing & Document State (`rv-core`)**:
  - Single-level directory scanning (case-insensitive extension filtering) with **natural filename sorting**.
  - Previous / Next (`Left` / `Right`), First / Last (`Home` / `End`), step (`PageUp` / `PageDown`) navigation, and dynamic window title formatting (`filename [i/n] widthxheight`).
- **Interactive Viewport & Transforms (`rv-ui`, `rv-app`)**:
  - **Fit-to-window** (`0`) and **1:1 original size** (`1`) view modes, preserving the active fit policy on window resize.
  - **Cursor-anchored mouse wheel zoom** (10%–400%) and **click-and-drag panning**.
  - **90° / 180° rotation** (`Alt+Left` / `Alt+Right` / `Ctrl+R` / `Alt+Down` / `Alt+Up` reset), **horizontal/vertical flip** (`Ctrl+M` / `Ctrl+F`), toolbar quick buttons, and **fullscreen toggle** (`F11` / double-click, `Esc` to exit).
- **Entry Points & Error Protection (`rv-app`)**:
  - Launch directly with a file path (`rookieview.exe <path>`), open via native Windows file dialog (`Ctrl+O`), or **drag-and-drop** a file into the window (with an empty welcome state when launched without arguments).
  - Non-crashing user-visible error feedback on unreadable or malformed files.
- **Licensing & Compliance**:
  - Licensed under **Apache License 2.0** (`Apache-2.0`), accompanied by [`LICENSE`](./LICENSE), [`NOTICE`](./NOTICE), [`ATTRIBUTION.md`](./ATTRIBUTION.md), [`TRADEMARK.md`](./TRADEMARK.md), [`CONTRIBUTING.md`](./CONTRIBUTING.md), and [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md).
