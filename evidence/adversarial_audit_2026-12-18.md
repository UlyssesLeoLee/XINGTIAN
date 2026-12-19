# AIPWE 对抗式审核报告 — 2026-12-18

## 方法
以红队视角对已集成的全部受控 Fixture 源码做证伪式审查：先提出不变量假设，再编写可执行的对抗探针**实际运行**，只有探针失败（真实缺陷）才列入缺陷清单。两波共 7 个探针，4 个确认缺陷。探针随后固化为永久回归 `crates/aiweb-core/tests/adversarial_regressions.rs`（7 项），缺陷修复后全部通过。

## 确认并修复的缺陷（4 项）

### A-1【严重】跨租户分区销毁
- **模块**：`storage_key.rs`
- **缺陷**：`drop_partition(context_generation)` 仅按代际号过滤。代际是 per-(tenant, site) 分配的，因此不同租户可合法地同时处于 gen=1。销毁 tenant-A 的 gen=1 会连带删除 tenant-B 的 gen=1 数据。探针输出：`drop_partition(1) removed=2`，tenant-B 读取由 `Ok([8])` 变为 `Err(Unauthorized)`。
- **影响**：直接违反模块自称的"零残留 / 不跨租户复用"不变量，是跨租户数据破坏。
- **修复**：改为按句柄 `(tenant, site, generation, policy_revision)` 限定的 `drop_partition(&PartitionHandle)`；代际/策略不匹配返回 `StaleSnapshot`，无活动槽返回 `Unauthorized`，绝不触碰其他租户。所有调用方同步更新。

### A-2【中】Context 空身份被接受
- **模块**：`context.rs`
- **缺陷**：`create(tenant, site)` 未校验空字符串，而 `PartitionKey::new` 明确拒绝空 tenant/site。探针确认 `create("", "")` 成功且 `resolve("", &h)` 返回 Ok。
- **影响**：身份校验不一致，可创建匿名 Context，破坏"每个 Context 有明确租户归属"的前提。
- **修复**：`create` 改为返回 `EngineResult<ContextHandle>`，空或纯空白 tenant/site 返回 `InvalidPrecondition`；所有调用方加 `.unwrap()`。

### A-3【中】授权失败被映射为 401 而非 403
- **模块**：`error_codes.rs`
- **缺陷**：`EngineError::Unauthorized` 被映射为 `Unauthenticated`(401)。但该错误实际用于跨租户解引用、伪造身份、策略违例——按 DD §8.6 属 `PermissionDenied`(403)，且 401 会误导客户端刷新凭据。
- **修复**：映射改为 `PermissionDenied`(403)，重试策略仍为 `NoRetry`。

### A-4【严重】游标恢复越过 barrier 重放
- **模块**：`event_cursor.rs`
- **缺陷**：`resume` 只按 watermark 过滤，忽略 cursor 中记录的 per-stream barrier B。探针：B=3 时先发 3 条、发游标、再发 2 条，`resume` 返回 5 条（max_seq=5 > B=3）。
- **影响**：违反 DD §8.5.1「重放限定在 (watermarks, B]，B 之后走 live tail」。后发事件被错误标记为重放积压，且无机制区分 live tail，客户端可能重复处理。
- **修复**：`resume` 将每条流重放上界设为 `cursor.barriers[stream_id]`；缺 barrier 返回 `InvalidPrecondition`（失败关闭）；`barrier < watermark` 返回 `InvalidPrecondition`。

## 审查通过（未发现缺陷）的不变量
- HTTP 200 仅确认传输：`observe_http_response` 后 business 仍为 `Unverified`。
- 不确定效果禁止盲重放：`mark_disconnect` 后再次 `dispatch_once` 返回 `EffectUncertain`。
- `EffectUncertain` 的重试策略为 `QueryActionStatus`，`permits_side_effect_free_retry()==false`。
- Task 终止态不清除 uncertain 效果；取消树无孤儿。
- 严格 CAS 版本向量、Selector 唯一性、跨 boot 时钟拒绝均保持。

## 一致性问题（非代码缺陷）
- README 中 WBS 工作包数 written 43，实际索引 44（WP-2.07 为后补的错误码映射）——已修正为 44。
- README 测试总数 92 未计入新增对抗回归——已更新为 99。

## 修复后验证
- `cargo test --workspace --all-targets`：**99 passed / 0 failed**，2 项 fixture 压力测试按设计 ignored。
- `cargo clippy --workspace --all-targets -- -D warnings`：零告警。
- `cargo fmt --all`：通过。
- `validate_traceability.py` / `validate_wbs.py`：通过；`release_gate.py` 仍 BLOCKED（正确失败关闭）。
- 使用独立 `CARGO_TARGET_DIR` 验证以排除多 worktree 共享缓存的指纹串扰。

## 边界声明
本审核仅覆盖当前受控 Fixture 源码与文档一致性。未审核真实浏览器内核/沙箱/网络（均不存在）；不构成安全认证、WPT 合规或生产放行。`verified_execution.json` 仍不存在，DEC/ADR 未签署，56 项群组计划测试仍为"未执行"。
