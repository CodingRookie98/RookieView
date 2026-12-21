# RookieView 多智能体蜂群与 Git Worktree 协同手册

> **文档定位**：面向需要拉起多智能体团队（Swarm / Subagents）并行研发的 **协调者（Coordinator / Lead）与执行者（Worker）** 的强制操作规程。
> **核心目标**：即使协调者本身是轻量级智能体，也能严格按本手册执行，**杜绝多人同时读写同一文件、`.git/index.lock` 冲突、Cargo `target/` 文件锁死锁、契约漂移、自报假绿与上下文耗尽翻车**。
> **关联文档**：[工程与防踩坑手册](./engineering-playbook.md) · [分级验收规范](./verification-policy.md) · [UI 采集门禁规范](./ui-survey-gate.md) · [ADR-0002 分支管理](./decisions/0002-branch-management.md) · [ADR-0004 架构与测试护栏](./decisions/0004-architecture-and-testing-guardrails.md) · [历史 S0–S3 协调记录](./team-coordination.md)

---

## 1. 铁律总纲：什么时候必须用 Git Worktree？

### 1.1 为什么严禁多个写者智能体共用同一工作目录？

在 Windows + Rust 项目中，只要有 **≥2 个会修改文件或执行 `cargo` 的智能体** 共用同一个目录（`<repo-root>`），必然触发 4 类灾难：

1. **文件覆盖与静默丢代码**：Worker A 与 Worker B 同时编辑或格式化同一文件，后写覆盖先写。
2. **Git 锁冲突与脏暂存区**：并发执行 `git add`/`git commit` 撞 `.git/index.lock`，甚至把别人的半成品混进自己的 commit。
3. **Cargo `target/` 文件锁死锁**：Windows 上两个 `cargo test`/`clippy` 并发写同一个 `target/` 目录会导致文件锁阻塞或二进制占用失败。
4. **验证污染**：Worker A 跑测试时，Worker B 正在半修改态导致编译报错，双方陷入无休止误判与盲改。

### 1.2 唯一合法的并发隔离拓扑

```text
<repo-root>        ← 仅 Lead / Coordinator 独占（main 分支 + 整合 + 门禁 + docs）
<worktrees-root>\
  ├── <lane-a>  (短命分支 feat/...)      ← Worker A 独占工作目录 + 独占 target/ + 独占白名单写入面
  ├── <lane-b>  (短命分支 refactor/...)  ← Worker B 独占工作目录 + 独占 target/ + 独占白名单写入面
  └── <lane-c>  (短命分支 test/...)      ← Worker C 独占工作目录 + 独占 target/ + 独占白名单写入面
```

- **写者智能体（Author / Worker）**：**必须 1 人 1 个独立 `git worktree` + 1 条短命分支**（若使用支持 `workspace:"share"` / `workspace:"branch"` 的平台原生蜂群工具，优先用平台原生隔离工作区；否则一律用下述 `git worktree` 命令手工建隔离目录）。
- **只读智能体（Reviewer / Researcher）**：绝不修改文件、绝不运行写操作；可以只读共享主目录或指向目标 worktree 查看 diff。
- **协调者（Lead / Coordinator）**：独占主仓库 `main`，负责前置门禁检查、拆包派单、零信任验收、按序合并、更新文档与清理 worktree。

### 1.3 低配宿主机器适配规程（2026-12-21 用户拍板：方案 A）

> **实证背景**：`v0.2.0` 并行期间，`v020-e2a-codecs\target` 单目录占用 **19.42 GB**、`v020-e2b-thumbnail\target` 占用 **2.40 GB**，`v020-e3-ui` 一度耗尽 C 盘（剩余 **0.00 GB**），合并后 `main` 全量冷编 `local-check.ps1` 耗时 **16 分 36 秒**。真正拖垮机器的不是 `git worktree` 源码本身，而是**多份独立 `target/` 与并发抢占 CPU/内存的 `rustc`/链接器**。

因此在本机默认执行 **方案 A**：

