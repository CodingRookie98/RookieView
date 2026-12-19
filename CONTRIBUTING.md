# Contributing & Feedback Guide for RookieView

Thank you for your interest in RookieView!

## Governance Model: Open Source, Closed External PRs

RookieView follows the **Open Source, Closed External PRs** model (similar to SQLite and Litestream):

- **Open Source**: RookieView source code is licensed under the **GNU General Public License, Version 3.0 only** (`GPL-3.0-only`, see [`LICENSE`](./LICENSE) and [`NOTICE`](./NOTICE)). Original project documentation under `docs/` (excluding third-party reference summaries in `docs/reference/` and scripts in `docs/project/evidence/`) is licensed under **[CC-BY-4.0](./docs/LICENSE-CC-BY-4.0)**. Anyone is welcome to read and audit the source code, build from source, report issues, and fork the project under `GPL-3.0-only`.
- **No External Pull Requests**: RookieView is developed and maintained by a solo maintainer together with an AI agent fleet. To keep architecture, parity baseline alignment (BandiView v8.06 Professional), license hygiene, and verification velocity consistent, **we do not accept external code or translation Pull Requests**.

## How to Help via GitHub Issues & Discussions

Even though external PRs are closed, community feedback directly drives fixes and new releases through **GitHub Issues** and **GitHub Discussions**:

1. **Report Bugs**:
   - Include your **RookieView version**, **OS & architecture** (e.g., Windows 11 x64 / Linux x64), and clear reproduction steps.
   - Attach relevant logs from your logs directory (`rookieview.log` or `crash-*.log` — see [Installation & Data Guide](./docs/guides/installation-and-data.md) for directory paths).
   - **Privacy note**: RookieView logs redact local file and folder names (`<redacted>.<ext>`) by default unless you explicitly enabled `--debug-log` / `RV_LOG=debug`. Still, please review your log snippet before posting publicly.
2. **Localization & Translation Corrections**:
   - Found an awkward wording or UI translation bug in `en` / `zh-CN`, or want to request a new language (with its BCP-47 locale tag)?
   - Open an Issue or Discussion thread with the context/screenshot and suggested phrasing. The maintainer and AI agent fleet maintain all `.ftl` bundles centrally so key parity and Fluent AST contracts remain intact.
3. **Feature Requests & Parity Discussions**:
   - Share workflow suggestions or parity observations in GitHub Discussions. Note that `v0.1.0` parity is strictly scoped to BandiView v8.06 Professional (`Build 35311`).

## Building & Verifying a Local Fork

If you fork RookieView or audit builds locally on Windows (PowerShell 5.1+), you can run the repository's verification script from the repository root:

```powershell
.\scripts\ci\local-check.ps1
```

`scripts/ci/local-check.ps1` configures the MSVC x64 toolchain (`vcvars64.bat`, avoiding `link.exe` conflicts on `PATH`) and runs:

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. `cargo build --release -p rv-app`

## Third-Party License Hygiene

- RookieView restricts its third-party dependencies to **permissive, GPL-3.0-compatible crates only** (no external copyleft-only GPL/LGPL/AGPL crates; for dual-licensed crates such as `self_cell`, RookieView elects the permissive `Apache-2.0` branch; zero `tokio`). Keeping the dependency graph permissive preserves clean solo-maintainer copyright lineage.
- See [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md), [`THIRD_PARTY_LICENSES.txt`](./THIRD_PARTY_LICENSES.txt), and [`ATTRIBUTION.md`](./ATTRIBUTION.md) for third-party component notices and verbatim license texts.
