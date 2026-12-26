# Third-Party Notices
This document lists the third-party Rust crates, bundled assets, and bundled native dynamic libraries used by **RookieView (`v0.3.1`)**, verified directly from `Cargo.lock` via `cargo metadata --locked` and `cargo tree --locked` on **2026-12-26** and [`native/THIRD_PARTY_NATIVE.json`](./native/THIRD_PARTY_NATIVE.json). Full verbatim copyright, `NOTICE`, and license texts are collected in [`THIRD_PARTY_LICENSES.txt`](./THIRD_PARTY_LICENSES.txt) (regenerated via `python3 scripts/release/generate-third-party-licenses.py`).
## Verification & Reproducibility
You can reproduce and audit the exact dual-platform dependency and license inventory from the repository root using:
```powershell
# Windows x64 built dependency graph (x86_64-pc-windows-msvc)
cargo tree --locked --target x86_64-pc-windows-msvc -e normal,build --prefix none -f "{p} | {l}"

# Linux x64 built dependency graph (x86_64-unknown-linux-gnu)
cargo tree --locked --target x86_64-unknown-linux-gnu -e normal,build --prefix none -f "{p} | {l}"

# Full workspace lockfile graph (all targets in Cargo.lock)
cargo metadata --format-version 1 --locked
```
### Summary & Dual-Platform License Compliance Audit
- **Workspace crates**: `6` (`rv-app`, `rv-codec-host`, `rv-core`, `rv-image`, `rv-render`, `rv-ui`, all `0.3.1`, `GPL-3.0-only`).
- **Direct third-party crates**: `35` across `rv-app`, `rv-codec-host`, `rv-image`, `rv-render`, and `rv-ui` (including `rv-app` build-dependency `embed-resource`, Windows-only `windows-sys`, and Unix-only `libc`; `rv-core` remains pure `std` with **0** third-party crates).
- **Bundled native dynamic libraries**: `1` (`LibRaw 0.22.3` under elected `LGPL-2.1-only`, runtime-loaded via `dlopen` / `LoadLibraryExW` inside the isolated `rv-codec-host` process, user-replaceable `raw_r.dll` / `libraw_r.so`, zero compile-time static linking; corresponding source archive `LibRaw-0.22.3.tar.gz` is distributed alongside GitHub Releases).
- **Windows x64 (`x86_64-pc-windows-msvc`) built third-party crates**: **407** (`0` unspecified licenses, `0` copyleft-only GPL/LGPL/AGPL, `0` active `tokio`).
- **Linux x64 (`x86_64-unknown-linux-gnu`) built third-party crates**: **532** (`0` unspecified licenses, `0` copyleft-only GPL/LGPL/AGPL, `0` active `tokio`).
- **Full cross-platform `Cargo.lock` inventory**: **733** third-party crates (`0` unspecified).
  - **Dual-license & weak-copyleft notes**: `self_cell 1.3.0` (`Apache-2.0 OR GPL-2.0-only`, pulled via `fluent-bundle`) — RookieView explicitly elects `Apache-2.0`. `option-ext 0.2.0` (`MPL-2.0`, pulled via `dirs-sys`) and direct dependency `avif-parse 2.1.0` (`MPL-2.0`, pulled by `rv-image`) are weak-copyleft file-level licenses permitted by `deny.toml`; both are built on Windows and Linux x64. `tokio 1.54.2` appears in the lockfile solely as an unused `wasm32`-target optional dependency (`wasm-bindgen-futures`) / disabled optional feature and is **never compiled or linked** into Windows or Linux desktop builds (`cargo tree -i tokio --target x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu` both return empty). Non-desktop crates `cbindgen 0.28.0` (`MPL-2.0`), `dwrote 0.11.5` (`MPL-2.0`), and `r-efi 5.3.0`/`7.2.0` (`MIT OR Apache-2.0 OR LGPL-2.1-or-later`) are neither built on Windows x64 nor Linux x64.
