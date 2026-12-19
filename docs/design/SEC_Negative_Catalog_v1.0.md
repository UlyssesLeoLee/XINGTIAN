# AIPWE — SEC 负例目录（Fixture 覆盖映射 + 缺口清单）v1.0

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-001 |
| date | 2026-12-19 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/Test_Design_UT_IT_ST_v1.0.md` §8（SEC 对抗式测试设计）、§11–12；`tests/results/test_registry.json`（56 项群组计划） |
| 工作包 | P1-13「群组计划追踪刷新与 SEC 负例目录」 |

## 0. 目录性质声明（必读）

1. 本目录是 **"SEC 负例场景 → 现有 Fixture 守卫映射 + 真实环境缺口清单"**，用于追踪哪些对抗场景已有 Fixture 级回归守卫、哪些仍完全无证据。**本目录不是安全验收，不构成任何 SEC 群组计划的通过依据。**
2. 所有列出的守卫均为受控 Rust Fixture 测试（无真实浏览器、无 OS 沙箱、无真实网络）。Fixture 单测/集成红测通过 **不等于** 群组计划通过；`test_registry.json` 中 56 项群组/对抗计划的 `status` 全部保持 `未执行`。
3. 对齐 Test_Design §8 红线：**未构建 OS 安全隔离时，任何安全负例的 Fixture 通过都不允许宣称生产防护完成。** 本机为 Windows（`tests/scripts/probe_platform.py` 实测 `sandbox_available: false`），Linux 沙箱类负例在本环境无法执行。
4. 表中函数名均已逐一与 `crates/aiweb-core/tests/` 下真实文件核对（截至 2026-12-19 本分支）；路径缩写 `tests/` = `crates/aiweb-core/tests/`。
5. 覆盖程度定义：`fixture-only` = 仅有内存 Fixture 断言；`部分` = Fixture 断言 + 参考 oracle/入口脚本，但离真实环境验收仍有实质缺口；`无守卫（仅计划）` = 尚无任何可执行负例。

## 1. 场景映射表

### 1.1 跨租户访问 / 资源复用（DD-045/077；RED-BD-024/025、RED-DD-005）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/context_regressions.rs::cross_tenant_context_handle_is_rejected`；`tests/storage_key_regressions.rs::cross_tenant_read_rejected` / `cross_site_isolation` / `destroyed_partition_leaves_zero_residual`；`tests/page_regressions.rs::cross_tenant_resolve_is_unauthorized` / `one_thousand_page_lifetimes_never_reuse_realm_tokens`；`tests/adversarial_regressions.rs::adversarial_scoped_drop_does_not_cross_tenants`；`tests/red_regressions.rs::red_bd_024_identity_cannot_cross_channel` | fixture-only | 真实 cookie/cache/JS memory 残留清零、存活脚本进程不跨租户复用（RED-BD-025 仍为设计计划）；共享缓存泄露认证内容（RED-DD-005 仍为设计计划）；需真实渲染进程与 Context Pool。 |

### 1.2 陈旧句柄 / 代际重放（DD-034/068；IT-BD-008、RED-DD-001/012）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/context_regressions.rs::destroyed_context_handle_is_invalid` / `forged_generation_is_stale_snapshot` / `generation_increases_monotonically_per_tenant_site`；`tests/page_regressions.rs::navigation_invalidates_old_handle_and_bumps_page_generation` / `document_replacement_bumps_epoch_but_not_page_generation` / `destroyed_page_handle_is_expired_and_stale_epoch_is_rejected`；`tests/snapshot_regressions.rs::diff_across_page_generation_is_rejected` / `diff_across_page_or_epoch_is_rejected` / `diff_across_boot_is_expired`；`tests/storage_key_regressions.rs::stale_context_generation_cannot_read`；`tests/red_regressions.rs::red_dd_001_form_revision_stale_cas` / `red_dd_012_monotonic_clock_boot_id_blocks_reuse`；`tests/types_ports_regressions.rs::generation_is_monotonic` / `cross_boot_clock_readings_are_rejected` | fixture-only | 真实导航/跨文档代际失效与跨宿主迁移时钟（RED-BD-020 仍为设计计划）；无真实 DOM/进程重启，BootStamp 仅 Fixture 注入。 |

