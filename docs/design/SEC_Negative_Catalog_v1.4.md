---
document_id: AIPWE-SEC-CAT-005
name: "SEC 负例目录 v1.4（P6 控制台场景工作台夹具守卫映射）"
version: 1.4.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-20
language: zh-CN
supersedes_note: "v1.0/v1.1/v1.2/v1.3 保留为历史记录，整文件 SHA-256 固定校验，不修改"
---

# AIPWE — SEC 负例目录 v1.4（P6 控制台场景工作台夹具守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-005 |
| version | 1.4.0 |
| date | 2026-12-20 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001，历史保留不改）；`docs/design/SEC_Negative_Catalog_v1.1.md`（AIPWE-SEC-CAT-002，历史保留不改）；`docs/design/SEC_Negative_Catalog_v1.2.md`（AIPWE-SEC-CAT-003，历史保留不改）；`docs/design/SEC_Negative_Catalog_v1.3.md`（AIPWE-SEC-CAT-004，历史保留不改） |
| 覆盖对象 | P6 控制台场景工作台（本地回环夹具）：`scenario_runner` 场景运行器、`console_scenario_api` 控制台场景 API、`console_scenario_ui` 控制台场景 UI 面板 |

## 0. 定位声明（必读）

1. 本目录是 **P6 控制台场景工作台（本地回环夹具）守卫覆盖映射（FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE）**，不是安全验收、不是浏览器兼容结论、不是渗透测试，也不是生产防护或协议符合性证据。全部条目均为 `fixture-only`，只登记进程内夹具测试对指定非法输入/非法状态转换是否显式拒绝、失效或不变量保持，不构成任何 P6 门禁通过依据。
2. 本目录覆盖的守卫测试位于 `apps/aiweb-console/tests/`，均为受控进程内夹具红测（无真实浏览器/DOM/JS 引擎执行、无 OS 沙箱、无真实网络出口、不加载真实网页、不发网络请求、无真实持久化）。Fixture 红测通过 **不等于** 群组/对抗计划通过；`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**。
3. 对齐 Test_Design §8 红线：**未构建真实 OS 安全隔离与真实浏览器环境时，任何夹具守卫通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED。
4. 路径引用以 `apps/aiweb-console/tests/...` 为基准：`scenario_runner` 对应 `apps/aiweb-console/tests/scenario_runner_regressions.rs`，`console_scenario_api` 对应 `apps/aiweb-console/tests/console_scenarios_regressions.rs`，`console_scenario_ui` 对应 `apps/aiweb-console/tests/ui_scenarios_regressions.rs`。所有守卫函数名均已逐一与上述真实文件核对（截至 2026-12-20 本分支），全部为 `red_p6_*` 集成测试。
5. 覆盖程度定义：`fixture-only` = 仅有进程内夹具断言；真实环境（内核/网络/浏览器/持久化/多进程）缺口不因本目录登记而消失。

## 1. 与 v1.0 / v1.1 / v1.2 / v1.3 的关系

- `docs/design/SEC_Negative_Catalog_v1.0.md`（`document_id: AIPWE-SEC-CAT-001`）、`docs/design/SEC_Negative_Catalog_v1.1.md`（`document_id: AIPWE-SEC-CAT-002`）、`docs/design/SEC_Negative_Catalog_v1.2.md`（`document_id: AIPWE-SEC-CAT-003`）与 `docs/design/SEC_Negative_Catalog_v1.3.md`（`document_id: AIPWE-SEC-CAT-004`）继续作为历史记录保留，不重写、不删改、不重编号；四者均做整文件 SHA-256 固定校验，任何字节改动都会使 v1.4 校验器失败。
- v1.4 新增 **P6 控制台场景工作台夹具守卫映射**（第 2 节，按三个守卫文件独立成表，编号 `P6-SEC-01-xx` 至 `P6-SEC-03-xx`），登记 `red_p6_*` 集成守卫的负例输入、期望错误变体与边界说明；v1.0/v1.1/v1.2/v1.3 中既有的 `fixture-only` 或“无守卫（仅计划）”判定不因 v1.4 而升级为真实环境证据。
- v1.4 不改变历史结论：真实网络、真实浏览器隔离、OS 沙箱、SSRF 实测类负例在本环境仍无法执行；`RED-*`/`SEC-*` 计划保持 `未执行`。

## 2. P6 扩展场景映射表

> 列说明：`夹具入口/触发` 指被测夹具的公开入口或构造方式；`期望结果` 为错误变体或行为不变量；`边界说明` 明确该断言只覆盖进程内夹具模型。所有表行均为 `fixture-only`，非安全验收；本目录不加载真实网页，不发网络请求。

### 2.1 `scenario_runner`（P6-01 场景运行器夹具；守卫文件 `apps/aiweb-console/tests/scenario_runner_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅按固定顺序编排既有进程内夹具并检查步骤结果，不启动进程或监听，无真实网络/浏览器/持久化。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P6-SEC-01-01 | 场景 ID 列表与标题漂移或重复运行结果不稳定 | `scenarios::scenario_ids()` 返回 8 个固定 ID，重复调用 `run_scenario` 两次对比 steps，空串与未知 ID 查询标题 | 8 个 ID 唯一且顺序固定；两次运行的 `(step, expected, outcome, detail)` 逐项相等；`scenario_title("")` 与 `scenario_title("unknown")` 返回 `None` | `red_p6_01_scenario_ids_deterministic` | fixture-only；进程内纯函数，无时钟/线程/随机数 |
| P6-SEC-01-02 | 非法场景 ID 变体：空串、大小写漂移、前后空白与下划线形式 | `run_scenario` 与 `scenario_title` 依次传入 `""`、`nope`、`origin_isolation`、`ORIGIN-ISOLATION`、`Handoff`、` handoff`、`page-ownership ` | 两种入口均返回 `None`，不匹配任何夹具场景，不做模糊或去空白归一化 | `red_p6_01_unknown_scenario_rejected` | fixture-only；仅字符串精确匹配，无外部注册表 |
| P6-SEC-01-03 | 任一场景出现非期望步骤、重复步骤名或 outcome 与 expected 不一致 | 对 8 个场景逐一运行并检查 `all_expected`、步骤数、步骤名与 detail 非空、`outcome` 与 `expected` 一致性、步骤名集合去重 | 每个场景 `all_expected` 为真、步骤数 >= 6、`outcome == expected` 且仅取 `ok` 或 `rejected`、无重复步骤名 | `red_p6_01_every_scenario_all_expected` | fixture-only；仅编排进程内夹具调用 |
| P6-SEC-01-04 | 跨 origin 读取、重复 label、陈旧 generation 与删除后读取 | 运行 `origin-isolation` 场景：`bind_origin`、`store_response`、`read_same_origin`、`store_duplicate_label`、`read_cross_origin`、`read_stale_generation`、`drop_partition`、`read_after_drop` | 同源读取 detail 为 `page-a`；重复 label `Conflict`；跨源 `Unauthorized`；陈旧代际 `StaleLease`；删除后 `InvalidPrecondition`；删除 detail 含 `1` | `red_p6_01_origin_isolation_cross_origin_denied` | fixture-only；内存响应分区，不发请求 |
| P6-SEC-01-05 | 回环地址、userinfo URL、元数据地址、混淆 IP、scheme 降级与坏跳重定向 | 运行 `ssrf-guard` 场景：`build_policy`、`allow_public_target`、`reject_loopback_ip`、`reject_userinfo_url`、`reject_metadata_ip`、`reject_obfuscated_ip`、`reject_scheme_downgrade`、`reject_redirect_bad_hop` | 合法公网目标 `ok`；上述六类非法目标步骤 `outcome` 为 `rejected`，detail 含 `Unauthorized` | `red_p6_01_ssrf_metadata_denied` | fixture-only；不解析 DNS、不发起连接 |
| P6-SEC-01-06 | 一次性句柄重放、过期、跨 tenant、撤销后使用与 broker 故障 | 运行 `credential-broker` 场景：`use_handle` 后 `reject_replay`，推进到 `expires_tick` 后 `reject_expired`，撤销后 `reject_revoked`，故障注入后 `reject_after_failure` | 重放 `Conflict`；过期 `Expired`；跨 tenant、撤销后与故障后均为 `Unauthorized`；签发票据 detail 含 `cred-0` 与 `expires_tick=5` | `red_p6_01_credential_replay_conflict` | fixture-only；句柄为不透明字符串，无真实密钥 |
| P6-SEC-01-07 | uncertain 副作用被当作可重试，或缺失 intent/grant 时放行 | 运行 `network-broker` 场景：`reject_missing_target_grant`、`reject_duplicate_intent`、`mark_uncertain` 后读取 `uncertain_never_retry_safe`、`reconcile` 后读取 `reconciled_not_retry_safe`、`reject_redirect_without_grant`、`reject_dispatch_without_intent` | 缺 target grant `Unauthorized`；重复 intent `Conflict`；dispatched、uncertain 与 reconciled 的 `retry_safe` detail 均含 `false`，reconciled detail 含 `Reconciled`；缺 grant `Unauthorized`；缺 intent `InvalidPrecondition` | `red_p6_01_network_uncertain_not_retry_safe` | fixture-only；无真实 socket 与副作用 |
| P6-SEC-01-08 | 沙箱能力信号逐项缺失或 non_root 为 false | 运行 `sandbox-admission` 场景：全部信号为真后逐项置假调用 `reject_missing_userns`、`reject_missing_cgroup`、`reject_missing_seccomp`、`reject_missing_capability_drop`、`reject_missing_readonly_fs`、`reject_missing_reaping`、`reject_non_root_false` | 全真步骤 `all_signals_admit` 的 detail 含 `signals_complete_not_acceptance`；各缺失步骤均为 `rejected` 且含 `UnsupportedFeature` 与对应字段名（`user_namespace`、`cgroup_v2`、`seccomp`、`capability_drop`、`read_only_fs`、`process_tree_reaping`、`non_root`） | `red_p6_01_sandbox_missing_signal_rejected` | fixture-only；快照由 harness 注入，不探测系统，不推导验收结论 |
| P6-SEC-01-09 | 控制权交接后 agent 越权、陈旧 epoch 与结束后操作 | 运行 `handoff` 场景：`create_session`、`handoff_to_user`、`reject_agent_step_while_user`、`reject_stale_epoch`、`user_release`、`agent_step_after_release`、`finish_session`、`reject_after_finish` | epoch 依次为 `epoch=1`/`epoch=2`/`epoch=3`；用户持有时 agent 步骤 `Unauthorized`；陈旧 epoch `StaleLease`；结束后 `InvalidTransition` | `red_p6_01_handoff_fencing_epochs` | fixture-only；无持久化会话存储 |
| P6-SEC-01-10 | 重复页面登记、agent 关闭用户页面及释放后未保护页面被关闭 | 运行 `page-ownership` 场景：`register_agent_page`、`register_user_page`、`reject_duplicate_page`、`reject_agent_close_user_page`、`release_to_user`、`reject_agent_close_protected`、`user_close_page` | agent 页 `protected=false`、用户页 `protected=true`；重复登记 `Conflict`；agent 关闭用户页与受保护页均 `Unauthorized`；释放后 detail 含 `epoch=2` | `red_p6_01_page_ownership_release_protects` | fixture-only；仅进程内页面登记表 |

