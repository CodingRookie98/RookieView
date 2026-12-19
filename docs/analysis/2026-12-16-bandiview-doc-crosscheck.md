# BandiView 两份调研文档核对报告

> **文档控制**
> - **文档编号**: ANALYSIS-ROOKIEVIEW-CROSSCHECK-2026-12-16
> - **版本**: V1.0.0
> - **核对日期**: 2026-12-16
> - **文档状态**: Final（评估基线）
> - **输入 A**: `<external-research-repo>/docs/reference/product/feature-matrix.md` — 《BandiView 功能矩阵》v8.06 基线（2026-12-12）
> - **输入 B**: `<external-reports-repo>/reports/bandiview_research_20261212/research_report_20261212_bandiview_open_source_alternative.md` — 《BandiView 功能调研与开源替代评估》（2026-12-12）
> - **交叉参考**: `release-baseline.md`、`license-patch-verification.md`、`reverse-engineering-difficulty-reassessment.md`、`close-report.md`（bandiview-craft，均为 2026-12-15 结项版）

## 1. 核对结论（先看）

1. **两份文档的核心事实一致，无硬性冲突。** 产品身份、v8.06（Build 35311）基线、Trial/Pro 授权矩阵、主要付费门控、HDR 格式清单与压缩包/格式大类均可逐项对上。A 是可追溯的**事实主表**（含本地静态观测），B 是基于 33 个来源的**叙述性摘要**，可直接引用，但不能替代 A 的细度。
2. **B 是 A 的“筛选版改写”。** B 只覆盖 A 的部分事项，且省略了 A 的本地静态观测计数（64 个图像扩展名 token、48 个压缩包 token、`English.lang` 的 250 条 `CMD_*`、37 个 `.lang`、完整版本历史）。B 未出现与 A 相反的数字；省略不等于冲突。
3. **核对发现 3 个需要修的口径问题（§3）**：HEIC/CLIP 的 Trial 措辞“受限”与“不支持”混用；A 的扩展名 token 计数与正文清单对不上（47≠48、64 无重复却写“含重复共 65”）；B 的 Webtoon“对比表放专业版列”的反证与已存档矩阵正文不一致。
4. **有 3 条旧说法已被 2026-12-15 结项证据推翻/限定（§4），工程口径不得沿用**：最关键的是 CLIP 模糊的“非兼容模式保存”归因已被证伪——同一份样本在 8.0 Pro 参照实现上清晰、在 8.06 Trial（强制全量渲染）上仍模糊，属**与 Pro 状态耦合的质量门控**。其次，HDR10 实际输出只做到“路径触发、未仪器验证”；补丁后的应用仍报告 Trial，完整 Pro 许可状态未达成。
5. **数字复算**：`langs` 目录 37 个 `.lang`、`English.lang` 的 `CMD_*` 行 250 行，与 A §5 一致（本次抽检复算）。A §3.3 正文列出的压缩包 token 按 `、` 切分为 47 个、去重 47 个（不是 48 个）；A §3.4 图像 token 64 个、去重 64 个（不存在“共 65”的重复）。两处“唯一 token”前半数与列表一致，**括号里的“含重复共”数不能复算**。

## 2. 核心断言逐项对照（抽检 22 项）