### 1.3 不确定效果盲重放 / 确认级别误导（DD-073/074；RED-BD-022/028、RED-DD-002/008）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/r0_r1_regressions.rs::red_r1_task_state_orthogonal_to_effect_state` / `red_r1_uncertain_effect_cannot_be_upgraded_without_proof` / `red_r1_cancel_tree_preserves_child_uncertain_effects` / `red_r1_action_status_never_claims_business_success_from_transport`；`tests/adversarial_regressions.rs::adversarial_uncertain_effect_never_retry_safe` / `adversarial_http_200_is_not_business_success`；`tests/red_regressions.rs::red_dd_002_multiple_effects_per_action_never_conflated` / `red_dd_008_http_200_not_business_confirmation` / `red_bd_028_cancel_does_not_erase_uncertain_effect`；`tests/error_code_regressions.rs::wp205_effect_uncertain_is_409_query_status_never_replay` | fixture-only | 真实 TCP 断线/重试注入与 read_only 页面自发 POST/Beacon/WS（RED-BD-022 仍为设计计划）；需 Network Broker 与真实网络出口。 |

### 1.4 越权错误码语义与预算拒绝（DD-036 v1.1；RED-DD-015）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/adversarial_regressions.rs::adversarial_unauthorized_maps_to_permission_denied`（403≠401，NoRetry）；`tests/error_code_regressions.rs::wp205_stale_snapshot_is_409_reread_and_replan` / `wp205_unsupported_feature_is_422_no_retry` / `wp205_resource_exhausted_is_429_respect_retry_after` / `wp205_event_gap_is_409_reread_and_replan` / `wp205_v11_codes_have_public_contract`；`tests/red_regressions.rs::red_dd_015_capacity_rejection` | fixture-only | 真实 HTTP 控制面的鉴权失败/限流路径（RED-BD-027 fail-closed 启动仍为设计计划）；OS 级资源强制（RED-BD-029）无证据。 |

### 1.5 事件流越 barrier / 跨租户游标（DD-037/075；RED-DD-011、RED-BD-030）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/adversarial_regressions.rs::adversarial_resume_never_replays_post_barrier_events` / `adversarial_resume_rejects_cursor_without_barrier`；`tests/event_cursor_regressions.rs::red_dd_007_multi_stream_resume_watermarks` / `red_dd_007_old_cursor_gap_forces_scope_resync` / `red_dd_007_cross_tenant_cursor_is_unauthorized` / `red_dd_007_scope_and_policy_change_rejected` / `red_dd_007_notification_seq_is_not_processed_watermark`（注：函数前缀为历史命名，语义对应多流游标/RED-DD-011 场景族）；`tests/red_regressions.rs::red_dd_011_old_cursor_must_report_gap` | fixture-only | 真实 SSE 断线重连、seq Gap 与游标过期后的授权全量恢复（RED-BD-030 仍为设计计划）。 |

### 1.6 空身份 / 身份伪造（DD-076；RED-BD-024）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/adversarial_regressions.rs::adversarial_context_rejects_empty_identity`；`tests/types_ports_regressions.rs::empty_identifiers_are_rejected`；`tests/storage_key_regressions.rs::empty_partition_key_rejected`；`tests/locator_regressions.rs::empty_descriptor_rejected`；`tests/red_regressions.rs::red_bd_024_identity_cannot_cross_channel` | fixture-only | AuthenticatedPrincipal 从已验证令牌服务端派生（真实 token 签发/校验链）未实现；IPC 伪造 Renderer 身份（RED-DD-014 仍为设计计划）。 |

### 1.7 Locator 歧义 / 陈旧（DD-069；RED-DD-007、RED-BD-020/021）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/locator_regressions.rs::zero_match_rejected` / `ambiguous_multi_match_rejected` / `stale_resolved_locator_after_mutation` / `removed_node_fails_closed_and_no_dispatch_on_reject`；`tests/red_regressions.rs::red_dd_007_dynamic_locator_replacement_and_uniqueness` | fixture-only | 真实 hit-test/actionability（可见/稳定/可点击）与 React/Vue 重渲染替换（RED-BD-021 仍为设计计划）；无真实 DOM，ADR-RED-002 未冻结（见文件头声明）。 |

### 1.8 CAS 并发双写（DD-012/068；IT-BD-007、RED-DD-010）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/locator_regressions.rs::strict_cas_version_mismatch_rejected` / `concurrent_double_write_single_winner`；`tests/snapshot_regressions.rs::concurrent_versions_conflict_without_total_order` / `read_footprint_detects_double_write`；`tests/red_regressions.rs::red_dd_010_five_readers_two_writers_conflict_free` | fixture-only | 文件头明确声明"并发"为对单一仲裁器的**顺序提交模拟**；真实多线程/多进程竞态、跨 Frame 原子性误读（RED-DD-006 有 `tests/red_regressions.rs::red_dd_006_cross_frame_atomic_claim_is_not_supported` 的能力拒绝守卫，但真实跨 Frame 行为无证据）。 |

