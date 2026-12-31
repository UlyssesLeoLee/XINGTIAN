---
document_id: ADR-RED-002
title: 状态向量、STRICT_CAS / DYNAMIC_LOCATOR 的前置条件和重试边界
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-RED-002 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`状态向量、STRICT_CAS / DYNAMIC_LOCATOR 的前置条件和重试边界`（详细设计 §13 ADR 冻结表、基本设计 §21 阻断清单，状态**未冻结**；基本设计 §21 归属「R2 多 Agent/Bridge」）。
- **上游必要证据/冻结标准**：`POC+可复现红绿测试+ADR审批`。
- **对接的上游章节与对抗发现**：
  - 基本设计 §18 `ADV-02`（P0：仅 CSS/scroll/focus 变化而 `dom_version` 未变，旧截图坐标仍被点击）、`ADV-03`（P0：SPA 重渲染表单使固定 element ID 失效，误把 Locator 与 CAS 快照引用当成同一对象）。
  - 详细设计 §2.2 与 §2.2.1（并发状态向量修订）：`PageVersion` 须含 `form_control_revision`、`user_interaction_revision`、`frame_topology_revision`、`render_opportunity_revision`、`policy_revision` 等；Clock、ID、序列化与整数溢出策略须在 `ADR-RED-002` 锁定（§2.2 注记，第 189 行）；`SnapshotToken` 的 `expiry_monotonic_ns` 不得跨主机比较，须配 `expires_at_utc` 与 `issuer_epoch`。
  - 详细设计 §4.2（页面状态机与代际规则表）、§4.4（两种 Action 模式）、§4.4.1（`Precondition`/`DispatchBarrier` 原子提交点：`NotStarted` 才可换目标重解析，`EventDispatchStarted` 后绝不自动重发）、§4.5（冲突窗口与锁顺序：持 host DB 事务锁时不得等待 JS 事件循环或网络回包）、§4.6（5 读/2 写参考场景）。
  - 详细设计 §8.3/§8.4.1 错误码：缺 CAS read-footprint 返回 `INVALID_PRECONDITION`，版本不符 `STALE_SNAPSHOT/CONFLICT`；`DD-020`/`DD-025`/`DD-026`/`DD-069`。
  - 关联 P0 红测：`RED-BD-020`（CSS/动画/focus/overlay 后旧坐标与 locator）、`RED-BD-021`（React/Vue 重渲染替换按钮时只能在首次派发前重定位）。

## 2. 候选技术方案对照

