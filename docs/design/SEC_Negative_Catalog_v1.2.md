---
document_id: AIPWE-SEC-CAT-003
name: "SEC 负例目录 v1.2（P3 夹具负例场景与守卫映射）"
version: 1.2.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-19
language: zh-CN
supersedes_note: "v1.0（AIPWE-SEC-CAT-001）与 v1.1（AIPWE-SEC-CAT-002）保留为历史记录，不修改"
---

# AIPWE — SEC 负例目录 v1.2（P3 夹具负例场景与守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-003 |
| version | 1.2.0 |
| date | 2026-12-19 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001，历史保留不改）；`docs/design/SEC_Negative_Catalog_v1.1.md`（AIPWE-SEC-CAT-002，历史保留不改）；`docs/WBS_Phase3_v1.0.md` P3-08；`docs/design/Test_Design_UT_IT_ST_v1.0.md` §8、§11–12 |
| 覆盖对象 | P3 七个进程内夹具：`agent_card`（P3-01）、`a2a_task`（P3-02）、`handoff`（P3-03）、`context_budget`（P3-04）、`observation_ref`（P3-05）、`page_ownership`（P3-06）、`experience`（P3-07） |

## 0. 定位声明（必读）

1. 本目录是 **P3 负例场景 → 夹具守卫映射（FIXTURE_COVERAGE_MAP）**，只登记每个进程内夹具对指定非法输入/非法状态转换是否做了显式拒绝、失效或不变量保持。**全部条目均为 `fixture-only`（仅夹具覆盖）；本目录不是安全验收、不是渗透测试、不是沙箱验证、不是协议符合性认证，也不是浏览器兼容结论或竞品对等结论，不构成任何 SEC 群组计划的通过依据。**
2. 表中全部守卫均为受控 Rust Fixture 集成红测（无真实浏览器/DOM/JS 引擎、无 OS 沙箱、无真实网络出口、无真实时钟/线程/随机数/持久化）。Fixture 红测通过 **不等于** 群组计划通过；`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**。
3. 对齐 Test_Design §8 红线：**未构建 OS 安全隔离时，任何安全负例的 Fixture 通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED。
4. 路径缩写：`tests/` = `crates/aiweb-core/tests/`。集成守卫函数名均已逐一与 `crates/aiweb-core/tests/` 下真实文件核对（截至 2026-12-19 本分支），且全部为 `red_p3_*` 集成测试；本目录不引用模块内单元测试名。
5. 覆盖程度定义：`fixture-only` = 仅有进程内内存 Fixture 断言；真实环境（内核/网络/浏览器/持久化/多进程）缺口不因本目录登记而消失。

## 1. 与 v1.0 / v1.1 的关系

- `docs/design/SEC_Negative_Catalog_v1.0.md`（`document_id: AIPWE-SEC-CAT-001`）的原有 15 类场景（§1.1–§1.15）**不重写、不删改、不重编号**；`docs/design/SEC_Negative_Catalog_v1.1.md`（`document_id: AIPWE-SEC-CAT-002`）的 P2 扩展场景（§2.1–§2.5，50 条）同样**不重写、不删改、不重编号**。两者继续作为历史记录保留，其结构、口径与真实环境缺口结论继续有效，本 v1.2 仅作增量补充，引用其章节编号即可。
- v1.2 新增 **P3 扩展场景**（第 2 节，7 个 P3 模块各自独立成表，编号 `P3-SEC-01-xx` 至 `P3-SEC-07-xx`），登记 P3-01..07 夹具的负例语义与守卫映射；v1.0/v1.1 中既有的"fixture-only"或"无守卫（仅计划）"判定不因 v1.2 而升级为真实环境证据。
- v1.2 不改变 v1.0/v1.1 的结论：SSRF、沙箱逃逸、真实网络、真实浏览器隔离类负例在本环境仍无法执行；`RED-*`/`SEC-*` 计划保持 `未执行`。

## 2. P3 扩展场景映射表

> 列说明：`夹具入口/触发` 指被测夹具的公开入口或构造方式；`期望结果` 为错误变体（`EngineError::*`）或行为不变量；`边界说明` 明确该断言只覆盖进程内模型。所有表行均为 `fixture-only`，非安全验收。

### 2.1 `agent_card`（P3-01 Agent Card 清单夹具；守卫文件 `tests/agent_card_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P3-SEC-01-01 | 卡片元数据空/空白或畸形：名称为空或纯空白、描述为空或纯空白、版本号不合 semver（`1.2.3`/`1.0.0`/空/`1`/`v1.0`/`1.x`/带前导空白/`65536.0`）、协议版本畸形（`0.3.1`）、非绝对 URL | `AgentCard::new` 构造畸形卡片；另以合法同形参数对照 | 一律 `Err(EngineError::InvalidPrecondition)`；合法元数据卡片构造成功，字段原样保留 | `red_p3_01_malformed_card_rejected` | fixture-only；仅元数据校验，不发任何网络请求 |
| P3-SEC-01-02 | 非法 URL scheme 与 URL 形态：`javascript:`、`file://`、`data:`、`ftp://`、`ws://`、大写 `HTTP://`、空 host、userinfo、fragment、内嵌空白/换行、前导空白 | `AgentCard::new` 传入各非法 URL；另以带查询串的合法 `https` URL 对照 | 非法 URL 一律 `Err(EngineError::InvalidPrecondition)`；合法 `https` URL 原样保存于 `url()`，不抓取 | `red_p3_01_invalid_url_schemes_rejected` | fixture-only；URL 仅元数据，无 DNS/HTTP 访问 |
| P3-SEC-01-03 | 未知能力 `require`：未知名、大小写不符、带前后空白；以及空白能力查询 | `AgentCard::require`、`AgentCard::supports` | 未知/大小写不符/带空白 → `Err(EngineError::UnsupportedFeature)`；空/纯空白 → `Err(EngineError::InvalidPrecondition)`；`supports` 仅精确匹配返回 `false` | `red_p3_01_unknown_capability_fail_closed` | fixture-only；仅能力名集合查表，无能力探测 |
| P3-SEC-01-04 | 重复 skill id（同一卡片内重复或 trim 后重复）与注册表重复卡片身份（`name`+`version`） | `AgentCard::new` 传入重复技能；`CardRegistry::register` 重复身份（含带空白名称） | 一律 `Err(EngineError::Conflict)`；注册表 `len()` 与既有卡片不变；同 name 不同 version、不同 name 同 version 视为不同身份 | `red_p3_01_duplicate_skill_and_card_conflict` | fixture-only；进程内注册表无持久化/远程发现 |
| P3-SEC-01-05 | 规范 JSON 确定性与转义；capability 集合去重排序与输入顺序无关 | `AgentCard::to_json` 对含引号/反斜杠/换行/制表/回车/控制字符的卡片调用两次；`AgentCard::new` 传入重复/乱序 capability 构造两张等价卡片 | 两次输出逐字节一致；引号/反斜杠/控制字符按 JSON 转义且无裸控制字符；顶层与 skill 键序固定；capability 去重排序且等价卡片 JSON 相等 | `red_p3_01_canonical_json_deterministic_and_escaped`、`red_p3_01_capabilities_sorted_deduped` | fixture-only；非 JSON 解析器或协议序列化验收 |
| P3-SEC-01-06 | 技能发现排序确定且与注册顺序无关；未知技能查询 | `CardRegistry::find_by_skill` 在正序/逆序注册后查询共享技能、独有技能、未知/大小写不符/空白技能 id | 共享技能返回的 `(name, version)` 序列一致且有序；未知/大小写不符/空白 id 返回空列表（非错误） | `red_p3_01_skill_discovery_sorted_deterministic` | fixture-only；仅内存索引排序 |
| P3-SEC-01-07 | 空技能列表、空/空白默认输入输出模式、skill 级空/空白模式、空/空白 capability 条目 | `AgentCard::new` 与 `AgentSkill::new` 分别传入空列表或空白项 | 一律 `Err(EngineError::InvalidPrecondition)` | `red_p3_01_empty_skills_and_modes_rejected` | fixture-only |

