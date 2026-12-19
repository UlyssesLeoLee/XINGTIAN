---
document_id: DEC-13-FREEZE-PACKAGE
title: DEC-13 副作用与授权 — 冻结包草案（未签署）
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-19
upstream:
  - AIPWE-BD-001 v1.1
  - AIPWE-DD-001 v1.1
---

# DEC-13 冻结包草案（未签署）

> 本文件为架构委员会评审准备的**草案**。上游状态为「拟冻结，需评审」（基本设计 §13 DEC-13 行，第 702 行；详细设计 §13 冻结表第 1070 行）。**本包未签署，不得据以宣称 DEC-13 已冻结。**

## 1. 拟冻结内容

对应上游 DD-022（BD-MOD-16，副作用分类与未知结果账本）、DD-050（BD-SEC-06，高风险动作审批）、DD-073（BD-DAT-05，逐动作 EffectRecord 账本），以及详细设计 §6.3.1 / §6.4 / §6.4.1：

1. **effects_state 与任务生命周期正交**：任务进入 `Succeeded/Failed/Cancelled` 等终止态**不得清除或掩盖** `uncertain` 外部效果；`uncertain → confirmed` 必须凭可信对账证明，禁止静默升级（FR-002/054/065，DD §6.4.1）。
2. **高风险动作需外部授权与动作绑定 token**：提交/支付/删除/上传等高风险动作须独立外部审批；许可（EffectPermit）与租户、worker 代际、lease 租约纪元、目标 origin、方法、nonce 绑定；过期租约、许可复用、目标漂移一律拒绝（DD §6.3.1、DD-050）。网页内容不可代办签发（DD §6.5）。
3. **uncertain 效果禁止盲重放**：崩溃/超时/连接丢失后无法证明未生效的效果保持 `uncertain`，**绝不自动重发**；对外 `retry_safe` 在 `effects_state=uncertain` 时强制为 false，即使业务已对账（对账只确认「发生了什么」，不等于可重放）。不承诺外部 exactly-once（DD §6.4，RED-DD-008）。

## 2. 证据链接（Fixture 层，已逐一核实存在）

以下均为受控 Fixture 源码内的不变量与测试，**不是**真实网络/沙箱证据：

- `crates/aiweb-core/src/effects.rs`：`EffectLedger`（第 28 行）；`dispatch_once`（第 73 行）在 `mark_disconnect`（第 85 行，置 `Uncertain`）后返回 `EffectUncertain` 拒绝再次派发；单测 `disconnect_no_replay`（第 133 行）、`idempotency_scope`（第 142 行）、`transport_not_business`（第 162 行）。
- `crates/aiweb-core/src/task.rs`：`EffectsState` 与 `TaskState` 独立建模（第 13/34 行）；`mark_effects`（第 139 行）要求 `trusted_proof` 才可 `Confirmed`；`final_status`（第 156 行）终止态不清除 uncertain 且 uncertain 时 `retry_safe=false`；`cancel_tree`（第 210 行）保留子任务 uncertain；单测 `cancel_keeps_uncertain_effect`（第 279 行）、`confirm_requires_trusted_proof`（第 291 行）。
- `crates/aiweb-core/src/security.rs`：**租约/许可模拟**（文件头明示「NOT an OS security boundary」「Broker NEVER opens a socket」）。`EffectPermit`（第 50 行）绑定 tenant/worker_generation/lease_epoch/origin/method/nonce；`Broker::approve_attempt`（第 69 行）拒绝过期租约（`StaleLease`）、许可复用（`EffectUncertain`）、目标漂移（`Unauthorized`）；单测 `stale_lease_rejected`（第 103 行）、`permit_reuse_rejected`（第 123 行）、`redirected_target_rejected`（第 145 行）。
- `crates/aiweb-core/src/action_status.rs`：**B-1 修复**位于 `from_effect`（第 90 行）内第 133–140 行——`effects_state == Uncertain` 时 `retry_safe` 强制 false，即使 `business_outcome=confirmed_by_trusted_reconciliation`。
- `crates/aiweb-core/tests/adversarial_regressions.rs`：`adversarial_uncertain_effect_never_retry_safe`（第 107 行，业务对账后 uncertain 仍不得 retry_safe）、`adversarial_http_200_is_not_business_success`（第 120 行）。
- `tests/results/red_green_matrix.json`：B-1 行（第 36–45 行）`defect="B-1 uncertain effect retry_safe when reconciled"`，守卫测试 `adversarial_uncertain_effect_never_retry_safe`，`red_mutant_rc=101`、`green_restored_rc=0`、`red=true`、`green=true`、`passed=true`；`all_passed=true`（第 57 行）。
- `evidence/red_green_report_2026-12-18.md`：第 16 行 B-1 变异行（rc=101 → rc=0，PASS）；§二（第 21–26 行）记录 B-1 完整红→绿循环。

