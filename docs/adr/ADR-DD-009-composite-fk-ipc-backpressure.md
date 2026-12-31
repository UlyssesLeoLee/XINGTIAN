---
document_id: ADR-DD-009
title: 复合外键、IPC provenance、流量背压与资源预算
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-009 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`复合外键、IPC provenance、流量背压与资源预算`（详细设计 §13.2 表，第 1098 行；未签署冻结，核心验证列原文：**DB 跨租户 + fuzz + WS**）。
- **对接的上游章节与控制 ID**：
  - 详细设计 §7.2.1（DB 实施补充约束）：逻辑 DDL 不可直接当物理 DDL 使用；必须落实 `(tenant_id, task_id)` → `tasks(tenant_id, task_id)`、`(tenant_id, action_id)` → `actions(tenant_id, action_id)` 等**同租户复合外键**，以及 `NOT NULL`/枚举 `CHECK`/唯一 `attempt_id`/inbox-outbox 原子约束；`effect_records` 必存 `attempt_id, lease_epoch, worker_generation, dispatch_barrier_at, parent_event_id, transport_observation, business_outcome`；唯一幂等键绑定 canonical payload hash、`request_kind` 与 `tenant`（相同 key 不同摘要返回 409，同摘要回执断线后返回原 ActionStatus，但绝不把幂等键当外部站点支持幂等的证明）。
  - 详细设计 §3.2.1（调度资源边界修订）：`IPC/出站流量按单消息大小、嵌套深度、每连接 outstanding credits、每租户吞吐与全局资源 budget 同时限额，超限时关闭流并保留 effect 证据`；内存 RSS/PSS/cgroup memory 口径区分；DRR 非安全保障，P99 未验证不得声称公平。
  - 详细设计 §3.1/§10.1（资源预算与背压：estimate/reservation 与 OS enforced limit 分开存取）与 `DD-004`（跨进程传序列化消息，不传 Rust 引用/`Arc<Mutex<DomNode>>` 过 IPC）、`DD-028`/`DD-076`/`DD-023`/`DD-071`/`DD-072`/`DD-032`/`DD-035`/`DD-073`。
  - 对抗项（均为 P1）：`DADV-13`（SQL 跨租户外键与清理缺口，`RED-DD-013`）、`DADV-14`（IPC 反序列化与伪造 Renderer 身份：超大嵌套 msg/伪造 process ID 与 origin，`RED-DD-014`）、`DADV-15`（无限流请求绕过预算：WebSocket/streaming fetch 持续发送占用 Broker，`RED-DD-015`）。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研关系/存储约束层 + 有界序列化协议（当前零依赖路线）** | 不引入外部数据库进程时，在 Rust 侧自研带复合键索引与引用完整性校验的持久化 KV/关系子集（或文件型 WAL 表），跨进程消息用自研定界/长度前缀 TLV 或受限 JSON 解析器（强制深度/字段数/字节上限），流量配额按 token bucket 自研 | 符合 `validate_supply_chain.py` 零第三方 crate 红线；可在纯 `std` 下验证逻辑不变量与边界拒绝 | **自研持久化事务/崩溃一致性数据库风险极高**（B 树页分裂崩溃原子性、fsync 顺序、恢复重放极难验证），上游 `DD-073` 持久账本不能只靠内存 BTreeMap；自研二进制协议 fuzz 面大；无 TLS/无 WebSocket 服务端实现时 WS 流式测试做不了真实握手帧协议 |
