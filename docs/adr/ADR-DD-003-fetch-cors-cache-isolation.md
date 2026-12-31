---
document_id: ADR-DD-003
title: Fetch/CORS/Origin provenance、Context 缓存隔离键
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-003 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`Fetch/CORS/Origin provenance、Context 缓存隔离键`（详细设计 §13.2 表，第 1092 行；未签署冻结，核心验证列原文：**代理重定向 + 跨租户缓存**）。
- **对接的上游章节与控制 ID**：
  - 详细设计 §5.5 / §5.5.1：`request_provenance = {tenant, context, sandbox_generation, frame_id, initiator_origin, top_level_site, credentials_mode, policy_revision}`，信任字段由 Supervisor/Broker 绑定而非 renderer 自报；初期 HTTP Cache 完全按 Context 私有，Cookie/Auth Header/Storage/Service Worker 绝不跨租户复用；未来匿名共享只允许 immutable、无认证影响、审查过的内容哈希数据，且须先过 cache poisoning 与 timing-leak 红测；`PartitionKey` 候选含 `{tenant, context, top_level_site, frame_origin, credential_scope, policy_revision}`；Fetch/CORS/opaque、SameSite Cookie、CSP、redirect、安全 URL 分类按 Manifest 标支持等级，不完整则拒绝，不对 Agent 或脚本伪装成功。
  - 详细设计 §6.3（双重权限门与 SSRF/出口校验）与 `DADV-04`（P0 跨源响应与凭证错配，父 DD `DD-015`/`DD-047`/`DD-078`，红测 `RED-DD-004`）、`DADV-05`（P0 共享缓存泄露认证内容，父 DD `DD-011`/`DD-030`/`DD-077`，红测 `RED-DD-005`）、`DADV-09`（307/proxy 跳转泄露 secret，`RED-DD-009`）。
  - 基本设计 `RED-BD-026`（cross-site iframe、敏感 JSON、CORS preflight、DNS rebinding、重定向与代理升级）与 `ADV-08`（P0 同页跨源子 Frame 响应数据进入不可信渲染进程，衔接 ADR-RED-004）。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研 provenance 标签 + Context 私有缓存 + 回环 HTTP 代理重定向验证** | 基于 `origin_isolation.rs`/`storage_key.rs`/`url.rs` 与 `HttpFetcher` 扩展，冻结 context 私有缓存键 `{tenant, context_generation, top_level_site, frame_origin, policy_revision}`（初期不做跨 Context 共享）；CORS/opaque 支持等级在 Manifest 显式声明，未支持则拒绝跨源读 | 零 crate 供应链风险；回环 `TcpStream` 测试服务器可真实模拟 301/302/307/308 重定向、跨 origin 端口跳转与代理拒绝；纯 `std` 可直接实现分区键隔离 | 无 TLS（`https://` 拒绝）→ 跨站 HTTPS Cookie `SameSite=None; Secure`、真实 CORS 预检+TLS 组合场景测不了；无 Public Suffix List（同站 eTLD+1 边界需近似或显式不支持）；无 JS 即无脚本侧 `fetch()`/CORS opaque response 读取链路，只能验证网络层路由分区 |
