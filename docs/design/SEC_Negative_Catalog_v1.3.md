---
document_id: AIPWE-SEC-CAT-004
name: "SEC 负例目录 v1.3（P4 夹具负例场景与守卫映射）"
version: 1.3.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-19
language: zh-CN
supersedes_note: "v1.0/v1.1/v1.2 保留为历史记录，整文件 SHA-256 固定校验，不修改"
---

# AIPWE — SEC 负例目录 v1.3（P4 夹具负例场景与守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-004 |
| version | 1.3.0 |
| date | 2026-12-19 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001，历史保留不改）；`docs/design/SEC_Negative_Catalog_v1.1.md`（AIPWE-SEC-CAT-002，历史保留不改）；`docs/design/SEC_Negative_Catalog_v1.2.md`（AIPWE-SEC-CAT-003，历史保留不改） |
| 覆盖对象 | P4 六个进程内夹具：`origin_isolation`（P4-01）、`ssrf_guard`（P4-02）、`credential_broker`（P4-03）、`resource_limits`（P4-04）、`network_broker`（P4-05）、`sandbox_admission`（P4-06） |

## 0. 定位声明（必读）

1. 本目录是 **P4 负例场景 → 夹具守卫映射（FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE）**，只登记每个进程内夹具对指定非法输入/非法状态转换是否做了显式拒绝、失效或不变量保持。全部条目均为 `fixture-only`，本目录为 **非安全验收**：不是渗透测试、不是沙箱验证、不是协议符合性认证，也不是浏览器兼容结论或竞品对等结论，不构成任何 SEC 群组计划的通过依据。
2. 表中守卫均为受控 Rust Fixture 集成红测（无真实浏览器/DOM/JS 引擎、无 OS 沙箱、无真实网络出口、无真实时钟/线程/随机数/持久化）。Fixture 红测通过 **不等于** 群组计划通过；`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**。
3. 对齐 Test_Design §8 红线：**未构建 OS 安全隔离时，任何安全负例的 Fixture 通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED。
4. 路径缩写：`tests/` = `crates/aiweb-core/tests/`。集成守卫函数名均已逐一与 `crates/aiweb-core/tests/` 下真实文件核对（截至 2026-12-19 本分支），且全部为 `red_p4_*` 集成测试；本目录不引用模块内单元测试名。
5. 覆盖程度定义：`fixture-only` = 仅有进程内内存 Fixture 断言；真实环境（内核/网络/浏览器/持久化/多进程）缺口不因本目录登记而消失。

## 1. 与 v1.0 / v1.1 / v1.2 的关系

- `docs/design/SEC_Negative_Catalog_v1.0.md`（`document_id: AIPWE-SEC-CAT-001`）与 `docs/design/SEC_Negative_Catalog_v1.1.md`（`document_id: AIPWE-SEC-CAT-002`）继续作为历史记录保留；v1.2（`document_id: AIPWE-SEC-CAT-003`）的 P3 场景同样不重写、不删改、不重编号。三者均做整文件 SHA-256 固定校验，任何字节改动都会使 v1.3 校验器失败。
- v1.3 新增 **P4 扩展场景**（第 2 节，六个 P4 模块各自独立成表，编号 `P4-SEC-01-xx` 至 `P4-SEC-06-xx`），登记 P4-01..06 夹具的负例语义与守卫映射；v1.0/v1.1/v1.2 中既有的 `fixture-only` 或“无守卫（仅计划）”判定不因 v1.3 而升级为真实环境证据。
- v1.3 不改变历史结论：SSRF、沙箱逃逸、真实网络、真实浏览器隔离类负例在本环境仍无法执行；`RED-*`/`SEC-*` 计划保持 `未执行`。

## 2. P4 扩展场景映射表

> 列说明：`夹具入口/触发` 指被测夹具的公开入口或构造方式；`期望结果` 为错误变体（`EngineError::*`）或行为不变量；`边界说明` 明确该断言只覆盖进程内模型。所有表行均为 `fixture-only`，非安全验收。

### 2.1 `origin_isolation`（P4-01 Site Lock / Origin 隔离夹具；守卫文件 `tests/origin_isolation_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；绑定由受信任 harness 构造，页面自报身份不可信，无浏览器/DOM/网络/持久化。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P4-SEC-01-01 | 跨 origin 读取：同 site 下恶意 origin 与 http 降级 origin 读取 tenant-a 的响应 | `OriginIsolation::store` 后以不同调用方绑定执行 `read` | 恶意 origin → `Err(EngineError::Unauthorized)`；未登记调用方 → `Err(EngineError::InvalidPrecondition)`；合法 owner 可读取原值，分区数不变 | `red_p4_01_cross_origin_read_rejected` | fixture-only；仅内存分区，不发请求 |
| P4-SEC-01-02 | 跨 tenant / 跨 site 绑定读取与注入 | tenant-b 绑定读取 tenant-a 响应；tenant-b 以同 label 注入；同 tenant 不同 site 调用方读取 | 跨 tenant 或跨 site 读取 → `Err(EngineError::Unauthorized)`；注入只写自身分区，分区数增至 2，双方原值互不影响 | `red_p4_01_cross_tenant_binding_rejected` | fixture-only；无真实账号或 Profile 隔离 |
| P4-SEC-01-03 | 陈旧 generation 读写：调用方代际与已存响应代际不一致 | 以 generation 2 的调用方读取 generation 1 的响应，及反向组合；另以跨 tenant + 跨 origin 的高代际调用方读取 | 代际不一致 → `Err(EngineError::StaleLease)`；身份错误优先于代际错误 → `Err(EngineError::Unauthorized)`；当前代际读取成功 | `red_p4_01_stale_generation_rejected` | fixture-only；代际为 harness 注入整数 |
| P4-SEC-01-04 | 空/空白身份与非法 generation：空 tenant、纯空白 site、generation 0 | `SiteBinding::new` 构造非法绑定；空分区上执行 `drop_partition` | 非法身份或 generation → `Err(EngineError::InvalidPrecondition)`；空分区 drop 返回 `Ok(0)` 且分区数为 0 | `red_p4_01_blank_identity_rejected` | fixture-only；无真实身份系统 |
| P4-SEC-01-05 | 同分区重复 label 覆盖 | 同 tenant/site/origin/generation 下先存 label `k` 为 `first`，再存同名 label 为 `second` | 第二次 `store` → `Err(EngineError::Conflict)`；原值仍为 `first`，分区数保持 1 | `red_p4_01_duplicate_label_rejected` | fixture-only；无持久化或并发写入 |
| P4-SEC-01-06 | 陈旧 generation 删除分区 | 以 generation 2 的绑定 `drop_partition` 已存 generation 1 的分区；随后以 generation 1 删除 | 陈旧删除 → `Err(EngineError::StaleLease)` 且原值可读；当前删除 → `Ok(1)` 且分区数归零 | `red_p4_01_drop_stale_rejected` | fixture-only；无真实租约后端 |
| P4-SEC-01-07 | origin 携带 userinfo 或路径 | `SiteBinding::new` 传入 `https://user@a.invalid`、`https://user:pass@a.invalid`、`http://user@a.invalid/path` | 一律 `Err(EngineError::InvalidPrecondition)`；干净的小写 scheme origin 仍保留原字符串 | `red_p4_01_origin_with_userinfo_rejected` | fixture-only；仅字符串形态校验 |
| P4-SEC-01-08 | 删除分区后响应不可读且不串扰 | tenant-a 存两个 label、tenant-b 存一个 label；依次 drop 两个分区并读取 | 第一次 drop 返回 `Ok(2)`，tenant-a 两个 label 均 `Err(EngineError::InvalidPrecondition)`；tenant-b 仍可读；第二次 drop 返回 `Ok(1)` 后分区数为 0 | `red_p4_01_empty_partition_after_drop` | fixture-only；仅进程内分区生命周期 |