| **B. 第三方 crate（嵌入式事务库 `rusqlite` + `serde`/`serde_json` + `tungstenite`）** | 用 SQLite 事务与声明式外键约束保证复合外键/原子 outbox，用成熟序列化 crate 加深度限制处理消息，用 WS crate 做协议帧解析 | SQLite 外键、`WITHOUT ROWID` 复合主键与事务回滚久经考验；相比自研 DB 安全与正确性风险低几个数量级 | 直接撞 `validate_supply_chain.py`（包数 5、禁 `source`、SBOM 第三方为空）；需要 owner 签供应链解锁 ADR、离线 vendor、C 源码编译链（libsqlite3-sys 静态编译）与许可证/SBOM 闭包；SQLite 仍需开启 `PRAGMA foreign_keys=ON` 并用事务测试验证，不会自动防业务层漏写 tenant 条件 |
| **C. 外部独立数据库服务（PostgreSQL 等）+ 外部消息总线** | 把 DB 约束交给外部数据库，应用只管 SQL migration | 外键/事务/隔离级别语义完备，符合 §7.2.1 原始 SQL 表述 | 引入重型外部服务运维与部署依赖，偏离 R0/R1 单机/进程内 Worker 部署边界（§1.1 物理部署进程模型）；Rust 连接池客户端（`sqlx`/`tokio-postgres`）同样撞零依赖红线；仍需自研 IPC 认证与 Broker 流配额 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
1. **DB 层：只有 trait 与内存容器，无任何 SQL/关系型持久化后端**：
   - `crates/aiweb-core/src/ports.rs`：`TaskStore`（`insert`/`get`）与 `EffectStore`（`record`/`read`）仅为接口 trait（文件头明示 `Port contracts only; fixture adapter injectable; not a live OS/network boundary`），无具体 SQL 实现；全仓 `Cargo.toml`/`Cargo.lock` 只有 5 个 workspace 包、零第三方依赖（`validate_supply_chain.py` 强制），没有任何 SQLite/PostgreSQL 驱动。
   - `crates/aiweb-core/src/effect_journal.rs` 与 `network_broker.rs`：内存 `BTreeMap` 追加/状态模型，`effect_journal.rs` 校验「`Dispatched` 前必须有 `Intent`、终态前必须有 `Dispatched`、拒绝空 `effect_id`/`action_id`」，并用 `crash_drop_tail` 模拟丢失尾部记录；但无 tenant 复合外键、无跨表原子事务、无磁盘落盘。
   - 幂等键的租户作用域：`red_regressions.rs` 的 `red_bd_023_idempotency_key_is_tenant_scoped` 与 `locator.rs` `Arbitrator` 的幂等键注册表验证了租户内键冲突拒绝（Fixture 内存态）。
2. **控制面真实消息/HTTP 字节上界（非沙箱 IPC，但属于真实传输解析边界）**：
   - `apps/aiweb-console/src/headless_http.rs`：`MAX_HEADER_BLOCK_BYTES = 65_536`（64 KiB）、`MAX_BODY_BYTES = 8 MiB`；`tests/scripts`/`apps/aiweb-console/tests/http_framing_regressions.rs` 与 `console_api_regressions.rs` 覆盖请求大小拒绝（变异 `console request-size cap removed`（守卫 `red_p6_01_api_oversized_request_rejected`）与 `red_p8_07_chunked_post_body_complete` 在 `red_green_matrix.json` 中 `passed=true`）。
   - `apps/aiweb-console/src/mcp_protocol.rs`：真实 stdio 换行 JSON-RPC 循环（约第 848 行 `Runs newline-delimited JSON-RPC over stdio until EOF`）设 `MAX_STDIO_LINE_BYTES = 16 MiB`（超限时返回 `Invalid Request: line exceeds 16 MiB limit`）与 HTTP body 8 MiB 上限；MCP 工具输入参数有 JSON schema 基础校验（`mcp_tools.rs`）。这是**控制面 MCP 进程间 stdio/HTTP** 证据，不是沙箱 renderer ↔ Broker 的内部 IPC 协议。
3. **资源预算与队列夹具**：
   - `crates/aiweb-core/src/resource_limits.rs`：RSS/PSS/cgroup 三口径超上限或分歧保守拒绝（`P4-04 divergent memory signals admitted by admit` 变异红绿通过）。
   - `crates/aiweb-core/src/scheduler.rs`：`Budget{cpu_units, memory_units}` 扣减与有界队列 tenant 轮转；`fair_queue.rs` 为**未接入 scheduler** 的 `WeightedFairQueue` 模型（文件头明示）。
   - `red_regressions.rs` 的 `red_dd_015_capacity_rejection`（第 166 行）验证容量超限时拒绝（内存模型）；`red_regressions.rs` 的 `red_bd_024_identity_cannot_cross_channel` 验证跨通道身份绑定拒绝（Fixture）。
   - `apps/aiweb-console/src/headless_pool/` 会话与标签数量硬上限：`MAX_SESSIONS=64`、`MAX_TABS_PER_SESSION=16`、`MAX_BATCH_STEPS=32`、`MAX_EVENTS_PER_SESSION=500`（`caps.rs`）。

