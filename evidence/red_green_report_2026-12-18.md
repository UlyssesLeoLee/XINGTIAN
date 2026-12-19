# AIPWE 红绿测试报告 — 2026-12-18

## 目标
验证两类红绿能力：
1. **回归有效性**：对抗审核修复的回归测试是否真的能捕获对应缺陷（而非假通过）。
2. **完整红→绿循环**：能否先以红测暴露一个新缺陷，再修复转绿。

## 一、变异测试（回归有效性门禁）
工具：`tests/scripts/run_red_green_gate.py`，在**隔离 worktree** 中逐个撤销修复（期望测试变红 rc≠0），恢复修复（期望变绿 rc=0），不污染主工作区。机器可读矩阵：`tests/results/red_green_matrix.json`。

| 缺陷 | 守卫测试 | 撤销修复(红) | 恢复修复(绿) | 结论 |
|---|---|---|---|---|
| A-1 跨租户销毁 | `adversarial_scoped_drop_does_not_cross_tenants` | rc=101 | rc=0 | PASS |
| A-2 空 Context 身份 | `adversarial_context_rejects_empty_identity` | rc=101 | rc=0 | PASS |
| A-3 Unauthorized→401 | `adversarial_unauthorized_maps_to_permission_denied` | rc=101 | rc=0 | PASS |
| B-1 uncertain 可重试 | `adversarial_uncertain_effect_never_retry_safe` | rc=101 | rc=0 | PASS |
| A-4 越过 barrier 重放 | `adversarial_resume_never_replays_post_barrier_events` | rc=101 | rc=0 | PASS |

5/5 变异全部红→绿成功，无空守卫（vacuous test）。

## 二、新缺陷的完整红→绿循环
- **发现**：`effects.rs::reconcile_business` 允许从 `Uncertain` 状态确认业务；但 `action_status.rs::from_effect` 此时输出 `effects_state=uncertain, retry_safe=true`。
- **矛盾**：不确定传输效果 + 可重试 = 自相矛盾，客户端可能自动重放一个结果未知的外部效果，违反 DD §6.4.1「uncertain 不得盲重放」与 RED-DD-008。
- **RED**：先写测试 `uncertain_effect_never_retry_safe_even_when_reconciled`，运行得 rc=101（失败），输出 `state=Uncertain business=Confirmed effects_state=Uncertain retry_safe=true`。
- **GREEN**：修复 `from_effect`，当 `effects_state == Uncertain` 时 `retry_safe` 强制为 false（即使业务已对账）；运行得 rc=0。业务对账只确认「发生了什么」，不等于效果可重放。
- **固化**：测试并入 `adversarial_regressions.rs`，并加入变异门禁（上表 B-1）。

## 修复后验证
- `cargo test --workspace --all-targets`：**100 passed / 0 failed**（51 单测 + 8 对抗回归 + 5+6+5+6+14 既有集成/红测），2 项 fixture 压力测试按设计 ignored。
- `cargo clippy --workspace --all-targets -- -D warnings`：零告警。
- `cargo fmt --all`、追踪矩阵、WBS 校验：通过。
- `run_all.sh` 端到端通过；`release_gate.py` 仍 BLOCKED（正确失败关闭）。

## 边界声明
本红绿测试仅针对受控 Fixture 源码的不变量，不构成浏览器兼容、安全认证、WPT 合规或生产放行。`verified_execution.json` 不存在，DEC/ADR 未签署，56 项群组计划测试仍为"未执行"。
