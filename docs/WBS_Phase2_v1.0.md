---
document_id: AIPWE-WBS-P2-001
name: AI 原生并行 Web 内核 — 第二阶段工作分解结构（P2 前置：夹具硬化与决策包）
version: 1.0.0
status: 受控迭代计划（用于排期与追踪，非进度完成证明）
date: 2026-12-19
language: zh-CN
parent: AIPWE-WBS-001 v1.0（docs/WBS_v1.0.md，44 个工作包）
predecessor: AIPWE-WBS-P1-001 v1.0（docs/WBS_Phase1_v1.0.md，13/13 交付、4 道门槛未达成）
upstream:
  - AIPWE-RD-001 v1.1
  - AIPWE-BD-001 v1.1
  - AIPWE-DD-001 v1.1
  - AIPWE-TD-001 v1.0
---

# 第二阶段工作分解结构（P2）v1.0 — P1 出关缺口补齐批次

> **定位**：P1 的 13 个工作包已全部交付，但 G-P1-1..4 按校验器规则**保持未达成**（`verified_execution.json` 缺失、ADR/DEC 全部未签署、无真实 Linux 沙箱）。按 `WBS_Phase1_v1.0.md` §8，P2 的真实内核实现（DOM/JS/网络/OS 沙箱）**不得启动**。本计划（P2）因此只做三件不越界的事：**补齐不依赖沙箱的证据与决策包**、**把 P1 已建立语义核心扩展到第二批进程内夹具**、**把变异红绿门禁从 8 项扩到 11 项**。
>
> **状态语义（不可违背）**：“完成”仅表示交付物存在且可复现执行，不等于“浏览器兼容”“通过安全验收”“ADR/DEC 已签署”或“可公网部署”。ADR/DEC 只能由架构委员会/权利人签署；代理只能准备证据包。`verified_execution.json` 不存在期间，`release_gate.py` 必须保持 rc=4（BLOCKED），本计划全部门槛保持未达成。

## 1. 阶段范围（In / Out）

| 类别 | P2 范围内 | P2 明确不做 |
|---|---|---|
| 供应链 | LICENSE 决策备忘录（选项/影响/建议/签署栏留空）+ 只读一致性校验脚本 | 擅自修改 `LICENSE`、`Cargo.toml` 的 `license` 字段或代写 Apache-2.0 全文 |
| 负例目录 | SEC 负例目录 v1.1：为 P2 新夹具登记负例场景与映射 | 宣称负例通过等于安全验收 |
| 夹具代码 | `clock_lease.rs`、`effect_journal.rs`、`negotiation.rs`、`fair_queue.rs`、`audit_trail.rs`（仅进程内确定性模型） | 真实 DOM/JS/布局渲染、真实网络/SSE/HTTP、OS 沙箱、持久化存储或 WAL/fsync、真实调度器/性能基准 |
| 测试工具 | `run_red_green_gate.py` 8→11 项变异扩展 | 把 56 项群组计划测试标记为已通过 |
| 发布 | 无 | 任何形式的发布放行、门禁放宽或 `verified_execution.json` 伪造 |

## 2. 编码与追踪规则

- 工作包编码 `P2-NN`，子任务 `P2-NN-Tn`；每个 WP 声明 `父WP`（指向 v1.0 的 `WP-x.yy`）。
- 必填字段：交付物、依赖、需求/设计映射、阻断决策、责任角色、估算（人日区间）、**退出证据（可复现命令 + 预期结果）**。
- `scope` 取值：`fixture_only` / `dossier_only` / `planning_only` / `environment_dependent`。
- 完成定义 DoD = 交付物合入 + 退出证据可复现 + 索引/追踪同步 + 能力清单一致；缺一不得标记完成。
- 依赖方向遵循 BD §3：`api/bridge → application → ports/types ← engine adapters`；新模块只依赖 `crate::{EngineError, EngineResult}`，不反向依赖 `ports`/适配器。
- **并行约定**：多 worktree 并行时，各自只用独立 `CARGO_TARGET_DIR`；`lib.rs` 仅允许各 WP 按字母序插入自己的 `pub mod` 一行，冲突由主会话统一解决。

## 3. P2 工作包总览

