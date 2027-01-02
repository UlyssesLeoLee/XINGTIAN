---
document_id: AIPWE-WBS-001
name: AI 原生并行 Web 内核 — 工作分解结构 (WBS)
version: 1.0.0
status: 受控研发基线（用于排期与追踪，非进度完成证明）
date: 2026-12-18
language: zh-CN
upstream:
  - AIPWE-RD-001 v1.1（要件定义）
  - AIPWE-BD-001 v1.1（基本设计）
  - AIPWE-DD-001 v1.1（详细设计）
  - AIPWE-TD-001 v1.0（测试设计）
---

# AI 原生并行 Web 内核 — 工作分解结构 v1.0

> **定位**：把 157 项需求、81 项设计控制、26 个逻辑 Crate、56 项计划测试与 5 道发布门槛，分解为可排期、可追踪、可出关的工作包（Work Package, WP）。
>
> **状态语义（不可违背）**：本 WBS 中的“完成”仅指**交付物存在且可执行**，不等于“浏览器兼容”“通过安全验收”或“可公网部署”。所有 ST/SEC/WPT/PERF 出关以 `tests/results/verified_execution.json` 的真实证据为前提，当前该文件不存在，发布门禁保持失败关闭。估算为人日区间，属排期假设，须在首个迭代后校准。

## 0. 分解原则与编码

| 项 | 定义 |
|---|---|
| 分解维度 | 按发布阶段（R0–R4）为主轴，横切治理/测试/运维为独立分支；工作包 → 任务 → 验证节点三层 |
| WP 编码 | `WP-<阶段>.<序号>`，如 `WP-R1.03`；子任务 `WP-R1.03-T1` |
| 追踪字段 | 每个 WP 必填：需求映射（FR/NFR/IF/BR）、设计控制（DD/BD）、阻断决策（DEC/ADR）、验收证据、责任角色、估算、状态 |
| 依赖方向 | 遵循 BD §3：`api/bridge → application → ports/types ← engine adapters`；types/ports 不得反向依赖实现（RISK-06） |
| 完成定义 | DoD = 代码合入 + 对应测试可复现 + 追踪矩阵更新 + 能力清单同步；缺一不得标记完成 |
| 失败关闭 | 未冻结 ADR / 无真实证据 / 能力清单未声明的功能，禁止以“演示可用”晋升为 supported（P-06、NFR-014） |

## 1. WBS 总览（层级树）

```text
1.0  项目治理与基线
  1.1  需求/设计/测试文档基线与指纹冻结
  1.2  追踪矩阵与 CI 门禁（静态 + 证据）
  1.3  ADR/DEC 冻结流程与对抗审查
  1.4  供应链与许可证（SBOM/锁文件）
2.0  R0 实验性原理验证（AC-00）
  2.1  稳定类型与标识层 (aiweb-types/ports)
  2.2  Task Graph 与准入 (aiweb-task-graph)
  2.3  调度与背压 (aiweb-scheduler/resource)
  2.4  Task 生命周期与效果状态机  ★本次推进
  2.5  API 身份绑定与最小策略 (aiweb-api/policy)
  2.6  最小可观测 (aiweb-observe) + Chromium 对照基线
3.0  R1 安全受限自研内核（AC-01）
  3.1  Context 隔离生命周期 (aiweb-context)
  3.2  Page/Realm/Agent-Loop 协调 (aiweb-page/agent-loop)
  3.3  HTML→DOM (aiweb-dom + parser adapter)
  3.4  JS Host Binding 与事件循环 (aiweb-js-host + engine adapter)
  3.5  导航/网络出口 Broker (aiweb-net/egress)
  3.6  效果账本与 ActionStatus 契约 (aiweb-effects)  ★本次推进
  3.7  能力发现 manifest (aiweb-capability)  ★本次推进
  3.8  OS 沙箱与保护域 (aiweb-sandbox, Linux x86_64)
  3.9  分区存储 (aiweb-storage) + R1 安全门禁
4.0  R2 Agent 可用与按需视觉（AC-02）
  4.1  版本化语义快照与 Diff (aiweb-snapshot/state-vector)
  4.2  语义树与动态 Locator/actionability (aiweb-semantics/locator)
  4.3  写入仲裁 (aiweb-action)
  4.4  Style/Layout/Geometry (aiweb-layout)
  4.5  按需渲染/截图 (aiweb-render)
  4.6  Playwright fixture + TS API 子集 (aiweb-bridge-ts)
  4.7  SSE 事件流与多流恢复 (aiweb-observe)
  4.8  R2 集成与安全出关（UC-01—UC-10）
5.0  R3 规模化并行优势（AC-03）
  5.1  公平调度与加权策略
  5.2  分布式 Worker 租约 (aiweb-distributed)
  5.3  A–E 基准、A/B 预注册与统计门禁
  5.4  资源账本与 Agent Token 成本
6.0  R4 扩展兼容（AC-04）
  6.1  WPT 分域扩展与 holdout
  6.2  真实网站能力矩阵扩展
  6.3  BiDi / 协议演进跟踪
7.0  测试与证据体系（横切）
  7.1  UT/IT 自动化（Fixture）
  7.2  ST 稳定性/资源（真实沙箱）
  7.3  SEC 对抗（P0/P1）
  7.4  WPT/DIFF 与 Chromium Oracle
  7.5  PERF 配对 A/B
  7.6  证据链（run_id/代码 SHA/环境 digest）
8.0  发布与运维（横切）
  8.1  CI/CD 与失败关闭门禁
  8.2  部署/崩溃恢复与运行时开关
  8.3  文档、版本协商与用户边界
```

## 2. 治理与基线分支（1.0）

| WP | 名称 | 交付物 | 依赖 | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|
| WP-1.01 | 文档基线与指纹 | 四份 v1.1 文档、指纹校验、`MANIFEST.sha256` | — | NFR-014、§13 | — | 架构负责人 | 已完成 | 基线存在 |
| WP-1.02 | 追踪矩阵与静态门禁 | `Test_Traceability_v1.0.xlsx`、`test_registry.json`、`validate_traceability.py` | WP-1.01 | NFR-014、RED-BD-032 | DEC-12 | QA/工具链 | 已完成 | 静态检查通过 |
| WP-1.03 | ADR/DEC 冻结流程 | 对抗审查记录、红绿测试、签署模板 | WP-2.x 的 POC 结果 | §12/§13 全表 | DEC-01..13、ADR-RED/DD | 架构委员会 | 12–20 | 进行中（ADR/DEC 证据包已备齐，均未签署） |
| WP-1.04 | 供应链与许可证 | `Cargo.lock`、SBOM、许可证矩阵、构建指纹 | WP-1.01 | NFR-018、FR-063 | DEC-03 | 工具链/安全 | 5–8 | 已完成（SBOM/许可证矩阵/决策备忘录；LICENSE 差异待权利人决策） |

## 3. R0 — 实验性原理验证（WP-2.x，门槛 AC-00）

**出关条件**：能复现基线、DAG/背压/取消可验证、安全策略已定义；不宣称原生内核完成。

| WP | 名称 | 交付物 | 依赖 | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|
| WP-2.01 | 稳定类型与标识层 | `TaskId/ContextId/Generation/VersionVector` 类型、ports trait 草案 | WP-1.01 | FR-001、DD-001 | DEC-05 | 内核开发 | 3–5 | 已完成（fixture 层：types.rs + ports.rs 回归通过） |
| WP-2.02 | Task Graph 与准入 | DAG Kahn 排序、环/重复/超界拒绝 | WP-2.01 | FR-003、DD-003 | — | 内核开发 | 2–4 | 已完成（fixture，单测通过） |
| WP-2.03 | 调度与背压 | 有界租户轮询、预算扣减/释放、拒绝语义 | WP-2.02 | FR-004/005、DD-004 | DEC-05 | 内核开发 | 4–6 | 已完成（fixture，单测通过） |
| WP-2.04 | Task 生命周期与效果状态机 | 状态机、`TaskTree` 取消传播、正交 effects_state | WP-2.01 | FR-002/005/054/065、DD-031 | DEC-13、ADR-DD-001 | 内核开发 | 4–6 | 已完成（fixture：task.rs 回归通过） |
| WP-2.05 | API 身份绑定与最小策略 | `TrustedHarness`/`Broker` 授权仿真、成功/拒绝矩阵 | WP-2.01 | FR-036/055、DD-010 | DEC-09 | 安全/内核 | 3–5 | 已完成（fixture 仿真；非 OS 边界） |
| WP-2.06 | 最小可观测 + Chromium 基线 | fixture metrics/trace、Playwright Oracle 套件 | WP-2.03 | FR-040/048、DD-006 | DEC-07 | QA/工具链 | 4–6 | 部分完成（Chromium Oracle 已安装并参考运行 2/2；真实内核未开始） |
| WP-2.07 | API 错误码/HTTP 语义映射 | `error_codes.rs`：错误码、HTTP 状态、重试策略 | WP-2.05 | FR-049、DD §8.6 | — | 内核开发 | 2–3 | Fixture 契约已实现并合并（6 红测）；无真实 HTTP 服务 |

## 4. R1 — 安全受限自研内核（WP-3.x，门槛 AC-01）

**出关条件**：HTML/DOM/JS 绑定/事件闭环、能力矩阵、受控 fixture；安全边界通过；公网仅在沙箱验收后开放。
**关键阻断**：DEC-02/03/04/09/10、ADR-RED-001/002/003/004、ADR-DD-001..004。

| WP | 名称 | 交付物 | 依赖 | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|
| WP-3.01 | Context 隔离生命周期 | 创建/销毁/租用/释放、1000 次回收无残留 | WP-2.04 | FR-011/012/018、DD-011 | ADR-RED-004 | 内核开发 | 6–10 | Fixture 层已实现并合并（context.rs + 5 红测）；OS 隔离仍阻断 |
| WP-3.02 | Page/Realm/Agent-Loop | 代际规则、事件循环所有权、任务/微任务次序 | WP-3.01、WP-3.04 | FR-023/067、DD-012/013 | ADR-RED-001 | 内核开发 | 10–16 | Fixture 层已实现并合并（page.rs + 红测）；真实 JS 事件循环/OS 隔离仍阻断 |
| WP-3.03 | HTML→DOM | parser adapter、NodeKey、元素查询 | WP-3.02 | FR-020/021、DD-005 | DEC-03 | 内核开发 | 12–20 | 未开始（能力清单 unsupported） |
| WP-3.04 | JS Host Binding 与事件循环 | JS 引擎 adapter、DOM 绑定、定时器/微任务 | WP-3.03 | FR-022/023、DD-007 | DEC-02 | 内核开发 | 20–35 | 未开始 |
| WP-3.05 | 导航/网络出口 Broker | HTTP(S)/重定向/TLS、SSRF 拒绝、响应隔离 | WP-3.01 | FR-020/029/057/060、DD-015 | DEC-09、ADR-DD-003 | 网络/安全 | 12–18 | 未开始（仅授权仿真） |
| WP-3.06 | 效果账本与 ActionStatus 契约 | EffectLedger 持久化设计、结构化 ActionStatus schema | WP-2.04 | FR-010/054、DD-031/033、ADR-DD-006 | DEC-13 | 内核开发 | 5–8 | Fixture 层已实现（action_status.rs + effect_journal.rs）；真实持久化/WAL 未开始 |
| WP-3.07 | 能力发现 manifest | 结构化 feature_id/version/behavior_level/限制/oracle | WP-2.01 | FR-024/073、IF-009、DD-008 | — | 内核开发 | 2–3 | 已完成（fixture：capability_manifest.rs 回归通过） |
| WP-3.08 | OS 沙箱与保护域 | Linux namespace/cgroup、fail-closed、Site 隔离 | WP-3.05 | FR-031/055、DD-016 | DEC-04、DEC-10 | 安全/平台 | 20–30 | 未开始（公网开放前必过） |
| WP-3.09 | 分区存储 + R1 安全门禁 | Cookie/Storage/Cache 分区、安全负例矩阵 | WP-3.01、WP-3.08 | FR-011/019/056、DD-017 | ADR-RED-004 | 内核/安全 | 8–12 | Fixture 层已实现并合并（storage_key.rs + 5 红测）；真实存储/安全门禁仍阻断 |

## 5. R2 — Agent 可用与按需视觉（WP-4.x，门槛 AC-02）

