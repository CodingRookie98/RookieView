# RookieView Computer-Use (CUA) 桌面 UI 与功能验收目录

> **目录定位**：专门用于通过 **Computer-Use（CUA）智能体** 对 RookieView 执行真实桌面 UI、布局、键鼠交互与跨平台（Windows + WSL2/WSLg）黑盒验收的统一工作区。
> **前置必读**：所有验收触发时机与分级门槛以 [docs/project/verification-policy.md](../docs/project/verification-policy.md) 为唯一权威标准。

---

## 1. 目录结构与 Git 追踪策略（混合分层）

```text
qa-cua/
├── README.md                    # [Git 追踪] 本操作规程、防污染红线与标准回报格式
├── suites/                      # [Git 追踪] 可复用的结构化 CUA 验收剧本（纯文本）
│   ├── tier1-wave45-fixes.md    # Tier 1：Wave 4.5 局部复测剧本（仅 8 项，禁跑全量）
│   ├── tier2-infra.md           # Tier 2：Wave 5C 工程基础设施专项剧本（G/H/I/J）
│   ├── tier3-full.md            # Tier 3：正式发版全量黑盒验收剧本（A–F + G–J + 性能 + 安装器）
│   └── linux-wslg-handoff.md    # Linux（WSL2/WSLg）跨侧验收、允许自修边界与回传模板
└── runs/                        # [仅 .gitkeep 入 Git；runs/* 由 .gitignore 忽略]
    ├── .gitkeep
    └── <YYYY-MM-DD>-<slug>/     # 每次实机验收的本地运行产物（report.md / shots/ / manifest.sha256）
```

### 为什么采用「剧本入 Git、运行产物忽略」？
1. **`README.md` 与 `suites/*.md` 纳入 Git**：测试剧本是轻量的工程资产，随代码版本同步演进，任何新加入的 CUA 或编码智能体一拉仓库即可读取最新权威测试用例。
2. **`runs/*` 经 `.gitignore` 排除**：每次 CUA 运行会产生 10–70 张 PNG/WebP 截图（单次可达数十 MB），若入库会永久撑爆 `.git` 历史；精炼的结构化验收结论表由 Lead 审核后沉淀到 `docs/project/acceptance-*.md` 归档入库。

---

## 2. CUA 智能体执行铁律

1. **严格按 Tier 执勤**：每次接单先核对派单指定的 `suites/*.md` 剧本；**Tier 1/2 严禁私自扩为全量验收**，避免浪费时间与上下文。
2. **零源码污染**：测试用的临时图片副本、假配置、临时相册一律写入系统临时目录（如 `%TEMP%\rv-cua-<slug>\` 或 `/tmp/rv-cua-<slug>/`），证据与报告写入 `qa-cua/runs/<YYYY-MM-DD>-<slug>/`；**严禁修改仓库源码、配置或测试固件**（Linux 侧明确授予自修权限时仅限在 WSL2 独立短命分支内操作，详见 `suites/linux-wslg-handoff.md`）。
3. **测试素材复用**：优先从 `crates/rv-image/tests/fixtures/` 与 `docs/project/evidence/s0/sample_24mp.jpg` **只读复制**到临时目录使用，不在 `qa-cua/` 重复提交大图素材。
4. **收尾必清理进程**：验收结束后关闭所有自行启动的 `rookieview` 及辅助窗口（Explorer / Notepad 等），确认零残留进程。
5. **宣称与取证同宽**：环境受阻未实测项必须标 `BLOCKED` 并附客观现象，严禁推断为 `PASS`。

---

## 3. 标准验收回报格式（存入 `qa-cua/runs/<YYYY-MM-DD>-<slug>/report.md`）

```markdown
# RookieView CUA 验收报告（<Tier X> · <日期>）

- **剧本**：`qa-cua/suites/<suite>.md`
- **被测程序**：`<绝对路径>`（大小 / mtime / SHA-256）
- **环境**：Windows 10/11 或 WSL2 `ubuntu_dev` + WSLg（注明 DPI 缩放）
- **结论汇总**：PASS X / FAIL Y / BLOCKED Z

| 用例 ID | 结论 (PASS / FAIL / BLOCKED) | 实测观察（含相对截图链接 `shots/...`） | 异常复现步骤（若 FAIL / BLOCKED） |
| :--- | :---: | :--- | :--- |
```
