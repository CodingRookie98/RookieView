# RookieView 团队协作与 Worktree 协调方案（S0 起）

> 2026-12-16 · Lead（root）维护 · 依据 [ADR-0002 分支策略](./decisions/0002-branch-management.md) 与 [v0.0.1 计划](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)
> **📌 常青协同规范已升级沉淀至 [多智能体蜂群与 Git Worktree 协同手册](./agent-team-playbook.md)**（新拉起蜂群/子智能体团队请优先读该手册；本文件保留 S0–S3 历史执行记录与教训留档）。

## 1. 为什么开 worktree

多人（多个子智能体）并行时必须隔离写入面：各自在独立 worktree + 短命分支工作，root 的 `<repo-root>`（main）只由 Lead 合并与维护。当前 main 基线 commit = `50b146b`（2026-12-16）；三个 worktree 均从此分出。

## 2. 角色与权限

- **Lead（root 主会话）**：需求拆解、任务分配、基线维护、最终 diff 审查、跑验收、合并到 main、更新 Active Checkpoint/文档/版本 tag。**只有 Lead 可以改 main、合 PR、打 tag**。
- **Teammate（子智能体）**：只在分配到的 worktree/branch 写；完成一个可独立验收的交付；**commit 到自己分支**（不 push）；回报 commit SHA、改动文件、验证命令与结果、未验证项。不得直接改 main 的共享文件。
- **Reviewer（独立子智能体）**：对 Lead 的合并候选做只读审阅；不修改文件；有阻断项由 Lead 修复或返工。

## 3. S0 并行工作线（每个 teammate 一个 worktree）

| owner | 分支 | worktree | 写入范围（仅这些） | 交付 |
|:---|:---|:---|:---|:---|
| **s0-viewer** | `feat/s0-viewer-smoke` | `<worktrees-root>\s0-viewer` | `crates/rv-app/src/main.rs`, `crates/rv-ui/src/lib.rs`（及新增同目录测试） | **E-00 余项**：24MP 首帧 `Instant` 埋点、最小滚轮缩放（GPUI img scale 版 RvViewportLite），不崩；报告测量 |
| **s0-bench** | `feat/s0-bench-harness` | `<worktrees-root>\s0-bench` | `scripts/bench/**`（新增；可读 crates 但不改） | 可重复的本机性能基准脚本（启动/24MP/内存）；按 [performance-targets](./performance-targets.md) 输出中位/最差值；不夸大 |
| **s0-ci** | `chore/s0-ci-baseline` | `<worktrees-root>\s0-ci` | `.github/workflows/ci.yml`, `scripts/ci/**`（新增） | Windows CI：fmt/clippy/test/build（说明 rust-toolchain/vcvars）；不要求 GitHub 实跑 |
| Lead（root） | `main` | `<repo-root>` | docs、整合、合并、验证 | 整合三条分支、更新报告/验收、签 G0 或指出缺口 |

**当前不做/禁止**：teammate 不得动 `docs/`、`Cargo.toml` 根、`Cargo.lock`、`rust-toolchain.toml`、其他 lane 的文件；不得切换/重置/合并 main；不得 push。

**S0 结果（2026-12-16）**：s0-ci → cherry-pick a8d2af8；s0-bench → 8eae0ef；s0-viewer → 4bac209；三条 lane 均验收合入 main，S0 G0 PASS。对应 worktree 已用 `git worktree remove` 清理；三条分支保留在本地作为审计（未 push）。

## 3.1 S2 并行工作线（2026-12-16 派发，基线 b0f06ce）

| owner | 分支 | worktree | 写入范围（仅这些） | 交付 |
|:---|:---|:---|:---|:---|
| **s2-codec** | `feat/s2-codec` | `<worktrees-root>\s2-codec` | `crates/rv-image/**`, `crates/rv-core/src/**`, `crates/rv-image/Cargo.toml`, `Cargo.lock` | E-02：五格式解码、EXIF Orientation、解码上限/错误类型、正反例测试 |
| **s2-viewer** | `feat/s2-viewer-controls` | `<worktrees-root>\s2-viewer` | `crates/rv-ui/src/**`, `crates/rv-app/src/**` | E-03：fit/1:1、光标锚定滚轮缩放、拖动平移、resize；保留 RV_TIMING/--version |
| **s2-qa** | `feat/s2-qa-harness` | `<worktrees-root>\s2-qa` | `scripts/qa/**` | S2 验收脚本：--version、RV_TIMING 首帧中位/最差、滚轮注入、无残留进程 |
| Lead | main | `<repo-root>` | docs、整合、验收 | 审阅/cherry-pick、跑门禁、更新 checkpoint；新派发/验收后清理 worktree |

**S2 约束**：写入面互斥；s2-codec 可动 Cargo.lock（其他 lane 不可）；s2-viewer 不得动 rv-image；s2-qa 只写 scripts/qa。三者均从 b0f06ce 分出；由 Lead 按 s2-codec → s2-qa → s2-viewer 顺序整合（风险从低到高）。

## 4. 协调规则