| WP | 名称 | 交付物 | 依赖 | 需求/设计映射 | 阻断决策 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|
| WP-4.01 | 版本化语义快照与 Diff | 一致性边界、Diff、代际失效 | WP-3.02/3.03 | FR-013/017/032/039、DD-013/025 | ADR-RED-002 | 10–15 | Fixture 层已实现并合并（snapshot.rs + 红测）；真实 DOM 快照未开始 |
| WP-4.02 | 语义树与动态 Locator | 稳定定位、actionability、等待、副作用边界 | WP-4.01、WP-3.03 | FR-033/034、DD-020/026 | ADR-RED-002/005 | 10–15 | Fixture 层已实现并合并（locator.rs + 红测）；真实语义树/actionability 未开始 |
| WP-4.03 | 写入仲裁 | 冲突拒绝/重验证、公平排队、写锁超时 | WP-4.01 | FR-014/015/016/066、DD-017 | ADR-RED-002 | 8–12 | 部分完成（locator.rs 严格 CAS 与幂等键 fixture；写锁超时/真实写入未开始） |
| WP-4.04 | Style/Layout/Geometry | 布局快照、可见性几何 | WP-3.03 | FR-026/028、DD-027 | DEC-03 | 15–25 | 未开始 |
| WP-4.05 | 按需渲染/截图 | paint 分层、截图基准与容差 | WP-4.04 | FR-027/028、DD-028 | RISK-05 | 10–16 | 未开始 |
| WP-4.06 | Playwright fixture + TS API 子集 | 自定义 fixture、支持矩阵、显式 UNSUPPORTED | WP-2.06、WP-4.02 | FR-041/042/043/046、DD-019 | DEC-06/11、ADR-RED-005 | 12–18 | 部分完成（Chromium Oracle 已安装并参考运行 2/2；Playwright TS bridge 未开始） |
| WP-4.07 | SSE 事件流与多流恢复 | watermark/barrier、CursorEnvelope 或全局单流 | WP-2.06 | FR-037、IF-002、DD-024 | ADR-DD-007 | 6–10 | Fixture 层已实现并合并（event_cursor.rs + 5 红测）；真实 SSE 服务仍阻断 |
| WP-4.08 | R2 集成与安全出关 | UC-01—UC-10、NFR-002/005/007/008/009/010/013 | 上述全部 | AC-02 | — | QA/架构 | — | 未开始 |

## 6. R3 — 规模化并行优势（WP-5.x，门槛 AC-03）

| WP | 名称 | 交付物 | 依赖 | 需求/设计映射 | 阻断决策 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|
| WP-5.01 | 公平调度与加权策略 | 权重公平、优先级、工作负载分流 | WP-2.03 | FR-006/007/074、NFR-022 | — | 8–12 | Fixture 层已实现并合并（fair_queue.rs + 红测）；真实调度器/性能基准未开始 |
| WP-5.02 | 分布式 Worker 租约 | 注册/健康检查/租约/失联回收 | WP-3.08 | FR-009/053 | — | 12–18 | Fixture 层已实现并合并（clock_lease.rs + 红测）；真实分布式 Worker 未开始 |
| WP-5.03 | A–E 基准与 A/B 预注册 | 冻结任务集、随机化、5 轮、置信区间 | WP-4.08 | NFR-003/004/020/023、AC-03 | DEC-07、ADR-RED-006 | 10–15 | 未开始（门禁禁止提前宣称） |
| WP-5.04 | 资源账本与 Token 成本 | 进程树 RSS/CPU、Agent token 账单 | WP-5.03 | NFR-016/024、FR-069 | — | 6–10 | 未开始 |

## 7. R4 — 扩展兼容（WP-6.x，门槛 AC-04）

| WP | 名称 | 交付物 | 依赖 | 需求/设计映射 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|
| WP-6.01 | WPT 分域扩展与 holdout | manifest 冻结、通过率/覆盖率分列、留出集 | WP-4.08 | NFR-001/021、FR-030 | 持续 | 未开始 |
| WP-6.02 | 真实网站能力矩阵扩展 | 授权站点差分报告、能力 ID | WP-6.01 | AC-04 | 持续 | 未开始 |
| WP-6.03 | BiDi / 协议演进跟踪 | 版本化协议适配、conformance 报告 | WP-4.06 | FR-045、IF-005 | 10–16 | 未开始 |

## 8. 测试与证据体系（WP-7.x，横切）

| WP | 名称 | 交付物 | 依赖 | 覆盖范围 | 状态 |
|---|---|---|---|---|---|
| WP-7.01 | UT/IT 自动化 | Rust fixture 单测 + 集成红测 | WP-2.x/3.6 | 单测 + 集成红测（P3 批次 376 passed） | 已真实执行（P3 批次 376 passed / 0 failed，180 单测 + 196 集成/红测，2 stress ignored；15/15 变异红→绿） |
| WP-7.02 | ST 稳定性/资源 | 8/16/32×60min、1000 次回收、杀进程 | WP-3.08 | ST-BD-013/014、NFR-007/009 | 未具备条件（无沙箱） |
| WP-7.03 | SEC 对抗 | P0/P1 负例、独立复核 | WP-3.08/3.09 | RED-DD 全表、NFR-006/012 | 未具备条件 |
| WP-7.04 | WPT/DIFF 与 Oracle | 预注册 manifest、Chromium 差分 | WP-3.03/4.04 | WPT-BD-018、NFR-001/021 | 部分完成（Chromium Oracle 已安装并参考运行 2/2；WPT/DIFF 未开始） |
| WP-7.05 | PERF 配对 A/B | 非劣性 Gate、A–E、≥5 轮 | WP-5.03 | NFR-003/004/023 | 未具备条件 |
| WP-7.06 | 证据链 | `verified_execution.json`、run_id/代码 SHA/环境 digest | WP-1.02 | §13、release_gate.py | 未建立（门禁保持 BLOCKED） |

## 9. 发布与运维（WP-8.x，横切）

| WP | 名称 | 交付物 | 依赖 | 需求映射 | 状态 |
|---|---|---|---|---|---|
| WP-8.01 | CI/CD 与失败关闭门禁 | `.github/workflows/ci.yml`、release_gate 逻辑 | WP-1.02/7.06 | NFR-014、RED-BD-032 | 部分完成（门禁已失败关闭） |
| WP-8.02 | 部署/崩溃恢复/运行时开关 | 进程模型、cgroup 回收、capability 禁用开关 | WP-3.08 | DD §12、FR-061 | 未开始 |
| WP-8.03 | 文档/版本协商/用户边界 | README、能力支持级别、不支持清单 | WP-3.07 | FR-073、IF-009 | 部分完成（version negotiation 夹具 + SEC 目录 v1.1/v1.2（50 场景/66 守卫）+ P3 能力对齐研究备忘录未签署；真实文档/用户边界未完成） |

## 10. 关键路径与里程碑

```text
关键路径（决定最早的公网开放与性能结论）：
WP-1.01 → WP-2.01 → WP-2.04 → WP-3.01 → WP-3.02 → WP-3.03 → WP-3.04
        → WP-4.01 → WP-4.02 → WP-4.08 → WP-5.03 → (AC-03 性能结论)

安全前置（公网开放不可绕过）：
WP-3.05 → WP-3.08 → WP-3.09 → WP-7.03 → WP-7.06 → (release_gate 放行)
```

| 里程碑 | 门槛 | 必备出关证据 | 当前判定 |
|---|---|---|---|
| M0 | AC-00 | DAG/背压/取消 + 基线复现 | Fixture 层达成；Oracle 未安装 |
| M1 | AC-01 | DOM/JS/事件闭环 + 安全边界 + 能力矩阵 | 未达成（3.03/3.04/3.08 未开始） |
| M2 | AC-02 | UC-01—UC-10 + NFR 门槛 + 安全 Gate | 未达成 |
| M3 | AC-03 | 16/32 一档 ≥1.20× + 资源门槛 | 未达成（禁止提前宣称） |
| M4 | AC-04 | 新增能力均有差分与回归 | 未达成 |

## 11. 本次推进记录（2026-12-18）

> 本次工作严格限定在 R0/R1 中**可在受控 Fixture 内实现且不越界**的缺口，不触碰 DOM/JS/网络/沙箱等尚未具备条件的部分。

| WP | 新增交付 | 验证 | 边界说明 |
|---|---|---|---|
| WP-2.04 | `task.rs`：生命周期状态机、正交 effects_state、`TaskTree` 取消传播、deadline boot 校验 | 6 单测 + 3 集成红测通过 | 进程内状态模型，非 OS 调度器 |
| WP-3.06 | `action_status.rs`：结构化 ActionStatus（dispatch/transport/business 分离）、JSON 契约 | 5 单测 + 1 集成红测通过 | 无 HTTP 服务，仅 wire 契约 |
| WP-3.07 | `capability_manifest.rs`：feature_id/version/behavior_level/limitations/oracle_test_id，`require()` 显式拒绝 | 4 单测 + 1 集成红测通过 | 清单源自真实能力，无静默 fallback |
| WP-7.01 | 真实执行基线：修复“无工具链”的过时结论 | `cargo test` 32 passed；静态检查 4 项通过；release_gate 保持 BLOCKED | Fixture 级证据，不等于 ST/SEC/PERF |

### 11.1 并行工作包集成（同日，4 子代理 + 4 worktree）

| WP | 分支 | 新增交付 | 验证 |
|---|---|---|---|
| WP-3.01 | `wp-3.01-context` | `context.rs`：跨租户句柄拒绝、代际递增、销毁失效、1000 次回收无残留 | 7 单测 + 5 集成红测通过 |
| WP-2.07 | `wp-2.05-errorcodes` | `error_codes.rs`：错误码、HTTP 状态、重试策略（未知效果禁止盲重放） | 6 集成红测通过 |
| WP-4.07 | `wp-4.07-eventcursor` | `event_cursor.rs`：多流 watermark/barrier、EVENT_GAP、跨租户拒绝 | 4 单测 + 5 集成红测通过 |
| WP-3.09 | `wp-3.09-storagekey` | `storage_key.rs`：分区键隔离、旧代际拒绝、销毁 0 残留 | 3 单测 + 5 集成红测通过 |

四分支逐个 rebase 到 `dev` 后 `--no-ff` merge（lib.rs 模块声明自动合并，无手工冲突）；统一验证（独立 `CARGO_TARGET_DIR` 排除缓存串扰）：**92 passed / 0 failed**，fmt/clippy 全绿，release_gate 仍 BLOCKED。证据见 `evidence/execution_2026-12-18_parallel.md`。

**仍为阻断项**：DEC-01..13 与 ADR-RED/DD 均未签署；`verified_execution.json` 不存在；公网浏览保持关闭；本 WBS 不构成生产放行依据。本轮 4 个工作包均为受控 Fixture / wire 契约，不对应 OS 沙箱、真实网络或持久化。

## 11.2 状态校准（2026-12-19，P3 规划基线）

> 本轮把所有已交付的 fixture 行校准与 `tests/results/wbs_index.json` 一致：`WP-1.04`（SBOM/许可证矩阵/决策备忘录，LICENSE 差异待权利人决策）、`WP-2.01/2.04/2.05/3.07`（fixture 回归通过，其中 WP-2.05 仅仿真非 OS 边界）、`WP-3.01/3.02/3.06/3.09/4.01/4.02/4.07/5.01/5.02`（进程内 fixture 已合并，真实 DOM/JS/存储/调度未开始）、`WP-4.03/4.06/7.04/8.03`（部分完成）、`WP-7.01`（P3 批次 376 passed / 0 failed：180 单测 + 196 集成/红测，2 stress ignored；15/15 变异红→绿）。**`WP-1.03` 仍为进行中（ADR/DEC 证据包已备齐但全部未签署）；`WP-3.03/3.04/3.05/3.08`、`WP-5.03/5.04`、`WP-6.x`、`WP-7.02/7.03/7.05/7.06`、`WP-8.02` 维持未开始/未具备条件；`WP-7.06` 保持 `release_gate_blocked`。** `docs/WBS_Phase3_v1.0.md`（A2A / 上下文管理 / 协作语义夹具，10 个 WP / 4 道门槛）的 P3-01..10 已交付夹具/目录/门禁 15→15 与研究备忘录，全部门槛仍按规则保持未达成（2026-12-19 评审修订保持一致：SEC 目录 v1.2 50 场景/66 守卫、experience 9 单测，详见 `docs/WBS_Phase3_v1.0.md` §6.1 与 `evidence/execution_2026-12-19_p3_review_fix.md`）。

---

## 11.3 阶段状态追加（2026-12-19，P4 安全边界夹具交付）

> 本段仅追加 P4 阶段状态说明，不改写上文任何历史事实。`docs/WBS_Phase4_v1.0.md`（AIPWE-WBS-P4-001，8 个工作包 / 4 道门槛）的 P4-01..06 六个安全边界夹具已由 6 个 worktree 并行实现并逐个 rebase/merge；P4-07（SEC 负例目录 v1.3 + 校验器，另一并行分支）与 P4-08（红绿门禁 15→19 与交付同步）为第二波。独立复跑：`cargo test --workspace --all-targets` 为 **515 passed / 0 failed / 2 ignored**（265 单测 + 250 集成/红测；2 stress ignored），红绿门禁 **19/19** 全部 red→green，9 个已注册校验器 rc=0，`release_gate.py` 保持 rc=4（BLOCKED）。G-P4-1..4 全部保持未达成；`verified_execution.json` 仍缺失；ADR/DEC 与 LICENSE 决策未签署；56 项群组计划测试保持未执行。所有 P4 交付物均为进程内确定性夹具，不是协议 / 浏览器 / 沙箱 / 安全验收证据，也不解除 §8 的实现禁令。详见 `docs/WBS_Phase4_v1.0.md` §6 与 `evidence/execution_2026-12-19_p4_parallel.md`。

