# ADR-0008：开源许可证切换为 GPL-3.0-only（保持宽松第三方依赖）

- **状态**: Accepted（取代 [ADR-0003](./0003-open-source-license.md)）
- **日期**: 2026-12-19
- **决策人**: 用户（solo maintainer，首次公开发布前拍板）

## 背景

RookieView 在首次公开发布前采用 **Open Source, Closed External PRs** 治理模式，由单人维护者独享完整代码权属。相比 `Apache-2.0` 允许他人保留署名后直接闭源商用，维护者希望防止未经授权的闭源换皮分发，并保留未来推出**闭源商业 / Pro 版（双许可）**的可能性。

## 决策

1. **项目代码许可切换为 `GPL-3.0-only`**
   - 根目录 `LICENSE` 替换为 GNU General Public License Version 3.0 官方全文；
   - `Cargo.toml` 工作区设置 `license = "GPL-3.0-only"`；
   - 源代码、脚本、资源文件、Fluent 语言包与安装元数据（AppStream `project_license`、`dialog-about-license`）统一更新为 `GPL-3.0-only`；
   - `NOTICE`、`ATTRIBUTION.md` 与 `TRADEMARK.md` 按 `GPL-3.0-only` 口径更新（保留版权与商标边界，说明可向维护者洽谈商业授权）。
2. **文档许可保持不变**：本项目原创文档继续采用 `CC-BY-4.0`（见 `docs/LICENSE-CC-BY-4.0` 与 `docs/index.md`）。
3. **第三方依赖门禁维持宽松红线（关键约束）**
   - **`deny.toml` 不放宽**：继续仅允许 `Apache-2.0` / `GPL-3.0-only` 兼容的宽松许可（`Apache-2.0`, `MIT`, `BSD`, `ISC`, `Zlib`, `Unicode-3.0`, `MPL-2.0` 等），**严禁引入任何外部纯 GPL/AGPL 依赖**；
   - 双许可依赖（如 `self_cell`: `Apache-2.0 OR GPL-2.0-only`）仍一律选用宽松分支（`Apache-2.0`），避免因 `GPL-2.0-only` 与 `GPL-3.0-only` 不兼容导致冲突；
   - 未来 `v0.2.0+` 若接入 `LibRaw` / `libheif` / `libde265` 等 `LGPL` 库，必须**动态链接（`.dll` / `.so`）并保留可替换性**；严禁误引入 `x265`、`Exiv2`、`LibRaw Demosaic Pack (GPL)`、`Ghostscript (AGPL)` 或启用 `--enable-gpl` 的 `FFmpeg`；
   - 对 `JarkViewer` / `PicView` / `ImageGlass Classic` / `tev` 等 `GPL-3.0` 参考项目坚持**只读原理、独立重写**，禁止直接复制源码。

## 后果

- **正面**：任何外部基于 RookieView 修改并分发的衍生作品均须以 `GPL-3.0-only` 开源；因项目不接收外部代码 PR 且第三方依赖保持宽松干净，维护者保留未来推出闭源商业 / Pro 版（双许可）的法律空间。
- **注意**：一旦某版本以 `GPL-3.0-only` 公开发布，该已发布版本永久不可撤回；`Apache-2.0` 代码单向兼容 `GPL-3.0-only`（可合并进本仓库按 GPL-3.0-only 发布），`GPL-2.0-only` 不兼容。