| # | 断言 | A 功能矩阵 | B 调研报告 | 核对 |
|:--:|:---|:---|:---|:---|
| 1 | 产品名 / 厂商 | BandiView / Bandisoft International Inc. | 同 | ✅ 一致 |
| 2 | 最新稳定版与日期 | v8.06 / 2026-12-09 | v8.06 / 2026-12-09 | ✅ 一致 |
| 3 | 支持平台 | Windows 10/11（64-bit，x64 + ARM64） | Windows 10/11 64 位 | ✅ 一致 |
| 4 | 本地实例 | BuildNo 35311，BandiView.exe 8.6.0.1 | 未提（仅方法论提版本基线） | A 独有，无冲突 |
| 5 | 授权模式 | 共享软件：Trial 个人非营利免费、商业限时评估；Pro 一机一授权 | 同 | ✅ 一致 |
| 6 | 最大分辨率 | Honeyview 23,170×23,170；Trial/Pro 无限制 | Trial/Pro 无限制 | ✅ 一致 |
| 7 | HDR 输出归属 | 仅 Pro；Trial 的 HDR 图以 SDR 显示 | 同 | ✅ 一致 |
| 8 | HDR 格式清单 | 10 类：Ultra HDR JPEG、AVIF、EXR、JXR、HEIC、HDR PSD、HDR DDS、HDR JXL、HDR PNG(cICP)、Radiance HDR | 同（同 10 类） | ✅ 一致 |
| 9 | RAW / HDR TIFF 的 HDR 输出 | 不支持，SDR 显示 | 同 | ✅ 一致 |
| 10 | HEIC/CLIP 的版本归属 | 仅 Pro | 仅 Pro | ✅ 一致；§2.1 的“受限”措辞另见 §3 |
| 11 | Webtoon | Trial 可用但持续显示付费提示；Pro 完整 | 同 | ✅ 一致 |
| 12 | 批量转换器 | Trial 慢速；Pro 10×；HEIC→任意、CLIP→任意、任意→AVIF | 同 | ✅ 一致 |
| 13 | 压缩包核心格式 | ZIP、RAR、7Z、LZH、TAR、CBR、CBZ + ALZ、EGG、CAB、TGZ、LHA、ISO、UDF、ZPAQ、ZIPX、ZSTD 等 | 同 | ✅ 一致 |
| 14 | 照片文件夹上限 | 20 | 20 | ✅ 一致 |
| 15 | 图像扩展名 token | 64 个唯一 token（含重复共 65，**复算不符，见 §3**） | 未提 | A 独有 |
| 16 | 压缩包扩展名 token | 48 个唯一 token（含重复共 51，**复算不符，见 §3**） | 未提 | A 独有 |
| 17 | 命令面统计 | `English.lang` 250 条 `CMD_*`；37 个 `.lang` | 未提 | A 独有（本次复算一致） |
| 18 | 扩展格式覆盖 | AVIF、JXL、EXR、QOI、ICO、SVG、新 RAW、动画 AVIF | 同 | ✅ 一致 |
| 19 | 视图模式 | 含“适合高度”（v7.12）、智能双页、Webtoon、拉伸小图像等 | 列了主要项，漏“适合高度”等 | B 摘要省略，无冲突 |
| 20 | 专业位图格式 | PSD/PSB、DDS、JXR/HDP/WDP、TIFF/TIF、J2K/JP2/JPC/J2C、WebP、BPG、QOI、ICO、EXR、JXL、AVIF/AVIFS、SVG | 只列到 PSD、DDS、JXR、WebP、J2K、JP2、TIFF 等；漏 PSB、JPC/J2C、HDP/WDP、AVIFS、PBM | B 摘要省略，无冲突 |
| 21 | PSD 兼容性条件 | PSD/PSB 须开 “Maximize PSD and PSB File Compatibility” 才完整 | 未提该条件 | B 有条件遗漏 |
| 22 | HDR 的硬性条件 | Windows 10/11、HDR10 显示器、支持 HDR 的显卡、Windows HDR 已开、BandiView PRO、HDR 输出=开启/自动、视频输出=DirectX | 只列前 4 项 + DirectX | B 漏了 BandiView PRO、HDR 开关状态等必需条件 |

> 说明：“✅ 一致”= 数值/事实可对上；“B 摘要省略/条件遗漏”= 不冲突但引用时须回 A 补齐；“A 独有”= A 的本地静态观测，B 没有对应条目。

## 3. 需要统一/修正的口径（按优先级）

### C-01（P1）HEIC/CLIP 的 Trial 状态措辞不一致 → 统一为“Trial 不可用”

- A §2 主矩阵：HEIC 与 CLIP 的 Trial 列是 **“—”**，Pro 列是“支持”。
- A §2.1 付费门控清单却写：HEIC/HEIF/HIF 查看 **“受限”** / “完整查看”；CLIP STUDIO PAINT 查看 **“受限”** / “完整查看”。
- B Finding 3 表：HEIC（HEIF/HIF）、CLIP **“不支持”** / “支持”。
- **判定**：三处说的是同一事实，但“受限”暗示部分可用，容易被工程师误读为“Trial 能看低清 HEIC”。按 A §2 主矩阵的原始符号，Trial 应为**不可用**。建议统一写作“Trial 不可用（—）；Pro 支持”。（官方帮助的 Trial “受限”一词只是网页概括，不应进需求表。）