---

## 11.4 阶段状态追加（2026-12-27，P8 AI 调用契约与可复现会话快照交付）

> 本段仅追加 P8 阶段状态说明，不改写上文任何历史事实。`docs/WBS_Phase8_v1.0.md`（AIPWE-WBS-P8-001，6 个工作包 / 4 道门槛）的 P8-01..P8-05 由独立 worktree/分支并行实现并按序合并到 `dev`（计划基线 `e71237b`，最终合并 `ad63cde`），P8-06 完成文档、索引、`validate_wbs_phase8.py`、注册表、双语 README 与证据同步。交付内容为本地回环夹具控制台的 AI 调用契约（`GET /api/contract`）、规范会话抄本与纯 std SHA-256 可复现摘要（`GET /api/transcript`）、摘要比对（`POST /api/compare`）、严格校验的 `GET /api/runs?kind=single|batch&limit=N` 与 UI 面板，并配套 SEC 负例目录 v1.6（26 场景 / 26 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）及红绿门禁 34/34。主工作区独立复跑（HEAD `ad63cde`，独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet` 均 rc=0，**44 个测试目标合计 982 passed / 0 failed / 2 ignored**（2 stress ignored，非 ST 证据，日志 `evidence/logs/2026-12-27_p8_pre_sync_test.log`）；新增 `validate_wbs_phase8.py` 后共 **17 个离线校验器** rc=0；红绿门禁 **34/34**（矩阵 34 条 `all_passed=true`）；`release_gate.py` 保持 **rc=4（BLOCKED）**。G-P8-1..4 全部保持未达成（索引 `achieved=false`、`evidence_file=null`）；`verified_execution.json` 仍缺失；ADR/DEC 与 LICENSE 决策未签署；56 项群组计划测试保持未执行；公网保持关闭。契约、抄本、摘要与会话记录仅驻留进程内存、重启即丢失、非持久化审计证据；控制台不是真实浏览器 / 无头浏览器 / DOM / JS / OS 沙箱 / 网络实现，不构成浏览器兼容、安全验收或需求覆盖结论，也不解除 §8 的实现禁令。详见 `docs/WBS_Phase8_v1.0.md` §5 与 `evidence/execution_2026-12-27_p8_contract.md`。

> **P8-07 追加说明（2026-12-27）**：独立 worktree `F:/XINGTIAN_wt/p8-07`（分支 `wp-p8-07`）修复本地回环控制台单次 `read` 不遵守 `Content-Length` 的分帧缺陷，新增 `http::read_request` 循环分帧读取、5 项 `unit_*` 单测与 `http_framing_regressions.rs` 4 项红测，红绿门禁 34→35（35/35 PASS），独立复跑 45 个测试目标合计 1074 passed / 0 failed / 2 ignored，实机 urllib `POST /api/compare` 用当前 digest 返回 200 `"match":true`；G-P8-1..4 仍全部未达成、`release_gate.py` 仍 rc=4、56 项群组计划仍“未执行”，详见 `docs/WBS_Phase8_v1.0.md` §5 与 `evidence/execution_2026-12-27_p8_contract.md` §9。

---

## 11.5 阶段状态追加（2026-12-28，P9 轨迹与可复现快照诊断交付）

> 本段仅追加 P9 与 P8 收尾状态说明，不改写上文任何历史事实。`docs/WBS_Phase9_v1.0.md`（AIPWE-WBS-P9-001，6 个工作包 / 4 道门槛）的 P9-01..P9-05 由独立 worktree/分支实现并按序合并到 `dev`（计划基线 `667bb56`，最终合并 `7d70b6e`），P9-06 完成文档、索引、`validate_wbs_phase9.py`、注册表、双语 README、离线脚本/门禁同步与证据。交付内容为本地回环夹具控制台的有界步骤级轨迹（`MAX_TRACE_ENTRIES=512`）、规范轨迹与快照 SHA-256 三摘要（session / trace / snapshot）、快照导出/校验/导入/差异比对 API（6 条新路由）与诊断面板 UI，并配套 SEC 负例目录 v1.7（23 场景 / 23 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）及红绿门禁 43/43。主工作区独立复跑（合并后 HEAD `7d70b6e`，独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet` 均 rc=0，**48 个测试目标合计 1309 passed / 0 failed / 2 ignored**（2 stress ignored，非 ST 证据，日志 `evidence/logs/2026-12-28_p9_pre_sync_test.log`）；新增 `validate_wbs_phase9.py` 后共 **19 个离线校验器** rc=0；红绿门禁 **43/43**（矩阵 43 条 `all_passed=true`）；`release_gate.py` 保持 **rc=4（BLOCKED）**。G-P9-1..4 全部保持未达成（索引 `achieved=false`、`evidence_file=null`）；`verified_execution.json` 仍缺失；ADR/DEC 与 LICENSE 决策未签署；56 项群组计划测试保持未执行；公网保持关闭。轨迹、快照、摘要与会话记录仅驻留进程内存、重启即丢失、非持久化审计证据；控制台不是真实浏览器 / 无头浏览器 / DOM / JS / OS 沙箱 / 网络实现，不构成浏览器兼容、安全验收或需求覆盖结论，也不解除 §8 的实现禁令。详见 `docs/WBS_Phase9_v1.0.md` §5 与 `evidence/execution_2026-12-28_p9_diagnostics.md`。
>
> **P8 最终口径校准**：P8 共 7 个工作包（`docs/WBS_Phase8_v1.0.md`），红绿门禁 **35/35**，主工作区最终 HEAD `667bb56` 独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target` 复跑完成：**45 个测试目标合计 1074 passed / 0 failed / 2 ignored**（2 stress ignored，非 ST 证据），18 个已注册离线校验器 rc=0，`release_gate.py` rc=4；G-P8-1..4 仍全部未达成，详见 `evidence/execution_2026-12-27_p8_contract.md` §8。
>
> **P9-07 收尾说明（2026-12-28）**：独立 worktree `F:/XINGTIAN_wt/p9-07`（分支 `wp-p9-07`，基线 `6025b93`）按当前 HEAD 同步 `MANIFEST.sha256` 42 条 SHA-256（42/42 逐条一致）并校准 `docs/WBS_Phase9_v1.0.md` §5 主工作区最终 HEAD `913f67f3c84c10a04ea036157652f08ae62a5555` 独立复跑回填说明，19 个离线校验器 rc=0、`release_gate.py` 保持 rc=4；本项仅为清单与文档一致性修整，不改变任何门槛/红线状态，详见 `evidence/execution_2026-12-28_p9_diagnostics.md` §10。
>
> **P9-08 收尾说明（2026-12-28）**：独立 worktree `F:/XINGTIAN_wt/p9-08`（分支 `wp-p9-08`，基线 `6d77a2e`）将 `MANIFEST.sha256` 原有 42 条路径与顺序保持不变、哈希改为基于 `git show HEAD:<path>` 规范 blob 字节以消除 `core.autocrlf=true` 下的行尾漂移，在 `F:/XINGTIAN_wt/p9-08` 与 `F:/XINGTIAN` 双目录只读复核均 42/42 一致，19 个离线校验器 rc=0、`release_gate.py` 保持 rc=4；本项仅校准清单口径，不改变任何门槛/红线状态，详见 `evidence/execution_2026-12-28_p9_diagnostics.md` §10。
>
> **P9-10 说明（2026-12-28）**：独立 worktree `F:/XINGTIAN_wt/p9-10` 为 `console_api_regressions.rs` 与 `console_scenarios_regressions.rs` 的集成测试统一获取 `session::TEST_LOCK`，消除与同二进制 `unit_*` 单测的全局会话状态竞争，不改变任何门槛/红线状态。

---

## 11.6 阶段状态追加（2026-12-28，P10 有头 GUI 模式交付与边界）

> 本段仅追加 P10 状态说明，不改写上文任何历史事实。`docs/WBS_Phase10_v1.0.md`（AIPWE-WBS-P10-001，6 个工作包 / 4 道门槛，计划基线 `8595f90`）新增第 4 个独立工作区二进制 `apps/aiweb-headed` / `aiweb-headed`（`cargo run -p aiweb-headed`）：纯 Rust std 桌面窗口夹具，独立于 `aiweb-core` 无头内核，不共享进程/会话状态/网络监听；`--probe` 输出启动契约 JSON，`--mode headless` 显式拒绝 rc=2，`--scenario <id>` 仅限 8 个白名单场景。它与本地回环夹具控制台 `cargo run -p aiweb-console`、无头 CLI `cargo run -p aiwebctl` 分离启动，便于不同场景单独使用。本工作包 `wp-p10-04-delivery-sync`（worktree `F:/XINGTIAN_wt/p10-04`，基于 `7cad201`）同步供应链校验器与 `SBOM.json`、双语 README、主 WBS 与证据，并校准 `MANIFEST.sha256`；不修改 `apps/aiweb-headed/`、SEC 目录/校验器、`docs/WBS_Phase10_v1.0.md`、`tests/results/wbs_phase10_index.json`、`run_all.sh`/`run_all.ps1`、`LICENSE`、根 `Cargo.toml`、ADR/DEC 或红绿/验证结果文件。
>
> **主工作区最终 HEAD 独立复跑（P10 全部分支合并后，独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet` 均 rc=0，**51 个测试套件 1414 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored，非 ST 证据）；**21 个离线校验器全部 rc=0**；红绿变异门禁 **49/49 PASS**（43→49，新增 #44..#49 守卫 `aiweb-headed`，`tests/results/red_green_matrix.json` 49 条 `all_passed=true`）；`bash tests/scripts/run_all.sh` rc=0；只读就绪探针 `verdict=BLOCKED`、`ready_count=0`、`blocked_count=18`、`unsigned_count=7`、`license_decision.consistent=false`；`release_gate.py` 保持 **rc=4（BLOCKED）**。有头窗口实机冒烟：`aiweb-headed --scenario origin-isolation` 在 Windows 创建响应中的桌面窗口并持续显示 `MODE=headed_gui | kernel=detached` 状态栏，`--probe` rc=0、`--mode headless` rc=2、`--scenario bad-id` rc=2。G-P10-1..4 全部保持未达成（索引 `achieved=false`、`evidence_file=null`）；`verified_execution.json` 仍缺失；56 项群组计划测试保持未执行；ADR/DEC 与 LICENSE 决策未签署；公网保持关闭。详见 `evidence/execution_2026-12-28_p10_headed_gui.md` §6。
>
> **边界声明**：`aiweb-headed` 仅是独立桌面窗口夹具展示层，**不是**真实浏览器 / DOM / JS / 布局 / 渲染 / OS 沙箱 / 网络实现，不构成浏览器兼容、安全验收、持久化审计或需求覆盖结论；窗口与视图模型状态仅驻留进程内存、重启即丢失，不解除 §8 的实现禁令。详见 `evidence/execution_2026-12-28_p10_headed_gui.md`。
>
> **主工作区最终 HEAD 全量复跑由主会话补充**（含 21 个离线校验器全绿与 43→49 红绿门禁完成后的最终口径）。

---

## 11.7 阶段状态追加（2026-12-29，P11 Ego 对标功能 + 美式卡通真 3D 双路径交付与边界）

