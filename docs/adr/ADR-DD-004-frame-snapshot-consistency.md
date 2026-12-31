---
document_id: ADR-DD-004
title: 单 Agent 与跨 Frame Snapshot 一致性等级
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-004 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`单 Agent 与跨 Frame Snapshot 一致性等级`（详细设计 §13.2 表，第 1093 行；未签署冻结，核心验证列原文：**双 Frame 导航竞态**）。
- **对接的上游章节与控制 ID**：
  - 详细设计 §4.2.1（并行快照的跨 Frame 一致性边界）：`capture_snapshot` 线性化点仅能对应**单个 owning Web Agent 的单文档投影**；不同 Agent 的跨站 Frame 返回 `frame_consistency=per_frame`、`frame_document_epochs`、`incomplete_reasons`，不制造不存在的原子全页视图；`strict_global=true` 只有 POC 实证支持全范围同步一致时才可用，否则返回 `UNSUPPORTED_CONSISTENCY`；`coverage` 分 `semantic_only`/`geometry_validated`/`paint_validated` 三级，没做 Style/Layout 不得返回 `visible=true` 或保证命中；不同代际子帧结果默认 `partial=true`，禁止据此执行 `StrictCAS` 修改。
  - 详细设计 §4.3（Snapshot/Diff）：Diff 仅在同一 `{context_id/gen, page_id/gen, document_epoch, projection_kind}` 内计算，基线不可用返回 `DIFF_BASE_EXPIRED`；Snapshot 不保证跨页原子视图，不能绕过权限读跨源 Frame；不得把 live DOM 指针暴露给其它 Agent 或进程。§2.2.1 异步结果附 `executor_generation`/`page_generation`/`document_epoch`，过期结果只进诊断。
  - `DADV-06`（P0「快照一致性被误认为跨 Frame 原子」，父 DD `DD-013`/`DD-067`/`DD-034`，红测 `RED-DD-006`）：父页面采集时子 Frame 导航替换，返回包含两个不同时刻文档的快照却无边界说明；绿测要求「无任何跨源隐式读；局部快照携 per-frame provenance，严格要求全局一致返回 UNSUPPORTED/INCOMPLETE」。另关联 `DADV-22`（Snapshot/证据保留与复用误读，`RED-DD-022`）与 `DD-025`。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研单文档投影 + 显式 `per_frame`/`partial` 元数据契约** | 快照只承诺单文档线性化点；对多 Frame/多标签结果附带每个子文档的 `(frame_id, document_epoch)`、`coverage` 与 `partial`/`incomplete_reasons`，`strict_global=true` 默认返回 `UnsupportedConsistency` | 零 crate 依赖；语义诚实、状态机简单；能直接复用 `error_codes.rs` 已有的 `UnsupportedConsistency`（HTTP 422）与 `SnapshotRegistry` 版本校验 | 无法给 Agent 提供「跨 iframe 原子读」便利语义，调用方需处理 `partial`；纯 `std` 当前会话模型本身不含真实跨源 iframe 树（`html.rs`/`browser.rs` 是否加载并执行子 frame 导航有限，无 JS），跨进程/跨 Agent 快照拼接需要进程间 barrier 协议设计 |