### 2.2 `a2a_task`（P3-02 A2A 任务生命周期夹具；守卫文件 `tests/a2a_task_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P3-SEC-02-01 | 终态吸收：`Completed`/`Failed`/`Canceled` 对任意转移与任意动作方法均应拒绝 | `A2aTask::transition`（含转移至自身）以及 `complete`/`fail`/`request_input`/`provide_input`/`start`/`cancel` 在终态任务上调用 | 一律 `Err(EngineError::InvalidTransition)`；任务快照（状态、历史、产物、失败原因）不变 | `red_p3_02_terminal_states_are_absorbing` | fixture-only；进程内状态机，无持久化/事件总线 |
| P3-SEC-02-02 | 转移表外非法转移：同态滞留、回退到 `Submitted`、`Submitted` 直接 `Completed`、`InputRequired` 直接 `Completed` | `A2aTask::transition` 在各状态上调用非法目标态 | `Err(EngineError::InvalidTransition)`；状态与历史不变，失败尝试不追加历史 | `red_p3_02_invalid_transitions_rejected` | fixture-only |
| P3-SEC-02-03 | `InputRequired` 未先恢复 `Working` 直接完成 | `A2aTask::complete` 在 `InputRequired` 上调用；随后 `provide_input` → `complete` 对照 | 直接完成 → `Err(EngineError::InvalidTransition)` 且产物为空；`provide_input` 恢复 `Working` 后可完成，历史顺序精确 | `red_p3_02_input_required_requires_resume_before_complete` | fixture-only |
| P3-SEC-02-04 | 空/空白 artifact 与空/空白 failure reason；参数校验先于状态校验 | `A2aTask::complete` 传入空/空白/换行产物；`A2aTask::fail` 在 Working 与已失败任务上传入空/空白原因 | 空/空白载荷 → `Err(EngineError::InvalidPrecondition)` 且任务不变；合法完成仅一次，二次完成 → `InvalidTransition`；已失败任务空原因 `InvalidPrecondition`、再次非空失败 `InvalidTransition` | `red_p3_02_complete_requires_non_empty_artifact` | fixture-only |
| P3-SEC-02-05 | 取消仅限非终态；终态再次取消与重复取消拒绝 | `A2aTask::cancel` 在 `Submitted`/`Working`/`InputRequired` 与 `Completed`/`Failed` 上调用，取消后再次取消 | 非终态取消成功进入 `Canceled` 并记录历史；重复取消及终态取消 → `Err(EngineError::InvalidTransition)` 且历史长度不变 | `red_p3_02_cancel_allowed_only_non_terminal` | fixture-only |
| P3-SEC-02-06 | 重复 task id 提交（含原任务已终态）；未知 id 的板级转移 | `TaskBoard::submit` 重复提交；`TaskBoard::transition` 对未提交 id | 重复提交 → `Err(EngineError::Conflict)` 且原任务不变（终态任务不被重置）；未知 id → `Err(EngineError::InvalidPrecondition)` 且不创建条目 | `red_p3_02_task_board_duplicate_conflict` | fixture-only；任务看板仅内存映射 |
| P3-SEC-02-07 | 空/空白/含空白 task id 与空产物；历史确定性（失败尝试不留痕） | `A2aTask::new`、`TaskBoard::submit` 传入非法 id；`complete("")`；对照无噪声与含失败尝试调用的完整生命周期 | 非法 id/产物 → `Err(EngineError::InvalidPrecondition)` 且看板为空；两条路径历史逐项一致，仅记录成功转移 | `red_p3_02_empty_task_id_or_artifact_rejected`、`red_p3_02_history_is_deterministic` | fixture-only |