> 本段仅追加 P11 状态说明，不改写上文任何历史事实。`docs/WBS_Phase11_v1.0.md`（AIPWE-WBS-P11-001，6 个工作包 / 4 道门槛，计划基线 `41254b4`）以 `docs/assessment/ego-lite-capability-alignment.md` 的公开语义为参照，交付两条与无头内核**分离启动**的美式卡通真 3D 路径：
> 1. 新增第 5 个独立工作区二进制 `apps/aiweb-ego` / `aiweb-ego`（`cargo run -p aiweb-ego`）：纯 Rust std、零第三方 crate、不依赖 `aiweb-core`、不监听网络、不共享进程/会话状态；进程内确定性夹具参照 Space 隔离工作区、Snapshot `@1..@N` 临时引用、`handOff`/`takeOver` epoch fencing、页面归属、上下文预算失败关闭与仅成功运行经验沉淀；真实软件 3D 管线（透视投影、z-buffer、三角形光栅化、分段 toon 光照、黑色粗描边）；`--probe` 输出启动契约 JSON（rc=0）、`--mode headless` 拒绝（rc=2）。
> 2. `cargo run -p aiweb-console` 内嵌界面升级为美式卡通 + 原生 WebGL1 真 3D Space 舞台与 Ego 功能面板（着色器、深度测试、inverted hull 描边、分段 toon 光照；零外链、仅 `textContent` 渲染），与 `aiweb-headed`、`aiwebctl` 分别启动。
>
> **主工作区最终独立复跑数字**：`cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` **54 个测试套件 1615 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored，非 ST 证据）；SEC v1.9（`docs/design/SEC_Negative_Catalog_v1.9.md`，AIPWE-SEC-CAT-010，3 节 24 场景 / 24 守卫）24 个守卫磁盘解析通过；**23/23 离线校验器 rc=0**；红绿门禁 **49→55 实测 55/55 PASS**（`tests/results/red_green_matrix.json` 55 条 `all_passed=true`）；`run_all.sh` rc=0；`MANIFEST.sha256` 42/42 与 HEAD blob 一致；Windows 实机启动 `aiweb-ego` 确认真 3D 卡通 Space 立方体与黑色粗描边正常渲染（`evidence/p11_ego_cartoon3d_viewport.png`）。`release_gate.py` 保持 **rc=4（BLOCKED）**。G-P11-1..4 全部未达成（索引 `achieved=false`、`evidence_file=null`），56 项群组计划测试保持未执行；ADR/DEC 与 LICENSE 决策未签署；`verified_execution.json` 仍缺失；公网保持关闭。
>
> **本工作包范围**：独立 worktree `F:/XINGTIAN_wt/p11-04`（分支 `wp-p11-04-delivery-sync`，基于 dev HEAD `817a8d7`）同步供应链校验器与 `SBOM.json`、双语 README、主 WBS §11.7、证据文档与 `MANIFEST.sha256`（42/42 逐条与 HEAD blob 一致）；不触碰 `apps/aiweb-ego/`、`apps/aiweb-console/`、SEC 目录/校验器、`docs/WBS_Phase11_v1.0.md`、`run_all.sh`/`run_all.ps1`、`LICENSE`、根 `Cargo.toml`、ADR/DEC、红绿矩阵与验证结果文件。
>
> **边界声明**：`aiweb-ego` 与 WebGL 控制台视图仅是 `ego(lite)` **公开语义的夹具参照**，**不是**功能对等、协议一致、浏览器兼容、DOM / JS / 布局 / 渲染引擎、OS 沙箱、安全验收或持久化审计证据；不引用任何厂商自报营销数字；进程内 Space/Snapshot/交接/预算/经验与帧缓冲状态仅驻留内存、重启即丢失，不解除 §8 的实现禁令。详见 `evidence/execution_2026-12-29_p11_ego_cartoon3d.md`。
>
> 本节数字即主工作区最终 HEAD 独立复跑口径（`evidence/execution_2026-12-29_p11_ego_cartoon3d.md` §6）；所有门槛与放行判定未因此改变。

## 11.8 阶段状态追加（2026-12-29，P12 代码审查修复与交付同步）

> 本段仅追加 P12 代码审查修复与交付状态，不改写上文 §11.1–§11.7 任何历史事实。独立 worktree `F:/XINGTIAN_wt/p12-05`（分支 `wp-p12-05-delivery-sync`，基于 dev HEAD `7919e8e`）仅同步交付数字、证据文档与 `MANIFEST.sha256`；修复本体由并行分支 `wp-p12-01-ego-core`（`c885d1c`）、`wp-p12-02-console-api`（`2c1c17b`）、`wp-p12-03-docs-alignment`（`1331735`）交付并已并入 dev HEAD `7919e8e`，红绿门禁扩展由并行工作包 `wp-p12-04-redgreen` 执行。
>
> **P12 审查修复范围**：
> 1. Ego `reset()` 严格递增 epoch 与 generation 并保留旧临时引用名，使旧 lease 一律 `StaleLease`、旧 `@N` 一律 `StaleSnapshot`；`handOff`/`takeOver` 均推进 generation 使交接期引用失效，`takeOver` 先校验 lease 再校验控制权；用户接管态下 `snapshot`/`mutate`/`add_context`/`close_page`/`record_experience` 及窗口写入按钮一律拒绝（`Unauthorized`）。
> 2. GDI 资源：`CONTROL_FONT` 以 `swap(0)` 幂等回收，消除重复 `DeleteObject`；`StretchDIBits` 返回 `GDI_ERROR` 时经 `release_dib` 回收内存 DC/位图并放弃本帧，不向 FFI 传播 panic。
> 3. 选中立方体抬升至 `y=2.4`、半边长缩为 `0.85`，并新增 4×32 yaw 角点视口内回归守卫，消除默认视口与任意 yaw 下的裁切。
> 4. 控制台 Ego 面板改为由既有 `/api/scenarios`、`/api/runs`、`/api/report` 派生 Space 控制/显示/选中/epoch/Snapshot 引用状态（无本地伪造计数器与硬编码状态，无 API 数据时显示 `no API data yet`）；Snapshot scope 对齐 `viewport`/`full`/`iframe`；WebGL inverted hull 改为 8 角共享平滑法线的闭合壳体，并对描边 pass 施加负 NDC 深度偏置 `0.0025` 避免 z-fighting。
> 5. 文档口径对齐：SEC v1.9 `P11-SEC-03-07` 精确表述动态文本仅经 `textContent`、禁 `innerHTML`/`eval`/`document.write`（静态节点由 `createElement`/`appendChild` 构建）；`docs/WBS_Phase11_v1.0.md` 与 `tests/results/wbs_phase11_index.json` 的 P11-04/P11-05 编号与残留表述对齐；双语 README 补齐 Phase10/11 校验器与独立二进制启动清单；`validate_sec_catalog_v19.py` 增加对应口径断言。
>
> **已知主工作区 wave1 独立复跑数字（HEAD `7919e8e`）**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` **54 个测试套件 1664 passed / 0 failed / 2 ignored**（2 项 stress ignored，非 ST 证据）；**23/23 离线校验器 rc=0**（含 `validate_sec_catalog_v19.py --require-guards` 24 守卫磁盘解析通过）；红绿门禁 **55→60 实测 60/60 PASS**（`tests/results/red_green_matrix.json` 60 条 `all_passed=true`，新增 #56..#60 守卫 P12 审查修复，red 均 `test_failed` rc=101、green 均 `ok` rc=0）；`run_all.sh` rc=0；修复后的 Windows 有头窗口实机截图 `evidence/p12_ego_cartoon3d_viewport.png` 确认四个卡通 Space 立方体完整可见、无底部裁切；`release_gate.py` 保持 **rc=4（BLOCKED）**。G-P11-1..4 / G-P12 相关门槛全部未达成，56 项群组计划测试保持未执行，ADR/DEC 与 LICENSE 决策未签署，`verified_execution.json` 仍缺失，公网保持关闭。
>
> **「完成」口径与治理红线**：本节所称「完成」仅指交付物存在且可复现执行，不改变任何门槛达成状态或放行判定；`aiweb-ego` 与控制台 WebGL 视图仍仅是 `ego(lite)` **公开语义的夹具参照**，**不是**功能对等、协议一致、浏览器兼容、DOM / JS / 布局 / 渲染引擎、OS 沙箱、安全验收或持久化审计证据，不引用厂商自报营销数字。详见 `evidence/execution_2026-12-29_p12_review_improvements.md`。

## 11.9 阶段状态追加（2026-12-29，P13 原生网页内核子集与卡通真 3D 浏览辅助交付）

> 本段仅追加 P13 原生网页内核子集与卡通真 3D 浏览辅助的交付状态，不改写上文 §11.1–§11.8 任何历史事实（含 P10/P11 时期 `aiweb-ego` 为纯夹具、不依赖 `aiweb-core` 的历史描述）。P13 代码与治理产物经多个独立 worktree / 分支并行实现、rebase 后以 `--no-ff` 顺序并入 `dev`，最终代码合并提交为 **`fb18a05`**（其代码树与视觉打磨提交 `b0311da` 一致）；阶段计划见 `docs/WBS_Phase13_v1.0.md`（`AIPWE-WBS-P13-001` v1.0.0，`DRAFT_PENDING_SIGNATURE`，6 个阶段工作包 `P13-01`..`P13-06` / 4 道未达成门槛）。完整证据见 `evidence/execution_2026-12-29_p13_native_browser.md`。
>
> **P13-01..P13-07 摘要**（其中 `P13-07` 为行文标记，指 `P13-04` 的后续 3D 视觉打磨与实机冒烟证据提交 `b0311da` / 分支 `wp-p13-07-3d-visual-polish`，阶段 WBS 正式编号仍为 6 个工作包 `P13-01`..`P13-06`）：
> 1. **P13-01 原生 URL 与加载器**（`29165f9`，合并 `7207350`）：`crates/aiweb-core/src/url.rs`（http/https/file/about 子集、相对 `.`/`..` 归一化、拒绝 `javascript:`/`data:`/`vbscript:` 与凭据）与 `http_client.rs`（默认 `EgressPolicy::LoopbackOnly`、内存 Cookie Jar、Content-Length/chunked/EOF 分帧、上限与超时、逐跳重定向围栏、`https://` 以 `https_tls_unsupported_pure_std` 在 socket 前拒绝且绝不降级明文、`file://` MIME 与百分号解码）。
> 2. **P13-02 HTML DOM 与 CSS 子集**（`c7b71bd`，合并 `e638273`）：`html.rs`（迭代栈解析、`MAX_DOM_NODES=50_000`、`MAX_DEPTH=512`、实体、void/rawtext、`links()` 与 `to_outline_text`）与 `css.rs`（选择器与特异性+源顺序层叠、内联覆盖、继承、简写、`@media` 平衡跳过；`flex`/`grid` 回退 block，忽略伪类）。
> 3. **P13-03 P13 WBS、SEC v1.10 与演示站点**（`adeb6b0`，合并 `f922f03`）：`docs/WBS_Phase13_v1.0.md` / `wbs_phase13_index.json` / `validate_wbs_phase13.py`、`docs/design/SEC_Negative_Catalog_v1.10.md`（24 场景 / 24 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）与 `validate_sec_catalog_v110.py`（固定 v1.0..v1.9 整文件 SHA-256）、四页中文演示站点 `tests/fixtures/browser_site/`。
> 4. **P13-04 布局、光栅化、`BrowserSession` 与真 3D 浏览工作区**（`db3ce56` 合并 `03aef27`；`2f2235a`；`3ce952a`+`35ed240` 合并 `c08a412`）：`layout.rs`（块/内联流、折行、命中测试、`paint_to_bgra` 5x7 字体软件光栅化）、`browser.rs`（`BrowserSession` 绑定 `PageRegistry` 代际、`HandoffSession` epoch 围栏、内置 `about:` 页、失败保留旧页、`@1..@N` 快照引用围栏）；`apps/aiweb-ego` 以标准 `[dependencies]` path 依赖接入 `aiweb-core`（零第三方 crate，`Cargo.lock` 恰 5 个无 `source` 字段的工作区包），新增 `workspace.rs`、`scene3d.rs`、`browser_window.rs` 并接线 `main.rs`；P11 旧夹具模块 `contract.rs`/`ego.rs`/`render3d.rs`/`window.rs` 与 `--probe` 输出保留为 P11 夹具契约。红绿门禁扩展 #61..#68（`439aa1c`，合并 `17e98be`）与 #69..#72（`6b97c99`）使总数由 60 经中间值 68 增至 **72**。
> 5. **P13-05 治理扩展与 P13-06 文档同步**（阶段 WBS 口径）：SEC v1.10 24 个 `red_p13_*` 守卫与既有 v1.9 24 个守卫均通过 `--require-guards` 磁盘解析；`run_all.sh` 与 `run_all.ps1` 各调用 **25** 个离线校验器；`P13-06` 在独立 worktree `F:/XINGTIAN_wt/p13-08-docs`（分支 `wp-p13-docs-evidence`）同步双语 README、主 WBS §11.9、阶段 WBS/索引（P13-06 状态 token `delivery_synced`，`scope=planning_only`）与证据文档。
> 6. **P13-07（行文标记，`P13-04` 后续打磨）**（`b0311da`）：放大 3D 页面四边形（`PAGE_W=7.4`、`PAGE_H=4.8`、`PAGE_CY=0.30`）并调整相机参数，使 dock 键与页面 AABB 间距清晰；加入可见链接红框/引线/右侧菱形与 `@N` 角标防堆叠；提交 Windows 实机截图 `evidence/p13_ego_browser_3d_home.png`、`evidence/p13_ego_browser_3d_http.png` 与 `evidence/p13_gui_smoke.log`。
>
> **最终验证口径（主工作区合并 `063e29b` 后独立复跑实测）**：测试摘要：`cargo fmt --all -- --check 与 clippy -D warnings 均 rc=0，cargo test --workspace --all-targets rc=0（**58 个测试套件 / 1749 passed / 0 failed / 2 ignored**，2 项 ignored 为 stress 夹具、非 ST 证据；干净独立 CARGO_TARGET_DIR 直跑与 run_all.sh 内复跑数字一致）`；红绿门禁（72 项计划）：`**72/72 PASS**（60→72：新增 #61..#68 原生内核 + #69..#72 3D 界面 12 项；全量 72 项在隔离 worktree 对 `6b97c99` 实测 rc=0、`all_passed=true`，且 #69..#72 在最终代码合并 `fb18a05` 上以独立 worktree 与独立 target 另测 4/4 红 `rc=101 test_failed`、绿 `rc=0 ok`，`red_green_matrix.json` 如实记录来源；所有红均为真实断言失败而非编译错误）`；离线校验器（`run_all.sh` 注册的 25 个）：`**25/25 离线校验器 rc=0**（`bash tests/scripts/run_all.sh` 实测 rc=0，内部 `cargo fmt`/`clippy -D warnings`/全工作区测试全部通过；`run_all.ps1` 同步同一组 25 个命令；Chromium oracle 按默认跳过并如实提示，仅参考非兼容结论），另单独实测 `validate_sec_catalog_v19.py --require-guards`（24/24）与 `validate_sec_catalog_v110.py --require-guards`（24/24）均 rc=0；`release_gate.py` 实测保持 rc=4（BLOCKED），`verified_execution.json` 不存在`。详细 GUI 冒烟记录、边界与门禁说明见 `evidence/execution_2026-12-29_p13_native_browser.md` 最终验证块。
>
> **边界与红线（不变）**：本阶段仅提供纯 std 受限原生网页子集（默认 `EgressPolicy::LoopbackOnly`，公网保持关闭；仅回环 `http://`、本地 `file://` 与内部 `about:`）；不支持 HTTPS/TLS（显式拒绝、绝不明文降级）、不执行 JavaScript、不支持 WebSocket、Cookie 不写磁盘；不声称 Chromium/WebKit/Gecko 兼容、完整 HTML5/CSS3 规范符合性或 ego(lite) 功能对等，不提供 OS 沙箱，不构成安全验收或持久化审计证据。G-P13-1..4 全部 `achieved=false`、`evidence_file=null`；56 项计划测试在 `test_registry.json` 中保持 `未执行`；`verified_execution.json` 保持缺失，`release_gate.py` 保持 **rc=4（BLOCKED）**；所有 ADR/DEC 仍为 `DRAFT_PENDING_SIGNATURE`；`LICENSE`（MIT）与 `Cargo.toml`（`MIT OR Apache-2.0`）差异留待所有者决策。本节仅作交付状态追加，不解除既有治理红线，也不修改 `wbs_index.json` 中任何母 WBS 工作包状态。

