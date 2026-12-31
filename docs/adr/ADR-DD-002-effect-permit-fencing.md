---
document_id: ADR-DD-002
title: EffectPermit、Broker Fencing、页面多效果关联
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-002 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`EffectPermit、Broker Fencing、页面多效果关联`（详细设计 §13.2 表，第 1091 行；上游状态未签署冻结，核心验证列原文：**Worker failover + POST/Beacon**）。
- **对接的上游章节与控制 ID**：
  - 详细设计 §6.3.1（网络出口 Fencing 与效果授权）：`EffectPermit` 最小绑定集为 16 项——`tenant, context_generation, sandbox_generation, worker_generation, lease_epoch, action_id? (optional for page-initiated), parent_event_id, initiator_origin, target_origin, method, effect_class, credentials_scope, payload_digest_or_bounded_policy, allowed_redirect_policy, nonce, expiry`；每次实际出站尝试独立 `attempt_id`；Broker 在每次连接前、每次重定向、敏感请求体发送前检查许可；同一个审批不能无条件授权无限子请求；`provenance := supervisor_attested(bound_channel)`；持久化意图/outbox 先于网络写，绝不承诺 exactly-once。
  - 详细设计 §3.2.1（Worker 每次敏感出口由 Broker 验证新 `lease_epoch` 与 `worker_generation`，旧租约无网络写权）、§3.3（`DispatchLease`、旧 Worker 回执不可改变新租约终态、OS kill 回收失控沙箱、已发字节不可撤回须保持 `uncertain`）、§12.1.1（租约升级须同步 Broker `lease_epoch` fencing 并剪断旧 sandbox IPC 连接）。
  - `DADV-02`（P0 一次 Action 触发 fetch/beacon/隐藏表单多条外部效果，父 DD `DD-022`/`DD-072`/`DD-073`，红测 `RED-DD-002`）与 `DADV-03`（P0 租约过期的 Worker A 仍持旧 broker channel 发 POST，父 DD `DD-010`/`DD-027`/`DD-072`，红测 `RED-DD-003`）；亦关联 `DADV-09`（审批绕过跳转，`RED-DD-009`）。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研许可/Fencing 状态机 + Linux 回环网络沙箱 Broker** | 在 `security.rs`/`clock_lease.rs`/`network_broker.rs` 基础上扩展完整 `EffectPermit` 字段与 `parent_event_id` 效果树关联，用纯 `std` 实现独立 Broker 进程/IPC 通道（Unix domain socket 在 Linux 下纯 `std` 可用）并配 net namespace 强制沙箱只能连 Broker | 不引入第三方 crate；Fencing 语义清晰可证；Linux `std::os::unix::net::UnixStream` 原生支持无外部依赖 | 无 TLS 客户端能力（HTTPS 出站不可做）；IPC 认证、消息编解码、防伪造与内核凭证（SO_PEERCRED 等）需要自研并用 unsafe/FFI 或外部辅助工具实现（纯安全 Rust `std` 不暴露全部 socket option）；必须依赖 Linux user/net namespace 才能真正剥夺 Worker 直连网络能力 |
