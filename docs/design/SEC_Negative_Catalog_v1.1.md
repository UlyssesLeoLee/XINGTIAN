---
document_id: AIPWE-SEC-CAT-002
name: "SEC 负例目录 v1.1（P2 夹具负例场景与守卫映射）"
version: 1.1.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-19
language: zh-CN
supersedes_note: "v1.0（AIPWE-SEC-CAT-001）保留为历史记录，不修改"
---

# AIPWE — SEC 负例目录 v1.1（P2 夹具负例场景与守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-002 |
| version | 1.1.0 |
| date | 2026-12-19 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001，历史保留不改）；`docs/WBS_Phase2_v1.0.md` P2-02；`docs/design/Test_Design_UT_IT_ST_v1.0.md` §8、§11–12 |
| 覆盖对象 | P2 第二批进程内夹具：`clock_lease`（P2-03）、`effect_journal`（P2-04）、`negotiation`（P2-05）、`fair_queue`（P2-06）、`audit_trail`（P2-08） |

## 0. 定位声明（必读）

1. 本目录是 **负例场景 → 夹具守卫映射（FIXTURE_COVERAGE_MAP）**，只登记每个进程内夹具对指定非法输入/非法状态转换是否做了显式拒绝、脱敏、失效或 fail-closed 处理。**全部条目均为 `fixture-only`；本目录不是安全验收、不是渗透测试、不是沙箱验证，也不是浏览器兼容结论，不构成任何 SEC 群组计划的通过依据。**
2. 表中全部守卫均为受控 Rust Fixture 测试（无真实浏览器/DOM/JS 引擎、无 OS 沙箱、无真实网络出口、无真实时钟/线程/随机数/持久化）。Fixture 红测通过 **不等于** 群组计划通过；`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**。
3. 对齐 Test_Design §8 红线：**未构建 OS 安全隔离时，任何安全负例的 Fixture 通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED。
4. 路径缩写：`tests/` = `crates/aiweb-core/tests/`。集成守卫函数名均已逐一与 `crates/aiweb-core/tests/` 下真实文件核对（截至 2026-12-19 本分支）；标注 `[unit]` 的条目为 `crates/aiweb-core/src/audit_trail.rs` 模块内单元测试，不在集成测试目录中。
5. 覆盖程度定义：`fixture-only` = 仅有进程内内存 Fixture 断言；真实环境（内核/网络/浏览器/持久化/多进程）缺口不因本目录登记而消失。

## 1. 与 v1.0 的关系

- `docs/design/SEC_Negative_Catalog_v1.0.md`（`document_id: AIPWE-SEC-CAT-001`）的原有 15 类场景（§1.1–§1.15）**不重写、不删改、不重编号**；其结构、口径、真实环境缺口结论继续有效，本 v1.1 仅作增量补充，引用其章节编号即可（例如跨租户访问见 v1.0 §1.1，幂等键复用见 v1.0 §1.9，伪兼容/能力门见 v1.0 §1.15）。
- v1.1 新增 **P2 扩展场景**（第 2 节，5 个 P2 模块各自独立成表），登记 P2-03..06、P2-08 夹具的负例语义与守卫映射；v1.0 中"无守卫（仅计划）"或"fixture-only"的既有判定不因 v1.1 而升级为真实环境证据。
- v1.1 不改变 v1.0 的结论：SSRF、沙箱逃逸、真实网络类负例在本环境（Windows、无 OS 沙箱）仍无法执行；`RED-*`/`SEC-*` 计划保持 `未执行`。

## 2. P2 扩展场景映射表

> 列说明：`夹具入口/触发` 指被测夹具的公开入口或构造方式；`期望结果` 为错误变体（`EngineError::*`）或行为不变量；`边界说明` 明确该断言只覆盖进程内模型。所有表行均为 `fixture-only`，非安全验收。

### 2.1 `clock_lease`（P2-03 时钟/租约与 fencing 夹具；守卫文件 `tests/clock_lease_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P2-SEC-03-01 | 到期边界闭区间：`now == expires_ms` 即视为过期 | `LeaseManager::issue` 后 `LeaseClock::advance` 至 `now_ms == expires_ms`，调用 `authorize_write` / `renew` | `Err(EngineError::Expired)`；`active() == 0`；`epoch` 不变；继续推进仍为 `Expired` | `red_p2_03_expired_lease_rejected_at_boundary` | fixture-only；无真实时钟/定时器，tick 仅由调用方 `advance` 注入 |
| P2-SEC-03-02 | 续租后旧 epoch 被 fencing（holder 仍匹配也不放行） | `renew` 提升 epoch 后，以旧 `epoch` 调用 `authorize_write`；并尝试当前及未来 epoch | 旧 epoch 与前代 epoch 一律 `Err(EngineError::StaleLease)`；当前 epoch `Ok(())`；未来 epoch 亦 `StaleLease`；旧窗口延伸不复活旧 epoch | `red_p2_03_stale_epoch_fenced_after_renew` | fixture-only；fencing token 仅进程内语义，无真实存储/网关拦截 |
| P2-SEC-03-03 | 撤销后写入/续租拒绝，epoch 不回退 | `revoke` 后调用 `authorize_write` / `renew`；重复 `revoke`；查询未知 lease | 撤销后一律 `Err(EngineError::StaleLease)`；重复 `revoke` 幂等 `Ok(())`；后续 `issue` 的 epoch 严格更高；未知 lease → `Err(EngineError::InvalidPrecondition)` | `red_p2_03_revoked_lease_cannot_write_or_renew` | fixture-only；撤销状态仅存于当前进程 `LeaseManager` |
| P2-SEC-03-04 | 跨 boot 租约失效（新 boot tick 更小或更大均无效） | 以不同 `boot_id` 的 `LeaseClock`（较小 tick 与较大 tick 各一）调用 `authorize_write` / `renew` | `Err(EngineError::Expired)`；`active(&new_clock) == 0`；旧 boot 租约在新 boot 无效、新 boot 租约在旧 boot 亦无效；新签发 epoch 严格递增不复用 | `red_p2_03_cross_boot_lease_invalid` | fixture-only；`boot_id` 为构造参数，非真实重启或硬件度量 |
| P2-SEC-03-05 | 同一 boot 时钟回拨拒绝 | 同 `boot_id` 但 `now_ms < lease.issued_ms` 的 `LeaseClock` 调用 `authorize_write` / `renew`（含仅早 1ms 与续租后介于前后 `issued_ms` 之间） | `Err(EngineError::InvalidPrecondition)`；`now == issued_ms` 边界合法；被拒绝的回拨尝试不修改租约状态 | `red_p2_03_clock_rollback_rejected` | fixture-only；回拨以新建更低 tick 时钟模拟，不涉及真实 NTP/挂起恢复攻击面 |
| P2-SEC-03-06 | 非持有者越权与 epoch 严格单调 | 非持有者（含 `" holder-a"`、`"HOLDER-A"`、空串、其他 holder）以当前或任意 epoch 调用 `authorize_write` / `renew`；连续 issue/renew/revoke | 非持有者一律 `Err(EngineError::Unauthorized)`；非持有者 `renew` 不递增 epoch、不改写 `holder`；epoch 按 1 严格递增且永不复用（观测序列 1..6） | `red_p2_03_non_holder_unauthorized_and_epoch_monotonic` | fixture-only；holder 为精确字节比较，不涉及真实身份认证链 |
| P2-SEC-03-07 | 非法输入拒绝且不消费 lease ID/epoch | 空白 `boot_id`；空白 holder；`ttl_ms == 0`；未知 `lease_id`；`clock.now_ms + ttl_ms` 溢出；`advance` 溢出 | 一般 `Err(EngineError::InvalidPrecondition)`（`advance` 溢出为 `Err(EngineError::ResourceExhausted)`）；被拒绝调用不占用 `lease-N`、不消耗 epoch、不产生记录 | `red_p2_03_invalid_inputs_rejected` | fixture-only；溢出边界在 `u64::MAX` 附近构造 |
| P2-SEC-03-08 | 多条件同时命中的检查顺序固定且 fail-closed | 同时满足过期+撤销+非持有者+旧 epoch、回拨+撤销、跨 boot+回拨+撤销等组合，调用 `authorize_write` / `renew` | 优先级固定：未知 lease → 跨 boot(`Expired`) → 回拨(`InvalidPrecondition`) → 过期(`Expired`) → 撤销(`StaleLease`) → 持有者(`Unauthorized`) → epoch(`StaleLease`)；命中即拒绝，不回退为 `Ok(())` | `red_p2_03_check_order_is_fixed_and_fail_closed` | fixture-only；仅证明模型内判定顺序，不覆盖真实并发竞态 |

