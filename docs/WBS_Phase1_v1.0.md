---
document_id: AIPWE-WBS-P1-001
name: AI 原生并行 Web 内核 — 下一阶段工作分解结构（P1）
version: 1.0.0
status: 受控迭代计划（用于排期与追踪，非进度完成证明）
date: 2026-12-18
language: zh-CN
parent: AIPWE-WBS-001 v1.0（docs/WBS_v1.0.md，44 个工作包）
upstream:
  - AIPWE-RD-001 v1.1
  - AIPWE-BD-001 v1.1
  - AIPWE-DD-001 v1.1
  - AIPWE-TD-001 v1.0
---

# 下一阶段工作分解结构（P1）v1.0

> **定位**：本文件是 `docs/WBS_v1.0.md` 的**下一迭代计划**，不是替代。v1.0 给出 R0–R4 全量 44 个工作包；P1 从中选出当前环境**可真实推进**、且能解锁后续关键路径的工作，细化为可验收的任务。
>
> **状态语义（不可违背）**：P1 中“完成”仅表示**交付物存在且可复现执行**，不等于“浏览器兼容”“通过安全验收”“ADR 已签署”或“可公网部署”。ADR/DEC 只能由架构委员会/要件方签署，研发只能准备证据包。所有 ST/SEC/WPT/PERF 出关以 `tests/results/verified_execution.json` 的真实 Linux 沙箱证据为前提；该文件当前不存在，`release_gate.py` 正确返回 4（BLOCKED）。
>
> **P1 阶段目标**：把已通过的 Fixture 原型（100 项测试 / 5 项变异红绿）转化为**可签署的决策证据包 + 不可伪造的证据链工具 + 语义核心 Fixture**，为 P2 的 DOM/JS 闭环与 OS 沙箱前置评估清障。

## 1. 阶段范围（In / Out）

| 类别 | P1 范围内 | P1 明确不做 |
|---|---|---|
| 治理 | ADR/DEC 证据包整理与风险影响评估（不代签） | 宣称任何 DEC/ADR 已冻结 |
| 工具 | 证据链生成器、供应链清单、红绿门禁扩展 | 伪造 `verified_execution.json` 的 P0 通过状态 |
| Fixture 代码 | 稳定类型/ports、Page 代际/事件顺序、版本快照/Diff、Locator/写入仲裁的**进程内模型** | 真实 HTML5 DOM、JS 引擎、布局/渲染、网络出口、OS 沙箱 |
| 评估 | 组件选型的 POC 协议与许可证矩阵、平台威胁模型大纲、Chromium Oracle 安装尝试（诚实记录） | 在 DEC-02/03/04/10 未冻结前引入第三方引擎或开放公网 |
| 测试 | Fixture 单测/红测、变异红绿、SEC 负例目录、群组计划追踪刷新 | 把 56 项群组计划测试标记为已通过 |

## 2. 编码与追踪规则

- 工作包编码 `P1-NN`，子任务 `P1-NN-Tn`；每个 WP 必须声明 `父WP`（指向 v1.0 的 `WP-x.yy`）。
- 字段必填：交付物、依赖、需求/设计映射、阻断决策、责任角色、估算（人日区间）、**退出证据（可复现命令 + 预期结果）**。
- `scope` 取值：`fixture_only`（进程内可跑）、`dossier_only`（仅证据包）、`planning_only`（仅计划/评估）、`environment_dependent`（依赖外部环境，结果须如实记录）。
- 完成定义 DoD = 交付物合入 + 退出证据可复现 + 追踪矩阵/WBS 索引同步 + 能力清单与实际实现一致；缺一不得标记完成。
- 依赖方向遵循 BD §3：`api/bridge → application → ports/types ← engine adapters`；types/ports 不得反向依赖实现（RISK-06）。
- **并行注意**：本阶段多个 Fixture WP 都会触碰 `lib.rs` 模块注册。若采用多 worktree 并行，模块注册必须由单一协调者统一整理，或各 WP 只新增模块文件、不自行改 `lib.rs`——避免上一轮 4 分支同时改同一行带来的合并噪音。

## 3. P1 工作包总览

