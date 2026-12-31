---
document_id: ADR-RED-001
title: Web Agent/Event Loop/Realm/Frame 的所有权与时序 POC
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-RED-001 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`Web Agent/Event Loop/Realm/Frame 的所有权与时序 POC`（详细设计 `docs/upstream/AI_Parallel_Web_Engine_Detailed_Design_v1.1.md` §13 ADR 冻结表、基本设计 `docs/upstream/AI_Parallel_Web_Engine_Basic_Design_v1.1.md` §21 阻断清单，状态均为**未冻结**；基本设计 §21 列为「R1 Web 事件正确性」阻断项）。
- **上游必要证据/冻结标准**（详细设计 §13）：`POC+可复现红绿测试+ADR审批`。
- **对接的上游对抗发现与设计章节**：
  - 基本设计 §18 `ADV-01`（P0）：两个可同步互访的 Window 处于不同 Realm，却被分别调度写 DOM；「以 Realm 代替 Web Agent/Event Loop」。在 `ADV-01..08` 原型红测试验/正式 ADR 决议完成前不得冻结详细设计的安全/并发/动作协议。
  - 详细设计 §4.1（Web Agent 与事件循环职责）：`WebAgentId != RealmId != OS thread ID`；`aiweb-agent-loop` 维护 `task_source -> FIFO tasks`、microtask queue 与 render opportunity；每次 task 后执行 microtask checkpoint（Promise job、适用的 MutationObserver 交付）；不支持特性须在 Manifest 标 `unsupported`。
  - 详细设计 §3.4（原生并行边界）与 §5.4（JavaScript / Host Binding）：Live DOM、同一 Web Agent 的 task/microtask、同一 JS 执行状态不是自由并发写目标；Promise/微任务/宏任务/timer clamping/MutationObserver 顺序须按冻结 WPT 子集验收，同步死循环需 OS watchdog。
  - 详细设计 §17.2 `DADV-10`（P0，同页并发写事件序列被错误并行化；关联 `DD-012`/`DD-017`/`DD-067`，红测 `RED-DD-010`）。
- **与 DEC-02/03 的衔接**：`docs/assessment/DEC-02-03-poc-protocol.md` §4 明确，DEC-02（JS 引擎 Boa 等候选）的 Promise/微任务顺序实验必须复用同一事件顺序 fixture 与代际 token，引擎选型不能替代本 ADR 的事件循环所有权决定；DEC-02 当前状态 `PLANNING_ONLY_DEC_NOT_FROZEN`（`待 POC`）。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研事件循环与所有权子集** | 在 `aiweb-core` 内继续以纯 Rust 数据结构与线程/`std::sync` 队列实现 owning agent-loop、task source FIFO、microtask 队列与代际 token；JS 引擎缺位期间只跑确定性事件队列 fixture 与脚本替身回调 | 零第三方 crate 供应链扩张；满足 `tests/scripts/validate_supply_chain.py`（`Cargo.lock` 恰好 5 个 workspace 包、无 `source =`、SBOM 第三方为空）；可离线复现、变异门禁成本可控 | 纯 `std` 没有 JS 解释器，无法证明真实 ECMAScript Promise/MutationObserver 语义；同 Realm/跨 Realm 同步互访与 HTML 事件循环规范差距极大；若自研 JS 解释器将无限拉长工期且不被上游 POC 协议认可为现成引擎 |
| **B. 第三方 crate 路线（Boa 等 Rust JS 引擎 + 自研 Host Binding trait）** | 在**交付 workspace 之外的独立实验目录**引入 `boa_engine`（版本、许可证、依赖树哈希待登记）做隔离 POC，宿主通过 trait 注入 `window/document/timers` 等受控 Host API | 可获得真实 ECMAScript `Promise`/微任务执行语义；符合基本设计 §13 DEC-02「Boa 作为 Rust JS 候选」与 POC 协议 §2 候选方向 | **直接改动交付 `Cargo.toml` 会立即被 `validate_supply_chain.py` 拒绝**（禁第三方 `source`、SBOM 第三方非空）；传递依赖与许可证闭包庞大；`Cargo.lock`/`SBOM.json` 重审需 owner 先签路线解锁 ADR；Boa 的浏览器 Host API/事件循环并不内置，DOM/任务源集成与沙箱隔离成本自负；同步死循环必须依赖外部 OS 进程看门狗强杀 |
| **C. 外部 Chromium sidecar（CDP 事件循环/Realm 代理）** | 以外部 Chromium 进程承载真实 Web Agent Event Loop，本引擎经 CDP/WebSocket 下发脚本与观察 | 真实 HTML/JS 事件循环与浏览器一致 | 撞上游 `DD-002` / 详细设计 §2（`engine_id = aiweb-native` 不得落到 Chromium）与 §17.3 第 5 条（不得静默改用 Chromium）；`crates/aiweb-core/src/ports.rs` 的 `PagePort` 仅 `snapshot`/`generation` 两方法，池层 `apps/aiweb-console/src/headless_pool/session.rs` `TabEntry` 直接持有具体 `BrowserSession`（非 trait 对象）；`platform-sandbox-assessment.md` §5 禁止安全失败时静默回退 Chromium；引入外部进程治理、纯 `std` WebSocket/CDP 客户端与子进程沙箱托管成本 |

