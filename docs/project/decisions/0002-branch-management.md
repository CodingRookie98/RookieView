# ADR-0002：分支管理采用 trunk-based（GitHub Flow 轻量版）

- **状态**: Accepted
- **日期**: 2026-12-16
- **决策人**: 用户（接受 D-02 推荐）
- **来源**: [v0.0.1 三项决策提案](./2026-12-16-v0.0.1-decision-proposals.md) D-02

## 决策

- 唯一长期分支 **main**（当前空仓库由 master 改为 main）。main 始终可发版。
- 短生命分支：`feat/<slug>`、`fix/<slug>`、`docs/<slug>`、`chore/<slug>`、`spike/<slug>`，从 main 拉、1–3 天内合、合完删。
- 所有改动走 PR：至少 1 位 reviewer + CI 全绿（`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`）；**Squash merge** 保持 main 线性；PR 标题用 Conventional Commits。
- main 保护：禁止直接 push、禁止 force push。
- 发版：main 的 commit 上打 annotated tag `v0.0.1`，CHANGELOG 同 commit。**不设 develop，不设长期 release 分支**；≥1.0 前不做 release 分支。hotfix：从 main 开 `fix/...`，合入后打 patch tag。
- 可选：大重构用 `git worktree`，普通任务不用。

## 后果

- 流程最少、适合 2–4 人；代价是发布线完全靠 tag 与 CI 记录。
