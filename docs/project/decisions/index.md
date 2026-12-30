# 项目决策索引

- [2026-12-16 v0.0.1 三项决策提案（讨论原始版）](./2026-12-16-v0.0.1-decision-proposals.md) — D-01/D-02 Accepted；D-03 待确认
- [ADR-0001：版本号采用 Semantic Versioning 2.0.0（Accepted；含 2026-12-27 方案 A 修订：自 v0.4.0 起严格回归 SemVer，PATCH 不预排新功能）](./0001-version-numbering.md)
- [ADR-0002：分支管理采用 trunk-based GitHub Flow（Accepted）](./0002-branch-management.md)
- [ADR-0003：开源许可证采用 Apache-2.0 + NOTICE（Superseded by ADR-0008）](./0003-open-source-license.md)
- [ADR-0004：采用 4-Crate 深模块骨架（方案 A）与防测试击穿治理规则（Accepted）](./0004-architecture-and-testing-guardrails.md)
- [ADR-0005：v0.1.0 跨平台渲染引擎、核心扩展接口、更新检测与安装器架构（Accepted）](./0005-v0.1.0-render-update-installer-arch.md)
- [ADR-0006：v0.1.0 公开首发前工程基础设施架构：日志/崩溃、双频道更新、Fluent i18n、安装与卸载规范（Accepted）](./0006-v0.1.0-logging-update-channels-i18n-installer.md)
- [ADR-0007：功能复刻基线版本锁定为 BandiView v8.06（Build 35311）（Accepted）](./0007-parity-baseline-bandiview-v8.06.md)
- [ADR-0008：开源许可证切换为 GPL-3.0-only（保持宽松第三方依赖）（Accepted）](./0008-relicense-gpl-3.0-only.md)
- [ADR-0009：v0.1.2 可扩展设置中心、Ed25519 签名自更新与双语变更说明架构（Accepted，修订 ADR-0006 更新边界）](./0009-v0.1.2-settings-signed-updater-whats-new.md)
- [ADR-0010：v0.2.0 多格式解码架构、动态链接/专利边界、安全隔离与元数据/缩略图方案（Accepted，全量定稿；E-0 实证完成）](./0010-v0.2.0-codecs-safety-metadata-thumbnails.md)
- [ADR-0011：v0.2.3 主包分发可替换 LibRaw 动态库、进程外解码隔离、双维度日志轮转与结构化错误架构（Accepted）](./0011-v0.2.3-bundled-libraw-isolation-and-observability.md)
- [ADR-0012：v0.3.0（方案 A）Wave 0 架构收敛、线性浮点渲染管线、moxcms 色彩管理、截断 JPEG 治理与 v0.3.1 原生 HDR10 分期架构（Accepted；v0.3.1 原生 HDR10 时点已按 2026-12-27 方案 A 改排至 v0.5.0，架构决策仍有效，见 ADR-0001 修订与 roadmap）](./0012-v0.3.0-linear-color-pipeline-wave0-and-hdr-staging.md)
- [ADR-0013：v0.5.0 原生 HDR 呈现路线、GPU 3D LUT、缓存治理、UI 色彩契约与 Ultra HDR 零依赖探测架构（Accepted）](./0013-v0.5.0-native-hdr-3d-lut-and-ultrahdr-probe.md)
- [ADR-0014：v0.6.0 压缩包直看与高级排序——`rv-archive`、类型化 `DocumentRef`、三族内置容器与可选外部 RAR/CBR 管道（Accepted；Wave 0 文档固化）](./0014-v0.6.0-archive-viewing-rv-archive-and-sort.md)
- [D-03 许可证追加讨论（2026-12-16）](./2026-12-16-d03-license-followup.md)