### 2.2 `ssrf_guard`（P4-02 SSRF 判定夹具；守卫文件 `tests/ssrf_guard_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；不解析 DNS、不发起连接，`resolved_ips` 由受信任 harness 注入。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P4-SEC-02-01 | 非 http(s) scheme 与大写 scheme | `UrlPolicy::check_url` 传入 `ftp://example.com` 与 `HTTPS://example.com` | 一律 `Err(EngineError::Unauthorized)`；白名单只接受精确小写 scheme | `red_p4_02_non_http_scheme_rejected` | fixture-only；无真实 URL 抓取 |
| P4-SEC-02-02 | URL 携带 userinfo | `check_url` 传入 `https://user:pass@example.com` 与 `https://@example.com` | 一律 `Err(EngineError::Unauthorized)` | `red_p4_02_userinfo_rejected` | fixture-only；无凭据解析或发送 |
| P4-SEC-02-03 | 回环地址命中 | `UrlPolicy::classify_host` 与 `check_url` 注入 `127.0.0.1`、`::1` | 分类为 `AddressClass::Loopback`；`check_url` → `Err(EngineError::Unauthorized)` | `red_p4_02_loopback_ip_rejected` | fixture-only；IP 为字符串注入，无 DNS |
| P4-SEC-02-04 | 私网地址命中 | `classify_host` 与 `check_url` 注入 `10.1.2.3`、`192.168.0.1`、`172.16.0.1` | 分类为 `AddressClass::Private`；`check_url` → `Err(EngineError::Unauthorized)` | `red_p4_02_private_ip_rejected` | fixture-only；非真实网络拓扑判定 |
| P4-SEC-02-05 | 元数据地址命中 | `classify_host` 与 `check_url` 注入 `169.254.169.254`、`metadata.google.internal`、`100.100.100.200` | 分类为 `AddressClass::Metadata`；`check_url` → `Err(EngineError::Unauthorized)` | `red_p4_02_metadata_ip_rejected` | fixture-only；不访问任何元数据服务 |
| P4-SEC-02-06 | 混淆 IP 字面量 | `classify_host` 与 `check_url` 注入 `2130706433`、`0x7f000001`、`0177.0.0.1` | 分类为 `AddressClass::Invalid`；`check_url` → `Err(EngineError::Unauthorized)` | `red_p4_02_obfuscated_ip_rejected` | fixture-only；无规范化 DNS 解析 |
| P4-SEC-02-07 | 重定向链中任一跳解析到回环地址 | `check_redirect_chain` 传入合法 hop 后接 `resolved_ips = ["127.0.0.1"]` 的 hop | 整链 → `Err(EngineError::Unauthorized)`，不因首跳合法而放行 | `red_p4_02_redirect_chain_bad_hop_rejected` | fixture-only；不执行真实重定向 |
| P4-SEC-02-08 | 解析结果为空 | `check_url` 传入合法 URL 但 `resolved_ips` 为空切片 | `Err(EngineError::Unauthorized)`，fail-closed | `red_p4_02_empty_resolved_ips_rejected` | fixture-only；无真实解析器参与 |