补充相关回归（已核实存在）：`crates/aiweb-core/tests/red_regressions.rs` 的 `red_dd_003_revoked_lease_cannot_authorize_outbound`（第 50 行）、`red_dd_009_redirect_requires_new_target_approval`（第 98 行）、`red_bd_028_cancel_does_not_erase_uncertain_effect`（第 225 行）；`crates/aiweb-core/tests/r0_r1_regressions.rs` 的 `red_r1_task_state_orthogonal_to_effect_state`（第 24 行）、`red_r1_uncertain_effect_cannot_be_upgraded_without_proof`（第 51 行）、`red_r1_cancel_tree_preserves_child_uncertain_effects`（第 63 行）。

## 3. 证据缺口（如实声明）

上游 DEC-13 的冻结证据要求是「**攻击矩阵与超时 POST 故障实验**」（基本设计第 702 行；详细设计第 1070 行）。当前仓库：

- **无真实 HTTP 服务、无 OS 沙箱、无网络出口**。`security.rs` 的 Broker 是纯内存授权模拟，从不发出网络字节；`effects.rs` 的「断连/超时」是状态机注入，不是真实 socket 故障。
- **攻击矩阵未执行**：DD §17.2 的 DADV-02/08/09/20 等攻击复现（RED-DD-002/008/009/020）均为「未执行」；现有对抗回归仅覆盖 Fixture 不变量。
- **超时 POST 故障实验未执行**：IT-BD-002（DD §11.2，第 949 行）要求的「超时 POST 与已取消 Task 并存」实验状态为「未执行」。
- Fixture 的 `EffectPermit` 仅实现 DD §6.3.1 最小绑定集的子集：缺 `action_id` 指纹、`expiry`、`payload_digest`、`allowed_redirect_policy`、`credentials_scope` 等字段；「动作绑定 token」的完整语义尚未落地。

**结论：以上缺口待 P2 在真实环境（真实 HTTP 服务 + Linux 沙箱）补充；本包不足以支撑立即冻结。** 本包只可用于评审「拟冻结的语义契约」，不构成冻结所需的攻击/故障实验证据。

## 4. 六维风险影响评估

- **兼容性**：effects_state 正交与 retry_safe 收紧为字段级契约（另见 `docs/adr/ADR-DD-006-action-status.md` 草案）；当前无线上客户端，向后兼容风险低；正式冻结前仍需 OpenAPI/SDK 兼容 ADR。
- **安全性**：阻止 uncertain 盲重放与许可复用/租约过期越权，方向正确；但全部为进程内模拟，**不是安全认证**，真实沙箱/SSRF/重定向攻击面未验证。
- **资源效率**：账本与许可校验为纯内存数据结构，无实测开销数据；无性能结论。
- **Playwright Bridge**：不涉及真实浏览器桥接；「传输观察 ≠ 业务成功」约束适用于未来 Bridge 动作提交，尚无浏览器证据。
- **测试覆盖**：B-1 变异红绿通过 + 8 项对抗回归 + R0/R1 与红测回归，覆盖限于 Fixture；攻击矩阵、超时 POST 实验、崩溃恢复持久化（DD-073 账本落盘）均未覆盖，待 P2。
- **Agent 信任边界**：Agent 不得凭幂等键或业务对账自行断言外部只执行一次；高风险动作审批必须由外部主体签发，网页内容（untrusted_web_content）不可代办；该边界的强制执行依赖尚不存在的真实 Broker/沙箱。

## 5. 签署栏

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称 DEC-13 已冻结。** 本包不构成浏览器兼容、安全验收、攻击矩阵或故障实验证据，亦不构成生产可用证明。