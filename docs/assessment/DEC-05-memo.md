---
document_id: DEC-05-MEMO
title: DEC-05 API 传输 — 评估备忘录（仅规划，决策未冻结）
status: PLANNING_ONLY_DEC_NOT_FROZEN
date: 2026-12-19
upstream:
  - AIPWE-BD-001 v1.1
  - AIPWE-DD-001 v1.1
---

# DEC-05 评估备忘录（仅规划，未冻结）

> 本备忘录仅为后续负载实测做规划准备，**不是 ADR，不构成冻结**。DEC-05 上游状态保持「暂定」。

## 1. 现状

- 上游基本设计 §13 DEC-05 行（第 694 行）：「R0-R2 采用 HTTP/JSON + SSE（**待负载实测**）；Rust SDK 同语义」，冻结证据要求「接口延迟/背压/流恢复」，当前状态「**暂定**」。
- 详细设计已给出候选契约：§8.2 HTTP 端点、§8.4/§8.4.1 ActionStatus、§8.5/§8.5.1 SSE 恢复与多流 Barrier 协议、§8.6 错误码 HTTP 语义映射（明示「HTTP 映射为设计提案」，第 829 行）。
- **当前 crate 无真实 HTTP/SSE 服务**：`aiweb-core` 全部为进程内受控 Fixture，只有 wire 契约的类型与 JSON 投影，不监听端口、不建立连接。

## 2. 已有证据（Fixture 层，已逐一核实存在）

- `crates/aiweb-core/src/error_codes.rs`：HTTP 语义映射**提案**。文件头第 2 行明示「HTTP mapping is a design proposal, not a live server; **no sockets**」；`http_status`（第 90 行）、`retry_policy`（第 117 行，conflict=重读重规划 / uncertain=对账 / capacity=Retry-After）、`from_engine_error`（第 147 行）；单测 `http_status_follows_design_table`（第 175 行）、`retry_policy_families_are_disjoint`（第 206 行）。
- `crates/aiweb-core/src/event_cursor.rs`：多流 watermark/barrier 恢复 Fixture。文件头明示「no SSE server and no network」；`CursorEnvelope`（第 12 行，含 per-stream `watermarks`/`barriers`、policy_revision、event_epoch、过期时间）；`CursorInvalidation`（第 25 行，Gap/过期/越权失败关闭）。
- `schemas/http/v1/ActionStatus.schema.json`：wire 契约 JSON Schema（title 明示「design contract ONLY, no live server in POC」；`additionalProperties: false`，`effects_state`/`retry_safe` 等 8 个必填字段）。
- 对应集成红测/回归（均已核实存在）：
  - `crates/aiweb-core/tests/error_code_regressions.rs`：`wp205_stale_snapshot_is_409_reread_and_replan`（第 10 行）、`wp205_effect_uncertain_is_409_query_status_never_replay`（第 21 行）、`wp205_unsupported_feature_is_422_no_retry`（第 34 行）、`wp205_resource_exhausted_is_429_respect_retry_after`（第 42 行）、`wp205_event_gap_is_409_reread_and_replan`（第 53 行）、`wp205_v11_codes_have_public_contract`（第 61 行）。
  - `crates/aiweb-core/tests/event_cursor_regressions.rs`：`red_dd_007_multi_stream_resume_watermarks`（第 15 行）、`red_dd_007_old_cursor_gap_forces_scope_resync`（第 41 行）、`red_dd_007_cross_tenant_cursor_is_unauthorized`（第 59 行）、`red_dd_007_scope_and_policy_change_rejected`（第 79 行）、`red_dd_007_notification_seq_is_not_processed_watermark`（第 98 行）。
  - `crates/aiweb-core/tests/adversarial_regressions.rs`：`adversarial_resume_never_replays_post_barrier_events`（第 76 行）、`adversarial_resume_rejects_cursor_without_barrier`（第 95 行）、`adversarial_unauthorized_maps_to_permission_denied`（第 62 行）。
- 相关 ADR 草案（同为未签署）：`docs/adr/ADR-DD-006-action-status.md`、`docs/adr/ADR-DD-007-event-cursor.md`。

以上证据只证明**契约语义在 Fixture 内自洽**，不证明 HTTP/JSON + SSE 在真实网络下满足延迟、背压与恢复要求。

## 3. 缺口

1. **负载实测未执行**：无任何真实 HTTP 服务的接口延迟数据；上游要求的「接口延迟」证据为空。
2. **背压实验未执行**：SSE 慢消费者、服务端队列上限、`RESOURCE_EXHAUSTED`/Retry-After 的真实触发与恢复行为均未验证（Fixture 只有容量拒绝的状态机模拟）。
3. **流恢复真实网络实验未执行**：断线重连、游标过期、EVENT_GAP 重同步目前只在内存 Fixture 中注入；真实 TCP 断连/半开连接/代理缓冲下的 SSE 行为未验证。
4. **Rust SDK 未实现**：「Rust SDK 同语义」尚无代码，无法验证 SDK 与 wire 契约的一致性。

## 4. 后续实测协议要点（规划，不编造数据）

以下仅为实验设计要点；**所有阈值须由架构委员会在实验执行前冻结**，本备忘录不给出任何虚构测量值。

- **环境**：真实 HTTP/JSON + SSE 服务（P2 交付）；固定单机环境记录硬件/OS/commit SHA/fixture hash；出站遵循 deny-by-default，仅本地 fixture 站点。
- **负载场景**：
  1. 接口延迟：阶梯并发（如 1/8/32/64 并发客户端）提交任务与查询 ActionStatus，覆盖 read 与副作用两类动作；
  2. 背压：高频事件流 + 人为慢消费者（暂停读取/限速），观察服务端队列增长、丢弃策略与 429/Retry-After 行为；
  3. 流恢复：在事件流中断开 TCP、拖过游标 TTL、删除保留窗口内事件，验证 watermark/barrier 恢复、EVENT_GAP 失败关闭与范围重同步；多流订阅须逐流校验 barrier，不得越界重放；
  4. 故障叠加：超时 POST 与取消并存（与 DEC-13 的 IT-BD-002 实验共用环境），验证 `uncertain` 不被盲重放。
- **指标**：接口延迟 p50/p95/p99；SSE 端到端事件延迟；断线后恢复时间与事件丢失/重复计数（重复须可去重）；背压队列深度上限与内存占用；错误码与 HTTP 状态一致性核对（§8.6 表）。
- **通过判据（待委员会冻结数值）**：延迟分位数不超过冻结阈值；慢消费者不导致服务端无界内存增长；恢复后零事件丢失、重复可去重、无越 barrier 重放；Gap/过期一律失败关闭而非静默全量重放；错误语义与 §8.6 契约测试全部通过。
- **产物**：机器可读结果 + 环境审计 + 原始日志，归档至 `evidence/`；未达标项如实记录，不得以 Fixture 测试顶替。

## 5. 结论

DEC-05 **维持「暂定」**，不升级为已冻结：冻结所需的「接口延迟/背压/流恢复」真实网络证据均不存在，Rust SDK 未实现。待 P2 建成真实服务并按上述协议完成实测后，再提交正式 ADR 供签署。

## 6. 签署栏

架构委员会：______
要件方：______
日期：______

**本备忘录为规划文件，未签署；不得据以宣称 DEC-05 已冻结或 HTTP/JSON + SSE 选型已通过实测。**