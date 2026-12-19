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
