# CUA 剧本：Tier 3 — 正式发版全量黑盒验收（A–F + G–J + 性能 + 安装器）

> **适用时机**：**严格限定**在正式发版封版前（如 Wave 6 `V1-20` `v0.1.0`）、底层 `gpui`/`wgpu` 大升级、主窗口 Chrome 全局布局重构、或累计 ≥2 个波次多处 UI 变更后触发（见 [docs/project/verification-policy.md](../../docs/project/verification-policy.md)）。
> **耗时预算**：20–40 分钟。
> **归档要求**：原始截图留存 `qa-cua/runs/<YYYY-MM-DD>-v<ver>-full/`（不入 Git）；精炼结果表由 Lead 审核并归档至 `docs/project/acceptance-v<ver>.md`。

---

## 验收范围（全部必测，放行前须清零所有 FAIL 与 BLOCKED）

1. **A. 空屏启动、标题栏与窄窗响应式（`A1`–`A3`）**
   - `A1` 空屏启动（含中/英双语核对）；`A2` 标题栏拖拽/双击/四按钮；`A3` `850 / 680 / 520 / 360px` 响应式裁剪与空屏换行无裁切。
2. **B. 单图查看、EXIF 浮层、130px 悬停底栏与键鼠导航（`B1`–`B4`）**
   - `B1` 标准看图态与标题栏格式；`B2` EXIF 浮层 3 钮、复制 Toast 与剪贴板、`Tab`/顶栏切换；`B3` 130px 悬停底栏、移出隐藏、`~` 锁定常驻与解锁；`B4` `Ctrl+滚轮`（带右上百分比 OSD）、`Shift+滚轮` 1% 精调、普通滚轮/`PageUp`/`PageDown`/`Space` 翻页、边界蓝色 OSD、左侧 48px 窄带、放大平移与双击最大化。
3. **C. 全屏模式与滑出标题栏（`C1`–`C3`）**
   - `C1` `F11` 全屏且 EXIF 可见；`C2` 顶缘滑出标题栏四按钮全部真实响应无画布拖拽冒泡；`C3` 全屏双击退出。
4. **D. 右键菜单与 `Esc` 分层退出（`D1`–`D3`）**
   - `D1` 贴边钳位、顶部 7 快捷图标与 3 组分隔线、右键双击无异常；`D2` Rotate 4 项、Copy path、Reveal in Explorer、About（版本号与标题栏一致）；`D3` 浮层/弹窗分层关闭与无浮层 `Esc` 退出 `exitCode=0`。
5. **E. 多阅读模式、动画控制条与幻灯片（`E1`–`E5`）**
   - `E1` 双页 `L→R`；`E2` 双页 `R→L` 主副信息一致；`E3` `Shift+S` 封面分离居中、`[1/4]` 计数与 `6`/`7` 切换主副零错配；`E4` 动画 4 段清晰分隔进度条与帧步进同步；`E5` `Ctrl+2` 幻灯片推进与 `Ctrl+0` 停止。
6. **F. 弹窗、窗口模式、多窗口、OLE 拖放与坏图恢复（`F1`–`F4`）**
   - `F1` `Enter` 文件导航器（List/Grid、4 排序、键盘选图跳转）；`F2` 书签增跳删与 Copy to；`F3` Always on Top（真 `WS_EX_TOPMOST`）、Mini Title、Hide Chrome 与右键 `Show Chrome` 恢复、多窗口独立翻页；
   - **`F4`（Wave 4 遗留必补验！）**：在正常 Windows 资源管理器实测 OLE 拖放 **(a) 单图、(b) 文件夹、(c) 多选 2–3 张、(d) 坏图**，以及坏图居中红色 `!` 错误态与 `←/→` 立即恢复。
7. **G–J. 工程基础设施专项（复用 [tier2-infra.md](./tier2-infra.md) 全量 `G1–G3`, `H1–H3`, `I1–I3`, `J1–J3`）**。
8. **性能基线与 24MP 大图**：运行 `scripts/qa/s3-acceptance.ps1` 与 `scripts/qa/v010-smoke.ps1`，核对 T-01 ~ T-08 指标（24MP WorkingSet ≤ 512 MiB，1440p 稳态 p95 ≤ 16.7 ms）。
9. **Linux（WSL2 `ubuntu_dev`）跨平台复核**：对照 [linux-wslg-handoff.md](./linux-wslg-handoff.md) 确认 `K1–K3` 已由 Linux 侧验收通过并回传报告。