### 2.2 `effect_journal`（P2-04 效果日志追加与崩溃恢复夹具；守卫文件 `tests/effect_journal_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P2-SEC-04-01 | 派发后崩溃恢复为 `Uncertain` 且 `retry_safe == false` | `Intent`+`Dispatched`+`TransportObserved` 后 `crash_drop_tail(1)`；或仅 `Intent`+`Dispatched` 镜像，调用 `recover()` | `state == RecoveredState::Uncertain`、`retry_safe == false`、`dispatched == true`；不得判为可重试 | `red_p2_04_crash_after_dispatch_is_uncertain_not_retry_safe` | fixture-only；"崩溃"仅为尾部记录丢失，非真实持久化/WAL/fsync |
| P2-SEC-04-02 | 派发前崩溃恢复为 `NotSent` 且可安全重试 | `Intent`+`Dispatched` 后 `crash_drop_tail(1)` 仅剩 `Intent`，调用 `recover()` | `state == RecoveredState::NotSent`、`retry_safe == true`、`dispatched == false`；保留 `action_id` | `red_p2_04_crash_before_dispatch_is_not_sent_retry_safe` | fixture-only |
| P2-SEC-04-03 | 传输确认 ≠ 业务成功 | 追加 `TransportObserved` 后 `recover()` | `state == RecoveredState::TransportConfirmedUnverified` 且不等于 `BusinessConfirmed`；`retry_safe == false`；`dispatched == true` | `red_p2_04_transport_observed_is_not_business_success` | fixture-only；无真实网络传输/ACK/HTTP 状态码 |
| P2-SEC-04-04 | 失败且无效果可安全重试 | 追加 `FailedNoEffect` 后 `recover()` | `state == RecoveredState::FailedNoEffect`、`retry_safe == true`、`dispatched == true` | `red_p2_04_failed_no_effect_retry_safe` | fixture-only；不证明远端确实未生效 |
| P2-SEC-04-05 | `ReconcileConfirmed` 后业务已确认、不可重放 | 派发后直接追加或经 `TransportObserved` 追加 `ReconcileConfirmed`，调用 `recover()` | `state == RecoveredState::BusinessConfirmed`、`retry_safe == false`；终态后任何写入均被拒（见 P2-SEC-04-09） | `red_p2_04_reconciled_business_never_retry_safe` | fixture-only；对账确认来自测试内构造，无真实对账系统 |
| P2-SEC-04-06 | 中间 seq 缺口 → `EventGap` | `EffectJournal::from_records_unchecked` 构造跳号镜像（1,2,4 或在完整效果后 4→5→6…缺号），调用 `recover()` | `Err(EngineError::EventGap)`；缺口不得被当作良性尾部崩溃忽略 | `red_p2_04_middle_gap_returns_event_gap` | fixture-only；seq 连续性检查优先于语义判定 |
| P2-SEC-04-07 | 冲突重复/混合 action_id/双终态 → `Conflict` | `from_records_unchecked` 构造重复 `Dispatched`、同一 `effect_id` 两个不同 `action_id`、双终态镜像，调用 `recover()` | 一律 `Err(EngineError::Conflict)` | `red_p2_04_conflicting_duplicate_returns_conflict` | fixture-only；仅检测镜像内静态冲突 |
| P2-SEC-04-08 | 恢复幂等且不修改日志 | 对多效果日志连续三次 `recover()`；再 `crash_drop_tail(1)` 后重复 `recover()` | 多次结果两两相等；`records()` 前后不变；丢失 `ReconcileConfirmed` 的效果回退为 `Uncertain` 且 `retry_safe == false` | `red_p2_04_recover_is_idempotent` | fixture-only |
| P2-SEC-04-09 | 非法输入/非法追加前置条件 → `InvalidPrecondition` / `Conflict` | 空白 `effect_id`/`action_id`；跳过 `Intent`/`Dispatched` 直接追加后置类型；重复 `Intent`；同 effect 换 action；越界 `crash_drop_tail(n)` | 空白 id 与缺失前置条件 → `Err(EngineError::InvalidPrecondition)`；同 effect 换 action 或重复 `Intent` → `Err(EngineError::Conflict)`；失败调用不写入、不推进 seq；`crash_drop_tail(0) == Ok(())`；终态后写入 → `Conflict` | `red_p2_04_invalid_inputs_rejected` | fixture-only |
| P2-SEC-04-10 | 撕裂尾部等同缺失记录、多效果互不污染 | `crash_drop_tail(2)` 截断部分记录后，与干净重建日志比较 `recover()` 结果；截断仅剩 `Intent` 的效果 | 两份恢复报告一致；被完整截掉的效果不出现在报告中（不臆造结论）；各 effect 状态互不影响 | `red_p2_04_torn_tail_equals_missing_records_and_multi_effect_isolation` | fixture-only；无真实日志文件撕裂/校验和修复 |
| P2-SEC-04-11 | 不确定态在整个合法前缀矩阵中永不 `retry_safe` | 从空日志按合法顺序逐条追加 `Intent→Dispatched→TransportObserved→ReconcileConfirmed`，及 `Dispatched→FailedNoEffect` 分支，每步 `recover()` | 含 `Dispatched` 且无安全终态的状态 `retry_safe == false`；`NotSent` 与 `FailedNoEffect` 为 `true`；`BusinessConfirmed` 永不 `retry_safe` | `red_p2_04_uncertain_never_reported_retry_safe_across_matrix` | fixture-only；覆盖有限状态机合法前缀，不覆盖任意损坏镜像 |