### 轨道 A — 治理与证据（解锁后续全部门禁）

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P1-01 | ADR 可签署证据包 A | `docs/adr/` 下 ADR-DD-006（ActionStatus）、ADR-DD-007（多流游标）、ADR-DD-008（时钟/租约）、ADR-RED-004（隔离）四份**草案**：POC commit 链接、红绿矩阵行、风险影响评估、签署栏留空 | 已完成的 task/action_status/event_cursor/context/storage_key + 对抗回归 + 红绿矩阵 | WP-1.03、WP-3.06、WP-4.07、WP-3.01、WP-3.09 | FR-010/037/011/019、DD-024/031/033、DD §8.5.1 | ADR-DD-006、ADR-DD-007、ADR-DD-008、ADR-RED-004 | 内核开发整理 → 架构委员会签署 | 6–10 | `dossier_ready_unsigned` |
| P1-02 | DEC-13 冻结包 + DEC-05 评估备忘录 | DEC-13 副作用/授权证据包（effects_state 正交、高风险审批 token、POC 链接）；DEC-05 传输评估：建议**维持暂定**，说明无 HTTP 服务/无负载实测 | P1-01 的效应证据 | WP-1.03、WP-2.05、WP-2.07 | FR-036/049/055、DD-010、DD §8.6 | DEC-13、DEC-05 | 安全/内核 → 架构委员会 | 4–6 | `dossier_ready_unsigned` |
| P1-03 | 证据链生成器与不可伪造门禁 | `schemas/verified_execution.schema.json`、`tests/scripts/build_verified_execution.py`：读取真实运行产物，`--stage` 只写 `verified_execution.staging.json` 且 P0 状态为 `not_available`；无 Linux sandbox digest / code_sha / signed_adr_approvals 时`--promote` 拒绝生成正式文件 | 现有 `release_gate.py`、`evidence/*.json` | WP-7.06、WP-8.01 | §13、DD-081、NFR-014 | — | 工具链/QA | 5–8 | `fixture_tooling_only_release_gate_blocked` |
| P1-04 | 供应链与许可证基线 | `docs/supply_chain/SBOM.json`、`LICENSE_MATRIX.md`（Cargo.lock 已跟踪无需新增）；明确无第三方 Crate，如实记录 LICENSE 与清单差异 | WP-1.01 | WP-1.04 | NFR-018、FR-063 | DEC-03 | 工具链/安全 | 3–5 | `supply_chain_baseline_done`（许可证差异待权利人决策） |

### 轨道 B — Fixture 语义核心（进程内模型，可在本机真实跑）

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P1-05 | 稳定类型与 ports 边界 | `types.rs`：ID newtype/Generation 单调/VersionVector 严格偏序与并发不可比/merge/BootStamp 跨 boot 拒绝；`ports.rs`：9 个 port trait（无 adapter 反向依赖） | WP-2.01 既有标识 | WP-2.01 | FR-001、DD-001、BD §3 | DEC-08 | 内核开发 | 6–10 | `fixture_tests_passed`（6 新红测） |
| P1-06 | Page/Realm/Agent-Loop 代际与事件顺序 Fixture | `page.rs`：page_generation/document_epoch、事件循环所有权 token、task 与 microtask 顺序模型、与 ContextHandle 的代际联动；明确注释非真实 JS 事件循环 | P1-05、`context.rs` | WP-3.02 | FR-023/067、DD-012/013 | ADR-RED-001 | 内核开发 | 8–12 | `fixture_tests_passed` |
| P1-07 | 版本化语义快照与 Diff Fixture | `snapshot.rs`：read-footprint 界限、版本向量快照、Diff、代际失效检测；不承诺跨页全局一致 | P1-06、`state.rs` | WP-4.01 | FR-013/017/032/039、DD-013/025 | ADR-RED-002、ADR-DD-001 | 内核开发 | 8–12 | `fixture_tests_passed` |
| P1-08 | 动态 Locator 与严格 CAS 写入仲裁 Fixture | `locator.rs`：稳定定位 + 版本前置条件 + 无静默重取 + 严格 CAS 写入仲裁与幂等键（冲突语义复用 `error_codes.rs`；写锁超时未实现） | P1-07 | WP-4.02、WP-4.03 | FR-014/015/033/034/066、DD-020/026 | ADR-RED-002 | 内核开发 | 10–14 | `fixture_tests_passed` |