**初步倾向（仅供委员会讨论，非冻结决议）**：P17–P19 主路线维持路线 A 的子集深化；路线 B 仅可在 owner 签署供应链解锁与 POC 授权后、于交付 workspace 外独立目录做六维 POC；路线 C 不在当前主路线内，不得作为静默回退。

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据（均非真实 JS 事件循环证据）
- `crates/aiweb-core/src/page.rs`：文件头明示 `fixture only; ADR-RED-001 not frozen; no real event loop`，且 `Each Page owns an independent realm and agent-loop`。`PageRegistry`（`create_page`/`navigate`/`replace_document`/`resolve`/`destroy`）用进程内 `AtomicU64` `NEXT_REALM_TOKEN` 发放不复用的 realm token，`page_generation` 随导航递增、`document_epoch` 随文档替换递增。`EventQueue`（`enqueue`/`drain`/`compare_event_order`）模拟**单页内**「所有 microtask 先于 macrotask、同类 FIFO」，跨页比较 `compare_event_order` 显式拒绝（不承诺跨页全局序）。
- `crates/aiweb-core/tests/page_regressions.rs`：`single_page_microtasks_run_before_macrotasks_with_fifo_per_class`、`cross_page_event_comparison_is_rejected`、`one_thousand_page_lifetimes_never_reuse_realm_tokens`、`document_replacement_bumps_epoch_but_not_page_generation`、`navigation_invalidates_old_handle_and_bumps_page_generation` 等。
- `crates/aiweb-core/src/browser.rs` + `apps/aiweb-console/src/headless_pool/`：P13–P16 纯 `std` HTML/CSS block/inline 子集布局与软件光栅化会话、会话级并行池（`CANONICAL_OPS` 共 28 项）。**无 JavaScript**；`browser.rs` 文件头明示 `Executes NO JavaScript`。池内 DOM 操作为直接方法调用，不经过规范定义的 Web Agent task source/microtask checkpoint 循环。
- 变异门禁证据：`tests/results/red_green_matrix.json`（2026-12-19，共 98 项，`all_passed=true`）中 `C-1 cross-page event order fabricated`（守卫测试 `adversarial_cross_page_event_order_rejected`，`red_mutant_rc=101`、`green_restored_rc=0`、`passed=true`）。该证据仅证明「跨页伪造全局事件序会被拒绝」这一 Fixture 不变量受变异保护。

### 3.2 明确差距
1. **无 JS 引擎与真实 Host Binding**：`crates/aiweb-core/src/capabilities.rs` 规范能力表中 `javascript_execution` 与 `web_agent_event_loop` 均为 `Support::Unsupported`（`html5_parser`/`css_layout_and_geometry` 亦在该表标 `Unsupported`，与 P13 起的纯 `std` 子集并存但不改写该规范表）；`caps.rs` `capabilities_document()` 广告 `javascript_supported=false` 并把 `browser_evaluate` 列入 `unsupported_tools`。
2. **`page.rs` 模型与上游 §4.1 的差异**：`page.rs` 假设「每 Page 独立 realm/agent-loop」，而上上游 `ADV-01`/§4.1 核心正是「同源同步互访 Window 可跨 Realm 共享同一 Web Agent Event Loop」；本仓库尚无 Window/Realm/Agent 三元解耦与 `task_source -> FIFO` 映射、MutationObserver 交付顺序、render opportunity/rAF 帧回调推进模型。
3. **无 OS 进程沙箱与死循环看门狗**：同步死循环强杀、跨 Realm live DOM 进程隔离完全未验证；`platform-sandbox-assessment.md` §6 实测当前 Windows 主机 `sandbox_available: false`。
4. **正式红测未执行**：`docs/design/Test_Design_UT_IT_ST_v1.0.md` 中 `RED-BD-019` 状态为 `待实现` / `未执行`，`RED-DD-010` 虽标注映射到 `crates/aiweb-core/tests/red_regressions.rs::red_dd_010_five_readers_two_writers_conflict_free`（仅 Fixture 断言），执行状态列仍为 `未执行`；`tests/results/test_registry.json` 56 项 `test_cases` 全部 `status="未执行"`。`DEC-02-03-poc-protocol.md` 状态为 `PLANNING_ONLY_DEC_NOT_FROZEN`，Boa POC 未在独立目录执行。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **事件循环所有权 POC（Linux x86_64 + OS 进程沙箱内）**：
   - 构造同源 top window 与 iframe（跨 Realm 同 Agent）、跨源 iframe（跨 Agent）拓扑，编排 task、Promise job、MutationObserver、rAF/render opportunity 混合序列，与冻结的 Chromium/WPT 事件顺序 oracle 对照（对齐 DD §4.1、§5.4 与 `DEC-02-03-poc-protocol.md` §2 的 Promise/微任务顺序维度）。
   - **量化判据**：冻结的 WPT 事件顺序子集与微任务/宏任务交叉序列差分 0 处不一致（或逐条列入显式 `unsupported` 清单且相关用例不计入 supported 分母）；同 Agent 内同步互访不得跨线程并发写 live DOM（跨 Realm 并行写违规数 = 0）。
