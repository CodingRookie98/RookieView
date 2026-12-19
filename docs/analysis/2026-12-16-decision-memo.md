# 决策摘要：BandiView 全功能复刻（Rust + GPUI）

- 日期：2026-12-16｜评估文档：./2026-12-16-rust-gpui-engineering-assessment.md｜核对：./2026-12-16-bandiview-doc-crosscheck.md

**结论：有条件 Go。** Rust + GPUI 可以做，但 GPUI 只能当应用外壳，不能当图像查看器引擎。

**必须先知道的 5 条判断**

1. GPUI 0.3.0 的 Windows 默认 D3D11 renderer 是 8-bit BGRA（RENDER_TARGET_FORMAT=DXGI_FORMAT_B8G8R8A8_UNORM），源码无 DXGI_COLOR_SPACE_*/SetColorSpace1/HDR 元数据 → **HDR10 / 大图视口必须自建 rv-viewport（D3D12/DXGI 或 wgpu 的子 HWND）**。
2. GPUI 的 image decoder 只是 UI 资产管线（ImageDecodeLimits 512MiB/128MiB，全帧驻留），**不能当查看器引擎**。
3. 必须 C++ 的只有：**LibRaw / DNG SDK / DirectXTex（C++-only 库 shim）**、**Windows Shell 扩展（IThumbnailProvider / IExplorerCommand 的 COM DLL）**；其余是 C ABI FFI 或 windows-rs，不要滥用 C++。
4. 最难单项：**CLIP 全量渲染（D5，无成熟库）**；其次 HDR10 仪器级验证、RAW/DNG、长尾格式、Shell。
5. 工期数量级：**MVP 18–30 人月；广覆盖 60–120 人月；全功能 150–300 人月**。先做 **P0 七个 gate（2–4 周，1–2 人）**：GPUI 窗口/IME/AccessKit、子 HWND 视口、23,170² tile、HDR10 DXGI、FFI 构建链、ICC 显示转换、Shell 进程边界。

**完整内容**：见 [工程性深度评估](./2026-12-16-rust-gpui-engineering-assessment.md)（§3–§9）与 [文档核对报告](./2026-12-16-bandiview-doc-crosscheck.md)。
