---
document_id: ADR-DD-007
title: 多流事件 watermarks + barrier 恢复模式
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-18
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-007 证据包草案（未签署）

## 1. 背景与拟决策内容
对应详细设计 §8.5.1（上游 AIPWE-DD-001 v1.1）：单一 `stream_id + seq` 游标只能恢复一条流；N 条流订阅须采用不透明 `CursorEnvelope`（含 per-stream watermarks、barriers、policy_revision、signature 等）。拟冻结：以多流水位信封 + barrier 为恢复模式，恢复重放上界由发游标时的 barrier 限定，barrier 之后事件属于实时尾流而非回放积压；不承诺跨流全局线性化或跨 Page 原子快照。

## 2. 证据链接（Fixture 层，已核实存在）
- 游标 Fixture：`crates/aiweb-core/src/event_cursor.rs`（`CursorEnvelope`、`barriers`、`Subscription`，文件头声明 envelope-only、无跨流全局序）。
- 对抗回归：`crates/aiweb-core/tests/adversarial_regressions.rs` 中
  - `adversarial_resume_never_replays_post_barrier_events`（第 76 行：重放 seq 上界等于 barrier）
  - `adversarial_resume_rejects_cursor_without_barrier`（第 95 行：缺 barrier 则 fail closed）
- 多流专项回归：`crates/aiweb-core/tests/event_cursor_regressions.rs`，含 `red_dd_007_multi_stream_resume_watermarks`、`red_dd_007_old_cursor_gap_forces_scope_resync`、`red_dd_007_cross_tenant_cursor_is_unauthorized`、`red_dd_007_scope_and_policy_change_rejected`、`red_dd_007_notification_seq_is_not_processed_watermark`。
- POC commit：`d3d75ed`（WP-4.07 多流游标 barrier Fixture）、`c323b12`（对抗审计修复与回归）。
- 设计依据：详细设计 §8.5 / §8.5.1。

## 3. 红绿证据
`tests/results/red_green_matrix.json`：缺陷 `A-4 resume past barrier`，守卫测试 `adversarial_resume_never_replays_post_barrier_events`，`red_mutant_rc=101`、`green_restored_rc=0`、`red=true`、`green=true`、`passed=true`；`evidence/red_green_report_2026-12-18.md` 第 17 行 A-4 行 PASS；矩阵 `all_passed=true`。仅 Fixture 层变异红绿。

## 4. 风险影响评估
- **兼容性**：拒绝单流 `id` 隐式混用，要求显式 envelope；与旧单流客户端不兼容，需 SDK/OpenAPI 冻结时一并处理。
- **安全性**：游标绑定 tenant 与 scope/policy revision，跨租户游标返回 Unauthorized（见 `red_dd_007_cross_tenant_cursor_is_unauthorized`）；fail-closed，非安全认证。
- **资源效率**：per-stream 水位增加有限内存开销；无负载/规模实测。
- **Playwright Bridge**：通知到达不等于处理完成，客户端须真正处理后再推进水位；无真实 SSE 服务器或浏览器证据。
- **测试覆盖**：A-4 变异红绿 + 5 项多流专项回归；Gap/过期的安全侧为 Fixture，真实 SSE gap/replay/restart 待 P2。
- **Agent 信任边界**：不同流间不承诺全局一致，snapshot 不得伪装跨 Page 原子快照；Agent 只能推进已处理完成的流水位。

## 5. 签署栏
架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、安全验收或生产可用证明。