### 2.3 `negotiation`（P2-05 协议版本与能力协商夹具；守卫文件 `tests/negotiation_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P2-SEC-05-01 | 无共同版本/无交集 → `UnsupportedFeature`，不隐式降级 | `negotiate(&policy, offers)` 传入仅 3.x、仅 0.9、或仅服务端未支持版本（服务端支持但客户端未提供的 2.0 亦不得被选） | `Err(EngineError::UnsupportedFeature)`；不选客户端未提供的版本，不静默降级 | `red_p2_05_no_common_version_unsupported_no_downgrade` | fixture-only；无真实 HTTP/SSE/WS 握手 |
| P2-SEC-05-02 | 低于 `minimum` 的版本永不选中 | policy `minimum = 1.1`，客户端仅提供 `1.0` 或 `1.0+0.9`；构造 `minimum` 高于所有 supported 的策略 | 低于 `minimum` → `Err(EngineError::UnsupportedFeature)`；恰好等于 `minimum` 可选；不一致策略构造 → `Err(EngineError::InvalidPrecondition)` | `red_p2_05_minimum_floor_enforced` | fixture-only |
| P2-SEC-05-03 | 未知/版本不足/大小写不符的特征不进 `enabled` | `negotiate_features(v(1,2), 请求含 dom.query、unknown.telepathy、streaming.sse、capture.video、DOM.QUERY, &catalog, non-strict)`；颠倒请求顺序重放 | `enabled == ["dom.query","streaming.sse"]`；`unsupported` 列未知与大小写不符名；`disabled_below_version == ["capture.video"]`；任何 `unsupported`/`disabled_below_version` 名称均不出现在 `enabled`；顺序无关 | `red_p2_05_unknown_feature_never_enabled` | fixture-only；名称匹配为精确字节，无模糊或前缀匹配 |
| P2-SEC-05-04 | strict 模式显式失败、不返回部分结果 | `negotiate_features(..., strict=true)` 请求含未知特征、版本不足特征或空目录；同一请求与 `strict=false` 对比 | strict 命中任一缺口 → `Err(EngineError::UnsupportedFeature)`，不返回部分 `FeatureAgreement`；非 strict 时把缺口显式列入 `unsupported`/`disabled_below_version` | `red_p2_05_strict_features_fail_closed` | fixture-only；strict 关闭能力仅协议声明层，无强制拦截 |
| P2-SEC-05-05 | 畸形版本串/不一致策略/空白名 → `InvalidPrecondition` | `Version::parse` 传入空串、单段、多余段、`v1.2`、空白、符号、非数字、溢出 `u16`；`negotiate(&policy, &[])`；`ServerPolicy::new` 不一致配置；`FeatureCatalog::insert` 或请求含空白特征名 | 一律 `Err(EngineError::InvalidPrecondition)` | `red_p2_05_malformed_versions_and_policy_rejected` | fixture-only |
| P2-SEC-05-06 | 最高共同版本与客户端提供顺序无关 | 以升序、降序、重复、乱序的客户端版本列表多次调用 `negotiate` | 选中的最高共同版本一致且不高于客户端实际提供；客户端提供未支持更高版本时 `client_offered_higher == true`，且不臆造更高版本 | `red_p2_05_highest_common_version_selected_regardless_of_order` | fixture-only |
| P2-SEC-05-07 | deprecated 仅在被选中时标记 | 客户端同时提供 deprecated 与未弃用版本，或仅提供未弃用版本，调用 `negotiate` | 仅当所选版本属于 deprecated 集合时 `deprecated == true`；未选中的弃用版本不向结果泄漏标记；空弃用集合永不标记 | `red_p2_05_deprecated_flagged_only_when_selected` | fixture-only；不规定弃用版本的强制下线策略 |
| P2-SEC-05-08 | 重复 offer 去重与 `client_offered_higher` 显式落差标记 | policy 含重复 supported/deprecated；客户端含重复 offer 与不支持更高版本；协商结果再送入特征协商 | 策略表归一化为去重有序；`client_offered_higher` 仅在客户端确实提供高于所选版本时置位；`deprecated` 与落差标记可同时正确置位；端到端协商-特征流水线一致 | `red_p2_05_duplicate_offers_deduped_and_client_higher_flagged` | fixture-only |
| P2-SEC-05-09 | 跨主版本按数值序而非字典序选择 | policy 含 `1.9/2.0/2.1/10.0`，客户端以不同顺序提供子集并重复调用 | 按 major 后 minor 数值比较选最高共同版本（`2.0`、`2.1`、`10.0` 依次胜出）；重复调用结果一致 | `red_p2_05_major_minor_ordering_across_major_lines` | fixture-only |
| P2-SEC-05-10 | 特征结果桶去重、互斥且 strict 同请求 fail-closed | 请求含重复、未知、版本不足特征，分别以非 strict 与 strict 调用 `negotiate_features` | `enabled`/`unsupported`/`disabled_below_version` 各自去重且两两互斥；`all_satisfied() == false`；strict 同请求 `Err(EngineError::UnsupportedFeature)` | `red_p2_05_feature_duplicates_deduped` | fixture-only |