## 11.10 阶段状态追加（2026-12-30，P14 全窗口卡通渲染与 Chrome 风格基础浏览交互）

> 本节仅追加 P14 阶段交付状态，不改写 §11.1–§11.9 历史事实。用户提出“整体都应该卡通渲染风格，网页浏览基础功能要对标谷歌的浏览器”。阶段计划见 `docs/WBS_Phase14_v1.0.md`（`AIPWE-WBS-P14-001` v1.0.0，`DRAFT_PENDING_SIGNATURE`，正式编号为 5 个阶段工作包 P14-01 至 P14-05 / 4 道未达成门槛 G-P14-1..G-P14-4），前序阶段为 `AIPWE-WBS-P13-001 v1.0`。完整证据与主会话实测回填块见 `evidence/execution_2026-12-30_p14_toon_chrome_browser.md`。
>
> - **P14-01 内核基础浏览原语**：`crates/aiweb-core/src/browser.rs` 增加历史可用判断、17 档缩放预设（25%–500%，经 `layout_document` 缩放布局宽度后按比例缩放几何与字号）、仅链接的最小面积命中查询、大小写与 Unicode 展开安全且上限 500 的非重叠页内查找、32 项内部生成页缓存以支持 `about:history`/`about:bookmarks`/`about:newtab`/`about:search` 前进后退；状态 token 为 `fixture_tests_passed`（scope `fixture_only`，仅表示受限夹具测试可复现）。
> - **P14-02 纯软件全窗口卡通渲染器**：`apps/aiweb-ego/src/toon_chrome.rs` 以纯软件 BGRA 绘制美式漫画风格标题栏（最小/最大/关闭）、标签条（关闭 `×`、`+`、S1–S4 Space chips）、带禁用态的工具栏、Omnibox 外框（scheme 徽标/星标/缩放百分比/Go/菜单）、书签胶囊、查找栏、主菜单与右键漫画卡片、右侧 Snapshot @N & Log 抽屉、左下链接悬停 URL 气泡、Toast 卡片与深色/黄色状态栏诚实横幅；半色调网点、粗黑描边、偏移阴影、黄/橙/青/薄荷绿/粉调色板；热区优先级与禁用不可点由回归测试覆盖；状态 token 为 `fixture_tests_passed`（scope `fixture_only`）。
> - **P14-03 Chrome 风格工作区模型**：`apps/aiweb-ego/src/workspace.rs` 维护每 Space 独立标签列表（活跃会话镜像 `sessions[s]`、非活跃会话停放 `HashMap` 并保留旧公开 API），书签上限 100 去重、历史最新优先去重上限 200、Omnibox 分类与本地搜索 `about:search?q=...`（显示诚实 LoopbackOnly 提示）、查找环绕与纹理矩形映射、跨导航缩放保持；状态 token 为 `fixture_tests_passed`（scope `fixture_only`）。
> - **P14-04 统一卡通 Win32 窗口与分发**：`apps/aiweb-ego/src/browser_window.rs` 移除灰色原生 BUTTON/LISTBOX/STATIC 子控件，仅保留 2 个无边框奶油色 `EDIT`（地址栏与查找框）用于原生 IME/文本输入；自定义标题栏经 HTCAPTION 拖动与双击最大化、非最大化四边 6px 原生缩放边框；全部自绘界面经单张离屏 DIB（`CreateDIBSection`）呈现、`ExtTextOutW` 裁剪文字，`PrintWindow` 可捕获完整界面；实现 Chrome 基础交互快捷键/菜单禁用守卫/右键复制 URL/后台新标签分发，并保留 P13 的 3D 视口点击、`@N`、S1–S4 卡片、4 个 3D dock 键、Hand off/Take over/Release、抽屉（`F12`）、`F11` 与 `Esc` 分层关闭；`win32.rs` 仅新增 FFI 声明；状态 token 为 `fixture_tests_passed`（scope `fixture_only`）。
> - **P14-05 治理、文档与交付同步**：SEC v1.11（`docs/design/SEC_Negative_Catalog_v1.11.md`，`AIPWE-SEC-CAT-012`）登记 4 个测试文件 × 6 = 24 项守卫映射，状态固定为 **`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`**（夹具覆盖映射，非安全验收）；`tests/scripts/run_all.sh` 与 `run_all.ps1` 同步注册 **27** 个离线校验器（原 25 个增加 `validate_wbs_phase14.py` 与 `validate_sec_catalog_v111.py`）；红绿门禁计划由 72 扩至 **82**（新增 #73..#82）。P14-05 在本分支 `wp-p14-05-docs-governance` 索引中为 `status=in_progress`、`scope=planning_only`（非声明性进度 token），合并完成后可由主会话改为 `delivery_synced`；`fixture_tests_passed` / `in_progress` / `delivery_synced` / `planning_only` 均不代表门槛达成或安全验收。
>
> **Chrome 对标口径与边界（不可违背）**：对标仅限 Chrome 的**基础浏览交互**（多标签、Omnibox、书签栏/星标、历史、页内查找、缩放预设、链接悬停气泡、右键菜单、快捷键），**绝不宣称** Chromium/Chrome 兼容、WebKit/Gecko 兼容、完整 HTML5/CSS3 符合或与 Chrome / ego(lite) 功能对等。纯 Rust std、零第三方 crate（`Cargo.lock` 仅 5 个工作区包）；**公网默认关闭（公网保持关闭）**，默认 `EgressPolicy::LoopbackOnly` 仅放行回环 `http://`、本地 `file://` 与内部 `about:`；`https://` 在 socket 前以 `https_tls_unsupported_pure_std` 拒绝且绝不降级明文；无 JavaScript、无 WebSocket、Cookie/标签/书签/历史仅存进程内存、重启即丢失（NOT durable audit evidence）；无 OS 沙箱。
>
> **最终验证结果（主会话合并后在独立隔离环境实测）**：最终测试摘要：主会话在隔离 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p14-final-verify`（不共享全局或子代理 target）于合并后代码实测：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings` rc=0（零告警）；`cargo test --workspace --all-targets --offline -j 2` rc=0，共 62 个测试目标（62 行 `test result`）合计 **1911 passed / 0 failed / 2 ignored**（ignored 为 `stress_fixture` 默认跳过的 2 项压力测试；其中 60 个套件含非零 passed 用例）。P14 四个新增回归测试二进制分别 `chrome_basics_regressions` 12/12、`chrome_workspace_regressions` 59/59、`toon_chrome_regressions` 13/13、`toon_window_dispatch_regressions` 54/54 全部通过；`aiweb-ego` 全部 7 个测试二进制合计 334 passed / 0 failed。另以同一隔离 target 完整执行 `bash tests/scripts/run_all.sh`（内部含 `cargo fmt --all`、`cargo test --workspace --all-targets -- --nocapture`、`cargo clippy --workspace --all-targets -- -D warnings` 与 27 个离线校验器）实测 **rc=0**，跑后 `git status` 无格式化脏改；release 二进制 `aiweb-ego.exe --probe` 与 `--help` 实测均 rc=0。Chromium oracle 未开启（`RUN_BROWSER_ORACLE` 默认 0，仅参考非兼容结论）。 ；红绿门禁实测摘要：`tests/scripts/run_red_green_gate.py` 扩展为 **82 项**变异（原 72 项 + P14 新增 #73..#82）后在隔离 worktree `F:/XINGTIAN_wt/mutation`（分支 `wp-redgreen-audit`，基于 `056bc13`）与独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.mutation_target` 实跑：首次全量运行 81/82 直接通过；唯一未转红的 #73 原设计是把 `link_at` 的 `kind != InteractiveKind::Link` 守卫改为 `false`，但因非链接控件本身 `region.href` 为 `None` 导致该删除不可被观测（`red_mutant_rc=0`）。随后把 #73 修正为把 `self.url.resolve(raw).ok()?` 篡改为返回当前页 `self.url.clone()`，在同一隔离 worktree 复用门禁脚本自身的 `run_test_classified` 函数实测 **绿基线 rc=0 → 红阶段 `rc=101` `test_failed`（断言 `chrome_basics_regressions.rs:388` `left: Some("http://127.0.0.1:8080/dir/page.html")` ≠ `right: Some("http://127.0.0.1:8080/rel/target?x=1")`）→ 恢复后绿 rc=0**，并如实回填矩阵第 73 条及 `note` 说明。其余 81 项保持全量门禁实跑原始结果不动；门禁基准 `056bc13` 与最终 `HEAD` 的全部产品 Rust 源码（`crates/`、`apps/`）经 `git diff` 核验逐字节一致（期间仅合入文档与测试门禁脚本说明）。最终 `tests/results/red_green_matrix.json` 为 **82/82 `passed=true`（`all_passed=true`）**，每一项 `red_mutant_rc=101` 且 `red_classification="test_failed"`（零编译/链接 `infra_error` 冒充红），绿基线与恢复后 `green_baseline_rc=0`/`green_restored_rc=0` 且分类均为 `ok`。脚本本身也已同步更新 #73 片段供后续全量复跑使用。红绿门禁结果仅为夹具级证据，非浏览器兼容或安全验收。 。
>
> **治理红线（不变）**：`G-P14-1`、`G-P14-2`、`G-P14-3`、`G-P14-4` 全部 `achieved=false`、`evidence_file=null`；`tests/results/test_registry.json` 中 **56 项计划测试保持 `未执行`**；`tests/results/verified_execution.json` 保持缺失（不创建），`release_gate` 保持 **`rc=4`（BLOCKED）**；所有 ADR/DEC 仍为 `DRAFT_PENDING_SIGNATURE` 且签名行空白；`LICENSE`（MIT）与 `Cargo.toml`（`MIT OR Apache-2.0`）差异保持待所有者决策。本节不修改母索引 `wbs_index.json` 中任何工作包状态。

## 11.11 阶段状态追加（2026-12-30，P14 对抗式审核与调优）