### 2.3 `credential_broker`（P4-03 不透明凭据句柄夹具；守卫文件 `tests/credential_broker_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；句柄不是密钥，不存储真实密钥、不做加解密、不读写文件、不发网络请求。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P4-SEC-03-01 | 句柄过期边界 | `issue` 签发 `expires_tick=4`；`advance_to(3)` 后使用；另一 broker 推进到 `expires_tick` 后使用 | 过期前仍可用；到期时 → `Err(EngineError::Expired)` | `red_p4_03_expired_handle_rejected` | fixture-only；tick 为 harness 注入 |
| P4-SEC-03-02 | 跨 tenant 使用句柄 | 以 `tenant-B` 替换正确 tenant 调用 `use_handle`，随后恢复正确上下文 | 跨 tenant → `Err(EngineError::Unauthorized)`；首次失败不消耗句柄，正确上下文仍可用 | `red_p4_03_cross_tenant_rejected` | fixture-only；无真实租户后端 |
| P4-SEC-03-03 | 跨 origin 使用句柄 | 以 `https://evil.invalid` 替换签发 origin 调用 `use_handle` | `Err(EngineError::Unauthorized)` | `red_p4_03_cross_origin_rejected` | fixture-only；origin 为字符串绑定 |
| P4-SEC-03-04 | 跨 action 使用句柄 | 以 `navigate` 替换签发的 `fetch` 调用 `use_handle` | `Err(EngineError::Unauthorized)` | `red_p4_03_cross_action_rejected` | fixture-only；无真实权限系统 |
| P4-SEC-03-05 | 摘要不匹配 | 以 `sha256:tampered` 替换签发摘要调用 `use_handle` | `Err(EngineError::Unauthorized)` | `red_p4_03_digest_mismatch_rejected` | fixture-only；摘要为不透明字符串 |
| P4-SEC-03-06 | broker 故障关闭 | `inject_failure` 后使用既有句柄，并签发票据后再使用新句柄 | 两者均 → `Err(EngineError::Unauthorized)`，故障态不降级放行 | `red_p4_03_broker_failure_fails_closed` | fixture-only；仅内存故障注入 |
| P4-SEC-03-07 | 一次性句柄重放 | 首次 `use_handle` 成功后再次以完全相同上下文调用 | 第二次 → `Err(EngineError::Conflict)` | `red_p4_03_replay_rejected` | fixture-only；无分布式重放检测 |
| P4-SEC-03-08 | 撤销后使用与重复撤销 | `revoke` 成功后 `use_handle`；再次 `revoke` | 使用后 → `Err(EngineError::Unauthorized)`；重复撤销 → `Err(EngineError::InvalidTransition)` | `red_p4_03_revoked_handle_rejected` | fixture-only；无真实凭据撤销通道 |