### 轨道 A — 治理、供应链与负例（不代签）

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P2-01 | LICENSE 决策包与供应链一致性校验 | `docs/supply_chain/LICENSE_DECISION_MEMO.md`（MIT / 双许可 / 现状三选项、影响面、条件式建议、签署栏留空）+ `tests/scripts/validate_supply_chain.py`（只读：Cargo.lock 零第三方、SBOM 组件一致、许可文本与声明差异必须已登记为待权利人决策） | P1-04 | WP-1.04、WP-8.01 | NFR-018、FR-063、DD §13 | DEC-03 | 工具链/安全 → 权利人签署 | 3–5 | `dossier_ready_unsigned` |
| P2-02 | SEC 负例目录 v1.1（P2 夹具负例登记） | `docs/design/SEC_Negative_Catalog_v1.1.md`：为 P2-03..06/08 的新夹具逐项登记负例场景、期望拒绝语义、对应守卫测试名，全部标注 fixture-only 非安全验收 | P2-03..06、P2-08 | WP-7.03、WP-3.09 | RED-DD 全表、RED-BD-019..026、IF-009 | ADR-RED-004 | QA/安全 | 3–5 | `catalog_v1_1_fixture_only` |

### 轨道 B — 语义核心夹具（第二批，进程内确定性模型）

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P2-03 | 时钟/租约与 fencing 夹具 | `clock_lease.rs`：`LeaseClock`（boot_id + 单调 tick）、`Lease`（到期闭区间、epoch fencing token 全局严格单调不复用）、`LeaseManager`（issue/renew/revoke/authorize_write/active）；覆盖过期、旧 epoch 被 fencing、撤销后拒绝、跨 boot 失效、时钟回拨拒绝、非持有者未授权 | P1-05 | WP-3.01、WP-5.02 | FR-011/012、DD-011、DD §8.5 | ADR-DD-008 | 内核开发 | 5–8 | `fixture_tests_passed` |
| P2-04 | 效果日志追加与崩溃恢复夹具 | `effect_journal.rs`：`JournalKind`/`JournalRecord`/`EffectJournal`（append-only、转移校验、`crash_drop_tail`、`from_records_unchecked`、`recover`）；恢复判定 NotSent/Uncertain/TransportConfirmedUnverified/FailedNoEffect/BusinessConfirmed 与 `retry_safe`；uncertain 永不可盲重放、中间缺口→`EventGap`、冲突镜像→`Conflict`、恢复幂等 | P1-05、P1-07 效果契约 | WP-3.06、WP-2.04 | FR-010/054、DD-031/033 | DEC-13、ADR-DD-006 | 内核开发 | 6–10 | `fixture_tests_passed` |
| P2-05 | 协议版本与能力协商夹具 | `negotiation.rs`：`Version`（严格解析/序/Display）、`ServerPolicy`（supported/minimum/deprecated 自洽校验）、`negotiate`（最高共同版本、无交集/无共同→`UnsupportedFeature` 不隐式降级）、`FeatureCatalog` + `negotiate_features`（未知/版本不足显式列出，strict 失败关闭） | P1-05 | WP-8.03、WP-4.06 | FR-045/073、IF-005、DD §8.6 | DEC-06、DEC-11 | 内核开发 | 5–8 | `fixture_tests_passed` |
| P2-06 | 租户加权公平队列夹具 | `fair_queue.rs`：`WeightedFairQueue`（容量上限、权重校验、未知租户 `Unauthorized`、重复在队 item `Conflict`）；确定性配额轮询：满轮权重比例精确、工作守恒、无饥饿上界、`remove_tenant` 后仍公平；不宣称性能基准 | P1-05 | WP-5.01 | FR-006/007、NFR-022 | — | 内核开发 | 6–10 | `fixture_tests_passed` |
| P2-08 | 审计追踪脱敏与防篡改链夹具 | `audit_trail.rs`：`AuditLog`（有界容量淘汰 + `dropped` 计数、`seq` 单调不复用）、敏感键/`bearer`/`basic` 前缀值脱敏、超长截断、租户隔离查询（空租户 `Unauthorized`）、FNV-1a 64 哈希链 `verify_chain`（篡改→`Conflict`）、`export_jsonl` 正确转义且不含明文秘密 | P1-05 | WP-3.06、WP-7.03 | FR-040/049、NFR-006 | — | 内核开发 | 6–10 | `fixture_tests_passed` |

### 轨道 C — 测试工具

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P2-07 | 红绿门禁扩展 8→11 项变异 | 扩展 `run_red_green_gate.py`：为 P2 新夹具新增 3 项变异（过期/旧 epoch 租约未拒绝、崩溃后 uncertain 可重试、审计敏感值未脱敏），保持隔离 worktree、红 rc≠0 / 绿 rc=0；重生成 `red_green_matrix.json` | P2-03..06、P2-08 | WP-7.01、WP-8.01 | DD-081、NFR-014 | — | QA/工具链 | 4–6 | `mutation_gate_11_of_11_passed` |

## 4. 退出证据（DoD 的可复现命令）