### C-02（P1）A §3.3 / §3.4 / §5 的 token 计数对不上正文清单

| 位置 | 原文声明 | 按正文列表复算 | 差 |
|:---|:---|:---|:---|
| A §3.3 本地容器 token | 48 个唯一 token（含重复共 51） | 按 `、` 切分：47 个 token，去重 47 个，0 重复；**且清单里没有 `iso`**（同节上文明列 ISO 支持） | −1；重复数 0 无法复现 51 |
| A §3.4 本地图像 token | 64 个唯一 token（含重复共 65） | 64 个 token，去重 64 个，0 重复 | 唯一数对；“含重复共 65”复算无据 |
| A §5 命令面 | 250 条 CMD_*；37 个 .lang | 实测 `English.lang` 的 `CMD_*` 前缀行 250 行；`langs` 37 个 `.lang` | ✅ 可复算，一致 |

- **判定**：`48 个唯一 token / 64 个唯一 token` 的“唯一”号可以保留（分别取 47、64 的清单枚举值需注明）；“含重复共 51/65”的两项不能从原文复算，应删除或重跑 token 提取脚本后再写。§3.3 清单疑漏 `iso`，应补；补后 48 个能自洽，但“含重复 51”仍有 3 个重复找不到。
- **建议**：在引用 token 数时写“可枚举 47 个（文档自称 48，待脚本重跑）”，不要把 48 当硬数据用于工程量外推。

### C-03（P2）B 的 Webtoon“反证”与存档矩阵不一致

- B 的《Counterevidence Register》说“BandiView 版本对比表把 Webtoon 放在专业版列，帮助页说试用版可用但显示付费提示”。
- 但 A §2 的 3 版本表的 Webtoon 行明确把 Trial 列写成“可用，但画面中央持续显示付费提示”、Pro 列“完整可用”；A §2.1 同。
- **判定**：已存档的 A 全文找不到“对比表把 Webtoon 放专业版列”的支持。该条反证不能作为证据；以 A §2/§2.1 与 Webtoon 帮助页一致版本为准：**Trial 可用，但持续显示付费提示**。若必须引用原网页，需回原 URL 核，不引用这条二手说法。

### C-04（P2）B 的摘要遗漏会影响实施判定的条件（必须回 A 补）

- 漏 **PSD/PSB 的 “Maximize PSD and PSB File Compatibility”** 前置条件（不满足时可能无法完整预览/转换）。
- 漏 **HDR 的必需条件**：A §3.2 的“HDR 输出设为开启/自动”与 §4.2 的“Windows HDR 校准（v8.02）”；B 2.4 已列 Windows 10/11、HDR10 显示器、支持 HDR 的显卡、Windows HDR 设置、视频输出 DirectX（并已在 2.4 首句说明 HDR 输出是专业版付费功能）。
- 漏 **ICC 的具体模式**（不转换/sRGB/显示器）与 ICC 快捷键循环（v8.05）——B 2.6/3 表只有一句“多显示器色彩管理（ICM）”，需要在 A §4.2 补三模式清单。
- 这些不是“错”，但 B 是面向“有没有开源替代”的问题写成，不是需求规格。做工程基线**以 A 为唯一需求源**，B 只能当背景。

## 4. 已被 2026-12-15 结项证据修正/限定的条目（工程口径必须用新结论）