- **凡涉及本地 Windows `cargo` 编译 / 测试 / 链接的任务**：**一律线性串行执行**，统一复用**单一固定开发工作区**（优先放 **D 盘**，例如 `D:\workspace\projects\RookieView` 或单一固定 `D:\workspace\orca\RookieView\dev`）并切短命分支，持续复用同一份增量 `target/`。**不再为并行 Rust 编码任务同时创建多个带独立 `target/` 的 worktree**。
- **不涉及本地 Windows Rust 工具链编译的任务**（调研、文档、UI 规格、独立只读审查 R1/R2、Python/PowerShell 脚本、`cargo-deny`/元数据只读检查、WSL2 `ubuntu_dev` 验证等）：可继续并行派发，按需使用轻量隔离 worktree。
- 若未来确需切换至高配机或多工作区并行 Rust 开发，再按 §1.2 与 §2–§3 执行。

---

## 2. 并行 vs 串行判定规则（防止“假并行、真冲突”）

协调者在拉起团队前，**必须先把任务画出写入面矩阵**。遵循以下硬规则：

### 2.1 契约先行（Contract-First），共享文件永不并行

| 场景 | 允许并行？ | 强制执行方式 |
|:---|:---:|:---|
| 改根 `Cargo.toml`、`Cargo.lock`、`clippy.toml`、`rust-toolchain.toml` | **❌ 严禁并行** | 必须单人串行完成并合入 `main` 后，下游分支再从新 `main` 切出（如 Task R1） |
| 改跨 crate 公共契约（`rv-core/src/lib.rs`、`ports.rs`、`command.rs`、`model`） | **❌ 严禁并行** | 契约任务（如 Task R2）先合入 `main`；下游各 crate 实现再基于锁定契约并行 |
| 写入目录完全互斥（例如 Worker A 只写 `crates/rv-image/**`，Worker B 只写 `crates/rv-core/src/session.rs` + `command.rs`） | **✅ 理论允许 / ⚠️ 本机默认串行** | 高配机可各开独立 worktree 并行；**本机按 §1.3 方案 A 执行**：涉及本地 `cargo` 编译的任务默认线性串行复用同一 D 盘工作区与增量 `target/` |
| 整合接线层（同时修改 `rv-ui` + `rv-app` + 跑真实桌面 GUI QA） | **❌ 严禁并行** | 单人串行完成（如 Task R5），且 Windows 桌面 GUI QA 抢前台焦点时**同一时刻只能跑 1 个进程** |
| 写 `docs/`（含 `Active Checkpoint`） | **❌ 严禁 Worker 碰** | 由 Lead 合并代码后统一维护，杜绝多人并发改文档冲突（注：`docs/SHA256SUMS.txt` 已按 `BL-008` 停用强制同步，仅保留发版 `dist/SHA256SUMS.txt` 与只读 `docs/analysis/SHA256SUMS.txt`） |

### 2.2 写入面互斥检查（开团队前必做）

派单前把每个 Worker 的 `Allowed Write Paths` 排成表，**任意两行路径交集必须为空集（∅）**：

```text
示例（Phase R 合法并行排期）：
  串行 1：Task R1 (根 Cargo.toml / clippy.toml / 死代码)            → 合入 main
  串行 2：Task R2 (rv-core 领域归位 + ports.rs 公共契约)             → 合入 main
  并行 3：
    ├── Worker A: Task R3 → 仅写 crates/rv-image/** & 删 rv-ui/src/transform.rs
    └── Worker B: Task R4 → 仅写 crates/rv-core/src/{command,session,lib}.rs & crates/rv-core/tests/session.rs
    （交集 = ∅ ✅）                                                → 按 R3 → R4 顺序合入 main
  串行 4：Task R5 (rv-ui 隔离 GPUI + rv-app 接线 + 实测 T-03)       → 合入 main
  串行 5：Task R6 (L2 集成测试 + QA 公共脚手架)                      → 合入 main
```

---

## 3. Git Worktree 全生命周期 SOP（Windows 实证版）

### 3.1 创建（仅由 Lead 从干净的 `main` 执行）

