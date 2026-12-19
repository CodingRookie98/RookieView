# RookieView

基于 **Rust + GPUI** 的极简跨平台高速本地看图器（功能复刻基线锁定：**BandiView v8.06 Professional，Build 35311，2026-12-09**，详见 [ADR-0007](docs/project/decisions/0007-parity-baseline-bandiview-v8.06.md)）。

- **作者**：`CodingRookie98` · **官方仓库**：[https://github.com/CodingRookie98/RookieView](https://github.com/CodingRookie98/RookieView)

## 安装、目录布局与卸载

- 完整指南（Per-User / Per-Machine / 绿色便携版 `portable.flag` / Linux XDG 目录 / 日志脱敏 / 卸载数据保留策略）：[安装、目录布局与卸载指南](docs/guides/installation-and-data.md)

## 运行环境要求

- **操作系统**：Windows 10 / Windows 11（64 位 `x86_64`），或 Linux `x86_64`（支持 XDG 用户级脚本 [`installer/linux/install-user.sh`](installer/linux/install-user.sh)）
- **Windows C 运行库（CRT）**：需要系统已安装 **Microsoft Visual C++ 2015–2022 Redistributable (x64)**（`VCRUNTIME140.dll`）；若系统未安装，Windows 安装向导会主动检测并引导下载。
  - **为什么保持动态链接（`/MD`）**：绝大多数日常 Windows PC 已预装该运行库；相比为了极少数全新裸机而使用静态 CRT（`+crt-static` / `/MT`），保持 `/MD` 更利于后续版本（`v0.2.0` 起）平滑接入 C/C++ 原生解码库（`LibRaw` 等）与系统扩展，避免跨 DLL 堆冲突。如果开源发布后用户对“零外部运行库裸机绿包”有明确需求，再按需评估切换静态链接或提供独立静态构建变体。

## 开源治理模式（Open Source, Closed External PRs）

RookieView 采用与 SQLite / Litestream 类似的**开源但关闭外部 PR** 治理模式：
- 源代码以 `Apache-2.0` 完全开源，原创文档（范围见 [docs/index.md](docs/index.md)）以 [CC-BY-4.0](docs/LICENSE-CC-BY-4.0) 开源，欢迎审计代码、自由 Fork 与二次分发。
- 项目由单人维护者 + AI 智能体团队统一维护，**不接收外部代码或翻译 Pull Request**。
- 如需反馈 Bug（请附版本号与默认已脱敏的日志）、提出界面词条纠错/新语言需求或参与功能讨论，请前往 **GitHub Issues / Discussions**（详见 [CONTRIBUTING.md](CONTRIBUTING.md)）。

## 文档与合规入口

- 安装与数据目录：[docs/guides/installation-and-data.md](docs/guides/installation-and-data.md) · 贡献与反馈指引：[CONTRIBUTING.md](CONTRIBUTING.md)
- 文档总入口：[docs/index.md](docs/index.md) · 项目计划区：[docs/project/README.md](docs/project/README.md)
- 更新日志：[CHANGELOG.md](CHANGELOG.md) · 开源许可：[LICENSE](LICENSE) · 归属声明：[NOTICE](NOTICE) · 第三方声明：[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) · 第三方许可正文：[THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt)
- 前期工程评估：[BandiView 文档核对报告](docs/analysis/2026-12-16-bandiview-doc-crosscheck.md) · [Rust + GPUI 工程性深度评估](docs/analysis/2026-12-16-rust-gpui-engineering-assessment.md)
- 参考资料：[docs/reference/README.md](docs/reference/README.md)