### 2.4 `resource_limits`（P4-04 资源上限判定夹具；守卫文件 `tests/resource_limits_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；`usage` 由受信任 harness 提供，不是真实 OS 观测，不 kill 进程、不创建 cgroup、不读取系统指标。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P4-SEC-04-01 | 内存超过上限 | `admit` 传入 rss/pss/cgroup_current 均为 101、预算上限 100 | `Ok(AdmissionDecision::Rejected)` | `red_p4_04_memory_over_limit_rejected` | fixture-only；数值判定，无真实内存观测 |
| P4-SEC-04-02 | PID 数超过上限 | `admit` 传入 `pids=5`、预算 `max_pids=4` | `Ok(AdmissionDecision::Rejected)` | `red_p4_04_pid_over_limit_rejected` | fixture-only；无真实进程树 |
| P4-SEC-04-03 | CPU 秒数超过上限 | `admit` 传入 `cpu_seconds=11`、预算 `max_cpu_seconds=10` | `Ok(AdmissionDecision::Rejected)` | `red_p4_04_cpu_over_limit_rejected` | fixture-only；无真实时钟或进程统计 |
| P4-SEC-04-04 | 三个内存信号分歧但都低于上限 | `admit` 传入 rss/pss/cgroup_current 为 10/20/30、上限 100 | 保守拒绝：`Ok(AdmissionDecision::Rejected)`，不因任一信号低于上限而放行 | `red_p4_04_divergent_memory_signals_rejected` | fixture-only；信号不一致即拒绝 |
| P4-SEC-04-05 | 零预算 | `validate` 与 `admit` 分别传入 memory/pids/cpu 任一为 0 的预算 | `Err(EngineError::InvalidPrecondition)`；`admit` 亦返回该错误而不给出准入结论 | `red_p4_04_zero_budget_rejected` | fixture-only；无真实预算系统 |
| P4-SEC-04-06 | 恰好等于上限的边界对照 | `admit` 传入 rss/pss/cgroup_current 均为 100、`pids=4`、`cpu_seconds=10` | `Ok(AdmissionDecision::Admitted)`，证明拒绝来自超限而非等值判定 | `red_p4_04_exact_limit_admitted` | fixture-only；仅对照用例，非安全准入 |
| P4-SEC-04-07 | 缺失 cgroup 信号 | `admit` 传入 cgroup_current 为 0、rss/pss 为 40（其余按默认用法） | 视为分歧并拒绝：`Ok(AdmissionDecision::Rejected)` | `red_p4_04_missing_cgroup_signal_rejected` | fixture-only；无 cgroup 读取 |
| P4-SEC-04-08 | 仅 PSS 超限 | `admit` 传入 rss/cgroup_current 为 50、pss 为 101，上限 100 | `Ok(AdmissionDecision::Rejected)`，PSS 不被当作 RSS 的副本忽略 | `red_p4_04_pss_only_over_limit_rejected` | fixture-only；无真实 PSS 采样 |

