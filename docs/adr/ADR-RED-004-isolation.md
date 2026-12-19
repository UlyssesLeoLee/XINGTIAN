---
document_id: ADR-RED-004
title: 客户端身份绑定、Site Lock/响应隔离、跨租户资源复用准则
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-18
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-RED-004 证据包草案（未签署）

## 1. 背景与拟决策内容
对应详细设计 §13 的 `ADR-RED-004`（上游 AIPWE-DD-001 v1.1 / AIPWE-BD-001 v1.1）：客户端身份必须绑定到 (tenant, site/origin, context_generation, policy_revision)；Context teardown 撤销租约与密钥/存储句柄，跨源响应按来源隔离；脏 Context 在进程未退出、密钥未清或隔离未知时不得进入跨租户复用池。拟冻结身份绑定、Site Lock/响应隔离与跨租户资源复用准则。详细设计中该 ADR 状态仍为「未冻结」，本包不改变该状态。

## 2. 证据链接（Fixture 层，已核实存在）
- 身份/Context Fixture：`crates/aiweb-core/src/context.rs`（`ContextRegistry`、`ContextGeneration`，文件头声明逻辑隔离边界、无 OS 沙箱/网络/持久化/进程复用）。
- 存储隔离键 Fixture：`crates/aiweb-core/src/storage_key.rs`（`PartitionKey`/`PartitionHandle`/`StorageRegistry`，key 含 tenant/site/generation/revision；文件头声明非浏览器兼容、非安全边界）。
- 身份绑定 Fixture：`crates/aiweb-core/src/security.rs`（`Principal`、`BoundChannel`）。
- 对抗回归：`crates/aiweb-core/tests/adversarial_regressions.rs` 中
  - `adversarial_scoped_drop_does_not_cross_tenants`（第 17 行：作用域销毁不跨租户）
  - `adversarial_scoped_drop_rejects_stale_handle`（第 35 行）、`adversarial_context_rejects_empty_identity`（第 46 行）、`adversarial_unauthorized_maps_to_permission_denied`（第 62 行）
- 专项回归：`crates/aiweb-core/tests/context_regressions.rs`（`cross_tenant_context_handle_is_rejected`、`one_thousand_context_lifetimes_leave_no_residue` 等）、`crates/aiweb-core/tests/storage_key_regressions.rs`（`cross_tenant_read_rejected`、`cross_site_isolation`、`stale_context_generation_cannot_read`、`destroyed_partition_leaves_zero_residual` 等）。
- POC commit：`261f2d5`（WP-3.01 Context 隔离）、`1bd97b8`（WP-3.09 分区存储键）、`c323b12`（对抗审计 4 缺陷修复 + 7 回归）。

## 3. 红绿证据
`tests/results/red_green_matrix.json`：
- `A-1 cross-tenant drop` → `adversarial_scoped_drop_does_not_cross_tenants`，`red_mutant_rc=101` / `green_restored_rc=0`，`passed=true`；
- `A-2 empty context identity` → `adversarial_context_rejects_empty_identity`，`passed=true`；
- `A-3 Unauthorized -> 401` → `adversarial_unauthorized_maps_to_permission_denied`，`passed=true`。
三项均 `red=true, green=true`，矩阵 `all_passed=true`；见 `evidence/red_green_report_2026-12-18.md` 第 13–15 行。仅 Fixture 层变异红绿。

## 4. 风险影响评估
- **兼容性**：身份/句柄按 tenant+site+代际+revision 绑定，跨句柄需重新鉴权；与旧自由句柄语义不兼容，需 API 冻结时明确。
- **安全性**：跨租户读/销毁、陈旧代际、空身份均 fail-closed（Unauthorized/StaleSnapshot/InvalidPrecondition）；仅为在进程 Fixture 不变量，不构成 OS 沙箱或安全认证。
- **资源效率**：partition key 增加少量状态开销；`one_thousand_context_lifetimes_leave_no_residue` 覆盖生命周期残留检查，无真实资源计量。
- **Playwright Bridge**：Site Lock/跨源响应隔离仅建模为逻辑键；无真实浏览器、网络代理或跨源响应证据（待 P2）。
- **测试覆盖**：A-1/A-2/A-3 变异红绿 + Context/存储键专项回归；缺真实 origin/代理重定向、Cookie/Cache 清除残留检测（待 P2）。
- **Agent 信任边界**：句柄只在对应租户、Scope 与代际下可解引用；Context teardown 后旧句柄一律拒绝，隔离未知时不得复用，Agent 不得跨租户持有引用。

## 5. 签署栏
架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、安全验收或生产可用证明。
