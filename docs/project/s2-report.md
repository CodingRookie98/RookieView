# RookieView S2 最小查看闭环 — 验收报告（2026-12-16）

> 对应 [v0.0.1 计划 §2.1 S2 / §2.2 E-02,E-03](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)
> **结论：S2 行为验收 PASS（E-02 + E-03 完成）；已知遗留：UI 仍用 GPUI 内置同步解码（rv-image 已就绪，接入留 S3+）。**

## 1. 交付与整合（main）

| 项 | 来源 / 提交 | 内容 |
|:---|:---|:---|
| E-02 解码底座 | s2-codec `215fe75` → cherry-pick **62a9bd2** | `rv-image` 五格式（PNG/JPEG/BMP/WebP/GIF 首帧）加固：魔数/扩展一致、EXIF Orientation 1–8、资源上限、panic 收敛、`ImageError::TooLarge`；47 文件（含 fixtures）。 |
| E-03 视口状态 + 应用接入 | Lead **cc7a832**（原 s2-viewer 耗尽上下文、s2-viewport 失败后由 Lead 接手） | `rv-ui::ViewportState`：fit / 1:1 / 光标锚定滚轮缩放（手动 10%–400%）/ 拖动平移 / resize 行为；`rv-app` 接入 GPUI 鼠标/键盘事件；键盘 `0`=fit、`1`=1:1；按钮 Fit/1:1；工具栏显示缩放百分比。 |
| S2 QA harness | s2-qa `57fa562` → cherry-pick **b54e2f7** | `scripts/qa/s2-acceptance.ps1`（PS5.1/7）：--version、RV_TIMING 首帧、滚轮注入、残留进程清理。 |

## 2. 验收结果

### 2.1 单元/集成测试（main，2026-12-16）

- `cargo test --workspace` → **23 passed / 0 failed**：rv-image 15（unit 1 + bad_inputs 5 + formats 6 + orientation 3）、rv-ui 8（viewport 数学）；rv-core/rv-app 0。
- `cargo clippy --workspace --all-targets -- -D warnings` → exit 0；`cargo fmt --all -- --check` → exit 0；`cargo build --release -p rv-app` → exit 0。
- rv-image 覆盖：5 格式各 ≥3 正例 + 每格式 6 类坏例（空/截断/损坏/伪文本/错配/超限）；EXIF JPEG 1–8 + PNG/WebP orient6；全前缀截断无 panic。详见 s2-codec 回报与 `crates/rv-image/tests/`。

### 2.2 端到端验收（main release，`scripts/qa/s2-acceptance.ps1`，PS7）

- **OVERALL: PASS 4/4**（JSON 见 [evidence/s2/s2-acceptance.json](./evidence/s2/s2-acceptance.json)）。
- version：`RookieView 0.0.1` exit 0。
- T-03 first-frame（24MP，3 次）：798.9 / 803.1 / 805.9 ms → **中位 803.1ms，最差 805.9ms**（目标 ≤1000/≤1500 → PASS）；decode_ms 169.8–210.9ms。
- zoom 注入（+120×4、-120×8）：values `[0.266, 0.354, 0.472, 0.628, 0.472, 0.354, 0.266, 0.2, 0.15, 0.113, 0.1]`；8 个不同值，注入后/结束均存活。
- cleanup：tracked PIDs 全退出，无残留 rookieview。
- 手工实测（见 [evidence/s2/manual-controls.txt](./evidence/s2/manual-controls.txt)）：键 `1` → `zoom=1.000`；键 `0` → `zoom=0.200`（fit）；左键拖动产生 `[rv-pan]` 偏移序列；进程存活。

## 3. 已知限制（S3 输入）

1. **UI 解码路径仍是 GPUI 内置同步解码**（`Image::to_image_data`），`rv-image` 尚未接入 `rv-app`；decode 约 170–210ms 阻塞首帧。下一阶段接后台解码/占位图并把 `rv-image::decode_path` 作为唯一业务解码入口（同时处理 `ImageError` 分类）。
2. 视口为临时 `RvViewportLite`（GPUI img 缩放）；无 60fps 帧率测量（T-06 未签）；无 1:1 以外的插值质量控制。
3. `RV_TIMING` 的 first_frame 是 main 入口→on_next_frame 近似，不含 Windows loader；冷启动 T-02 仍待重启后外部计时。
4. 尾部截断容错（缺结束标记但像素完整时可能成功）与动画 WebP 首帧未单独验证（见 s2-codec 遗留）。

## 4. 下一步

进入 **S3 目录导航**：同目录文件列表、上一张/下一张/首末/±10、自然排序、标题 `文件名 [i/n] 宽x高`、错误提示；之后 S4 打包验收。Active Checkpoint 已更新为 S3 / E-04。
