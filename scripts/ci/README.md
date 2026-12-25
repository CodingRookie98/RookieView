# CI 说明

CI 定义在 [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) 与 [`.github/workflows/release.yml`](../../.github/workflows/release.yml)。

## `ci.yml`

触发：`push` 到 `main`、指向 `main` 的 `pull_request`、`workflow_dispatch`。顶层权限仅 `contents: read`。

| Job | Runner | 内容 |
| :--- | :--- | :--- |
| `windows-x64` | `windows-latest` | `cargo fmt --all -- --check`；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`；`cargo test --workspace --locked`；`cargo build --release -p rv-app --locked` |
| `linux-x64` | `ubuntu-latest` | 安装 `libxkbcommon-dev`、`libwayland-dev`、`libxcb1-dev`、`libfontconfig1-dev`、`libvulkan-dev` 后执行同一组四项命令 |
| `compliance` | `ubuntu-latest` | `cargo deny --locked check`（licenses / bans / advisories / sources）与 `cargo audit` |

注意：`cargo-deny` 的 `--locked` 是子命令前的全局参数，必须写成 `cargo deny --locked check`；`cargo deny check --locked` 在当前 0.22.x 会报 `unexpected argument`。

## 本地 Windows 等效命令

本机 `PATH` 上有 coreutils 的 `link.exe`，会先于 MSVC linker 被 rustc 找到。本地必须通过 MSVC `vcvars64.bat` 激活环境（或直接运行 `scripts/ci/local-check.ps1`，它会把 vcvars 环境导入当前 PowerShell 再按上述顺序调用 cargo）：

```powershell
$env:PATH = "$env:LOCALAPPDATA\vcpkg\downloads\tools\nasm\nasm-2.16.03;" + $env:PATH
pwsh -NoProfile -File scripts/ci/local-check.ps1
```

可覆盖参数：`-VcVars <path>`、`-Cargo <path>`。其中 `avif-decode`（`rav1d`）要求 `PATH` 上存在 **NASM 2.16.x**；本机未放进全局 `PATH` 时，可直接复用 `vcpkg` 目录中的 `nasm-2.16.03`（位于 `%LOCALAPPDATA%\vcpkg\downloads\tools\nasm\nasm-2.16.03` 与 `%VCPKG_ROOT%\downloads\tools\nasm\nasm-2.16.03`）。Linux（WSL2 原生 ext4 工作区）等效命令为先安装 CI 中列出的开发包，再直接执行同一组 cargo 命令。

## 验证状态

- 本机已实跑四项 cargo 门禁与 `cargo deny --locked check`、`cargo audit`；结果记录在各版本验收记录（最新见 [`docs/project/acceptance-v0.1.3.md`](../../docs/project/acceptance-v0.1.3.md)）。
- GitHub Actions（`ci.yml` 与 `release.yml`）已在 `v0.1.2` 与 `v0.1.3` 托管 runner 上实跑通过（见 [`acceptance-v0.1.3.md` §7](../../docs/project/acceptance-v0.1.3.md)）。
- `rust-toolchain.toml` 当前固定 `channel = "stable"`，不是具体版本号；本机实跑版本为 rustc/cargo 1.100.1。

## 开发缓存诊断与清理（`clean-dev-cache.ps1`）

仅检查 `target/` 各子目录体积与 NTFS 压缩状态（只读，不删除任何文件）：

```powershell
pwsh -NoProfile -File scripts/ci/clean-dev-cache.ps1
```

按需清理 dev/IDE 缓存并开启 `target/debug` NTFS 压缩（**保留 `target/release` 产物**）：

```powershell
pwsh -NoProfile -File scripts/ci/clean-dev-cache.ps1 -CleanProfileDev -CleanIdeCache -CompressNtfs
```
