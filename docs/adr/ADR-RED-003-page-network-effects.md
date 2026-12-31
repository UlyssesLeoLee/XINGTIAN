---
document_id: ADR-RED-003
title: Page 自动网络效果的策略分类和断连对账存储设计
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-RED-003 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`Page 自动网络效果的策略分类和断连对账存储设计`（详细设计 §13、基本设计 §21，状态**未冻结**；基本设计 §21 标注「R1 网络安全、R2 副作用」）。
- **上游必要证据/冻结标准**：`POC+可复现红绿测试+ADR审批`。
- **对接的上游章节与对抗发现**：
  - 基本设计 §18 `ADV-04`（P0）：标注 `read_only` 的页面加载后使用 `fetch`/`Beacon`/WS 提交写请求，断线后自动重试导致重复——「客户端任务意图不能证明网页网络效果」。上游 DEC-09（网络/凭证，`原则锁定`）的冻结证据为「SSRF 与凭证泄露演练」，本 ADR 是其页面侧配套决策。
  - 详细设计 §5.5 / §5.5.1：页面脚本主动发起的 `Fetch/Beacon/WS/Navigation` 也属于网络行为，必须在 Broker 处经过相同策略与效果登记，不能只拦截 Agent 提交的点击；`request_provenance` 由 Supervisor/Broker 绑定而非 renderer 自报。
  - 详细设计 §6.3 / §6.3.1（Network Broker 双重权限门、`EffectPermit` 最小绑定集）与 §6.4（`EffectLedger`：`accepted`/`executing`/`confirmed`/`failed_no_effect`/`uncertain`/`rejected`；持久化顺序 `insert action + effect intent + outbox` durable commit → Broker release → append dispatch evidence → mark result；绝不承诺 exactly-once，uncertain 绝不自动重发）。
  - 详细设计 §6.4.1 / `DD-022` / `DD-073`：传输观察与业务真值分离；`DADV-02`（一次 Action 多外部效果，`RED-DD-002`）、`DADV-09`（审批绕过跳转，`RED-DD-009`）。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研策略分类 + 内存/文件 WAL 子集（回环 HTTP 验证）** | 扩展 `network_broker.rs` 的效果分类（`read_only`/`safe_get`/`state_changing`/`beacon_or_ws` 等）与 `effect_journal.rs` 意图账本，用纯 `std` 文件 append + flush/sync 在独立实验目录验证断连恢复，出口接 `HttpFetcher`（仅回环明文 HTTP） | 无第三方依赖，符合 `validate_supply_chain.py`；能把当前「纯内存 fixture」推进到「真实 TCP 回环 + 真实文件落盘」层，用受控回环服务端实际收到的请求数作为外部证据 | 无 TLS/HTTPS（`https://` 一律拒绝）；无 WebSocket 实现（`caps.rs` `websocket_supported=false`）；自研持久化 crash-consistency（断电/部分扇区写）极难完备；无 OS net namespace 时无法证明进程无法绕过 Broker 直接 `TcpStream::connect` |