### 2.2 `console_scenario_api`（P6-01 控制台场景 API 夹具；守卫文件 `apps/aiweb-console/tests/console_scenarios_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅以内存请求字符串调用纯函数 `handle_request` 并检查响应形状/错误体，不启动监听、不发网络请求、不读写文件系统。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P6-SEC-02-01 | 场景列表响应形状漂移或条目缺失 | `handle_request` 处理 `GET /api/scenarios`，检查状态行、content_type 与 body 中 `id`/`title` 数量及顺序 | 返回 200 OK、`application/json; charset=utf-8`，body 以 `[` 开头以 `]` 结尾，含 8 个 `"id":` 与 8 个 `"title":`，`origin-isolation` 位于 `page-ownership` 之前 | `red_p6_01_api_scenarios_list_shape` | fixture-only；进程内请求/响应形状检查 |
| P6-SEC-02-02 | 合法场景运行响应缺少结果或不变量错配 | `POST /api/run` 传入 `{"scenario":"origin-isolation"}`，检查响应状态与 body | 返回 200 OK，body 含 `"ok":true`、`"scenario":"origin-isolation"`、`"step":"read_cross_origin"` 与 `"outcome":"rejected"` | `red_p6_01_api_run_origin_isolation_ok` | fixture-only；不启动监听或浏览器 |
| P6-SEC-02-03 | 未知场景 ID 请求未被拒绝 | `POST /api/run` 传入 `{"scenario":"does-not-exist"}` | 返回 400 Bad Request，body 精确等于 `{"ok":false,"error":"unknown_scenario"}` | `red_p6_01_api_run_unknown_scenario_400` | fixture-only；错误体为固定字符串 |
| P6-SEC-02-04 | 缺失或空 scenario 字段的请求体 | `POST /api/run` 依次传入 `{}`、`{"scenario":""}`、`{"other":"x"}` | 均返回 400 Bad Request，body 精确等于 `{"ok":false,"error":"invalid_scenario"}` | `red_p6_01_api_run_missing_scenario_400` | fixture-only；不解析真实用户会话 |
| P6-SEC-02-05 | 8 个场景逐一运行任一失败或步骤数不一致 | 遍历 `scenario_ids()`，对每个 ID 以 `POST /api/run` 请求并对比 runner 步骤数 | 全部 200 OK，body 含 `"ok":true` 与对应 `"scenario":"<id>"`，`"step":` 出现次数等于该场景步骤数 | `red_p6_01_api_run_all_scenarios_ok` | fixture-only；仅内存调用链 |
| P6-SEC-02-06 | 响应头缺失或安全头/长度不一致 | 对 `handoff` 场景 `POST /api/run` 后调用 `render_response` 检查完整 HTTP 文本 | 含 `HTTP/1.1 200 OK`、`Content-Type: application/json; charset=utf-8`、与 body 长度一致的 `Content-Length`、`Connection: close`、`Cache-Control: no-store`、`X-Content-Type-Options: nosniff`，且以 body 结尾 | `red_p6_01_api_run_response_headers` | fixture-only；仅渲染字符串，不发网络 |
| P6-SEC-02-07 | JSON 转义缺失导致换行/制表符或键数量异常 | 检查 `http::json_escape("a\"b\\c\n\t\r")`，并对 8 个场景响应统计原始控制字符与 `step`/`expected`/`outcome`/`detail` 键 | 转义结果为预期转义串；响应 body 不含原始换行、回车与制表字符；四类键出现次数均等于该场景步骤数 | `red_p6_01_api_run_json_escaping` | fixture-only；转义为纯字符串处理 |
| P6-SEC-02-08 | 超过请求大小上限的 POST body | 构造约 70,000 字节的 `/api/run` 请求（原始长度 > 65,536）传入 `handle_request` | 返回 400 Bad Request，body 精确等于 `{"ok":false,"error":"malformed_request"}` | `red_p6_01_api_oversized_request_rejected` | fixture-only；无真实网络缓冲区 |
| P6-SEC-02-09 | 错误方法或路径命中运行端点 | `GET /api/run` 与 `POST /api/scenarios` | 均返回 404 Not Found，body 精确等于 `{"ok":false,"error":"not_found"}` | `red_p6_01_api_run_wrong_method_404` | fixture-only；路由为纯函数分派 |
| P6-SEC-02-10 | 步骤条目缺少必需字段或 detail 数量不匹配 | `POST /api/run` 运行 `origin-isolation`，检查步骤键、expected 与 detail 计数 | body 含 `"step":"bind_origin"`、`"step":"read_same_origin"`、`"expected":"rejected"` 与 `"title":"`；`"detail":"` 计数等于步骤数 | `red_p6_01_api_run_steps_have_required_fields` | fixture-only；仅响应字段形状检查 |

