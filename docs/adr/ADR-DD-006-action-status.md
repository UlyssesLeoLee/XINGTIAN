---
document_id: ADR-DD-006
title: 传输与业务效果分离的 ActionStatus schema
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-18
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-006 证据包草案（未签署）

## 1. 背景与拟决策内容
对应详细设计 §8.4 / §8.4.1（上游 AIPWE-DD-001 v1.1）：HTTP 200 仅是传输观察证据，不等于业务成功；`dispatch_state`、`transport_observation`、`business_outcome` 三个字段彼此正交，对外 `retry_safe` 在效果不确定时必须为 false，`confirmation_level` 仅作观察等级。拟冻结的是该 ActionStatus 字段契约及其不变量；不宣称存在真实 HTTP 服务或已达成浏览器/安全验收。

## 2. 证据链接（Fixture 层，已核实存在）
- 契约 Fixture：`crates/aiweb-core/src/action_status.rs`（`ActionStatus` / `WireEffectsState`，文件头标注 ADR-DD-006）。
- 效果账本：`crates/aiweb-core/src/effects.rs`（`EffectLedger`、`BusinessOutcome`）。
- 对抗回归：`crates/aiweb-core/tests/adversarial_regressions.rs` 中
  - `adversarial_uncertain_effect_never_retry_safe`（第 107 行：业务对账后 uncertain 仍不得 retry_safe）
  - `adversarial_http_200_is_not_business_success`（第 120 行：HTTP 200 不推断业务成功）
- POC commit：`cd7af00`（B-1 修复 + 变异门禁）、`d68fcb6`（action_status Fixture 初版）。
- 报告：`evidence/red_green_report_2026-12-18.md` 第 16 行 B-1 行（新建缺陷完整红→绿循环）。

## 3. 红绿证据
`tests/results/red_green_matrix.json`：缺陷 `B-1 uncertain effect retry_safe when reconciled`，守卫测试 `adversarial_uncertain_effect_never_retry_safe`，`red_mutant_rc=101`、`green_restored_rc=0`、`red=true`、`green=true`、`passed=true`；矩阵 `all_passed=true`。变异在隔离 worktree 完成，仅针对受控 Fixture 不变量。

## 4. 风险影响评估
- **兼容性**：v1.1 以结构化字段新增、保留旧 `status` 并标注弃用计划；OpenAPI/SDK 类型冻结前仍需正式向后兼容 ADR，当前无线上客户端。
- **安全性**：阻止客户端对不确定外部效果自动重放，降低重复副作用风险；但为 Fixture 不变量，非安全认证。
- **资源效率**：纯字段建模，不引入运行时开销；无性能实测。
- **Playwright Bridge**：不涉及真实浏览器桥接；HTTP 200 非业务成功的约束适用于未来 Bridge，尚无浏览器证据。
- **测试覆盖**：B-1 变异红绿通过 + HTTP 200 对抗回归；覆盖限于 Fixture，缺真实网络/服务端对账测试（待 P2）。
- **Agent 信任边界**：业务对账仅确认「发生了什么」，不得视为效果可重放；Agent 不得凭幂等键自行断言外部站点只执行一次。

## 5. 签署栏
架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、安全验收或生产可用证明。