| 路线 / 子方案 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研状态向量 + 双模式仲裁子集** | 沿用 `state.rs`/`snapshot.rs`/`locator.rs` 值模型扩展 revision 字段，基于显式 `read_footprint` 做提交点比较；Locator 只在 `NotStarted` 前重解析 | 零供应链扩张，完全兼容 `validate_supply_chain.py` 的 5 包零依赖红线；确定性可重放、变异门禁易构造；适合纯 `std` 无 JS 子集主线 | 没有真实 DOM/JS/完整布局时，`hit_test`/`stable`/`receivesEvents` 无法按浏览器语义求值；`locator.rs` 目前仅精确 `role/name/node_id` 匹配，CSS/ARIA 语义覆盖有限；真实脚本重入与 MutationObserver 期间的 CAS 线性化点需要未来事件循环支撑（依赖 ADR-RED-001） |
| **B. 第三方 crate（DOM/HTML 树或选择器库 + 自研版本向量）** | 引入 `html5ever`/`selectors`/`scraper` 等解析/选择器 crate 提供真实选择器匹配，状态向量与 CAS 自研 | 选择器与 DOM 解析覆盖率提升；可加速与真实 DOM 的对接 | 撞 `validate_supply_chain.py` 零 `source` / 5 包硬约束；需离线 vendor、SBOM 与许可证闭包审查；上游 DEC-03 要求 HTML parser/CSS/Layout 在独立实验目录先做 POC（`DEC-02-03-poc-protocol.md` §3），不允许未经 POC 直接入交付依赖 |
| **C. 外部 Chromium sidecar（借用 Playwright locator/CAS）** | 用外部 Chromium + Playwright Locator 自动等待替代自研前置条件与重试语义 | 直接获得成熟 actionability 行为 | `StrictCAS` 是上游为 AI 多写者定义的显式 `read_footprint` 契约，不是 Playwright 原生概念，仍需自研仲裁层；`ports.rs` `PagePort` 接口过窄、`TabEntry` 紧耦合 `BrowserSession`；违反 `aiweb-native` 不静默落到 Chromium 的边界（DD §2 / §17.3） |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- `crates/aiweb-core/src/state.rs`：`PageVersion` 现有 11 个 `u64` 字段（含 `form_control_revision`、`user_interaction_revision`、`style_layout_revision`、`frame_topology_revision`、`policy_revision`、`projection_revision` 等）；`Dependency` 枚举 8 项（`DocumentIdentity`/`DomTree`/`FormValue`/`UserInteraction`/`Geometry`/`FrameTopology`/`Policy`/`Projection`）；`Precondition::validate` 先比 `context_generation`/`page_generation`/`document_epoch`，再检查 `required` 项均在 `read_footprint` 中（缺失返回 `InvalidPrecondition`），最后逐项比对 `read_footprint` 对应 revision（不等返回 `StaleSnapshot`）。单测 `form_revision_is_not_dom_revision`、`missing_footprint_fails`。
- `crates/aiweb-core/src/snapshot.rs` 与 `snapshot_regressions.rs`：`SnapshotRegistry`（`capture`/`mark_read`/`diff`/`check_read_footprint`）记录实际读取足迹，`read_footprint_detects_double_write`、`concurrent_versions_conflict_without_total_order`、`diff_across_boot_is_expired` 等测试存在；`error_codes.rs` 已定义 `InvalidPrecondition`（HTTP 400）、`StaleSnapshot`/`Conflict`（HTTP 409）。
- `crates/aiweb-core/src/locator.rs`：`FixtureTree`（`BTreeMap<String, FixtureNode>`，单调 `generation`）、`resolve`（按精确 `role`/`name`/`node_id` 扫描，0 个或多于 1 个匹配均返回 `InvalidLocator`）、`use_locator`（`tree_generation` 不符返回 `StaleSnapshot`）、`Arbitrator`（`write` 严格 CAS + 幂等键注册表 + `dispatch_count` 计数）。`locator_regressions.rs` 含 `zero_match_rejected`、`ambiguous_multi_match_rejected`、`stale_resolved_locator_after_mutation`、`concurrent_double_write_single_winner`、`removed_node_fails_closed_and_no_dispatch_on_reject`；`red_regressions.rs` 含 `red_dd_007_dynamic_locator_replacement_and_uniqueness`、`red_dd_010_five_readers_two_writers_conflict_free`。
- `crates/aiweb-core/src/observation_ref.rs`：`RefResolver` 仅对最新 `(page_generation, snapshot_version)` 解析临时引用，陈旧引用 fail-closed（`P3-05 stale snapshot reference accepted` 变异红绿通过）。
- 真实 HTTP 层（非纯内存 fixture）：`crates/aiweb-core/src/http_client.rs` `HttpFetcher` 是真实明文 TCP HTTP/1.1 客户端（仅默认 `EgressPolicy::LoopbackOnly` 回环 + `file://`），与 `locator.rs` 的 CAS 写仲裁**尚未接线**——浏览器池 `click` 是 DOM/会话内操作，`StrictCAS` 仅在 Fixture 层独立验证。
- 变异门禁：`tests/results/red_green_matrix.json`（98 项 `all_passed=true`）中 `C-2 concurrent snapshot diff silently ordered`（`adversarial_concurrent_snapshot_diff_conflict`）、`C-3 stale locator reused after mutation`（`adversarial_stale_locator_rejected_after_mutation`）、`P3-05 stale snapshot reference accepted`（`red_p3_05_stale_snapshot_ref_rejected`）均 `red_mutant_rc=101, green_restored_rc=0, passed=true`。