### 2.3 `handoff`（P3-03 人机交接与接管控制权夹具；守卫文件 `tests/handoff_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P3-SEC-03-01 | 交接后 Agent 持旧 epoch 调用；以及持新 epoch 但在用户持有期调用 | `handoff_to_user(1, reason)` 后 `agent_step(1, ...)`/`handoff_to_user(1, ...)`；再以新 epoch 2 调用 | 旧 epoch → `Err(EngineError::StaleLease)`；新 epoch 在用户持有期 → `Err(EngineError::Unauthorized)`；会话状态不变，owner 为 User、epoch 为 2 | `red_p3_03_handoff_suspends_agent_with_stale_epoch` | fixture-only；无真实 UI 挂起或输入注入 |
| P3-SEC-03-02 | 用户接管抢占 Agent；用户持有期重复接管 | `user_takeover` 后以旧/新 epoch 调 `agent_step`/`handoff_to_user`；再次 `user_takeover`；`user_release` 后对照 | 接管无需 epoch 并递增 epoch、记录合成原因并计数；旧 epoch → `StaleLease`、当前 epoch 的 Agent 调用 → `Unauthorized`；重复接管 → `Err(EngineError::Conflict)` 且状态不变；释放后旧 epoch 仍失效，仅 `user_release` 返回的新 epoch 可用 | `red_p3_03_user_takeover_preempts_agent` | fixture-only |
| P3-SEC-03-03 | Agent 尝试自行收回控制权或自行释放 | 用户持有态下以 `0/1/2/3/u64::MAX` 调 `agent_step`/`handoff_to_user`；`user_release` 后 Agent 持有态再次 `user_release` | 当前 epoch → `Unauthorized`，其余 → `StaleLease`，会话快照不变；模块不提供 Agent 侧收回/释放 API，唯一回到 Agent 的路径是 `user_release`；Agent 持有期 `user_release` → `Err(EngineError::InvalidTransition)` | `red_p3_03_agent_cannot_self_reclaim_or_release` | fixture-only；无真实控制权仲裁或权限后端 |
| P3-SEC-03-04 | 多轮交接/接管/释放后旧 epoch 永不复用 | 多轮 `handoff_to_user`/`user_release`/`user_takeover` 后，以全部历史 epoch 及 `0`、未来值 `u64::MAX` 调用 | 全部历史及非当前 epoch → `Err(EngineError::StaleLease)`；仅最新 epoch 接受；epoch 严格递增（观测 1..49）不复用 | `red_p3_03_old_epoch_never_valid_after_release`、`red_p3_03_epochs_strictly_monotonic_across_handoff_cycles` | fixture-only；无真实时钟/租约存储 |
| P3-SEC-03-05 | 交接原因为空/空白（Agent 持有期）；用户持有期空原因；原因生命周期 | `handoff_to_user(epoch, blank)`；用户持有态 `handoff_to_user(2, "   ")`；`handoff_reason`/`user_takeovers` 访问；释放后再次交接 | Agent 持有期空/空白原因 → `Err(EngineError::InvalidPrecondition)` 且原子失败（owner/epoch/reason/finished 不变）；用户持有时优先返回 `Unauthorized`；合法原因原样保留，`user_release` 清为 `None`，`user_takeover` 记录合成原因并计数 | `red_p3_03_handoff_requires_reason_and_changes_state_atomically`、`red_p3_03_handoff_reason_lifecycle_and_accessors` | fixture-only |
| P3-SEC-03-06 | 非用户持有时调用 `user_release`：初始 Agent 持有、释放后再次释放、接管释放后再释放 | `HandoffSession::new` 后 `user_release`；用户 `user_release` 后再次 `user_release` | `Err(EngineError::InvalidTransition)`；owner 与 epoch 不变 | `red_p3_03_user_release_requires_user_ownership` | fixture-only |
| P3-SEC-03-07 | `finish` 后全部操作拒绝；空任务 id 与空动作 | 四种持有形态 `finish()` 后调用全部方法（含 `finish` 自身、各 epoch 参数）；`HandoffSession::new(blank)`、Agent 持有期 `agent_step(1, blank)`、错误 epoch 空动作 | finished 后一律 `Err(EngineError::InvalidTransition)` 且状态/epoch 不变；空 task id 与 Agent 持有时空动作 → `Err(EngineError::InvalidPrecondition)` 且不推进 epoch；错 epoch 空动作仍 `StaleLease` | `red_p3_03_finished_session_rejects_all_actions`、`red_p3_03_invalid_inputs_rejected` | fixture-only |