| # | 旧说法（A/B 或 12-12 时点） | 12-15 实测/结项结论 | 工程影响 |
|:--|:---|:---|:---|
| 1 | A §3.1 官方说明：CLIP 未以兼容模式保存且 >2000×2000 会缩到 2000×2000 内显示；A §7 与补丁报告初版说“.clip 样本低清预览，需兼容模式样本” | **被推翻（对该样本）**：8.06 Trial 未打补丁=预览路径中心模糊；Trial + `0x26C2A8=3` 强制全量渲染仍模糊；8.0.0.1 Pro 参照实现全量渲染=清晰全幅。结论：模糊是 **与 Pro 状态耦合的质量门控**（可能是 Trial 下解码分辨率上限），不是格式/容器问题。另：`bv.exe` CLI 在 Trial 下可解出 928×647 清晰 JPEG → 解码器无上限，门控在查看器路径 | 不要把 CLIP 归为“文件格式兼容性”的编解码问题；它是**许可状态质量门控** + 专有格式解析两层；复刻时按“完整 CLIP 渲染”独立必做项处理（无许可门控的新实现应直接全量渲染） |
| 2 | A §3.2 与 B 2.4 的 HDR “支持 HDR10 输出”为官方声明 | 本机只确认：DisplayConfig advanced color supported/enabled（当前 bits_per_channel=8、SDR white 6000）；`hdrMode=1`、`videoOutput=0`、`useAdaptiveHDRToneMapping=1`；`tree.hdr` 显示明显变亮。无 HDR 采集/色度计 → **PARTIAL / 未仪器验证**（不能声称 HDR10 通过） | 需求可以写“按官方 HDR10 规格实现”，验收要单独做仪器级方案；不要把“官方支持”当作“已在本机验证” |
| 3 | 补丁后“功能解锁”的预期（A §7 补丁验证补充） | 补丁后应用仍显示 `BandiView (Trial)`；查看层通知遮罩、转换器皮肤遮罩已解除（HEIC/HIF 查看 PASS、Radiance HDR 查看 PASS SDR、Webtoon PASS、转换器 GUI/CLI 输出 PASS）；**完整 Pro 许可状态未达成**；CLIP 查看 PARTIAL；HDR10 PARTIAL；转换器 10× 速度未基准 | 复刻需求不要照搬“原版补丁已全解锁”的叙事；功能清单是产品应实现的，但原项目状态是部分达成 |

补充一个事实口径：A §7 提到“HDR 输出路径可在 HDR 显示设置下触发，但实际 10-bit PQ/HDR10 未仪器验证。详见补丁验证报告”；B 自己也在 Limitations 写明“未在目标 Windows 机器上安装并逐项实测”。B 的“已证实（官方）”只能理解为**官方文本已证实**，不是实测。

## 5. 证据等级与后续引用规则

| 等级 | 来源 | 用法 |
|:---|:---|:---|
| L1 实测/本地静态 | bandiview-craft 的补丁验证报告、结项报告、`artifacts/evidence/`（含哈希/截图/日志） | 最高可信；但注意其“未达成/PARTIAL”原样保留 |
| L2 官方文档声明 | A 的功能矩阵（官方页面整理） | 可作需求，标注“官方声明，未本地复测” |
| L3 二手摘要 | B（33 sources / 18 evidence / 19 claims） | 只做线索；引用前回 L1/L2 原处 |
| L4 推断 | B 的“JarkViewer 未列压缩包=未提供”、A 的 token 数字等 | 写明“推断/待实测”，不得当结论 |

**统一改写要求**：所有后续设计文档引用时写成 `(claim, 来源, 验证状态, 日期)` 四元组；凡标 “官方声明未实测” 不得升级为“已验证”。

## 6. 核对执行说明（可复现）

- 对 A 全文 12,549 字符、B 全文 17,975 字符做逐节通读，抽 22 个核心断言逐项对照（§2）。
- 对 A 的两条 token 清单用 `、` 切分并去重（§3 C-02）；对 `langs/` 目录计数与 `English.lang` 的 `^CMD_` 行计数（§3 C-02 第三行）。
- 对 12-15 的 `reverse-engineering-difficulty-reassessment.md` §6（CLIP 归因修正）、`license-patch-verification.md` 的“结项补充”、`close-report.md` §2.2/§4 逐条比对（§4）。
- 本报告只做文档复核，不修改 A/B 原文；修正建议见 §3，A/B 的问题已列明。

## 7. 一句话给决策者

**A 做主基线，B 做摘要；修正 3 个口径（HEIC/CLIP 用“Trial 不可用”、token 计数改用清单、删 Webtoon 反证）；用 12-15 的 CLIP 归因修正覆盖旧说法。**