### 3.2 明确差距
1. **复合外键零落地**：`Test_Design_UT_IT_ST_v1.0.md` 中 `RED-DD-013` 脚本列明确为 **`待实现`**、状态 **`未执行`**——没有任何数据库表或复合外键 constraint 可测。跨表一致性（action 必须属于同 tenant 的 task、effect 必须属于同 tenant 的 action）目前只在单模块内存校验的局部范围内，未做跨实体事务验证。
2. **内部 IPC provenance 与反序列化 fuzz 未做**：上游 §1.2（依赖方向）要求跨不可信进程必须传序列化消息且 provenance 由 Supervisor 绑定（§5.5.1），当前没有 renderer/Broker 跨进程 IPC 通道实现，自然也没有对内部 IPC 帧的**嵌套深度**上限（`mcp_protocol.rs` 只限制整行字节 16 MiB，未见递归深度/嵌套层数硬上限参数）、outstanding credits（在途未应答请求配额）、消息认证码或防重放机制。`Test_Design` 中 `RED-DD-014` 为 `待实现`/`未执行`。
3. **WS / streaming fetch 背压缺失**：`caps.rs` `websocket_supported=false`，`http_client.rs` 不支持 HTTP/2/流式长连接分帧消费背压（只有整体 body cap 与 `Connection: close`），因此 `DADV-15` 的「无限 WS/响应流在任务预算结束后仍占用 Broker」场景尚无真实流通道可注入；`RED-DD-015` 虽有 `red_dd_015_capacity_rejection` Fixture 断言，状态仍为 `未执行`。
4. **跨租户清理与重启悬挂记录**：§7.2.1 要求「进程重启后仍不允许悬挂效果记录」，而当前存储 `network_persistence = in_memory_only_restart_lost`（`caps.rs`），重启后所有记录直接消失而非按规则恢复/对账。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **持久化关系存储与复合外键 POC（对齐 `platform-sandbox-assessment.md` 沙箱环境，Linux 运行）**：
   - 若走路线 B：须先在交付 workspace **之外**的独立 POC 目录按 `DEC-02-03-poc-protocol.md` 方法登记 `rusqlite`/序列化 crate 版本、许可证与依赖树哈希，取得 owner 对供应链候选实验的书面授权；**未获解锁前交付仓库 `Cargo.toml` 保持不动**。
   - 编写真实 SQL migration（落实 §7.2.1 伪 SQL 并审查）：`FOREIGN KEY (tenant_id, task_id)`、`FOREIGN KEY (tenant_id, action_id)`、`CHECK` 状态枚举、`UNIQUE (tenant_id, idempotency_key)`、`attempt_id` 唯一与 `inbox/outbox` 同事务提交；强制 `PRAGMA foreign_keys=ON`（如用 SQLite）并做启动自检。
   - **量化判据（`DADV-13`/`RED-DD-013`）**：跨租户组合（tenant A 的 `task_id` + tenant B 的 `action_id` 互相关联）插入/更新被存储层拒绝的比例 = **100%**（不能只靠应用层 `WHERE tenant=?`）；数据库进程/SIGKILL 重启后悬挂中间态记录恢复扫描覆盖率 = **100%**（未发/已发分类明确，uncertain 不丢失）；相同幂等键 + 不同 payload digest 返回 **409** 的次数 = **100%**。