| ID | 退出证据命令 | 预期结果 |
|---|---|---|
| P2-01 | `python3 tests/scripts/validate_supply_chain.py && cargo build --locked --workspace` | rc=0；输出 `license_consistency: mismatch_documented_pending_owner_decision`；`LICENSE`/`Cargo.toml` 未被改动 |
| P2-02 | `python3 tests/scripts/validate_wbs_phase2.py` | rc=0；目录中每个 P2 夹具负例都有对应守卫测试名，且无“已验收”字样 |
| P2-03..06、P2-08 | `cargo test --workspace --all-targets && cargo clippy --workspace --all-targets -- -D warnings` | 全绿；新模块注释标明 fixture only、非真实引擎/沙箱/存储/网络 |
| P2-07 | `python3 tests/scripts/run_red_green_gate.py` | rc=0；11/11 变异红→绿，矩阵无空守卫 |
| 全部 | `bash tests/scripts/run_all.sh` 及 `python3 tests/scripts/release_gate.py` | run_all rc=0；release_gate 仍 rc=4（BLOCKED） |

## 5. 关键路径与并行建议

```text
关键路径（P2 衔接 P1 出关缺口）：
P2-01 ∥ P2-02(前置：无) ∥ [P2-03 ∥ P2-04 ∥ P2-05 ∥ P2-06 ∥ P2-08] → P2-07 → P2 出关评审

解除 P2 真实实现禁令的前提（仍未满足）：
G-P1-1..4 + 真实 Linux 沙箱环境 + 架构委员会/权利人签署
```

第一波 6 个独立 worktree 并行（P2-01/03/04/05/06/08）；第二波 2 个（P2-02 负例目录、P2-07 红绿扩展）依赖第一波合入。每个分支合并前由主会话在 worktree 内 `git rebase dev` 并跑全量门禁，再 `--no-ff` merge 回 `dev`。

## 6. P2 阶段门槛（Gate）

| 门槛 | 名称 | 必备证据 | 当前判定 |
|---|---|---|---|
| G-P2-1 | 决策与供应链包齐备 | P2-01 备忘录（未签署）+ 校验器 rc=0；P2-02 负例目录 v1.1 | 未达成（LICENSE 决策待权利人签署） |
| G-P2-2 | 夹具硬化批次可复现 | P2-03..06/08 测试全绿 + P2-07 11/11 变异红→绿 | 未达成（工作交付不等于门槛达成；仍需证据链） |
| G-P2-3 | 证据链诚实可用 | staging P0=`not_available`、`verified_execution.json` 不存在、`release_gate` rc=4 | 未达成 |
| G-P2-4 | P2 出关评审 | G-P2-1..3 + 真实 Linux 沙箱证据 + 委员会/权利人签署 | 未达成 |

**P2 出关不等于 AC-01 达成**：AC-01 仍需真实 DOM/JS/事件闭环、OS 沙箱安全边界与能力矩阵出关证据；P2 不解除 `WBS_Phase1_v1.0.md` §8 的实现禁令。M1..M4 保持未达成。

## 6.1 集成记录（2026-12-19，P2 全部 8 个工作包）

> 两波并行：第一波 6 个独立 worktree + 6 个子代理（P2-01/03/04/05/06/08），第二波 2 个（P2-02/07，依赖第一波）。每个分支先在自身 worktree 内 `git rebase dev`（全部无冲突；`lib.rs` 各只按字母序追加一行 `pub mod`，自动合并），再由主会话在主工作区 `--no-ff` merge 并独立复跑验证。每 worktree 使用独立 `CARGO_TARGET_DIR`（`F:/XINGTIAN_wt/_targets/<wp>`），不共享全局 target；合并后临时 worktree 已清理，特性分支保留。证据见 `evidence/execution_2026-12-19_p2_parallel.md`。

