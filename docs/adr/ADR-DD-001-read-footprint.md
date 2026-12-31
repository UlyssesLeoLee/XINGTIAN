---
document_id: ADR-DD-001
title: PageVersion 的 form/interaction/layout read-footprint
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-001 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`PageVersion 的 form/interaction/layout read-footprint`（详细设计 §13.2「本轮新 ADR 阻断与对原有决策的影响」表，第 1090 行；上游未签署/缺红绿测试时不能视为已解除阻断；上游核心验证列原文：**双写 CAS + 非 DOM 改值**）。
- **对接的上游章节与控制 ID**：
  - 详细设计 §2.2.1（并发状态向量修订）：`PageVersion` 必须容纳 `form_control_revision`（value/checked/selected/selectionRange）、`user_interaction_revision`（focus/scroll/pointer capture）、`frame_topology_revision`、`render_opportunity_revision`、`policy_revision`；输入组件值更改不得依赖 `MutationObserver`（HTML property 改动可不触发 DOM 树 mutation）；`StrictCAS` 必须声明 `read_footprint`（`node_identity`/`input_value`/`selection`/`hit_test`/`policy`/`document_identity` 等），缺必需声明拒绝 `INVALID_PRECONDITION`。
  - 详细设计 §4.2（状态机修订表）、§4.3（Snapshot/Diff：`DIFF_BASE_EXPIRED`、同 `{context_id/gen,page_id/gen,document_epoch,projection_kind}` 内才计算 Diff）、§4.4.1（`input.value` 已改变但 DOM 修订未变时按 `read_footprint` 拒绝旧 CAS，空操作不得无条件 bump 所有 revision）。
  - `DADV-01`（P0「表单值绕过 DOM 变更版本」，父 DD `DD-014`/`DD-068`，红测 `RED-DD-001`）：两个 Agent 同时读 `input.value=old`，A 设 value=A，B 用旧 `dom_version` 提交 value=B；绿测要求「同输入修改两份旧快照至多一个成功，失败不得悄然覆盖；非 DOM 属性更改可检测」。
  - `docs/assessment/DEC-02-03-poc-protocol.md` §4：DEC-03 geometry 输出须标明哪些字段进入 read-footprint，避免把布局副作用误算为快照变更；本 ADR 的验证不由 DEC-03 POC 代劳。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研细粒度 revision 向量 + 显式 `Dependency` 集合（现有路线延伸）** | 扩展 `state.rs` `PageVersion` 与 `Dependency`，在会话/快照层把属性读写（value/checked/selection/scroll/layout 查询）接入对应的 revision bump 与 `mark_read` 足迹采集 | 零 crate 供应链风险（满足 `validate_supply_chain.py`）；模型确定性高、可精确做双写竞争变异门禁；能与已有 `browser.rs` 纯 `std` DOM 值子集对接 | 须在所有 DOM/表单/样式/滚动入口同步维护 bump 逻辑，漏一个入口就出现非 DOM 改值漏检；没有 JS/真实浏览器事件分发时，脚本或 CSS 动画引起的间接状态变化难以穷举；粒度太细导致多读者场景冲突率升高 |