### 2.5 `network_broker`（P4-05 出口授权夹具；守卫文件 `tests/network_broker_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；不发送字节、不打开 socket、不做 DNS 或建立连接，真实出口未被强制阻断。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P4-SEC-05-01 | 缺失 task grant | 仅 `grant_target` 后执行 `check_egress` 与 `dispatch`，并查询 state | `check_egress`/`dispatch` → `Err(EngineError::Unauthorized)`；`state` → `Err(EngineError::InvalidPrecondition)` | `red_p4_05_missing_task_grant_rejected` | fixture-only；无真实网络出口 |
| P4-SEC-05-02 | 缺失 target grant | 仅 `grant_task` 后执行 `check_egress` 与 `dispatch` | 一律 `Err(EngineError::Unauthorized)` | `red_p4_05_missing_target_grant_rejected` | fixture-only；无真实目标解析 |
| P4-SEC-05-03 | 无 intent 即 dispatch，或 intent 属于其他 task | 双 grant 但无 intent 时 `dispatch`；为 `task-2` 记录 intent 后以 `task-1` dispatch | `Err(EngineError::InvalidPrecondition)`；effect 仍停留在 `EffectState::Intent` | `red_p4_05_dispatch_without_intent_rejected` | fixture-only；无真实副作用执行 |
| P4-SEC-05-04 | uncertain 状态不可重试 | `dispatch` 后读取 `retry_safe`，再 `mark_uncertain` 后读取 | dispatched 与 uncertain 状态下 `retry_safe` 均为 `Ok(false)` | `red_p4_05_uncertain_not_retry_safe` | fixture-only；无真实网络不确定性 |
| P4-SEC-05-05 | 重复 intent（含首尾空白后同 id） | 先以带空白 id 记录 intent，再以规整 id 记录同一 effect/task | 第二次 → `Err(EngineError::Conflict)`；state 为 `EffectState::Intent` 且 `retry_safe` 为 `Ok(true)` | `red_p4_05_intent_duplicate_rejected` | fixture-only；无持久化去重 |
| P4-SEC-05-06 | 非 uncertain 状态执行 reconcile | 分别在无记录、仅 intent、已 dispatch 三态调用 `reconcile`；mark uncertain 后对照 | 前三态 → `Err(EngineError::InvalidTransition)`；uncertain 后 `reconcile` 成功并进入 `EffectState::Reconciled` | `red_p4_05_reconcile_without_uncertain_rejected` | fixture-only；无真实对账通道 |
| P4-SEC-05-07 | 重定向新 hop 需要新 grant | 原 hop 已 dispatch，以新 digest 直接 check/dispatch；补 grant 后以另一 origin 再 check | 新 hop 未授权时 → `Err(EngineError::Unauthorized)`；补 target grant 后原 origin 通过；不同 origin 仍 `Err(EngineError::Unauthorized)` | `red_p4_05_redirect_requires_new_grant` | fixture-only；无真实重定向链 |
| P4-SEC-05-08 | uncertain 状态不被自动重放 | `mark_uncertain` 后连续读取 `retry_safe`/`state`，再次 `dispatch`，最后 `reconcile` | 读取无副作用，state 保持 `EffectState::Uncertain`；重复 dispatch → `Err(EngineError::Conflict)`；reconcile 后 `retry_safe` 仍为 `Ok(false)` | `red_p4_05_uncertain_never_auto_replayed` | fixture-only；无真实重放行为 |