| **B. 第三方 crate（`url`/`psl`/`cookie`/`rustls` 等）** | 用成熟 URL/Public Suffix/Cookie/TLS crate 替代手搓解析 | 域名后缀点边界、Public Suffix List、SameSite 与证书校验更规范 | `validate_supply_chain.py` 零 `source`/5 包规则立即拒绝；需离线 vendor 与 SBOM 许可证重审；cookie crate 本身不提供 Cache 分区键或 CORS 语义，仍需自研集成 |
| **C. 外部 Chromium sidecar（用 Chromium 网络栈天然 CORS/Site Isolation）** | 由 Chromium 执行 CORS、网络分区与 Cookie 隔离 | 标准覆盖度最高 | 与 `aiweb-native` 纯 Rust 引擎数据通路冲突；跨源响应仍需按目标 renderer/Context 正确分发（正是 DADV-04 击穿点，sidecar 桥接代码错了照样串响应）；sidecar 治理与禁止回退约束同前 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- `crates/aiweb-core/src/origin_isolation.rs`：`SiteBinding`（只能由受信任 harness 构造，文件头明示页面自报身份不可信）与按 `(tenant, site, origin)` 精确分区的响应封装，`generation` 参与绑定/调用方一致性校验但不进分区键，销毁后分区为空。`origin_isolation_regressions.rs` 含 `red_p4_01_cross_origin_read_rejected`、`red_p4_01_cross_tenant_binding_rejected`、`red_p4_01_stale_generation_rejected`、`red_p4_01_origin_with_userinfo_rejected`、`red_p4_01_empty_partition_after_drop` 等。
- `crates/aiweb-core/src/storage_key.rs`：`PartitionKey{tenant, site, context_generation, policy_revision}`（4 字段）与 `StorageRegistry`；`storage_key_regressions.rs` 含 `cross_tenant_read_rejected`、`cross_site_isolation`、`stale_context_generation_cannot_read`、`destroyed_partition_leaves_zero_residual`。
- `crates/aiweb-core/src/credential_broker.rs` 与 `ssrf_guard.rs`：句柄按 origin/action/target_digest 绑定与重定向逐跳 URL/IP 分类。
- 真实明文 HTTP 子集：`crates/aiweb-core/src/http_client.rs` `HttpFetcher` 是真实 `TcpStream` HTTP/1.1 客户端（默认 `EgressPolicy::LoopbackOnly` 回环，connect 前拒绝 HTTPS，错误串 `https_tls_unsupported_pure_std`）；具备简单的 per-host cookie jar 但文件头明确声明 **without domain/path/secure attribute isolation**；支持重定向加载。`apps/aiweb-console/tests/http_framing_regressions.rs` 与 `crates/aiweb-core/tests/url_http_regressions.rs` 覆盖 HTTP 分帧/CRLF 头注入拒绝等（相关变异 `P13-01`、`P14-ADV-01/02` 在 `red_green_matrix.json` 中 `passed=true`）。
- 变异门禁：`P4-01 stale generation accepted by read`（守卫 `red_p4_01_stale_generation_rejected`）在 `red_green_matrix.json` 中 `red_mutant_rc=101`、`green_restored_rc=0`、`passed=true`。池层 `apps/aiweb-console/tests/p16_parallel_pool_tests.rs` 也覆盖会话间隔离相关断言（纯内存/回环 HTTP 环境）。

### 3.2 明确差距
1. **`request_provenance` 八元组未建模**：`origin_isolation.rs` 只有 `tenant/site/origin/generation` 绑定，没有 `sandbox_generation`、`frame_id`、`initiator_origin`、`top_level_site`、`credentials_mode`、`policy_revision` 完整八元组结构，也没有跨 IPC 防伪传递。
2. **`PartitionKey` 维度少于上游候选**：`storage_key.rs` 的 `PartitionKey` 是 `{tenant, site, context_generation, policy_revision}`，缺 `frame_origin` 与 `credential_scope` 独立维度（以 `site` 代替 `top_level_site`）；上游 §5.5.1 要求初期 HTTP Cache 按 Context 私有，而现有存储分区模型不是完整的 HTTP 缓存实现（无 `Vary`、`ETag`、缓存过期、代理缓存或共享缓存代码）。
3. **无 Fetch/CORS/preflight/opaque 响应实现**：`HttpFetcher` 不实现 Fetch 规范 CORS 协议（无 `Origin` 头自动注入、`Access-Control-Allow-Origin`/`Allow-Credentials` 校验、OPTIONS preflight、`Access-Control-Allow-Headers` 判定或 opaque response 过滤）；Cookie jar 无 `Domain`/`Path`/`Secure`/`SameSite` 完整隔离；无 HTTPS/TLS，跨站加密传输与 HSTS 不可用。`capabilities.rs` 中 `network_broker_live` 为 `Unsupported`；`caps.rs` `https_tls_supported=false`、`egress_policy="loopback_http_plus_file_and_about"`。
4. **代理路径未实测**：`HttpFetcher` 无完整 HTTP 代理（CONNECT）支持；`ssrf_guard.rs` 不解析 DNS、不做真实 rebinding 连接 IP 复核（DNS rebinding 防护被文件头显式排除在 `HttpFetcher` 外）。
5. **P0 红测未执行**：`RED-DD-004` 与 `RED-DD-005` 在 `Test_Design_UT_IT_ST_v1.0.md` 中脚本列均为 **`待实现`**、状态 **`未执行`**；`RED-BD-026` 同为 `待实现`/`未执行`（注意与 `red_regressions.rs` 里的 fixture `red_dd_009_...` 区分）。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **完整 `request_provenance` 与 Context 私有缓存键冻结**：在类型层定义上游 8 字段 `RequestProvenance`（信任字段只能由 Supervisor/绑定通道写入，反序列化请求体中的同名字段必须忽略或拒绝）与冻结版 `PartitionKey` 维度；明确初期 HTTP Cache **只允许 Context 私有**（跨 Context/跨租户共享默认关闭，匿名共享属未来单独 ADR 解锁项）。
2. **代理重定向 POC（回环多 origin 测试环境）**：搭建两个以上回环不同端口/不同 Host 头的受控 HTTP 服务与一个反向代理（纯 `std` 实现或独立测试 harness），构造「origin A 请求 → 307/302 跳转到 origin B（携带原 `Authorization`/自定义敏感头或 body）→ B 再跳回 A 或跳私网/未授权地址」链路：
   - **量化判据**：跨 origin 重定向后原始敏感头（`Authorization`、非白名单自定义头）在目标 origin 请求中的出现次数 = **0**（307/308 保留 body 时须按 `allowed_redirect_policy` 重新审批，未获新审批时 B 收到的请求体次数 = **0**）；指向未授权目标或私网禁区的重定向，第 2 跳 TCP 连接建立次数 = **0**；无权限 Context 读取另一 Context 缓存条目成功次数 = **0**。
