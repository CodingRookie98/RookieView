# RookieView 项目计划区

当前状态：已发布 **`v0.2.2`**（tag `v0.2.2` @ `4d5bbd0`，见 [验收记录](acceptance-v0.2.2.md)）；**当前活跃开发版本为 `v0.2.3`**（主包分发可替换 `LibRaw 0.22.3` + `rv-codec-host` 进程隔离 + 按日/大小日志轮转 + 脱敏诊断包 + 结构化双语错误；见 [ADR-0011](decisions/0011-v0.2.3-bundled-libraw-isolation-and-observability.md) 与 [实施计划](plans/2026-12-25-v0.2.3-plan.md)）。`gpui::uniform_list` 虚拟滚动与弹窗子 `Entity` 改造排入 **`v0.3.0` Wave 0**。

## 当前计划与待办

- [v0.2.3 实施计划（主包分发 LibRaw 进程隔离 + 日志日轮转/诊断包 + 结构化错误本地化）](plans/2026-12-25-v0.2.3-plan.md) · [ADR-0011](decisions/0011-v0.2.3-bundled-libraw-isolation-and-observability.md)
- [分级验收规范（Tier 0–3）](verification-policy.md)
- [长期需求与待办台账（Backlog，唯一登记表）](backlog.md)

## 规范与架构

- [架构设计文档（方案 A，Accepted）](architecture.md)
- [决策索引（ADR-0001 ~ ADR-0011）](decisions/index.md)
- [工程规范与防踩坑手册](engineering-playbook.md)
- [多智能体协同手册](agent-team-playbook.md)
- [UI 采集门禁规范](ui-survey-gate.md) · [UI 规格书（洁净室）](ui-spec.md)
- [性能基线与测试目标](performance-targets.md)
- [路径规划 Roadmap](roadmap.md) · [长线目标书](long-horizon-goal.md)

## 历史归档（原位只读快照，防破坏历史 ADR 链接；非当前状态）

- [计划总索引](plans/index.md)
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