2. **IPC provenance 与反序列化 fuzz（`DADV-14`/`RED-DD-014`）**：
   - 冻结内部 IPC 帧格式与资源限额五元组（单消息字节上限、嵌套深度上限如预注册固定值、credits 上限、每租户吞吐配额、全局 budget），信任字段（tenant/site/agent id/origin）只取 Supervisor 绑定通道上下文，消息内自报值不一致即拒绝并断开通道。
   - 用 fuzz harness（可纯 Rust `std` 确定性 PRNG 变异器 + cargo-fuzz/libFuzzer 在独立 POC 环境）对解码器做 **≥10^6 次**输入变异（截断、超大长度前缀、深嵌套数组/对象、伪造 tenant 字段）。
   - **量化判据**：篡改 `tenant`/`site`/`agent id`/`origin` 被接受次数 = **0**；超出字节或深度上限导致解析器无限分配内存或 OOM 的次数 = **0**（进程 RSS 峰值不超过预注册上限）；超限后连接按契约关闭且关联 effect 证据未丢失（100% 可审计）；fuzz 过程中 panic/unhandled abort 次数 = **0**（返回结构化解码错误）。
3. **流量背压与 WS/无限流配额（`DADV-15`/`RED-DD-015`）**：
   - 构造无限流响应（或 WS 服务端持续推送）且客户端不消费/任务 deadline 到期的实验。若纯 `std` 路线继续 `websocket_supported=false`，则须同时验证「请求 WS 升级被显式拒绝」与「对 streaming HTTP body/出站队列的同等字节/时间配额」并说明 WS 专项证据待后续补齐。
   - **量化判据**：单连接 outstanding credits、队列字节或累计流量超过预算后，在 **≤1 秒**（或冻结的预算判定周期）内被暂停/关闭；取消任务后 Broker 侧残留该连接缓冲区占用回落到基线（内存泄漏字节 = 0），其它租户吞吐不出现崩塌；effect 概要不因强制关流而丢失。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：DB 不可用或事务/outbox 无法持久化时拒绝新 admission 与可产生外部效果的动作（对齐上游 §12.2 第 4/5 条），**绝不回退到纯内存幂等表继续放行外部写**；IPC 解码失败、版本不匹配或身份字段篡改一律断开对应不可信连接（保留审计）；资源信号不一致保守拒绝 admission。
- **未决风险**：是否引入 SQLite 涉及路线 A/B 的根本供应链决策（D-1/D-4 未签）；自研 DB 替代方案工作量与风险被普遍低估；内部 IPC 协议设计依赖沙箱进程架构（DEC-04）与租约撤销（ADR-DD-002）。
- **委员会处置选项**（三选一）：
  1. **冻结**：须 DB 跨租户 + fuzz + WS/背压三组实证完成并签署；当前不具备。
  2. **退回补证**：若持久化选型（路线 A/B/C）或帧限额数值未决，退回补证并指定先决路线决策。
  3. **维持未冻结（基于当前证据的建议项）**：保持 `durable_storage` Unsupported 与公网关闭，仅允许在独立 POC 目录做存储/协议对比实验。

## 6. 风险影响评估（六维）
- **兼容性**：复合外键与严格 schema 校验会让历史上可插入的松散测试数据报错；新写 DB migration 应一次性定义清楚，避免后期破坏性改表。
- **安全性**：跨租户外键在 DB 事务层提供纵深防御（防应用层漏过滤）；IPC provenance 绑定防伪造 renderer 身份；但当前全未在真实持久化/IPC 环境实现。
- **资源效率**：事务 fsync、外键索引与流配额增加写延迟和内存开销；五元组限额可防止单连接拖垮 Broker。公平性需 P99 实测（§3.2.1）。
- **Playwright Bridge**：Bridge 的高并发命令队列（池 `MAX_SESSIONS=64` 等上限）与 DB/事件 outbox 背压衔接时，不能把背压静默转成命令超时重试，避免放大副作用。
- **测试覆盖**：已有 `http`/`mcp` 请求大小限制测试与 `resource_limits`/`scheduler` Fixture 测试及对应变异；缺真实 DB 外键/重启测试、IPC 深度 fuzz 和真实 WS 流配额测试。
- **Agent 信任边界**：消息里的 `tenant`/`origin` 自报字段一律不可信；DB 幂等键冲突结果不能作为外部站点已执行或未执行的证明（§7.2.1）。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC 门槛、不修改 `Cargo.toml`/`Cargo.lock`/`SBOM.json`/SEC 目录/`test_registry.json`，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。存储选型、供应链解锁与 ADR 冻结均须人类架构委员会及 owner 签署决定。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成数据库隔离验收、安全认证或生产可用证明。