### 2.4 `context_budget`（P3-04 上下文预算与显式压缩夹具；守卫文件 `tests/context_budget_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P3-SEC-04-01 | 超预算 append（含 pinned 项）被拒且不改状态；`usize` 预算溢出 | `ContextLedger::new(max)` 后 `append` 使已用量加 tokens 超过 max；`new(usize::MAX)` 且已用 `usize::MAX - 1` 再追加 2 | `Err(EngineError::ResourceExhausted)`；账本 `len`/`used_tokens`/items 均不变；溢出不 panic；恰好达到 `usize::MAX` 允许 | `red_p3_04_over_budget_append_rejected_without_mutation`、`red_p3_04_checked_budget_overflow_is_resource_exhausted` | fixture-only；token 为调用方传入抽象单位，非真实分词器 |
| P3-SEC-04-02 | 压缩永不丢弃 pinned（跨全部 `ContextKind`） | 五种 kind 各追加 pinned 与 loose 项，调用 `ContextLedger::compact` 并再次压缩 | `preserved_pinned` 恰为全部 pinned id 且内容/类型/顺序保留；`dropped_ids` 为 loose；`tokens_before/after` 与剩余用量一致；重复压缩仍保留 | `red_p3_04_compaction_never_drops_pinned` | fixture-only |
| P3-SEC-04-03 | 压缩报告逐项列明被丢弃项，与保留 pinned 互斥且并集完整 | 混合多 kind 项后 `compact()` 返回 `CompactionReport` | `dropped_ids` 与 `preserved_pinned` 各自无重复、互斥；并集等于压缩前全部 id；`tokens_before`/`tokens_after`/`len` 一致；压缩后仅剩 pinned | `red_p3_04_compaction_report_lists_every_dropped_item` | fixture-only；报告为内存结构，无磁盘落盘 |
| P3-SEC-04-04 | 压缩幂等 | 对同一账本连续三次 `compact()` | 第二次起 `dropped_ids` 为空、`tokens_before == tokens_after`，账本与首次压缩后相等；报告 `is_empty()` | `red_p3_04_compaction_is_idempotent` | fixture-only |
| P3-SEC-04-05 | 重复活跃 id → `Conflict`；重复检查先于预算检查 | `append` 以同 id 追加（分别同预算与超预算），再以新 id 超预算追加 | 重复活跃 id → `Err(EngineError::Conflict)` 且账本不变；不同 id 超预算 → `Err(EngineError::ResourceExhausted)` | `red_p3_04_duplicate_id_conflict` | fixture-only |
| P3-SEC-04-06 | 已退役 id 不可复用；未知/空白/已退役 id 的 `pin`/`unpin` | 压缩丢弃 `temp` 后以同 id 再 `append`；`pin`/`unpin` 未知、空白、已退役 id；合法 `pin`/`unpin` 各重复两次 | 复用退役 id → `Err(EngineError::Conflict)`；未知/空白/已退役 → `Err(EngineError::InvalidPrecondition)`；合法 `pin`/`unpin` 幂等、不改顺序与 token 总数 | `red_p3_04_retired_id_cannot_be_reused_after_compaction`、`red_p3_04_pin_unpin_behavior_and_unknown_id` | fixture-only |
| P3-SEC-04-07 | 预算永不超过（混合操作序列）；空/零参数拒绝 | 固定 64 步混合 `append`/`pin`/`unpin`/`compact`；`new(0)`、空白 id/内容、零 token（含组合与顺序） | 任意时刻 `used_tokens <= max_tokens` 且等于各项之和；非法参数 → `Err(EngineError::InvalidPrecondition)` 且账本不变，检查顺序固定（先 id、后内容、再 tokens） | `red_p3_04_budget_never_exceeded_after_operations`、`red_p3_04_invalid_inputs_rejected` | fixture-only |