1. **分支起点**：全部从 main 的基线 commit（本文件所在 commit）分出；分支名符合 ADR-0002 前缀 `feat/` `chore/`。
2. **文件不重叠**：三条 lane 写入面互斥（见上表）；如果发现需要改范围外文件，**停下报告**，不要私自扩展。
3. **构建**：每个 worktree 自带 `target/`（已被 .gitignore）；Cargo 依赖缓存共享 `%USERPROFILE%\.cargo`。**必须先激活 MSVC**：`call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"`，再调 `%USERPROFILE%\.cargo\bin\cargo.exe`；否则会误用 coreutils link.exe（见 [spike-report](./spike-report.md)）。
4. **提交**：每个 lane 在自己的分支 commit（Conventional Commits；例如 `feat(s0): add minimal wheel zoom`）。不 push。完成后回报 SHA。
5. **整合顺序（Lead）**：s0-ci → s0-bench → s0-viewer（风险从低到高），每次：`git diff main...branch` 审查 → 在该分支/worktree 跑 fmt/clippy/test → 合并到 main（squash merge 或 fast-forward 后清理）→ 跑整体验收。
6. **状态记录**：子智能体只回报；Lead 统一写回 `Active Checkpoint` / spike-report / acceptance 表。任何一条 lane 未完成，不阻塞其他 lane。
7. **G0 签字**：只有 Lead 在 main 复测 24MP 首帧 + 滚轮缩放 + 无崩溃后才把 G0 标 PASS；未签之前不得进 S1。

## 5. 工作树生命周期

- 创建：`git worktree add <path> -b <branch> main`
- 验收后：Lead 合并分支 → `git worktree remove <path>` → `git branch -d <branch>`（清理前确认无未提交改动）。
- 长期：下一阶段（S1+）可重开新的短命 worktree；不保留跨阶段常驻 worktree。


## 3.2 S2 调整（2026-12-16 23:xx）

- `s2-viewer` 子智能体在开始修改前耗尽上下文，worktree 干净、无提交/无文件损失；其 worktree 已移除。
- 将任务缩窄并改为：**s2-viewport**（分支 `feat/s2-viewport-state`，worktree `<worktrees-root>\s2-viewport`，基线 da83648）只负责 `crates/rv-ui/src/**` 的纯视口状态/数学（fit、1:1、光标锚定缩放、平移、resize + 单测）；**GPUI 接入由 Lead 在验收该模型后另做/另派小任务**。
- `s2-codec`、`s2-qa` 继续原 lane（基线 b0f06ce，仅 docs 不同不影响）。


## 3.3 S2 结果（2026-12-16）

- s2-codec `215fe75` → main 62a9bd2（rv-image 五格式/EXIF/上限/测试 15 passed）
- s2-qa `57fa562` → main b54e2f7（S2 验收 harness，QA 4/4 PASS）
- s2-viewer 耗尽上下文无产出；s2-viewport 子智能体 PI_AI_ERROR 失败无产出；E-03 由 Lead 接手实现并直接提交 main cc7a832（rv-ui::ViewportState + rv-app 鼠标/键盘接入 + 8 单测）。
- 所有 S2 worktree 清理（s2-codec/s2-qa/s2-viewport），分支保留作审计。**S2 行为验收 PASS**；UI 同步解码接 rv-image 留 S3+。


## 3.4 S3 并行工作线（2026-12-16 派发，基线 e2cae89）

| owner | 分支 | worktree | 写入范围（仅这些） | 交付 |
|:---|:---|:---|:---|:---|
| **s3-nav** | `feat/s3-navigation` | `<worktrees-root>\s3-nav` | `crates/rv-core/src/**` | E-04 纯核心：collect_images、自然排序、DocumentList（prev/next/first/last/±10/jump/title）与测试 |
| **s3-transform** | `feat/s3-transform-state` | `<worktrees-root>\s3-transform` | `crates/rv-ui/src/**` | E-05 纯状态：ImageTransform（旋转/翻转）、size_after、transform_rgba8、单测 |
| **s3-qa** | `feat/s3-qa-harness` | `<worktrees-root>\s3-qa` | `scripts/qa/**` | S3 验收脚本：12 图临时目录、标题 [i/n]、Home/End/←→/PageUp/PageDown、错误保护、清理 |
| Lead | main | `<repo-root>` | docs、`rv-app/src/**` 集成、整合 | 等 s3-nav/s3-transform API 回来后接进 rv-app，按 E-04/E-05/E-06 验证 |

**S3 约束**：写入面互斥；均从 e2cae89 分出；Lead 在 s3-nav/s3-transform 回报后实现 rv-app 集成，按 s3-nav → s3-transform → s3-qa 顺序 cherry-pick 验收。


## 3.5 S3 结果（2026-12-17）

- s3-nav 842a649 → main e8e0485；s3-transform 86c464d → main a12ab64；s3-qa 5c857e0 → main a72f0f6。
- Lead 完成 rv-app 集成：bbc328c、050e4a3、7679701。S3 QA 4/4 PASS；S2 回归 4/4 PASS；workspace 42 tests 全过。
- S3 余项 E-05：旋转/翻转 UI 集成、Ctrl+O/拖放未做；ImageTransform 纯状态已交付。
