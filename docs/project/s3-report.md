# RookieView S3 目录导航 — 阶段验收报告（2026-12-17）

> 对应 [v0.0.1 计划 §2.2 E-04/E-05/E-06](./plans/2026-12-16-rookieview-v0.0.1-mvp-plan.md)
> **结论：E-04 目录导航 PASS；E-06 启动错误保护 PASS（S3 QA 4/4）。E-05 部分完成：全屏键已接、ImageTransform 纯状态已交付（16 rv-ui tests），但旋转/翻转尚未接入 UI → S3 未整体收口，余项 E-05 UI 集成。**

## 1. 交付与整合（main）

| 项 | 来源 / 提交 | 内容 |
|:---|:---|:---|
| E-04 导航核心 | s3-nav `842a649` → cherry-pick **e8e0485** | `rv-core::navigation`：`collect_images`（一层、过滤、自然排序）、`natural_cmp`、`DocumentList`（from_file/from_dir/next/prev/first/last/step/jump/title）；rv-core 11 tests |
| E-05 纯变换状态 | s3-transform `86c464d` → cherry-pick **a12ab64** | `rv-ui::ImageTransform`：rotation/flip/size_after/transform_rgba8；rv-ui 16 tests（8 viewport + 8 transform） |
| E-04/E-05/E-06 app 接入 | Lead **bbc328c** + **050e4a3** + **7679701** | `rv-app` 接入 DocumentList：←→上一张下一张（循环）、Home/End 首末、PageUp/PageDown ±10；窗口标题 `文件名 [i/n] 宽x高 — RookieView 0.0.1`；启动/解码错误诊断（标题 + stderr）；F11/Esc/双击全屏；保留 fit/1:1/锚点缩放/拖动。 |
| S3 QA harness | s3-qa `5c857e0` → cherry-pick **a72f0f6** | `scripts/qa/s3-acceptance.ps1` + README；真实键盘注入、12 图混合格式临时目录、缺失/损坏启动错误保护、cleanup。 |

## 2. 验收结果

### 2.1 单元/集成测试（main，2026-12-17）

- `cargo test --workspace` → **42 passed / 0 failed**：rv-core 11、rv-image 15、rv-ui 16。
- `cargo clippy --workspace --all-targets -- -D warnings` → exit 0；`cargo fmt --all -- --check` → exit 0；`cargo build --release -p rv-app` → exit 0。

### 2.2 S3 QA（main release，`scripts/qa/s3-acceptance.ps1`，PS7）

- **OVERALL: PASS 4/4**（JSON：[evidence/s3/s3-acceptance.json](./evidence/s3/s3-acceptance.json)）。
- fixtures：混合 12 图（jpg/png/bmp/webp/gif）复制成功；自然顺序 `img1.jpg, img2.png, …, img12.png`。
- navigation：启动 `img2.png [2/12]`；End→img12、Home→img1、Left 从首张回绕→img12、Right 从末张回绕→img1、Right→img2、Left→img1、PageDown→img11、PageUp→img1，全部标题含正确 `[i/12]`。
- errorProtection：missing + corrupt 两例都建窗存活、无 panic、stderr 有可读诊断（missing: `rookieview: cannot open image: ...`；corrupt: `rookieview: failed to decode image: ...`）。
- cleanup：tracked PIDs 全退出，无残留 rookieview，临时目录已删。

### 2.3 S2 回归

- 重跑 `scripts/qa/s2-acceptance.ps1`：**OVERALL PASS 4/4**；T-03 24MP 首帧 3 次 613.9 / 596.8 / 618.7ms（中位 613.9ms，最差 618.7ms）；zoom 注入/cleanup 通过。
- 说明：这次是 S3 新代码后的复测，较 S2 当时的 803.1ms 更好（系统负载不同）；仍满足 T-03。

## 3. 已知限制 / 余项（S3 未整体收口）

1. **E-05 旋转/翻转未接入 UI**：`rv-ui::ImageTransform` 已交付并测试；`rv-app` 尚未把旋转/翻转应用到 GPUI RenderImage 显示。需要后续做像素变换/新 RenderImage 构造或等自定义 viewport。
2. 拖放（OLE）、Ctrl+O 原生文件对话框尚未接入（E-05 余项）。
3. 当前 UI 仍用 GPUI 内置同步解码（未接 rv-image），首帧解码约 135–164ms 阻塞 UI；S2 已知遗留延续。
4. 错误提示目前是居中文字 + 标题/stderr 诊断，不是带重试按钮的 toast；E-06 基本行为 PASS。
5. 无 60fps 帧率测量（T-06）。

## 4. 下一步

1. S3 余项 E-05：旋转/翻转 UI 集成（用 ImageTransform）、Ctrl+O/拖放、全屏验收补测。
2. 之后 S4 打包验收 E-07/E-08（zip、CHANGELOG、LICENSE/NOTICE/ATTRIBUTION、50 图语料、干净 VM）。