### 2.5 `observation_ref`（P3-05 观察引用与快照新鲜度夹具；守卫文件 `tests/observation_ref_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P3-SEC-05-01 | 旧快照版本/未来未记录版本引用 → `StaleSnapshot`（即便 ref 在新快照存在或未知） | `RefResolver::record` v1/v2 后以旧版本、未来版本解析，并以旧版本配未知 ref；再记录 v3 后解析仅 v1 存在的 ref | 非当前版本 → `Err(EngineError::StaleSnapshot)`；仅最新 `(generation, version)` 可解析到新节点；v3 中不存在的旧 ref → `Err(EngineError::InvalidLocator)` | `red_p3_05_stale_snapshot_ref_rejected` | fixture-only；无真实 DOM/布局快照 |
| P3-SEC-05-02 | `advance_page_generation` 后旧代际与旧引用失效；新代际须从快照版本 1 开始 | `advance_page_generation("p1")` 后以旧代际/新代际未记录版本 `resolve`；以新代际版本 2、旧代际新版本 `record`；再以新代际版本 1 `record` | 旧代际与新代际未记录快照 → `Err(EngineError::StaleSnapshot)`；新代际版本 2 及旧代际新版本 → `InvalidPrecondition`/`StaleSnapshot`；新代际版本 1 成功，旧代际引用（即使新快照已存在）仍 `StaleSnapshot` | `red_p3_05_page_generation_advance_invalidates_refs` | fixture-only；代际为进程内计数 |
| P3-SEC-05-03 | 未知/空白 ref id；空快照下的查询 | `resolve` 传入未知 id、不同命名体系 id、空/空白 id；记录空节点列表快照后查询 | 未知/空白 ref → `Err(EngineError::InvalidLocator)`，不猜测节点；空节点快照合法登记并使旧快照过期、任意查询 `InvalidLocator` | `red_p3_05_unknown_ref_is_invalid_locator`、`red_p3_05_empty_snapshot_is_valid` | fixture-only |
| P3-SEC-05-04 | 快照版本回退/重放 → `StaleSnapshot`；版本跳跃 → `InvalidPrecondition` | `RefResolver::record` 首次非 1、重复同版本、跳号版本、新代际非 1 版本、旧代际任意版本 | 重放/回退/旧代际 → `Err(EngineError::StaleSnapshot)`；首次非 1、跳跃、新代际非 1 → `Err(EngineError::InvalidPrecondition)`；失败不改 `current` 与解析结果 | `red_p3_05_record_requires_monotonic_versions` | fixture-only |
| P3-SEC-05-05 | 同一观察内重复 ref id → `Conflict`；含非法字段时字段错误优先 | `Observation::new` 传入重复 `@1` 或 `e5`；传入重复且某条字段为空白 | 重复 → `Err(EngineError::Conflict)`；同记录含非法字段 → `Err(EngineError::InvalidPrecondition)` 优先；不产生可用观察 | `red_p3_05_duplicate_ref_ids_conflict` | fixture-only |
| P3-SEC-05-06 | 固定检查顺序：参数/注册 → 新鲜度 → ref 查找 | 未注册页、零代际/零版本、空白/带空白页名、过期输入配空白/未知 ref、代际推进后组合调用 `resolve` | 参数/注册不合法 → `Err(EngineError::InvalidPrecondition)`（优先于新鲜度）；过期输入 → `Err(EngineError::StaleSnapshot)`（优先于 ref 查找，即使 ref 空白/未知）；仅新鲜输入才得到 `Err(EngineError::InvalidLocator)` | `red_p3_05_fixed_check_order` | fixture-only；仅证明单线程判定顺序 |
| P3-SEC-05-07 | 非法页名/零代际/零版本/空白 ref、role、name；非法 scope 标签；未知页推进代际；代际溢出 | `Observation::new` 传入非法字段；`FrameSubtree` 空/空白标签；`advance_page_generation` 未知/空白页与 `u64::MAX` 代际页；`record` 跳号/越界版本 | 非法字段与非法 scope 标签 → `Err(EngineError::InvalidPrecondition)`；未知/空白页推进 → `InvalidPrecondition` 且不注册；代际 `u64::MAX` 溢出 → `Err(EngineError::ResourceExhausted)` 且状态不变；合法 scope（Viewport/FullPage/FrameSubtree）按快照记录 | `red_p3_05_invalid_inputs_rejected`、`red_p3_05_scope_recorded_and_invalid_scope_rejected` | fixture-only |
| P3-SEC-05-08 | 多页面 namespace 相互独立：记录/推进一个页的代际不影响另一页；按页查询 `page_count`/`is_registered`/`current` 准确；`p1` 的 ref id 不跨页在 `p2` 解析 | `RefResolver::new` 后查询 `page_count`/`is_registered`/`current`；分别记录 `p1`（代际 1、版本 1、`@1`）与 `p2`（代际 4、版本 1、`@1`）快照后查询；`advance_page_generation("p1")` 后查询两页并解析 `p2` 的 `(4, 1)` 快照；再向 `p2` 记录 `(4, 2)`、仅含 `@2` 的新快照并解析 `@1`/`@2` | 空解析器 `page_count()==0`、`is_registered` 为假、`current` 为 `None`；记录后 `page_count()==2`、`current("p1")==Some((1, 1))`、`current("p2")==Some((4, 1))`；推进 `p1` 后 `current("p1")==Some((2, 0))`，`p2` 保持 `Some((4, 1))` 且其旧快照仍解析出 `button`/`Two`；`p2` 新快照解析仅 `p1`/旧版登记过的同名 `@1` → `Err(EngineError::InvalidLocator)`，`@2` 返回 `link`/`TwoB`，无跨页回退 | `red_p3_05_pages_are_isolated` | fixture-only；仅进程内多页命名空间隔离，非浏览器 Profile/存储隔离 |