| **B. 第三方 crate（HTTP/TLS 客户端 + 序列化如 `serde`/`rustls`）** | 在独立 POC 目录用成熟 crate 处理 Broker 序列化与 TLS | 协议编解码更稳、支持 HTTPS 上游 | 触发 `validate_supply_chain.py` 失败；Fencing 与许可绑定逻辑仍须自研（crate 不会替你做租约 fencing）；跨进程撤销密钥/证书管理复杂 |
| **C. 外部 Chromium sidecar / 外部代理（Squid/mitmproxy 等）** | 把出口 fencing 外包给外部 HTTP 代理或 Chromium 网络栈 | 成熟代理有访问控制列表 | 外部代理无法天然理解上游 `worker_generation`/`lease_epoch`/`nonce` 语义，需自定义插件开发；Worker 直连绕过代理仍是致命风险；且违背 Native 隔离与禁止静默回退原则 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- `crates/aiweb-core/src/security.rs`：`Principal`/`TrustedHarness`（文件头声明无请求体公开构造路径）、`Supervisor::attest` 生成 `BoundChannel{tenant, worker_generation, lease_epoch}`（文件头明示非 OS 安全边界、无 socket）；`EffectPermit`（源码第 50–57 行）现有 **6 个字段**：`tenant`、`worker_generation`、`lease_epoch`、`origin`、`method`、`nonce`；`Broker::approve_attempt` 拒绝 `StaleLease`、许可复用与 origin/method 目标漂移（`Unauthorized`）。单测 `stale_lease_rejected`、`permit_reuse_rejected`、`redirected_target_rejected`。
- `crates/aiweb-core/src/clock_lease.rs`：受控 `LeaseClock{boot_id, now_ms}` 与 `LeaseManager`（`issue`/`renew`/`revoke`/`authorize_write` 等方法；`epoch` 每次签发/续约严格 +1 不复用，吊销记录）；`clock_lease_regressions.rs` 覆盖租约边界（仓库无独立 `lease.rs` 文件，租约模型分布在 `clock_lease.rs` 与 `security.rs`）。
- `crates/aiweb-core/src/network_broker.rs`：双重权限门 `EgressBroker`（`task_grants` + `target_grants`）与 `record_intent`/`dispatch`/`reconcile`；`red_regressions.rs` 含 `red_dd_003_revoked_lease_cannot_authorize_outbound`（第 50 行）、`red_dd_002_multiple_effects_per_action_never_conflated`（第 36 行）与 `red_dd_009_redirect_requires_new_target_approval`。
- 变异门禁：`tests/results/red_green_matrix.json` 中 `P2-03 clock lease expiry boundary relaxed`（`red_p2_03_expired_lease_rejected_at_boundary`）与 `P4-03 expired credential handle accepted by use_handle`（`red_p4_03_expired_handle_rejected`）均 `red_mutant_rc=101, green_restored_rc=0, passed=true`。
- `crates/aiweb-core/src/credential_broker.rs`：不透明句柄绑定 `tenant/agent/origin/action_type/target_digest` 与过期刻度，过期/吊销/复用/代理故障 fail-closed（纯内存夹具）。

### 3.2 明确差距
1. **`EffectPermit` 字段严重不全**：`security.rs` 仅 6 个字段，缺 `context_generation`、`sandbox_generation`、`action_id`、`parent_event_id`、`initiator_origin`、`effect_class`、`credentials_scope`、`payload_digest_or_bounded_policy`、`allowed_redirect_policy`、`expiry`；`approve_attempt` 也未执行 payload digest 比对或逐跳 redirect policy 判定。
2. **无真实 Broker 进程、IPC 与沙箱出口隔离**：`security.rs` 文件头明示 `Broker NEVER opens a socket`；`network_broker.rs` 也从不发字节。因此 `red_dd_003_revoked_lease_cannot_authorize_outbound` 测的是内存 map 判断，**没有**「Worker A 租约过期后仍持旧 socket/IPC 通道尝试发 POST，被真实网络边界拒绝」的物理证据。
3. **页面多效果关联（`DADV-02`）只有扁平账本**：`red_dd_002_multiple_effects_per_action_never_conflated` 验证多个 `effect_id` 不合并为一个 confirmed，但仓库没有 `parent_event_id` 因果链、子效果预算/数量上限或页面发起（`action_id` 缺省）的专门授权规则；无 JS 环境也就不存在一次 click 同时触发 fetch+Beacon+隐藏表单的真实浏览器场景。
4. **控制面与出口 fencing 未接线**：`clock_lease.rs`（P1/P2 夹具）与 `security.rs` `Broker` 的 `set_active` 各自维护租约状态，不是同一个权威租约源；`HttpFetcher` 绕过所有这些 Broker 直接建 TCP 连接。
5. **正式 P0 红测未执行**：`Test_Design_UT_IT_ST_v1.0.md` 中 `RED-DD-002`、`RED-DD-003` 状态均为 **`未执行`**（脚本注明仅 Fixture 断言），`RED-BD-022`/`RED-BD-029` 为 `待实现`/`未执行`。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **完整 `EffectPermit` 与权威租约源接线**：统一 `clock_lease.rs` 与 `security.rs` 的租约代际权威，扩展 `EffectPermit` 至覆盖 §6.3.1 全部 16 项最小绑定集，冻结字段校验顺序与错误码（`FENCED_LEASE`/`Unauthorized`/`InvalidPrecondition`）；权限许可绑定 `action_id`（页面发起允许为 None 但受 `parent_event_id` 与 `initiator_origin` 约束）与 payload digest/额度。
2. **Linux 真实 Broker + 沙箱出口隔离 POC**：
   - Worker 进程运行在 user+net+mount namespace 内（对齐 `platform-sandbox-assessment.md` §5 非 root、cgroup v2、seccomp、capability drop），net namespace 内除 Unix socket 或受控 veth 到 Broker 外无默认路由/外网接口，从内核层面禁止直连；
   - Broker 绑定 supervisor 认可的通道身份（不信 renderer 自报 `tenant`/`origin`），每次 connect 前与每次 redirect 前校验 permit nonce/epoch/expiry/payload。
   - **量化判据（Worker failover 场景，`DADV-03`/`RED-DD-003`）**：Worker A 的租约被吊销或由 B 接管（epoch +1）后，A 继续发起 100 次出站 POST/Beacon 尝试，Broker 放行数 = **0**，受控外部测试服务器实际收到来自旧代际的请求数 = **0**；沙箱内尝试绕过 Broker 直接 socket connect 成功次数 = **0**。
