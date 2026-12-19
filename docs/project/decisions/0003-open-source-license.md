# ADR-0003：开源许可证采用 Apache-2.0 + NOTICE

- **状态**: Superseded by [ADR-0008](./0008-relicense-gpl-3.0-only.md)（2026-12-19 首次公开发布前切换为 `GPL-3.0-only`）
- **日期**: 2026-12-16
- **决策人**: 用户（2026-12-16 确认「Apache 2.0 and NOTICE」）
- **来源**: [D-03 许可证追加讨论](./2026-12-16-d03-license-followup.md)

## 决策

- **代码许可证：Apache-2.0 only。** `Cargo.toml` 写 `license = "Apache-2.0"`，仓库根放 `LICENSE`（Apache-2.0 全文）与 `NOTICE`。
- **根目录 `NOTICE`** 写入版权与归属声明：`RookieView — Copyright (c) 2026 RookieView contributors. This product includes software developed by the RookieView project. Any redistribution must retain this NOTICE and the copyright and attribution statements above.`
  Apache-2.0 §4(d) 要求：任何 Derivative Work 再分发必须带上该 NOTICE 的可读副本。
- **`ATTRIBUTION.md`**：商业使用/再分发时，在产品 About、第三方声明或随附文档显著写 `Based on RookieView — Copyright (c) 2026 RookieView contributors`；修改过的文件按 §4(b) 显著标注“已修改”。（指南；硬约束来自 Apache §4(c)(d)+NOTICE）
- **`TRADEMARK.md`**：RookieView 名称/Logo 不随许可授权，不得暗示项目方背书。
- 文档：CC-BY-4.0（与代码分开）。
- 贡献：`CONTRIBUTING.md` 要求 DCO `Signed-off-by`，不需要 CLA。
- 第三方依赖：逐项列 `THIRD_PARTY_NOTICES.md`；LGPL 的依赖动态链接并保留可替换性；不复制 GPL 参考代码（见开源参考 §4）。
- 不采用原 D-03 的 `MIT OR Apache-2.0` 双许可（双许可下使用方可选 MIT，不满足“商用须留署名/致谢”）。
- 不采用 GPL-3.0-only（那会强加公开源码义务、超出“署名致谢”的要求）；不采用非开源/自定义许可。

## 后果

- 允许商业使用，但再分发必须保留版权、许可文本与 NOTICE 归属声明，修改需标注。
- Apache-2.0 含明确专利授权，OSI 认可，Rust 生态友好。
- 注意：Apache NOTICE 能强制“随分发保留归属声明”，不能强制对方在广告里公开感谢（那是 BSD-4-Clause 式条款；不采用）。