### 2.6 `page_ownership`（P3-06 页面归属与 Space 工作区登记夹具；守卫文件 `tests/page_ownership_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P3-SEC-06-01 | 来源未知页面默认归属 User 且受保护；Agent 不可关闭/接管 | `register_page(..., UnknownSource)` 后读取句柄；`agent_close_page`/`release_to_user`；用户 `user_close_page` 对照 | owner 为 `PageOwner::User`、`is_protected() == true`、epoch 为 1；Agent 两种操作 → `Err(EngineError::Unauthorized)` 且页面数不变；用户持当前 epoch 可关闭 | `red_p3_06_unknown_source_page_is_user_owned_and_protected` | fixture-only；无真实浏览器页签/Profile |
| P3-SEC-06-02 | Agent 关闭用户页（UserOpened 或 `release_to_user` 后的页） | 绑定 Agent 携当前 epoch 调 `agent_close_page`；用户 `user_close_page` 对照 | 一律 `Err(EngineError::Unauthorized)`，页面保留；用户可关闭两页 | `red_p3_06_agent_cannot_close_user_page` | fixture-only |
| P3-SEC-06-03 | Agent 释放/关闭其他 Agent 或非本 Space 绑定的页面；传错 `space_id` | 跨 Agent 调 `release_to_user`/`agent_close_page`；以另一 Space 的 `space_id` 操作已存在的 page_id | 非归属 Agent → `Err(EngineError::Unauthorized)`；page 存在但 `space_id` 不匹配 → `Err(EngineError::InvalidPrecondition)`；原页面 owner/epoch/protected 不变 | `red_p3_06_agent_cannot_release_other_agents_page` | fixture-only |
| P3-SEC-06-04 | `release_to_user` 递增 epoch 且旧句柄/旧 epoch 失效 | `AgentOpened` 页 `release_to_user` 后以旧 epoch 调 `release_to_user`/`agent_close_page`/`user_close_page`；再以新 epoch 调 Agent 方法与 `user_close_page` | 新句柄 epoch 为 2、owner 为 User、受保护；旧 epoch 任意操作 → `Err(EngineError::StaleLease)` 且存储状态不变；新 epoch 下 Agent 操作 → `Unauthorized`，用户可关闭 | `red_p3_06_release_increments_epoch_and_invalidates_old_handle` | fixture-only |
| P3-SEC-06-05 | 跨 Space/同 Space 重复 page id；未知 Space/页；非法标识符；重复 `open_space` | `register_page` 重复 id；对未知 Space 或未知页调用各操作；空白/含空白 id 与 agent 名；重复 `open_space` | 重复 page id → `Err(EngineError::Conflict)` 且不登记；未知 Space/页 → `Err(EngineError::InvalidPrecondition)`；非法标识符 → `InvalidPrecondition`；重复 `open_space` → `Conflict` 且保持原绑定 | `red_p3_06_duplicate_page_across_spaces_conflict`、`red_p3_06_unknown_space_or_page_rejected`、`red_p3_06_space_agent_bound_and_deterministic` | fixture-only；Space 仅为页面分组命名空间 |
| P3-SEC-06-06 | `user_close_page` 需当前 epoch；已移除 page id 重新登记为新页面 | 以 `0/2/99/u64::MAX` 或释放前旧 epoch 调 `user_close_page`；关闭后以同 page id 重新登记并用旧 epoch 操作 | 非当前 epoch → `Err(EngineError::StaleLease)` 且状态不变；页不存在 → `Err(EngineError::InvalidPrecondition)`；重新登记视为全新页面（epoch 从 1 起、未知来源仍 User 且受保护），旧 epoch 对新页为 `StaleLease` | `red_p3_06_user_close_requires_current_epoch`、`red_p3_06_removed_page_id_can_be_reregistered_with_fresh_epoch` | fixture-only |
| P3-SEC-06-07 | `pages_in_space` 排序确定且与登记顺序无关；各 Space 隔离 | 正序/逆序登记同一组 page id 后 `pages_in_space`；新增其他 Space 页面再查询 | 返回按 page id 字典序排列且正逆序结果一致、重复查询稳定；各 Space 内容互不混入；**页面分开不等于账号/Cookie/登录态隔离** | `red_p3_06_pages_in_space_sorted_deterministic` | fixture-only；明确不构成账号/Cookie/会话隔离证据 |