### 轨道 C — 阻断项前置评估（只出计划，不越界实现）

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P1-09 | DEC-02/03 组件选型 POC 协议 | 候选清单、许可证矩阵、微任务/DOM 绑定事件顺序测试规格、Layout/geometry 差分 oracle 规格；**不引入第三方依赖、不改 crate 为“已选型”** | — | WP-3.03、WP-3.04 | FR-020/021/022/023、DD-005/007/018 | DEC-02、DEC-03 | 架构/内核 | 5–8 | `planning_only_protocol_done` |
| P1-10 | 平台与沙箱前置评估 | 平台矩阵、威胁模型大纲、权限/命名空间清单、只读探针 `probe_platform.py`（实测 Windows 报 `sandbox_available: false`）；公网保持关闭 | — | WP-3.08、WP-7.02、WP-7.03 | FR-031/055、DD-016、DD §12 | DEC-04、DEC-10 | 安全/平台 | 4–6 | `planning_only_probe_executed` |

### 轨道 D — 测试、证据与边界声明

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P1-11 | 新模块红绿门禁扩展 | 扩展 `run_red_green_gate.py`：为 P1-05..P1-08 的不变量新增变异项，保持隔离 worktree、红 rc≠0 / 绿 rc=0；更新 `red_green_matrix.json` | P1-05..P1-08 | WP-7.01、WP-8.01 | DD-081、NFR-014 | — | QA/工具链 | 5–8 | `mutation_gate_8_of_8_passed` |
| P1-12 | Chromium Oracle 引导尝试 | 在 `tests/playwright` 实际执行 `npm install && npx playwright install chromium && npm test`；把真实退出码写入证据；失败则维持 `partial_oracle_not_installed` 与 manifest `UNSUPPORTED` | — | WP-2.06、WP-7.04 | FR-048、DD-006、DEC-06/11 | DEC-06、DEC-11 | QA/工具链 | 2–4 | `oracle_installed_and_ran_2_passed` |
| P1-13 | 群组计划追踪刷新 + SEC 负例目录 | `test_registry.json` 增加 P1 Fixture 测试到 56 项群组计划的映射但全部保持 `未执行`；SEC 负例目录把 A-1..A-4/B-1 对抗回归映射为 P0 候选（仅 Fixture 不变量，非安全通过） | P1-01、P1-11 | WP-7.03、WP-8.03 | RED-DD-001..010、RED-BD-019..026、IF-009 | — | QA/安全 | 4–6 | `traceability_refreshed_sec_catalog_done` |

## 4. 退出证据（DoD 的可复现命令）

| ID | 退出证据命令 | 预期结果 |
|---|---|---|
| P1-01/02 | `python3 tests/scripts/validate_wbs.py && python3 tests/scripts/validate_wbs_phase1.py` | rc=0；四份草案含 POC 链接与空签署栏，无“已冻结”字样 |
| P1-03 | `python3 tests/scripts/build_verified_execution.py --stage && python3 tests/scripts/release_gate.py` | staging 中 P0 为 `not_available`；正式文件不存在；release_gate rc=4 |
| P1-04 | `cargo build --locked --workspace && python3 tests/scripts/validate_traceability.py` | rc=0；无第三方 Crate 声明与实际一致 |
| P1-05..P1-08 | `cargo test --workspace --all-targets && cargo clippy --workspace --all-targets -- -D warnings` | 全绿；新模块注释标明 `fixture only` |
| P1-09/10 | 评审记录 + 探针真实输出 | 不引入引擎/沙箱代码；公网保持关闭 |
| P1-11 | `python3 tests/scripts/run_red_green_gate.py` | 全部变异红→绿；矩阵无空守卫 |
| P1-12 | 实际命令输出归档 | 成功则记录通过项；失败则如实记录并保持未安装状态 |
| P1-13 | `python3 tests/scripts/validate_traceability.py` | rc=0；56 项群组计划仍为 `未执行` |