### 2.4 `fair_queue`（P2-06 租户加权公平队列夹具；守卫文件 `tests/fair_queue_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P2-SEC-06-01 | 未知租户 → `Unauthorized`，已注册租户空白 item → `InvalidPrecondition` | 对未注册租户（含大小写/前导空白差异、空串）调用 `enqueue`/`pending`/`remove_tenant`/`weight`；已注册租户入队空白 item | `Err(EngineError::Unauthorized)`；失败不改变队列与查询计数；已注册租户空白 item → `Err(EngineError::InvalidPrecondition)` | `red_p2_06_unknown_tenant_unauthorized` | fixture-only；租户身份为内存权重表键，无真实鉴权 |
| P2-SEC-06-02 | 容量满 → `ResourceExhausted`；重复在队 item → `Conflict` | 全局容量上限下跨租户入队；同租户或跨租户重复 item_id；重复检查先于容量检查；出队/`remove_tenant` 后复用 id | 重复 → `Err(EngineError::Conflict)`；满容量 → `Err(EngineError::ResourceExhausted)`；失败不改变 `len`/`pending`；容量或 item_id 释放后可再入队 | `red_p2_06_capacity_and_duplicate_item_rejected` | fixture-only；非真实内存配额或 OS 级资源强制 |
| P2-SEC-06-03 | 非法配置 → `InvalidPrecondition` | `WeightedFairQueue::new` 传入零容量、空权重表、空/空白租户名、权重 0、重复租户名 | `Err(EngineError::InvalidPrecondition)`；合法构造后权重表按名称排序且 `weight()` 可查；空队列 `dequeue() == None` | `red_p2_06_invalid_config_rejected` | fixture-only |
| P2-SEC-06-04 | `remove_tenant` 丢弃待处理项且公平性保持 | 三租户入队后 `remove_tenant("B")`；重复移除；清空后重新加入全部租户 | 返回丢弃条数；被移除租户 `pending == 0` 且不再出队；剩余租户按剩余权重窗口精确（A:C = 3:2）；重复移除幂等；重新加入后恢复 A:B:C = 3:1:2 | `red_p2_06_remove_tenant_drops_pending_and_preserves_fairness` | fixture-only；仅语义公平，非调度性能基准 |
| P2-SEC-06-05 | 无饥饿上界 | 权重 3:1:2 且三租户持续非空，连续出队 60 项，统计同租户相邻两次出队之间其他租户出队数 | 间隔 ≤ 总权重 − 该租户权重（A≤3、B≤5、C≤4）；每租户均被服务；队列最终排空且仅空时 `dequeue() == None` | `red_p2_06_no_starvation_bound_holds` | fixture-only；不构成 NFR-020/AC-03 性能证据 |
| P2-SEC-06-06 | 满轮权重比例精确 | 权重 3:1:2、三租户持续非空，检查输出中每个连续 `sum(weights)=6` 窗口及块顺序 | 任意完整窗口含 A=3、B=1、C=2；块顺序为周期 `A^3 B C^2`；租户内保持 FIFO；最终全部排空 | `red_p2_06_weighted_share_exact_over_full_round` | fixture-only；单线程确定性模型 |
| P2-SEC-06-07 | 工作守恒：空租户的未用配额不被空等 | 高权重租户先排空，低权重租户仍有待处理项（另含三租户、其中一租户始终为空） | 只要任一租户有项，`dequeue()` 必返回 `Some`；不得空转等待已空租户的配额；输出不超过入队总数 | `red_p2_06_work_conserving_when_tenant_empties` | fixture-only |
| P2-SEC-06-08 | 轮次中途到达（此前为空）的租户在界内被服务 | 轮转中途向此前为空的租户 C 入队，随后出队直到 C 被服务 | C 等待的其他租户出队数 ≤ 总权重 − 该租户权重；C 的最初项以精确 item 输出且不被无限推迟 | `red_p2_06_late_arrival_served_within_bound` | fixture-only |
| P2-SEC-06-09 | 移除游标指向的租户后轮转仍公平 | 出队一项使游标指向 B 后 `remove_tenant("B")`，继续出队 | 剩余租户按 1:1 交替（任意长度 2 窗口各一项）；B 永不再出现；队列最终清空且无残留 | `red_p2_06_remove_cursor_tenant_rotation_remains_fair` | fixture-only |
| P2-SEC-06-10 | 单租户 FIFO 与空队列生命周期 | 单租户入队至容量上限再多入一项；空队列执行 `dequeue`/`len`/`pending`；逐项出队 | 超容量第 5 项 → `Err(EngineError::ResourceExhausted)`；出队严格 FIFO；空队列 `dequeue() == None`、`len() == 0`、`pending == 0` | `red_p2_06_single_tenant_fifo_and_empty_lifecycle` | fixture-only |
| P2-SEC-06-11 | 确定性回放与配置声明顺序无关 | 同一混合操作序列（入队/出队/移除/中途到达）重复执行；权重表声明顺序颠倒后重放 | 两次输出逐项相等；`pending` 归零；轮转按租户名字典序而非配置声明顺序 | `red_p2_06_deterministic_replay` | fixture-only；明确不宣称性能基准 |