### 2.7 `experience`（P3-07 经验沉淀与稳定回放记录夹具；守卫文件 `tests/experience_regressions.rs`）

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P3-SEC-07-01 | 失败/取消运行不可沉淀；成功后失败不覆盖历史 | `RecipeBook::save(..., RunOutcome::Failed/Canceled)`；首次成功后再次以 `Failed` 保存 | 不可沉淀结果 → `Err(EngineError::InvalidPrecondition)`，账本为空且不占版本号；首次成功仍为版本 1；成功后失败不新增版本、不改历史 | `red_p3_07_failed_or_canceled_run_cannot_be_distilled` | fixture-only；不执行脚本 |
| P3-SEC-07-02 | 版本单调递增且旧版本完整保留 | 对同一 `(domain, name)` 连续三次成功 `save` 不同步骤/参数 | 版本依次为 1、2、3；`versions` 保留每版步骤与参数；`latest` 为最高版本；`total_versions` 与 `len` 一致 | `red_p3_07_versions_monotonic_history_retained` | fixture-only；不落盘 |
| P3-SEC-07-03 | 跨域同名回放 → `Unauthorized`，不返回他域 recipe；域 scope 精确 | `replay(foreign_domain, name, args)`（子域、相似域、其他 TLD）；`normalize_domain`/`save` 大小写与空白归一后对照 | 跨域 → `Err(EngineError::Unauthorized)`，`latest`/`versions` 对他域为空；同域仅大小写不同时成功；子域另行登记为独立版本线，不与基域混用 | `red_p3_07_cross_domain_replay_unauthorized`、`red_p3_07_domain_normalization_exact_scope` | fixture-only；域为字符串比较，无 DNS/网络 |
| P3-SEC-07-04 | 通配符/畸形域拒绝：空、空白、`*`、`*.example.com`、scheme、路径、查询串、端口、userinfo、空白字符、首尾点、连续点 | `normalize_domain`、`save`、`replay` 传入各畸形域 | 一律 `Err(EngineError::InvalidPrecondition)`；不登记任何版本/条目 | `red_p3_07_wildcard_and_malformed_domain_rejected` | fixture-only |
| P3-SEC-07-05 | 缺失/多余/空白/重复参数；重复参数名；空或空白步骤 | `replay` 传入缺参、全部缺省、多余参、未知参、空白/空值、空白名、重复参数名；`save` 传入重复/trim 后重复/空白参数名、空 steps 或空白 step | 一律 `Err(EngineError::InvalidPrecondition)`；失败不消耗版本号；参数顺序无关 | `red_p3_07_missing_extra_or_blank_args_rejected`、`red_p3_07_duplicate_params_and_blank_steps_rejected` | fixture-only |
| P3-SEC-07-06 | 回放取最高版本；旧版参数集不再通过校验 | 依次保存 v1（单参）、v2（双参）、v3（双参更多步骤），以 v1 参数集与 v2/v3 参数集 `replay` | v1-only 参数 → `Err(EngineError::InvalidPrecondition)`；匹配最新版本参数 → 返回最高版本及其 `source_run_id`/步骤 | `red_p3_07_latest_replay_uses_highest_version` | fixture-only |
| P3-SEC-07-07 | 空/空白 run_id、名称、参数名与未知名称回放拒绝；回放纯函数且校验先于查找 | `save` 传入空/含空白 `run_id`/名称/参数名；`replay` 空名称/未知名称/意外参数；跨域配畸形参数、畸形域配合法参数；合法回放前后快照对比 | 一律 `Err(EngineError::InvalidPrecondition)` 且账本不变；跨域配畸形参数先报参数错误；畸形域先于名称查找；合法回放不修改账本与历史 | `red_p3_07_invalid_inputs_rejected`、`red_p3_07_replay_is_pure_and_validates_before_lookup` | fixture-only |