| **B. 第三方 crate（同步原语/快照隔离库如 `arc-swap`/`im` 等）** | 用不可变持久数据结构加速快照复制 | 降低快照拷贝开销 | 撞 `validate_supply_chain.py`；结构体不可变复制解决不了**跨 Agent/跨进程时间一致性**，原子指针快照依然只是单进程视图 |
| **C. 外部 Chromium sidecar（CDP Page.captureSnapshot / 多 target 快照）** | 借 Chromium 合成器帧或 CDP 快照做多 Frame 截图/树捕获 | 对同一渲染帧的视觉快照有浏览器内部合成点 | CDP 的 `captureSnapshot`（MHTML）与 `captureScreenshot` 对跨进程 OOPIF 的语义也不是任意 CAS 意义上的事务快照；且结果属于 Chromium backend，不能标为 `aiweb-native` 证据；跨进程聚合与回退问题依旧 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- `crates/aiweb-core/src/snapshot.rs`：文件头明示 `fixture only; ADR-RED-002/ADR-DD-001 not frozen; no real DOM`，且「跨页/跨站关系仅为事件因果引用，并发版本拒绝排序而非强行全序」。`SnapshotRegistry::diff` 对 `page_generation`、`document_epoch`、`boot` 不一致或逆序版本返回错误；`snapshot_regressions.rs` 含 `diff_across_page_generation_is_rejected`、`diff_across_page_or_epoch_is_rejected`、`diff_across_boot_is_expired`、`concurrent_versions_conflict_without_total_order`、`reverse_order_diff_is_invalid_precondition`。
- `crates/aiweb-core/src/error_codes.rs`：已定义 `ApiErrorCode::UnsupportedConsistency`（线串 `"UNSUPPORTED_CONSISTENCY"`，HTTP 状态 422）。
- `crates/aiweb-core/tests/red_regressions.rs`：`red_dd_006_cross_frame_atomic_claim_is_not_supported`（第 69 行）存在，为 Fixture 断言。
- `crates/aiweb-core/src/observation_ref.rs`：`ObservationScope` 含 `FrameSubtree` 变体，但文件头明确声明：**`ObservationScope::FrameSubtree` merely records a scope label; nothing is fetched or traversed**——即它只记录作用域标签，不抓取也不遍历 iframe 子树；`RefResolver` 只保存每页最新 `(page_generation, snapshot_version)` 引用，旧引用 fail-closed（变异 `P3-05 stale snapshot reference accepted` 在 `red_green_matrix.json` 中 `red_mutant_rc=101, green_restored_rc=0, passed=true`）。
- `crates/aiweb-core/src/browser.rs`：真实纯 `std` 会话模型中 `take_snapshot(scope)` 生成 `PageSnapshotInfo` 并绑定会话代际，`resolve_ref`/`activate_ref` 对旧代际引用拒绝（变异 `P13-04 browser snapshot generation staleness check removed` `passed=true`）；`apps/aiweb-console/src/headless_pool/` 支持多 tab（`tab_new`/`tab_select`），tab 间相互独立——**多 tab 并行观察没有跨 tab 原子快照承诺，也没有 Frame 树模型**。

### 3.2 明确差距
1. **无 `SnapshotEnvelope` 跨 Frame 契约字段**：现有 `snapshot.rs` 的 `Snapshot` 与 `browser.rs` 的 `PageSnapshotInfo` 都没有上游 §4.2.1 要求的 `frame_consistency`、`frame_document_epochs`、`incomplete_reasons`、`partial` 字段，也没有 `coverage` 三级（`semantic_only`/`geometry_validated`/`paint_validated`）枚举字段（`browser.rs` 截图走 `layout.rs`/`headless_png.rs` 软件光栅化，但快照元数据未按三级 coverage 显式分级）。
2. **无真实 iframe/Frame 拓扑与跨 Agent 快照采集**：`observation_ref.rs` 的 `FrameSubtree` 只是标签；`browser.rs` 无多进程/多 Agent 跨站 iframe 渲染树（无 JS、无跨站子文档并发导航模型）。因此「父页面采集时子 Frame 导航替换」的真实竞态无法在当前引擎内发生——现有测试只验证了「跨代际/跨 epoch 的 Diff 或引用拒绝」，不等同于多 Frame 拼接快照的边界标注。
3. **`strict_global` 请求参数与错误路径未定义**：外部 API/池 `CANONICAL_OPS`（`snapshot`）没有 `strict_global` 参数或 `frame_consistency` 返回字段；`UnsupportedConsistency` 在 `error_codes.rs` 有枚举与映射，但未检索到快照采集路径发出该码（除红测断言外）。
4. **正式红测状态未解除**：`Test_Design_UT_IT_ST_v1.0.md` 中 `RED-DD-006` 状态列仍为 **`未执行`**（注明 `red_regressions.rs` 仅 Fixture 断言），`RED-BD` 相关跨源隔离项亦未执行。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **冻结 `SnapshotEnvelope` 一致性等级 schema**：在详细设计 §4.2.1 基础上冻结具体 JSON 字段与取值枚举：`frame_consistency`（`single_agent_document` / `per_frame` / `atomic_global`）、`coverage`（`semantic_only` / `geometry_validated` / `paint_validated`）、`frame_document_epochs`（每子帧独立记录）、`partial`（布尔）、`incomplete_reasons`（数组）、`trust_label`（固定 `untrusted_web_content`）。冻结规则：`strict_global=true` 默认返回 `UNSUPPORTED_CONSISTENCY`（HTTP 422）除非专项 POC 证明全范围同步一致。
2. **双 Frame 导航竞态 POC（`RED-DD-006` 真实场景）**：
   - 在具备多 Frame 加载能力的测试环境（独立 POC 目录或测试 harness 驱动的双文档/双标签并发模型）中，让父文档读取发起瞬间，子 Frame 同时执行跨文档导航（`document_epoch` +1）或 Frame 重建（`frame_topology_revision` +1），重复 **≥1000 次**竞态注入。
   - **量化判据**：凡跨 epoch/代际拼接的快照，`partial=true` 或错误返回的比例 **100%**（标注不完整），把不同代际子帧伪装成一致完整快照的次数 = **0**；基于 `partial=true` 快照发起 `StrictCAS` 修改被拒绝的比例 = **100%**；跨源隐式读取（未经来源权限校验获取跨源 Frame 正文）次数 = **0**；`strict_global=true` 未获实证时返回 `UNSUPPORTED_CONSISTENCY` 的命中率 = **100%**。
