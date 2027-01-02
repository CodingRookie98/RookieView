# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.6.0] - 2027-01-02

Minor feature release delivering direct read-only archive viewing (`rv-archive` + typed `DocumentRef`, `ADR-0014`), optional external read-only RAR/CBR piping (zero bundled non-free `UnRAR`), advanced sorting (`BL-029` ②), read-only archive guards, and `BL-035` native archive association candidates. **Status: `RELEASED` / 已发布 2027-01-02** (`main` merge commit `598c774`, CI fix `9a9b4a7`, annotated tag `v0.6.0` object `104bb3a11211fcb80ba61400ba7a9734866c6f81` → commit `9a9b4a7501e88979eda883cc564f67574bb41cb1`; GitHub Release <https://github.com/CodingRookie98/RookieView/releases/tag/v0.6.0> `publishedAt: 2027-01-02T07:50:24Z`, `isDraft: false`, `isPrerelease: false`). CI run [`53264003149`](https://github.com/CodingRookie98/RookieView/actions/runs/53264003149) and Release run [`53266823559`](https://github.com/CodingRookie98/RookieView/actions/runs/53266823559) are all green (`Windows x64`, `Linux x64`, `License & Advisory Gate`, zero advisory ignores; `Linux x64 release tarball` 12m01s, `Windows x64 release artifacts` 16m07s, `Publish GitHub release and rolling update manifest` 18s). Initial CI run `53261340642` and initial Release run `53261339880` failed on a host-7z assumption in `wave2c_rar_mock_cli.rs:814` (publish skipped), fixed by `9a9b4a7`. Wave 4C gates closed — `CUA-03b` live GUI pass, `R1` `cbc5272` HDR cross-monitor round-trip live pass, `S5` `BL-035` real `HKCU` install/uninstall 22/22 pass, and real `7-Zip 26.07` CLI discovery/protocol verified. Published release assets (sizes/SHA-256 verified against `SHA256SUMS.txt` + GitHub digests): `RookieView-v0.6.0-win-x64-setup.exe` `13,835,421` bytes `6040251f58ffccea447e7df2e13f2ea91f1d7723ee6a6a46e695f52d09bfc5c3`; `RookieView-v0.6.0-win-x64.zip` `18,179,944` bytes `6179e5a38a293319705bc08e6651bec317a1e7736d0785fe22e5e7390eb8e9ab`; `RookieView-v0.6.0-linux-x64.tar.gz` `22,526,794` bytes `b475cd542f9a73b219a645384c55b3b860a952a6454e4a244fbbff826036a0fb`; `LibRaw-0.22.3.tar.gz` `612,705` bytes `7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c`; `SHA256SUMS.txt` `386` bytes `33642b02a7f9be23d7c1f517f331e763c020a79a8ba4bad97eb3db5d2f43cc57`. Rolling `update-manifest`: `channels.json` `10,436` bytes `27cf1a338abaca23c2f61dce24dd6b262c78a39ff2f7940e33ee49abc510807b` (`schema_version: 2`, `generated_at: "2027-01-02T07:50:25Z"`, `stable.version: "0.6.0"`, all three stable assets match exact SHA-256 & sizes) and `channels.json.sig` `89` bytes `fd2a31e84ec3b300fb4cd51c94414bafb2be30bb873acd444a660239fc46d4d7`. Merged local branches deleted (6): `feat/v0.2.3`, `feat/v0.3.0`, `feat/v0.4.0`, `feat/v0.5.0-hdr-color`, `feat/v0.6.0-archives`, `fix/v0.4.1`. Honest boundaries: `real-RAR5-sample UNVERIFIED` (no real `.rar5` sample on this machine; no WinRAR), `R2` `T-03` `1295.2ms > 1000ms` tracked in `BL-058`/`BL-005`, physical `>200 nits` chromaticity only `PARTIAL`, real `0.3.2 -> 0.6.0` in-place upgrade not exercised, and `BL-087` remains open; the `scripts/qa/v011-shell-registration.ps1` line-601 PowerShell 5.1 string-arithmetic defect was fixed in the final gate commit. Next milestone: `v0.7.0` (Webtoon / Minimap / `BL-029` ① / `BL-084` / `BL-085`).

### Added

- **Built-in pure-Rust archive viewing (`rv-archive`, `DocumentRef`, `2d62b8d`, `9baa3ce`, `8438f53`, `80cf1c7`)**: read-only browsing for `ZIP/CBZ`, `7Z/CB7`, and `TAR/.tar.gz` (regular-file whitelist, zero C bindings, zero `tokio`), Unicode/Shift-JIS/GB18030 filename decoding, path-traversal blocking, and default limits (`64 MiB` per member, `512 MiB` per session, `20,000` entries, nesting depth `<= 3`).
- **Encryption, nesting & solid 7Z cache (`9baa3ce`, `cdf1b2f`, `80cf1c7`)**: distinct header-only vs. member password errors, bilingual password modal with per-layer input and single-flight backoff, non-blocking solid 7Z scan progress with a bounded process-wide solid-block cache, and read-only parent/child nested navigation.
- **Optional external read-only RAR/CBR pipe (`cdf1b2f`, `8438f53`)**: discovers user-installed `7-Zip`/`UnRAR` (never `WinRAR.exe` GUI or `7zr`) with a Settings path override; argv-only invocation with `--` terminator, Job Object guard, timeout/cancel, concurrent bounded `stdout`/`stderr` drains, version gating, and password redaction. Verified via mock CLI suite (`MOCK-VERIFIED / real-CLI UNVERIFIED`).
- **Advanced sorting (`BL-029` ②, `a5bef4f`, `eed51be`, `8438f53`, `9eba438`)**: persisted natural-sort mode (`StrCmpLogicalW` on Windows with aligned non-Windows Unicode collation), archive/folder grouping modes (`Mixed`, `FoldersAndArchivesFirst`, `ArchiveGrouping`), and header-metadata sorting (never falling back to host `fs::metadata`).
- **Read-only guards & installer associations (`BL-035` increment, `aa4fc14`, `80cf1c7`)**: disables destructive in-place archive actions while retaining pixel `Ctrl+C` / `Ctrl+Alt+S` with sanitized save stems; registers only the 6 built-in formats (`.zip`/`.cbz`/`.7z`/`.cb7`/`.tar`/`.tgz`) with `Open` only (no slideshow, no `.rar`/`.cbr`/generic `.gz`, no default-app hijack, portable zero-registry).

### Changed

- **Structured archive errors & i18n (`a5bef4f`, `80cf1c7`)**: expanded `ImageErrorKind` with 10 archive-specific variants mapped across Fluent `en` / `zh-CN` bundles (30 total).
- **Version & advisory maintenance (`fd39bc1`)**: bumped workspace `Cargo.toml`, Windows installer `AppVersion`, embedded What's New (`release-notes/v0.6.0.json`), and release-manifest checks from `0.5.0` to `0.6.0`; upgraded `zgvariant 2.1.0` and `zbus 5.19.3`/`6.12.0` to clear `RUSTSEC-2026-0751`/`0752` with zero advisory ignores.

### Fixed

- **Red-team H1–H3, M1, M3 & hardening (`9eba438`)**: wired `PlatformNaturalComparator` into live `ViewerSession` opening/resorting; bounded external RAR/CBR `stdout` by compression ratio and member/session caps via `read_bounded` and preserved missing entry sizes as `None`; added monotonic `open_seq` cancellation fencing, independent dual-page decode cancel tokens, safe `open_stack` / outer-format preservation on nested open failure, single-pass archive listing, archive-safe animation probing, dynamic Windows registry buffer sizing, and `RandomState` solid-cache password tags.

## [0.5.0] - 2026-12-30

Minor feature release delivering Windows native DX12 HDR output (`BL-028` ③, Route A `WS_POPUP` underlay preferring `scRGB` with `HDR10/PQ` fallback), the `HDR Settings` panel (`Alt+H`), GPU `33³` 3D monitor LUT (`BL-067`), `PreparedColorCache` memory governance (`BL-068`), 4-mode transparency backdrops, 5-mode RGBA channel inspection, read-only Ultra HDR / ISO 21496-1 Gain Map probing, and `v0.4.1` low-severity review cleanups (`F7`/`F8`/`F9`/`F11`). Release status: published 2026-12-30 (`main` merge commit `577889a`, annotated tag `v0.5.0`, GitHub Release and rolling `update-manifest` verified). The follow-up `BL-082` dependency upgrade (`cf44235`, upgrading `zbus`/`zvariant` to clear `RUSTSEC-2026-0724`/`0740`/`0741`) was merged to `main` and restored CI run `52697488566` to green with no advisory ignores. Zero added third-party crates for this release (`Cargo.lock` only updates the six workspace crate versions; `windows-sys` enables `Win32_Devices_Display`).

### Added

- **Native Windows HDR presentation (`BL-028` ③, `7e6c986`, `8b75bfc`, `cbc5272`)**: Route A unowned `WS_POPUP` DX12 underlay (`NativeHdrPresenter` + `SetWindowSubclass` listener) with `scRGB (Rgba16Float / ExtendedSrgbLinear)` preferred and `HDR10/PQ (Rgb10a2Unorm / Bt2100Pq)` fallback, dynamic `Transparent`/`Opaque` main-window switching, `DisplayConfig` + `DXGIOutput6` peak/SDR-white telemetry (with lazy hidden underlay probing on HDR-enabled displays so `Detected Peak` reports live DXGI luminance even on SDR images), and `Backends::DX12` preference on Windows (falling back to `PRIMARY` only if DX12 fails).
- **`HDR Settings` panel (`f9f0d09`, `8b75bfc`)**: dedicated `chrome/panel_hdr.rs` (`TopPanelKind::Hdr`, `Alt+H`, top bar, overflow menu, context menu) exposing read-only display/source HDR telemetry, persisted `HdrOutputMode` (`Off`/`Auto`/`On`), peak/SDR-white overrides with reset, `ToneMapOperator`, and session-only `Exposure EV`. Top-bar HDR active state highlights strictly when a native HDR pipeline is active.
- **Transparency backdrops & RGBA channel views (`5d07c71`, `f9f0d09`, `2807486`)**: persisted 4-mode `TransparencyBgMode` (`Checkerboard`/`Black`/`White`/`ThemeBg`) and session-only 5-mode `ColorChannelView` (`Rgb`/`Red`/`Green`/`Blue`/`Alpha`); `Alpha` bypasses EOTF/adjustments/tone-map/OETF/3D LUT/backdrops; `Ctrl+C` and `Ctrl+Alt+S` follow the visible channel and backdrop via `compose_visible_cpu_with_bg`.
- **Ultra HDR / ISO 21496-1 Gain Map prober (`34372bf`, `f9f0d09`)**: zero-new-dependency pure-Rust bounded parser for APP1 XMP `hdrgm:*`, APP2 MPF secondary entries, and APP2 ISO/TS 21496-1 payloads, displayed in the Meta Information modal when present. Full linear-light decoding and dynamic headroom compositing are deferred to `v0.7.0+` (`BL-084`, confirmed deferred from `v0.6.0`; requires byte-level verification against `libultrahdr` of ISO 21496-1 `flags` and signedness first).

### Changed

- **Version metadata**: workspace `Cargo.toml`, Windows installer `AppVersion`, embedded What's New notes (`release-notes/v0.5.0.json`) and release-manifest consistency check bumped from `0.4.1` to `0.5.0`; `Cargo.lock` only updates the six workspace crate versions.
- **GPU 3D monitor LUT (`BL-067`, `5d07c71`, `5777546`)**: replaced interactive per-frame CPU `moxcms` region color transforms with a cached `33×33×33` `Rgba16Float` GPU 3D LUT (287 KiB), applied strictly after sRGB OETF to the foreground (never to backdrops or native HDR outputs).
- **`PreparedColorCache` governance (`BL-068`, `5777546`)**: moved `3×3` primaries-to-Rec.709 gamut matrices into WGSL (`Rgba16F` zero extra CPU copy), fixed `evict_image`/`release_offscreen_target` cleanup, and enforced a `256 MiB` budget with `try_reserve_exact` and on-demand per-tile ICC fallback.
- **Responsive narrow-window top panels (`8b75bfc`)**: added `top_panel_metrics(view_w, view_h, top_offset)` with shared `rv-top-panel-scroll` scrolling down to `240 px` logical width (removing nested fixed `520 px` inner scroll caps in `panel_hdr.rs`/`panel_image.rs`/`panel_zoom.rs`) and `.flex_shrink_0()` on the Meta Information footer.
- **Refactors (`1aa087c`)**: split `crates/rv-app/src/platform/shell_ops.rs` into a directory module (`F11`).

### Fixed

- **WGSL HDR math (`dea70a8`)**: corrected `Hdr10Pq` (Rec.709→Rec.2020 + ST.2084 over `10,000 nits`, removing erroneous `display_headroom` division) and `ScRgbLinear` (`sdr_white_nits / 80.0`, removing upper `1.0` clamp), backed by offscreen GPU tests.
- **R1 red-team fixes (`2807486`)**: fixed `SubclassShared` `Arc` reclamation on `Drop`/`WM_NCDESTROY`, hiding unowned HDR underlay when main window is minimized/hidden, HDR linear backdrop/`clear_color` compositing (plus GPU regression `v050_hdr_backdrop_regression`), `HMONITOR`-scoped `display_change_seq` preserving the 2s TTL, deferred color prep/static-frame dedup/`LoadingOnly` hide, dropping old `Surface` before `Lost` recreation, `Auto` detection strictly via `color.is_hdr`, and CPU `R/G/B` single-channel source-color conversion order.
- **Cross-monitor peak refresh (`cbc5272`)**: aligned underlay HWND bounds via `sync_geometry_for_probe()` before querying DXGI `surface_max_nits()` to eliminate stale peak readings across `AUO20ED ↔ XMI300C` round-trips. Released with `v0.5.0` and covered by unit/structural contract tests (`v050_hdr_presenter` 4/4), but the real-hardware Windows CUA retest on `AUO20ED ↔ XMI300C` is still unverified (scheduled before `v0.6.0` Tier 3).
- **`v0.4.1` low-severity notes (`9c6d68b`)**: resolved `F7`, `F8`, and `F9`.

## [0.4.1] - 2026-12-28

Maintenance patch release hardening capture memory/responsiveness (`BL-078`), F2 rename validation and Windows case-only staging (`BL-079`), and narrow-window responsive overflow menus (`BL-080`). Zero third-party dependency changes (`Cargo.lock` only updates the six workspace crate versions).

### Changed

- **Version metadata**: workspace `Cargo.toml`, Windows installer `AppVersion`, embedded What's New notes (`release-notes/v0.4.1.json`) and the release-manifest consistency check bumped from `0.4.0` to `0.4.1`; `Cargo.lock` only updates the version fields of the six workspace crates (`rv-app`, `rv-codec-host`, `rv-core`, `rv-image`, `rv-render`, `rv-ui`).
- **Module splits (`378dc60`)**: extracted `crates/rv-ui/src/capture_filter.rs` from `capture.rs` and `crates/rv-ui/src/chrome/menubar_overflow.rs` from `chrome/menubar.rs` so all modified `rv-ui` modules remain within repository line-budget checks without relaxing contract tests.

### Fixed

- **Streaming async capture & memory budget guard (`BL-078`, `4ce8e63`, `21ce932`)**: replaced full-image `Vec<[f32; 4]>` buffers with O(1) streaming (`ImageFilterKind::None`) and a bounded `<= 5`-row `RollingRowRing` (`Soften` / `SoftenAndSharpen`, bit-exact vs. `v0.4.0`); enforced a `50 MP / 200 MB` RGBA8 budget and a `64 MiB` row-ring budget with fallible `Vec::try_reserve_exact` allocations (blocking extreme aspect ratios such as `10,000,000×5` as `ImageError::TooLarge`); offloaded transparency scanning, BGRA→RGBA8 conversion, CPU rendering/transforms/color management, and clipboard/save I/O to `background_executor()` with trigger-time snapshots, straight-alpha preservation, NaN/non-finite f16 alpha handling, and a monotonic `Ctrl+C` generation guard (`clipboard_copy_gen`). (GPU readback remains on the UI thread because `presenter` is `!Send`.)
- **F2 rename hardening (`BL-079`, `51156ed`, `21ce932`)**: added Unicode char-based validation rejecting `CONIN$`, `CONOUT$`, `COM1–9`, `LPT1–9`, and superscript `COM¹⁻³`/`LPT¹⁻³` (case-insensitive, stem trailing spaces and extensions); replaced predictable temporary staging names with 128-bit `ring::rand::SystemRandom` hex tokens and no-clobber two-step renames (8 bounded collision retries); logged and surfaced rollback failures with the original error, rollback error, and stranded staging path while propagating `PermissionDenied`/`NotFound` directly; added a non-blocking localized extension-change warning.
- **Narrow-window overflow menus (`BL-080`, `d5773d7`, `21ce932`)**: added responsive `...` overflow popovers to the top menubar (`>= 900 px` unchanged) and bottom hover bar (`>= 680 px` unchanged) with a `< 290 px` breakpoint covering the `240 px` minimum window width, `MENU_W_HDR = 78.0`, 150 ms hover-bar grace coordination, `Esc`/backdrop dismissal, and top-menu layering above update/What's New banners, OSD/toasts, and the slideshow badge.

## [0.4.0] - 2026-12-28

Minor feature release: daily file operations, clipboard image copy/paste with alpha preservation, visible-viewport save, the F2 rename modal, a configurable external editor, the complete slideshow panel with transitions, the `--slideshow` CLI and the classic Windows context-menu slideshow increment. Release-prep status: prepared on `feat/v0.4.0` (2026-12-28); not yet merged to `main`, pushed, tagged or published. Zero third-party dependency changes (`Cargo.lock` only updates the six workspace crate versions).

### Added

- **Daily file operations & upgraded context menu (`BL-030`)**: T-1 (`d387abe`) adds the rv-core contracts (slideshow repeat/shuffle/transition with a deterministic SplitMix64 shuffle deck, memory-image open, rename filename validation, external-editor config and persistence); T-2 (`18db195`) adds rv-image PNG/JPEG/BMP/WebP/TIFF encoding with atomic writes plus Windows/Linux clipboard, rename (no-overwrite) and external-editor host services; T-3 (`0e97bdd`) ships the UI: a 7-icon context-menu quick bar (Image, Copy, Save, Rename, External editor, Reveal, Close), Copy image (`Ctrl+C`), Save visible image… (`Ctrl+Alt+S`), Paste from clipboard (`Ctrl+V`) and Rename… (`F2`) rows, `Ctrl+Shift+C` copy path, `Ctrl+E` external editor, live-validated F2 rename modal with paired-file safety, Settings → General external-editor configuration and localized strings; in-memory clipboard images disable disk-only actions.
- **Clipboard image copy/paste with alpha**: `Ctrl+C` writes both `PNG` and `CF_DIB` clipboard formats; Windows copies with transparency keep straight alpha (source-exact in the 400×300 alpha fixture, 0/120,000 differing pixels) via the alpha CPU path, `Ctrl+Shift+C` copies the current path, `Ctrl+V` opens clipboard images as in-memory images (localized `Clipboard image` / `剪贴板图像` title, no path) or pasted single/multiple file paths, and empty/plain-text/corrupt clipboard content yields structured localized feedback.
- **Save visible image (`Ctrl+Alt+S`)**: captures the current visible viewport (single/dual-page layout, zoom/pan, filters, color adjustments, HDR tone mapping and background; no menus/OSD/badges) and writes PNG, JPEG, BMP, WebP or TIFF atomically via a same-directory temp file; the default name is `{stem}-visible.png` and in-memory images use their display label.
- **Complete slideshow panel & transitions (`BL-030`)**: T-4 (`8b7adbe`) adds 1–9 s interval buttons, Stop, Repeat, Shuffle and Transition (None / Fade / Slide / Flip) persisted through rv-core commands, a richer top-right badge, and 260 ms ease-in-out Fade/Slide/Flip transitions with a cancellation-safe two-layer controller that releases replaced images exactly once (`window.drop_image`); `Ctrl+1..9` start at that interval and `Ctrl+0` stops without auto-fullscreen or hiding chrome.
- **`--slideshow` CLI & classic context-menu increment (`BL-036` Stage 1)**: T-5 (`10208ae`) adds `--slideshow` (persisted interval) and `--slideshow=<N>` (1–9 s, invalid values keep exit code 2) with images/folders as targets; the Windows installer adds localized `Start slideshow in RookieView` / `用 RookieView 幻灯片播放` entries with `--slideshow "%1"` for all 47 `SystemFileAssociations` aliases and `Directory`, removed on uninstall; the app and portable builds still never write the registry.

### Changed

- **Version metadata**: workspace `Cargo.toml`, Windows installer `AppVersion`, embedded What's New notes (`release-notes/v0.4.0.json`) and the release-manifest consistency check bumped from `0.3.2` to `0.4.0`; `Cargo.lock` only updates the version fields of the six workspace crates (`rv-app`, `rv-codec-host`, `rv-core`, `rv-image`, `rv-render`, `rv-ui`) with zero third-party dependency changes.
- **Windows clipboard feature flags**: the existing `windows-sys` dependency enables `Win32_System_DataExchange` and `Win32_System_Memory` for clipboard formats; no third-party crate was added, removed or upgraded.

### Fixed

- **Alpha-preserving clipboard copy (pre-release CUA D-01, fixed in `02d3f5f`)**: `Ctrl+C` on transparent/semi-transparent images previously passed through an opaque black-composited capture. Images with transparency now bypass the GPU composite pass and use the straight-alpha CPU capture path, preserving alpha 0/140/255 exactly; opaque images keep the GPU fast path.
- **Slideshow badge / OSD overlap (pre-release CUA D-02, fixed in `02d3f5f`)**: the persistent slideshow badge is hidden while a top-bar panel is open and transient OSD hints are offset below the badge (13 px gap in English and Simplified Chinese), so the panel title and controls remain unobstructed.
- **In-memory clipboard image title (pre-release CUA O-2, fixed in `02d3f5f`)**: the window title and custom title bar now show the localized `Clipboard image` / `剪贴板图像` label instead of only the application name.
- **Linux-only workspace clippy gate (fixed in `553e61d`)**: the Windows-only `rgba_sample` helper in `crates/rv-app/tests/platform_shell_ops.rs` is now `#[cfg(target_os = "windows")]`, so `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` passes on Linux (verified on WSL2 `ubuntu_dev`).

### Known limitations (tracked in `docs/project/backlog.md`)

- Pre-release verification boundaries: real host HKCU install/uninstall and the installer/registry harness were not executed (deferred to protect the existing host installation); WSL2 WSLg blocked the portal-based Save dialog, pointer/menu injection and the `wl-copy` GUI path, while K1, K2, K3 core startup/log redaction and the X11 clipboard core path passed; X11 occasional off-screen placement is tracked as `BL-081`.
- Post-v0.4.0 hardening items: `BL-078` (capture on the UI thread and 50MP transient memory peak), `BL-079` (case-only rename staging-name hardening and reserved-name edge cases), `BL-080` (narrow-window top/bottom bar responsive clipping and overflow menu). `BL-036` remains Open for the `v0.9.0` Stage 2 COM shell extension.

## [0.3.2] - 2026-12-27

Maintenance patch: fixes OSD auto-dismiss timer coordination on delete and companion-skip paths (`BL-075`), multi-window CLI `--profile` override inheritance with per-field monotonic revisions (`BL-076`), and What's New dialog viewport scrolling at high DPI (`BL-077`); includes the Option A version-governance and documentation sync. Zero third-party dependency changes (`Cargo.lock` only updates the six workspace crate versions).

### Changed

- **Version metadata**: workspace `Cargo.toml` version, Windows installer `AppVersion`, embedded What's New notes (`release-notes/v0.3.2.json`) and release-manifest consistency checks bumped from `0.3.1` to `0.3.2`; `Cargo.lock` only updates the version fields of the six workspace crates (`rv-app`, `rv-codec-host`, `rv-core`, `rv-image`, `rv-render`, `rv-ui`) with zero third-party dependency changes.
- **Option A version governance and documentation sync**: added the 2026-12-27 [ADR-0001 revision](./docs/project/decisions/0001-version-numbering.md) (strict SemVer from `v0.4.0`: no new features pre-scheduled into PATCH releases; large features take independent MINOR milestones; PATCH is reserved for defect/security/performance maintenance) and the ADR-0012 append-only schedule note; rewrote [roadmap.md](./docs/project/roadmap.md) for the full Plan A schedule (`v0.3.2` maintenance → `v0.4.0`–`v0.10.0` independent MINORs → `v1.0.0` GA, including the RAR license/isolation discussion after `v0.3.2`, the On-Demand/Post-1.0 pool and Linux Experimental status); remapped all 23 Backlog Open target versions and moved `BL-075`/`BL-076`/`BL-077` to Closed; backfilled the complete `[0.3.1]` entry and corrected the `[0.3.0]` HDR timing summary; synchronized the bilingual READMEs, `AGENTS.md`, project-planning pointers, `architecture.md` / `ui-spec.md` and the [v0.3.2 acceptance record](./docs/project/acceptance-v0.3.2.md) skeleton.

### Fixed

- **BL-075 OSD auto-dismiss timer coordination (`rv-ui`)**: the delete paths bypassed the shared auto-dismiss refresh. `DeleteFollowUp.refresh_osd` now records whether stopping an active slideshow dispatched `SlideshowStop` and wrote a fresh `SlideshowStopped` hint; `present_delete_dialog` and `prepare_for_delete` carry that flag through `execute_delete`, and `finish_delete_follow_up` calls `refresh_osd_dismiss(cx)` before post-delete navigation so the generation-guarded deadline is re-armed. The two direct `clear_osd_hint()` paths after skipped copy/move companions in `shell_file_ops.rs` now call `sync_osd_dismiss(cx)` to cancel the stale timer and invalidate its generation. Covered by `shell_delete.rs` unit tests and `crates/rv-ui/tests/v032_fix_contracts.rs` (`bl075_delete_slideshow_stop_refreshes_the_shared_osd_deadline`, `bl075_companion_skip_hint_clears_cancel_the_old_osd_timer`).
- **BL-076 multi-window CLI `--profile` inheritance (`rv-core`, `rv-app`)**: explicit Settings choices for `input_profile`, `esc_action` and `nav_boundary` were re-masked when New Window rebuilt a session from the old runtime config. `rv-core` adds the process-wide `SharedCliOverrides` tracker (baseline, remaining masks and latest effective profile values) with per-field monotonic explicit-choice revisions: `CliConfigOverrides::clear_*` allocates a revision when a Settings choice is dispatched, `resolve_persisted_profile_values` publishes into shared `latest` only while that revision is newer than the field's last published revision (exactly once, never on later unrelated saves), and every later save only reads shared `latest`; `ViewerSession::with_shared_cli_profile_overrides` attaches a window to the tracker. `rv-app` adds `SharedWindowConfig` (`persistence/window_config.rs`) to share the latest effective configuration and persisted releases across windows and fallback sessions. Later windows inherit explicit choices and remaining masks; explicit values equal to the CLI override or baseline stay released; an older window's later save of unrelated settings (theme or update-check metadata) cannot revert a newer explicit choice, and the `live_config` mirror read by exit auto-apply keeps the newer profile value and `update_mode`; unedited fields still show temporary CLI values and restore the on-disk baseline when other settings are saved (preserving BL-066 isolation). Covered by `crates/rv-core/tests/v032_bl076_shared_cli_overrides.rs` (4 integration tests, including the three-field `older_window_republish_never_reverts_newer_explicit_choice_in_any_profile_field`), `crates/rv-app/tests/v032_bl076_multi_window_cli_profile.rs` (5 integration tests, including the three-field disk/shared-snapshot/live-mirror regression `older_window_republish_keeps_newer_explicit_choice_for_every_profile_field`), and unit tests in `cli_overrides.rs` and `main.rs`.
- **BL-077 What's New viewport scrolling (`rv-ui`)**: at 150% DPI or short windows the modal overflowed and clipped its header/footer buttons. `dialogs/update.rs` adds `whats_new_modal_metrics(view_w, view_h)` with `WHATS_NEW_VIEWPORT_MARGIN` (24 px), `WHATS_NEW_CHROME_RESERVED` (168 px) and `WHATS_NEW_BODY_MAX_HEIGHT` (420 px): the card is capped to the viewport height with `overflow_hidden()`, the subtitle and footer are kept non-shrinking with `flex_shrink_0()`, the title bar and footer remain outside the scrolling notes region, and only the `rv-whats-new-notes` body gets a bounded `max_h` with `overflow_y_scroll()`. `dialogs/mod.rs` forwards `view_h` from the modal dispatcher. Covered by `crates/rv-ui/tests/v032_fix_contracts.rs` (`bl077_whats_new_metrics_keep_the_card_and_notes_body_inside_the_viewport` across eight viewport sizes, and `bl077_whats_new_scrolls_only_the_notes_region_between_pinned_chrome`).

## [0.3.1] - 2026-12-26

Maintenance patch: fixes for lazy-dialog re-entrancy crashes, transient on-screen hints never dismissing, CLI `--profile` overrides leaking into persisted config, and stale Linux uninstall cache entries; restores real Linux desktop windows with Wayland/X11 backends and aligns the XDG cache contract. Published as annotated tag `v0.3.1` @ `ca94ec3` on 2026-12-26.

### Added

- **Linux Wayland & X11 window backends (`BL-071`)**: `crates/rv-app/Cargo.toml` enables the `gpui_platform` features `wayland` and `x11` under `cfg(target_os = "linux")` (version still pinned to `=0.3.0`), restoring real desktop windows instead of headless startup. `Cargo.lock` adds only 57 Linux transitive crates (0 removed, 0 existing crate version bumps, no new `tokio`); CI/Release Linux apt dependencies now include `libxkbcommon-x11-dev` and `libxcb-xkb-dev`; `docs/project/engineering-playbook.md` §1.2 was updated accordingly. Verified in WSL2 (`ubuntu_dev`): default Wayland creates an `xdg_toplevel` with `wl_buffer` commits, while the forced X11 fallback opens a normal window and exits cleanly on `Esc`.

### Changed

- Workspace and Windows installer versions bumped from `0.3.0` to `0.3.1`; embedded bilingual What's New notes switched to `release-notes/v0.3.1.json`, and release script/test expectations updated.
- **XDG cache contract clarified (`BL-072`)**: decoding, thumbnail and GPU tile caches remain memory-only, and `AppPaths.cache_dir` is reserved for future disk caching and is not created at runtime. `ADR-0006` §5, the installation guide (§2/§3/§5.3) and `verification-policy.md` K2 now document the same semantics; under `$XDG_CACHE_HOME` only GPU driver caches (such as Mesa shader caches) may appear.
- **Third-party licenses refreshed**: `THIRD_PARTY_LICENSES.txt` (559 crates, 311 unique license texts) and `THIRD_PARTY_NOTICES.md` were updated for the Linux Wayland/X11 dependency additions (57 newly resolved crates, 0 removed, 0 existing version changes, no new `tokio`).
- **Perf gate comment aligned (`BL-069`)**: `v030_perf_gate.rs` now says up to four 20-sample rounds, matching `TimingGate::rounds() == 4`; the strict quiet-GPU timing gate remains opt-in (`#[ignore]`) and tracked in the backlog.
- **Release verification**: Windows Tier 0 `local-check.ps1` exit 0 (76 `test result:` blocks / 0 failed) and `cargo deny --locked check` all ok; Windows Tier 1 CUA 3 PASS / 0 FAIL (`CUA-VER-01`, `CUA-BL070-01`, `CUA-BL073-01`) plus portable `BL-066` anti-leak check PASS; WSL2 re-verification of the final `0.3.1` tree PASS (`cargo tree` includes `wayland`+`x11`, `cargo check --workspace --all-targets --locked`, `rv-app` 161/161 tests, release build and `--version` = `RookieView 0.3.1`), with K2/K3 Wayland/X11 window and XDG uninstall checks on the same fix tree; independent R1 review PASS with 0 P0/P1 blockers; CI run [`51964313058`](https://github.com/CodingRookie98/RookieView/actions/runs/51964313058) and Release run [`51966042225`](https://github.com/CodingRookie98/RookieView/actions/runs/51966042225) all green.

### Fixed

- **BL-070 lazy-dialog re-entrancy crash (`rv-ui`)**: closing the File Navigator, confirming a navigation jump from it, or opening a modal while it was still updating could panic the main thread. All four lazy dialogs (FileNavigator / Settings / MetaInfo / Update) now forward non-local actions asynchronously through `forward_action_to_parent` + `window.defer`; `CloseModal` / `ConfirmFileNavJump` / `OpenModal` share a single `sync_modal_views` teardown that releases the File Navigator entity and thumbnail caches safely. Covered by headless regression tests and Windows Tier 1 CUA (close `×`, Cancel, and Open-jump paths all completed without a crash).
- **BL-073 transient OSD hints never dismissing (`rv-ui`)**: added a generation-guarded 2200 ms auto-dismiss timer covering ICC mode, Fix zoom level, reading mode, slideshow and photo-folder hints. Repeated triggers refresh the timer, cleared hints cancel it, and stale deadlines cannot dismiss newer hints. Verified in Windows Tier 1 CUA: `Ctrl+Shift+I` and `Ctrl+K` OSDs disappeared after 3.5 s while the `Fix zoom level` state and its indicator dot remained active.
- **BL-066 CLI `--profile` overrides leaking into `config.json` (`rv-core`, `rv-app`, `rv-ui`)**: added `CliConfigOverrides` and `ViewerSession::{config_for_persistence, with_cli_profile_overrides, set_cli_profile_overrides, clear_cli_profile_overrides, has_cli_profile_overrides}`. Persisting unedited `input_profile` / `esc_action` / `nav_boundary` restores the on-disk baseline while live sessions keep the CLI-effective values; explicit Settings changes clear only their own mask and persist even when the chosen value matches the CLI override. Update-check metadata, What's New dismissal / `last_seen_version` and other saves no longer leak temporary `--profile=classic|default` overrides; verified by unit/integration tests and a portable Windows real-machine anti-pollution check.
- **BL-074 stale empty `mimeinfo.cache` after Linux uninstall (`installer/linux/install-user.sh`)**: when no other `.desktop` entry remains in the `applications` directory, `--uninstall` removes the stale `mimeinfo.cache` (if present) and safely `rmdir`s the empty applications directory instead of regenerating an empty `[MIME Cache]` stub. Directories shared with other applications still refresh the desktop database, and `--dry-run` previews the same actions; verified in WSL2 K2.

### Known limitations (tracked in `docs/project/backlog.md`)

- Native HDR10/PQ display output and the `HDR Settings` panel (`BL-028` ③) are not part of this maintenance patch. Under the 2026-12-27 Option A replan ([ADR-0001 revision](./docs/project/decisions/0001-version-numbering.md)) they were scheduled for `v0.5.0`; `v0.3.1` shipped as a defect-fix release only.
- Low-priority follow-ups found during review/CUA were registered as `BL-075` (OSD auto-dismiss timer bypassed by direct hint writes/clears), `BL-076` (New Window re-applying cleared CLI `--profile` masks) and `BL-077` (What's New modal overflow without body scrolling); they are scheduled for the `v0.3.2` maintenance patch (not yet released).

## [0.3.0] - 2026-12-26

Minor feature release (Option A): linear RGBA16F color pipeline with moxcms 0.8.2 ICC/cICP and SDR tone mapping, new Image/Zoom panels and color shortcuts, MetaInfo color fields, architecture/UI lifecycle convergence, and the BL-065 truncated JPEG guard. Zero new third-party crates (`moxcms 0.8.2` and `zune-jpeg 0.5.17` were already locked and are now explicit workspace dependencies; `deny.toml` unchanged). Native HDR10 display output and the HDR Settings panel were not included in this release; under the 2026-12-27 Option A replan ([ADR-0001 revision](./docs/project/decisions/0001-version-numbering.md)), they were rescheduled to `v0.5.0` (`v0.3.1` shipped as a defect-fix maintenance release).

### Added

- **Linear RGBA16F color pipeline (`rv-core`, `rv-image`, `rv-render`)**: `DecodedImage` now owns a single `PixelBuffer::{Rgba8, Rgba16F}` with `ColorInfo` (primaries, transfer function, HDR metadata, embedded ICC). HDR/EXR, 10-bit HDR AVIF, high-bit-depth/float JPEG XL and cICP HDR PNG decode to linear RGBA16F (8 B/px exact cache/limit accounting); the WGSL pipeline supports Bicubic/Lanczos3 without highlight clipping, Soften/Soften+Sharpen filters, Invert, Normal/Grayscale/Sepia, linear brightness/contrast/saturation/gamma, Exposure EV, exact sRGB EOTF/OETF and BT.2408/Reinhard/Clip HDR-to-SDR tone mapping with an identity SDR fast path. ICC and cICP/cLLI/mDCV metadata is extracted from PNG, JPEG, WebP, TIFF, GIF, JPEG XL and AVIF.
- **ICC color management (`rv-image`, `rv-app`)**: Off/sRGB/Monitor transforms via moxcms 0.8.2 with a 4 MiB ICC cap, panic-isolated profile parsing and fail-closed sRGB fallback for missing, oversized or corrupt profiles. Windows discovers the active monitor ICC profile through `GetICMProfileW` (existing `windows-sys` GDI/ColorSystem features; zero new crates) and caches it with path-redacted diagnostics; non-Windows degrades safely to sRGB. The app's `WgpuSurfaceProvider` uploads RGBA16F tiles directly without 8-bit downsampling and forwards filter/color/tone-map effects; `PrefetchPool` and `LazyAppThumbnailPool` preserve RGBA16F and apply Monitor ICC to thumbnails.
- **BL-028 Image & Zoom panels, shortcuts and MetaInfo color fields (`rv-ui`, `rv-core`)**: Image panel adds persisted Filter (None/Soften/Soften+Sharpen), session-only Color Effects & Adjustments (Invert, Normal/Grayscale/Sepia, Brightness/Contrast/Saturation/Gamma ± step controls with clickable progress tracks, Reset Adjustments and a top-bar non-default indicator dot), persisted ICC Mode (Off/sRGB/Monitor with localized safe-fallback note), HDR→SDR Tone Map (BT.2408/Reinhard/Clip) and Exposure EV; the Zoom panel adds −1%/+1% fine steps, 25/50/100/150/200/400% presets, quick Fit/FitWidth/FitHeight and Fix zoom level (`Ctrl+K`)/Fix scroll position toggles. `Ctrl+Shift+I` cycles ICC mode and `Ctrl+K` toggles Fix zoom level, each with a localized OSD. MetaInfo reports actual decoded pixel format (RGBA8 / RGBA16F Linear), color-space/ICC summary, active ICC mode and MaxCLL/MaxFALL when present, including clipboard copy. All new panel/OSD/dialog strings ship in `en` and `zh-CN` Fluent (71 entries per locale).
- **Architecture and UI lifecycle convergence (BL-061 Wave C, BL-062, R4)**: `ViewSnapshot` converged into a compact grouped projection; `navigation.rs` split into natural-sort/spread modules; File Navigator uses `gpui::uniform_list` virtual scrolling; FileNavigator/Settings/MetaInfo/Update modals are lazily created child entities that release caches on close and repaint locally; shell modules split under the 700-line budget (`shell.rs`, `shell_actions.rs`, `shell_effects.rs`, `chrome/menubar.rs` all ≤700 lines).
- **Headless regression coverage**: offscreen GPU linear-pipeline tests, ICC/cICP parsing and fuzz seeds, v0.2.3 config compatibility/unknown-key preservation, diagnostics redaction, bilingual i18n AST gate, and new Image/Zoom/shortcut/MetaInfo headless UI suites.

### Changed

- Workspace and Windows installer versions bumped from `0.2.3` to `0.3.0`; embedded bilingual What's New notes switched to `release-notes/v0.3.0.json`; refreshed READMEs, changelog and third-party notices.
- `AppConfig` adds `image_filter`, `color_management_mode` and `tone_map_operator` with backward-compatible defaults (None/sRGB/Bt2408); legacy v0.2.3 config files load losslessly and unknown JSON keys are preserved. Session-only `ImageAdjustments` and zoom/scroll locks are never persisted to `config.json`.
- Diagnostics `summary.txt` and `config-sanitized.json` report active color mode, image filter, tone-map operator and monitor ICC availability with redacted profile paths.

### Fixed

- **BL-065 truncated JPEG guard (`rv-image`)**: added an EOI fast path and strict iMCU-row validation around zune-jpeg. Complete frames missing EOI and partially truncated frames with at least one complete iMCU row still decode (with a warning for truncated rows), while zero complete rows or malformed truncated streams return structured `Decode`/`DecodeCorrupt` errors instead of a corrupted or mis-rendered image.
- Missing, oversized or malformed ICC profiles degrade safely to sRGB and never leak raw filesystem paths into logs or diagnostics.
- ±1% fine zoom steps clamp to the shared 5%–12000% range; page-change zoom/scroll locks preserve previous zoom/offset while clamping pan to the new image bounds.

## [0.2.3] - 2026-12-25

Minor feature release: bundled replaceable `LibRaw 0.22.3` (`LGPL-2.1-only`) out-of-process RAW decoding, daily + 5 MiB log rotation, one-click sanitized diagnostics export, structured bilingual error localization, and delete-flow test/classification hardening. Zero new or upgraded third-party Rust crates (`deny.toml` unchanged).

### Added

- **Out-of-process camera RAW decoding (`BL-047`, `BL-035`)**: added isolated workspace crate `crates/rv-codec-host` (`rv-codec-host.exe` / `rv-codec-host`) with OS sandbox boundaries (Windows Job Object `KILL_ON_JOB_CLOSE` + `768 MiB` memory limit + `CREATE_NO_WINDOW`; Linux `RLIMIT_AS = 768 MiB` + `RLIMIT_CORE = 0`), bounded binary IPC (`RVCH`/`RVCR`), and hardened runtime dynamic loading of bundled replaceable `LibRaw 0.22.3` (`raw_r.dll` / `libraw_r.so`, elected `LGPL-2.1-only`, zero extra third-party DLL dependencies). Lazy-started only for `FormatKind::Raw` (19 extensions: `.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.arw`, `.srf`, `.sr2`, `.orf`, `.rw2`, `.raf`, `.pef`, `.srw`, `.3fr`, `.erf`, `.kdc`, `.dcr`, `.mrw`, `.x3f`; 128 MiB file cap, embedded-thumbnail fast path, 15s full / 5s thumb / 2s probe timeouts). Windows installer registers `RookieView.Image.raw` and all 19 RAW extensions for `Open with` and the classic `RookieView >` context menu (now 20 ProgIDs, 47 extensions; `.heic`/`.heif`/`.psb`/`.clip` remain unregistered).
- **`RAW+JPEG` RAW-first preference (`BL-047`)**: added `GroupingPreference::RawFirst` (`JPEG First` / `RAW First`) under **Settings → View & Input**, synchronized with `PairedIndex` navigator collapsing/badges and grouped delete confirmation dialogs.
- **Sanitized diagnostics `.zip` export (`BL-006`)**: added one-click **Export Diagnostics Bundle** under **Settings → Diagnostics**, asynchronously packaging `summary.txt`, `config-sanitized.json` (with `photo_folders` paths omitted), and up to 14 recent `rookieview*.log` + 10 `crash-*.log` files into `<logs_dir>/rookieview-diagnostics-YYYYMMDD-HHMMSS.zip` locally with zero network upload.
- **RAW/IPC safety regression tests & fuzz target (`BL-009`)**: added malformed RAW fixtures, process-isolation crash/timeout/oversize tests, and `fuzz_codec_host_protocol` target.

### Changed

- **Daily + size dual-dimension log rotation (`BL-063`, `ADR-0006` / `ADR-0011`)**: upgraded `rookieview.log` rotation from `5 MiB × 5` to `Criterion::AgeOrSize(Age::Day, 5 MiB)` with `Cleanup::KeepLogFiles(14)`.
- **Structured bilingual error localization (`BL-013`)**: added `ImageErrorKind` in `rv-core` and mapped all image/I/O/HEIF/RAW errors in `rv-ui` to `en` and `zh-CN` Fluent `.ftl` entries, removing English technical details from the Chinese UI.
- **Portable `v0.2.2 → v0.2.3` one-time manual update note (`ADR-0011`)**: `PORTABLE_UPDATE_WHITELIST` now includes `rv-codec-host.exe` and `raw_r.dll`. Because `v0.2.2` portable updaters use the older 8-file whitelist, `v0.2.2` portable copies require a one-time manual update from the Releases page; Windows installer upgrades and `v0.2.3 → v0.2.4+` portable upgrades support seamless in-app updates.
- Workspace and Windows installer versions bumped to `0.2.3`; `THIRD_PARTY_NOTICES.md`, `THIRD_PARTY_LICENSES.txt`, `native/THIRD_PARTY_NATIVE.json`, and GitHub Release workflows updated to bundle `LibRaw-0.22.3.tar.gz` corresponding source alongside release binaries.

### Fixed

- **Delete-flow & Linux trash refinements (`BL-043`)**: distinguished Linux `trash::Error` unsupported-trash (`TrashUnsupported`) from general I/O errors, and added headless regression tests verifying active slideshows stop immediately when deleting an image.
- **RAW fault containment (`BL-047`, `BL-009`)**: child-process crashes, timeouts, missing library, and oversized IPC responses in `rv-codec-host` converge cleanly to structured `ImageError` without crashing the main viewer.

## [0.2.2] - 2026-12-24

Maintenance patch: UI resource-lifecycle fixes and deep-module architecture refactor. Pure Rust, no new or upgraded third-party dependencies, no bundled native libraries.

### Added

- **Shared widgets and split Settings dialog (`BL-061`, `R3`)**: extracted `rv-ui/src/widgets/` button/checkbox/modal-frame/section primitives used across chrome and dialogs; split the 939-line Settings dialog into five section modules under `dialogs/settings/` (each <250 lines).
- **Resource-lifecycle regression coverage (`BL-061`, `U1`/`U2`/`U5`/`R5`)**: new lifecycle/seam tests cover RenderImage cache reuse and `drop_image` recycling, polling shutdown, pool trim/clear, zero-copy thumbnails, offscreen target release/rebuild, English fallback deduplication, and the store DTO split.

### Changed

- **Deep seams (`R1`/`R2`)**: `ShellConfig` reduced from 30 fields to 12 across `MediaPipelinePorts`, `HostPlatform`, and `UpdateService`; `ViewerShell` groups into `RenderCoordinator`, `MediaJobTracker`, `UpdateCoordinator`, and `PointerInteraction`; `rv-app::platform::shell_ops` owns OS launchers and file operations; copy/move/sibling-folder discovery run off the UI thread; `rv-ui` drops `serde`/`serde_json` and enables `#![forbid(unsafe_code)]`.
- **Resource reclamation (`U5`/`R5`)**: thumbnail pool trims to 8 MiB after 30 seconds of File Navigator inactivity, prefetch pool clears on directory change/empty state with an epoch guard, offscreen GPU target and staging buffer are released on empty/error screens, `ThumbnailImage::rgba8` is `Arc<[u8]>`, `Translator` avoids parsing two English bundles, and `persistence/store.rs` splits out `dto.rs`.
- Workspace version and Windows installer version bumped to `0.2.2`; refreshed embedded bilingual release notes (`release-notes/v0.2.2.json`), README badges/roadmap, and docs. The optional LibRaw plugin remains deferred to `v0.2.3`.
- Added six GPUI 0.3.0 resource-lifecycle rules to `docs/project/engineering-playbook.md`.

### Fixed

- **Filmstrip thumbnail churn (`U1`)**: reuse cached RenderImage handles per path/frame pointer and call `window.drop_image` on eviction, FileNavigator close/switch, and hot replacement; stop the 120 ms poll when every requested path is Ready/Failed and restart only from a fresh strip refresh.
- **New Window after refactor (R1-01)**: keep the shared `AppRuntime` anchored for GPUI's full message loop so host `Weak<AppRuntime>` upgrade still spawns windows.
- **Stale async file-operation completion (R1-02)**: completion callbacks now reject results after same-directory navigation as well as directory switches (generation + origin dir/path guard).

### Known limitations (tracked in `docs/project/backlog.md`)

- `rv-ui/src/shell.rs`, `shell_actions.rs` and `shell_effects.rs` remain above the 750-line guideline (`BL-062`); deferred split.
- `U3` (`uniform_list`), `U4` (lazy modal entities), and `R4` (`ViewSnapshot`/navigation cleanup) remain scheduled for `v0.3.0` Wave 0 (`BL-061` residual).
- Optional LibRaw RAW plugin and `rv-codec-host` remain deferred to `v0.2.3` (`BL-047`).

## [0.2.1] - 2026-12-22

Maintenance patch: hardening across thumbnail failure states, decode limits, metadata probes, paired-file indexing, UI details, theme contracts, and debug-only update test injection, plus split oversized files. No new or upgraded third-party dependencies.

### Added

- **Bounded thumbnail failure states (`BL-057`, `BL-050`)**: `ThumbnailPool` now returns `Pending` / `Ready` / `Failed` outcomes with a 1024-entry failure cache, a 16 MP / 32 MiB / 256 MiB thumbnail decode budget, a process-wide AVIF decode gate, and lock-free file-stamp checks; the filmstrip renders failed paths as `Unavailable` instead of blank decoding tiles and recovers when a broken file is replaced.
- **Decoder hardening and regression coverage (`BL-055`, `BL-056`)**: AVIF validates strict size-delimited OBU framing with bit-depth/chroma/alpha-aware native memory estimates and added malformed-OBU plus transparent-alpha regression coverage; JPEG XL validates frame/crop dimensions with an allocation-tracker precheck from byte zero and applies conservative working-set limits plus decoded output-buffer headroom to all encodings including Modular/lossless (VarDCT 32 B/px, Modular 24 B/px, 32 B/px fallback).
- **Async paired-file index and lifecycle wiring (`BL-051`)**: `PairedIndex` stores language-independent groups plus a sorted directory-set key, refreshes asynchronously with generation guards, reuses cached results across sorting and language switches, and provides a synchronous single-directory fallback before grouped delete confirmation; companion copy/move notices are localized in English and Simplified Chinese.
- **Metadata and sniffing hardening (`BL-052`)**: PCX weak magic is checked after stronger sniffers/TGA footer, format sniffing uses an 8192-byte prefix with panic containment, EXIF scanning is capped at 16 MiB in metadata and date-taken paths, and SVG header probing uses a bounded lightweight root-dimension scanner.
- **UI, theme, and updater testability (`BL-053`, `v0.2.0 §8`, `BL-019`, `BL-059`, `BL-058`/`BL-005`)**: canonical `FormatKind::display_name()` values (JPEG, PNG, JPEG 2000, JPEG XL, OpenEXR, etc.), bounded Meta Information modal sizing, UTC-formatted EXIF error timestamps, OSD/toast inset and narrow-window placement, theme contract/source color guards, debug-only `test-update-override` feature with compile-time and release byte-scan gates, and `RV_TIMING` startup phase marks in smoke diagnostics.

### Changed

- Workspace version and Windows installer version bumped to `0.2.1`; refreshed embedded bilingual release notes, changelog, and README version badges. Optional native LibRaw RAW plugin work is scheduled for `v0.2.2`.
- Split oversized test suites and `wgpu_pass` helpers (`persistence_and_updater`, `reading_modes`, `wgpu_engine`) with no public API or behavior change; kept the existing `new_formats.rs` file untouched.
- Rewrote `fuzz/corpus/decode_bytes` seeds with exact selector prefixes matching `DECLARED_FORMATS`.

### Fixed

- Fixed thumbnail failures remaining blank instead of showing an unavailable placeholder; fixed duplicate copy success toasts and missing companion-preservation notices on Copy/Move; fixed deletion confirmation fallback when the paired index is not ready.
- Fixed Meta Information modal overflow on 240x180 windows, debug-format names leaking into UI metadata, EXIF error-state timestamps using `unix:` instead of UTC text, and OSD/toast overlap with open top panels.
- Fixed two `rav1d 1.1.0` AVIF decoder defects via a documented vendored patch (no dependency version change): backported the upstream `frame_hdr` error-path guard so malformed AVIF returns a normal decode error instead of aborting across the C ABI, and stopped `dav1d_picture_unref`/failed `dav1d_get_picture` from leaking an empty `itut_t35` Arc per call.


## [0.2.0] - 2026-12-21

Minor feature release: nine additional built-in pure-Rust image decoders, the read-only Meta Information dialog, a bounded thumbnail filmstrip inside the file navigator, optional same-name paired-file grouping, a Windows WIC HEIF/HEVC runtime probe, and incremental shell associations for the newly supported formats.

### Added

- **Nine built-in pure-Rust decoders (`rv-image`)**: Radiance HDR (`.hdr`), OpenEXR (`.exr`, non-deep RGB), DDS (`.dds`, BC1/BC3/BC5 subset), JPEG XL (`.jxl`, `jxl-oxide` without `lcms2`), PSD (`.psd`, flattened 8-bit RGB/RGBA without `.psb`, 16-bit, or ZIP compression), SVG (`.svg`, `resvg` with external resources disabled), JPEG 2000 (`.jp2`/`.j2k`/`.j2c`), PCX (`.pcx`, 8-bit), and AVIF (`.avif`/`.avifs`, `avif-decode 3.0.0` with bundled `rav1d` asm). Every codec goes through magic-byte validation, pre-decode resource limits (AVIF currently accepts a single reduced still-picture sequence header; JXL is conservatively capped at roughly 19 MP for the 512 MiB working budget), and `catch_unwind` containment.
- **Complete read-only Meta Information dialog (`rv-ui`)**: opened from the third EXIF overlay button (`i`) or the context menu entry; groups File, Image, Capture / EXIF, and Copyright & Notes fields (including camera/lens, exposure program, metering, flash, white balance, bit depth, pixel format, color space, orientation, GPS when present), with **Copy All** to the clipboard.
- **Navigator thumbnail filmstrip (`rv-ui` + `rv-image` + `rv-app`)**: the `Enter` file navigator renders a bounded strip of thumbnails above the list/grid, backed by an isolated `ThumbnailPool` with a 64 MiB LRU cache budget and 160x120 fitted thumbnails. Clicking a tile synchronizes the list selection; cached frames invalidate on hot file replacement via the reused `FileStamp` stamp semantics.
- **Optional same-name paired-file grouping (`rv-core` + `rv-ui`)**: `group_paired_files` (default `false`, backward-compatible config migration) pairs same-directory files by lowercase stem for RAW+JPG and PSD+CLIP. The navigator and EXIF overlay show lightweight group badges, companion `.clip` files are explicitly marked as not previewable, and delete confirmation lists every affected file in the group while only the primary displayed image is deleted; RAW and `.clip` companions are preserved.
- **Windows WIC HEIF/HEVC runtime probe (`rv-app`)**: reports whether the Microsoft HEIF Decoder extension is installed and returns a readable hint; no HEVC decoder is bundled and HEIC/HEIF pixels are not decoded in-process in `v0.2.0`.
- **Incremental Windows shell integration (`installer/windows/rookieview.iss`)**: registers `Open with` candidates, Default Apps capabilities, and the classic `RookieView >` cascading context menu for the nine newly built-in formats (12 new extensions). With the existing 10 formats the installer now covers 19 ProgIDs and 28 extension aliases; `.psb`, RAW, `.clip`, and HEIC/HEIF are not registered, existing default apps are never changed, uninstall removes all keys, and portable builds never write the registry.

### Changed

- Workspace version and Windows installer version bumped to `0.2.0`; refreshed the embedded bilingual release notes (`release-notes/v0.2.0.json`) and this changelog.
- Locked the new pure-Rust decoder dependencies under permissive or MPL-2.0 file-level weak-copyleft licenses (`jxl-oxide`, `psd`, `resvg`, `hayro-jpeg2000`, `pcx`, `avif-decode`, and direct `avif-parse`), refreshed `THIRD_PARTY_NOTICES.md` and `THIRD_PARTY_LICENSES.txt`, and kept zero `tokio`, zero `lcms2`, and zero bundled native DLLs or HEVC decoders.
- README and documentation screenshots refreshed for `v0.2.0` (dark theme hero, dual-page light mode, Simplified Chinese file navigator with filmstrip, Meta Information dialog, and Settings → View & Input with the paired-file grouping option).

### Fixed

- R2 hardening: AVIF rejects non-reduced, duplicate, and non-size-delimited sequence headers before decoding; JXL applies conservative pre-decode working-set limits to all encodings (including Modular/lossless) so oversized inputs fail as `TooLarge` instead of `Decode(OutOfMemory)`; PSD descriptor parsing follows the locked `psd 0.3.5` layout.

### Known limitations (tracked in `docs/project/backlog.md`)

- AVIF support is intentionally limited to single reduced still-picture sequence headers with size-delimited OBUs (`BL-055`); all JXL decoding uses the conservative ~19 MP cap (`BL-056`); RAW decoding is deferred to an optional out-of-process `LibRaw` plugin in `v0.2.2` (`BL-047`); HEVC in-process decoding is not provided.
- Thumbnail failure placeholders, large-directory pairing performance, and the v0.2.0 review follow-ups are tracked in `BL-049`–`BL-054`, `BL-057`, and `BL-058`; live signed-update UI mock injection is tracked in `BL-059`.

## [0.1.4] - 2026-12-20

Maintenance patch: fixes four small defects, splits five oversized production modules without behavior changes, and prepares the `0.1.4` release metadata.

### Added

- **Regression coverage**: added deterministic tests for last-seen disk merge/preservation, the one-shot exit auto-apply gate, combined update notice / What's New EXIF clearance, and hot-replaced prefetch cache invalidation.

### Changed

- **Module layout**: pure-move splits of `shell_effects.rs`, `main.rs`, `session.rs`, `shell.rs`, and `shell_actions.rs` into focused submodules; all production `.rs` files remain below 1,000 lines and the five split files are at or below 850 lines, with no public API or behavior change.
- **Release metadata**: bumped the workspace version to `0.1.4`; synced the Windows installer default `AppVersion`, README badges, changelog, and bilingual embedded release notes (`release-notes/v0.1.4.json`). No dependencies were added or upgraded.

### Fixed

- **Delayed last-seen marker (`BL-039`)**: the marker now reloads the current on-disk config, updates only `last_seen_version`, preserves concurrent settings changes and unknown fields, never writes temporary `--profile` overrides, and synchronizes `live_config`.
- **Duplicate exit-time auto-apply (`BL-040`)**: a shared one-shot gate ensures `AutoApplyOnExit` is attempted at most once per exit cycle, including `Ok(false)` external-link fallback and error paths, while manual retry behavior remains intact.
- **EXIF overlay clearance (`BL-045`)**: the top-left EXIF card now avoids both the update notice and the What's New banner at medium/narrow widths (including stacked banners), while the legacy `update_notice_exif_clearance` helper remains compatible.
- **Prefetch hot replacement (`BL-011`)**: cached images now carry a file size/modification stamp; stale or unreadable entries are evicted and queued for decoding instead of returning old pixels after an on-disk replacement.

## [0.1.3] - 2026-12-20

Delete the currently previewed image safely: Recycle Bin first, explicit confirmation for irreversible actions, and no silent fallback to permanent deletion.

### Added

- **Delete Current Image (`rv-core`, `rv-ui`, `rv-app`)**:
  - `Delete` moves the current primary image to the system Recycle Bin / Trash (default); `Shift+Delete` requests a one-off permanent deletion. `Backspace` is intentionally unbound.
  - Recycle Bin deletion opens a confirmation dialog by default with an optional **Don't ask again** checkbox persisted as `confirm_delete_to_trash = false`; permanent deletion always requires confirmation and has no opt-out.
  - New `DeleteMode` (`RecycleBin` default, `Permanent`), `AppConfig` fields (`delete_mode`, `confirm_delete_to_trash`), and commands `DeleteCurrent`, `SetDeleteMode`, `SetConfirmDeleteToTrash`; legacy `config.json` files migrate with confirmation enabled.
  - Settings → View & Input exposes the default delete action and the Recycle Bin confirmation toggle (disabled with an explanatory note while Permanent is selected).
  - In-app context menu adds **Delete…** (`Del`), sharing the same flow as the keyboard shortcut.
  - When a location cannot use the Recycle Bin (removable/network drives, disabled Recycle Bin), a choice dialog explains the reason and offers **Cancel** or **Delete Permanently** without a nested confirmation; failures keep the current image on screen and show a readable toast.
  - Dual-page mode deletes only the current primary image and refills the slot with the next image in the active sort order; deleting the last remaining image returns smoothly to the empty screen.
  - Platform deletion is injected through `rv-ui`'s `ShellConfig::delete_file`; `rv-app` implements it with `trash 5.4.2` on Windows/Linux (MIT, no `tokio`, zero new `cargo deny` findings).
  - Focused L1 regression coverage for key mappings, config migration, modal re-entry guards, `TrashUnsupported` classification, dual-page primary selection, and last-image empty fallback; tests never touch the real system Recycle Bin.

### Changed

- **Workspace version**: bumped to `0.1.3`; Windows installer `AppVersion` and embedded bilingual release notes (`release-notes/v0.1.3.json`) synced.
- **Dependencies**: added pinned permissive `trash = 5.4.2` (with `coinit_apartmentthreaded` and `freedesktop` features, default features off) to `rv-app`; `rv-core` remains pure `std`.

### Fixed

- **Empty-screen EXIF overlay (`BL-044`)**: the top-left metadata card now hides when the document list has no current image (for example after deleting the final image or opening an empty folder), instead of showing an `Unknown file` card; added empty-list/current-image regression coverage.

## [0.1.2] - 2026-12-19

Settings and update experience release: extensible Settings dialog, Ed25519-signed in-app updates with verified downloads and safe Windows apply/rollback, bilingual What's New, and targeted reliability fixes.

### Added

- **Extensible Settings Center (`rv-ui`)**:
  - New `Settings` modal (File menu / context menu / `Ctrl+,`) with a registered left-hand category rail (`General`, `View & Input`, `Photo Folders`, `Updates`, `Diagnostics`) plus reserved extension slots.
  - Exposes `theme`, `language`, `input_profile`, `esc_action`, `nav_boundary`, visual `photo_folders` management (add/remove, 20-slot cap, de-duplication), `update_channel`, `update_mode` (3-level linked checkboxes), `debug_log`, GPU tile/prefetch budgets, advanced `update_manifest_url` reset, and Open Logs Folder.
  - Instant-apply behavior for theme/language/input settings; startup-only settings (debug log, cache budgets) carry a **Restart required** badge and Restart now action.
  - `About` slimmed to product metadata with **Open Settings** and **View Current Release Notes** actions.
- **Signed In-App Updates (`rv-app`, `rv-core`)**:
  - Ed25519 Fail-Closed verification of `channels.json.sig` with the compiled-in public key; missing/tampered/mismatched signatures reject in-app updates.
  - HTTPS-only asset downloads with per-hop redirect host allow-listing, streaming progress, cancellation, exact size checks, SHA-256 verification, and avoid-`%TEMP%` staging.
  - Windows installer path (Per-User `/CURRENTUSER`, Per-Machine `/ALLUSERS`) and portable ZIP path with pure-std GUI helper `rookieview-updater.exe` (PE subsystem 2, no UPX): waits for parent exit, whitelist-only rename-swap with `.old` backups and full rollback, never touches `portable.flag` or `data/`; read-only/Linux installs fall back to the release page.
  - `UpdateMode` four-level automation (`Manual`, `CheckOnly` default, `AutoDownload`, `AutoApplyOnExit`) with legacy `update_auto_check` migration and Per-Machine exit-time UAC downgrade.
  - Failure backoff `1h → 6h → 24h` for automatic checks; manual checks bypass cooldown/backoff and reset failures on success.
- **Bilingual Update Notes & What's New**:
  - `release-notes/vX.Y.Z.json` single source of truth embedded at compile time for offline release highlights in English and Simplified Chinese.
  - Unified Update dialog with localized highlights, asset size, progress bar, Cancel/Retry, Restart & Update, and release-page fallback.
  - Post-upgrade What's New: modal on empty-screen or `--post-update` launch, non-blocking top banner when launched with an image argument, never shown on fresh installs (`config_existed` + `last_seen_version`).
- **Release Pipeline Hardening (`scripts/release`, `.github/workflows`)**:
  - `generate-latest-json.py` validates/embeds bilingual notes, emits single-version Markdown release notes, and signs manifests with OpenSSL Ed25519 (`channels.json.sig`).
  - `release.yml` enforces `RV_UPDATE_SIGNING_KEY` (fail-closed), adds publish `concurrency`, publishes `channels.json.sig`, and distinguishes missing manifest/release assets from transient download failures (`BL-025`).
  - `ci.yml` validates `release-notes/v<version>.json` against the workspace version.
- **QA**: new `scripts/qa/v012-updater-and-installer.ps1` for v0.1.1→v0.1.2 Per-User upgrade/config-preservation and portable swap/cleanup verification.

### Changed

- **Config persistence (`rv-app`)**: unknown `config.json` fields are preserved across load/save; `ConfigLoadInfo` exposes `config_existed`; legacy `update_auto_check` migrates to `update_mode`.
- **Status bar/update notice**: the non-blocking update bar now opens the unified Update dialog; post-upgrade banner appears above the canvas without blocking image viewing.
- **Dependencies**: added permissive `ring 0.17`, `base64 0.23`, `zip 9.x` (deflate only), `url 2.x`, and Windows-only `windows-sys` features; `rv-core` stays pure `std`.
- **Workspace version**: bumped to `0.1.2`; Windows installer default `AppVersion` synced.
- **Installation guide**: documents update modes, Ed25519/SHA-256 verification, portable `.update\` staging, unsigned-binary SmartScreen notice, and network access scope.

### Fixed

- **Move fallback permissions (`BL-038`)**: `copy_file_exclusive` now preserves source permissions/read-only attributes; cross-volume move clears read-only before removing the source.
- **Auto-check failures (`BL-023`)**: failed automatic checks no longer retry on every launch; failures persist a backoff timestamp instead of only a last-check timestamp.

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