### 2.3 `console_scenario_ui`（P6-02 控制台场景 UI 面板夹具；守卫文件 `apps/aiweb-console/tests/ui_scenarios_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查内嵌 HTML 字符串常量，不启动进程、不加载真实网页、不发网络请求、不做 DOM/JS 执行，不构成浏览器兼容结论。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P6-SEC-03-01 | 场景面板缺少按钮、脚本常量或容器 | 调用 `ui::page_html()` 检查 8 个 `data-scenario` 与 `btn-scenario-<id>`，标题、`var SCENARIOS` 常量与容器 ID | HTML 含 `夹具场景工作台 / Fixture scenarios`、每个场景的属性与按钮 ID、每个 `'<id>'` 常量，以及 `id="steps"` 与 `id="btn-scenarios"` | `red_p6_02_scenario_panel_lists_all_ids` | fixture-only；仅检查内嵌 HTML 字符串常量 |
| P6-SEC-03-02 | 面板请求绕过 `/api/run` 或使用错误方法/请求体 | 检查 `page_html()` 中 `runScenario` 的 fetch 调用与渲染调用 | 含 `fetch('/api/run', {`、`body: JSON.stringify({scenario: id})`、`'POST'`、`'Content-Type': 'application/json'`、`async function runScenario(id)`、`renderSteps(body)` 与 `render(body)` | `red_p6_02_scenario_request_uses_run_endpoint` | fixture-only；不加载真实网页 |
| P6-SEC-03-03 | 渲染步骤时使用 HTML 注入或缺失文本节点路径 | 检查 `page_html()` 的 `renderSteps` 实现与危险 token 是否存在 | 含 `textContent`、`document.createElement`、`Array.isArray(body.steps)` 与 `stepsContainer.textContent = ''`；不含 `innerHTML`、`eval`、`document.write` | `red_p6_02_scenario_render_uses_text_content_only` | fixture-only；无 DOM/JS 引擎执行 |
| P6-SEC-03-04 | 页面出现外部 URL、外链标签或动态代码执行入口 | 扫描 `page_html()` 全文中的禁用 token 列表 | `http://`、`https://`、`<link`、`<script src`、`@import`、`url(`、`innerHTML`、`eval`、`document.write` 均不出现 | `red_p6_02_no_external_urls_or_eval` | fixture-only；纯字符串扫描 |
| P6-SEC-03-05 | 边界声明横幅被删除或弱化 | 检查 `page_html()` 中的中英文边界文案与 localhost-only 标记 | 含 `非浏览器 / 非安全验收 / 仅夹具展示`、`controlled in-process fixture; NOT browser / sandbox / security acceptance`、`localhost-only`、`Localhost-only console for AI invocation`、`不加载真实网页`、`场景只编排进程内夹具`，且含 `不是安全验收` 或 `不构成安全验收` | `red_p6_02_boundary_banner_preserved` | fixture-only；文案存在性检查，非安全验收 |
| P6-SEC-03-06 | 既有 invoke/capabilities/health 契约被破坏 | 检查 `page_html()` 中既有端点字符串、命令白名单与页面元素 | 含 `'/api/invoke'`、`'/api/capabilities'`、`'/api/health'`，四个命令 `capabilities`/`demo`/`task-demo`/`status-demo`，`var ALLOWED = ['capabilities', 'demo', 'task-demo', 'status-demo'];`、`ALLOWED.indexOf(command) < 0`、`id="output"` 与相应方法与路径文案 | `red_p6_02_existing_invoke_contract_preserved` | fixture-only；仅常量文本匹配 |
| P6-SEC-03-07 | 场景端点未在页面文档/脚本中声明 | 检查 `page_html()` 中 `/api/scenarios` 与 `/api/run` 端点文案及 fetch 调用 | 含 `'/api/scenarios'`、`GET /api/scenarios`、`POST /api/run`、`'/api/run'` 与 `fetch('/api/scenarios')` | `red_p6_02_scenarios_endpoint_listed` | fixture-only；不实际请求端点 |
| P6-SEC-03-08 | 场景按钮未绑定到 runner 或绕过 ID 白名单 | 检查 `page_html()` 中按钮选择器、点击监听与 ID 校验逻辑 | 含 `querySelectorAll('[data-scenario]')`、`addEventListener('click'`、`runScenario(`、`SCENARIOS.indexOf(id) < 0` 与 `runScenario(button.getAttribute('data-scenario'))` | `red_p6_02_scenario_buttons_wired_to_runner` | fixture-only；无真实点击事件执行 |