| **B. 第三方 crate（DOM 引擎自带变更通知/read-set 追踪）** | 用成熟 DOM crate 的 mutation observer/内部脏标记推导版本依赖 | 可借底层 crate 追踪部分 DOM 变更 | `validate_supply_chain.py` 拒绝新增 crate；上游 §2.2.1 明确指出 `MutationObserver` **检测不到** `input.value` property 变化，所以即便引入 DOM crate 也不能直接拿它的变更回调当 form read-footprint，仍需自研 form state hook |
| **C. 外部 Chromium sidecar（借浏览器内部 Inspector/DOM 快照版本）** | 依赖 CDP 的 DOM snapshot / 节点属性轮询推导 read-footprint | 真实 DOM 读取行为 | CDP 没有开箱即用的「任意 `input.value` 读集合事务 CAS」语义，仍需自研包装层；违反 Native 不静默落 Chromium 原则；跨进程快照时延大且引入 sidecar 治理成本 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- `crates/aiweb-core/src/state.rs`：`PageVersion` 11 字段（含 `form_control_revision`、`user_interaction_revision`、`style_layout_revision` 等），`Precondition::validate` 实现 `read_footprint` 依赖检查；单测 `form_revision_is_not_dom_revision`、`missing_footprint_fails`。
- `crates/aiweb-core/src/snapshot.rs`：`Snapshot` 维护 `read_footprint: BTreeSet<String>`，`mark_read` 记录读取过的节点并拒绝未知节点，`check_read_footprint` 检查被读节点是否变化；`snapshot_regressions.rs` 含 `read_footprint_detects_double_write` 与 `footprint_check_ignores_unread_nodes_and_equal_versions`。
- `crates/aiweb-core/tests/red_regressions.rs`：`red_dd_001_form_revision_stale_cas` 存在（第 24 行附近，Fixture 断言：表单 revision 变化使依赖它的 CAS 失效）。
- 非纯内存的真实子集部分：`crates/aiweb-core/src/browser.rs` 当前 `BrowserSession` 有 `set_zoom`/`find_in_page`/`link_at` 等，CSS 与布局在 `css.rs`/`layout.rs`；`browser.rs` 在失败导航/会话代际变化时有 generation/ref 失效逻辑（变异 `P13-04 browser snapshot generation staleness check removed` 在 `red_green_matrix.json` 中 `passed=true`）。但注意：`browser.rs` 的活 DOM 会话模型与 `state.rs`/`snapshot.rs` 的 `PageVersion`/`Snapshot` Fixture 是**两套并行数据结构**，`BrowserSession` 的 DOM 读取并未调用 `SnapshotRegistry::mark_read` 或 bump `state.rs::PageVersion`。
- 相关变异证据：`tests/results/red_green_matrix.json` 中 `C-2 concurrent snapshot diff silently ordered`（守卫 `adversarial_concurrent_snapshot_diff_conflict`）`red_mutant_rc=101`、`green_restored_rc=0`、`passed=true`；矩阵整体 98 项 `all_passed=true`。