## 5. 关键路径与并行建议

```text
关键路径（决定 P2 能否进入 DOM/JS 闭环）：
P1-05 → P1-06 → P1-07 → P1-08 → P1-11 → P1-13 → P2 出关评审

可并行轨道（互不阻塞，但注意 lib.rs 注册冲突）：
轨道 A：P1-01 → P1-02 → P1-03 → P1-04
轨道 C：P1-09 ∥ P1-10
轨道 D：P1-12（环境依赖）∥ P1-13（依赖 P1-11）
```

建议排期：先启动轨道 A（治理解锁）与 P1-05（类型基座）并行；P1-06..P1-08 串行推进语义链；P1-09/P1-10/P1-12 可穿插等待期完成。**所有并行分支在合并前必须由主会话统一 rebase 到 `dev` 并跑全量门禁**（沿用上一轮经验：独立 `CARGO_TARGET_DIR` 排除共享缓存串扰）。

## 6. P1 阶段门槛（Gate）

| 门槛 | 名称 | 必备证据 | 当前判定 |
|---|---|---|---|
| G-P1-1 | 决策包齐备 | P1-01/02 四份 ADR 草案 + 两份 DEC 材料，全部**未签署** | 未达成（草案已交付；全部未签署，按规则不得判达成） |
| G-P1-2 | 证据链诚实可用 | P1-03 staging 含 `not_available`；`verified_execution.json` 不存在；release_gate rc=4 | 未达成（staging 与 promote 失败关闭已交付；正式证据文件缺失） |
| G-P1-3 | Fixture 语义核心可复现 | P1-05..P1-08 + P1-11：测试全绿、变异全红→绿 | 未达成（Fixture 工作与 11/11 变异已通过；门槛需正式证据链，`verified_execution` 缺失） |
| G-P1-4 | P1 出关评审 | 上述三项 + P1-09/10/12/13 真实记录；P2 计划草案产出 | 未达成（P1-09/10/12/13 记录与 P2/P3 计划已产出；评审与签署未进行） |

**P1 出关不等于 AC-01 达成**：AC-01 仍需 DOM/JS/事件闭环、OS 沙箱安全边界与能力矩阵出关证据。M1（AC-01）、M2（AC-02）、M3（AC-03）、M4（AC-04）在 P1 中保持未达成。

## 6.1 本轮并行集成记录（2026-12-19）

> 6 个可在当前环境真实推进的工作包用独立 worktree + 子代理并行实现，逐个 rebase 到 `dev` 并 `--no-ff` merge，全部无冲突。证据见 `evidence/execution_2026-12-19_p1_parallel.md`。

| WP | 分支 | 交付 | 验证 |
|---|---|---|---|
| P1-01 | `wp-p1-01-adr` | 4 份 ADR 草案（DD-006/007/008、RED-004），证据链接核实、签署栏留空 | 校验器 rc=0；DD-008 如实标注证据缺口 |
| P1-03 | `wp-p1-03-evidence` | JSON Schema + 证据链生成器（stage/fail-closed promote） | 18 个 P0 全 `not_available`；promote 缺证据 rc=2 拒写；release_gate 未改 |
| P1-04 | `wp-p1-04-supply` | SBOM + 许可证矩阵 | `cargo build --locked` 通过；许可证差异留给权利人决策 |
| P1-05 | `wp-p1-05-types` | `types.rs` + `ports.rs` + 6 红测 | 新增 6 项全过；clippy/fmt rc=0 |
| P1-09 | `wp-p1-09-poc` | DEC-02/03 选型 POC 协议 | 未引入依赖；纯计划 |
| P1-10 | `wp-p1-10-sandbox` | 平台/沙箱评估 + 只读探针 | 探针实测 `sandbox_available: false`；未联网/未改系统 |

统一验证：**106 passed / 0 failed**（含新增 6 项 types/ports 回归），2 项 stress fixture 按设计 ignored；fmt/clippy/三套校验器全绿；`release_gate.py` 仍 rc=4（正确失败关闭）。

**未在本轮范围**：P1-02、P1-06、P1-07、P1-08、P1-11、P1-12、P1-13 保持原状态。关键路径下一批应为 P1-06（依赖已完成的 P1-05）→ P1-07 → P1-08 → P1-11 → P1-13。