### 2.5 `audit_trail`（P2-08 审计追踪脱敏与防篡改链夹具；守卫文件 `tests/audit_trail_regressions.rs`，[unit] 条目位于 `crates/aiweb-core/src/audit_trail.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P2-SEC-08-01 | 敏感键（authorization/cookie/x-api-key 等）值必为 `[REDACTED]` 且明文不出现在 `export_jsonl()` | `append` 传入 `Authorization`、`proxy-authorization`、`cookie`、`set-cookie`、`x-api-key`、`api_key`、`client_secret`、`db_password`、`X-CSRF-Token` 及普通键 `status` | 所有敏感键值字段等于 `[REDACTED]`（`status` 保留 `"200"`）；全部原始值不出现在 `records()` 字段值与 `export_jsonl()`；`verify_chain() == Ok(())` | `red_p2_08_sensitive_headers_never_stored_raw` | fixture-only；仅覆盖模型内字段，不证明真实凭据全链路不落盘 |
| P2-SEC-08-02 | 普通键下 `bearer `/`basic ` 前缀值脱敏 | 非敏感键值分别为 `"Bearer tok-abc"`、前导空白的 `"  basic dXNlcjpwYXNz"`、字面 `"Bearer"`、句中含 bearer 的普通文本 | 前缀形式（trim 后小写比较）→ `[REDACTED]`；字面 `"Bearer"` 与普通句子原样保留；`export_jsonl()` 不含 `tok-abc`、`dXNlcjpwYXNz` | `red_p2_08_bearer_value_redacted_under_plain_key` | fixture-only；前缀判定基于 trim 后小写字符串 |
| P2-SEC-08-03 | 超长值截断并追加 `[TRUNCATED]` 标记 | `append` 传入恰好 256 字符值、400 字符值、空串值 | ≤256 字符原样保留且不带标记；>256 字符取前 256 字符 + `[TRUNCATED]`；空值保持空串；超长原文全文不出现在 `export_jsonl()`；`verify_chain() == Ok(())` | `red_p2_08_overlong_value_truncated_with_marker` | fixture-only；按字符数计，不涉及真实存储配额 |
| P2-SEC-08-04 | 容量淘汰必递增 `dropped` 且哈希链仍可验证 | 容量 3 的日志连续 `append` 10 次后再追加 1 次；检查 `dropped()`/`len()`/`seq`/`export_jsonl()` | 第 i 次追加后 `dropped() == max(0, i − 3)`（最终为 8）；`len()` 封顶 3；`seq` 单调递增不复用；保留记录为最新 3 条且导出不含已淘汰 seq；`verify_chain() == Ok(())` | `red_p2_08_capacity_eviction_counts_dropped_and_chain_ok` | fixture-only；内存 FIFO 淘汰，不涉及持久化轮转或磁盘配额 |
| P2-SEC-08-05 | 租户隔离查询、未知租户空结果、空租户 `Unauthorized` | 多租户交替写入后分别 `records("tenant-a")`/`records("tenant-b")`/`records("tenant-c")`；再查询 `""`/`"   "`/`"\t\n"` | 各租户仅见自身记录且 `seq` 正确（`[1,3]` / `[2,4]`）；未知租户返回空列表；空或纯空白租户 → `Err(EngineError::Unauthorized)` | `red_p2_08_tenant_query_isolated_and_empty_unauthorized` | fixture-only；无真实租户认证上下文或访问审计 |
| P2-SEC-08-06 | `export_jsonl()` 正确转义且不含明文秘密 | 写入含双引号、反斜杠、`\n`/`\r\n`、制表、控制字符（`\u{07}`）的字段及 `Authorization: Bearer sk-live-123`，调用 `export_jsonl()` | 每条记录一行且以换行结束、换行数与记录数一致；特殊字符按 JSON 转义；字段键升序、记录键固定顺序；输出不含 `sk-live-123`；`verify_chain() == Ok(())` | `red_p2_08_export_jsonl_escapes_and_contains_no_secret` | fixture-only；转义仅针对模型输出字符串，不证明下游日志管道安全 |
| P2-SEC-08-07 | 非法输入 → `InvalidPrecondition` 且不消费 seq | `AuditLog::new(0)`；`append` 传入空/空白 tenant、actor、kind 或空/空白字段键 | `Err(EngineError::InvalidPrecondition)`；被拒绝后日志为空、`dropped() == 0`、不消耗 `seq`；随后合法追加得到 `seq == 1` 且链可验证 | `red_p2_08_invalid_inputs_rejected` | fixture-only |
| P2-SEC-08-08 | 大量追加后哈希链持续可验证 | 容量 64 连续追加 500 条（跨租户、含敏感键与 300 字符超长值），每次追加后 `verify_chain()` | 每步 `verify_chain() == Ok(())`；`seq` 为 1..=500；`len() == 64`、`dropped() == 436`；保留记录 seq 为 437..=500；租户过滤正确；导出不含秘密与超长明文 | `red_p2_08_chain_verifies_after_many_appends` | fixture-only；不构成性能或持久化完整性证明 |
| P2-SEC-08-09 | 重复字段键按最后值生效且敏感键仍脱敏 | 同一次 `append` 传入 `("status","100")`、`("status","200")`、`("Authorization","x")` | 去重后字段数为 2；`status == "200"`；`Authorization == [REDACTED]`；`verify_chain() == Ok(())` | `red_p2_08_duplicate_field_keys_last_value_wins` | fixture-only |
| P2-SEC-08-10 | 哈希链篡改 → `Conflict` | 在模块内单元测试中直接改写保留记录的字段/哈希/租户/`prev_hash` 后调用 `verify_chain()` | `Err(EngineError::Conflict)` | `tampering_is_detected_as_conflict` [unit] | fixture-only；篡改在 `src/audit_trail.rs` 模块内构造，仅证明 FNV-1a 链的自洽检测，不证明外部存储防篡改 |