| **B. 第三方 crate（`rustls` 补 TLS + `rusqlite`/嵌入式 KV 做事务性 outbox 账本）** | 在独立 POC 目录引入 `rustls`（或成熟嵌入式存储 crate）实现带事务的 Effect/outbox 表与 HTTPS 连接 | 获得真实 ACID 事务 outbox 与 HTTPS 证书校验能力，接近上游 §6.4 持久化顺序 | `validate_supply_chain.py` 立即失败（非 5 包、出现 `source =`、SBOM 第三方非空）；需要 owner 签供应链解锁 ADR、离线 vendor、SBOM/许可证闭包重审；DB/密钥与证书校验仍需在 OS 沙箱 + Network Broker 架构中接线 |
| **C. 外部 Chromium sidecar（网络拦截代理/CDP Fetch/Network domain）** | 用外部浏览器代理拦截页面所有请求并分类 | 可覆盖真实浏览器页面发起的 fetch/Beacon/WebSocket/子资源请求 | Chromium 网络栈内部重试、Service Worker/缓存行为对自研账本不透明，断连对账更难精确控制；违反 `aiweb-native` 边界与禁止静默回退 Chromium 原则；需要外部代理证书信任、子进程沙箱与 CDP 治理，供应链与攻击面最大 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- `crates/aiweb-core/src/network_broker.rs`：`EgressBroker` 纯内存双重权限门（`task_grants` 任务→origin 绑定 + `target_grants` `(origin, target_digest)` 长度前缀编码对，二者齐备才放行）；`record_intent` → `dispatch` → `reconcile` 状态流，`Uncertain`/`Dispatched`/`Reconciled` 的 `retry_safe` 均为 `false`，`Uncertain` 永不自动重发。`network_broker_regressions.rs` 含 `red_p4_05_missing_task_grant_rejected`、`red_p4_05_missing_target_grant_rejected`、`red_p4_05_dispatch_without_intent_rejected`、`red_p4_05_uncertain_never_auto_replayed`、`red_p4_05_redirect_requires_new_grant` 等。
- `crates/aiweb-core/src/ssrf_guard.rs`：字符串/IP 字面量分类、deny-by-default 白名单与逐跳重定向重新校验（不解析 DNS、不发连接）。
- `crates/aiweb-core/src/effect_journal.rs`：append-only 内存日志夹具（`append` 校验 `seq` 连续与前置状态），`crash_drop_tail(n)` 模拟崩溃丢尾记录，`recover()` 纯函数分类恢复结果；文件头明确声明 **不是真实 WAL、无 fsync、无磁盘持久化、无跨进程崩溃恢复保证**。`effect_journal_regressions.rs` 含 `red_p2_04_crash_after_dispatch_is_uncertain_not_retry_safe`、`red_p2_04_crash_before_dispatch_is_not_sent_retry_safe`、`red_p2_04_torn_tail_equals_missing_records_and_multi_effect_isolation` 等；对应变异 `P2-04 uncertain effect marked retry_safe` 在 `red_green_matrix.json` 中 `red_mutant_rc=101`、`green_restored_rc=0`、`passed=true`。
- `crates/aiweb-core/src/effects.rs`（`EffectLedger`）与 `crates/aiweb-core/src/credential_broker.rs`（短期上下文绑定不透明凭据句柄夹具，句柄非真实密钥）提供相邻不变量；`red_regressions.rs` 含 `red_bd_028_cancel_does_not_erase_uncertain_effect`、`red_bd_023_idempotency_key_is_tenant_scoped`。
- 真实网络层对照：`crates/aiweb-core/src/http_client.rs` `HttpFetcher` 确实通过 `std::net::TcpStream` 发出真实 HTTP/1.1 字节（默认 `EgressPolicy::LoopbackOnly`），并在 socket connect 前拒绝 `https://`（错误串 `https_tls_unsupported_pure_std`）；但 `http_client.rs` 由 `BrowserSession` 导航/链接加载直接调用，**未接入** `network_broker.rs` / `ssrf_guard.rs` / `effect_journal.rs` 这些内存 fixture。

### 3.2 明确差距
1. **两套体系未接线**：页面导航与资源加载走真实 `HttpFetcher`（明文 TCP、默认仅回环），而「效果分类、意图先落盘、Broker 放行、对账恢复」只存在于独立内存 fixture 中；页面内子资源/fetch/Beacon 发起网络请求的链路不存在（无 JS、无 `fetch`/Beacon/WS API 实现，`caps.rs` `websocket_supported=false`）。
2. **无持久化断连对账存储**：`effect_journal.rs` 与 `EgressBroker` 均为进程内 `BTreeMap`/结构体，进程重启即丢失；`caps.rs` 明示 `network_persistence = "in_memory_only_restart_lost"`、`network_broker_live` 与 `durable_storage` 在 `capabilities.rs` 中均为 `Support::Unsupported`。无 outbox 表、无跨重启 `attempt_id` 去重落盘。
3. **策略分类粒度不足**：`EgressBroker` 以 `origin` + `target_digest` 授权与意图配对建模，未显式实现上游按方法/副作用类别（GET/HEAD 只读、POST/PUT/DELETE、Beacon、WS 升级、导航预取）与 `read_only` 任务策略的完整分类矩阵；幂等键不传给外部站点作为其幂等保证（§7.2.1）尚未在真实 HTTP 请求链路验证。
4. **P0 红测未执行**：`RED-BD-022`（read_only 页面自动 POST/Beacon/WS + TCP 断线重试）状态为 `待实现`/`未执行`；`RED-DD-002` 在 `Test_Design_UT_IT_ST_v1.0.md` 中映射到 `red_regressions.rs`（仅 Fixture 断言）且执行状态为 `未执行`。`tests/results/test_registry.json` 56 项全部 `未执行`。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **页面自动网络效果分类 POC（Linux 沙箱 + 回环受控测试服务器）**：
   - 部署受控外部测试服务器（监听回环地址，逐请求记录方法、目标、body digest 与到达时间，服务端持久化自己的计数器——DD §17.3 要求「以受控外部测试服务器实际请求数为证据，不能只看模拟调用次数」）。
   - 构造 `read_only` 策略下页面自动发起的 POST/Beacon/WS 升级/隐藏表单/307/308 重定向请求。若沙箱未具备页面脚本能力，必须先明确声明仅验证 harness 注入的请求序列，不能把 harness 重放冒充「页面脚本自动发起」。
   - **量化判据**：未获任务权限 + 目标权限双重授权的出站写请求放行数 = 0；外部测试服务器实际收到的未授权请求数 = 0；逐跳重定向换 origin 未重新授权时第 2 跳请求数 = 0。