### 1.9 幂等键复用（DD-074；RED-BD-023）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/locator_regressions.rs::idempotency_key_reuse_rejected`；`tests/red_regressions.rs::red_bd_023_idempotency_key_is_tenant_scoped` | fixture-only | 真实 HTTP 202 回执丢失后 GET 对账路径；同键不同 payload 409 的线上验证。 |

### 1.10 SSRF / 网络出口 / 跨源响应（DD-042/048/072/078；SEC-BD-006、RED-BD-026、RED-DD-003/004）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/red_regressions.rs::red_dd_003_revoked_lease_cannot_authorize_outbound`（失效租约的出口授权拒绝，仅策略判定 Fixture） | 部分（仅策略判定层） | **真实网络负例在本环境无法执行**：DNS rebinding、redirect/代理逐跳重评估、禁止 IP 连接、cross-site iframe 敏感响应分发（RED-BD-026、RED-DD-004 仍为设计计划）；SEC-BD-006 保持未执行。 |

### 1.11 沙箱逃逸 / OS 隔离（DD-046/064；SEC-BD-006、RED-BD-029）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| 无直接负例守卫。`tests/stress_fixture.rs::fixture_1000_context_lifetimes` / `fixture_8_16_32_reader_concurrency` 为 ignored 的负载入口，不构成沙箱证据；`tests/scripts/probe_platform.py` 实测 Windows `sandbox_available: false` | 无守卫（仅计划） | **Linux OS 沙箱负例（人造逃逸、while(true)/FD/PID 疲劳/强制 OOM 的进程树回收）在本环境无法执行**；RED-BD-029 保持未执行；DD-046 规定 Linux 沙箱测试未通过不得开启公网。 |

### 1.12 凭证泄露 / 残留与审计脱敏（DD-035/051；RED-BD-025、RED-DD-005/013）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/storage_key_regressions.rs::destroyed_partition_leaves_zero_residual` / `cross_tenant_read_rejected`；`tests/context_regressions.rs::one_thousand_context_lifetimes_leave_no_residue` | fixture-only | 真实 cookie/cache/JS memory 标记清零、短期凭证代理、审计脱敏与加密、SQL 跨租户外键与清理（RED-DD-005/013 仍为设计计划）。 |

### 1.13 审批绕过 / 重定向动态目标（DD-050；RED-DD-009）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/red_regressions.rs::red_dd_009_redirect_requires_new_target_approval` | fixture-only | 真实导航跳转、动态目标与审批 token 绑定动作指纹/过期时间的在线验证。 |

### 1.14 Prompt Injection / 恶意页面提权（DD-049；SEC-BD-010、RED-DD-020）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| 无（SEC-BD-010、RED-DD-020 均为设计计划，registry 中 script 为空） | 无守卫（仅计划） | 需真实不可信页面内容、结构化摘要通道与独立 policy gate；本环境无浏览器渲染，无法执行。 |

### 1.15 伪兼容 / 能力门（DD-026/044/063；RED-DD-018、IT-BD-011）

| 已有 Fixture 守卫 | 覆盖程度 | 真实环境缺口 |
|---|---|---|
| `tests/r0_r1_regressions.rs::red_r1_capability_gate_rejects_unsupported_without_fallback`；`tests/error_code_regressions.rs::wp205_unsupported_feature_is_422_no_retry`；参考对照：`tests/playwright/specs/chromium-oracle.spec.ts`（2/2 通过，见 `evidence/chromium_oracle_bootstrap_2026-12-19.md`，**仅 Chromium 参考行为，不证明 aiweb-native 兼容**） | 部分 | 真实 Playwright Bridge conformance 分母与等待条件假通过（RED-DD-018 仍为设计计划）；IT-BD-011 的"已支持 ≥98%"未评估。 |

## 2. 结论（治理红线）

1. **SSRF、沙箱逃逸、真实网络类负例在本环境（Windows、无 OS 沙箱、无真实浏览器/网络出口）无法执行**，对应 SEC-BD-006、SEC-BD-010、RED-BD-022/025/026/027/029/030、RED-DD-004/005/013/014/020 等保持 `未执行`。
2. 本目录列出的全部 Fixture 守卫仅证明**内存模型层不变量未回归**，不证明真实内核/安全/网络防护；**本目录不构成 SEC 验收**。
3. `tests/results/test_registry.json` 中 **56 项群组/对抗计划全部维持 `未执行`**；Chromium oracle 2/2 通过与任何 Fixture 红测通过均不得据此将群组 case 标为 passed。
4. **release gate 保持 BLOCKED**；公网保持关闭，禁止用于不可信公网浏览。