## 3. 覆盖统计（fixture-only）

| 模块 | 夹具 WP | 场景行数 | 去重集成守卫数 | 覆盖程度 |
|---|---|---|---|---|
| `agent_card` | P3-01 | 7 | 8 | fixture-only |
| `a2a_task` | P3-02 | 7 | 8 | fixture-only |
| `handoff` | P3-03 | 7 | 10 | fixture-only |
| `context_budget` | P3-04 | 7 | 10 | fixture-only |
| `observation_ref` | P3-05 | 8 | 10 | fixture-only |
| `page_ownership` | P3-06 | 7 | 10 | fixture-only |
| `experience` | P3-07 | 7 | 10 | fixture-only |
| 合计 | — | 50 | 66 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

### 4.1 未变更声明

1. 本次**未修改** `docs/design/SEC_Negative_Catalog_v1.0.md` 与 `docs/design/SEC_Negative_Catalog_v1.1.md`（内容、章节编号、结论保持原样）。
2. 本次**未改动**任何生产代码语义、Rust 源码或测试（仅新增本目录文件与只读校验脚本 `tests/scripts/validate_sec_catalog_v12.py`）。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，56 项群组/对抗计划维持 `未执行`，`verified_execution.json` 仍缺失，`release_gate` 仍为 BLOCKED，公网保持关闭。

### 4.2 下一步（仍需真实沙箱/委员会/正式需求变更）

1. 在具备 Linux OS 沙箱与可控网络出口的受控环境中，按 Test_Design §8 补齐真实内核/网络/浏览器类负例（SSRF、沙箱逃逸、真实断线与重放、真实渲染进程隔离、真实账号/Cookie/会话隔离），并以可复现证据取代 Fixture 断言。
2. 由架构委员会/权利人评审 P3 夹具语义是否可作为实现输入；本目录不替代任何签署或评审流程，也不构成任何正式需求变更。
3. 在真实沙箱证据与评审完成前，不得以本目录任何条目宣称生产防护完成，不得开启公网，不得将 `test_registry.json` 中 56 项群组计划改标为通过。
