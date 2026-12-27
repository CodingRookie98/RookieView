# ADR-0001：版本号采用 Semantic Versioning 2.0.0

- **状态**: Accepted
- **日期**: 2026-12-16
- **决策人**: 用户（接受 D-01 推荐）
- **来源**: [v0.0.1 三项决策提案](./2026-12-16-v0.0.1-decision-proposals.md) D-01

## 决策

RookieView 的版本号采用 **Semantic Versioning 2.0.0**（SemVer）：版本格式 MAJOR.MINOR.PATCH。

- Git tag 使用 `v` 前缀：`v0.0.1`；Cargo 的 `[workspace.package] version = "0.0.1"` 是唯一来源，不带 v。
- 0.x = 开发预览（API/行为不稳定）：PATCH 只修 bug 不做新功能、不改 schema；MINOR 可做新功能或允许不兼容。
- 1.0.0 起承诺公共契约稳定。
- 预发布使用 `0.1.0-rc.1` / `0.1.0-alpha.1`；0.0.1 不加后缀。build metadata 不进正式 tag。
- 仅达到阶段出口后，在 main 的 commit 上打 annotated tag；CHANGELOG 同 commit 记 `[0.0.1]` 一节。

## 后果

- 版本号可比较、可排序，Cargo/SemVer 生态默认一致。
- 0.x 阶段不承诺兼容性；是否承诺看 1.0.0。

## 2026-12-27 修订（方案 A：严格回归 SemVer 与排期治理）

- **背景**：`v0.3.0` 曾把原生 HDR10/PQ 上屏与 `HDR Settings` 预先安排到 `v0.3.1`（见 [ADR-0012](./0012-v0.3.0-linear-color-pipeline-wave0-and-hdr-staging.md) 的时点安排），但 `v0.3.1` 实际以缺陷修复维护版交付（`BL-070` / `BL-071` / `BL-066` + `BL-073` / `BL-072` / `BL-074` / `BL-069` 注释，[验收记录](../acceptance-v0.3.1.md)）；向 PATCH 位预排新功能不符合本 ADR 的 SemVer 约定。
- **修订决定（方案 A；自 `v0.4.0` 起严格执行，`v0.3.2` 亦按 PATCH 边界仅修缺陷）**：
  1. 严格回归 Semantic Versioning 2.0.0：**严禁向 PATCH 位预排新功能**；PATCH 仅用于纯缺陷修复、安全与性能维护。
  2. 大功能按可独立交付的分期拆分，**每一期各自占用一个独立 MINOR 版本**；`0.x.0` 可按需演进至 `0.10.0+`，不因版本号位数变化改变 SemVer 语义。
  3. 功能范围、优先级与目标版本只以 [docs/project/roadmap.md](../roadmap.md) 为准；**`docs/project/roadmap.md` 是唯一排期真相源**，Backlog 的「建议目标版本」、README 摘要与其他文档不得另立或沿用与之冲突的排期；ADR 只记录架构决策，不构成排期承诺。
  4. `v0.3.2` 按 PATCH 维护补丁定位仅修复已登记缺陷（`BL-075` / `BL-076` / `BL-077`）；自 `v0.4.0` 起新增功能一律进入独立 MINOR，不得在未发布前插入 PATCH 版本。
- **与原决策关系**：本段为 Append-Only 修订，不推翻原决策的 SemVer 2.0.0 选型、tag 规则、`0.x` 预览语义与 `1.0.0` 稳定承诺；仅纠正并收紧 PATCH/MINOR 的内容边界与排期治理口径。
