# Rust Debug 编译缓存硬盘占用问题社区调研与 RookieView 落地配置报告

> **文档控制**
> - **调研日期**: 2026-12-25
> - **工具链基线**: `rustc 1.100.1` / `cargo 1.100.1`（`rust-toolchain.toml` 锁定 `stable`，Workspace `v0.2.2`）
> - **项目背景**: RookieView 依赖图包含 `gpui`、`wgpu`、`resvg`、`jxl-oxide`、`hayro-jpeg2000`、`rav1d`、`windows-sys` 等重型图形/解码依赖；在 `v0.2.2` 验收期曾实测宿主 Windows `target/debug` 膨胀至 **103.9 GiB**（外加 WSL2 `ext4.vhdx` 218 GB）导致 D 盘写满（见 [v0.2.2 验收记录 § 环境注记](../project/acceptance-v0.2.2.md)）。
> - **关联文件**: [`Cargo.toml`](../../Cargo.toml) · [`clean-dev-cache.ps1`](../../scripts/ci/clean-dev-cache.ps1) · [工程规范手册 §1.3](../project/engineering-playbook.md#13-构建缓存体积治理与清理守则)

---

## 1. 核心定论：问题解决了吗？

**截至 2026 年 12 月底，Rust 项目 `target/debug` 占用硬盘空间过大的问题在默认配置下尚未彻底解决。**

官方在 2025–2026 年完成了“全局下载缓存自动 GC”和“构建目录底层架构铺路”，但针对**活跃项目内部目录膨胀**与**多项目/多工作区重复编译**的自动空间治理，目前仍处于 Nightly 实验或立项设计阶段：

1. **已彻底解决（Stable）**：仅 **`$CARGO_HOME` 的全局下载包/索引/解压源码缓存**。Rust **1.88.0**（2025-06-26）已默认启用自动 GC（`cache.auto-clean-frequency = "1 day"`，网络资源 3 个月 / 本地生成物 1 个月未用自动清理）——**但它不会清理项目级 `target/` 或 `build-dir`**。
2. **已完成架构底座（Stable）**：
   - **Rust 1.91.0**：稳定 `build.build-dir`，支持将中间产物（`deps/`、`incremental/`）与最终二进制（`target-dir`）分离（默认仍等同 `target-dir`）。
   - **Rust 1.100.0**（2026-11）：稳定 `build-dir` Layout v2（[`rust-lang/cargo#17354`](https://github.com/rust-lang/cargo/pull/17354)），按构建单元隔离目录并消除哈希碰撞。
   - **Cargo 1.99.0**：在 `CI` 环境变量下默认关闭增量编译（[`rust-lang/cargo#17220`](https://github.com/rust-lang/cargo/pull/17220)）。
   - **Rust 1.101.0**（2026-12-24）：稳定 `build.profile` 与 `profile.trim-paths`。
3. **尚未解决的核心痛点（Nightly / Open）**：
   - **活跃项目内单元级 GC（`per-unit GC`）尚未落地**：切换 `rustc` 版本、`--features`、`RUSTFLAGS` 或目标三元组产生的旧构建单元永不自动删除；[`cargo#17889`](https://github.com/rust-lang/cargo/issues/17889)（2026-12-10 刚被 `S-accepted`）、整目录 GC（[`#13136`](https://github.com/rust-lang/cargo/issues/13136)）与手动 `-Zgc`（[`#12633`](https://github.com/rust-lang/cargo/issues/12633)）均未进入 Stable。
   - **`dev` 默认裁剪 debuginfo 已回退至仅 Nightly**：1.102 周期曾尝试通过 [`#17518`](https://github.com/rust-lang/cargo/pull/17518) 将 `dev` 默认设为 `debug = "line-tables-only"`，因破坏调试器局部变量查看体验（[`#17788`](https://github.com/rust-lang/cargo/issues/17788)），已由 [`#17797`](https://github.com/rust-lang/cargo/pull/17797) 限制为 **Nightly only**；Stable 仍默认输出完整调试信息。
   - **跨工作区去重与编译复用仍在早期阶段**：`-Zshared-object-storage`（[`#17512`](https://github.com/rust-lang/cargo/pull/17512)，2026-12-07 合并）仅在 Nightly 提供硬链接/reflink 存储去重且**不跳过编译**；真正的跨项目编译结果复用（[`#5931`](https://github.com/rust-lang/cargo/issues/5931)）仍在路线图中。
   - **Linux / macOS 平台细节未闭环**：Linux 默认仍为 `split-debuginfo = "off"`、DWARF v4 且无内置 zstd 压缩（[`internals#20039`](https://internals.rust-lang.org/t/pre-mcp-set-compressed-debug-sections-zstd-as-the-default-for-linux/20039) 未被采纳为默认）；macOS 默认 `unpacked` 模式自 1.88 起存在 `*.rcgu.o` 泄漏问题（[`rust#161824`](https://github.com/rust-lang/rust/issues/161824) / [`#167153`](https://github.com/rust-lang/rust/issues/167153)）。

---

## 2. 膨胀五大根因与官方/社区方案横向对比

社区（Reddit `r/rust`、URLO、IRLO、GitHub Discussions、V2EX、知乎）总结的五大膨胀源与 RookieView 高度吻合：
1. **Debuginfo 占比过半**：默认 `dev` 为所有上游依赖与每个测试/示例二进制生成完整 DWARF/PDB。
2. **多特征/多工具链版本 `deps/` 堆积**：`clippy --all-targets --all-features`、`test --workspace`、`rustup update` 产生不同指纹副本且从不自动回收。
3. **`incremental/` 快照膨胀**：按绝对路径与编译会话持续累加（大型项目或高频重构可占总量 30%–50%）。
4. **Metadata 双份存储**：`.rlib` 内嵌元数据与 `.rmeta` 磁盘双写（Nightly 正在测试 `-Zembed-metadata=no`）。
5. **IDE 与终端互相触发重编（Configuration Flapping）**：`rust-analyzer` 与命令行 `cargo` 共用 `target/` 时，环境变量或 feature 差异导致反复全量重编与文件锁阻塞。

### 缓解方案效果与代价对照表

| 方案类别 | 具体做法 | 减容效果（实测参考） | 状态 | 代价与常见坑点 |
| :--- | :--- | :--- | :---: | :--- |
| **仅剥离依赖 Debuginfo** | `[profile.dev.package."*"] debug = false` | 通常省 **30%–50%** | **Stable** | 无法单步查看**第三方依赖内部**局部变量；本仓 `rv-*` 调试不受影响 |
| **全仓改行号表** | `[profile.dev] debug = "line-tables-only"` | `-19% ~ -50%`（多独立测试项目降幅偏小） | **Stable** | 保留 panic 行号与 profiling 符号，但调试器无法查看本仓局部变量 |
| **按需关闭增量编译** | `CARGO_INCREMENTAL=0` | 砍掉 `incremental/`（约 **-34%**） | **Stable** | 拖慢本地二次热编，仅建议 CI / 一次性批量构建 / 多 worktree 临时任务使用 |
| **按目标/时间清理** | `cargo clean --profile dev`、`cargo-sweep`、`cargo-clean-all`、`kondo` | 单次可清 **数十 ~ 400+ GiB** | **Stable** | `cargo-sweep` **不删 `incremental/`**（[#50](https://github.com/holmgr/cargo-sweep/issues/50)）；`cargo-cache` 只清 `~/.cargo` |
| **IDE 缓存隔离** | `"rust-analyzer.cargo.targetDir": true` | 会额外多占一份 `check` 缓存 | **Stable** | 消除终端与 IDE 锁冲突及互相触发重编的隐性爆炸 |
| **文件系统透明压缩** | Windows NTFS `compact /c`；Linux Btrfs/ZFS `zstd` | NTFS **省 50%+**；`zstd` 实测 **-67.7%** | **OS 原生** | 轻微 CPU 开销；**Win11 Dev Drive (ReFS) 无压缩省盘能力**；WSL2 需手动压缩 `vhdx` |
| **macOS APFS CoW 克隆** | 目录级 `clonefile` 预热多 worktree `target/` | 40.8 GB 物理增量仅 **17.6 MB** | **macOS** | 避免逐文件 `cp -cR`；注意避开 `rust#161824` |
| **全局共享 `CARGO_TARGET_DIR`** | 所有仓库指向同一目录 | 理论少编通用依赖 | **不推荐** | 并发文件锁死锁、参数微调即失效、`cargo clean` 误删全部项目 |
| **`sccache` 缓存编译** | `RUSTC_WRAPPER=sccache` | **不省单机总空间** | **不推荐用于省盘** | `~/.cache/sccache` 与 `target/` 双份占盘，且不缓存 `incremental`/二进制 |
| **换链接器（`lld`/`mold`/`wild`）** | Rust 1.90 Linux 默认 `rust-lld` 等 | **几乎不省硬盘空间** | **仅提速** | 只降链接时间与内存；压体积需 `-Wl,--compress-debug-sections=zstd`（旧工具链兼容风险） |

---

## 3. 在 RookieView 项目中的落地决策与已应用配置

结合 RookieView 当前的工程约束（Windows MSVC 主力 + WSL2 `ubuntu_dev` 移植验收 + GitHub Actions `ci.yml`/`release.yml` + 统一单工作区/D 盘偏好），已将最安全高收益的最佳实践直接落地到仓库：

### 3.1 已应用的仓库改动

1. **`Cargo.toml` — 剥离第三方依赖 Debuginfo，保留自研 Crate 完整调试符号**
   ```toml
   [profile.dev.package."*"]
   debug = false
   ```
   - **依据**：依 Cargo 官方 Profile 覆盖规则，`package."*"` 仅作用于非工作区成员（`gpui`、`wgpu`、`resvg`、`jxl-oxide`、`hayro-jpeg2000`、`rav1d`、`windows-sys`、`ring` 等两百余个外部 crate），而工作区 5 个成员 crate（`rv-core` / `rv-image` / `rv-render` / `rv-ui` / `rv-app`）**继续保留完整 debuginfo**；同时 `[profile.test]` 自动继承该配置，`cargo test --workspace` 与 `cargo clippy --all-targets` 均受益。
   - **未采用高风险项说明**：
     - 未全局设置 `split-debuginfo = "unpacked"`：MSVC 不支持 `unpacked`（会导致 Windows 编译报错），且 macOS 存在 `rust#161824` 泄漏问题；
     - 未在 `Cargo.toml` 写入 `trim-paths`：该选项于 Rust 1.101.0（2026-12-24）才稳定，当前本机与开发手册基线为 `1.100.1`；
     - 未在 `[profile.dev]` 强制开启 `opt-level = 1` 或 `debug = "line-tables-only"`：避免改变冷编耗时或剥夺 `rv-*` 局部变量断点调试能力（若个人极限省盘，可按需在本地临时配置）。

2. **`scripts/ci/clean-dev-cache.ps1` — Windows 安全清理与 NTFS 压缩助手**
   - 默认只读展示 `target/` 各子目录体积与 NTFS 压缩状态（零误删风险）；
   - 支持 `-CleanProfileDev`（调用 `vcvars64.bat` + `cargo clean --profile dev`，**严格保留 `target/release` 供 QA/发布脚本复用**）、`-CleanIdeCache`（清理 `target/rust-analyzer` 与 `target/flycheck*`）、`-CompressNtfs`（对 `target/debug` 开启 NTFS 透明压缩 `compact /c`）及 `-SweepInstalled` / `-SweepDays <N>`。

3. **工程规范同步**：已在 [工程规范与防踩坑手册 §1.3](../project/engineering-playbook.md#13-构建缓存体积治理与清理守则) 与 [`scripts/ci/README.md`](../../scripts/ci/README.md) 登记本地 Windows / WSL2 缓存治理红线；同时建议开发者在**用户级** VS Code 配置（不提交 `.vscode/settings.json` 入库）开启 `"rust-analyzer.cargo.targetDir": true` 以避免 IDE 与终端互踢重编。

### 3.2 为什么不在仓库级 `.cargo/config.toml` 硬编码 `build.build-dir`？

- 若在仓库提交 `.cargo/config.toml` 将 `build-dir` 指向 `{cargo-cache-home}/build/{workspace-path-hash}`：
  1. Windows 上 `{cargo-cache-home}` 默认位于 **C 盘**（`%USERPROFILE%\.cargo`），会把数十 GB 的编译缓存从容量更大的 D 盘工作区转移到 C 盘；
  2. `.github/workflows/ci.yml` 的 `actions/cache@v4` 仅缓存仓库内 `target`，路径切走会导致 CI 缓存失效。
- 若开发者个人希望将中间产物统一移至 D 盘特定压缩目录，可通过用户级环境变量 `CARGO_BUILD_BUILD_DIR` 或用户级 `~/.cargo/config.toml` 显式指定到 D 盘路径，切勿让所有工作区共用同一无 hash 路径。

---

## 4. 一手参考来源

- **官方发布与文档**：
  - [Rust 1.88.0 (`$CARGO_HOME` 自动 GC)](https://blog.rust-lang.org/2025/06/26/Rust-1.88.0/) · [Cargo Global Caches Reference](https://doc.rust-lang.org/cargo/reference/config.html#global-caches)
  - [Rust 1.90.0 (`rust-lld` Linux 默认)](https://blog.rust-lang.org/2025/09/18/Rust-1.90.0/)
  - [Rust 1.100.0 (`build-dir` Layout v2)](https://blog.rust-lang.org/2026/11/12/Rust-1.100.0/#reducing-cargo-cache-collisions) · [Cargo Profiles Overrides](https://doc.rust-lang.org/cargo/reference/profiles.html#overrides) · [Cargo `build-dir`](https://doc.rust-lang.org/cargo/reference/config.html#buildbuild-dir)
  - [Rust 1.101.0 (`build.profile` 与 `trim-paths`)](https://blog.rust-lang.org/2026/12/24/Rust-1.101.0/)
  - [Inside Rust: Experiment in reducing target directory size on nightly (2026-08)](https://blog.rust-lang.org/inside-rust/2026/08/18/reducing-target-dir-size-on-nightly)
  - [2026 Project Goal: Target directory size reduction](https://goals.rust-lang.org/2026/target-dir-size.html) · [Cross-workspace cache](https://goals.rust-lang.org/2026/cargo-cross-workspace-cache.html)
- **关键 Issue / PR**：
  - [`rust-lang/cargo#17889`](https://github.com/rust-lang/cargo/issues/17889)（活跃 `per-unit GC`）· [`#13136`](https://github.com/rust-lang/cargo/issues/13136)（整目录 GC）· [`#12633`](https://github.com/rust-lang/cargo/issues/12633)（`-Zgc`）
  - [`#17512`](https://github.com/rust-lang/cargo/pull/17512) / [`#17453`](https://github.com/rust-lang/cargo/issues/17453)（`-Zshared-object-storage`）· [`#5931`](https://github.com/rust-lang/cargo/issues/5931)（跨工作区缓存复用）
  - [`#17518`](https://github.com/rust-lang/cargo/pull/17518) / [`#17788`](https://github.com/rust-lang/cargo/issues/17788) / [`#17797`](https://github.com/rust-lang/cargo/pull/17797)（`dev` 默认 `line-tables-only` 限仅 Nightly）
  - [`rust-lang/rust#161824`](https://github.com/rust-lang/rust/issues/161824) / [`#167153`](https://github.com/rust-lang/rust/issues/167153)（macOS `*.rcgu.o` 泄漏）· [`IRLO #20039`](https://internals.rust-lang.org/t/pre-mcp-set-compressed-debug-sections-zstd-as-the-default-for-linux/20039)
- **社区实测与讨论**：
  - [r/rust: Pain point of rust（epage 剖析共享 `target-dir` 缺陷）](https://www.reddit.com/r/rust/comments/1perari/pain_point_of_rust/)
  - [rust-analyzer#22260: Debugging rust-analyzer rebuilds](https://github.com/rust-lang/rust-analyzer/discussions/22260)
  - [Kobzol: Reducing Cargo target directory size](https://kobzol.github.io/rust/rustc/2025/06/02/reduce-cargo-target-dir-size-with-z-no-embed-metadata.html)
  - [r/rust: Btrfs zstd (38.7GB → 12.5GB)](https://www.reddit.com/r/rust/comments/1bms2gj/media_ran_out_of_disk_space_on_my_1tb_machine_a/) · [NTFS compression](https://www.reddit.com/r/rust/comments/1afkcmy/any_ways_of_reducing_size_of_build_artifacts/) · [Windows Dev Drive](https://www.reddit.com/r/rust/comments/1q06mhz/using_dev_drive_on_windows_what_is_the_setup/) · [WSL2 vhdx pitfall](https://www.reddit.com/r/rust/comments/1w8yj6b/reminder_to_cargo_clean/) · [APFS clonefile](https://www.reddit.com/r/rust/comments/1yec8av/warming_a_408_gb_rust_target_across_parallel_git/)
  - [r/rust: cargo-clean-all & cargo-sweep](https://www.reddit.com/r/rust/comments/1ut2q7g/shout_out_to_cargocleanall_and_cargosweep/) · [V2EX: Rust 硬盘占用讨论](https://global.v2ex.com/t/1154460) · [知乎: 一个 Rust 项目吃掉 75GB 硬盘？](https://zhuanlan.zhihu.com/p/2055210940698735210)