> 本节追加 P14 交付后的对抗式审核与调优结果，不改写 §11.10 历史实测记录，不新增或修改母 WBS 工作包 ID 与 `wbs_index.json` 状态。完整证据见 `evidence/execution_2026-12-30_p14_adversarial_review.md`；截图与日志见 `evidence/p14_adv_gui_loopback.png`、`evidence/p14_adv_gui_menu_open.png`、`evidence/p14_adv_gui_menu_closed_after_esc.png`、`evidence/p14_adv_gui_bookmark_toast.png` 与 `evidence/p14_adv_gui_smoke.log`。
>
> - **审核方式与合并**：分支 `wp-p14-adv-core`（合并 `86a9a08`）、`wp-p14-adv-ui`（合并 `13937eb`）、`wp-p14-adv-integration`（合并 `1219b5d`）均在独立 worktree 与独立 target 开发验证，逐个 `rebase dev`（`REBASE_RC=0`）后 `--no-ff` 合回 `dev` 并保留正式分支；4 个 SEC v1.11 锁定守卫测试文件未改动。
> - **主要加固与调优**：HTTP 请求 CRLF 注入与响应裸 CR 控制字符拦截、DNS 后 loopback 复核、`file://` percent 解码 UNC/反斜杠/NUL 绕过拦截与文件有界读取；失败 `new_tab` 与 agent 导航 pins/find 同步、`agent_open_url` 历史、`about:search` 精确匹配与去跨 Space 搜索词串台、书签 URL 规范化；页内查找去除 O(N×M) 内层分配与 `next_back()` 线性尾查；`RectI`/高亮/标签槽位防溢出、菜单 `MenuSurface` 拦截穿透与中键守卫、跨焦点一致 Esc 分层、菜单键盘导航与禁用/分隔环绕、建议可见 7 行限制、查找 `EN_CHANGE` 同步、Alt 系统菜单蜂鸣屏蔽、失活清按下态、满书签诚实提示 `Bookmark not added (limit reached)`；新增 `viewport_rect_for_size` 消除每帧第二次全窗软件光栅（主会话 debug 实测每帧 chrome 光栅由约 `359.2ms` 降至约 `179.6ms`）。
> - **主会话合并后独立实测（隔离 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/adv-final-verify`）**：`cargo fmt --all -- --check` rc=0、`cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings` rc=0、`cargo test --workspace --all-targets --offline -j 2` rc=0，共 **65 个测试目标、2025 passed / 0 failed / 2 ignored**（含新增 3 个测试 target 共 114 项：核心 7、工作区 51、UI 56）；`bash tests/scripts/run_all.sh` rc=0；27 个离线校验器 **27/27 rc=0**，`--require-guards` 3/3 rc=0。红绿门禁扩展为 **98 项**（新增 #83..#98 在干净隔离 worktree 用门禁自身 `run_test_classified` 实测红 `rc=101 test_failed` → 恢复绿 `rc=0`），`tests/results/red_green_matrix.json` 达 **98/98 `passed=true`**（夹具级证据，非安全验收）。真机 Win32 GUI 回归（本地 HTTP 200、查找高亮、菜单+Omnibox 焦点 Esc、收藏 Toast/书签胶囊、标题栏关闭退出码 0）通过。
> - **治理红线不变（公网保持关闭 / 公网默认关闭）**：`G-P14-1..4` 全部 `achieved=false` 且 `evidence_file=null`；56 项计划测试保持 `未执行`；`verified_execution.json` 不存在，`release_gate.py` 保持 **`rc=4`（BLOCKED）**；SEC v1.11 保持 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`；所有 ADR/DEC 仍为 `DRAFT_PENDING_SIGNATURE` 未代签；`LICENSE` 与 `Cargo.toml` 许可差异未动；LoopbackOnly、无 HTTPS/TLS/JS/WebSocket、内存态非持久审计证据不变。

## 11.12 阶段状态追加（2026-12-30，P14 双轴代码审核修复与 `v0.14.0` 预览版发布）

