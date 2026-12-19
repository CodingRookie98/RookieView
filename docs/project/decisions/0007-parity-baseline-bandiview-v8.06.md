# ADR-0007：功能复刻基线版本锁定为 BandiView v8.06（Build 35311）

> **ADR 控制元数据**
> - **决策编号**: 0007
> - **当前状态**: Accepted
> - **决策所有者**: 用户（2026-12-18 明确要求正式锁定对标版本基线）
> - **决议日期**: 2026-12-18
> - **关联文档**: [长线目标书](../long-horizon-goal.md) · [BandiView 功能矩阵副本](../../reference/bandiview/feature-matrix.md) · [文档核对报告](../../analysis/2026-12-16-bandiview-doc-crosscheck.md) · [UI 规格书（洁净室）](../ui-spec.md) · [路径规划 Roadmap](../roadmap.md)

---

## 1. 背景与问题陈述 (Context)

RookieView 是一个跨多阶段演进（`v0.0.1` → `v0.1.0` → … → `v1.0.0`）的长线复刻工程。若未以正式 ADR 冻结目标对标产品的精确版本号，随着原版 BandiView 未来持续发布 `v8.07+` / `v9.x`，不同轮次的规划者与执行智能体会对「全功能等价（`v1.0.0`）」的分母产生歧义，引发无休止的需求蔓延（Scope Creep）与验收口径漂移。

---

## 2. 裁决内容 (Decision Outcome)

正式锁定 RookieView 到 **`v1.0.0` 全功能等价** 的唯一功能基线版本为：

| 基线字段 | 锁定值（不可随意漂移） |
| :--- | :--- |
| **对标产品与版本** | **BandiView `v8.06`（Professional 完整功能面）** |
| **官方发布日期** | `2026-12-09` |
| **实证构建号 / 文件版本** | `BuildNo = 35311` / `BandiView.exe 8.6.0.1` |
| **冻结需求分母（SSOT）** | [docs/reference/bandiview/feature-matrix.md](../../reference/bandiview/feature-matrix.md)（按 [2026-12-16 文档核对报告 §3–§4](../../analysis/2026-12-16-bandiview-doc-crosscheck.md) 修正口径执行） |
| **洁净室 UI 交互规格** | [docs/project/ui-spec.md](../ui-spec.md)（受 [ui-survey-gate.md](../ui-survey-gate.md) 采集门禁约束） |

---

## 3. 范围锁定与边界红线 (Scope Boundaries)

1. **功能分母严格冻结在 `v8.06`（按 Professional 全功能无阉割口径）**：
   - 包含 `v8.06` 功能矩阵中的全部正版功能域（多格式含 HEIC/AVIF/JXL/EXR/RAW/PSD/CLIP 全幅清晰渲染、色彩管理与 HDR10、双页/漫画/Webtoon、压缩包内看图、动画与幻灯片、批量转换器与 CLI、桌面系统集成等）。
   - **不自动追更 `v8.07+` / `v9.x`**：BandiView 后续版本新增的功能**默认不在 `v1.0.0` 范围内**；若未来确需纳入某项新版特性，必须新建 `Supersedes` 或补充 ADR 并经用户显式批准，严禁任何智能体擅自引入。
2. **洁净室合规排除项（绝不复刻）**：
   - 不复制原版商标、Logo、图标美术素材、私有语言文案或二进制资产；
   - 不复刻原版 Trial/Pro 许可校验机制、付费分辨率降质门控（如 Trial 下的 CLIP 模糊限制）、购买引导弹窗与广告系统。
3. **RookieView 开源自有工程超集（允许超出 `v8.06`）**：
   - 跨平台支持（Linux XDG / 未来 macOS 边界）、开源本地轮转日志与脱敏崩溃报告、Stable/Preview 双频道静态更新机制、以及基于 Mozilla Fluent 的开源社区多语言管理体系（[ADR-0006](./0006-v0.1.0-logging-update-channels-i18n-installer.md)），均属 RookieView 自身开源基础设施，不受 `v8.06` 范围限制。

---

## 4. 对所有智能体的约束效力

- 任何新需求评审、UI 采集门禁校验、测试断言设计或阶段验收，提及「对齐原版 / 功能等价」时，**均特指 `BandiView v8.06 (Build 35311)`**。
- 严禁以互联网上检索到的 `BandiView v8.07+` 或更早 `Honeyview` 的差异行为覆盖本仓库已冻结的 `v8.06` 规格与 [ui-spec.md](../ui-spec.md)。