| WP | 分支 | 交付 | 主会话独立复核 |
|---|---|---|---|
| P2-01 | `wp-p2-01-license` | `LICENSE_DECISION_MEMO.md`（A/B/C 选项、条件式建议、签署栏留空、未改 LICENSE/Cargo.toml）+ `validate_supply_chain.py` | 合并 `b55ef3d`；校验器 rc=0，`mismatch_documented_pending_owner_decision` |
| P2-08 | `wp-p2-08-audit` | `audit_trail.rs`（脱敏/有界淘汰计数/租户隔离/FNV-1a 哈希链/JSONL 转义）+ 7 单测 + 9 红测 | 合并 `87f5ef7`；`audit_trail_regressions` 9 passed |
| P2-04 | `wp-p2-04-journal` | `effect_journal.rs`（追加日志/转移校验/`crash_drop_tail`/`recover` 幂等；Uncertain 永不 retry_safe）+ 6 单测 + 11 红测 | 合并 `85cd3d1`；`effect_journal_regressions` 11 passed |
| P2-05 | `wp-p2-05-negotiation` | `negotiation.rs`（`Version`/`ServerPolicy`/`negotiate`/`FeatureCatalog`/`negotiate_features`）+ 8 单测 + 10 红测 | 合并 `b2679f1`；`negotiation_regressions` 10 passed |
| P2-03 | `wp-p2-03-clocklease` | `clock_lease.rs`（`LeaseClock`/`Lease`/`LeaseManager`，固定检查顺序、epoch fencing、跨 boot/回拨失效）+ 5 单测 + 8 红测 | 合并 `7b0a93f`；`clock_lease_regressions` 8 passed |
| P2-06 | `wp-p2-06-fairqueue` | `fair_queue.rs`（加权配额轮询、工作守恒、无饥饿上界、`remove_tenant`）+ 9 单测 + 11 红测 | 合并 `0ef703d`；`fair_queue_regressions` 11 passed |
| P2-02 | `wp-p2-02-seccatalog` | `docs/design/SEC_Negative_Catalog_v1.1.md`（50 条场景，5 模块，v1.0 未改）+ `validate_sec_catalog.py` | 合并 `8f49c59`；校验器 rc=0（50 场景 / 50 去重守卫全部解析） |
| P2-07 | `wp-p2-07-redgreen3` | `run_red_green_gate.py` 8→11（按条目 `target`；新增 P2-03 过期边界、P2-04 uncertain retry_safe、P2-08 敏感键未脱敏三条变异）+ 重生成矩阵 | 合并 `021eea8`；主工作区隔离 worktree 独立复跑 11/11 红→绿，rc=0 |

统一验证（独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/main`）：**240 passed / 0 failed**（110 单测 + 130 集成/红测；P2 新增 84 项 = 35 单测 + 49 红测），2 项 stress fixture 按设计 ignored；`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`validate_traceability.py`、`validate_wbs.py`、`validate_wbs_phase1.py`、`validate_wbs_phase2.py`、`validate_supply_chain.py`、`validate_sec_catalog.py` 全部 rc=0；`release_gate.py` 仍 rc=4（BLOCKED）。`test_registry.json` 56 项群组计划逐项保持 `未执行`。

**P2-07-T1 门禁抗干扰加固（补充提交）**：主会话独立复跑时观测到 Windows 瞬时链接错误（LNK1104，exe 被短暂占用）使 cargo 返回 101，旧判定把它误读为“红”并把还原后绿判为失败。随后在独立 worktree（`wp-p2-07b-gate-robust`，合并 `5a75209`）把 `run_red_green_gate.py` 改为结果三分类：`ok`（rc=0 且 `test result: ok.`）、`test_failed`（含 `test result: FAILED`）、`infra_error`（其余，含编译/链接/被终止）；仅 `test_failed` 计红、绿必须 `ok`、`infra_error` 自动重试 4 次（间隔 1.5s）仍失败则该条判失败并打印 cargo 输出末 20 行，绝不计入红。矩阵每条新增 `red_classification`、`green_baseline_classification`、`green_restored_classification` 与 `attempts`。子代理运行中 14 次瞬时基础设施错误全部经重试恢复，11/11 通过（红全部 `test_failed`、绿全部 `ok`）；主会话独立复跑结果见 `evidence/execution_2026-12-19_p2_parallel.md`。

**门槛结论**：G-P2-1..4 按索引规则全部维持未达成（`verified_execution.json` 缺失、ADR/DEC 与 LICENSE 决策未签署、无真实 Linux 沙箱）。本轮交付不解除真实 DOM/JS/网络/沙箱实现禁令。

## 7. 维护规则

- 任何 P2 WP 状态改为“完成”，必须同时提交可复现命令、真实退出码、代码 SHA、环境 digest，并同步 `wbs_phase2_index.json`、`test_registry.json` 与能力清单。
- ADR/DEC 状态只能由人类签署变更；`dossier_ready_unsigned` 不得自动晋升；代理不代签。
- 禁止用 Fixture 通过替代 ST/SEC/WPT/PERF；禁止把 `not_available` 写成 `passed`；禁止在 DEC-04/10 未签署时开放公网。
- 需求 ID（FR/NFR/BR/IF）、设计控制 ID（DD/BD）、ADR/DEC ID 保持稳定；废弃不复用。
- 每次变更执行六维影响评估：兼容性、安全性、资源效率、Playwright Bridge、测试覆盖、Agent 信任边界（DD §13）。
- 估算为人日区间，属排期假设，不得作为性能或成本承诺。
