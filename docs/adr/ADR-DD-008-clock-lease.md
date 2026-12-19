---
document_id: ADR-DD-008
title: 跨宿主重启/迁移的截止期与租约时间模型
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-18
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-008 证据包草案（未签署）

## 1. 背景与拟决策内容
对应详细设计 §2/§6（时间模型）与 §10 边界声明（上游 AIPWE-DD-001 v1.1）：宿主 monotonic 截止期仅在同一 `boot_id`/clock domain 内可比；持久化时须附 `deadline_utc`、`received_at_utc`、剩余预算、`issuer_boot_id`，重启/迁移取保守最短剩余有效期，不允许墙钟回拨延长许可；租约通过单调递增 `lease_epoch` + `worker_generation` 做 fencing，过期租约不得产生新的网络写入。拟冻结该时间模型与保守恢复协议。

## 2. 证据链接（Fixture 层，已核实存在）
- 单调时钟 Fixture：`crates/aiweb-core/src/time.rs`（`MonotonicDeadline::expired`，boot_id 不匹配返回 `Err(Expired)`）；同文件单元测试 `reboot_not_comparable`（第 20 行）。
- 任务生命周期：`crates/aiweb-core/src/task.rs`（集成 `MonotonicDeadline`，lifecycle 与 effects_state 正交）。
- 租约/身份 Fixture：`crates/aiweb-core/src/security.rs`（`BoundChannel`、`Supervisor`，含 `lease_epoch`、`worker_generation`；文件头声明非 OS 安全边界、无 socket）。
- 宿主启动时钟拒绝测试：`crates/aiweb-core/tests/red_regressions.rs` 的 `red_dd_012_monotonic_clock_boot_id_blocks_reuse`（第 155 行：旧 boot_id 的 deadline 在新 boot_id 下被拒）；租约撤销测试同文件 `red_dd_003_revoked_lease_cannot_authorize_outbound`（第 50 行）。
- POC commit：`d68fcb6`（time.rs / task.rs Fixture 初版）、`c323b12`（对抗审计修复与回归）。

## 3. 红绿证据
`tests/results/red_green_matrix.json` 的 5 项变异为 A-1/A-2/A-3/A-4/B-1，**不含 ADR-DD-008 对应条目**；本 ADR 尚无变异红绿矩阵行。现有证据仅为上述 Fixture 层 boot 时钟拒绝测试（`red_dd_012_...`、`reboot_not_comparable`）与租约撤销回归，**未经变异门禁验证红绿**。
以下均尚无真实证据，待 P2 补充：跨宿主重启/迁移的 `deadline_utc` 保守恢复协议、Broker `lease_epoch` fencing 与旧 sandbox IPC 撤销协同、可信 UTC/墙钟回拨判定、真实持久化与外部网络写权限验证。

## 4. 风险影响评估
- **兼容性**：分区内单调时钟语义与现有 task/time Fixture 一致；跨主机迁移语义未定，冻结前需与 DD-027 对齐。
- **安全性**：boot_id 不匹配 fail-closed（Expired）、过期租约拒绝授权，降低跨重启复用与旧 Worker 写入风险；仅 Fixture 不变量，非安全认证。
- **资源效率**：纯状态比较，无显著开销；无真实负载/迁移实测。
- **Playwright Bridge**：不涉及浏览器桥接；尚无真实网络/沙箱进程时钟证据。
- **测试覆盖**：有 boot 时钟拒绝与租约撤销回归测试，但缺变异红绿、缺迁移/持久化/可信时间链路测试（待 P2）。
- **Agent 信任边界**：不同 boot_id 时间不可比，可信时间异常或跨主机无法安全推导时应终止任务/重新授权；不得用墙钟回拨延长许可。

## 5. 签署栏
架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、安全验收或生产可用证明。