3. **Worker failover + POST/Beacon 与多效果关联判据（`DADV-02`/`RED-DD-002`）**：
   - 在独立 POC 环境（如路线 B 隔离目录获得 JS/fetch/Beacon 能力，或显式用多请求并发 harness 并注明其非浏览器脚本证据）模拟一次 `click` 同时发出 3 类效果（主 POST、异步 fetch、Beacon/延迟 timer 请求），在部分请求发出后 kill Worker A 并 failover 到 B。
   - **量化判据**：每个出站请求有唯一 `effect_id`/`attempt_id` 与 `parent_event_id` 关联，`effect_total`/`effect_uncertain` 汇总与账本逐条计数一致（误差 = 0）；未获批准的子效果外发数 = **0**；崩溃恢复后无确定回执的效果 100% 标 `uncertain`，自动重发数 = **0**；外部测试服务器收到的业务请求总数精确等于放行且到达的请求数，绝不因主 Action 成功而隐藏子效果不确定状态。
4. **红绿证据**：`RED-DD-002`、`RED-DD-003`（以及关联 `RED-DD-009`）按 DD §17.3 在固定 Linux sandbox、冻结依赖下先红后绿（原未 fencing 版本外部服务器确实收到旧 Worker POST → 红；加 fencing 后收不到且测试断言通过 → 绿），记录全部 14 个证据字段与 `observed_effect_count`；扩展变异门禁覆盖 permit 缺字段、跨代际 nonce 复用与父事件超预算三个新变异点。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：Broker 不可用、通道撤销状态未知、许可字段缺失或无法验证 payload digest 时一律拒绝出站（fail-closed）；不能「先放行后补账」；`cancel` 或 `kill` 不能撤销已发出的字节，已发未确认效果保持 `uncertain`（§3.3）。
- **未决风险**：Beacon/流式上传在 OS 缓冲区已写入但服务端部分接收时的边界归属（必须保守标 uncertain）；`expiry` 墙钟可信源依赖 ADR-DD-008；Broker 成为单点瓶颈与延迟放大器；跨机迁移时的租约时钟（`clock_lease.rs` boot_id 模型）。
- **委员会处置选项**（三选一）：
  1. **冻结**：须完成 Linux 真实沙箱 Broker failover 与多效果红绿 POC；当前不具备。
  2. **退回补证**：若最小绑定字段语义或页面发起子请求规则需修改，退回补证。
  3. **维持未冻结（基于当前证据的建议项）**：保持未冻结与 `network_broker_live` Unsupported，仅作为后续 POC 规范输入。

## 6. 风险影响评估（六维）
- **兼容性**：许可与 nonce/epoch 强绑定意味着旧 Worker 在租约轮换时必须重新获取许可，无感重连变复杂，但换得安全边界清晰。
- **安全性**：直接针对 DADV-02/03/09 三条 P0 根因；当前仅进程内模型，**没有** OS 级防绕过证据。
- **资源效率**：每次出站多一次 permit 校验与 outbox 持久化；高频小请求场景下 IPC/fsync 延迟需实测。
- **Playwright Bridge**：Playwright 层触发一次 click 不代表只有一次 HTTP 请求；Bridge 必须把底层子效果聚合进 `ActionStatus`（衔接 ADR-DD-006），不能只回一个动作状态。
- **测试覆盖**：`security`/`network_broker`/`clock_lease`/`credential_broker` 单测与部分 Fixture 变异已有；真实 IPC fencing、外部服务器实测与故障注入未做。
- **Agent 信任边界**：网页脚本、旧 Worker 内存中的 permit、Agent 请求体自报的 `tenant`/`origin` 均不可信；provenance 只由 Supervisor/Broker 绑定（§6.3.1）。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC 门槛、不修改 SEC/Cargo/`test_registry.json` 文件，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。本 ADR 是否冻结须由人类架构委员会签署决定。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、安全验收或生产可用证明。