3. **跨租户缓存与侧信道红测（`DADV-05`/`RED-DD-005`）**：Tenant A 写入带认证语义的响应缓存后销毁 Context，Tenant B 用同 URL/ETag/代理路径访问相同资源：A 的正文残留读取次数 = **0**；缓存键中任一隔离维度（`tenant`/`context`/`top_level_site`/`policy_revision` 等冻结维度）变化都不得命中旧私有缓存。若保留任何跨租户匿名共享候选，须附 cache poisoning 与 timing-leak 统计红测（多轮采样，两组时延分布无统计显著差异，具体效应量阈值须 POC 预注册）——**初期建议不做跨租户共享**，因此 `RED-DD-005` 应以「默认全部隔离拒绝」为绿测基线。
4. **CORS/Fetch 支持矩阵与真实红绿**：明确冻结哪些 Fetch/CORS 子集为 `supported`、哪些为 `unsupported`（如不支持的 `credentials: include` 跨源或 preflight 场景必须显式拒绝，不能伪装成功）；`RED-DD-004`、`RED-DD-005` 在 Linux 沙箱环境对 Native 二进制完成先红后绿，附 DD §17.3 全字段证据、`sandbox_profile_digest` 与 oracle/对照说明。HTTPS 相关判据须如实注明「当前纯 `std` 不支持 TLS，HTTPS 场景须待供应链解锁后另测，未测前标 `unsupported`」。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：provenance 任一信任字段缺失/绑定失败、CORS 支持等级不完整、或缓存键无法确定归属 Context 时一律拒绝请求/拒绝读缓存；不支持的跨源模式显式返回错误，绝不退化为把响应字节原样交给调用方；跨租户共享缓存默认永久关闭直至单独 ADR 解锁。
- **未决风险**：无 TLS 限制使真实互联网 SameSite/Secure/CORS 组合长期无法覆盖；无 Public Suffix List 导致 `site`（eTLD+1）与 `origin` 区分需精确冻结（防止把 `top_level_site` 误算成 host 字符串而误隔离或误放行）；`HttpFetcher` cookie jar 若后续由并行 WP 加固，本 ADR 接口须与其实际能力对齐。
- **委员会处置选项**（三选一）：
  1. **冻结**：须完成代理重定向与跨租户缓存真实红绿 POC 及签署；当前不具备。
  2. **退回补证**：若 `PartitionKey` 最终维度或 CORS 支持矩阵未定，退回补证。
  3. **维持未冻结（基于当前证据的建议项）**：维持 Context 私有与公网关闭，继续以 Fixture + 回环 HTTP 补证。

## 6. 风险影响评估（六维）
- **兼容性**：Context 私有缓存与严格 CORS 拒绝会降低缓存命中率并拦截部分跨源调用，但这是安全底线，不支持项须在 Manifest 明示。
- **安全性**：直击跨源响应错配与认证缓存串租户两类 P0 风险；现有 Cookie jar 无 domain/path/secure 隔离，属于明确已知弱点。
- **资源效率**：Context 私有缓存消除跨租户共享收益、增加内存占用（每个 Context 独立缓存），需评估池 `MAX_SESSIONS=64` 上限下的内存预算。
- **Playwright Bridge**：`goto` 重定向链、`request`/`response` 观察接口（若未来提供）必须携带真实 provenance，不能暴露跨源 opaque 正文给无权限脚本/Agent。
- **测试覆盖**：`origin_isolation`/`storage_key`/`ssrf_guard` Fixture 测试与 `P4-01` 变异红绿已覆盖代际和跨租户拒绝；真实代理重定向、ETag/Vary 缓存命中与 CORS preflight 测试缺失。
- **Agent 信任边界**：Agent 输入的 `site`/`origin`/`tenant` 声明不可信，必须由会话/通道绑定派生；不可把跨源拿到的敏感响应当作可自由转发的上下文注入其它任务。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC 门槛、不修改 SEC/Cargo/`test_registry.json` 文件，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。是否冻结须人类架构委员会签署决定。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、CORS/SameSite 安全认证、沙箱验收或生产可用证明。
