---
document_id: AIPWE-WBS-P5-001
title: Phase 5 — 本地 Web 夹具控制台（AI 调用与展示）
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-20
predecessor: AIPWE-WBS-P4-001 v1.0（docs/WBS_Phase4_v1.0.md，8/8 交付、4 道门槛未达成）
---

# Phase 5 — 本地 Web 夹具控制台

> **定位**：用户明确要求“给无头浏览器核心一个 GUI 方便 AI 调用展示”。当前仓库**没有真实无头浏览器内核**，只有 P0..P4 的受控进程内夹具与 `aiwebctl` CLI。本阶段交付一个**本地 Web 控制台**：std-only Rust HTTP 服务 + 内嵌 HTML 页面 + JSON API，绑定 `127.0.0.1`，供 AI 通过 HTTP 调用夹具命令并在页面/预览面板中展示结果。

> **状态语义（不可违背）**：“完成”仅表示交付物存在且可复现执行，**不等于**浏览器兼容、无头浏览器实现、安全验收、OS 沙箱可用或 ADR/DEC 签署。`verified_execution.json` 不存在期间，`release_gate.py` 保持 rc=4（BLOCKED），本阶段门槛保持未达成，56 项群组计划测试逐项保持“未执行”。

> **边界声明**：控制台 UI 运行在用户自己的浏览器中，仅用于**展示夹具状态与调用结果**；它**不是**引擎的 DOM/JS 实现，**不是**被评测的网页，**不构成**浏览器兼容或安全证据。控制台只监听回环地址，不发起出站连接，不加载外部资源，不触碰真实凭据、文件系统或系统沙箱。

## 1. 工作包

| 编号 | 名称 | 交付物 | 状态 |
| --- | --- | --- | --- |
| P5-01 | HTTP 服务与 JSON 调用 API | `apps/aiweb-console/src/http.rs`、`src/api.rs`、`apps/aiweb-console/tests/console_api_regressions.rs` | 已交付（索引 token：`fixture_tests_passed`） |
| P5-02 | 内嵌 HTML 控制面板 | `apps/aiweb-console/src/ui.rs` | 已交付（索引 token：`fixture_tests_passed`） |
| P5-03 | 测试、WBS/索引、双语 README、证据同步 | 校验器、`docs/WBS_Phase5_v1.0.md`、`tests/results/wbs_phase5_index.json`、`evidence/execution_2026-12-20_p5_console.md` | 已交付（索引 token：`delivery_synced`） |

“已交付”仅表示交付物存在且可复现执行；不等于浏览器兼容、无头浏览器实现、安全验收或任何门槛达成。

**明确不做**：不实现真实 DOM/JS/布局/渲染；不启动不可信网页；不创建 namespace/cgroup/seccomp；不做 DNS/网络出站；不引入任何第三方 crate；不修改 `LICENSE`/`Cargo.toml` 授权声明；不代签 ADR/DEC；不把夹具通过写成浏览器兼容或安全验收。

## 2. 接口契约

- `GET /`：返回内嵌 HTML 页面（无外部脚本/字体/样式依赖）。
- `GET /api/health`：返回 `{"status":"ok","engine":"fixture-console","acceptance":"fixture_only"}`。
- `GET /api/capabilities`：从 `aiweb_core::capability_manifest::CapabilityManifest` 生成 JSON 能力清单。
- `POST /api/invoke`：请求体 `{"command":"capabilities|demo|task-demo|status-demo"}`；返回 `{"command":...,"ok":true,"output":[...]}`；未知命令返回 400 与 `{"ok":false,"error":"unknown_command"}`。
- 所有响应包含 `Content-Type`、`Content-Length`、`Connection: close`、`Cache-Control: no-store`、`X-Content-Type-Options: nosniff`。HTTP 解析拒绝畸形请求行与超长请求。

## 3. 门槛

| 门槛 | 名称 | 判据 | 当前判定 |
| --- | --- | --- | --- |
| G-P5-1 | 控制台可复现 | API 与 UI 测试全绿、变异证伪（若新增守卫） | 未达成（交付不等于门槛达成） |
| G-P5-2 | 零依赖与供应链一致 | 供应链校验器 rc=0、Cargo.lock 仅三个本地包 | 未达成 |
| G-P5-3 | 交付同步 | 索引/双语 README/证据齐备 | 未达成 |
| G-P5-4 | P5 出关评审 | G-P5-1..3 + 真实 Linux 沙箱证据 + ADR/DEC 签署 | 未达成（`verified_execution.json` 缺失） |

## 4. 验证

交付前：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`、11 个离线校验器（含本阶段新增 `validate_wbs_phase5.py`）、红绿门禁（不新增变异则保持 19 项）、`run_all.sh`、`release_gate.py`（预期 rc=4）。主工作区独立复跑，不采信子代理自报。

## 5. 集成记录（2026-12-20，P5-03 同步）

### 5.1 并行 worktree 与合并

| 工作包 | 分支 | 实现提交 | 合并提交（dev） |
| --- | --- | --- | --- |
| P5-01 | `wp-p5-01` | `224b5fd` | `4144027` |
| P5-02 | `wp-p5-02` | `9c2ebaf` | `943a041` |

两个 worktree 并行实现后逐个 rebase 到 `dev` 并按 P5-01 → P5-02 顺序 `--no-ff` merge；P5-03 在 `wp-p5-03`（基于已含 P5-01/02 的 `dev`，基线 `943a0412db6bb8840b885e8483d194595dc86ffc`）做交付同步，未 rebase / 未 merge。

### 5.2 本轮真实执行（独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p5-03`）

| 命令 | rc |
| --- | --- |
| `cargo fmt --all -- --check` | 0 |
| `cargo test --workspace --all-targets --quiet` | 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 |
| `python3 tests/scripts/validate_wbs_phase5.py` | 0 |
| `python3 tests/scripts/validate_supply_chain.py` | 0 |
| `python3 tests/scripts/release_gate.py` | 4（BLOCKED：无 `verified_execution.json`） |

全量测试计数：汇总 `cargo test --workspace --all-targets --quiet` 所有 `test result: ok. N passed`，**554 passed / 0 failed**；2 项 stress 按设计 ignored（非 ST 证据）。其中 P5 控制台 API 红测 12 项、`aiweb-core` 单测 265 项、其余集成/红测沿用既有基线。

**布局事实（如实记录）**：`aiweb-console` crate 只有 `main.rs` 二进制入口，**没有 lib target**；`cargo test -p aiweb-console --lib` 会因无 lib target 返回 rc=101，属 N/A，不是失败。控制台测试通过 `--bin aiweb-console` 或 `--workspace --all-targets`（本轮采用后者）覆盖。索引中 P5-02 的 `exit_evidence` 已按此事实更正。

### 5.3 门槛与红线

G-P5-1..G-P5-4 四道门槛**全部保持未达成**（`verified_execution.json` 缺失）；`release_gate.py` rc=4 不变。索引 gates 全部 `achieved: false`。56 项群组计划测试逐项保持“未执行”，ADR/DEC 与 LICENSE 决策保持未签署，本阶段不代签任何文件。

**红线声明**：本控制台是绑定 `127.0.0.1` 的本地回环夹具控制面，**不是**真实无头浏览器/DOM/JS/布局/渲染实现，**不构成**浏览器兼容或安全验收证据，不证明沙箱可用、公网可达或需求覆盖。文档同步与校验器通过不得替代真实 Linux 沙箱执行证据；不得把夹具通过写成任何门槛达成。