## 3. 覆盖统计（fixture-only）

| 模块 | 守卫文件 | 场景行数 | 去重守卫数 | 覆盖程度 |
|---|---|---|---|---|
| `scenario_runner` | `apps/aiweb-console/tests/scenario_runner_regressions.rs` | 10 | 10 | fixture-only |
| `console_scenario_api` | `apps/aiweb-console/tests/console_scenarios_regressions.rs` | 10 | 10 | fixture-only |
| `console_scenario_ui` | `apps/aiweb-console/tests/ui_scenarios_regressions.rs` | 8 | 8 | fixture-only |
| 合计 | — | 28 | 28 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

1. 本次**未修改** v1.0、v1.1、v1.2、v1.3 四个历史目录的正文字节；v1.4 校验器对四者做整文件 SHA-256 固定校验，任何改动都会失败。
2. 本次**未改动**任何生产代码语义、其它测试、WBS/索引、README 或红绿门禁；`tests/scripts/run_all.sh` 仅在 v1.3 校验行后追加 v1.4 校验行。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，56 项群组/对抗计划全部保持 `未执行`，公网保持关闭，`tests/results/verified_execution.json` 缺失，`release_gate` 仍为 BLOCKED。
4. 在具备真实浏览器、真实 OS 沙箱与可控网络出口的受控环境中，仍需补齐 P6 控制台与场景工作台的真实环境负例证据；在此之前不得以本目录宣称生产防护或浏览器兼容完成。