2. **断连对账存储与恢复 POC**：在独立实验目录实现真实落盘的 intent + outbox（ fsync/durable commit 先于 socket 放行），在「已写意图未发送」「已发送但断连（客户端 RST/超时）」「收到响应未落盘即进程 SIGKILL」三个注入点做故障实验并重启恢复进程。
   - **量化判据**：重启后所有「已放行但无确定响应证据」的效果 100% 归为 `uncertain` 且 `retry_safe=false`；自动重发次数 = 0；外部测试服务器收到的重复业务请求数 = 0；无效果证据丢失（账本可枚举全部已放行 `effect_id`/`attempt_id`）。
3. **与 `DEC-02-03-poc-protocol.md` 一致的红绿纪律**：每个场景先跑原方案/未修复守卫的红测（`rc != 0`，断言失败），应用改进后绿测 `rc = 0`；对「意图未落盘即放行」「uncertain 标 retry_safe」「重定向继承旧许可」做变异红绿验证；产物含 commit SHA、`dependency_lock_sha`、fixture hash、`sandbox_profile_digest` 与 OS/内核信息。
4. **真实沙箱强制 Broker 唯一出口**：需证明沙箱内进程没有绕过 Broker 直连网络的能力（net namespace 隔离），这依赖 `platform-sandbox-assessment.md` §5 所列 user/mount/net namespace、cgroup v2、seccomp 前置全部在 Linux x86_64 上落地；当前 Windows 环境 `sandbox_available: false` 下不可宣称该项达成。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：`EffectLedger` 或意图存储不可用（`storage` 不可用，上游 §12.2 第 4 条）时暂停所有可引发外部效果的动作，**不得启用易失性内存幂等表作为后备**；Broker 或 provenance 绑定失败拒绝出站；`uncertain` 只能经可信业务对账接口转为确认态，永不自动重发。
- **未决风险**：TLS 缺失导致真实 HTTPS 站点效果实验无法做（路线 A 只能覆盖回环明文 HTTP）；自研 WAL/事务 outbox 的持久性正确性；外部网站是否提供业务对账接口不可控，业务对账缺位时 `business_outcome` 只能保持 `unverified`（衔接 `ADR-DD-006` 与 `DEC-13`）。
- **委员会处置选项**（三选一）：
  1. **冻结**：需完整 POC + 可复现红绿 + ADR 审批，当前不具备。
  2. **退回补证**：若分类矩阵或断连注入矩阵定义不足，退回补证。
  3. **维持未冻结（基于当前证据的建议项）**：维持上游 `未冻结` 与 `public_web`/`restricted_urls` 关闭，继续以回环 fixture 研究。

## 6. 风险影响评估（六维）
- **兼容性**：严格效果分类会拦截部分页面自动请求，Agent 与网页脚本均须通过 Manifest/显式拒绝感知，不能静默吞掉请求后报告成功。
- **安全性**：方向直接降低 CSRF/Beacon 偷写与断连重复扣款风险；但当前 `HttpFetcher` 未走 Broker，真实拦截面尚未闭环。
- **资源效率**：每效果持久化 intent/outbox 引入 fsync 延迟与写放大，需实测对并发吞吐的影响（不得只用纯内存 fixture 计时代表真实账本成本）。
- **Playwright Bridge**：`click`/`goto` 触发的页面网络副作用须被同一账本捕获，桥接层不能只看动作返回即向 Playwright 调用方报成功。
- **测试覆盖**：`network_broker`/`ssrf_guard`/`effect_journal` Fixture 回归与 `P2-04` 变异红绿已存在；真实 TCP 断连、重启恢复、外部服务器计数全部待补。
- **Agent 信任边界**：网页内容与 `read_only` 标注均不能证明无网络效果；Agent 不能凭任务描述或幂等键推断外部站点只执行一次，高风险外发仍须外部审批（与 `DEC-13` 一致）。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC 门槛，不修改 `test_registry.json` 或任何 SEC/Cargo 文件，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。冻结与否须由人类架构委员会签署决定；在此之前不得据本包宣称 SSRF/断连重试风险已消除或公网可开放。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、安全验收或生产可用证明。