### 3.2 明确差距
1. **字段缺口**：`state.rs` `PageVersion` 无 `render_opportunity_revision`（§2.2.1 要求），也无单独的 `focus_scroll_revision`（focus/scroll 合并在 `user_interaction_revision`）；`state.rs` 的 `Dependency::Geometry` 复用 `style_layout_revision`，与 `hit_test`、字体/动画异步重算细粒度有差距。
2. **`Precondition::validate` 细节差距**：当 `required` 为空时未强制拒绝空 `read_footprint`；`validate` 只检查「required ⊆ 声明的 read_footprint」，而上游 §2.2.1 要求「没有声明必需项的请求拒绝 `INVALID_PRECONDITION`，不能以默认零向量把遗漏视为未变化」——调用方传入的 `required` 集合本身的可信度与完整性尚依赖调用约定，未与真实 Snapshot 采集端强绑定。
3. **无真实 DOM/Actionability/hit-test 提交点**：`locator.rs` 无 `DispatchBarrier`（`NotStarted`/`EventDispatchStarted`/`NetworkEffectsPossible`）状态字段，重试边界靠 `write` 不自动重试隐式体现；`docs/design/SEC_Negative_Catalog_v1.0.md` 第 61 行亦如实标注「真实 hit-test/actionability（可见/稳定/可点击）与 React/Vue 重渲染替换（`RED-BD-021` 仍为设计计划）；无真实 DOM，ADR-RED-002 未冻结」。`caps.rs` 目前把 `browser_fill`/`browser_type` 列为 `unsupported_tools`（基线无可写表单值模型）。
4. **时钟/序列化/整数溢出未按 §2.2 锁定**：`PageVersion` 各字段为 `u64`（`locator.rs` 对 generation 溢出 fail-closed 有单测 `generation_exhaustion_fails_closed`），但 `VersionVector` 与 `BootStamp` 跨主机持久化/序列化契约未形成 ADR 决议。
5. **正式红测未执行**：`RED-BD-020`（`待实现`/`未执行`）、`RED-BD-021`（`待实现`/`未执行`）；`tests/results/test_registry.json` 56 项仍全为 `未执行`。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **状态向量完备性与非空足迹 POC**：补齐 `render_opportunity_revision` 与明确的 focus/scroll 失效映射，并冻结 `PageVersion` 字段清单与版本兼容规则。量化判据：对上游 §4.2 表格全部 11 类状态变化逐类构造「仅该项变化、其余不变」的用例，依赖该项的旧 `StrictCAS` 100% 拒绝（`STALE_SNAPSHOT`），不依赖该项的 `StrictCAS` 不误拒（空操作不 bump 所有 revision）；缺必需 `read_footprint` 的请求 100% 返回 `INVALID_PRECONDITION`（测试断言错误码精确相等，HTTP 映射 400）。
2. **双模式原子提交点与重试边界 POC**：实现可审计的 `DispatchBarrier` 状态记录（`locator_retries`、`actionability_reason`、`dispatch_started` 对齐 §9.3）；`5 读 / 2 写` 竞争场景下同一 `expected_version` 写操作**恰好 1 个成功**、其余返回 `CONFLICT`/`STALE_SNAPSHOT`；进入 `EventDispatchStarted` 后注入 Node detached、超时、断连，重复事件派发次数 = 0（用外部受控计数器/服务端实际请求数核验，DD §17.3）。
3. **真实回环页面 POC（对齐 `RED-BD-020`/`021`）**：在回环 HTTP fixture（可复用 `HttpFetcher` + `BrowserSession` 或独立测试服务器）上验证纯 CSS/scroll/focus/动画变化后旧坐标/旧几何依赖被拒绝；对 React/Vue 风格的 DOM 重渲染替换，重定位仅发生在首次副作用前。涉及完整 Playwright actionability 的部分在 JS/布局能力未具备时必须返回 `UNSUPPORTED_FEATURE`，不得以 DOM 存在冒充 `visible=true`（§5.7）。
4. **正式 P0 红绿与环境证据**：`ADV-02`/`RED-BD-020`、`ADV-03`/`RED-BD-021` 及关联 `RED-DD` 在 Linux x86_64 沙箱目标环境产出 DD §17.3 第 2 条全部字段；变异测试补充覆盖「漏检 `form_control_revision`」「空 read_footprint 放行」「`EventDispatchStarted` 后重发」三个方向的红转绿日志；归档 commit SHA 与 fixture hash。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：前置条件不完整、快照过期、目标不唯一或 actionability 依赖的布局能力未实现时一律 fail-closed（拒绝或显式 `UNSUPPORTED_FEATURE`），绝不退化为「取第一个匹配节点点击」或自动覆盖写入；乐观并发失败时由客户端显式重读快照发起新请求（§4.6），服务端不代替调用方合并写意图。
- **未决风险**：细粒度 revision 过多会引发虚假冲突（§4.4.1 第 4 条）降低多 Agent 吞吐，过少则漏检非 DOM 状态变化；`read_footprint` 由客户端声明还是由引擎根据实际读取自动生成仍需定夺；跨 Frame/跨页 CAS 一致性（衔接 ADR-DD-004）。
- **委员会处置选项**（三选一）：
  1. **冻结**：需 POC、可复现红绿与审批齐备，当前不具备。
  2. **退回补证**：若需调整 `PageVersion` 字段子集或 `Precondition` 默认拒绝规则，退回补证后重报。
  3. **维持未冻结（基于当前证据的建议项）**：保持上游 `未冻结`，本草案 `DRAFT_PENDING_SIGNATURE` 仅作为后续 POC 需求输入。

## 6. 风险影响评估（六维）
- **兼容性**：`StrictCAS` 与 `DYNAMIC_LOCATOR` 双模式显式区分对调用方比「智能重试」更严格，但能避免静默覆盖；OpenAPI/SDK 冻结时需明确错误码与重试责任。
- **安全性**：防陈旧坐标点击、防多 Agent 后写覆盖；但在真实沙箱与网络出口缺失时只是状态机防护。
- **资源效率**：read-footprint 校验为常数级字段比较，成本极低；细粒度冲突率随并发上升，需 P95/P99 冲突率实测。
- **Playwright Bridge**：Playwright `locator` 默认接近 DynamicLocator，而本契约一旦进入事件派发即禁止自动重试，与官方 Locator 的部分重试直觉需在支持矩阵中显式声明差异。
- **测试覆盖**：已有 `state`/`snapshot`/`locator`/`observation_ref` Fixture 回归与 `C-2`/`C-3`/`P3-05` 变异红绿；缺真实布局、缺滚动/动画变更与 SPA 重渲染 P0 实测。
- **Agent 信任边界**：客户端声明的 `read_footprint` 不能作为规避冲突的借口，引擎须独立校验实际依赖；Agent 不得在超时或 `CONFLICT` 后自行假定未生效并盲重发非幂等动作。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC 门槛、不修改任何测试注册或校验器，不宣称 `release_gate` 可放行（当前实测 `rc=4`，无正式 `verified_execution.json`）**。本 ADR 是否冻结、以何种字段集冻结，须由人类架构委员会签署决定。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、安全验收或生产可用证明。