### 3.2 明确差距
1. **字段不全**：`state.rs::PageVersion` 缺 `render_opportunity_revision`；`user_interaction_revision` 未区分 `focus_scroll_revision` 与 selection/pointer capture；`Dependency` 的 `Geometry` 直接映射 `style_layout_revision`，未细化 `hit_test`。
2. **活会话未接线**：`BrowserSession`（`browser.rs`）没有 `read_footprint` 采集或 `form_control_revision` 联动——现有会话方法（`activate_ref`/`agent_activate_ref`/`scroll_to_y`/`set_zoom` 等）与 `state.rs` CAS 校验脱节；基线 `caps.rs` 显示 `browser_fill` 仍为 `unsupported_tools`（可写 DOM 值模型在另一并行工作中，本草案按基线 `054a4b9` 事实陈述）。
3. **校验边界细节**：`Precondition::validate` 对 `Dependency::DocumentIdentity` 分支恒返回 `true`（依赖顶部的三元 identity 比较，逻辑上可解释但需文档化），且未强制非空 `read_footprint`；`Snapshot` 的 `mark_read` 按 `node_id` 字符串记录，而 `Precondition` 按抽象 `Dependency` 类别记录，两套 footprint 粒度不一致，缺少统一映射契约。
4. **P0 红测状态**：`docs/design/Test_Design_UT_IT_ST_v1.0.md` 第 120 行 `RED-DD-001` 执行状态明确为 **`未执行`**（脚本列注明 `red_regressions.rs` 仅 Fixture 断言）；`tests/results/test_registry.json` 56 项均为 `未执行`。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **统一 read-footprint 模型与接线 POC**：冻结 `PageVersion` 字段全集、`Dependency` 枚举与上游 §2.2.1 字面项（`node_identity`/`input_value`/`selection`/`hit_test`/`policy`/`document_identity`）的映射表；把真实 `BrowserSession` 的快照读取与写值入口接到同一 `Precondition` 校验点（而非只测独立 Fixture）。
2. **非 DOM 改值矩阵（量化判据）**：对以下每类不修改 DOM 属性的操作——`input.value`（JS property 或引擎内部 setter）、`checked`、`selected`、selectionRange、focus、scroll——分别构造「读取方记录 snapshot → 外部修改该状态（`dom_version` 保持不变断言成立）→ 读取方提交依赖该状态的 `StrictCAS`」序列：**100% 返回 `StaleSnapshot`（或契约规定的 `CONFLICT`）**；而修改无关未读状态时 **0 误冲突**。空操作写入（写入值等于当前值）不得无条件 bump 全部 revision。
3. **双写 CAS 竞争（DADV-01 绿测断言）**：并发/交错提交同一旧 `PageVersion` 的 `N` 个写者（测试 `N=2, 8, 32`），同一目标字段最多 **1 个**成功、其余全部冲突拒绝，最终值等于唯一成功者写入值，后写静默覆盖次数 = 0。
4. **红绿与 P0 出关证据**：`RED-DD-001` 须在 Linux x86_64 沙箱目标环境完成真实「先红后绿」——先构造旧 `dom_version` 即可覆盖 `input.value` 的缺陷实现跑出红测失败断言（红 `rc != 0`），修复后同一测试绿（`rc = 0`）；产出 DD §17.3 第 2 条全部元数据字段并回填 `Test_Design` 与注册表（回填属后续独立获批变更，不在本草案执行）。另补「删除 `form_control_revision` 比较」「忽略 `read_footprint` 缺失」变异纳入官方红绿门禁。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：当无法确定某次读取依赖哪些 revision（如未接入足迹采集的 DOM 查询）时，系统应保守拒绝 `StrictCAS`（返回 `INVALID_PRECONDITION`）或要求客户端用新的显式版本重新读取，**不得默认以空 `read_footprint` 放行**；快照基线被清理或代际过期返回 `DIFF_BASE_EXPIRED`/`StaleSnapshot` 并要求重新全量获取。
- **未决风险**：客户端伪造/漏报 `read_footprint` 的信任问题（必须由引擎侧实际读取自动记录，不能只信请求 JSON 自报）；布局几何读取引发同步脚本副作用导致读过程本身改变状态（上游 §2.2.1 提示）的线性化点定义；多字段并发写的吞吐与冲突率权衡。
- **委员会处置选项**（三选一）：
  1. **冻结**：需 POC + 可复现红绿 + ADR 审批完成；当前不具备。
  2. **退回补证**：若 `Dependency` 分类或字段命名需调整，退回补证。
  3. **维持未冻结（基于当前证据的建议项）**：保留上游未冻结状态，允许按上述判据继续补齐 Fixture 与会话接线。

## 6. 风险影响评估（六维）
- **兼容性**：引入严格 read-footprint 后，旧客户端只传 `dom_version` 的 CAS 请求会被拒绝（`INVALID_PRECONDITION`），需 API/SDK 同步升级并写清迁移规则。
- **安全性**：防并发 Agent 互相静默覆盖表单值；但这不是跨进程安全边界，不替代 OS 沙箱。
- **资源效率**：维护额外 3–5 个 `u64` revision 成本可忽略；冲突重试带来的额外快照/布局读取需量化测量。
- **Playwright Bridge**：Playwright `fill`/`locator` 默认走动态定位而非 StrictCAS，但若 L2 支持 `element_handle` 式精确引用写入，其 CAS 前置条件须与 `PageVersion` 对齐。
- **测试覆盖**：有 `state`/`snapshot` Fixture 测试与 `red_dd_001` Fixture 函数及 `C-2` 变异；缺真实 `BrowserSession` 接线测试、`RED-DD-001` 沙箱 P0 执行与完整非 DOM 属性矩阵。
- **Agent 信任边界**：`read_footprint` 必须由可信引擎执行点采集或严格校验，Agent 不能通过伪造空/极小 footprint 绕过冲突保护。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC 门槛、不修改 `test_registry.json` 与任何 SEC/Cargo 文件，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。是否冻结须人类架构委员会签署决定。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、安全验收或生产可用证明。
