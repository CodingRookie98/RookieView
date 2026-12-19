# ADR-0004：采用 4-Crate 深模块骨架（方案 A）与防测试击穿治理规则

- **状态**: Accepted
- **日期**: 2026-12-17
- **决策人**: 用户（2026-12-17 采纳方案 A，授权先固骨架再推进功能开发）
- **关联文档**: [架构设计文档](../architecture.md) · [工程与防踩坑手册](../engineering-playbook.md) · [重构与长期实施计划](../plans/2026-12-17-architecture-refactor-and-long-term-plan.md)

## 背景

在 S0–S3 的 MVP 推进过程中，仓库已经出现了 5 类会随代码量增长而指数恶化的架构裂缝：

1. **空心架构（契约旁路）**：`rv-image` 的 15 项解码/EXIF/上限/防 panic 测试全绿，但 `rv-app` 实际仍调用 `std::fs::read` + GPUI 内置 `Image::to_image_data`，导致全部安全与正确性护栏未在真实产品中生效；`ImageTransform` 同样写完单测未接入 UI。
2. **God Object 倾向**：`rv-app` 的 `RookieView` 混杂会话状态、渲染缓存、交互态与计时埋点，且在 `render()` 内执行同步解码和修改窗口标题，无法对核心编排逻辑进行无头 TDD。
3. **Crate 职责错位**：`rv-ui` 不依赖 `gpui`，反而放了纯视口数学与 CPU 像素循环，而 `rv-app` 全仓直接暴露在 pre-1.0 的 GPUI 0.3.0 变动之下。
4. **领域与外设/UI 耦合**：`DocumentList` 强绑定本地文件系统与 UI 标题文案，既导致纯导航单测被迫读写磁盘，也阻碍未来压缩包/多来源扩展。
5. **GUI 验收脚本膨胀风险**：S2 与 S3 各沉淀了一份近千行 PowerShell 键鼠注入脚本，若按此模式随功能复制，维护成本将迅速反噬研发效率。

## 决策

1. **维持 4-Crate 精简结构，重划清晰职责边界（方案 A）**：
   - `rv-core`（零第三方依赖）：领域模型（`FormatKind`、`DecodedImage`、`ImageError`、`LoadId`）、纯内存 `DocumentList` + 目录发现、视口状态 `ViewportState`、纯 D4 几何状态 `ImageTransform`、统一命令面 `Command`/`Effect`、深模块状态机 `ViewerSession`、以及 object-safe 的 `ImageDecoder` 端口。
   - `rv-image`（依赖 `rv-core` + `image`）：唯一解码实现（`DefaultDecoder`）与像素缓冲变换（`transform_rgba8` / RGBA→BGRA 辅助），真正接入主调用链。
   - `rv-ui`（唯一依赖 `gpui` 的库 crate）：隔离 GPUI 0.3.0 破坏性 API 变更，封装 `RvViewportLite`、视图布局、工具栏、错误提示、标题格式化与输入→`Command` 映射（仅允许使用 `image::Frame`/`RgbaImage` 作为 `RenderImage::new` 载体，严禁调用任何解码器）。
   - `rv-app`（极薄组合根 binary）：CLI 解析、依赖装配、平台桥接（原生文件对话框/拖放）与 `RV_TIMING` 观测埋点，不含任何业务规则。
2. **只设立 3 个真实 Seam**（均具备 ≥2 个真实适配器）：解码端口（`ImageDecoder`）、列表内存模型与发现层分离（`DocumentList::from_paths` vs FS/未来压缩包）、视口呈现层（v0.0.1 `RvViewportLite` vs v0.1.0 `wgpu/D3D12`）。不提前拆 10+ 个空 crate。
3. **确立 5 条防“TDD 测试击穿功能建设”铁律**：
   - 围绕深模块公开接口与业务不变量测试，优先放 `tests/` 外部集成测试目录物理阻断穿透私有实现；
   - 替换而非叠加（Replace, Don't Layer），高层行为覆盖后清理重复浅层实现测试；
   - 多格式/多容器统一走表驱动 Contract Test Suite，严禁按格式复制平行测试；
   - 守住测试金字塔（L1 纯逻辑 ≥80% 且 <2s、L2 无头集成 ~15%、L3 GUI 冒烟 ≤5% 收敛为单一共享 PowerShell 库），重型分配/穷举测试与快测试物理隔离；
   - 组合根防旁路门禁：任何新模块必须接入真实调用链并通过 L2 集成测试才计 DONE。
4. **统一 Workspace Lint 门禁**：根 `Cargo.toml` 启用 `[workspace.lints]`，重点防 `redundant_clone`、`large_enum_variant`、`needless_collect`、`clone_on_copy`、`unwrap_used`（生产代码）；豁免统一用 `#[expect(..., reason = "...")]` 替代 `#[allow(...)]`；CI/本地强制 `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`。

## 后果

- **正面**：核心业务与状态机实现 100% 无 UI、毫秒级 TDD；GPUI 升级与未来 `wgpu/D3D12` 视口替换影响面锁定在 `rv-ui`；轻量执行型智能体可按单任务契约并行/串行编码而不会破坏全局架构。
- **代价与约束**：需投入 1 轮短周期骨架重构（Tasks R1–R6），再接续 S3 余项 E-05；重构完成后须实测验证 T-03（24MP 首帧 ≤ 1000ms）无退化。
- **不推翻项**：保留 ADR-0001（SemVer 2.0.0）、ADR-0002（trunk-based GitHub Flow）、ADR-0003（Apache-2.0 + NOTICE）。