## Non-Crate Bundled Third-Party Assets
| Asset | File Path | Source & Maintainer | License / Status |
|:---|:---|:---|:---|
| Inno Setup Chinese Simplified Translation (`ChineseSimplified.isl`) | `installer/windows/languages/ChineseSimplified.isl` | Zhenghan Yang (Kira), `https://github.com/kira-96/Inno-Setup-Chinese-Simplified-Translation` / `jrsoftware.org/files/istrans/` | `MIT` (`Copyright (c) 2019 - 2020 kirakira`; verbatim text in [`installer/windows/languages/ChineseSimplified.LICENSE.txt`](./installer/windows/languages/ChineseSimplified.LICENSE.txt) and [`THIRD_PARTY_LICENSES.txt`](./THIRD_PARTY_LICENSES.txt)) |
| Lucide UI icons (`*.svg`) | `assets/icons/ui/*.svg` | Lucide Contributors, `https://github.com/lucide-icons/lucide` (official `icons/` SVGs from `main`, fetched 2026-12-19) | `ISC` (Feather-derived icons also carry Feather's `MIT` notice; `Copyright (c) 2026 Lucide Icons and Contributors`; verbatim text in [`assets/icons/ui/LICENSE-lucide.txt`](./assets/icons/ui/LICENSE-lucide.txt) and [`THIRD_PARTY_LICENSES.txt`](./THIRD_PARTY_LICENSES.txt)) |

> **Scope:** The Lucide ISC/MIT terms apply only to the SVG assets under `assets/icons/ui/` (their file headers record the original Lucide icon names). They do not cover the RookieView application as a whole, which remains licensed under `GPL-3.0-only`.

## Bundled Native Dynamic Libraries

| Component | Version | Elected License | Linkage & Replaceability | Manifest & License Texts |
|:---|:---|:---|:---|:---|
| **LibRaw** (`raw_r.dll` / `libraw_r.so`) | `0.22.3` | `LGPL-2.1-only` (elected from `(LGPL-2.1-only OR CDDL-1.0) AND BSD-3-Clause`; MIT Adobe DNG SDK excerpt in copyright notice) | Runtime dynamic loading (`LoadLibraryExW` / `dlopen`) inside the out-of-process sandbox `rv-codec-host`; zero compile-time static linking; user-replaceable shared library; built from verified upstream source with GPL Demosaic Packs (`GPL2`/`GPL3`), `RawSpeed`, `OpenMP`, `LCMS2`, `JasPer`, `DNGSDK`, `ZLIB`, and `JPEG` disabled | [`native/THIRD_PARTY_NATIVE.json`](./native/THIRD_PARTY_NATIVE.json) · [`LibRaw-0.22.3-COPYRIGHT`](./native/licenses/LibRaw-0.22.3-COPYRIGHT) · [`LibRaw-0.22.3-LICENSE.LGPL`](./native/licenses/LibRaw-0.22.3-LICENSE.LGPL) · [`THIRD_PARTY_LICENSES.txt`](./THIRD_PARTY_LICENSES.txt) |

> **LGPL-2.1 §6 Replaceability & Corresponding Source:** `rv-codec-host` dynamically loads `raw_r.dll` (Windows) or `libraw_r.so` (Linux) from the application directory at runtime, allowing users to replace the dynamic library with a compatible `LibRaw` build. The exact corresponding source archive (`LibRaw-0.22.3.tar.gz`, SHA-256 `7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c`, upstream `https://github.com/LibRaw/LibRaw/archive/refs/tags/0.22.3.tar.gz`) is published alongside every RookieView GitHub Release.

## Direct Third-Party Dependencies
| Crate | Version | SPDX License | Used By | Repository / Homepage |
|:---|:---|:---|:---|:---|
| `avif-decode` | `3.0.0` | `BSD-3-Clause` | `rv-image` | [https://github.com/kornelski/avif-decode](https://github.com/kornelski/avif-decode) |
| `avif-parse` | `2.1.0` | `MPL-2.0` | `rv-image` | [https://github.com/kornelski/avif-parse](https://github.com/kornelski/avif-parse) |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` | `rv-app` | [https://github.com/marshallpierce/rust-base64](https://github.com/marshallpierce/rust-base64) |
| `bytemuck` | `1.25.2` | `Zlib OR Apache-2.0 OR MIT` | `rv-render` | [https://github.com/Lokathor/bytemuck](https://github.com/Lokathor/bytemuck) |
| `dirs` | `6.0.0` | `MIT OR Apache-2.0` | `rv-app` | [https://github.com/soc/dirs-rs](https://github.com/soc/dirs-rs) |
| `embed-resource` | `3.0.12` | `MIT` | `rv-app` (build) | [https://github.com/nabijaczleweli/rust-embed-resource](https://github.com/nabijaczleweli/rust-embed-resource) |
| `flexi_logger` | `0.32.1` | `MIT OR Apache-2.0` | `rv-app` | [https://github.com/emabee/flexi_logger](https://github.com/emabee/flexi_logger) |
| `fluent-bundle` | `0.16.0` | `Apache-2.0 OR MIT` | `rv-ui` | [https://github.com/projectfluent/fluent-rs](https://github.com/projectfluent/fluent-rs) |
| `gpui` | `0.3.0` | `Apache-2.0` | `rv-app`, `rv-ui` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_platform` | `0.3.0` | `Apache-2.0` | `rv-app` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `hayro-jpeg2000` | `0.6.0` | `Apache-2.0 OR MIT` | `rv-image` | [https://github.com/LaurenzV/hayro](https://github.com/LaurenzV/hayro) |
| `image` | `0.25.10` | `MIT OR Apache-2.0` | `rv-image`, `rv-ui` | [https://github.com/image-rs/image](https://github.com/image-rs/image) |
| `jxl-oxide` | `0.12.6` | `MIT OR Apache-2.0` | `rv-image` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `kamadak-exif` | `0.6.2` | `BSD-2-Clause` | `rv-image` | [https://github.com/kamadak/exif-rs](https://github.com/kamadak/exif-rs) |
| `libc` | `0.2.191` | `MIT OR Apache-2.0` | `rv-codec-host` (Unix) | [https://github.com/rust-lang/libc](https://github.com/rust-lang/libc) |
| `log` | `0.4.35` | `MIT OR Apache-2.0` | `rv-app`, `rv-image`, `rv-ui` | [https://github.com/rust-lang/log](https://github.com/rust-lang/log) |
| `miniz_oxide` | `0.9.1` | `MIT OR Zlib OR Apache-2.0` | `rv-image` | [https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) |
| `moxcms` | `0.8.2` | `BSD-3-Clause OR Apache-2.0` | `rv-image` | [https://github.com/awxkee/moxcms.git](https://github.com/awxkee/moxcms.git) |
| `pcx` | `0.2.5` | `MIT OR Apache-2.0 OR WTFPL` | `rv-image` | [https://github.com/kryptan/pcx](https://github.com/kryptan/pcx) |
| `psd` | `0.3.5` | `MIT/Apache-2.0` | `rv-image` | [https://github.com/chinedufn/psd](https://github.com/chinedufn/psd) |
| `resvg` | `0.51.0` | `Apache-2.0 OR MIT` | `rv-image` | [https://github.com/linebender/resvg](https://github.com/linebender/resvg) |
| `ring` | `0.17.14` | `Apache-2.0 AND ISC` | `rv-app` | [https://github.com/briansmith/ring](https://github.com/briansmith/ring) |
| `semver` | `1.0.28` | `MIT OR Apache-2.0` | `rv-app` | [https://github.com/dtolnay/semver](https://github.com/dtolnay/semver) |
| `serde` | `1.0.230` | `MIT OR Apache-2.0` | `rv-app` | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` | `rv-app` | [https://github.com/serde-rs/json](https://github.com/serde-rs/json) |
| `sha2` | `0.11.3` | `MIT OR Apache-2.0` | `rv-app` | [https://github.com/RustCrypto/hashes](https://github.com/RustCrypto/hashes) |
| `sys-locale` | `0.3.2` | `MIT OR Apache-2.0` | `rv-ui` | [https://github.com/1Password/sys-locale](https://github.com/1Password/sys-locale) |
| `trash` | `5.4.2` | `MIT` | `rv-app` | [https://github.com/Byron/trash-rs](https://github.com/Byron/trash-rs) |
| `unic-langid` | `0.9.6` | `MIT OR Apache-2.0` | `rv-ui` | [https://github.com/zbraniecki/unic-locale](https://github.com/zbraniecki/unic-locale) |
| `ureq` | `3.6.0` | `MIT OR Apache-2.0` | `rv-app` | [https://github.com/algesten/ureq](https://github.com/algesten/ureq) |
| `url` | `2.5.9` | `MIT OR Apache-2.0` | `rv-app` | [https://github.com/servo/rust-url](https://github.com/servo/rust-url) |
| `wgpu` | `31.0.1` | `MIT OR Apache-2.0` | `rv-render` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | `rv-app`, `rv-codec-host` (Windows) | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `zip` | `9.10.0` | `MIT` | `rv-app` | [https://github.com/zip-rs/zip2](https://github.com/zip-rs/zip2) |
| `zune-jpeg` | `0.5.17` | `MIT OR Apache-2.0 OR Zlib` | `rv-image` | [https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg](https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg) |

## License Distribution

### Windows x64 Target (`x86_64-pc-windows-msvc`, 407 built crates)

| SPDX License Expression | Crate Count |
|:---|---:|
| `MIT OR Apache-2.0` | 196 |
| `MIT` | 46 |
| `Apache-2.0 OR MIT` | 40 |
| `Unicode-3.0` | 22 |
| `Apache-2.0` | 17 |
| `MIT/Apache-2.0` | 14 |
| `Unlicense OR MIT` | 12 |
| `BSD-3-Clause` | 9 |
| `MIT OR Apache-2.0 OR Zlib` | 5 |
| `Apache-2.0/MIT` | 4 |
| `BSD-2-Clause` | 4 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | 4 |
| `Zlib` | 4 |
| `BSD-3-Clause OR Apache-2.0` | 3 |
| `ISC` | 3 |
| `Zlib OR Apache-2.0 OR MIT` | 3 |
| `Apache-2.0 OR MIT OR Zlib` | 2 |
| `CC0-1.0 OR MIT-0 OR Apache-2.0` | 2 |
| `MIT OR Zlib OR Apache-2.0` | 2 |
| `MPL-2.0` | 2 |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 1 |
| `0BSD OR MIT OR Apache-2.0` | 1 |
| `Apache-2.0 AND ISC` | 1 |
| `Apache-2.0 OR BSL-1.0` | 1 |
| `Apache-2.0 OR GPL-2.0-only` | 1 |
| `Apache-2.0 OR ISC OR MIT` | 1 |
| `BSD-3-Clause/MIT` | 1 |
| `CC0-1.0` | 1 |
| `CC0-1.0 OR Apache-2.0` | 1 |
| `CDLA-Permissive-2.0` | 1 |
| `ISC AND (Apache-2.0 OR ISC)` | 1 |
| `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` | 1 |
| `MIT OR Apache-2.0 OR WTFPL` | 1 |

### Linux x64 Target (`x86_64-unknown-linux-gnu`, 532 built crates)

| SPDX License Expression | Crate Count |
|:---|---:|
| `MIT OR Apache-2.0` | 233 |
| `MIT` | 99 |
| `Apache-2.0 OR MIT` | 65 |
| `Unicode-3.0` | 22 |
| `MIT/Apache-2.0` | 20 |
| `Apache-2.0` | 16 |
| `BSD-3-Clause` | 9 |
| `Unlicense OR MIT` | 8 |
| `MIT OR Apache-2.0 OR Zlib` | 6 |
| `Apache-2.0/MIT` | 4 |
| `BSD-2-Clause` | 4 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | 4 |
| `Zlib` | 4 |
| `BSD-3-Clause OR Apache-2.0` | 3 |
| `ISC` | 3 |
| `Zlib OR Apache-2.0 OR MIT` | 3 |
| `Apache-2.0 OR ISC OR MIT` | 2 |
| `Apache-2.0 OR MIT OR Zlib` | 2 |
| `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | 2 |
| `CC0-1.0` | 2 |
| `CC0-1.0 OR MIT-0 OR Apache-2.0` | 2 |
| `MIT OR Zlib OR Apache-2.0` | 2 |
| `MPL-2.0` | 2 |
| `Unlicense/MIT` | 2 |
| `(Apache-2.0 OR MIT) AND BSD-3-Clause` | 1 |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 1 |
| `0BSD OR MIT OR Apache-2.0` | 1 |
| `Apache-2.0 AND ISC` | 1 |
| `Apache-2.0 OR BSL-1.0` | 1 |
| `Apache-2.0 OR GPL-2.0-only` | 1 |
| `BSD-3-Clause/MIT` | 1 |
| `CC0-1.0 OR Apache-2.0` | 1 |
| `CDLA-Permissive-2.0` | 1 |
| `ISC AND (Apache-2.0 OR ISC)` | 1 |
| `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` | 1 |
| `MIT / Apache-2.0` | 1 |
| `MIT OR Apache-2.0 OR WTFPL` | 1 |

### Full Cross-Platform `Cargo.lock` Graph (733 crates)

| SPDX License Expression | Crate Count |
|:---|---:|
| `MIT OR Apache-2.0` | 325 |
| `MIT` | 143 |
| `Apache-2.0 OR MIT` | 74 |
| `MIT/Apache-2.0` | 30 |
| `Apache-2.0` | 25 |
| `Unicode-3.0` | 22 |
| `Unlicense OR MIT` | 16 |
| `Zlib OR Apache-2.0 OR MIT` | 16 |
| `BSD-3-Clause` | 11 |
| `BSD-2-Clause` | 7 |
| `MIT OR Apache-2.0 OR Zlib` | 6 |
| `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | 5 |
| `Apache-2.0/MIT` | 5 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | 4 |
| `MPL-2.0` | 4 |
| `Zlib` | 4 |
| `BSD-3-Clause OR Apache-2.0` | 3 |
| `ISC` | 3 |
| `Apache-2.0 OR ISC OR MIT` | 2 |
| `Apache-2.0 OR MIT OR Zlib` | 2 |
| `CC0-1.0` | 2 |
| `CC0-1.0 OR MIT-0 OR Apache-2.0` | 2 |
| `CDLA-Permissive-2.0` | 2 |
| `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | 2 |
| `MIT OR Zlib OR Apache-2.0` | 2 |
| `Unlicense/MIT` | 2 |
| `(Apache-2.0 OR MIT) AND BSD-3-Clause` | 1 |
| `(MIT OR Apache-2.0) AND NCSA` | 1 |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 1 |
| `0BSD OR MIT OR Apache-2.0` | 1 |
| `Apache-2.0 AND ISC` | 1 |
| `Apache-2.0 OR BSL-1.0` | 1 |
| `Apache-2.0 OR GPL-2.0-only` | 1 |
| `BSD-2-Clause OR MIT OR Apache-2.0` | 1 |
| `BSD-3-Clause/MIT` | 1 |
| `CC0-1.0 OR Apache-2.0` | 1 |
| `ISC AND (Apache-2.0 OR ISC)` | 1 |
| `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` | 1 |
| `MIT / Apache-2.0` | 1 |
| `MIT OR Apache-2.0 OR WTFPL` | 1 |

## Complete Windows x64 Third-Party Crate Inventory (407 Crates)

| Crate | Version | SPDX License | Repository / Homepage |
|:---|:---|:---|:---|
| `accesskit` | `0.24.1` | `MIT OR Apache-2.0` | [https://github.com/AccessKit/accesskit](https://github.com/AccessKit/accesskit) |
| `accesskit_consumer` | `0.38.0` | `MIT OR Apache-2.0` | [https://github.com/AccessKit/accesskit](https://github.com/AccessKit/accesskit) |
| `accesskit_windows` | `0.34.0` | `MIT OR Apache-2.0` | [https://github.com/AccessKit/accesskit](https://github.com/AccessKit/accesskit) |
| `adler2` | `2.0.1` | `0BSD OR MIT OR Apache-2.0` | [https://github.com/oyvindln/adler2](https://github.com/oyvindln/adler2) |
| `aho-corasick` | `1.1.5` | `Unlicense OR MIT` | [https://github.com/BurntSushi/aho-corasick](https://github.com/BurntSushi/aho-corasick) |
| `alloc-no-stdlib` | `2.0.4` | `BSD-3-Clause` | [https://github.com/dropbox/rust-alloc-no-stdlib](https://github.com/dropbox/rust-alloc-no-stdlib) |
| `alloc-stdlib` | `0.2.4` | `BSD-3-Clause` | [https://github.com/dropbox/rust-alloc-no-stdlib](https://github.com/dropbox/rust-alloc-no-stdlib) |
| `allocator-api2` | `0.2.22` | `MIT OR Apache-2.0` | [https://github.com/zakarumych/allocator-api2](https://github.com/zakarumych/allocator-api2) |
| `anyhow` | `1.0.105` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/anyhow](https://github.com/dtolnay/anyhow) |
| `arrayref` | `0.3.9` | `BSD-2-Clause` | [https://github.com/droundy/arrayref](https://github.com/droundy/arrayref) |
| `arrayvec` | `0.7.9` | `MIT OR Apache-2.0` | [https://github.com/bluss/arrayvec](https://github.com/bluss/arrayvec) |
| `ash` | `0.38.0+1.3.281` | `MIT OR Apache-2.0` | [https://github.com/ash-rs/ash](https://github.com/ash-rs/ash) |
| `assert_matches` | `1.5.0` | `MIT/Apache-2.0` | [https://github.com/murarth/assert_matches](https://github.com/murarth/assert_matches) |
| `async-channel` | `2.5.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-channel](https://github.com/smol-rs/async-channel) |
| `async-task` | `4.8.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-task](https://github.com/smol-rs/async-task) |
| `atomig` | `0.4.3` | `MIT/Apache-2.0` | [https://github.com/LukasKalbertodt/atomig/](https://github.com/LukasKalbertodt/atomig/) |
| `atomig-macro` | `0.4.0` | `MIT/Apache-2.0` | [https://github.com/LukasKalbertodt/atomig/](https://github.com/LukasKalbertodt/atomig/) |
| `autocfg` | `1.5.2` | `Apache-2.0 OR MIT` | [https://github.com/cuviper/autocfg](https://github.com/cuviper/autocfg) |
| `avif-decode` | `3.0.0` | `BSD-3-Clause` | [https://github.com/kornelski/avif-decode](https://github.com/kornelski/avif-decode) |
| `avif-parse` | `2.1.0` | `MPL-2.0` | [https://github.com/kornelski/avif-parse](https://github.com/kornelski/avif-parse) |
| `aws-lc-rs` | `1.20.0` | `ISC AND (Apache-2.0 OR ISC)` | [https://github.com/aws/aws-lc-rs](https://github.com/aws/aws-lc-rs) |
| `aws-lc-sys` | `0.48.0` | `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` | [https://github.com/aws/aws-lc-rs](https://github.com/aws/aws-lc-rs) |
| `backtrace` | `0.3.77` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/backtrace-rs](https://github.com/rust-lang/backtrace-rs) |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` | [https://github.com/marshallpierce/rust-base64](https://github.com/marshallpierce/rust-base64) |
| `bit-set` | `0.11.1` | `Apache-2.0 OR MIT` | [https://github.com/contain-rs/bit-vec](https://github.com/contain-rs/bit-vec) |
| `bit-vec` | `0.10.2` | `Apache-2.0 OR MIT` | [https://github.com/contain-rs/bit-vec](https://github.com/contain-rs/bit-vec) |
| `bit_field` | `0.10.4` | `MIT OR Apache-2.0` | [https://github.com/phil-opp/rust-bit-field](https://github.com/phil-opp/rust-bit-field) |
| `bitflags` | `2.13.2` | `MIT OR Apache-2.0` | [https://github.com/bitflags/bitflags](https://github.com/bitflags/bitflags) |
| `bitreader` | `0.3.11` | `MIT OR Apache-2.0` | [https://github.com/irauta/bitreader](https://github.com/irauta/bitreader) |
| `block-buffer` | `0.12.2` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `brotli-decompressor` | `5.0.3` | `BSD-3-Clause/MIT` | [https://github.com/dropbox/rust-brotli-decompressor](https://github.com/dropbox/rust-brotli-decompressor) |
| `bytemuck` | `1.25.2` | `Zlib OR Apache-2.0 OR MIT` | [https://github.com/Lokathor/bytemuck](https://github.com/Lokathor/bytemuck) |
| `bytemuck_derive` | `1.12.1` | `Zlib OR Apache-2.0 OR MIT` | [https://github.com/Lokathor/bytemuck](https://github.com/Lokathor/bytemuck) |
| `byteorder` | `1.5.1` | `Unlicense OR MIT` | [https://github.com/BurntSushi/byteorder](https://github.com/BurntSushi/byteorder) |
| `byteorder-lite` | `0.1.0` | `Unlicense OR MIT` | [https://github.com/image-rs/byteorder-lite](https://github.com/image-rs/byteorder-lite) |
| `bytes` | `1.12.2` | `MIT` | [https://github.com/tokio-rs/bytes](https://github.com/tokio-rs/bytes) |
| `cc` | `1.14.0` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/cc-rs](https://github.com/rust-lang/cc-rs) |
| `cfg-if` | `1.0.5` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/cfg-if](https://github.com/rust-lang/cfg-if) |
| `cfg_aliases` | `0.2.2` | `MIT` | [https://github.com/katharostech/cfg_aliases](https://github.com/katharostech/cfg_aliases) |
| `cmake` | `0.1.58` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/cmake-rs](https://github.com/rust-lang/cmake-rs) |
| `codespan-reporting` | `0.13.1` | `Apache-2.0` | [https://github.com/brendanzab/codespan](https://github.com/brendanzab/codespan) |
| `color_quant` | `1.1.0` | `MIT` | [https://github.com/image-rs/color_quant.git](https://github.com/image-rs/color_quant.git) |
| `concurrent-queue` | `2.5.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/concurrent-queue](https://github.com/smol-rs/concurrent-queue) |
| `const-oid` | `0.10.3` | `Apache-2.0 OR MIT` | [https://github.com/RustCrypto/formats](https://github.com/RustCrypto/formats) |
| `constant_time_eq` | `0.6.2` | `CC0-1.0 OR MIT-0 OR Apache-2.0` | [https://codeberg.org/cesarb/constant_time_eq](https://codeberg.org/cesarb/constant_time_eq) |
| `convert_case` | `0.10.0` | `MIT` | [https://github.com/rutrum/convert-case](https://github.com/rutrum/convert-case) |
| `cpufeatures` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `crc32fast` | `1.5.6` | `MIT OR Apache-2.0` | [https://github.com/srijs/rust-crc32fast](https://github.com/srijs/rust-crc32fast) |
| `crossbeam-deque` | `0.8.8` | `MIT OR Apache-2.0` | [https://github.com/crossbeam-rs/crossbeam](https://github.com/crossbeam-rs/crossbeam) |
| `crossbeam-epoch` | `0.9.21` | `MIT OR Apache-2.0` | [https://github.com/crossbeam-rs/crossbeam](https://github.com/crossbeam-rs/crossbeam) |
| `crossbeam-utils` | `0.8.23` | `MIT OR Apache-2.0` | [https://github.com/crossbeam-rs/crossbeam](https://github.com/crossbeam-rs/crossbeam) |
| `crypto-common` | `0.2.2` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/traits](https://github.com/RustCrypto/traits) |
| `data-url` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url](https://github.com/servo/rust-url) |
| `derive_more` | `2.1.1` | `MIT` | [https://github.com/JelteF/derive_more](https://github.com/JelteF/derive_more) |
| `derive_more-impl` | `2.1.1` | `MIT` | [https://github.com/JelteF/derive_more](https://github.com/JelteF/derive_more) |
| `digest` | `0.11.3` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/traits](https://github.com/RustCrypto/traits) |
| `dirs` | `6.0.0` | `MIT OR Apache-2.0` | [https://github.com/soc/dirs-rs](https://github.com/soc/dirs-rs) |
| `dirs-sys` | `0.5.0` | `MIT OR Apache-2.0` | [https://github.com/dirs-dev/dirs-sys-rs](https://github.com/dirs-dev/dirs-sys-rs) |
| `displaydoc` | `0.2.7` | `MIT OR Apache-2.0` | [https://github.com/yaahc/displaydoc](https://github.com/yaahc/displaydoc) |
| `document-features` | `0.2.12` | `MIT OR Apache-2.0` | [https://github.com/slint-ui/document-features](https://github.com/slint-ui/document-features) |
| `dunce` | `1.0.5` | `CC0-1.0 OR MIT-0 OR Apache-2.0` | [https://gitlab.com/kornelski/dunce](https://gitlab.com/kornelski/dunce) |
| `dyn-clone` | `1.0.20` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/dyn-clone](https://github.com/dtolnay/dyn-clone) |
| `either` | `1.19.0` | `MIT OR Apache-2.0` | [https://github.com/rayon-rs/either](https://github.com/rayon-rs/either) |
| `embed-resource` | `3.0.12` | `MIT` | [https://github.com/nabijaczleweli/rust-embed-resource](https://github.com/nabijaczleweli/rust-embed-resource) |
| `enumn` | `0.1.14` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/enumn](https://github.com/dtolnay/enumn) |
| `equivalent` | `1.0.3` | `Apache-2.0 OR MIT` | [https://github.com/indexmap-rs/equivalent](https://github.com/indexmap-rs/equivalent) |
| `etagere` | `0.2.15` | `MIT/Apache-2.0` | [https://github.com/nical/etagere](https://github.com/nical/etagere) |
| `euclid` | `0.22.14` | `MIT OR Apache-2.0` | [https://github.com/servo/euclid](https://github.com/servo/euclid) |
| `event-listener` | `5.4.2` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/event-listener](https://github.com/smol-rs/event-listener) |
| `event-listener-strategy` | `0.5.4` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/event-listener-strategy](https://github.com/smol-rs/event-listener-strategy) |
| `exr` | `1.74.3` | `BSD-3-Clause` | [https://github.com/johannesvollmer/exrs](https://github.com/johannesvollmer/exrs) |
| `fallible_collections` | `0.5.2` | `MIT OR Apache-2.0` | [https://github.com/vcombey/fallible_collections.git](https://github.com/vcombey/fallible_collections.git) |
| `fax` | `0.2.7` | `MIT` | [https://github.com/pdf-rs/fax](https://github.com/pdf-rs/fax) |
| `fdeflate` | `0.3.7` | `MIT OR Apache-2.0` | [https://github.com/image-rs/fdeflate](https://github.com/image-rs/fdeflate) |
| `fearless_simd` | `1.3.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/fearless_simd](https://github.com/linebender/fearless_simd) |
| `filtra` | `0.1.1` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/filtra](https://github.com/LaurenzV/filtra) |
| `filtra_core` | `0.1.1` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/filtra](https://github.com/LaurenzV/filtra) |
| `filtra_kernels` | `0.1.1` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/filtra](https://github.com/LaurenzV/filtra) |
| `filtra_types` | `0.1.1` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/filtra](https://github.com/LaurenzV/filtra) |
| `find-msvc-tools` | `0.1.18` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/cc-rs](https://github.com/rust-lang/cc-rs) |
| `flate2` | `1.1.11` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/flate2-rs](https://github.com/rust-lang/flate2-rs) |
| `flexi_logger` | `0.32.1` | `MIT OR Apache-2.0` | [https://github.com/emabee/flexi_logger](https://github.com/emabee/flexi_logger) |
| `float-cmp` | `0.9.0` | `MIT` | [https://github.com/mikedilger/float-cmp](https://github.com/mikedilger/float-cmp) |
| `fluent-bundle` | `0.16.0` | `Apache-2.0 OR MIT` | [https://github.com/projectfluent/fluent-rs](https://github.com/projectfluent/fluent-rs) |
| `fluent-langneg` | `0.13.1` | `Apache-2.0 OR MIT` | [https://github.com/projectfluent/fluent-langneg-rs](https://github.com/projectfluent/fluent-langneg-rs) |
| `fluent-syntax` | `0.12.0` | `Apache-2.0 OR MIT` | [https://github.com/projectfluent/fluent-rs](https://github.com/projectfluent/fluent-rs) |
| `flume` | `0.12.0` | `Apache-2.0/MIT` | [https://github.com/zesterer/flume](https://github.com/zesterer/flume) |
| `foldhash` | `0.2.0` | `Zlib` | [https://github.com/orlp/foldhash](https://github.com/orlp/foldhash) |
| `font-types` | `0.12.7` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `fontdb` | `0.24.0` | `MIT` | [https://github.com/RazrFalcon/fontdb](https://github.com/RazrFalcon/fontdb) |
| `form_urlencoded` | `1.2.3` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url](https://github.com/servo/rust-url) |
| `futures` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-channel` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-core` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-executor` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-io` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-macro` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-sink` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-task` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-util` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `getrandom` | `0.2.17` | `MIT OR Apache-2.0` | [https://github.com/rust-random/getrandom](https://github.com/rust-random/getrandom) |
| `getrandom` | `0.3.4` | `MIT OR Apache-2.0` | [https://github.com/rust-random/getrandom](https://github.com/rust-random/getrandom) |
| `getrandom` | `0.4.4` | `MIT OR Apache-2.0` | [https://github.com/rust-random/getrandom](https://github.com/rust-random/getrandom) |
| `gif` | `0.14.2` | `MIT OR Apache-2.0` | [https://github.com/image-rs/image-gif](https://github.com/image-rs/image-gif) |
| `gl_generator` | `0.14.0` | `Apache-2.0` | [https://github.com/brendanzab/gl-rs/](https://github.com/brendanzab/gl-rs/) |
| `glow` | `0.18.0` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/grovesNL/glow](https://github.com/grovesNL/glow) |
| `glutin_wgl_sys` | `0.6.1` | `Apache-2.0` | [https://github.com/rust-windowing/glutin](https://github.com/rust-windowing/glutin) |
| `gpu-allocator` | `0.28.0` | `MIT OR Apache-2.0` | [https://github.com/Traverse-Research/gpu-allocator](https://github.com/Traverse-Research/gpu-allocator) |
| `gpui` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui-macros` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_derive_refineable` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_http_client` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_platform` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_platform_windows` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_refineable` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_renderer_d3d11` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_scheduler` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_shared_string` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_sum_tree` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_util` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `half` | `2.7.1` | `MIT OR Apache-2.0` | [https://github.com/VoidStarKat/half-rs](https://github.com/VoidStarKat/half-rs) |
| `harfrust` | `0.12.0` | `MIT` | [https://github.com/harfbuzz/harfrust](https://github.com/harfbuzz/harfrust) |
| `harfrust` | `0.16.2` | `MIT` | [https://github.com/harfbuzz/harfrust](https://github.com/harfbuzz/harfrust) |
| `hash32` | `0.3.1` | `MIT OR Apache-2.0` | [https://github.com/japaric/hash32](https://github.com/japaric/hash32) |
| `hashbrown` | `0.16.1` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/hashbrown](https://github.com/rust-lang/hashbrown) |
| `hashbrown` | `0.17.2` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/hashbrown](https://github.com/rust-lang/hashbrown) |
| `hayro-jpeg2000` | `0.6.0` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/hayro](https://github.com/LaurenzV/hayro) |
| `heapless` | `0.9.4` | `MIT OR Apache-2.0` | [https://github.com/rust-embedded/heapless](https://github.com/rust-embedded/heapless) |
| `heck` | `0.5.0` | `MIT OR Apache-2.0` | [https://github.com/withoutboats/heck](https://github.com/withoutboats/heck) |
| `http` | `1.6.0` | `MIT OR Apache-2.0` | [https://github.com/hyperium/http](https://github.com/hyperium/http) |
| `http-body` | `1.1.0` | `MIT` | [https://github.com/hyperium/http-body](https://github.com/hyperium/http-body) |
| `httparse` | `1.10.1` | `MIT OR Apache-2.0` | [https://github.com/seanmonstar/httparse](https://github.com/seanmonstar/httparse) |
| `hybrid-array` | `0.4.16` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/hybrid-array](https://github.com/RustCrypto/hybrid-array) |
| `icu_collections` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_locale_core` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_locale_fallback` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_locale_fallback_data` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_normalizer` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_normalizer_data` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_properties` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_properties_data` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_provider` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_segmenter` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_segmenter_data` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `idna` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url/](https://github.com/servo/rust-url/) |
| `idna_adapter` | `1.2.2` | `Apache-2.0 OR MIT` | [https://github.com/hsivonen/idna_adapter](https://github.com/hsivonen/idna_adapter) |
| `image` | `0.25.10` | `MIT OR Apache-2.0` | [https://github.com/image-rs/image](https://github.com/image-rs/image) |
| `image-webp` | `0.2.5` | `MIT OR Apache-2.0` | [https://github.com/image-rs/image-webp](https://github.com/image-rs/image-webp) |
| `imagesize` | `0.15.0` | `MIT` | [https://github.com/Roughsketch/imagesize](https://github.com/Roughsketch/imagesize) |
| `imgref` | `1.12.3` | `CC0-1.0 OR Apache-2.0` | [https://github.com/kornelski/imgref](https://github.com/kornelski/imgref) |
| `indexmap` | `2.15.0` | `Apache-2.0 OR MIT` | [https://github.com/indexmap-rs/indexmap](https://github.com/indexmap-rs/indexmap) |
| `intl-memoizer` | `0.5.3` | `Apache-2.0 OR MIT` | [https://github.com/projectfluent/fluent-rs](https://github.com/projectfluent/fluent-rs) |
| `intl_pluralrules` | `7.0.2` | `Apache-2.0/MIT` | [https://github.com/zbraniecki/pluralrules](https://github.com/zbraniecki/pluralrules) |
| `inventory` | `0.3.26` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/inventory](https://github.com/dtolnay/inventory) |
| `itertools` | `0.14.0` | `MIT OR Apache-2.0` | [https://github.com/rust-itertools/itertools](https://github.com/rust-itertools/itertools) |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/itoa](https://github.com/dtolnay/itoa) |
| `jiff` | `0.2.46` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff` | `1.1.1` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff-core` | `0.1.8` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff-core` | `1.1.1` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff-tzdb` | `0.1.10` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff-tzdb` | `1.0.0` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff-tzdb-platform` | `0.1.3` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff-tzdb-platform` | `1.0.0` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jobserver` | `0.1.36` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/jobserver-rs](https://github.com/rust-lang/jobserver-rs) |
| `jxl-bitstream` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-coding` | `1.0.1` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-color` | `0.11.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-frame` | `0.13.3` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-grid` | `0.6.2` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-image` | `0.13.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-jbr` | `0.2.1` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-modular` | `0.11.3` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-oxide` | `0.12.6` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-oxide-common` | `1.0.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-render` | `0.12.4` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-threadpool` | `1.0.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-vardct` | `0.11.1` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `kamadak-exif` | `0.6.2` | `BSD-2-Clause` | [https://github.com/kamadak/exif-rs](https://github.com/kamadak/exif-rs) |
| `khronos-egl` | `6.0.0` | `MIT/Apache-2.0` | [https://github.com/timothee-haudebourg/khronos-egl](https://github.com/timothee-haudebourg/khronos-egl) |
| `khronos_api` | `3.1.0` | `Apache-2.0` | [https://github.com/brendanzab/gl-rs/](https://github.com/brendanzab/gl-rs/) |
| `kurbo` | `0.13.1` | `Apache-2.0 OR MIT` | [https://github.com/linebender/kurbo](https://github.com/linebender/kurbo) |
| `leb128` | `0.2.7` | `MIT OR Apache-2.0` | [https://github.com/gimli-rs/leb128](https://github.com/gimli-rs/leb128) |
| `lebe` | `0.5.3` | `BSD-3-Clause` | [https://github.com/johannesvollmer/lebe](https://github.com/johannesvollmer/lebe) |
| `libc` | `0.2.191` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/libc](https://github.com/rust-lang/libc) |
| `libloading` | `0.8.9` | `ISC` | [https://github.com/nagisa/rust_libloading/](https://github.com/nagisa/rust_libloading/) |
| `libm` | `0.2.16` | `MIT` | [https://github.com/rust-lang/compiler-builtins](https://github.com/rust-lang/compiler-builtins) |
| `litemap` | `0.8.3` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `litrs` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/LukasKalbertodt/litrs](https://github.com/LukasKalbertodt/litrs) |
| `lock_api` | `0.4.14` | `MIT OR Apache-2.0` | [https://github.com/Amanieu/parking_lot](https://github.com/Amanieu/parking_lot) |
| `lodepng` | `3.12.2` | `Zlib` | [https://github.com/kornelski/lodepng-rust.git](https://github.com/kornelski/lodepng-rust.git) |
| `log` | `0.4.35` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/log](https://github.com/rust-lang/log) |
| `lyon_geom` | `1.0.20` | `MIT OR Apache-2.0` | [https://github.com/nical/lyon](https://github.com/nical/lyon) |
| `lyon_path` | `1.0.19` | `MIT OR Apache-2.0` | [https://github.com/nical/lyon](https://github.com/nical/lyon) |
| `macro_rules_attribute` | `0.2.3` | `Apache-2.0 OR MIT OR Zlib` | [https://github.com/danielhenrymantilla/macro_rules_attribute-rs](https://github.com/danielhenrymantilla/macro_rules_attribute-rs) |
| `macro_rules_attribute-proc_macro` | `0.2.3` | `Apache-2.0 OR MIT OR Zlib` | [https://github.com/danielhenrymantilla/macro_rules_attribute-rs](https://github.com/danielhenrymantilla/macro_rules_attribute-rs) |
| `memchr` | `2.8.4` | `Unlicense OR MIT` | [https://github.com/BurntSushi/memchr](https://github.com/BurntSushi/memchr) |
| `memmap2` | `0.9.12` | `MIT OR Apache-2.0` | [https://github.com/RazrFalcon/memmap2-rs](https://github.com/RazrFalcon/memmap2-rs) |
| `miniz_oxide` | `0.8.9` | `MIT OR Zlib OR Apache-2.0` | [https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) |
| `miniz_oxide` | `0.9.1` | `MIT OR Zlib OR Apache-2.0` | [https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) |
| `moxcms` | `0.8.2` | `BSD-3-Clause OR Apache-2.0` | [https://github.com/awxkee/moxcms.git](https://github.com/awxkee/moxcms.git) |
| `multiversion` | `0.8.1` | `MIT OR Apache-2.0` | [https://github.com/calebzulawski/multiversion](https://github.com/calebzulawski/multiversion) |
| `multiversion-macros` | `0.8.1` | `MIT OR Apache-2.0` | [https://github.com/calebzulawski/multiversion](https://github.com/calebzulawski/multiversion) |
| `mutate_once` | `0.1.2` | `BSD-2-Clause` | [https://github.com/kamadak/mutate_once-rs](https://github.com/kamadak/mutate_once-rs) |
| `naga` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `naga-types` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `nasm-rs` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/medek/nasm-rs](https://github.com/medek/nasm-rs) |
| `num-traits` | `0.2.19` | `MIT OR Apache-2.0` | [https://github.com/rust-num/num-traits](https://github.com/rust-num/num-traits) |
| `num_cpus` | `1.17.0` | `MIT OR Apache-2.0` | [https://github.com/seanmonstar/num_cpus](https://github.com/seanmonstar/num_cpus) |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` | [https://github.com/matklad/once_cell](https://github.com/matklad/once_cell) |
| `option-ext` | `0.2.0` | `MPL-2.0` | [https://github.com/soc/option-ext.git](https://github.com/soc/option-ext.git) |
| `ordered-float` | `5.5.1` | `MIT` | [https://github.com/reem/rust-ordered-float](https://github.com/reem/rust-ordered-float) |
| `parking` | `2.2.1` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/parking](https://github.com/smol-rs/parking) |
| `parking_lot` | `0.12.5` | `MIT OR Apache-2.0` | [https://github.com/Amanieu/parking_lot](https://github.com/Amanieu/parking_lot) |
| `parking_lot_core` | `0.9.12` | `MIT OR Apache-2.0` | [https://github.com/Amanieu/parking_lot](https://github.com/Amanieu/parking_lot) |
| `paste` | `1.0.15` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/paste](https://github.com/dtolnay/paste) |
| `pastey` | `0.2.3` | `MIT OR Apache-2.0` | [https://github.com/as1100k/pastey](https://github.com/as1100k/pastey) |
| `pcx` | `0.2.5` | `MIT OR Apache-2.0 OR WTFPL` | [https://github.com/kryptan/pcx](https://github.com/kryptan/pcx) |
| `percent-encoding` | `2.3.2` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url/](https://github.com/servo/rust-url/) |
| `pico-args` | `0.5.0` | `MIT` | [https://github.com/RazrFalcon/pico-args](https://github.com/RazrFalcon/pico-args) |
| `pin-project` | `1.2.0` | `Apache-2.0 OR MIT` | [https://github.com/taiki-e/pin-project](https://github.com/taiki-e/pin-project) |
| `pin-project-internal` | `1.2.0` | `Apache-2.0 OR MIT` | [https://github.com/taiki-e/pin-project](https://github.com/taiki-e/pin-project) |
| `pin-project-lite` | `0.2.19` | `Apache-2.0 OR MIT` | [https://github.com/taiki-e/pin-project-lite](https://github.com/taiki-e/pin-project-lite) |
| `png` | `0.18.1` | `MIT OR Apache-2.0` | [https://github.com/image-rs/image-png](https://github.com/image-rs/image-png) |
| `pollster` | `0.4.0` | `Apache-2.0/MIT` | [https://github.com/zesterer/pollster](https://github.com/zesterer/pollster) |
| `polycool` | `0.4.0` | `MIT OR Apache-2.0` | [https://github.com/linebender/kurbo](https://github.com/linebender/kurbo) |
| `potential_utf` | `0.1.6` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `ppv-lite86` | `0.2.21` | `MIT OR Apache-2.0` | [https://github.com/cryptocorrosion/cryptocorrosion](https://github.com/cryptocorrosion/cryptocorrosion) |
| `presser` | `0.3.1` | `MIT OR Apache-2.0` | [https://github.com/EmbarkStudios/presser](https://github.com/EmbarkStudios/presser) |
| `proc-macro2` | `1.0.107` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/proc-macro2](https://github.com/dtolnay/proc-macro2) |
| `profiling` | `1.0.18` | `MIT OR Apache-2.0` | [https://github.com/aclysma/profiling](https://github.com/aclysma/profiling) |
| `profiling-procmacros` | `1.0.18` | `MIT OR Apache-2.0` | [https://github.com/aclysma/profiling](https://github.com/aclysma/profiling) |
| `psd` | `0.3.5` | `MIT/Apache-2.0` | [https://github.com/chinedufn/psd](https://github.com/chinedufn/psd) |
| `pxfm` | `0.2.2` | `BSD-3-Clause OR Apache-2.0` | [https://github.com/awxkee/pxfm](https://github.com/awxkee/pxfm) |
| `qoi` | `0.4.1` | `MIT/Apache-2.0` | [https://github.com/aldanor/qoi-rust](https://github.com/aldanor/qoi-rust) |
| `quick-error` | `2.0.1` | `MIT/Apache-2.0` | [http://github.com/tailhook/quick-error](http://github.com/tailhook/quick-error) |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/quote](https://github.com/dtolnay/quote) |
| `rand` | `0.9.5` | `MIT OR Apache-2.0` | [https://github.com/rust-random/rand](https://github.com/rust-random/rand) |
| `rand_chacha` | `0.9.0` | `MIT OR Apache-2.0` | [https://github.com/rust-random/rand](https://github.com/rust-random/rand) |
| `rand_core` | `0.9.5` | `MIT OR Apache-2.0` | [https://github.com/rust-random/rand](https://github.com/rust-random/rand) |
| `range-alloc` | `0.1.5` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/range-alloc](https://github.com/gfx-rs/range-alloc) |
| `rav1d` | `1.1.0` | `BSD-2-Clause` | [https://github.com/memorysafety/rav1d](https://github.com/memorysafety/rav1d) |
| `raw-cpuid` | `11.6.0` | `MIT` | [https://github.com/gz/rust-cpuid](https://github.com/gz/rust-cpuid) |
| `raw-window-handle` | `0.6.2` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/rust-windowing/raw-window-handle](https://github.com/rust-windowing/raw-window-handle) |
| `rayon` | `1.12.0` | `MIT OR Apache-2.0` | [https://github.com/rayon-rs/rayon](https://github.com/rayon-rs/rayon) |
| `rayon-core` | `1.13.0` | `MIT OR Apache-2.0` | [https://github.com/rayon-rs/rayon](https://github.com/rayon-rs/rayon) |
| `read-fonts` | `0.41.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `read-fonts` | `0.47.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `ref-cast` | `1.0.27` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/ref-cast](https://github.com/dtolnay/ref-cast) |
| `ref-cast-impl` | `1.0.27` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/ref-cast](https://github.com/dtolnay/ref-cast) |
| `regex` | `1.13.2` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/regex](https://github.com/rust-lang/regex) |
| `regex-automata` | `0.4.19` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/regex](https://github.com/rust-lang/regex) |
| `regex-syntax` | `0.8.12` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/regex](https://github.com/rust-lang/regex) |
| `renderdoc-sys` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/ebkalderon/renderdoc-rs](https://github.com/ebkalderon/renderdoc-rs) |
| `resvg` | `0.49.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/resvg](https://github.com/linebender/resvg) |
| `resvg` | `0.51.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/resvg](https://github.com/linebender/resvg) |
| `rgb` | `0.8.53` | `MIT` | [https://github.com/kornelski/rust-rgb](https://github.com/kornelski/rust-rgb) |
| `ring` | `0.17.14` | `Apache-2.0 AND ISC` | [https://github.com/briansmith/ring](https://github.com/briansmith/ring) |
| `roxmltree` | `0.21.3` | `MIT OR Apache-2.0` | [https://github.com/RazrFalcon/roxmltree](https://github.com/RazrFalcon/roxmltree) |
| `rustc-demangle` | `0.1.28` | `MIT/Apache-2.0` | [https://github.com/rust-lang/rustc-demangle](https://github.com/rust-lang/rustc-demangle) |
| `rustc-hash` | `1.1.0` | `Apache-2.0/MIT` | [https://github.com/rust-lang-nursery/rustc-hash](https://github.com/rust-lang-nursery/rustc-hash) |
| `rustc-hash` | `2.1.5` | `Apache-2.0 OR MIT` | [https://github.com/rust-lang/rustc-hash](https://github.com/rust-lang/rustc-hash) |
| `rustc_version` | `0.4.1` | `MIT OR Apache-2.0` | [https://github.com/djc/rustc-version-rs](https://github.com/djc/rustc-version-rs) |
| `rustls` | `0.23.49` | `Apache-2.0 OR ISC OR MIT` | [https://github.com/rustls/rustls](https://github.com/rustls/rustls) |
| `rustls-pki-types` | `1.16.0` | `MIT OR Apache-2.0` | [https://github.com/rustls/pki-types](https://github.com/rustls/pki-types) |
| `rustls-platform-verifier` | `0.7.1` | `MIT OR Apache-2.0` | [https://github.com/rustls/rustls-platform-verifier](https://github.com/rustls/rustls-platform-verifier) |
| `rustls-webpki` | `0.103.17` | `ISC` | [https://github.com/rustls/webpki](https://github.com/rustls/webpki) |
| `rustversion` | `1.0.23` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/rustversion](https://github.com/dtolnay/rustversion) |
| `ryu` | `1.0.23` | `Apache-2.0 OR BSL-1.0` | [https://github.com/dtolnay/ryu](https://github.com/dtolnay/ryu) |
| `schemars` | `1.2.3` | `MIT` | [https://github.com/GREsau/schemars](https://github.com/GREsau/schemars) |
| `schemars_derive` | `1.2.3` | `MIT` | [https://github.com/GREsau/schemars](https://github.com/GREsau/schemars) |
| `scopeguard` | `1.2.0` | `MIT OR Apache-2.0` | [https://github.com/bluss/scopeguard](https://github.com/bluss/scopeguard) |
| `seahash` | `4.1.0` | `MIT` | [https://gitlab.redox-os.org/redox-os/seahash](https://gitlab.redox-os.org/redox-os/seahash) |
| `self_cell` | `1.3.0` | `Apache-2.0 OR GPL-2.0-only` | [https://github.com/Voultapher/self_cell](https://github.com/Voultapher/self_cell) |
| `semver` | `1.0.28` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/semver](https://github.com/dtolnay/semver) |
| `serde` | `1.0.230` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_core` | `1.0.230` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_derive` | `1.0.230` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_derive_internals` | `0.30.0` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/json](https://github.com/serde-rs/json) |
| `serde_spanned` | `1.1.3` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `serde_urlencoded` | `0.7.1` | `MIT/Apache-2.0` | [https://github.com/nox/serde_urlencoded](https://github.com/nox/serde_urlencoded) |
| `sha1_smol` | `1.0.1` | `BSD-3-Clause` | [https://github.com/mitsuhiko/sha1-smol](https://github.com/mitsuhiko/sha1-smol) |
| `sha2` | `0.11.3` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/hashes](https://github.com/RustCrypto/hashes) |
| `shlex` | `2.0.1` | `MIT OR Apache-2.0` | [https://github.com/comex/rust-shlex](https://github.com/comex/rust-shlex) |
| `simd-adler32` | `0.3.10` | `MIT` | [https://github.com/mcountryman/simd-adler32](https://github.com/mcountryman/simd-adler32) |
| `simplecss` | `0.2.2` | `Apache-2.0 OR MIT` | [https://github.com/linebender/simplecss](https://github.com/linebender/simplecss) |
| `siphasher` | `1.0.5` | `MIT OR Apache-2.0` | [https://github.com/jedisct1/rust-siphash](https://github.com/jedisct1/rust-siphash) |
| `skrifa` | `0.44.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `skrifa` | `0.50.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `slab` | `0.4.12` | `MIT` | [https://github.com/tokio-rs/slab](https://github.com/tokio-rs/slab) |
| `slotmap` | `1.1.1` | `Zlib` | [https://github.com/orlp/slotmap](https://github.com/orlp/slotmap) |
| `smallvec` | `1.16.6` | `MIT OR Apache-2.0` | [https://github.com/smallvec/smallvec](https://github.com/smallvec/smallvec) |
| `smol_str` | `0.3.7` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/rust-analyzer/tree/master/lib/smol_str](https://github.com/rust-lang/rust-analyzer/tree/master/lib/smol_str) |
| `spin` | `0.10.1` | `MIT` | [https://github.com/mvdnes/spin-rs.git](https://github.com/mvdnes/spin-rs.git) |
| `spin` | `0.9.9` | `MIT` | [https://github.com/mvdnes/spin-rs.git](https://github.com/mvdnes/spin-rs.git) |
| `spirv` | `0.4.0+sdk-1.4.341.0` | `Apache-2.0` | [https://github.com/gfx-rs/rspirv](https://github.com/gfx-rs/rspirv) |
| `stable_deref_trait` | `1.2.1` | `MIT OR Apache-2.0` | [https://github.com/storyyeller/stable_deref_trait](https://github.com/storyyeller/stable_deref_trait) |
| `static_assertions` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/nvzqz/static-assertions-rs](https://github.com/nvzqz/static-assertions-rs) |
| `strict-num` | `0.1.1` | `MIT` | [https://github.com/RazrFalcon/strict-num](https://github.com/RazrFalcon/strict-num) |
| `strum` | `0.26.3` | `MIT` | [https://github.com/Peternator7/strum](https://github.com/Peternator7/strum) |
| `strum` | `0.28.0` | `MIT` | [https://github.com/Peternator7/strum](https://github.com/Peternator7/strum) |
| `strum_macros` | `0.26.4` | `MIT` | [https://github.com/Peternator7/strum](https://github.com/Peternator7/strum) |
| `strum_macros` | `0.28.0` | `MIT` | [https://github.com/Peternator7/strum](https://github.com/Peternator7/strum) |
| `subtle` | `2.6.1` | `BSD-3-Clause` | [https://github.com/dalek-cryptography/subtle](https://github.com/dalek-cryptography/subtle) |
| `svg_fmt` | `0.4.5` | `MIT/Apache-2.0` | [https://github.com/nical/rust_debug](https://github.com/nical/rust_debug) |
| `svgtypes` | `0.16.2` | `Apache-2.0 OR MIT` | [https://github.com/linebender/svgtypes](https://github.com/linebender/svgtypes) |
| `syn` | `2.0.119` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/syn](https://github.com/dtolnay/syn) |
| `syn` | `3.0.10` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/syn](https://github.com/dtolnay/syn) |
| `synstructure` | `0.14.0` | `MIT` | [https://github.com/mystor/synstructure](https://github.com/mystor/synstructure) |
| `sys-locale` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/1Password/sys-locale](https://github.com/1Password/sys-locale) |
| `taffy` | `0.16.1` | `MIT` | [https://github.com/DioxusLabs/taffy](https://github.com/DioxusLabs/taffy) |
| `target-features` | `0.1.6` | `MIT OR Apache-2.0` | [https://github.com/calebzulawski/target-features](https://github.com/calebzulawski/target-features) |
| `thiserror` | `1.0.69` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/thiserror](https://github.com/dtolnay/thiserror) |
| `thiserror` | `2.0.21` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/thiserror](https://github.com/dtolnay/thiserror) |
| `thiserror-impl` | `1.0.69` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/thiserror](https://github.com/dtolnay/thiserror) |
| `thiserror-impl` | `2.0.21` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/thiserror](https://github.com/dtolnay/thiserror) |
| `tiff` | `0.11.3` | `MIT` | [https://github.com/image-rs/image-tiff](https://github.com/image-rs/image-tiff) |
| `tiny-skia` | `0.12.0` | `BSD-3-Clause` | [https://github.com/linebender/tiny-skia](https://github.com/linebender/tiny-skia) |
| `tiny-skia-path` | `0.12.0` | `BSD-3-Clause` | [https://github.com/linebender/tiny-skia/tree/master/path](https://github.com/linebender/tiny-skia/tree/master/path) |
| `tinystr` | `0.8.5` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `tinyvec` | `1.13.3` | `Zlib OR Apache-2.0 OR MIT` | [https://github.com/Lokathor/tinyvec](https://github.com/Lokathor/tinyvec) |
| `to_method` | `1.1.0` | `CC0-1.0` | [https://github.com/whentze/to_method](https://github.com/whentze/to_method) |
| `toml` | `1.2.3+spec-1.1.0` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `toml_datetime` | `1.1.3+spec-1.1.0` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `toml_parser` | `1.1.7+spec-1.1.0` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `toml_writer` | `1.2.0+spec-1.1.0` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `tracing` | `0.1.45` | `MIT` | [https://github.com/tokio-rs/tracing](https://github.com/tokio-rs/tracing) |
| `tracing-core` | `0.1.37` | `MIT` | [https://github.com/tokio-rs/tracing](https://github.com/tokio-rs/tracing) |
| `trash` | `5.4.2` | `MIT` | [https://github.com/Byron/trash-rs](https://github.com/Byron/trash-rs) |
| `ttf-parser` | `0.25.1` | `MIT OR Apache-2.0` | [https://github.com/harfbuzz/ttf-parser](https://github.com/harfbuzz/ttf-parser) |
| `type-map` | `0.5.1` | `MIT/Apache-2.0` | [https://github.com/kardeiz/type-map](https://github.com/kardeiz/type-map) |
| `typed-path` | `0.13.0` | `MIT OR Apache-2.0` | [https://github.com/chipsenkbeil/typed-path](https://github.com/chipsenkbeil/typed-path) |
| `typenum` | `1.20.1` | `MIT OR Apache-2.0` | [https://github.com/paholg/typenum](https://github.com/paholg/typenum) |
| `unic-langid` | `0.9.6` | `MIT OR Apache-2.0` | [https://github.com/zbraniecki/unic-locale](https://github.com/zbraniecki/unic-locale) |
| `unic-langid-impl` | `0.9.6` | `MIT OR Apache-2.0` | [https://github.com/zbraniecki/unic-locale](https://github.com/zbraniecki/unic-locale) |
| `unicode-bidi` | `0.3.18` | `MIT OR Apache-2.0` | [https://github.com/servo/unicode-bidi](https://github.com/servo/unicode-bidi) |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | [https://github.com/dtolnay/unicode-ident](https://github.com/dtolnay/unicode-ident) |
| `unicode-script` | `0.5.9` | `MIT OR Apache-2.0` | [https://github.com/unicode-rs/unicode-script](https://github.com/unicode-rs/unicode-script) |
| `unicode-segmentation` | `1.14.0` | `MIT OR Apache-2.0` | [https://github.com/unicode-rs/unicode-segmentation](https://github.com/unicode-rs/unicode-segmentation) |
| `unicode-vo` | `0.1.0` | `MIT/Apache-2.0` | [https://github.com/RazrFalcon/unicode-vo](https://github.com/RazrFalcon/unicode-vo) |
| `unicode-width` | `0.2.3` | `MIT OR Apache-2.0` | [https://github.com/unicode-rs/unicode-width](https://github.com/unicode-rs/unicode-width) |
| `untrusted` | `0.9.0` | `ISC` | [https://github.com/briansmith/untrusted](https://github.com/briansmith/untrusted) |
| `ureq` | `3.6.0` | `MIT OR Apache-2.0` | [https://github.com/algesten/ureq](https://github.com/algesten/ureq) |
| `ureq-proto` | `0.7.2` | `MIT OR Apache-2.0` | [https://github.com/algesten/ureq-proto](https://github.com/algesten/ureq-proto) |
| `url` | `2.5.9` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url](https://github.com/servo/rust-url) |
| `usvg` | `0.49.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/resvg](https://github.com/linebender/resvg) |
| `usvg` | `0.51.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/resvg](https://github.com/linebender/resvg) |
| `utf8-zero` | `0.8.1` | `MIT OR Apache-2.0` | [https://github.com/algesten/utf8-zero](https://github.com/algesten/utf8-zero) |
| `utf8_iter` | `1.1.0` | `Apache-2.0 OR MIT` | [https://github.com/hsivonen/utf8_iter](https://github.com/hsivonen/utf8_iter) |
| `utf_types` | `1.0.0` | `Apache-2.0 OR MIT` | [https://github.com/hsivonen/utf_types](https://github.com/hsivonen/utf_types) |
| `uuid` | `1.29.3` | `Apache-2.0 OR MIT` | [https://github.com/uuid-rs/uuid](https://github.com/uuid-rs/uuid) |
| `version_check` | `0.9.5` | `MIT/Apache-2.0` | [https://github.com/SergioBenitez/version_check](https://github.com/SergioBenitez/version_check) |
| `vswhom` | `0.1.0` | `MIT` | [https://github.com/nabijaczleweli/vswhom.rs](https://github.com/nabijaczleweli/vswhom.rs) |
| `vswhom-sys` | `0.1.3` | `MIT` | [https://github.com/nabijaczleweli/vswhom-sys.rs](https://github.com/nabijaczleweli/vswhom-sys.rs) |
| `waker-fn` | `1.2.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/waker-fn](https://github.com/smol-rs/waker-fn) |
| `web-time` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/daxpedda/web-time](https://github.com/daxpedda/web-time) |
| `webpki-roots` | `1.0.12` | `CDLA-Permissive-2.0` | [https://github.com/rustls/webpki-roots](https://github.com/rustls/webpki-roots) |
| `weezl` | `0.1.12` | `MIT OR Apache-2.0` | [https://github.com/image-rs/weezl](https://github.com/image-rs/weezl) |
| `wgpu` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-core` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-core-deps-windows` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-hal` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-naga-bridge` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-sync` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-types` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `which` | `8.0.7` | `MIT` | [https://github.com/harryfei/which-rs.git](https://github.com/harryfei/which-rs.git) |
| `windows` | `0.62.2` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-collections` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-core` | `0.62.2` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-future` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-implement` | `0.60.2` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-interface` | `0.59.3` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-link` | `0.101.0` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-link` | `0.2.1` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-numerics` | `0.3.1` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-registry` | `0.6.1` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-result` | `0.4.1` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-strings` | `0.5.1` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-sys` | `0.101.0` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-threading` | `0.2.1` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `winnow` | `1.0.5` | `MIT` | [https://github.com/winnow-rs/winnow](https://github.com/winnow-rs/winnow) |
| `winreg` | `0.56.0` | `MIT` | [https://github.com/gentoo90/winreg-rs](https://github.com/gentoo90/winreg-rs) |
| `writeable` | `0.6.4` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `xml-rs` | `0.8.29` | `MIT` | [https://github.com/kornelski/xml-rs](https://github.com/kornelski/xml-rs) |
| `xmlwriter` | `0.1.0` | `MIT` | [https://github.com/RazrFalcon/xmlwriter](https://github.com/RazrFalcon/xmlwriter) |
| `yoke` | `0.8.4` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `yoke-derive` | `0.8.4` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `yuv` | `0.8.23` | `BSD-3-Clause OR Apache-2.0` | [https://github.com/awxkee/yuvutils-rs](https://github.com/awxkee/yuvutils-rs) |
| `zerocopy` | `0.7.35` | `BSD-2-Clause OR Apache-2.0 OR MIT` | [https://github.com/google/zerocopy](https://github.com/google/zerocopy) |
| `zerocopy` | `0.8.66` | `BSD-2-Clause OR Apache-2.0 OR MIT` | [https://github.com/google/zerocopy](https://github.com/google/zerocopy) |
| `zerocopy-derive` | `0.7.35` | `BSD-2-Clause OR Apache-2.0 OR MIT` | [https://github.com/google/zerocopy](https://github.com/google/zerocopy) |
| `zerocopy-derive` | `0.8.66` | `BSD-2-Clause OR Apache-2.0 OR MIT` | [https://github.com/google/zerocopy](https://github.com/google/zerocopy) |
| `zerofrom` | `0.1.8` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zerofrom-derive` | `0.1.8` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zeroize` | `1.9.2` | `Apache-2.0 OR MIT` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `zeroize_derive` | `1.5.0` | `Apache-2.0 OR MIT` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `zerotrie` | `0.2.5` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zerovec` | `0.11.9` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zerovec-derive` | `0.11.7` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zip` | `9.10.0` | `MIT` | [https://github.com/zip-rs/zip2](https://github.com/zip-rs/zip2) |
| `zlib-rs` | `0.6.10` | `Zlib` | [https://github.com/trifectatechfoundation/zlib-rs](https://github.com/trifectatechfoundation/zlib-rs) |
| `zmij` | `1.0.23` | `MIT` | [https://github.com/dtolnay/zmij](https://github.com/dtolnay/zmij) |
| `zune-core` | `0.5.5` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/etemesi254/zune-image](https://github.com/etemesi254/zune-image) |
| `zune-inflate` | `0.2.55` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/etemesi254/zune-image/tree/dev/crates/zune-inflate](https://github.com/etemesi254/zune-image/tree/dev/crates/zune-inflate) |
| `zune-jpeg` | `0.5.17` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg](https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg) |

## Complete Linux x64 Third-Party Crate Inventory (532 Crates)

| Crate | Version | SPDX License | Repository / Homepage |
|:---|:---|:---|:---|
| `accesskit` | `0.24.1` | `MIT OR Apache-2.0` | [https://github.com/AccessKit/accesskit](https://github.com/AccessKit/accesskit) |
| `accesskit_atspi_common` | `0.19.1` | `MIT OR Apache-2.0` | [https://github.com/AccessKit/accesskit](https://github.com/AccessKit/accesskit) |
| `accesskit_consumer` | `0.38.0` | `MIT OR Apache-2.0` | [https://github.com/AccessKit/accesskit](https://github.com/AccessKit/accesskit) |
| `accesskit_unix` | `0.22.1` | `MIT OR Apache-2.0` | [https://github.com/AccessKit/accesskit](https://github.com/AccessKit/accesskit) |
| `addr2line` | `0.27.1` | `Apache-2.0 OR MIT` | [https://github.com/gimli-rs/addr2line](https://github.com/gimli-rs/addr2line) |
| `adler2` | `2.0.1` | `0BSD OR MIT OR Apache-2.0` | [https://github.com/oyvindln/adler2](https://github.com/oyvindln/adler2) |
| `aes` | `0.9.4` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/block-ciphers](https://github.com/RustCrypto/block-ciphers) |
| `ahash` | `0.8.17` | `MIT OR Apache-2.0` | [https://github.com/tkaitchuck/ahash](https://github.com/tkaitchuck/ahash) |
| `aho-corasick` | `1.1.5` | `Unlicense OR MIT` | [https://github.com/BurntSushi/aho-corasick](https://github.com/BurntSushi/aho-corasick) |
| `alloc-no-stdlib` | `2.0.4` | `BSD-3-Clause` | [https://github.com/dropbox/rust-alloc-no-stdlib](https://github.com/dropbox/rust-alloc-no-stdlib) |
| `alloc-stdlib` | `0.2.4` | `BSD-3-Clause` | [https://github.com/dropbox/rust-alloc-no-stdlib](https://github.com/dropbox/rust-alloc-no-stdlib) |
| `allocator-api2` | `0.2.22` | `MIT OR Apache-2.0` | [https://github.com/zakarumych/allocator-api2](https://github.com/zakarumych/allocator-api2) |
| `anyhow` | `1.0.105` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/anyhow](https://github.com/dtolnay/anyhow) |
| `arrayref` | `0.3.9` | `BSD-2-Clause` | [https://github.com/droundy/arrayref](https://github.com/droundy/arrayref) |
| `arrayvec` | `0.7.9` | `MIT OR Apache-2.0` | [https://github.com/bluss/arrayvec](https://github.com/bluss/arrayvec) |
| `as-raw-xcb-connection` | `1.0.1` | `MIT OR Apache-2.0` | [https://github.com/psychon/as-raw-xcb-connection](https://github.com/psychon/as-raw-xcb-connection) |
| `ash` | `0.38.0+1.3.281` | `MIT OR Apache-2.0` | [https://github.com/ash-rs/ash](https://github.com/ash-rs/ash) |
| `ashpd` | `0.13.13` | `MIT` | [https://github.com/bilelmoussaoui/ashpd](https://github.com/bilelmoussaoui/ashpd) |
| `ashpd` | `0.14.3` | `MIT` | [https://github.com/bilelmoussaoui/ashpd](https://github.com/bilelmoussaoui/ashpd) |
| `assert_matches` | `1.5.0` | `MIT/Apache-2.0` | [https://github.com/murarth/assert_matches](https://github.com/murarth/assert_matches) |
| `async-broadcast` | `0.7.2` | `MIT OR Apache-2.0` | [https://github.com/smol-rs/async-broadcast](https://github.com/smol-rs/async-broadcast) |
| `async-channel` | `2.5.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-channel](https://github.com/smol-rs/async-channel) |
| `async-executor` | `1.14.1` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-executor](https://github.com/smol-rs/async-executor) |
| `async-fs` | `2.3.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-fs](https://github.com/smol-rs/async-fs) |
| `async-io` | `2.6.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-io](https://github.com/smol-rs/async-io) |
| `async-lock` | `3.5.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-lock](https://github.com/smol-rs/async-lock) |
| `async-net` | `2.0.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-net](https://github.com/smol-rs/async-net) |
| `async-process` | `2.6.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-process](https://github.com/smol-rs/async-process) |
| `async-recursion` | `1.2.0` | `MIT OR Apache-2.0` | [https://github.com/dcchut/async-recursion](https://github.com/dcchut/async-recursion) |
| `async-signal` | `0.2.15` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-signal](https://github.com/smol-rs/async-signal) |
| `async-task` | `4.8.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/async-task](https://github.com/smol-rs/async-task) |
| `async-trait` | `0.1.92` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/async-trait](https://github.com/dtolnay/async-trait) |
| `atomic-waker` | `1.1.2` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/atomic-waker](https://github.com/smol-rs/atomic-waker) |
| `atomig` | `0.4.3` | `MIT/Apache-2.0` | [https://github.com/LukasKalbertodt/atomig/](https://github.com/LukasKalbertodt/atomig/) |
| `atomig-macro` | `0.4.0` | `MIT/Apache-2.0` | [https://github.com/LukasKalbertodt/atomig/](https://github.com/LukasKalbertodt/atomig/) |
| `atspi` | `0.29.0` | `Apache-2.0 OR MIT` | [https://github.com/odilia-app/atspi](https://github.com/odilia-app/atspi) |
| `atspi-common` | `0.13.0` | `Apache-2.0 OR MIT` | [https://github.com/odilia-app/atspi](https://github.com/odilia-app/atspi) |
| `atspi-proxies` | `0.13.0` | `Apache-2.0 OR MIT` | [https://github.com/odilia-app/atspi](https://github.com/odilia-app/atspi) |
| `autocfg` | `1.5.2` | `Apache-2.0 OR MIT` | [https://github.com/cuviper/autocfg](https://github.com/cuviper/autocfg) |
| `avif-decode` | `3.0.0` | `BSD-3-Clause` | [https://github.com/kornelski/avif-decode](https://github.com/kornelski/avif-decode) |
| `avif-parse` | `2.1.0` | `MPL-2.0` | [https://github.com/kornelski/avif-parse](https://github.com/kornelski/avif-parse) |
| `aws-lc-rs` | `1.20.0` | `ISC AND (Apache-2.0 OR ISC)` | [https://github.com/aws/aws-lc-rs](https://github.com/aws/aws-lc-rs) |
| `aws-lc-sys` | `0.48.0` | `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` | [https://github.com/aws/aws-lc-rs](https://github.com/aws/aws-lc-rs) |
| `backtrace` | `0.3.77` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/backtrace-rs](https://github.com/rust-lang/backtrace-rs) |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` | [https://github.com/marshallpierce/rust-base64](https://github.com/marshallpierce/rust-base64) |
| `bit-set` | `0.11.1` | `Apache-2.0 OR MIT` | [https://github.com/contain-rs/bit-vec](https://github.com/contain-rs/bit-vec) |
| `bit-vec` | `0.10.2` | `Apache-2.0 OR MIT` | [https://github.com/contain-rs/bit-vec](https://github.com/contain-rs/bit-vec) |
| `bit_field` | `0.10.4` | `MIT OR Apache-2.0` | [https://github.com/phil-opp/rust-bit-field](https://github.com/phil-opp/rust-bit-field) |
| `bitflags` | `2.13.2` | `MIT OR Apache-2.0` | [https://github.com/bitflags/bitflags](https://github.com/bitflags/bitflags) |
| `bitreader` | `0.3.11` | `MIT OR Apache-2.0` | [https://github.com/irauta/bitreader](https://github.com/irauta/bitreader) |
| `block-buffer` | `0.12.2` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `block-padding` | `0.4.2` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `blocking` | `1.7.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/blocking](https://github.com/smol-rs/blocking) |
| `brotli-decompressor` | `5.0.3` | `BSD-3-Clause/MIT` | [https://github.com/dropbox/rust-brotli-decompressor](https://github.com/dropbox/rust-brotli-decompressor) |
| `bytemuck` | `1.25.2` | `Zlib OR Apache-2.0 OR MIT` | [https://github.com/Lokathor/bytemuck](https://github.com/Lokathor/bytemuck) |
| `bytemuck_derive` | `1.12.1` | `Zlib OR Apache-2.0 OR MIT` | [https://github.com/Lokathor/bytemuck](https://github.com/Lokathor/bytemuck) |
| `byteorder` | `1.5.1` | `Unlicense OR MIT` | [https://github.com/BurntSushi/byteorder](https://github.com/BurntSushi/byteorder) |
| `byteorder-lite` | `0.1.0` | `Unlicense OR MIT` | [https://github.com/image-rs/byteorder-lite](https://github.com/image-rs/byteorder-lite) |
| `bytes` | `1.12.2` | `MIT` | [https://github.com/tokio-rs/bytes](https://github.com/tokio-rs/bytes) |
| `calloop` | `0.14.5` | `MIT` | [https://github.com/Smithay/calloop](https://github.com/Smithay/calloop) |
| `calloop-wayland-source` | `0.4.2` | `MIT` | [https://github.com/smithay/calloop-wayland-source](https://github.com/smithay/calloop-wayland-source) |
| `cbc` | `0.2.1` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/block-modes](https://github.com/RustCrypto/block-modes) |
| `cc` | `1.14.0` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/cc-rs](https://github.com/rust-lang/cc-rs) |
| `cfg-if` | `1.0.5` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/cfg-if](https://github.com/rust-lang/cfg-if) |
| `cfg_aliases` | `0.2.2` | `MIT` | [https://github.com/katharostech/cfg_aliases](https://github.com/katharostech/cfg_aliases) |
| `cipher` | `0.5.2` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/traits](https://github.com/RustCrypto/traits) |
| `cmake` | `0.1.58` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/cmake-rs](https://github.com/rust-lang/cmake-rs) |
| `cmov` | `0.5.4` | `Apache-2.0 OR MIT` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `codespan-reporting` | `0.13.1` | `Apache-2.0` | [https://github.com/brendanzab/codespan](https://github.com/brendanzab/codespan) |
| `color_quant` | `1.1.0` | `MIT` | [https://github.com/image-rs/color_quant.git](https://github.com/image-rs/color_quant.git) |
| `concurrent-queue` | `2.5.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/concurrent-queue](https://github.com/smol-rs/concurrent-queue) |
| `const-oid` | `0.10.3` | `Apache-2.0 OR MIT` | [https://github.com/RustCrypto/formats](https://github.com/RustCrypto/formats) |
| `const-random` | `0.1.20` | `MIT OR Apache-2.0` | [https://github.com/tkaitchuck/constrandom](https://github.com/tkaitchuck/constrandom) |
| `const-random-macro` | `0.1.18` | `MIT OR Apache-2.0` | [https://github.com/tkaitchuck/constrandom](https://github.com/tkaitchuck/constrandom) |
| `constant_time_eq` | `0.6.2` | `CC0-1.0 OR MIT-0 OR Apache-2.0` | [https://codeberg.org/cesarb/constant_time_eq](https://codeberg.org/cesarb/constant_time_eq) |
| `convert_case` | `0.10.0` | `MIT` | [https://github.com/rutrum/convert-case](https://github.com/rutrum/convert-case) |
| `core_detect` | `1.0.0` | `MIT/Apache-2.0` | [https://github.com/thomcc/core_detect](https://github.com/thomcc/core_detect) |
| `core_maths` | `0.1.1` | `MIT` | [https://github.com/robertbastian/core_maths](https://github.com/robertbastian/core_maths) |
| `cosmic-text` | `0.19.0` | `MIT OR Apache-2.0` | [https://github.com/pop-os/cosmic-text](https://github.com/pop-os/cosmic-text) |
| `cpubits` | `0.1.1` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `cpufeatures` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `crc32fast` | `1.5.6` | `MIT OR Apache-2.0` | [https://github.com/srijs/rust-crc32fast](https://github.com/srijs/rust-crc32fast) |
| `crossbeam-deque` | `0.8.8` | `MIT OR Apache-2.0` | [https://github.com/crossbeam-rs/crossbeam](https://github.com/crossbeam-rs/crossbeam) |
| `crossbeam-epoch` | `0.9.21` | `MIT OR Apache-2.0` | [https://github.com/crossbeam-rs/crossbeam](https://github.com/crossbeam-rs/crossbeam) |
| `crossbeam-utils` | `0.8.23` | `MIT OR Apache-2.0` | [https://github.com/crossbeam-rs/crossbeam](https://github.com/crossbeam-rs/crossbeam) |
| `crunchy` | `0.2.4` | `MIT` | [https://github.com/eira-fransham/crunchy](https://github.com/eira-fransham/crunchy) |
| `crypto-common` | `0.2.2` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/traits](https://github.com/RustCrypto/traits) |
| `ctutils` | `0.4.9` | `Apache-2.0 OR MIT` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `data-url` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url](https://github.com/servo/rust-url) |
| `derive_more` | `2.1.1` | `MIT` | [https://github.com/JelteF/derive_more](https://github.com/JelteF/derive_more) |
| `derive_more-impl` | `2.1.1` | `MIT` | [https://github.com/JelteF/derive_more](https://github.com/JelteF/derive_more) |
| `digest` | `0.11.3` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/traits](https://github.com/RustCrypto/traits) |
| `dirs` | `6.0.0` | `MIT OR Apache-2.0` | [https://github.com/soc/dirs-rs](https://github.com/soc/dirs-rs) |
| `dirs-sys` | `0.5.0` | `MIT OR Apache-2.0` | [https://github.com/dirs-dev/dirs-sys-rs](https://github.com/dirs-dev/dirs-sys-rs) |
| `displaydoc` | `0.2.7` | `MIT OR Apache-2.0` | [https://github.com/yaahc/displaydoc](https://github.com/yaahc/displaydoc) |
| `dlib` | `0.5.3` | `MIT` | [https://github.com/elinorbgr/dlib](https://github.com/elinorbgr/dlib) |
| `document-features` | `0.2.12` | `MIT OR Apache-2.0` | [https://github.com/slint-ui/document-features](https://github.com/slint-ui/document-features) |
| `downcast-rs` | `1.2.1` | `MIT/Apache-2.0` | [https://github.com/marcianx/downcast-rs](https://github.com/marcianx/downcast-rs) |
| `dunce` | `1.0.5` | `CC0-1.0 OR MIT-0 OR Apache-2.0` | [https://gitlab.com/kornelski/dunce](https://gitlab.com/kornelski/dunce) |
| `dyn-clone` | `1.0.20` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/dyn-clone](https://github.com/dtolnay/dyn-clone) |
| `either` | `1.19.0` | `MIT OR Apache-2.0` | [https://github.com/rayon-rs/either](https://github.com/rayon-rs/either) |
| `embed-resource` | `3.0.12` | `MIT` | [https://github.com/nabijaczleweli/rust-embed-resource](https://github.com/nabijaczleweli/rust-embed-resource) |
| `encoding_rs` | `0.8.44` | `(Apache-2.0 OR MIT) AND BSD-3-Clause` | [https://github.com/hsivonen/encoding_rs](https://github.com/hsivonen/encoding_rs) |
| `endi` | `1.1.1` | `MIT` | [https://github.com/zeenix/endi](https://github.com/zeenix/endi) |
| `enumflags2` | `0.7.12` | `MIT OR Apache-2.0` | [https://github.com/meithecatte/enumflags2](https://github.com/meithecatte/enumflags2) |
| `enumflags2_derive` | `0.7.12` | `MIT OR Apache-2.0` | [https://github.com/meithecatte/enumflags2](https://github.com/meithecatte/enumflags2) |
| `enumn` | `0.1.14` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/enumn](https://github.com/dtolnay/enumn) |
| `equivalent` | `1.0.3` | `Apache-2.0 OR MIT` | [https://github.com/indexmap-rs/equivalent](https://github.com/indexmap-rs/equivalent) |
| `errno` | `0.3.15` | `MIT OR Apache-2.0` | [https://github.com/lambda-fairy/rust-errno](https://github.com/lambda-fairy/rust-errno) |
| `etagere` | `0.2.15` | `MIT/Apache-2.0` | [https://github.com/nical/etagere](https://github.com/nical/etagere) |
| `euclid` | `0.22.14` | `MIT OR Apache-2.0` | [https://github.com/servo/euclid](https://github.com/servo/euclid) |
| `event-listener` | `5.4.2` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/event-listener](https://github.com/smol-rs/event-listener) |
| `event-listener-strategy` | `0.5.4` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/event-listener-strategy](https://github.com/smol-rs/event-listener-strategy) |
| `exr` | `1.74.3` | `BSD-3-Clause` | [https://github.com/johannesvollmer/exrs](https://github.com/johannesvollmer/exrs) |
| `fallible_collections` | `0.5.2` | `MIT OR Apache-2.0` | [https://github.com/vcombey/fallible_collections.git](https://github.com/vcombey/fallible_collections.git) |
| `fastrand` | `2.5.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/fastrand](https://github.com/smol-rs/fastrand) |
| `fax` | `0.2.7` | `MIT` | [https://github.com/pdf-rs/fax](https://github.com/pdf-rs/fax) |
| `fdeflate` | `0.3.7` | `MIT OR Apache-2.0` | [https://github.com/image-rs/fdeflate](https://github.com/image-rs/fdeflate) |
| `fearless_simd` | `1.3.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/fearless_simd](https://github.com/linebender/fearless_simd) |
| `filedescriptor` | `0.8.3` | `MIT` | [https://github.com/wezterm/wezterm](https://github.com/wezterm/wezterm) |
| `filtra` | `0.1.1` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/filtra](https://github.com/LaurenzV/filtra) |
| `filtra_core` | `0.1.1` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/filtra](https://github.com/LaurenzV/filtra) |
| `filtra_kernels` | `0.1.1` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/filtra](https://github.com/LaurenzV/filtra) |
| `filtra_types` | `0.1.1` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/filtra](https://github.com/LaurenzV/filtra) |
| `find-msvc-tools` | `0.1.18` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/cc-rs](https://github.com/rust-lang/cc-rs) |
| `flate2` | `1.1.11` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/flate2-rs](https://github.com/rust-lang/flate2-rs) |
| `flexi_logger` | `0.32.1` | `MIT OR Apache-2.0` | [https://github.com/emabee/flexi_logger](https://github.com/emabee/flexi_logger) |
| `float-cmp` | `0.9.0` | `MIT` | [https://github.com/mikedilger/float-cmp](https://github.com/mikedilger/float-cmp) |
| `float-ord` | `0.3.2` | `MIT / Apache-2.0` | [https://github.com/notriddle/rust-float-ord](https://github.com/notriddle/rust-float-ord) |
| `fluent-bundle` | `0.16.0` | `Apache-2.0 OR MIT` | [https://github.com/projectfluent/fluent-rs](https://github.com/projectfluent/fluent-rs) |
| `fluent-langneg` | `0.13.1` | `Apache-2.0 OR MIT` | [https://github.com/projectfluent/fluent-langneg-rs](https://github.com/projectfluent/fluent-langneg-rs) |
| `fluent-syntax` | `0.12.0` | `Apache-2.0 OR MIT` | [https://github.com/projectfluent/fluent-rs](https://github.com/projectfluent/fluent-rs) |
| `flume` | `0.12.0` | `Apache-2.0/MIT` | [https://github.com/zesterer/flume](https://github.com/zesterer/flume) |
| `foldhash` | `0.2.0` | `Zlib` | [https://github.com/orlp/foldhash](https://github.com/orlp/foldhash) |
| `font-types` | `0.11.3` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `font-types` | `0.12.7` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `fontconfig-parser` | `0.5.9` | `MIT` | [https://github.com/Riey/fontconfig-parser](https://github.com/Riey/fontconfig-parser) |
| `fontdb` | `0.23.0` | `MIT` | [https://github.com/RazrFalcon/fontdb](https://github.com/RazrFalcon/fontdb) |
| `fontdb` | `0.24.0` | `MIT` | [https://github.com/RazrFalcon/fontdb](https://github.com/RazrFalcon/fontdb) |
| `form_urlencoded` | `1.2.3` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url](https://github.com/servo/rust-url) |
| `freetype-sys` | `0.20.1` | `MIT` | [https://github.com/PistonDevelopers/freetype-sys.git](https://github.com/PistonDevelopers/freetype-sys.git) |
| `futures` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-channel` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-core` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-executor` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-io` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-lite` | `2.7.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/futures-lite](https://github.com/smol-rs/futures-lite) |
| `futures-macro` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-sink` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-task` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `futures-util` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) |
| `gethostname` | `1.1.0` | `Apache-2.0` | [https://codeberg.org/swsnr/gethostname.rs.git](https://codeberg.org/swsnr/gethostname.rs.git) |
| `getrandom` | `0.2.17` | `MIT OR Apache-2.0` | [https://github.com/rust-random/getrandom](https://github.com/rust-random/getrandom) |
| `getrandom` | `0.3.4` | `MIT OR Apache-2.0` | [https://github.com/rust-random/getrandom](https://github.com/rust-random/getrandom) |
| `getrandom` | `0.4.4` | `MIT OR Apache-2.0` | [https://github.com/rust-random/getrandom](https://github.com/rust-random/getrandom) |
| `gif` | `0.14.2` | `MIT OR Apache-2.0` | [https://github.com/image-rs/image-gif](https://github.com/image-rs/image-gif) |
| `gimli` | `0.34.1` | `MIT OR Apache-2.0` | [https://github.com/gimli-rs/gimli](https://github.com/gimli-rs/gimli) |
| `glow` | `0.18.0` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/grovesNL/glow](https://github.com/grovesNL/glow) |
| `gpu-allocator` | `0.28.0` | `MIT OR Apache-2.0` | [https://github.com/Traverse-Research/gpu-allocator](https://github.com/Traverse-Research/gpu-allocator) |
| `gpui` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui-macros` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_derive_refineable` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_http_client` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_platform` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_platform_linux` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_refineable` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_renderer_wgpu` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_scheduler` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_shared_string` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_sum_tree` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `gpui_util` | `0.3.0` | `Apache-2.0` | [https://github.com/zed-industries/gpui](https://github.com/zed-industries/gpui) |
| `half` | `2.7.1` | `MIT OR Apache-2.0` | [https://github.com/VoidStarKat/half-rs](https://github.com/VoidStarKat/half-rs) |
| `harfrust` | `0.12.0` | `MIT` | [https://github.com/harfbuzz/harfrust](https://github.com/harfbuzz/harfrust) |
| `harfrust` | `0.16.2` | `MIT` | [https://github.com/harfbuzz/harfrust](https://github.com/harfbuzz/harfrust) |
| `harfrust` | `0.5.2` | `MIT` | [https://github.com/harfbuzz/harfrust](https://github.com/harfbuzz/harfrust) |
| `hash32` | `0.3.1` | `MIT OR Apache-2.0` | [https://github.com/japaric/hash32](https://github.com/japaric/hash32) |
| `hashbrown` | `0.14.5` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/hashbrown](https://github.com/rust-lang/hashbrown) |
| `hashbrown` | `0.16.1` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/hashbrown](https://github.com/rust-lang/hashbrown) |
| `hashbrown` | `0.17.2` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/hashbrown](https://github.com/rust-lang/hashbrown) |
| `hayro-jpeg2000` | `0.6.0` | `Apache-2.0 OR MIT` | [https://github.com/LaurenzV/hayro](https://github.com/LaurenzV/hayro) |
| `heapless` | `0.9.4` | `MIT OR Apache-2.0` | [https://github.com/rust-embedded/heapless](https://github.com/rust-embedded/heapless) |
| `heck` | `0.5.0` | `MIT OR Apache-2.0` | [https://github.com/withoutboats/heck](https://github.com/withoutboats/heck) |
| `hex` | `0.4.3` | `MIT OR Apache-2.0` | [https://github.com/KokaKiwi/rust-hex](https://github.com/KokaKiwi/rust-hex) |
| `hkdf` | `0.13.0` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/KDFs/](https://github.com/RustCrypto/KDFs/) |
| `hmac` | `0.13.0` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/MACs](https://github.com/RustCrypto/MACs) |
| `http` | `1.6.0` | `MIT OR Apache-2.0` | [https://github.com/hyperium/http](https://github.com/hyperium/http) |
| `http-body` | `1.1.0` | `MIT` | [https://github.com/hyperium/http-body](https://github.com/hyperium/http-body) |
| `httparse` | `1.10.1` | `MIT OR Apache-2.0` | [https://github.com/seanmonstar/httparse](https://github.com/seanmonstar/httparse) |
| `hybrid-array` | `0.4.16` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/hybrid-array](https://github.com/RustCrypto/hybrid-array) |
| `icu_collections` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_locale_core` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_locale_fallback` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_locale_fallback_data` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_normalizer` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_normalizer_data` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_properties` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_properties_data` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_provider` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_segmenter` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `icu_segmenter_data` | `2.4.0` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `idna` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url/](https://github.com/servo/rust-url/) |
| `idna_adapter` | `1.2.2` | `Apache-2.0 OR MIT` | [https://github.com/hsivonen/idna_adapter](https://github.com/hsivonen/idna_adapter) |
| `image` | `0.25.10` | `MIT OR Apache-2.0` | [https://github.com/image-rs/image](https://github.com/image-rs/image) |
| `image-webp` | `0.2.5` | `MIT OR Apache-2.0` | [https://github.com/image-rs/image-webp](https://github.com/image-rs/image-webp) |
| `imagesize` | `0.15.0` | `MIT` | [https://github.com/Roughsketch/imagesize](https://github.com/Roughsketch/imagesize) |
| `imgref` | `1.12.3` | `CC0-1.0 OR Apache-2.0` | [https://github.com/kornelski/imgref](https://github.com/kornelski/imgref) |
| `indexmap` | `2.15.0` | `Apache-2.0 OR MIT` | [https://github.com/indexmap-rs/indexmap](https://github.com/indexmap-rs/indexmap) |
| `inout` | `0.2.6` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `intl-memoizer` | `0.5.3` | `Apache-2.0 OR MIT` | [https://github.com/projectfluent/fluent-rs](https://github.com/projectfluent/fluent-rs) |
| `intl_pluralrules` | `7.0.2` | `Apache-2.0/MIT` | [https://github.com/zbraniecki/pluralrules](https://github.com/zbraniecki/pluralrules) |
| `inventory` | `0.3.26` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/inventory](https://github.com/dtolnay/inventory) |
| `is-docker` | `0.2.0` | `MIT` | [https://github.com/TheLarkInn/is-docker](https://github.com/TheLarkInn/is-docker) |
| `is-wsl` | `0.4.0` | `MIT` | [https://github.com/TheLarkInn/is-wsl](https://github.com/TheLarkInn/is-wsl) |
| `itertools` | `0.14.0` | `MIT OR Apache-2.0` | [https://github.com/rust-itertools/itertools](https://github.com/rust-itertools/itertools) |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/itoa](https://github.com/dtolnay/itoa) |
| `jiff` | `0.2.46` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff` | `1.1.1` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff-core` | `0.1.8` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jiff-core` | `1.1.1` | `Unlicense OR MIT` | [https://github.com/BurntSushi/jiff](https://github.com/BurntSushi/jiff) |
| `jobserver` | `0.1.36` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/jobserver-rs](https://github.com/rust-lang/jobserver-rs) |
| `jxl-bitstream` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-coding` | `1.0.1` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-color` | `0.11.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-frame` | `0.13.3` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-grid` | `0.6.2` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-image` | `0.13.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-jbr` | `0.2.1` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-modular` | `0.11.3` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-oxide` | `0.12.6` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-oxide-common` | `1.0.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-render` | `0.12.4` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-threadpool` | `1.0.0` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `jxl-vardct` | `0.11.1` | `MIT OR Apache-2.0` | [https://github.com/tirr-c/jxl-oxide.git](https://github.com/tirr-c/jxl-oxide.git) |
| `kamadak-exif` | `0.6.2` | `BSD-2-Clause` | [https://github.com/kamadak/exif-rs](https://github.com/kamadak/exif-rs) |
| `khronos-egl` | `6.0.0` | `MIT/Apache-2.0` | [https://github.com/timothee-haudebourg/khronos-egl](https://github.com/timothee-haudebourg/khronos-egl) |
| `kurbo` | `0.13.1` | `Apache-2.0 OR MIT` | [https://github.com/linebender/kurbo](https://github.com/linebender/kurbo) |
| `lazy_static` | `1.5.1` | `MIT OR Apache-2.0` | [https://github.com/rust-lang-nursery/lazy-static.rs](https://github.com/rust-lang-nursery/lazy-static.rs) |
| `leb128` | `0.2.7` | `MIT OR Apache-2.0` | [https://github.com/gimli-rs/leb128](https://github.com/gimli-rs/leb128) |
| `lebe` | `0.5.3` | `BSD-3-Clause` | [https://github.com/johannesvollmer/lebe](https://github.com/johannesvollmer/lebe) |
| `libc` | `0.2.191` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/libc](https://github.com/rust-lang/libc) |
| `libloading` | `0.8.9` | `ISC` | [https://github.com/nagisa/rust_libloading/](https://github.com/nagisa/rust_libloading/) |
| `libm` | `0.2.16` | `MIT` | [https://github.com/rust-lang/compiler-builtins](https://github.com/rust-lang/compiler-builtins) |
| `linebender_resource_handle` | `0.1.1` | `Apache-2.0 OR MIT` | [https://github.com/linebender/raw_resource_handle](https://github.com/linebender/raw_resource_handle) |
| `linux-raw-sys` | `0.12.1` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | [https://github.com/sunfishcode/linux-raw-sys](https://github.com/sunfishcode/linux-raw-sys) |
| `litemap` | `0.8.3` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `litrs` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/LukasKalbertodt/litrs](https://github.com/LukasKalbertodt/litrs) |
| `lock_api` | `0.4.14` | `MIT OR Apache-2.0` | [https://github.com/Amanieu/parking_lot](https://github.com/Amanieu/parking_lot) |
| `lodepng` | `3.12.2` | `Zlib` | [https://github.com/kornelski/lodepng-rust.git](https://github.com/kornelski/lodepng-rust.git) |
| `log` | `0.4.35` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/log](https://github.com/rust-lang/log) |
| `lyon_geom` | `1.0.20` | `MIT OR Apache-2.0` | [https://github.com/nical/lyon](https://github.com/nical/lyon) |
| `lyon_path` | `1.0.19` | `MIT OR Apache-2.0` | [https://github.com/nical/lyon](https://github.com/nical/lyon) |
| `macro_rules_attribute` | `0.2.3` | `Apache-2.0 OR MIT OR Zlib` | [https://github.com/danielhenrymantilla/macro_rules_attribute-rs](https://github.com/danielhenrymantilla/macro_rules_attribute-rs) |
| `macro_rules_attribute-proc_macro` | `0.2.3` | `Apache-2.0 OR MIT OR Zlib` | [https://github.com/danielhenrymantilla/macro_rules_attribute-rs](https://github.com/danielhenrymantilla/macro_rules_attribute-rs) |
| `md-5` | `0.11.0` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/hashes](https://github.com/RustCrypto/hashes) |
| `memchr` | `2.8.4` | `Unlicense OR MIT` | [https://github.com/BurntSushi/memchr](https://github.com/BurntSushi/memchr) |
| `memmap2` | `0.9.12` | `MIT OR Apache-2.0` | [https://github.com/RazrFalcon/memmap2-rs](https://github.com/RazrFalcon/memmap2-rs) |
| `miniz_oxide` | `0.8.9` | `MIT OR Zlib OR Apache-2.0` | [https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) |
| `miniz_oxide` | `0.9.1` | `MIT OR Zlib OR Apache-2.0` | [https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) |
| `moxcms` | `0.8.2` | `BSD-3-Clause OR Apache-2.0` | [https://github.com/awxkee/moxcms.git](https://github.com/awxkee/moxcms.git) |
| `multiversion` | `0.8.1` | `MIT OR Apache-2.0` | [https://github.com/calebzulawski/multiversion](https://github.com/calebzulawski/multiversion) |
| `multiversion-macros` | `0.8.1` | `MIT OR Apache-2.0` | [https://github.com/calebzulawski/multiversion](https://github.com/calebzulawski/multiversion) |
| `multiversion_no_op` | `1.0.0` | `Apache-2.0 OR MIT` | [https://github.com/hsivonen/multiversion_no_op](https://github.com/hsivonen/multiversion_no_op) |
| `mutate_once` | `0.1.2` | `BSD-2-Clause` | [https://github.com/kamadak/mutate_once-rs](https://github.com/kamadak/mutate_once-rs) |
| `naga` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `naga-types` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `nasm-rs` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/medek/nasm-rs](https://github.com/medek/nasm-rs) |
| `notify-rust` | `4.19.0` | `MIT OR Apache-2.0` | [https://github.com/hoodie/notify-rust](https://github.com/hoodie/notify-rust) |
| `num` | `0.4.3` | `MIT OR Apache-2.0` | [https://github.com/rust-num/num](https://github.com/rust-num/num) |
| `num-bigint` | `0.4.8` | `MIT OR Apache-2.0` | [https://github.com/rust-num/num-bigint](https://github.com/rust-num/num-bigint) |
| `num-bigint-dig` | `0.9.1` | `MIT/Apache-2.0` | [https://github.com/dignifiedquire/num-bigint](https://github.com/dignifiedquire/num-bigint) |
| `num-complex` | `0.4.6` | `MIT OR Apache-2.0` | [https://github.com/rust-num/num-complex](https://github.com/rust-num/num-complex) |
| `num-integer` | `0.1.47` | `MIT OR Apache-2.0` | [https://github.com/rust-num/num-integer](https://github.com/rust-num/num-integer) |
| `num-iter` | `0.1.46` | `MIT OR Apache-2.0` | [https://github.com/rust-num/num-iter](https://github.com/rust-num/num-iter) |
| `num-rational` | `0.4.2` | `MIT OR Apache-2.0` | [https://github.com/rust-num/num-rational](https://github.com/rust-num/num-rational) |
| `num-traits` | `0.2.19` | `MIT OR Apache-2.0` | [https://github.com/rust-num/num-traits](https://github.com/rust-num/num-traits) |
| `num_cpus` | `1.17.0` | `MIT OR Apache-2.0` | [https://github.com/seanmonstar/num_cpus](https://github.com/seanmonstar/num_cpus) |
| `object` | `0.40.0` | `Apache-2.0 OR MIT` | [https://github.com/gimli-rs/object](https://github.com/gimli-rs/object) |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` | [https://github.com/matklad/once_cell](https://github.com/matklad/once_cell) |
| `oo7` | `0.7.3` | `MIT` | [https://github.com/linux-credentials/oo7](https://github.com/linux-credentials/oo7) |
| `open` | `5.4.5` | `MIT` | [https://github.com/Byron/open-rs](https://github.com/Byron/open-rs) |
| `openssl-probe` | `0.2.2` | `MIT OR Apache-2.0` | [https://github.com/rustls/openssl-probe](https://github.com/rustls/openssl-probe) |
| `option-ext` | `0.2.0` | `MPL-2.0` | [https://github.com/soc/option-ext.git](https://github.com/soc/option-ext.git) |
| `ordered-float` | `5.5.1` | `MIT` | [https://github.com/reem/rust-ordered-float](https://github.com/reem/rust-ordered-float) |
| `ordered-stream` | `0.2.0` | `MIT OR Apache-2.0` | [https://github.com/danieldg/ordered-stream](https://github.com/danieldg/ordered-stream) |
| `parking` | `2.2.1` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/parking](https://github.com/smol-rs/parking) |
| `parking_lot` | `0.12.5` | `MIT OR Apache-2.0` | [https://github.com/Amanieu/parking_lot](https://github.com/Amanieu/parking_lot) |
| `parking_lot_core` | `0.9.12` | `MIT OR Apache-2.0` | [https://github.com/Amanieu/parking_lot](https://github.com/Amanieu/parking_lot) |
| `paste` | `1.0.15` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/paste](https://github.com/dtolnay/paste) |
| `pastey` | `0.2.3` | `MIT OR Apache-2.0` | [https://github.com/as1100k/pastey](https://github.com/as1100k/pastey) |
| `pathfinder_geometry` | `0.5.1` | `MIT/Apache-2.0` | [https://github.com/servo/pathfinder](https://github.com/servo/pathfinder) |
| `pathfinder_simd` | `0.5.7` | `MIT OR Apache-2.0` | [https://github.com/servo/pathfinder](https://github.com/servo/pathfinder) |
| `pbkdf2` | `0.13.0` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/password-hashes](https://github.com/RustCrypto/password-hashes) |
| `pcx` | `0.2.5` | `MIT OR Apache-2.0 OR WTFPL` | [https://github.com/kryptan/pcx](https://github.com/kryptan/pcx) |
| `percent-encoding` | `2.3.2` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url/](https://github.com/servo/rust-url/) |
| `phf` | `0.13.1` | `MIT` | [https://github.com/rust-phf/rust-phf](https://github.com/rust-phf/rust-phf) |
| `phf_generator` | `0.13.1` | `MIT` | [https://github.com/rust-phf/rust-phf](https://github.com/rust-phf/rust-phf) |
| `phf_macros` | `0.13.1` | `MIT` | [https://github.com/rust-phf/rust-phf](https://github.com/rust-phf/rust-phf) |
| `phf_shared` | `0.13.1` | `MIT` | [https://github.com/rust-phf/rust-phf](https://github.com/rust-phf/rust-phf) |
| `pico-args` | `0.5.0` | `MIT` | [https://github.com/RazrFalcon/pico-args](https://github.com/RazrFalcon/pico-args) |
| `pin-project` | `1.2.0` | `Apache-2.0 OR MIT` | [https://github.com/taiki-e/pin-project](https://github.com/taiki-e/pin-project) |
| `pin-project-internal` | `1.2.0` | `Apache-2.0 OR MIT` | [https://github.com/taiki-e/pin-project](https://github.com/taiki-e/pin-project) |
| `pin-project-lite` | `0.2.19` | `Apache-2.0 OR MIT` | [https://github.com/taiki-e/pin-project-lite](https://github.com/taiki-e/pin-project-lite) |
| `piper` | `0.2.5` | `MIT OR Apache-2.0` | [https://github.com/smol-rs/piper](https://github.com/smol-rs/piper) |
| `pkg-config` | `0.3.34` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/pkg-config-rs](https://github.com/rust-lang/pkg-config-rs) |
| `png` | `0.18.1` | `MIT OR Apache-2.0` | [https://github.com/image-rs/image-png](https://github.com/image-rs/image-png) |
| `polling` | `3.12.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/polling](https://github.com/smol-rs/polling) |
| `pollster` | `0.4.0` | `Apache-2.0/MIT` | [https://github.com/zesterer/pollster](https://github.com/zesterer/pollster) |
| `polycool` | `0.4.0` | `MIT OR Apache-2.0` | [https://github.com/linebender/kurbo](https://github.com/linebender/kurbo) |
| `potential_utf` | `0.1.6` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `ppv-lite86` | `0.2.21` | `MIT OR Apache-2.0` | [https://github.com/cryptocorrosion/cryptocorrosion](https://github.com/cryptocorrosion/cryptocorrosion) |
| `presser` | `0.3.1` | `MIT OR Apache-2.0` | [https://github.com/EmbarkStudios/presser](https://github.com/EmbarkStudios/presser) |
| `proc-macro-crate` | `3.5.0` | `MIT OR Apache-2.0` | [https://github.com/bkchr/proc-macro-crate](https://github.com/bkchr/proc-macro-crate) |
| `proc-macro2` | `1.0.107` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/proc-macro2](https://github.com/dtolnay/proc-macro2) |
| `profiling` | `1.0.18` | `MIT OR Apache-2.0` | [https://github.com/aclysma/profiling](https://github.com/aclysma/profiling) |
| `profiling-procmacros` | `1.0.18` | `MIT OR Apache-2.0` | [https://github.com/aclysma/profiling](https://github.com/aclysma/profiling) |
| `psd` | `0.3.5` | `MIT/Apache-2.0` | [https://github.com/chinedufn/psd](https://github.com/chinedufn/psd) |
| `pxfm` | `0.2.2` | `BSD-3-Clause OR Apache-2.0` | [https://github.com/awxkee/pxfm](https://github.com/awxkee/pxfm) |
| `qoi` | `0.4.1` | `MIT/Apache-2.0` | [https://github.com/aldanor/qoi-rust](https://github.com/aldanor/qoi-rust) |
| `quick-error` | `2.0.1` | `MIT/Apache-2.0` | [http://github.com/tailhook/quick-error](http://github.com/tailhook/quick-error) |
| `quick-xml` | `0.41.0` | `MIT` | [https://github.com/tafia/quick-xml](https://github.com/tafia/quick-xml) |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/quote](https://github.com/dtolnay/quote) |
| `rand` | `0.9.5` | `MIT OR Apache-2.0` | [https://github.com/rust-random/rand](https://github.com/rust-random/rand) |
| `rand_chacha` | `0.9.0` | `MIT OR Apache-2.0` | [https://github.com/rust-random/rand](https://github.com/rust-random/rand) |
| `rand_core` | `0.9.5` | `MIT OR Apache-2.0` | [https://github.com/rust-random/rand](https://github.com/rust-random/rand) |
| `rangemap` | `1.9.0` | `MIT/Apache-2.0` | [https://github.com/jeffparsons/rangemap](https://github.com/jeffparsons/rangemap) |
| `rav1d` | `1.1.0` | `BSD-2-Clause` | [https://github.com/memorysafety/rav1d](https://github.com/memorysafety/rav1d) |
| `raw-cpuid` | `11.6.0` | `MIT` | [https://github.com/gz/rust-cpuid](https://github.com/gz/rust-cpuid) |
| `raw-window-handle` | `0.6.2` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/rust-windowing/raw-window-handle](https://github.com/rust-windowing/raw-window-handle) |
| `rayon` | `1.12.0` | `MIT OR Apache-2.0` | [https://github.com/rayon-rs/rayon](https://github.com/rayon-rs/rayon) |
| `rayon-core` | `1.13.0` | `MIT OR Apache-2.0` | [https://github.com/rayon-rs/rayon](https://github.com/rayon-rs/rayon) |
| `read-fonts` | `0.37.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `read-fonts` | `0.41.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `read-fonts` | `0.47.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `ref-cast` | `1.0.27` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/ref-cast](https://github.com/dtolnay/ref-cast) |
| `ref-cast-impl` | `1.0.27` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/ref-cast](https://github.com/dtolnay/ref-cast) |
| `regex` | `1.13.2` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/regex](https://github.com/rust-lang/regex) |
| `regex-automata` | `0.4.19` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/regex](https://github.com/rust-lang/regex) |
| `regex-syntax` | `0.8.12` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/regex](https://github.com/rust-lang/regex) |
| `renderdoc-sys` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/ebkalderon/renderdoc-rs](https://github.com/ebkalderon/renderdoc-rs) |
| `resvg` | `0.49.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/resvg](https://github.com/linebender/resvg) |
| `resvg` | `0.51.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/resvg](https://github.com/linebender/resvg) |
| `rgb` | `0.8.53` | `MIT` | [https://github.com/kornelski/rust-rgb](https://github.com/kornelski/rust-rgb) |
| `ring` | `0.17.14` | `Apache-2.0 AND ISC` | [https://github.com/briansmith/ring](https://github.com/briansmith/ring) |
| `roxmltree` | `0.21.3` | `MIT OR Apache-2.0` | [https://github.com/RazrFalcon/roxmltree](https://github.com/RazrFalcon/roxmltree) |
| `rustc-demangle` | `0.1.28` | `MIT/Apache-2.0` | [https://github.com/rust-lang/rustc-demangle](https://github.com/rust-lang/rustc-demangle) |
| `rustc-hash` | `1.1.0` | `Apache-2.0/MIT` | [https://github.com/rust-lang-nursery/rustc-hash](https://github.com/rust-lang-nursery/rustc-hash) |
| `rustc-hash` | `2.1.5` | `Apache-2.0 OR MIT` | [https://github.com/rust-lang/rustc-hash](https://github.com/rust-lang/rustc-hash) |
| `rustc_version` | `0.4.1` | `MIT OR Apache-2.0` | [https://github.com/djc/rustc-version-rs](https://github.com/djc/rustc-version-rs) |
| `rustix` | `1.1.6` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | [https://github.com/bytecodealliance/rustix](https://github.com/bytecodealliance/rustix) |
| `rustls` | `0.23.49` | `Apache-2.0 OR ISC OR MIT` | [https://github.com/rustls/rustls](https://github.com/rustls/rustls) |
| `rustls-native-certs` | `0.8.5` | `Apache-2.0 OR ISC OR MIT` | [https://github.com/rustls/rustls-native-certs](https://github.com/rustls/rustls-native-certs) |
| `rustls-pki-types` | `1.16.0` | `MIT OR Apache-2.0` | [https://github.com/rustls/pki-types](https://github.com/rustls/pki-types) |
| `rustls-platform-verifier` | `0.7.1` | `MIT OR Apache-2.0` | [https://github.com/rustls/rustls-platform-verifier](https://github.com/rustls/rustls-platform-verifier) |
| `rustls-webpki` | `0.103.17` | `ISC` | [https://github.com/rustls/webpki](https://github.com/rustls/webpki) |
| `rustversion` | `1.0.23` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/rustversion](https://github.com/dtolnay/rustversion) |
| `ryu` | `1.0.23` | `Apache-2.0 OR BSL-1.0` | [https://github.com/dtolnay/ryu](https://github.com/dtolnay/ryu) |
| `same-file` | `1.0.6` | `Unlicense/MIT` | [https://github.com/BurntSushi/same-file](https://github.com/BurntSushi/same-file) |
| `schemars` | `1.2.3` | `MIT` | [https://github.com/GREsau/schemars](https://github.com/GREsau/schemars) |
| `schemars_derive` | `1.2.3` | `MIT` | [https://github.com/GREsau/schemars](https://github.com/GREsau/schemars) |
| `scoped-tls` | `1.0.1` | `MIT/Apache-2.0` | [https://github.com/alexcrichton/scoped-tls](https://github.com/alexcrichton/scoped-tls) |
| `scopeguard` | `1.2.0` | `MIT OR Apache-2.0` | [https://github.com/bluss/scopeguard](https://github.com/bluss/scopeguard) |
| `seahash` | `4.1.0` | `MIT` | [https://gitlab.redox-os.org/redox-os/seahash](https://gitlab.redox-os.org/redox-os/seahash) |
| `self_cell` | `1.3.0` | `Apache-2.0 OR GPL-2.0-only` | [https://github.com/Voultapher/self_cell](https://github.com/Voultapher/self_cell) |
| `semver` | `1.0.28` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/semver](https://github.com/dtolnay/semver) |
| `serde` | `1.0.230` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_bytes` | `0.11.19` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/bytes](https://github.com/serde-rs/bytes) |
| `serde_core` | `1.0.230` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_derive` | `1.0.230` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_derive_internals` | `0.30.0` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/serde](https://github.com/serde-rs/serde) |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` | [https://github.com/serde-rs/json](https://github.com/serde-rs/json) |
| `serde_repr` | `0.1.21` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/serde-repr](https://github.com/dtolnay/serde-repr) |
| `serde_spanned` | `1.1.3` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `serde_urlencoded` | `0.7.1` | `MIT/Apache-2.0` | [https://github.com/nox/serde_urlencoded](https://github.com/nox/serde_urlencoded) |
| `sha1_smol` | `1.0.1` | `BSD-3-Clause` | [https://github.com/mitsuhiko/sha1-smol](https://github.com/mitsuhiko/sha1-smol) |
| `sha2` | `0.11.3` | `MIT OR Apache-2.0` | [https://github.com/RustCrypto/hashes](https://github.com/RustCrypto/hashes) |
| `shlex` | `2.0.1` | `MIT OR Apache-2.0` | [https://github.com/comex/rust-shlex](https://github.com/comex/rust-shlex) |
| `signal-hook-registry` | `1.4.9` | `MIT OR Apache-2.0` | [https://github.com/vorner/signal-hook](https://github.com/vorner/signal-hook) |
| `simd-adler32` | `0.3.10` | `MIT` | [https://github.com/mcountryman/simd-adler32](https://github.com/mcountryman/simd-adler32) |
| `simdutf8` | `0.1.5` | `MIT OR Apache-2.0` | [https://github.com/rusticstuff/simdutf8](https://github.com/rusticstuff/simdutf8) |
| `simplecss` | `0.2.2` | `Apache-2.0 OR MIT` | [https://github.com/linebender/simplecss](https://github.com/linebender/simplecss) |
| `siphasher` | `1.0.5` | `MIT OR Apache-2.0` | [https://github.com/jedisct1/rust-siphash](https://github.com/jedisct1/rust-siphash) |
| `skrifa` | `0.40.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `skrifa` | `0.44.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `skrifa` | `0.50.0` | `MIT OR Apache-2.0` | [https://github.com/googlefonts/fontations](https://github.com/googlefonts/fontations) |
| `slab` | `0.4.12` | `MIT` | [https://github.com/tokio-rs/slab](https://github.com/tokio-rs/slab) |
| `slotmap` | `1.1.1` | `Zlib` | [https://github.com/orlp/slotmap](https://github.com/orlp/slotmap) |
| `smallvec` | `1.16.6` | `MIT OR Apache-2.0` | [https://github.com/smallvec/smallvec](https://github.com/smallvec/smallvec) |
| `smol` | `2.0.2` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/smol](https://github.com/smol-rs/smol) |
| `smol_str` | `0.3.7` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/rust-analyzer/tree/master/lib/smol_str](https://github.com/rust-lang/rust-analyzer/tree/master/lib/smol_str) |
| `socket2` | `0.6.7` | `MIT OR Apache-2.0` | [https://github.com/rust-lang/socket2](https://github.com/rust-lang/socket2) |
| `spin` | `0.10.1` | `MIT` | [https://github.com/mvdnes/spin-rs.git](https://github.com/mvdnes/spin-rs.git) |
| `spin` | `0.9.9` | `MIT` | [https://github.com/mvdnes/spin-rs.git](https://github.com/mvdnes/spin-rs.git) |
| `spirv` | `0.4.0+sdk-1.4.341.0` | `Apache-2.0` | [https://github.com/gfx-rs/rspirv](https://github.com/gfx-rs/rspirv) |
| `stable_deref_trait` | `1.2.1` | `MIT OR Apache-2.0` | [https://github.com/storyyeller/stable_deref_trait](https://github.com/storyyeller/stable_deref_trait) |
| `static_assertions` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/nvzqz/static-assertions-rs](https://github.com/nvzqz/static-assertions-rs) |
| `strict-num` | `0.1.1` | `MIT` | [https://github.com/RazrFalcon/strict-num](https://github.com/RazrFalcon/strict-num) |
| `strum` | `0.26.3` | `MIT` | [https://github.com/Peternator7/strum](https://github.com/Peternator7/strum) |
| `strum` | `0.28.0` | `MIT` | [https://github.com/Peternator7/strum](https://github.com/Peternator7/strum) |
| `strum_macros` | `0.26.4` | `MIT` | [https://github.com/Peternator7/strum](https://github.com/Peternator7/strum) |
| `strum_macros` | `0.28.0` | `MIT` | [https://github.com/Peternator7/strum](https://github.com/Peternator7/strum) |
| `subtle` | `2.6.1` | `BSD-3-Clause` | [https://github.com/dalek-cryptography/subtle](https://github.com/dalek-cryptography/subtle) |
| `svg_fmt` | `0.4.5` | `MIT/Apache-2.0` | [https://github.com/nical/rust_debug](https://github.com/nical/rust_debug) |
| `svgtypes` | `0.16.2` | `Apache-2.0 OR MIT` | [https://github.com/linebender/svgtypes](https://github.com/linebender/svgtypes) |
| `swash` | `0.2.11` | `Apache-2.0 OR MIT` | [https://github.com/dfrg/swash](https://github.com/dfrg/swash) |
| `syn` | `2.0.119` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/syn](https://github.com/dtolnay/syn) |
| `syn` | `3.0.10` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/syn](https://github.com/dtolnay/syn) |
| `synstructure` | `0.14.0` | `MIT` | [https://github.com/mystor/synstructure](https://github.com/mystor/synstructure) |
| `sys-locale` | `0.3.2` | `MIT OR Apache-2.0` | [https://github.com/1Password/sys-locale](https://github.com/1Password/sys-locale) |
| `taffy` | `0.16.1` | `MIT` | [https://github.com/DioxusLabs/taffy](https://github.com/DioxusLabs/taffy) |
| `target-features` | `0.1.6` | `MIT OR Apache-2.0` | [https://github.com/calebzulawski/target-features](https://github.com/calebzulawski/target-features) |
| `thiserror` | `1.0.69` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/thiserror](https://github.com/dtolnay/thiserror) |
| `thiserror` | `2.0.21` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/thiserror](https://github.com/dtolnay/thiserror) |
| `thiserror-impl` | `1.0.69` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/thiserror](https://github.com/dtolnay/thiserror) |
| `thiserror-impl` | `2.0.21` | `MIT OR Apache-2.0` | [https://github.com/dtolnay/thiserror](https://github.com/dtolnay/thiserror) |
| `tiff` | `0.11.3` | `MIT` | [https://github.com/image-rs/image-tiff](https://github.com/image-rs/image-tiff) |
| `tiny-keccak` | `2.0.2` | `CC0-1.0` | [https://github.com/debris/tiny-keccak](https://github.com/debris/tiny-keccak) |
| `tiny-skia` | `0.12.0` | `BSD-3-Clause` | [https://github.com/linebender/tiny-skia](https://github.com/linebender/tiny-skia) |
| `tiny-skia-path` | `0.12.0` | `BSD-3-Clause` | [https://github.com/linebender/tiny-skia/tree/master/path](https://github.com/linebender/tiny-skia/tree/master/path) |
| `tinystr` | `0.8.5` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `tinyvec` | `1.13.3` | `Zlib OR Apache-2.0 OR MIT` | [https://github.com/Lokathor/tinyvec](https://github.com/Lokathor/tinyvec) |
| `to_method` | `1.1.0` | `CC0-1.0` | [https://github.com/whentze/to_method](https://github.com/whentze/to_method) |
| `toml` | `1.2.3+spec-1.1.0` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `toml_datetime` | `1.1.3+spec-1.1.0` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `toml_edit` | `0.25.22+spec-1.1.0` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `toml_parser` | `1.1.7+spec-1.1.0` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `toml_writer` | `1.2.0+spec-1.1.0` | `MIT OR Apache-2.0` | [https://github.com/toml-rs/toml](https://github.com/toml-rs/toml) |
| `tracing` | `0.1.45` | `MIT` | [https://github.com/tokio-rs/tracing](https://github.com/tokio-rs/tracing) |
| `tracing-attributes` | `0.1.32` | `MIT` | [https://github.com/tokio-rs/tracing](https://github.com/tokio-rs/tracing) |
| `tracing-core` | `0.1.37` | `MIT` | [https://github.com/tokio-rs/tracing](https://github.com/tokio-rs/tracing) |
| `trash` | `5.4.2` | `MIT` | [https://github.com/Byron/trash-rs](https://github.com/Byron/trash-rs) |
| `ttf-parser` | `0.25.1` | `MIT OR Apache-2.0` | [https://github.com/harfbuzz/ttf-parser](https://github.com/harfbuzz/ttf-parser) |
| `type-map` | `0.5.1` | `MIT/Apache-2.0` | [https://github.com/kardeiz/type-map](https://github.com/kardeiz/type-map) |
| `typed-path` | `0.13.0` | `MIT OR Apache-2.0` | [https://github.com/chipsenkbeil/typed-path](https://github.com/chipsenkbeil/typed-path) |
| `typenum` | `1.20.1` | `MIT OR Apache-2.0` | [https://github.com/paholg/typenum](https://github.com/paholg/typenum) |
| `unic-langid` | `0.9.6` | `MIT OR Apache-2.0` | [https://github.com/zbraniecki/unic-locale](https://github.com/zbraniecki/unic-locale) |
| `unic-langid-impl` | `0.9.6` | `MIT OR Apache-2.0` | [https://github.com/zbraniecki/unic-locale](https://github.com/zbraniecki/unic-locale) |
| `unicode-bidi` | `0.3.18` | `MIT OR Apache-2.0` | [https://github.com/servo/unicode-bidi](https://github.com/servo/unicode-bidi) |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | [https://github.com/dtolnay/unicode-ident](https://github.com/dtolnay/unicode-ident) |
| `unicode-linebreak` | `0.1.5` | `Apache-2.0` | [https://github.com/axelf4/unicode-linebreak](https://github.com/axelf4/unicode-linebreak) |
| `unicode-script` | `0.5.9` | `MIT OR Apache-2.0` | [https://github.com/unicode-rs/unicode-script](https://github.com/unicode-rs/unicode-script) |
| `unicode-segmentation` | `1.14.0` | `MIT OR Apache-2.0` | [https://github.com/unicode-rs/unicode-segmentation](https://github.com/unicode-rs/unicode-segmentation) |
| `unicode-vo` | `0.1.0` | `MIT/Apache-2.0` | [https://github.com/RazrFalcon/unicode-vo](https://github.com/RazrFalcon/unicode-vo) |
| `unicode-width` | `0.2.3` | `MIT OR Apache-2.0` | [https://github.com/unicode-rs/unicode-width](https://github.com/unicode-rs/unicode-width) |
| `untrusted` | `0.9.0` | `ISC` | [https://github.com/briansmith/untrusted](https://github.com/briansmith/untrusted) |
| `ureq` | `3.6.0` | `MIT OR Apache-2.0` | [https://github.com/algesten/ureq](https://github.com/algesten/ureq) |
| `ureq-proto` | `0.7.2` | `MIT OR Apache-2.0` | [https://github.com/algesten/ureq-proto](https://github.com/algesten/ureq-proto) |
| `url` | `2.5.9` | `MIT OR Apache-2.0` | [https://github.com/servo/rust-url](https://github.com/servo/rust-url) |
| `urlencoding` | `2.1.3` | `MIT` | [https://github.com/kornelski/rust_urlencoding](https://github.com/kornelski/rust_urlencoding) |
| `usvg` | `0.49.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/resvg](https://github.com/linebender/resvg) |
| `usvg` | `0.51.0` | `Apache-2.0 OR MIT` | [https://github.com/linebender/resvg](https://github.com/linebender/resvg) |
| `utf8-zero` | `0.8.1` | `MIT OR Apache-2.0` | [https://github.com/algesten/utf8-zero](https://github.com/algesten/utf8-zero) |
| `utf8_iter` | `1.1.0` | `Apache-2.0 OR MIT` | [https://github.com/hsivonen/utf8_iter](https://github.com/hsivonen/utf8_iter) |
| `utf_types` | `1.0.0` | `Apache-2.0 OR MIT` | [https://github.com/hsivonen/utf_types](https://github.com/hsivonen/utf_types) |
| `uuid` | `1.29.3` | `Apache-2.0 OR MIT` | [https://github.com/uuid-rs/uuid](https://github.com/uuid-rs/uuid) |
| `version_check` | `0.9.5` | `MIT/Apache-2.0` | [https://github.com/SergioBenitez/version_check](https://github.com/SergioBenitez/version_check) |
| `vswhom` | `0.1.0` | `MIT` | [https://github.com/nabijaczleweli/vswhom.rs](https://github.com/nabijaczleweli/vswhom.rs) |
| `vswhom-sys` | `0.1.3` | `MIT` | [https://github.com/nabijaczleweli/vswhom-sys.rs](https://github.com/nabijaczleweli/vswhom-sys.rs) |
| `waker-fn` | `1.2.0` | `Apache-2.0 OR MIT` | [https://github.com/smol-rs/waker-fn](https://github.com/smol-rs/waker-fn) |
| `walkdir` | `2.5.1` | `Unlicense/MIT` | [https://github.com/BurntSushi/walkdir](https://github.com/BurntSushi/walkdir) |
| `wayland-backend` | `0.3.17` | `MIT` | [https://github.com/smithay/wayland-rs](https://github.com/smithay/wayland-rs) |
| `wayland-client` | `0.31.15` | `MIT` | [https://github.com/smithay/wayland-rs](https://github.com/smithay/wayland-rs) |
| `wayland-cursor` | `0.31.14` | `MIT` | [https://github.com/smithay/wayland-rs](https://github.com/smithay/wayland-rs) |
| `wayland-protocols` | `0.32.13` | `MIT` | [https://github.com/smithay/wayland-rs](https://github.com/smithay/wayland-rs) |
| `wayland-protocols-plasma` | `0.3.12` | `MIT` | [https://github.com/smithay/wayland-rs](https://github.com/smithay/wayland-rs) |
| `wayland-protocols-wlr` | `0.3.12` | `MIT` | [https://github.com/smithay/wayland-rs](https://github.com/smithay/wayland-rs) |
| `wayland-scanner` | `0.31.11` | `MIT` | [https://github.com/smithay/wayland-rs](https://github.com/smithay/wayland-rs) |
| `wayland-sys` | `0.31.11` | `MIT` | [https://github.com/smithay/wayland-rs](https://github.com/smithay/wayland-rs) |
| `web-time` | `1.1.0` | `MIT OR Apache-2.0` | [https://github.com/daxpedda/web-time](https://github.com/daxpedda/web-time) |
| `webpki-roots` | `1.0.12` | `CDLA-Permissive-2.0` | [https://github.com/rustls/webpki-roots](https://github.com/rustls/webpki-roots) |
| `weezl` | `0.1.12` | `MIT OR Apache-2.0` | [https://github.com/image-rs/weezl](https://github.com/image-rs/weezl) |
| `wgpu` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-core` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-core-deps-linux-android-bsd` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-hal` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-naga-bridge` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-sync` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `wgpu-types` | `31.0.1` | `MIT OR Apache-2.0` | [https://github.com/gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) |
| `windows-link` | `0.2.1` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | [https://github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs) |
| `winnow` | `1.0.5` | `MIT` | [https://github.com/winnow-rs/winnow](https://github.com/winnow-rs/winnow) |
| `winreg` | `0.56.0` | `MIT` | [https://github.com/gentoo90/winreg-rs](https://github.com/gentoo90/winreg-rs) |
| `writeable` | `0.6.4` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `x11rb` | `0.13.2` | `MIT OR Apache-2.0` | [https://github.com/psychon/x11rb](https://github.com/psychon/x11rb) |
| `x11rb-protocol` | `0.13.2` | `MIT OR Apache-2.0` | [https://github.com/psychon/x11rb](https://github.com/psychon/x11rb) |
| `xcursor` | `0.3.12` | `MIT` | [https://github.com/esposm03/xcursor-rs](https://github.com/esposm03/xcursor-rs) |
| `xkbcommon` | `0.8.0` | `MIT` | [https://github.com/rust-x-bindings/xkbcommon-rs](https://github.com/rust-x-bindings/xkbcommon-rs) |
| `xkeysym` | `0.2.1` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/notgull/xkeysym](https://github.com/notgull/xkeysym) |
| `xmlwriter` | `0.1.0` | `MIT` | [https://github.com/RazrFalcon/xmlwriter](https://github.com/RazrFalcon/xmlwriter) |
| `yazi` | `0.2.2` | `Apache-2.0 OR MIT` | [https://github.com/dfrg/yazi](https://github.com/dfrg/yazi) |
| `yeslogic-fontconfig-sys` | `6.0.2` | `MIT` | [https://github.com/yeslogic/fontconfig-rs](https://github.com/yeslogic/fontconfig-rs) |
| `yoke` | `0.8.4` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `yoke-derive` | `0.8.4` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `yuv` | `0.8.23` | `BSD-3-Clause OR Apache-2.0` | [https://github.com/awxkee/yuvutils-rs](https://github.com/awxkee/yuvutils-rs) |
| `zbus` | `5.19.0` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
| `zbus` | `6.6.0` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
| `zbus-lockstep` | `0.5.2` | `MIT` | [https://github.com/luukvanderduim/zbus-lockstep](https://github.com/luukvanderduim/zbus-lockstep) |
| `zbus-lockstep-macros` | `0.5.2` | `MIT` | [https://github.com/luukvanderduim/zbus-lockstep](https://github.com/luukvanderduim/zbus-lockstep) |
| `zbus_macros` | `5.19.0` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
| `zbus_macros` | `6.6.0` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
| `zbus_names` | `4.3.5` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
| `zbus_utils` | `6.2.0` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
| `zbus_xml` | `5.2.1` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
| `zcheapstr` | `1.4.0` | `MIT` | [https://github.com/z-galaxy/zcheapstr/](https://github.com/z-galaxy/zcheapstr/) |
| `zed-font-kit` | `0.3.0` | `MIT OR Apache-2.0` | [https://github.com/servo/font-kit](https://github.com/servo/font-kit) |
| `zed-xim` | `0.3.0` | `MIT` | [https://github.com/Riey/xim-rs](https://github.com/Riey/xim-rs) |
| `zed-xim-ctext` | `0.3.0` | `MIT` | [https://github.com/Riey/xim-rs](https://github.com/Riey/xim-rs) |
| `zed-xim-parser` | `0.3.0` | `MIT` | [https://github.com/Riey/xim-rs](https://github.com/Riey/xim-rs) |
| `zeno` | `0.3.3` | `Apache-2.0 OR MIT` | [https://github.com/dfrg/zeno](https://github.com/dfrg/zeno) |
| `zerocopy` | `0.7.35` | `BSD-2-Clause OR Apache-2.0 OR MIT` | [https://github.com/google/zerocopy](https://github.com/google/zerocopy) |
| `zerocopy` | `0.8.66` | `BSD-2-Clause OR Apache-2.0 OR MIT` | [https://github.com/google/zerocopy](https://github.com/google/zerocopy) |
| `zerocopy-derive` | `0.7.35` | `BSD-2-Clause OR Apache-2.0 OR MIT` | [https://github.com/google/zerocopy](https://github.com/google/zerocopy) |
| `zerocopy-derive` | `0.8.66` | `BSD-2-Clause OR Apache-2.0 OR MIT` | [https://github.com/google/zerocopy](https://github.com/google/zerocopy) |
| `zerofrom` | `0.1.8` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zerofrom-derive` | `0.1.8` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zeroize` | `1.9.2` | `Apache-2.0 OR MIT` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `zeroize_derive` | `1.5.0` | `Apache-2.0 OR MIT` | [https://github.com/RustCrypto/utils](https://github.com/RustCrypto/utils) |
| `zerotrie` | `0.2.5` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zerovec` | `0.11.9` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zerovec-derive` | `0.11.7` | `Unicode-3.0` | [https://github.com/unicode-org/icu4x](https://github.com/unicode-org/icu4x) |
| `zgvariant` | `2.0.0` | `MIT` | [https://github.com/z-galaxy/zgvariant/](https://github.com/z-galaxy/zgvariant/) |
| `zgvariant_derive` | `2.0.0` | `MIT` | [https://github.com/z-galaxy/zgvariant/](https://github.com/z-galaxy/zgvariant/) |
| `zip` | `9.10.0` | `MIT` | [https://github.com/zip-rs/zip2](https://github.com/zip-rs/zip2) |
| `zlib-rs` | `0.6.10` | `Zlib` | [https://github.com/trifectatechfoundation/zlib-rs](https://github.com/trifectatechfoundation/zlib-rs) |
| `zmij` | `1.0.23` | `MIT` | [https://github.com/dtolnay/zmij](https://github.com/dtolnay/zmij) |
| `zocket` | `0.2.1` | `MIT` | [https://github.com/z-galaxy/zocket](https://github.com/z-galaxy/zocket) |
| `zruntime` | `0.2.5` | `MIT` | [https://github.com/z-galaxy/zruntime](https://github.com/z-galaxy/zruntime) |
| `zune-core` | `0.5.5` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/etemesi254/zune-image](https://github.com/etemesi254/zune-image) |
| `zune-inflate` | `0.2.55` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/etemesi254/zune-image/tree/dev/crates/zune-inflate](https://github.com/etemesi254/zune-image/tree/dev/crates/zune-inflate) |
| `zune-jpeg` | `0.5.17` | `MIT OR Apache-2.0 OR Zlib` | [https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg](https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg) |
| `zvariant` | `5.15.1` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
| `zvariant_derive` | `5.15.1` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
| `zvariant_utils` | `4.2.0` | `MIT` | [https://github.com/z-galaxy/zbus/](https://github.com/z-galaxy/zbus/) |