2. **隔离路线 POC（路线 B 若参评）**：按 `DEC-02-03-poc-protocol.md` §2.3–2.5 在独立目录登记 crate 版本、许可证、依赖树哈希与 commit SHA；跑 4 类必备红测（①微任务顺序错位；②host binding 跨 Context 泄漏；③panic/异常逃逸；④许可证或依赖树不可追踪），红 `rc != 0`、绿 `rc = 0`，未跑红不得宣称通过。
3. **对抗红测真实执行（P0）**：`ADV-01`/`RED-BD-019` 与 `DADV-10`/`RED-DD-010` 必须在 Linux 沙箱真实原生二进制上先红后绿（DD §17.3：固定 Linux sandbox、冻结依赖，产物含 `test_id, commit_sha, engine_build_id, dependency_lock_sha, fixture_sha, policy_hash, sandbox_profile_digest, OS/CPU, timestamps, trace_id, raw_assertions, observed_effect_count, reviewer, status` 全部字段）。死循环脚本注入后由 OS watchdog/进程树 kill 在冻结的 watchdog 上限内终止，其它保护域崩溃数 = 0。
4. **可复现红绿与签署闭环**：新增对应守卫变异纳入官方 `run_red_green_gate.py`（需走独立变更流程，本草案不改该脚本），实跑 mutant `rc=101`（`test_failed`）→ 恢复 `rc=0`；归档环境/镜像 digest 与规范 oracle 版本；最后由人类架构委员会签署 ADR 决议。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 边界**：若 POC 证明纯 `std` 自研事件循环无法在不引入 JS 引擎的前提下满足顺序契约，不得通过降低验收阈值或把 Fixture 顺序自证为浏览器兼容来规避；未实现特性继续通过 `capabilities.rs` / `caps.rs` 标 `Unsupported` 并显式拒绝。沙箱或 watchdog 不可用返回 `SANDBOX_FAILURE`（`sandbox_admission.rs` 映射 `UnsupportedFeature`）或拒绝启动，绝不降级运行不可信脚本，也不自动切到 Chromium sidecar。
- **未决风险**：同源跨 Realm 同步互访与多 Agent 池并行模型的根本张力；Boa 等引擎 Host API 适配工作量与死循环抢占成本；HTML parser/JS/事件循环接口（`DD-005`/`DD-017`）未定对 P18/P19 的影响。
- **委员会处置选项**（三选一，须人类勾选/签署）：
  1. **冻结**：仅在上游 §13 必要证据（POC + 可复现红绿测试 + ADR 审批）全部满足且 P0 关联红测在 Linux 沙箱实跑通过后可选；**当前证据不满足**。
  2. **退回补证**：若评审认为本草案候选方案对比或判据仍需细化，退回补证并指定补证清单。
  3. **维持未冻结（基于当前证据的建议项）**：保留上游「未冻结」状态与本草案 `DRAFT_PENDING_SIGNATURE` 状态，允许按路线 A 继续非出关性质的受控子集开发，路线 B 待 owner 授权后再评。

## 6. 风险影响评估（六维）
- **兼容性**：单页 microtask 优先模型与上游同向，但跨 Realm 同 Agent 同步互访未建模；不支持特性必须显式 `UNSUPPORTED_FEATURE`。
- **安全性**：进程内值模型无 OS 隔离；宿主 CAS/页模型测试通过不等于 JS 死循环或跨 Realm 内存破坏可被阻止。
- **资源效率**：无真实事件循环吞吐、任务延迟或微任务队列积压测量；纯 `std` 池有线程/会话开销但无 `COMMAND_TIMEOUT_SECS` 真实执行层强制（`caps.rs` 自述该常量保留兼容）。
- **Playwright Bridge**：`locator.click`/`fill` 依赖事件循环顺序与 `Actionability` 重检；事件循环未冻结前 Bridge 语义不得宣称兼容。
- **测试覆盖**：Fixture 单测 + `C-1` 变异红绿已覆盖跨页序拒绝；缺 WPT 事件顺序对照、Boa POC 与真实沙箱 P0 红绿。
- **Agent 信任边界**：不可信网页脚本不能自报事件顺序或绕过队列直接写 DOM；Agent 不得把 Fixture 顺序证明外推为真实 Web 时序保证。

## 7. 治理边界声明与签署栏
本草案仅为证据包初稿：**不修改母 WBS（`docs/WBS_v1.0.md`）或任何上游 AC 验收门槛，不修改 `test_registry.json` 与任何 SEC 目录，不宣称 `release_gate` 可放行（当前无 `verified_execution.json`，`tests/scripts/release_gate.py` 实测 `rc=4`）**。是否冻结本 ADR 须由人类架构委员会在补齐上游必要证据后签署决定；本文件不得作为任何能力 `supported`、P0 红测通过或发布放行的依据。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、安全验收或生产可用证明。