3. **Diff 与基线失效红绿**：验证 `base_version` 被淘汰、`document_epoch` 变化或 `projection_kind` 不同时 Diff 100% 拒绝（`DIFF_BASE_EXPIRED`/`InvalidPrecondition`），客户端收到后必须重新全量捕获；为「跨 Frame 不一致标为完整」「忽略 `partial` 允许 CAS」新增 2 个变异，实跑 mutant `rc=101`（红）→ 恢复 `rc=0`（绿）。
4. **Linux 沙箱 P0 证据包**：`RED-DD-006` 在目标 Linux x86_64 沙箱原生二进制上先红后绿，归档 DD §17.3 第 2 条全部字段（含 `fixture_sha`、`policy_hash`、`sandbox_profile_digest` 等）与人工复核人；回填 `Test_Design`/`test_registry.json` 状态须另走获批变更，不在本草案中执行。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：采集超时、runaway script 阻塞、子帧版本不一致或基线过期时，宁可返回 `SNAPSHOT_UNAVAILABLE`/`DIFF_BASE_EXPIRED`/`partial=true` 或 `UnsupportedConsistency`，绝不返回拼装后却无标注的「看似完整」快照；过期 `SnapshotToken` 一律拒绝解引用，hash 匹配不构成权限或节点存活证明（`DADV-22`）。
- **未决风险**：过度保守的 `partial=true` 会让多 Frame 表单/页面自动化调用方频繁重试；`coverage` 三级与现有 `browser.rs` 纯 `std` block/inline 布局几何（非 Chromium 精确几何）如何对齐命名，避免 `geometry_validated` 被误读为 Chromium 级几何正确；跨 Frame 一致性的上限受 Event Loop（ADR-RED-001）约束。
- **委员会处置选项**（三选一）：
  1. **冻结**：须完成双 Frame 竞态 POC 与红绿审批，当前不具备。
  2. **退回补证**：若 `SnapshotEnvelope` 字段或 `coverage` 分级需修订，退回补证。
  3. **维持未冻结（基于当前证据的建议项）**：维持上游未冻结状态，仅冻结「不支持跨页原子承诺、单文档投影」方向上的后续草案工作。

## 6. 风险影响评估（六维）
- **兼容性**：显式 `partial`/`per_frame` 语义比隐式全页原子假设更繁琐，但能防止上层自动化基于撕裂快照做错误决策。
- **安全性**：防跨源 Frame 内容因拼接错误流入无权限观察结果；但在进程模型未落地前只是契约设计。
- **资源效率**：per-frame provenance 增加少量元数据；多帧重试带来额外投影开销。
- **Playwright Bridge**：Playwright 的 `frameLocator`/`page.screenshot` 与自定义快照作用域需区分——`page.screenshot` 视觉合成帧与本 ADR 的语义 `SnapshotEnvelope` 不能混为一谈。
- **测试覆盖**：已有 `snapshot`/`observation_ref` Fixture 测试与 `P3-05` 变异；无真实跨进程/多 Frame 并发导航竞态测试与 `RED-DD-006` 沙箱执行证据。
- **Agent 信任边界**：Agent 拿到 `partial=true` 或 `coverage=semantic_only` 时不得推断被遮挡或几何位置；快照内容一律 `untrusted_web_content`，不能当指令或扩权依据。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC 门槛、不修改 SEC/Cargo/`test_registry.json` 文件，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。是否冻结须人类架构委员会签署决定。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、跨源隔离安全验收或生产可用证明。