## 6.2 第二波并行集成记录（2026-12-19，P1 全部 13 个工作包完成）

> 剩余 7 个工作包分两波用独立 worktree + 子代理并行实现，逐个 rebase 到 `dev` 并 `--no-ff` merge。P1-06 的 `lib.rs` 模块声明冲突按字母序解决（保留 locator + page），其余无冲突。证据见 `evidence/execution_2026-12-19_p1_wave2.md`。

| WP | 分支 | 交付 | 验证 |
|---|---|---|---|
| P1-02 | `wp-p1-02-dec13` | DEC-13 冻结包草案 + DEC-05 备忘录（签署栏留空） | 证据链接核实；攻击矩阵/负载实测缺口如实标注 |
| P1-06 | `wp-p1-06-page` | `page.rs`：Page/Realm 代际、导航失效、agent-loop 事件顺序（跨页无全局序）+ 17 测试 | 全过；clippy/fmt rc=0 |
| P1-07 | `wp-p1-07-snapshot` | `snapshot.rs`：版本化快照/Diff、并发→Conflict、read-footprint 双写检测 + 13 测试 | 全过；clippy/fmt rc=0 |
| P1-08 | `wp-p1-08-locator` | `locator.rs`：动态 Locator 重解析、严格 CAS 仲裁、幂等键 + 17 测试 | 全过；clippy/fmt rc=0 |
| P1-11 | `wp-p1-11-redgreen` | 红绿门禁 5→8 项变异（C-1 跨页事件序 / C-2 并发快照 / C-3 过期 locator） | 8/8 红→绿；矩阵真实运行生成 |
| P1-12 | `wp-p1-12-oracle` | Chromium 141 真实安装 + oracle 2/2 通过，输出归档 | 主工作区独立复跑确认；oracle ≠ 引擎兼容 |
| P1-13 | `wp-p1-13-trace` | 追踪刷新 + SEC 负例目录（15 类场景映射） | 56 项群组计划逐项零差异保持"未执行" |

统一验证：**156 passed / 0 failed**（75 单测 + 11 对抗回归 + 70 集成/红测），2 项 stress fixture 按设计 ignored；fmt/clippy/三套校验器全绿；`release_gate.py` 仍 rc=4（正确失败关闭）。

**P1 出关状态**：13 个工作包全部交付，但 4 道门槛按校验器规则保持未达成（`verified_execution.json` 缺失）。P1 完成不等于 AC-01..AC-04 达成；ADR/DEC 全部未签署；下一阶段（P2）需真实 Linux 沙箱环境与委员会签署才能解锁 ST/SEC/WPT/PERF。

## 7. 维护规则

- 任何 P1 WP 状态从“未开始/草案/评估”改为“完成”，必须同时提交可复现命令、真实退出码、代码 SHA、环境 digest，并同步 `wbs_phase1_index.json`、`test_registry.json` 与能力清单。
- ADR/DEC 状态只能由人类签署变更；本计划中任何 `dossier_ready_unsigned` 不得自动晋升为 `frozen`。
- 禁止用 Fixture 通过替代 ST/SEC/WPT/PERF；禁止把 `not_available` 写成 `passed`；禁止在 DEC-04/10 未签署时开放公网。
- 需求 ID（FR/NFR/BR/IF）、设计控制 ID（DD/BD）、ADR/DEC ID 保持稳定；废弃不复用。
- 每次变更执行六维影响评估：兼容性、安全性、资源效率、Playwright Bridge、测试覆盖、Agent 信任边界（DD §13）。
- 估算为人日区间，属排期假设，不得作为性能或成本承诺。

## 8. 承接 P2（预告，不在本阶段承诺）

若 G-P1-1..4 全部通过，P2 才进入 `WP-3.02/3.03/3.04`（DOM+JS 闭环）、`WP-3.05/3.08`（网络 Broker 与 OS 沙箱）、`WP-1.03` ADR 正式签署与 `WP-7.06` 真实证据链。**未通过 P1 门槛前，P2 不得启动真实内核实现。**
