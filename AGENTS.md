# RookieView Agent Guide

> Always-loaded routing entrypoint for all coding, review, CUA, and Linux (WSL2) agents. Keep this file short; follow the pointers below for full rules.

## Project Invariants

- **Governance model**: **Open Source, Closed External PRs** (solo maintainer + AI agent fleet, SQLite/Litestream model). Never invite external code/translation PRs in docs or UI copy; direct community feedback to GitHub Issues/Discussions.
- **Parity baseline**: Strictly locked to **BandiView `v8.06` Professional** (`Build 35311`, `2026-12-09`) via [ADR-0007](docs/project/decisions/0007-parity-baseline-bandiview-v8.06.md). Do not auto-track `v8.07+`; never copy trademark/art/copy or license/ad gates.
- **License & runtime**: RookieView itself is **`GPL-3.0-only`** ([ADR-0008](docs/project/decisions/0008-relicense-gpl-3.0-only.md)), **but third-party dependencies remain strictly permissive / Apache-2.0-and-GPL-3.0-compatible only** (no external copyleft-only GPL/LGPL/AGPL; permissive branch elected for dual-licensed crates; zero `tokio`) to preserve clean solo-maintainer copyright lineage for potential future commercial dual-licensing. `rv-core` stays pure `std`; `rv-render` stays platform/UI-free.
- **Windows Cargo rule**: Never invoke bare `cargo` on Windows (uutils `link.exe` conflict). Always wrap with MSVC `vcvars64.bat`, and prepend `vcpkg`'s `nasm-2.16.03` (`%LOCALAPPDATA%\vcpkg\downloads\tools\nasm\nasm-2.16.03` or `%VCPKG_ROOT%\downloads\tools\nasm\nasm-2.16.03`) to `PATH` when `nasm.exe` is not globally on `PATH` (required by `avif-decode` / `rav1d`; see `docs/project/engineering-playbook.md` §1).
- **Code hygiene**: Zero bare `.unwrap()` / `.expect()` in production code; no `#[allow(clippy::...)]`; TDD red-green-refactor; stop after 3 failed tries on the same error.
- **Backlog discipline (mandatory)**: Whenever a new idea, deferred polish, cross-platform gap, or out-of-scope defect surfaces during any task, **record it immediately in [docs/project/backlog.md](docs/project/backlog.md)** instead of letting it slip or scope-creeping the current task.
- **Cross-platform handoff discipline**: Windows is the primary development host; Linux porting, build verification, and Linux-only fixes run in local WSL2 (`ubuntu_dev` native ext4 workspace). When a Windows milestone hits a Linux trigger point (dependency lock, cross-platform integration, or release freeze), **explicitly notify the user** with the handoff checklist so they can dispatch the WSL2 agent.

## Context Pointers (Read Only What Your Branch Needs)

| When your task involves… | Read this document first |
| :--- | :--- |
| Current active tasks, Wave DAG, write whitelists & dispatch templates | [docs/project/acceptance-v0.6.0.md](docs/project/acceptance-v0.6.0.md)（`v0.6.0` **RELEASED / 已发布** 2027-01-02，`main` @ `9a9b4a7`（tag `v0.6.0`，GitHub Release 与 `update-manifest` 已核验）；最新已发布 `v0.6.0`；下一功能阶段 `v0.7.0`（Webtoon / Minimap / `BL-029` ① / `BL-084` / `BL-085`）；方案 A 排期以 [docs/project/roadmap.md](docs/project/roadmap.md) 为唯一真相源） |
| Build commands, WSL2 (`ubuntu_dev`) guardrails, GPUI 0.3.0 APIs, 3-Tries breaker | [docs/project/engineering-playbook.md](docs/project/engineering-playbook.md) |
| Deciding Partial vs Full acceptance (`Tier 0–3`) or Linux trigger timing | [docs/project/verification-policy.md](docs/project/verification-policy.md) |
| Parallel multi-agent execution & Git worktree isolation | [docs/project/agent-team-playbook.md](docs/project/agent-team-playbook.md) |
| Computer-Use (CUA) desktop UI/functional acceptance suites & Linux handoff | [qa-cua/README.md](qa-cua/README.md) |
| Logging ideas, deferred items, or future technical debt | [docs/project/backlog.md](docs/project/backlog.md) |
| Architecture decisions (`ADR-0001` – `ADR-0014`) | [docs/project/decisions/index.md](docs/project/decisions/index.md) |
| UI clean-room spec & survey gate status | [docs/project/ui-spec.md](docs/project/ui-spec.md) · [docs/project/ui-survey-gate.md](docs/project/ui-survey-gate.md) |
