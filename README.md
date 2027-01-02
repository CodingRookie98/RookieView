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
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-v0.6.0-blue" alt="Version v0.6.0" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-blue" alt="License GPL-3.0-only" /></a>
  <a href="docs/LICENSE-CC-BY-4.0"><img src="https://img.shields.io/badge/docs-CC--BY--4.0-lightgrey" alt="Docs CC-BY-4.0" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="Platform Windows x64" />
  <img src="https://img.shields.io/badge/Linux-Experimental%20(Wayland%2FX11%20verified%20on%20WSL2)-orange" alt="Linux Experimental (Wayland/X11 verified on WSL2)" />
</p>

---

**RookieView** is an open-source local image viewer focused on fast startup, sharp GPU-accelerated rendering, keyboard-first workflows, and zero telemetry. Its long-term clean-room feature baseline targets **BandiView v8.06 Professional** (`Build 35311`, see [ADR-0007](docs/project/decisions/0007-parity-baseline-bandiview-v8.06.md)).

- **Author**: `CodingRookie98` · **Repository**: [https://github.com/CodingRookie98/RookieView](https://github.com/CodingRookie98/RookieView)
- **Stage**: `v0.6.0` (`2027-01-02`) adds direct archive viewing, an optional external RAR/CBR read-only pipe, advanced Explorer natural sorting, and native archive associations. The next milestone is `v0.7.0` (Webtoon reading, dual-page/cover controls, bookmark manager and more, per the [roadmap](docs/project/roadmap.md)).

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
  <sub><em>Left: Light theme Dual-Page (L→R) reading mode &nbsp;·&nbsp; Right: Simplified Chinese File Navigator (Grid view) with the top thumbnail filmstrip</em></sub>
</p>

<p align="center">
  <img src="docs/assets/preview-meta-info-zh.png" width="49%" alt="RookieView Meta Information dialog in Simplified Chinese (dark theme)" />
  <img src="docs/assets/preview-settings-zh.png" width="49%" alt="RookieView Settings View and Input page with paired-file grouping option in Simplified Chinese (dark theme)" />
  <br />
  <sub><em>Meta Information dialog &nbsp;·&nbsp; Settings → View &amp; Input with the same-name paired-file grouping option (Simplified Chinese, dark theme)</em></sub>
</p>

---

## Platform Support Status

| Platform | Status | Notes |
| :--- | :---: | :--- |
| **Windows 10 / 11 (`x86_64`)** | **Supported (Primary)** | The primary platform: native DX12 HDR output, archive viewing (built-in ZIP/CBZ, 7Z/CB7, TAR plus optional read-only RAR/CBR via your own 7-Zip/UnRAR), 19 built-in image formats + 19 camera RAW formats, per-user/per-machine installers, portable zip, CLI companion and Shell integration. |
| **Linux (`x86_64`)** | **Experimental (Wayland/X11 verified on WSL2)** | Wayland and X11 desktop windows plus XDG user install/uninstall are verified on WSL2 `ubuntu_dev`; Linux stays experimental until `.deb`/AppImage packaging and full K3 acceptance land, with GA planned for `v0.10.0`. Non-Windows monitor ICC safely falls back to sRGB. |
| **macOS** | **Not yet supported** | No test hardware yet; the core crates remain pure Rust and platform-free. |

---

## What's New in v0.6.0

- **Direct archive viewing**: browse ZIP/CBZ, 7Z/CB7 and TAR/.tar.gz read-only in place, including encrypted headers, member passwords and limited nesting, plus an optional external read-only RAR/CBR pipe through your own 7-Zip/UnRAR (never bundled).
- **Advanced sorting & grouping**: pick Explorer natural order, archive/folder grouping modes, and header-metadata sorting for files inside archives, with consistent results on every platform.
- **Read-only guards & native archive associations**: archive sessions disable destructive in-place actions while keeping pixel copy/save, and the Windows installer adds `Open` entries for the 6 native archive formats without touching default apps or the registry from portable builds.

Full release history: [CHANGELOG.md](CHANGELOG.md).

---

## Features

| Area | Capabilities | Shortcuts / Entry | Notes & Boundaries |
| :--- | :--- | :--- | :--- |
| **Formats & Decoding** | 19 built-in formats — PNG, JPEG, BMP, WebP, GIF, TIFF, ICO, TGA, QOI, PNM, Radiance HDR, OpenEXR, DDS, JPEG XL, PSD, SVG, JPEG 2000, PCX, AVIF — plus 19 camera RAW extensions, animated GIF/WebP playback, and EXIF orientation correction. | Open (`Ctrl+O`), drag-and-drop, file associations | RAW decodes out-of-process through a sandboxed host with bundled, replaceable `LibRaw 0.22.3`; HEIF is a WIC probe-only hint (no bundled HEVC decoder); Ultra HDR is a read-only Gain Map probe. |
| **Archive Viewing** | Built-in pure-Rust read-only `ZIP/CBZ`, `7Z/CB7` (solid and encrypted headers) and `TAR/.tar.gz` with finite nesting (≤3 layers) and per-layer passwords; optional external read-only `RAR/CBR` through a user-installed `7-Zip 24.01+` (recommended `26.x`) or `UnRAR 7.30+` (never bundled). | Open a `.zip`/`.cbz`/`.7z`/`.cb7`/`.tar`/`.tgz`/`.rar`/`.cbr` file; `Go Up` and password prompts in the archive bar | Read-only source guards disable in-place destructive actions; pixel `Ctrl+C` / `Ctrl+Alt+S` still copy/save the visible image with sanitized names. Missing external tool → clear installation hint. |
| **Color, Rendering & HDR** | GPU tiled `wgpu` rendering with Lanczos3/Bicubic resampling, ICC/cICP color management, a `33³` 3D monitor LUT, Windows native DX12 `scRGB` / `HDR10 PQ` output with the `HDR Settings` panel, 4 transparency backdrops, 5 isolated RGBA channel views, Soften/Soften+Sharpen/Invert/Grayscale/Sepia and BT.2408 / Reinhard / Clip HDR→SDR tone mapping. | `Alt+H` HDR Settings, `Ctrl+Shift+I` cycles ICC mode, `0`/`1` fit/1:1, `Ctrl+K` fix zoom, `Z`/`Shift+Z` fine zoom | `Off`/`sRGB`/`Monitor` ICC modes; non-Windows monitor ICC falls back to sRGB; fade/invert and visual adjustments stay session-only. |
| **Browsing, Sorting & File Ops** | Single / Dual-page (`L→R`·`R→L`) with cover toggle and page swap, zoom/pan and scroll lock, Explorer natural order plus advanced sort/group modes, slideshow with 1–9 s intervals/repeat/shuffle/transitions, navigator grid with thumbnail filmstrip, bookmarks (`Ctrl+B`), copy/move to Photo Folders, clipboard copy/paste, save visible image, rename, trash/permanent delete, external editor. | `←/→`, `Home/End`, `Ctrl+C/V`, `Ctrl+Alt+S`, `F2`, `Del`/`Shift+Del`, `Ctrl+E`, `Ctrl+1..9` | Destructive actions are auto-disabled inside archives and for in-memory clipboard images; deletion goes to the Recycle Bin by default with mandatory confirmation for permanent delete. |
| **UI, Themes & i18n** | Dark / Light / System theme, responsive narrow-window overflow menus down to `240 px`, toggleable EXIF/GPS overlay and Meta Information modal, and live `English` / `简体中文` switching. | `Tab` EXIF overlay, `Ctrl+,` Settings, `F1` About, `Enter` File Navigator | Settings center covers General, View & Input, Photo Folders, Updates and Diagnostics; language can follow the OS or be switched at runtime. |
| **Deployment, Updates & Privacy** | Per-User / Per-Machine Windows installer and zero-registry portable zip, native Shell context menus and associations, `rookieview-cli.exe` companion, Ed25519-signed dual-channel (`Stable`/`Preview`) updates, redacted logs and one-click sanitized diagnostics bundle `.zip`. | `rookieview-cli.exe --version`; Settings → Updates / Diagnostics | No default-app hijack (candidates only), zero telemetry; updates verify signature, HTTPS allow-list, exact size and SHA-256 before applying; portable builds never write the registry. |

---

## Roadmap (Planned Features)

Upcoming milestones only — the Option A SemVer schedule (PATCH strictly for fixes; each feature milestone gets an independent MINOR) is authoritative in [docs/project/roadmap.md](docs/project/roadmap.md):

| Target Milestone | Theme | Planned Scope |
| :--- | :--- | :--- |
| **`v0.7.0`** (MINOR) | Webtoon & reading/window enhancements | Webtoon vertical reading with floating minimap, dual-page cover page, stretch small images, window border/size controls, bookmark manager, folder sync watching, AI prompt/animation info |
| **`v0.8.0`** (MINOR) | Batch image converter & CLI pipeline | Standalone Image Conversion window (queue, rotate/resize, checkerboard preview) and batch CLI pipeline |
| **`v0.9.0`** (MINOR) | Deep Windows Shell integration, wallpaper & print | Native Win11 context menu and thumbnail provider (`rv_shell.dll`), desktop wallpaper, print preview dialog |
| **`v0.10.0`** (MINOR) | Full Settings center, Linux desktop GA & RC hardening | Complete `Configuration` pages (Association, Context Menu, shortcuts…), `.deb`/AppImage Linux distribution and full K3 acceptance, startup/performance hardening |
| **`v1.0.0`** (MAJOR) | BandiView v8.06 parity stable GA | BandiView `v8.06` feature-equivalence stable release after RC freezes the public contract |

**On-Demand / Post-1.0 pool** (outside the committed schedule): cross-platform independent HEIC decoding, full `.clip`/`.psb` parsing, additional UI languages, static CRT evaluation, and the macOS port. See [docs/project/roadmap.md](docs/project/roadmap.md) for details.

---

## Installation & Quick Start (Windows x64)

- **Requirements**: Windows 10 / Windows 11 (`x86_64`) with **Microsoft Visual C++ 2015–2022 Redistributable (x64)** (`VCRUNTIME140.dll`); setup detects a missing runtime and guides you to Microsoft's official download page.
  - *Why dynamic CRT (`/MD`)?* Most Windows PCs already have it installed, and keeping `/MD` avoids cross-DLL heap conflicts with the MSVC runtime toolchain and any future out-of-process native plugin companion binaries.
- **Installer** (`RookieView-v0.6.0-win-x64-setup.exe`): Bilingual English / Simplified Chinese Inno Setup 6 wizard, Per-User default (`%LOCALAPPDATA%\Programs\RookieView\`), preserves user data by default on uninstall, and upgrades previous installations in place with config preserved. **Shell integration** tasks (enabled by default) add the classic `RookieView >` cascading context menu (including `Start slideshow in RookieView` for all image aliases and folders) and register RookieView as an `Open with` / Default Apps candidate for 20 image formats (47 extension aliases, including 19 camera RAW extensions) plus 6 native archive extensions (`.zip`, `.cbz`, `.7z`, `.cb7`, `.tar`, `.tgz` — `Open` only, no slideshow entry, no `.rar`/`.cbr`/generic `.gz`); existing default associations are never taken over. The binary is not code-signed yet, so Windows SmartScreen may warn on first run.
- **Portable** (`RookieView-v0.6.0-win-x64.zip`): Unzip anywhere; ships with `portable.flag`, `rookieview-updater.exe`, `rv-codec-host.exe`, and `raw_r.dll` so config, cache, logs, and update staging stay inside `<exe_dir>\data\` / `<exe_dir>\.update\` — and it never writes registry entries. (Note: `v0.2.2` portable users need a one-time manual download to `v0.2.3` or later; `v0.2.3+` portable copies—including `v0.6.0`—update seamlessly in-app because no new executable binaries were added.)
- **Scripted version check**: Use `rookieview-cli.exe --version`.

Full directory layout, log redaction rules, and uninstall behavior: [docs/guides/installation-and-data.md](docs/guides/installation-and-data.md).

> **Linux users**: Linux is **Experimental** (K1–K3 were verified on WSL2 `ubuntu_dev` for `v0.6.0`, while WSLg-blocked portal/pointer items remain untested there). The release workflow produces `RookieView-v0.6.0-linux-x64.tar.gz`; `installer/linux/install-user.sh` remains available for XDG user installs and source builds. Full Linux desktop GA (`.deb`/AppImage packaging plus full K3 acceptance) is planned for `v0.10.0`; until then Linux is not yet generally available and full GUI visual acceptance is not complete.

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