```powershell
# 1. 确认 main 干净
git status --short
git worktree list

# 2. 按 ADR-0002 分支前缀建独立 worktree（feat/ refactor/ fix/ chore/ test/）
git worktree add <worktrees-root>\r3-image -b refactor/r3-image main
git worktree add <worktrees-root>\r4-session -b feat/r4-session main
```

- **Cargo 隔离须知**：**仅在确认需要多 worktree 并行跑 `cargo` 时**（高配机场景），不要设置全局共享的 `CARGO_TARGET_DIR`，让每个 worktree 各自使用独立 `target/`；在本机默认按 §1.3 方案 A 串行复用单一 D 盘工作区及增量 `target/`。凡需创建 Orca worktree，优先落盘 **D 盘**并及时在合并后移除已合入工作区释放空间。
- **MSVC 封装铁律**：所有 worktree 内的 `cargo` 命令仍必须套 `vcvars64.bat`（见 [engineering-playbook.md §1](./engineering-playbook.md#1-windows-本地构建与环境红线最常见第-1-坑)）。

### 3.2 Worker 在 Worktree 内的行为约束

1. **绝不跨目录读写**：只能在自己分配的 worktree 路径内工作，不得触碰主目录 `<repo-root>` 或其他 Worker 的 worktree。
2. **发现需要改白名单外文件 → 立刻停手上报**：严禁私自改根 `Cargo.toml`、`Cargo.lock`、`docs/` 或隔壁 crate。
3. **只做本地常规提交，严禁 `git push` 或重写历史**：在自己分支用 Conventional Commits 提交（如 `refactor(image): implement ImageDecoder port`），并按 [engineering-playbook.md §7.2](./engineering-playbook.md#72-任务完成回报模板lead-做-zero-trust-验收用) 回报 SHA 与实测结果。

### 3.3 整合顺序与 Zero-Trust 验收（仅由 Lead 在主目录执行）

**铁律：Worker 自报的「测试全过 / 已修复 / 没越界」一律按「未验证」处理！**

Lead 按**风险由低到高**逐条整合（先纯逻辑/测试 → 再核心/解码 → 最后 UI/App 集成）：

```powershell
# 1. 核对 diff 范围（严查是否越界、是否偷加 #[allow]、是否有裸 unwrap/expect）
git diff --stat main...<branch>
git diff main...<branch>

# 2. 在目标 worktree 或合入后的 main 独立重跑全部门禁（绝不轻信自报！）
#    fmt --check + clippy --all-targets --all-features --locked -- -D warnings + test --workspace

# 3. 线性合入 main（推荐 cherry-pick 单个/有序提交，或 merge --squash）
git cherry-pick <sha>

# 4. 每合入一条，立刻在 main 重跑全量门禁，全绿再合下一条！
```

- **关键变更独立终审**：涉及公共契约、核心架构、并发/异步状态机或发布打包时，合并前必须派发**独立上下文的只读 Reviewer**（Reviewer ≠ Author）审查，取 Zero Blockers 裁决后放行。

### 3.4 清理 Worktree 与历史分支陷阱

```powershell
# 1. 确认目标 worktree 无未提交改动
git -C <worktrees-root>\<lane> status --short

# 2. 移除 worktree（不删除本地分支，保留作审计）
git worktree remove <worktrees-root>\<lane>
```

> **⚠️ 本仓真实踩坑警示（不可忽略）**：
> - 用 `git cherry-pick` 合入 `main` 后，`git branch --merged` 会**误报**旧分支未合并；判断分支改动是否已进 `main`，请用 `git cherry main <branch>`（前导 `-` 表示等价提交已在 `main`）。
> - **严禁重新 merge 已经 cherry-pick 过的旧分支**（会造成回退或大面积冲突）。
> - **严禁擅自执行 `git branch -D`**；旧分支保留作审计，需批量清理时先列清单请求用户同意。

---

## 4. 轻量级智能体防翻车与故障接管 SOP（吸取本仓 S2 真实教训）

> 本仓 S2 阶段曾发生 `s2-viewer` 上下文耗尽无产出、`s2-viewport` API 异常中断。为避免蜂群反复踩同一类坑，协调者必须遵守以下 5 条运营纪律：

1. **任务必须小而锐**：
   - 每个 Worker 只分配 **1 个原子 Task**（预估改动 ≤ 300 行、只读文件 ≤ 5 个、明确精确 Rust 签名）。
   - 严禁把“重构整个架构 + 写 UI + 跑性能验收”打包丢给同一个轻量 Worker。
2. **提示词必须短且自包含**：
   - 直接套用 [计划 Part C 的标准派单模板](./plans/2026-12-17-architecture-refactor-and-long-term-plan.md#part-c轻量执行型智能体标准派单模板可直接复制使用)；
   - 明确禁止 Worker 扫描全仓或读取无关历史报告（例如 S0/S2 报告、竞品调研），避免白白烧光上下文窗口。
3. **强制 3-Tries 熔断**：
   - 同一编译/测试错误尝试 3 次未解必须立即停手，输出 `[BLOCKED - 3-Tries Circuit Breaker]` 交给 Lead 研判，严禁为了过编译注释报错代码或弱化测试断言。
4. **Worker 异常/耗尽上下文接管流程**：
   - 第一步：检查 `git -C <worktree> status --short` 和 `git -C <worktree> log main..HEAD --oneline`。
   - 情况 A（无任何有效提交，如 S2 `s2-viewer`）：直接 `git worktree remove <worktree>`，把原任务**再切小一半**重派，或由 Lead 亲自接管实现。
   - 情况 B（已有部分有效提交）：Lead 审阅 diff，只 `cherry-pick` 已自洽且通过门禁的提交，未完成部分新开精简任务续做，**不要把已塞满上下文的旧 Worker 硬拖着继续跑**。
5. **桌面 GUI QA 必须串行独占**：
   - `scripts/qa/s2-acceptance.ps1`、`s3-acceptance.ps1` 会通过 `ForceForeground` 抢占 Windows 前台焦点并注入真实键鼠事件；**严禁两个智能体同时跑 GUI QA**，也不要在用户正在高频操作桌面窗口时并发跑多套 GUI 注入测试。

---

## 5. 协调者启动蜂群前 8 项 Pre-Flight Checklist（缺一不可开工）

轻量级 Coordinator 每次准备拉起团队前，**必须逐项打勾**，任何一项不满足则先补齐或停手询问用户：

- [ ] **1. 前置门禁已查**：是否触发 [UI 采集门禁规范](./ui-survey-gate.md)（`UI-1`～`UI-4`）？若对应批次为 `PENDING`，已立即停手并用标准话术提醒用户，**绝不绕过偷跑 UI 代码**。
- [ ] **2. 主分支基线干净**：已在主目录核对 `git status --short` 干净、`git worktree list` 无残留僵尸 worktree。
- [ ] **3. 契约已先锁定**：本次并行任务依赖的公共接口/类型均已在 `main` 合入稳定，没有两个 Worker 同时改公共契约或根 `Cargo.toml`。
- [ ] **4. 写入面严格互斥**：已列出每个 Worker 的白名单文件/目录，任意两人的写入路径交集为空。
- [ ] **5. Worktree 已隔离**：已为每个写者 Worker 创建独立 `git worktree` + 短命分支；只读 Reviewer 不分配写权限。
- [ ] **6. 派单短且限量（含验收分级）**：每份派单均已写明 `Read-Only Context Limit`（≤5 个文件）、精确接口签名、TDD 验证命令、**`Verification Tier`（查 [verification-policy.md](./verification-policy.md)，局部修复严禁滥跑全量）**与 3-Tries 熔断规则。
- [ ] **7. 整合顺序已定**：已排定合并顺序（低风险 → 高风险），明确由 Lead 亲自独立复跑 `fmt + clippy + test`（Zero-Trust，不信自报）。
- [ ] **8. 收尾与文档归 Lead**：合并完毕后由 Lead 统一清理 worktree、更新计划 `Active Checkpoint` 并跑 `check-doc-links.py`（不再手工刷新活跃文档 `docs/SHA256SUMS.txt`，见 `BL-008`）。
