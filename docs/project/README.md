# RookieView 项目计划区

当前状态：最新已发布 **`v0.6.0`**（`RELEASED` / 已发布 2027-01-02，`main` @ `9a9b4a7`，annotated tag `v0.6.0`，GitHub Release 与滚动 `update-manifest` 已核验发布，见 [v0.6.0 验收记录](acceptance-v0.6.0.md)）；上一已发布 **`v0.5.0`**（tag `v0.5.0` @ `577889a`，见 [验收记录](acceptance-v0.5.0.md)）。按 2026-12-27 方案 A（[ADR-0001 修订](decisions/0001-version-numbering.md)），下一功能阶段为 `v0.7.0`（Webtoon 漫画模式与 Minimap / `BL-029` ① / `BL-084` / `BL-085`），后续为 `v0.7.0`–`v0.10.0` 独立功能 MINOR 与 `v1.0.0` GA；完整排期见 [Roadmap](roadmap.md)。

## 当前计划与待办

- [v0.6.0 实施计划（RELEASED / 已发布，2027-01-02，`main` @ `9a9b4a7`，tag `v0.6.0`）](plans/2026-12-30-v0.6.0-plan.md) · [v0.6.0 验收记录（RELEASED / 已发布）](acceptance-v0.6.0.md) · [v0.5.0 实施计划](plans/2026-12-29-v0.5.0-plan.md) · [v0.5.0 验收记录（已发布）](acceptance-v0.5.0.md) · [v0.4.1 验收记录（已发布）](acceptance-v0.4.1.md) · [v0.4.0 验收记录（已发布）](acceptance-v0.4.0.md)
- [Roadmap](roadmap.md)（唯一排期真相源：最新已发布 `v0.6.0`，下一功能阶段 `v0.7.0`；`v0.7.0`–`v0.10.0` 为独立功能 MINOR，`v1.0.0` 为等价稳定版 GA）
- [分级验收规范（Tier 0–3）](verification-policy.md)
- [长期需求与待办台账（Backlog，唯一登记表）](backlog.md)

## 规范与架构

- [架构设计文档（方案 A，Accepted）](architecture.md)
- [决策索引（ADR-0001 ~ ADR-0014）](decisions/index.md)
- [工程规范与防踩坑手册](engineering-playbook.md)
- [多智能体协同手册](agent-team-playbook.md)
- [UI 采集门禁规范](ui-survey-gate.md) · [UI 规格书（洁净室）](ui-spec.md)
- [性能基线与测试目标](performance-targets.md)
- [路径规划 Roadmap](roadmap.md) · [长线目标书](long-horizon-goal.md)

## 历史归档（原位只读快照，防破坏历史 ADR 链接；非当前状态）

- [计划总索引](plans/index.md)
- [v0.6.0 实施计划（RELEASED，tag `v0.6.0` @ `9a9b4a7`）](plans/2026-12-30-v0.6.0-plan.md) · [v0.6.0 验收记录](acceptance-v0.6.0.md)
- [v0.5.0 实施计划（RELEASED，tag `v0.5.0` @ `577889a`）](plans/2026-12-29-v0.5.0-plan.md) · [v0.5.0 验收记录](acceptance-v0.5.0.md)
- [v0.3.2 验收记录（RELEASED，tag `v0.3.2` @ `5a3b8cc`）](acceptance-v0.3.2.md)
- [v0.3.1 验收记录（RELEASED，tag `v0.3.1` @ `ca94ec3`）](acceptance-v0.3.1.md)
- [v0.3.0 实施计划（RELEASED，tag `v0.3.0` @ `a354477`）](plans/2026-12-25-v0.3.0-plan.md) · [v0.3.0 验收记录](acceptance-v0.3.0.md)
- [v0.2.3 实施计划（RELEASED，tag `v0.2.3` @ `e7e9d98`）](plans/2026-12-25-v0.2.3-plan.md) · [v0.2.3 验收记录](acceptance-v0.2.3.md)
- [v0.2.2 实施计划（UI 资源生命周期修复与深模块架构重构）](plans/2026-12-23-v0.2.2-refactor-and-ui-lifecycle-plan.md) · [v0.2.2 验收记录](acceptance-v0.2.2.md)
- [v0.2.1 纯加固与大文件瘦身计划](plans/2026-12-22-v0.2.1-hardening-plan.md) · [v0.2.1 验收记录](acceptance-v0.2.1.md)
- [v0.2.0 实施计划（纯 Rust 多格式 + 元数据 + 缩略图胶片条 + 同名分组）](plans/2026-12-20-v0.2.0-plan.md) · [v0.2.0 验收记录](acceptance-v0.2.0.md)
- [v0.1.4 维护补丁计划](plans/2026-12-20-v0.1.4-maintenance-plan.md) · [v0.1.4 验收记录](acceptance-v0.1.4.md)
- [v0.1.3 删除图片计划](plans/2026-12-20-v0.1.3-delete-image-plan.md) · [v0.1.3 验收记录](acceptance-v0.1.3.md)
- [v0.1.2 设置与更新计划](plans/2026-12-19-v0.1.2-plan.md) · [v0.1.2 验收记录](acceptance-v0.1.2.md)
- [v0.1.1 实施计划](plans/2026-12-19-v0.1.1-plan.md) · [v0.1.1 验收记录](acceptance-v0.1.1.md)
- [v0.1.0 缺陷止血与工程基础设施计划（Wave 4.5–6）](plans/2026-12-18-v0.1.0-polish-and-infra-plan.md) · [v0.1.0 主实施计划（Wave 0–4）](plans/2026-12-17-v0.1.0-plan.md) · [v0.1.0 验收记录](acceptance-v0.1.0.md)
- [v0.0.1 MVP 实施方案](plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md) · [骨架重构与长期演进实施计划](plans/2026-12-17-architecture-refactor-and-long-term-plan.md)
- [Wave 4 全量 GUI 黑盒验收总结](acceptance-wave4-summary.md) · [v0.0.1 验收表](acceptance-v0.0.1.md) · [v0.0.1 暂存 Backlog](backlog-v0.0.1.md)
- [S0 技术预检报告](spike-report.md) · [v0.1.0 跨平台渲染与 Tile 原型报告](spike-v0.1.0-report.md)
- [S2 最小查看闭环验收报告](s2-report.md) · [S3 目录导航阶段验收报告](s3-report.md)
- [团队协作与 Worktree 协调方案（历史）](team-coordination.md) · [2026-12-17 会话交接（历史）](handoffs/2026-12-17-handoff.md)
- 阶段证据：[S2 QA JSON](evidence/s2/s2-acceptance.json) · [S3 QA JSON](evidence/s3/s3-acceptance.json) · [S0 证据说明](evidence/s0/README.md)