### 2.6 `sandbox_admission`（P4-06 沙箱信号判定夹具；守卫文件 `tests/sandbox_admission_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；能力快照由受信任 harness 提供，不执行系统探测，不创建 namespace/cgroup/seccomp，不修改系统。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P4-SEC-06-01 | 缺失 user namespace 信号 | `CapabilitySnapshot` 置 `user_namespace=false` 后调用 `signals_complete`/`missing_signals`/`admit` | `signals_complete` 为假；`missing_signals` 为 `["user_namespace"]`；`admit` → `Err(EngineError::UnsupportedFeature)` | `red_p4_06_missing_userns_rejected` | fixture-only；无真实 namespace |
| P4-SEC-06-02 | 缺失 cgroup v2 信号 | 快照置 `cgroup_v2=false` 后调用同一组判定 | `missing_signals` 为 `["cgroup_v2"]`；`admit` → `Err(EngineError::UnsupportedFeature)` | `red_p4_06_missing_cgroup_rejected` | fixture-only；无真实 cgroup |
| P4-SEC-06-03 | 缺失 seccomp 信号 | 快照置 `seccomp=false` 后调用同一组判定 | `missing_signals` 为 `["seccomp"]`；`admit` → `Err(EngineError::UnsupportedFeature)` | `red_p4_06_missing_seccomp_rejected` | fixture-only；无真实 seccomp 安装 |
| P4-SEC-06-04 | 缺失 capability drop 信号 | 快照置 `capability_drop=false` 后调用同一组判定 | `missing_signals` 为 `["capability_drop"]`；`admit` → `Err(EngineError::UnsupportedFeature)` | `red_p4_06_missing_capability_drop_rejected` | fixture-only；无真实 capability 变更 |
| P4-SEC-06-05 | 缺失只读文件系统信号 | 快照置 `read_only_fs=false` 后调用同一组判定 | `missing_signals` 为 `["read_only_fs"]`；`admit` → `Err(EngineError::UnsupportedFeature)` | `red_p4_06_missing_readonly_fs_rejected` | fixture-only；无真实挂载操作 |
| P4-SEC-06-06 | 缺失进程树回收信号 | 快照置 `process_tree_reaping=false` 后调用同一组判定 | `missing_signals` 为 `["process_tree_reaping"]`；`admit` → `Err(EngineError::UnsupportedFeature)` | `red_p4_06_missing_reaping_rejected` | fixture-only；无真实进程回收 |
| P4-SEC-06-07 | 非 root 信号缺失 | 快照置 `non_root=false` 后调用同一组判定 | `missing_signals` 为 `["non_root"]`；`admit` → `Err(EngineError::UnsupportedFeature)` | `red_p4_06_non_root_required` | fixture-only；无真实 uid 切换 |
| P4-SEC-06-08 | 全部信号为 true 也不产生验收结论 | 使用完整快照调用判定；断言只检查“信号齐备可继续评估” | `signals_complete` 为真、`missing_signals` 为空、`admit` → `Ok(())`；不推导沙箱就绪或安全验收结论，不得自动降级 | `red_p4_06_all_signals_true_not_acceptance` | fixture-only；信号齐备不等于真实沙箱成立 |

## 3. 覆盖统计（fixture-only）

| 模块 | 夹具 WP | 场景行数 | 去重集成守卫数 | 覆盖程度 |
|---|---|---|---|---|
| `origin_isolation` | P4-01 | 8 | 8 | fixture-only |
| `ssrf_guard` | P4-02 | 8 | 8 | fixture-only |
| `credential_broker` | P4-03 | 8 | 8 | fixture-only |
| `resource_limits` | P4-04 | 8 | 8 | fixture-only |
| `network_broker` | P4-05 | 8 | 8 | fixture-only |
| `sandbox_admission` | P4-06 | 8 | 8 | fixture-only |
| 合计 | — | 48 | 48 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

1. 本次**未修改** v1.0、v1.1、v1.2 三个历史目录的正文字节；v1.3 校验器对三者做整文件 SHA-256 固定校验，任何改动都会失败。
2. 本次**未改动**任何生产代码语义、`lib.rs`、其它测试、WBS/索引、README 或红绿门禁；`tests/scripts/run_all.sh` 仅在 v1.2 校验行后追加 v1.3 校验行。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，56 项群组/对抗计划全部保持 `未执行`，公网保持关闭，`tests/results/verified_execution.json` 仍缺失，`release_gate` 仍为 BLOCKED。
4. 在具备真实 OS 沙箱与可控网络出口的受控环境中，仍需按 Test_Design §8 补齐 SSRF、沙箱逃逸、真实断线与重放等负例证据；在此之前不得以本目录宣称生产防护完成。