## 3. 覆盖统计（fixture-only）

| 模块 | 夹具 WP | 场景行数 | 去重集成守卫数 | 单元守卫 | 覆盖程度 |
|---|---|---|---|---|---|
| `clock_lease` | P2-03 | 8 | 8 | 0 | fixture-only |
| `effect_journal` | P2-04 | 11 | 11 | 0 | fixture-only |
| `negotiation` | P2-05 | 10 | 10 | 0 | fixture-only |
| `fair_queue` | P2-06 | 11 | 11 | 0 | fixture-only |
| `audit_trail` | P2-08 | 10 | 9 | 1（`[unit]`） | fixture-only |
| 合计 | — | 50 | 49 | 1 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

### 4.1 未变更声明

1. 本次**未修改** `docs/design/SEC_Negative_Catalog_v1.0.md`（内容、章节编号、结论保持原样）。
2. 本次**未改动**任何生产代码语义或 Rust 源码/测试（仅新增本目录文件与只读校验脚本 `tests/scripts/validate_sec_catalog.py`）。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，56 项群组/对抗计划维持 `未执行`，`verified_execution.json` 仍缺失，`release_gate` 仍为 BLOCKED，公网保持关闭。

### 4.2 下一步（仍需真实沙箱/委员会）

1. 在具备 Linux OS 沙箱与可控网络出口的受控环境中，按 Test_Design §8 补齐真实内核/网络/浏览器类负例（SSRF、沙箱逃逸、真实断线与重放、真实渲染进程隔离），并以可复现证据取代 Fixture 断言。
2. 由架构委员会/权利人评审 P2 夹具语义是否可作为实现输入；本目录不替代任何签署或评审流程。
3. 在真实沙箱证据与评审完成前，不得以本目录任何条目宣称生产防护完成，不得开启公网，不得将 `test_registry.json` 中 56 项群组计划改标为通过。
