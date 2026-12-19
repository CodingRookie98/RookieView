# D-03 许可证追加讨论：商业使用须声明与致谢（2026-12-16）

> 状态: **已确认 → Accepted（2026-12-16 用户：Apache 2.0 and NOTICE）** → [ADR-0003](./0003-open-source-license.md)
> 上游: [2026-12-16 三项决策提案](./2026-12-16-v0.0.1-decision-proposals.md) D-03

## 1. 用户反馈与解读

> 用户原话：**「我们要避免别人商业化我们的代码的时候，他要给出声明和致谢。」**

解读（按此设计，不是律师意见）：**允许商业使用，但商业使用/再分发时必须保留我们的版权声明和可读的致谢归属，不能删掉我们**。不是禁止商用。

原 D-03 的推荐是 `MIT OR Apache-2.0` 双许可。**这个推荐不能很好满足新要求**：双许可下，使用方可以挑 MIT —— MIT 只要求把 copyright notice 和 permission notice 放进副本，不要求保留一个单独的 NOTICE/致谢文件；也不要求显著展示。→ 建议改。

## 2. 修订推荐：D-03b = Apache-2.0 only + 根 NOTICE + ATTRIBUTION 指南

**怎么做（最接近你的诉求、仍是标准开源许可）**：

- 代码许可：**Apache-2.0 only**（不用 MIT 双许可）。`Cargo.toml`: `license = "Apache-2.0"`；仓根 `LICENSE` 放 Apache-2.0 全文。
- 仓根放 **`NOTICE`**（Apache-2.0 §4(d) 的机制）：任何 Derivative Work 再分发必须带上一份可读的 NOTICE 副本（在文档或关于页都可以）。在 NOTICE 写：
  `RookieView — Copyright (c) 2026 RookieView contributors. This product includes software developed by the RookieView project. Any redistribution must retain this NOTICE and the copyright/attribution statements above.`
- `ATTRIBUTION.md` 写“怎么署名”：商业白标/内嵌时，在产品的 About、第三方声明或随附文档显著写 `Based on RookieView — Copyright (c) 2026 RookieView contributors`；修改过文件必须按 Apache §4(b) 标出修改。此处为指南；**真正的硬条件来自 Apache §4(c)(d)+NOTICE**。
- Apache-2.0 原文同时要求：给接收者 LICENSE 副本；改过的文件带“已修改”的显著提示；保留所有 copyright/patent/trademark/attribution notices（§4）。违反=版权侵权，可以直接维权。
- 另：`TRADEMARK.md` 说“RookieView 名字/Logo 不随许可授权，不得暗示我们背书”。
- 文档处照旧 CC-BY-4.0。

**边界（必须诚实说清）**：Apache 的 NOTICE 机制强制的是“**随分发保留归属声明**”，不是“在对方广告里显著感谢”。若你要的是“**对方的广告/官网必须写 thanks**”，标准开源里最接近的是 BSD-4-Clause 的广告条款（不推荐：老、GPL-incompatible、稀用）。一般不把“额外广告义务”塞进现行许可，建议用 NOTICE+ATTRIBUTION 指南达到可执行的最大公约数。

## 3. 选项对比（供你拍板）

| 选项 | 是否满足“商用附带声明/致谢” | 是否 OSI 开源 | 说明 |
|:---|:---|:---:|:---|
| **D-03b A · Apache-2.0 only + NOTICE（推荐）** | ✅ 分发时强制保留 NOTICE，含版权/归属声明；§4(b) 改动标注 | 是 | 专利授权、许可友好；最平衡 |
| B · Apache-2.0 之外再加自定义附加条款（须法务） | ✅ 可写得更强（如广告显著致谢） | 需审查 | 自定义条款可能被认非开源；不建议自己写 |
| C · GPL-3.0-only | ✅ 但要强制公开源码/同许可；超出“要声明致谢” | 是 | 更接近“防闭源商业化”；如果你要防的是“闭源偷卖”可改选 |
| D · BSD-4-Clause | ✅ 广告中必须写 acknowledgment | 是（OSI 认） | 过时、与 GPL 不兼容、社区反感；不推荐 |
| E · 非商业许可/BUSL | 非开源；不能用 OSI license | 否 | 不符合“开源 license” |

**推荐：D-03b 的 A**。若你的真实重点是“别人不能闭源拿去卖”，那应该是 GPL-3.0（不是致谢）——请选择。默认按 Apache-2.0 + NOTICE 理解。**请回复「D-03 同意 Apache-2.0 + NOTICE」或你选 C。**