> 本节追加 P14 双轴代码审核修复与 `v0.14.0` 发布记录，不改写 §11.10–§11.11 历史实测记录，不修改母 WBS 工作包 ID 或 `wbs_index.json` 状态。完整证据见 `evidence/execution_2026-12-30_p14_release_v0.14.0.md` 与 `docs/RELEASE_NOTES_v0.14.0.md`。
>
> - **审核与修复闭环**：固定审核基点 `0e623d1`（审核 HEAD `761a882`）的双轴审核发现经复核后由 `wp-p14-rel-core`、`wp-p14-rel-ui`、`wp-p14-rel-gate-docs` 三个隔离 worktree 分支修复，逐个显式校验 rebase 后以 `--no-ff` 合回 `dev`（合并 `5e3150a`、`a80f77f`、`5753335`；正式分支保留，子 worktree 已清理）。修复覆盖 H-S1 Linux clippy 导入、H-S2 门禁 #77/#78 片段与写前全量预检/字节恢复/同步 HEAD、P-c1 原生 EDIT 方向键交还 `call_prev_edit`、P-c2 EDIT 内 Ctrl+滚轮、P-c3 历史非相邻去重与 200 上限、P-a1 `https://` 输入态红色徽标、P-c4/P-c5 菜单固定顺序与气泡象限断言/`BAR ON`/`BAR OFF`/全屏 resize 守卫、P-c6 文档机制表述、P-c7 SEC v1.11 注释剥离与 27 条执行行校验、S2–S4 建议精确匹配与清理收口；`render_toon_chrome` 千行大拆（S1）属发布前高风险重构，本版有意不做。
> - **主会话隔离独立实测（代码 HEAD `a80f77f`）**：`cargo fmt --all -- --check`、全工作区 clippy、`x86_64-unknown-linux-gnu` 交叉 clippy、`bash tests/scripts/run_all.sh` 全部 `rc=0`；`cargo test --workspace --all-targets` **67 个测试目标输出（65 个非空套件 + 2 个 0 用例二进制）共 2119 passed / 0 failed / 2 ignored**（较对抗审核后 2025 净增 94）；官方 `run_red_green_gate.py` 端到端完整全新实跑 **98/98** 项（逐条红 `rc=101` `test_failed` → 基线/恢复绿 `rc=0`，`all_passed=true`），不再沿用旧矩阵记录；release 构建 `aiweb-ego.exe` 真机回环 GUI 验收 **4/4 通过**（方向键 `EM_GETSEL` 移动、查找框文本保持、Omnibox 焦点保持下 Ctrl 滚轮 `diff_px=52211` 缩放到 125%、红色 HTTPS 徽标、标题栏关闭退出码 0），截图与日志见 `evidence/p14_rel_*`。
> - **发布与治理红线不变**：以 annotated tag `v0.14.0` 在 `dev` 上发布 GitHub **Pre-Release（预览版）**（crate 版本仍 `0.1.0`，`Cargo.lock` 5 包零第三方依赖，`main` 不移动），附 Windows 便携包、源码 zip 与 `SHA256SUMS.txt`；`MANIFEST.sha256` 42 条按最终 HEAD 规范 blob 重算 42/42 一致。公网默认关闭（LoopbackOnly）、不支持 HTTPS/TLS 且不降级明文、无 JS/WebSocket、内存态重启丢失（`NOT durable audit evidence`）；`G-P14-1..4` 保持 `achieved=false`、`evidence_file=null`；56 项计划测试保持 `未执行`；`verified_execution.json` 缺失；`release_gate.py` 保持 **`rc=4`（BLOCKED）**；SEC v1.11 仍为 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`；ADR/DEC 全部 `DRAFT_PENDING_SIGNATURE` 未代签；`LICENSE` 与 `Cargo.toml` 许可差异留待所有者决策。

---

## 11.13 阶段状态追加（2026-12-31，P15 无头服务 API、双时代 MCP 与 W3C WebDriver 子集交付及 P15-05 收尾）

> 本节仅追加 P15 合并后正式收尾状态，不改写 §11.1–§11.12 历史记录，不修改母 WBS 工作包 ID 或 `tests/results/wbs_index.json` 状态。阶段计划见 `docs/WBS_Phase15_v1.0.md`（`AIPWE-WBS-P15-001` v1.0.0，`DRAFT_PENDING_SIGNATURE`），索引 `tests/results/wbs_phase15_index.json`；竞品矩阵见 `docs/design/P15_Competitor_Feature_Matrix_v1.0.md`（`DRAFT_PENDING_SIGNATURE`）。完整 P15-05 证据见 `evidence/execution_2026-12-31_p15_integration.md`；子包证据见 `evidence/execution_2026-12-31_p15_headless_api.md`、`evidence/execution_2026-12-31_p15_mcp_server.md`、`evidence/execution_2026-12-31_p15_webdriver_compat.md`。

> - **用户需求与择优引入**：用户要求“搜集竞品的功能，择优引入。作为无头浏览器，我希望它有丰富的对接api以及配套mcp功能，便于ai操作它”。对标 Playwright MCP、Puppeteer、Selenium WebDriver/BiDi、Chrome DevTools MCP、Stagehand、browser-use 后择优引入：有界会话/标签池与 `session_id`/`tab_id` 句柄、基于新鲜快照 `@N`（代际防陈旧）与跨代拒绝的 `element_ref` 的元素定位点击、CSS 子集选择器/`extract` 结构化抽取、批量 `batch`（1..32 步禁嵌套）、分页事件游标拉取、`handoff` 人机交接（复用内核 `HandoffSession` epoch fencing 与用户接管时 AI 写拒绝 `control_owner_conflict(409)`、只读放行）、引用高亮截图与纯 std SHA-256/base64/zlib-store PNG 编码；明确**拒绝伪造**无 JS 引擎的 `browser_evaluate`、`browser_fill`、`browser_type`（返回 `isError: true` 与原因说明）及 WebDriver `execute/*`、`value`/`clear` 等不支持端点（`unsupported operation` 且不调用池）。
> - **交付物与协议面**：`apps/aiweb-console/src/headless_pool.rs`（28 个 `CANONICAL_OPS`，`HeadlessPool`）、`headless_api.rs`（`/api/v1/*`）+ `headless_http.rs` + `headless_json.rs` + `headless_png.rs` + `src/bin/aiweb-browserd.rs`（默认 `127.0.0.1:8790`）；`mcp_protocol.rs`（经典握手时代 `2025-11-25` 与无状态时代 `2026-07-28` `server/discover` 双时代、`resultType`/`ttlMs`/`cacheScope`/`Mcp-Method` 兼容）+ `mcp_tools.rs`（固定顺序 28 个 `browser_*` 工具，各含 `inputSchema`/`outputSchema`/`annotations`、MCP `structuredContent` 与截图 `image` content、resources/prompts/instructions）+ `src/bin/aiweb-mcp.rs`（默认 stdio，stdout 仅紧凑 JSON-RPC；`--http` 默认 `127.0.0.1:8788`，严格回环 Origin 防 DNS rebinding、GET 405 `Allow: POST`、非回环 host 退出码 2）；`webdriver_compat.rs`（W3C `{value}` 包络、`alwaysMatch`/`firstMatch` 合并、W3C element key `element-6066-11e4-a52e-4f735466cecf`、`javascriptEnabled:false` 诚实能力、`PoolCaller` trait 解耦）在 `aiweb-browserd` 同端口提供。`aiweb-console` 新增 `src/lib.rs`（library crate `aiweb_console` 自此存在，`cargo test -p aiweb-console --lib` 可用）。
> - **合并与测试证据**：D2（`wp-p15-mcp-server`）合并 `0ebb82a`、D3（`wp-p15-webdriver-docs`）合并 `abf1496`、D1（`wp-p15-headless-api`）合并 `cd3b219`（提交 `85469fb`），跨层真实链路集成测试 `apps/aiweb-console/tests/p15_cross_integration_tests.rs` 于 `ca7f5c5` 合入并推送 `dev`；GitHub Actions CI run `52885014722` 在 `ca7f5c5` 上 `conclusion=success`（含 `run_all.sh` 27 校验器与 98 项官方红绿门禁）。P15-05 未在 P16 前单独重复跑一遍 98 门禁，而是在 P16 重构合入后的最终联合代码 HEAD `ea1c4133c470daa4c9fa07fa23106d248e77d76d` 上统一完成全量独立复跑：工作区测试 **`1566 passed / 0 failed / 2 ignored`**（`80` 个结果行），`bash tests/scripts/run_all.sh` `rc=0`，官方红绿门禁全新实跑 **`98/98`** 全红转绿通过。各子包局部变异证伪与 CI 门禁记录均已汇总。
> - **状态与门槛（诚实 token）**：P15-01..P15-04 白名单状态 token 提升为 `fixture_tests_passed`（P15-04 scope 仍 `planning_only`），P15-05 提升为 `delivery_synced`（scope `planning_only`）；`G-P15-1..G-P15-4` 全部保持 `achieved=false`、`evidence_file=null`。
> - **边界与治理红线（不变）**：纯 std 自研 HTML/CSS 子集 + 软件光栅，非 Chromium/WebKit/Gecko/Chrome 兼容，无 JS、无 HTTPS/TLS（`https_tls_unsupported_pure_std` 不降级）、无 WebSocket/SSE 推送；`EgressPolicy::LoopbackOnly` 公网默认关闭；Cookie/会话/标签/事件内存态重启丢失（`NOT durable audit evidence`）；无 OS 沙箱、非安全验收。56 项群组测试仍 `未执行`，`verified_execution.json` 不存在，`release_gate.py` 保持 `rc=4 (BLOCKED)`，SEC v1.0..v1.11 未改，ADR/DEC 未代签，`LICENSE` 与 `Cargo.toml` 许可差异未动。

## 11.14 阶段状态追加（2026-12-31，P16 架构审计、插件/端口解耦与高性能无头核心重构）

> 本节追加 P16 架构评估与重构结果，不改写 §11.13 历史事实，不修改 `wbs_index.json` 母工作包状态。用户原话：“整体架构是否处于解耦原子化的plugin集群组成的app集群？各个模块之间协作是否正确，从架构重构的角度，把这个项目改良成高性能高品质的rust浏览器和无头浏览器核心”。完整审计与未竟事项见 `docs/assessment/p16-architecture-plugin-cluster-audit.md`（`AIPWE-ARCH-P16-001`），计划与索引见 `docs/WBS_Phase16_v1.0.md` / `tests/results/wbs_phase16_index.json`，端到端集成证据见 `evidence/execution_2026-12-31_p16_integration.md`。

> - **审计结论（如实回答）**：重构前**不是**解耦原子化 plugin 集群组成的 app 集群，而是 5 个 Cargo 包静态链接的模块化单体加 6 个各自内嵌引擎或夹具的独立二进制（不同进程间会话池不共享；`aiweb-headed` 完全不依赖 `aiweb-core`）。核心模块层 `aiweb-core` 45 模块无 SCC 环、句柄/代际/交接 fencing 正确；但存在全局单 worker actor 串行瓶颈与跨会话队头阻塞、非 `Send` `BrowserSession`（`RefCell` Cookie 罐）、`mcp_protocol ↔ mcp_tools` 模块循环依赖、`ports.rs` 9 个端口 trait 生产代码 0 消费方、P2/P3 安全治理模拟模块不接入真实执行路径（真实安全边界由 `HttpFetcher` 内联实现）、15 个测试文件 69 处 `#[path]` 重复编译单测、本地 HTTP 无 keep-alive 且超读缓冲字节被丢弃。
> - **P16-01 按会话并发与插件化**：`PageFetcher: Send` 与 Cookie `Mutex`（锁中毒恢复）使 `BrowserSession: Send`（不改 `browser.rs`）；新增 `crates/aiweb-core/src/plugin.rs` 静态组件插件注册表；`HeadlessPool` 改为 `Arc<PoolInner>` + 短暂目录锁 + 每会话独立 `Mutex`（零常驻后台 worker 线程、调用线程直接执行、跨会话真并行、同会话顺序保持、`catch_unwind` 包容 + 锁中毒恢复），并拆分为 `headless_pool/` 多子模块 + `PoolOperationPlugin` trait 操作插件注册表（公开 API、`CANONICAL_OPS` 28 项顺序、既有错误码保持兼容）。基准显示 1200ms `wait` 期间无关会话 `session_info` 从 **`1140.6 ms`** 降至 **`0.1 ms`**，慢 600ms 抓取期间快会话导航从 **`526.1 ms`** 降至 **`3.9 ms`**。
> - **P16-02 本地 HTTP/1.1 长连接**：`headless_http` 基于 `BufRead` 精确消费头部与 body、不丢管线后续字节并保留全部防走私守卫；`aiweb-browserd` 支持 HTTP/1.1 默认 keep-alive（`Connection: close` 或解析错误时关闭，带空闲超时与单连接最大请求数上限），keep-alive 100 请求 TCP 连接使用数从 **`50` 次连接 / `50` 次失败**降为 **`1` 条连接 / `0` 次失败**；`aiweb-mcp --http` 提供显式 `Connection: keep-alive` 选择复用（默认 `Connection: close` 兼容既有读 EOF 客户端）。上游 `HttpFetcher` 仍为短连接 `Connection: close`。
> - **P16-03 / P16-04 模块树统一与解环**：`lib.rs` 导出 8 个既有夹具模块，15 个集成测试文件去除 69 处 `#[path]` 改用 `use aiweb_console::...`（各文件 `#[test]` 函数集合前后逐一相等；`main.rs` 保留 `mod` 树以兼容门禁 #55/#59/#60 的 `--bin` 精确测试路径，故相关模块单测在 `--lib` 与 `--bin` 各运行一次而非十余次）；静态 MCP 目录下沉至叶子模块 `mcp_catalog.rs`，消除 `mcp_protocol ↔ mcp_tools` 生产代码模块环并保留全部既有公开导入路径。GUI 巨型模块（`browser_window.rs`、`render_toon_chrome` 等）因官方 98 门禁 `fixed` 片段精确钉住本轮有意不大拆，已在审计报告中明示。
> - **主会话独立实测（最终测试 HEAD `ea1c4133c470daa4c9fa07fa23106d248e77d76d`，隔离 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-final-verify`）**：fmt rc=0、clippy `-D warnings` rc=0；`cargo test --workspace --all-targets` **`80` 个结果行、`1566 passed / 0 failed / 2 ignored`**（基线 P15 为 2180 passed，净变化来自 P16 新增用例与去除 `#[path]` 重复单测副本，非删测）；`bash tests/scripts/run_all.sh` rc=0，27 个校验器 27/27 rc=0，`--require-guards` 3/3 rc=0；官方 `run_red_green_gate.py` 98 项全新实跑 **`98/98` PASS**；`release_gate.py` rc=4（BLOCKED）。`MANIFEST.sha256` 固定原 42 条路径与顺序在交付提交后按 HEAD 规范 blob 重算。
> - **状态与治理红线不变**：P16-01..P16-04 `fixture_tests_passed`，P16-05/P16-06 `delivery_synced`（白名单 token，非门槛达成）；`G-P16-1..4` 与 `G-P15-1..4` 全部 `achieved=false, evidence_file=null`。`LoopbackOnly` 公网默认关闭、无 HTTPS/TLS/JS/WebSocket、内存态非持久审计（`NOT durable audit evidence`）、无 OS 沙箱、非 Chromium 兼容；56 项仍 `未执行`，`verified_execution.json` 不存在，SEC v1.0..v1.11 与 27 校验器行未动，ADR/DEC 未代签，`LICENSE`/`Cargo.toml` 许可差异留待所有者。

---

## 12. 维护规则

- 任何 WP 状态从“未开始/部分完成”改为“完成”，必须同时提交：可复现测试命令、真实退出码、代码 SHA、环境 digest，并更新 `test_registry.json` 与追踪矩阵。
- 需求 ID（FR/NFR/BR/IF）、设计控制 ID（DD/BD）、测试 ID 保持稳定；废弃不复用。
- 每次变更执行六维影响评估：兼容性、安全性、资源效率、Playwright Bridge、测试覆盖、Agent 信任边界（§13）。
- 估算仅为排期假设，不得作为性能或成本承诺（见 NFR-020 统计口径）。

---

## 11.15 追踪口径对齐说明

> 本节仅在文末追加追踪口径说明（§11.15），不改写 §1–§12 历史段落与任何既有工作包状态字段，不新增、重命名或合并母 WBS 工作包 ID，也不改变任何里程碑或验收门槛的达成状态。

- **双轨编号差异（母 WBS `WP-x.y` 与阶段 `Pxx-yy` 不可混同）**：母 WBS 的 `WP-x.y` 描述长期能力基线的完整目标范围；阶段计划（如 P13、P17 等）中的 `Pxx-yy` 是某一迭代交付的受控范围切片，二者是“长期母集与阶段子集”的双轨追踪关系，编号相近不代表范围等同。典型例子：母 WBS `WP-3.03`（HTML→DOM）指向完整 WHATWG DOM 能力目标，而上游 DEC-03 尚未冻结、相关选型与真实引擎能力仍未完成；P13 交付的自研 HTML/CSS 子集仅是该目标下纯 std、无 JS 的受限夹具/子集实现，不能据 P13 子集测试通过反向宣称 `WP-3.03` 完整达成。同理，阶段包完成的 `fixture_tests_passed` 或 `delivery_synced` 只说明对应阶段子集的证据同步状态，母 WBS 中无证据支撑的 WP 状态与门槛保持不变。
- **索引指针与 `notes` 双轨记录**：`tests/results/wbs_index.json` 的 `next_phase_plan` 指针已由过时的阶段 3 描述更新为最新阶段正式 WBS 路径 `docs/WBS_Phase17_v1.0.md`；`notes` 追加母 WBS `WP-x.y` 与阶段 `Pxx-yy` 双轨口径说明。`WP-7.06` 继续保持 `release_gate_blocked`，在 `verified_execution.json` 仍不存在、`release_gate.py` 仍为 `rc=4` 时绝不提升证据链状态。
- **M0 备注与 Chromium Oracle 边界**：M0 里程碑备注中 Chromium Oracle 环境已安装（2/2 可运行）仅表示外部参考工具链可用；Oracle 仅作参考对照，**不代表 Native 兼容、不构成浏览器兼容结论**，`RUN_BROWSER_ORACLE` 默认关闭。`wbs_index.json` 中 M0 及 AC-01..04 的 `achieved` 字段全部保持原值（`false`），任何里程碑/验收门槛均未因 Oracle 可用或阶段子集交付而改变。

---

## 11.16 P17 阶段交付状态说明

> 本节仅在本文件末尾追加 P17 阶段交付状态说明（不改写 §11.15 及更早历史段落，不修改 `tests/results/wbs_index.json` 的任何工作包、里程碑或门槛字段，不新增母 WBS 工作包编号）。阶段正式 WBS 与索引见 `docs/WBS_Phase17_v1.0.md`（`AIPWE-WBS-PHASE17-001` v1.0.0，`DRAFT_PENDING_SIGNATURE`）和 `tests/results/wbs_phase17_index.json`；核心能力矩阵见 `docs/design/P17_Core_Capabilities_v1.0.md`；收口执行证据见 `evidence/execution_2026-12-31_p17_doc_closeout.md`。

- **四个阶段工作包状态**：P17-01（上游会话 Cookie 罐、keep-alive 连接池与 `activate` 修复）、P17-02（live value 表单模型与 `fill`/`type`/`input_value`，`CANONICAL_OPS` 与 MCP 工具 28→31）、P17-03（`aiweb-ego`/`aiweb-headed` lib 化，`tests/` 的 `#[path]` 12→0，`aiweb-headed` 标注冻结薄壳）、P17-04（CI 拆 `offline-rust-tests` 与 `red-green-mutation` 双 job、`release_gate.py` 防自欺加固与出关探针口径修正）均已合入 `dev`（合并 HEAD `32d5791`），状态 token 由 `in_progress` 提升为 **`fixture_tests_passed`**（`scope` 保持 `fixture_only`）。该 token 只表示本地受限夹具测试可复现通过，**不代表母 WBS 对应长期能力目标完成、安全验收或出关**。
- **阶段门槛与母 WBS 门槛全部未达成**：`G-P17-1`..`G-P17-4`（统称 `G-P17-*`）在 `wbs_phase17_index.json` 中全部保持 **`achieved=false`、`evidence_file=null`**；母 WBS 里程碑 `AC-00`..`AC-04`（即 AC-00..04）在 `wbs_index.json` 中全部保持 **`achieved=false`**；`wbs_index.json` 中各母工作包状态未因本阶段子集交付而改变。
- **实测基线与未执行项**：主会话在合并后首轮隔离实测 fmt rc=0、全工作区 clippy `-D warnings` rc=0、`cargo test --workspace --all-targets` **1243 passed / 0 failed / 2 ignored**（88 个结果行；与 P16 的 1566 差值为 −429 重复单测副本消除 + 106 净增用例，既有测试函数零丢失）。`test_registry.json` 的 **56 项**计划测试仍全部 **`未执行`**，`tests/results/verified_execution.json` 仍不存在，官方红绿门禁计划保持 **98 项**（本轮收口未重跑全量 98 项端到端矩阵），`run_all.sh`/`run_all.ps1` 保持 **27 个离线校验器**不变。
- **出关与探针仍阻塞**：尽管 `release_gate.py` 增加了 schema 必填、`environment_digest` 等 64 hex 摘要、`code_sha` 对 HEAD 核对、占位串黑名单和未签 ADR 拒绝检查，以及 `probe_release_readiness.py` 修正了 ADR/DEC、备忘录与信息类报告的分类扫描，但真实仓库上 **`release_gate.py` 仍为 `rc=4`**，`probe_release_readiness.py` 仍输出 `verdict=BLOCKED`、`rc=4`。测试中的正向样本仅验证脚本逻辑，不作为出关证据。
- **ADR、LICENSE 与条件治理轨道均未冻结/未签**：本阶段新增 12 份 ADR 草案（连同原有共 16 份 ADR 文件）全部为 `DRAFT_PENDING_SIGNATURE` 且签署栏空白；`LICENSE_DECISION_MEMO.md` 的 F3/F4/F5 已修正为 5 包事实，但状态仍为 `DRAFT_PENDING_OWNER_SIGNATURE`、签署栏空白，故 `Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json` 均未改动。GOV-POC-A 在仓库外 `F:/XINGTIAN_poc/` 的隔离实验报告与日志已归档至 `evidence/poc_dec02_dec03/`（`DRAFT_PENDING_SIGNATURE`、签署栏空白；Boa/html5ever 建议退回补证、Stylo 建议维持未冻结）。D-5 仅交付仓库内 `.github/CODEOWNERS` 与仅手动 `workflow_dispatch` 触发的 `.github/workflows/sandbox-spike.yml`（非破坏性环境探测尖刺，非沙箱验收），GitHub 分支保护 Code Owners 评审开关与网页 Environment 评审人规则仍需人类管理员配置。
- **边界与 MANIFEST**：继续执行 `EgressPolicy::LoopbackOnly`（公网默认关闭）、无 JavaScript、无 HTTPS/TLS（`https_tls_unsupported_pure_std` 不降级明文）、不支持表单 action POST/文件上传/图片渲染/外链样式表抓取、无 OS 沙箱、内存态非持久审计证据（`NOT durable audit evidence`）。SEC v1.0..v1.11 未改且不新增 SEC v1.12；`MANIFEST.sha256` 不在本分支重算，由主会话在合并验收后按最终 HEAD 规范 git blob 统一校准。

---

## 11.17 P18 阶段状态说明

> 本节仅在文末追加 Phase 18 正式 WBS 建立后的阶段状态说明，不改写 §11.16 及更早历史段落，不修改 `tests/results/wbs_index.json` 的任何母工作包、里程碑或门槛状态字段，不新增母 WBS 编号。阶段正式文档为 `docs/WBS_Phase18_v1.0.md`（`AIPWE-WBS-PHASE18-001` v1.0.0，`DRAFT_PENDING_SIGNATURE`）与 `tests/results/wbs_phase18_index.json`，能力矩阵为 `docs/design/P18_Core_Capabilities_v1.0.md`。

- **六个阶段工作包状态（`scope=fixture_only`）**：P18-01（全局准入闸、软 deadline、资源账本与 16MiB 截图 strip 预算）、P18-02（有预算外链 CSS 与非致命 `warnings`）、P18-03（MCP 31 工具具体 `outputSchema`/注解与 `tools/list` cursor `-32602`）、P18-04（GUI 深解耦 S2 `--lib` 门禁与 `main.rs` `mod` 清零 + S3 `chrome_layout_rules.rs`/`toon_chrome` 分段，合并为一个正式包）、P18-05（事件 `next_cursor`/`has_more` 与 `wait_ms` 长轮询）、P18-06（`perf_stats`/`perf_harness` 测量基座、预注册与 120s 工程校准 soak）均为 **`fixture_tests_passed`**。其中 P18-06 的 `fixture_tests_passed` 仅表示工具链与测试夹具通过：120s 校准 soak（实际 120.003s，同机有后台编译负载，2 次 `10054` RST 原样记录）不等于 30min 正式校准或 2h 独占 soak。
- **阶段门槛、母 WBS 门槛与治理红线全部未变**：`G-P18-1`..`G-P18-4` 在 `wbs_phase18_index.json` 中全部保持 **`achieved=false`、`evidence_file=null`**；母 WBS 里程碑 **`AC-00`..`AC-04`（AC-00..04）** 在 `wbs_index.json` 中全部保持 **`achieved=false`**，各母工作包状态未因阶段子集交付而改变。`release_gate.py`（`release_gate`）保持 **`rc=4`**（BLOCKED），`probe_release_readiness.py` 保持 `rc=4` / `BLOCKED`；`test_registry.json` 的 **56 项**计划群组测试仍全部 **`未执行`**，`verified_execution.json` 不存在。
- **边界与实测记录**：合并基线 `68ce5a3` 主会话实测 `1323 passed / 0 failed / 2 ignored`（102 个结果行）。继续执行 `EgressPolicy::LoopbackOnly`（公网默认关闭）、无 JavaScript（`browser_evaluate` 与 `/execute/*` 仍不支持）、无 HTTPS/TLS（`https_tls_unsupported_pure_std` 不降级）、无表单 POST/文件上传/JS input 事件/图片网络加载、软 deadline 不强杀线程、无 OS 沙箱/WAL/持久审计证据；外链 CSS 已支持受限回环加载但仍不抓 `@import`/背景图且非完整 CSS3 实现。SEC v1.0..v1.11 与 **27 个离线校验器**行不变，官方红绿计划保持 **98 项**，`MANIFEST.sha256` 由主会话最终统一校准。

## 11.18 P19 阶段状态说明

> 本节仅在文末追加 Phase 19 正式 WBS 建立后的阶段状态说明，不改写 §11.17 及更早历史段落，不修改 `wbs_index.json` 中任何母工作包、M0 备注或里程碑门槛字段，不新增母 WBS 编号。阶段正式文档为 `docs/WBS_Phase19_v1.0.md`（`AIPWE-WBS-PHASE19-001` v1.0.0，`DRAFT_PENDING_SIGNATURE`）与 `tests/results/wbs_phase19_index.json`，能力矩阵为 `docs/design/P19_Core_Capabilities_v1.0.md`。`wbs_index.json` 的 `next_phase_plan` 指针仅更新为 `docs/WBS_Phase19_v1.0.md`（并在 `notes` 补一句 Phase 19 正式 WBS 已建立）。

- **五个阶段工作包初始状态（`scope=fixture_only`）**：P19-01（WebDriver `tag name`/`enabled`/`selected`/元素截图）、P19-02（`HttpFetcher` 只收紧策略钩子链）、P19-03（有界会话状态导出/恢复：池 `CANONICAL_OPS` 31→33、池与 REST 暴露，**MCP 工具仍 31 不上架且不导 Cookie/密码**）、P19-05（门禁 `--shards` 跨 worktree 分片、`--dry-run-plan` 与 preflight `rc=2` 拦截）初始为 **`fixture_tests_passed`**（P19-05 同 HEAD 官方全量 `--shards 1` vs `--shards 4` 对比由主会话收口实测补充）；**P19-04 初始为 `in_progress`**，因为**完整 2h 独占机器墙钟 soak 尚未执行**，后续主会话实跑一段如实标称时长的工程校准 soak 与 ≥5 轮本地配对 A/B 并如实记录，绝不冒充 2h 完成。
- **阶段门槛、AC 与出关状态全部未变**：`G-P19-1`..`G-P19-4` 全部 **`achieved=false`、`evidence_file=null`**；母 WBS `AC-00`..`AC-04`（AC-00..04）全部 **`achieved=false`** 未变；`release_gate.py` 保持 **`rc=4`**，`probe_release_readiness.py` 保持 `rc=4` / `BLOCKED`；**56 项**计划群组测试仍为 **`未执行`**，`verified_execution.json` 不存在；`MUTATIONS` 98 项内容不变，SEC v1.0..v1.11 与 27 个离线校验器注册行不变。
- **边界与路线预研定位**：继续无 JavaScript、无 HTTPS/TLS（`https_tls_unsupported_pure_std`）、无表单 POST/文件上传/图片与背景图/`@import` 网络加载、无 OS 沙箱/WAL/持久审计证据；`enabled`/`selected` 仅按目标 DOM 属性存在性，策略钩子不可短路内置安全闸，软 deadline 不硬强杀线程。路线 B/C 预研文档（设计文档，不占独立 WP 编号）`docs/design/P20_Engine_Route_ADR_Preparation.md` 保持 `DRAFT_PENDING_SIGNATURE` 且签署栏空白，不批准依赖、许可证或引擎路线变更。

---

## 11.19 Phase 22 阶段状态说明

> 本节仅在文末追加 Phase 22 正式 WBS 建立后的阶段状态说明，不改写 §11.18 及更早历史段落，不修改 `tests/results/wbs_index.json` 的任何母工作包、里程碑、门槛或 `next_phase_plan` 字段（`next_phase_plan` 因 `p19_docs_contract_tests.rs` 契约锁定而继续指向 `docs/WBS_Phase19_v1.0.md`），不新增母工作包编号。阶段正式文档为 `docs/WBS_Phase22_v1.0.md`（`AIPWE-WBS-PHASE22-001` v1.0.0，`DRAFT_PENDING_SIGNATURE`）与 `tests/results/wbs_phase22_index.json`；路线决策草案为 `docs/design/ADR-JS-001_Uv_Style_Managed_JS_Runtime.md`（`ADR-JS-001`，`DRAFT_PENDING_SIGNATURE`、签署栏空白、未代签）。

- **阶段正式工作包（5 个，`scope=fixture_only`）**：P22-01（原生 HTML `Comment` 与 `DocumentFragment` 节点、Rust DOM 变更/属性/序列化/live 表单值）、P22-02（`FetchRequest` 自定义请求头/方法与 `open_stream` 渐进式响应流 `HttpBodyStream`）、P22-03（uv 风格纯 `std` 运行时管理器 `js_runtime`：`stage_local_runtime` 原子 staging + `runtime-receipt.json` SHA-256/长度校验、显式路径 > `XT_JS_RUNTIME` > 托管目录 > `PATH` 发现、`.env_clear()` 白名单子进程、32 MiB 上限帧 JSON IPC 与超时 kill、暖池与 22 行 `xt-js-sitecustomize`）、P22-04（独立非根 workspace 外部运行时 `xt-js-runtime`，钉死 Boa 0.22.0，worker 进程内直接以库调用 `aiweb-core` Rust DOM，DOM/事件/定时器/`location`/流式 fetch 原生宿主绑定，JS 胶水仅 379 行 / 17,761 B（LF 规范化）外加 22 行 sitecustomize）、P22-05（Phase 22 WBS、契约测试、未签署 ADR-JS-001 与交付证据同步）。P22-01..P22-04 状态均为 `fixture_tests_passed`，P22-05 状态为 `delivery_synced`（与 `tests/results/wbs_phase22_index.json` 及 `docs/WBS_Phase22_v1.0.md` 第 1 节一致）；全部均为受限回环夹具/POC 证据（`POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`）。
- **用户目标与架构拓扑（uv 类比 R2 路线）**：缺失宿主能力尽量由 Rust 原生承接；必须执行 JavaScript 的部分按 `uv` 支持 Python 的方式结合——纯 `std` 交付主控（`aiweb-core` 不链接 Boa）类比纯 Rust 的 `uv`，`xt-js-runtime` 类比 python-build-standalone 托管 CPython 发行版（独立 lockfile 137 个包，其中 135 个第三方 crates.io 源包严格隔离在 `runtimes/js-boa/Cargo.lock`，根 `Cargo.lock` 仍为 5 包、0 个 `source =`），`stage_local_runtime` 类比 `uv python install` staging 原子替换与元数据收据，`bootstrap.js`（`xt-js-sitecustomize`）类比 `sitecustomize.py`。跨进程只走父子 stdin/stdout 高层 RPC（`navigate`/`click`/`input`/`eval`/`pump`/`snapshot` 等），DOM 树增删改查在 worker 进程内是内存函数调用而非逐属性 IPC。
- **主会话独立实测摘要（本地回环 Next.js 生产构建夹具，非兼容/安全验收）**：在干净环境自检 28/28 通过；纯 `std` 驱动 `p22_e2e` 实测 `stage`（staging 安装 869ms、收据重验与托管发现命中、二次安装幂等 `AlreadyPresent`）通过；Turbopack（端口 3123）与 webpack（端口 3124）客户端 hydration、计数 0→1→2、受控输入 echo `/ → /about → /` RSC SPA（`window.__SPA_MARKER__` 保留、`pushState`/`replaceState` 导航、无 `location.assign` 回退、`dyn_scripts_failed=0`、console/uncaught/rejection 全 0）全部通过；渐进式 chunked 流 3 次 `reader.read()`（`[1041,1041,1043]` 字节重组 3125B）且服务端确认 JS 首块消费后的网络 ack 才放行后续块（`acked_before_release=true`）、自定义请求头到达；L0 纯 `std` 对照直接解析 SSR 各得 5 个真实注释节点且保留 `SSR ready`。
- **治理红线与门槛保持原状**：`G-P22-1`..`G-P22-4` 与母 WBS `AC-00`..`AC-04` 全部 `achieved=false`、`evidence_file=null`；`release_gate.py` 与 `probe_release_readiness.py` 保持 `rc=4`；`test_registry.json` **56 项**仍为 **`未执行`**，`verified_execution.json` 不存在；`EgressPolicy::LoopbackOnly` 公网默认关闭，`https://` 在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝且不降级（无 TLS）；外部子进程为 OS 子进程隔离而**非 OS 安全沙箱**，SHA-256 本地收据为完整性核对而非数字签名，内存会话非持久审计证据；`SEC v1.0..v1.11` 不改、27 个离线校验器注册行不变、官方红绿 `MUTATIONS` 98 项不变、`SBOM.json`/`LICENSE`/`Cargo.toml`/`test_registry.json` 不变；LICENSE 双许可不一致仍待权利人签署 `LICENSE_DECISION_MEMO.md` 后由人类决策。
- **对抗式审核修复轮次说明（2027-01-02，追加不改写上列历史记录）**：依据 `evidence/execution_2027-01-01_adversarial_review.md` 实证结论完成 WP-FIX-01..04（`--serve` 退出崩溃、安装回滚、TE/trailer 校验统一、chunk 预算前置、WHATWG 注释与序列化防护、`live_values` 子树清理、IPC 配额与帧校验、两项假红变异重做、独立 16 项 `run_p22_guard_gate.py`）；根工作区 `109` 套件 / `1419 passed / 0 failed / 2 ignored`，外部运行时 `6/6` 集成测试文件 / `12` 项测试，`--self-test` 连续 5/5 `28/28`，独立门禁合并后 16/16 全绿；JS 胶水因补齐 `ReadableStream` 语义变为 379 行 / 17,761 B（LF 规范化）。官方 98 项 `MUTATIONS`、27 校验器、56 项 `未执行`、`G-*`/`AC-*`、`rc=4` 与 ADR/DEC 未签署状态均保持原状。详见 `evidence/execution_2027-01-02_p22_fix_round.md`。
