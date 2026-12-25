---
document_id: AIPWE-SEC-CAT-006
name: "SEC 负例目录 v1.5（P7 控制台批量执行与进程内会话记录夹具守卫映射）"
version: 1.5.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-25
language: zh-CN
supersedes_note: "v1.0/v1.1/v1.2/v1.3/v1.4 保留为历史记录，整文件 SHA-256 固定校验，不修改"
---

# AIPWE — SEC 负例目录 v1.5（P7 控制台批量执行与进程内会话记录夹具守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-006 |
| version | 1.5.0 |
| date | 2026-12-25 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001）；`docs/design/SEC_Negative_Catalog_v1.1.md`（AIPWE-SEC-CAT-002）；`docs/design/SEC_Negative_Catalog_v1.2.md`（AIPWE-SEC-CAT-003）；`docs/design/SEC_Negative_Catalog_v1.3.md`（AIPWE-SEC-CAT-004）；`docs/design/SEC_Negative_Catalog_v1.4.md`（AIPWE-SEC-CAT-005）；以上五者均为历史记录，整文件 SHA-256 固定校验，不修改 |
| 覆盖对象 | P7 控制台批量执行与进程内会话记录（本地回环夹具）：`session_log` 会话记录、`console_batch_api` 批量场景 API、`console_batch_ui` 批量与会话记录 UI 面板 |

## 0. 定位声明（必读）

1. 本目录是 **P7 控制台批量执行与进程内会话记录（本地回环夹具）守卫覆盖映射（FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE）**，全部条目均为 `fixture-only`，**非安全验收 / 非浏览器兼容 / 非持久化审计证据 / 非渗透测试**，也不构成生产防护或真实环境门禁通过依据。这里只登记进程内夹具测试对指定非法输入、非法状态转换与边界不变量是否显式拒绝、失效或保持。
2. 本目录覆盖的守卫测试引用路径以 `apps/aiweb-console/tests/...` 为基准：`session_log` 对应 `apps/aiweb-console/tests/session_log_regressions.rs`，`console_batch_api` 对应 `apps/aiweb-console/tests/console_batch_regressions.rs`，`console_batch_ui` 对应 `apps/aiweb-console/tests/ui_batch_regressions.rs`。所有守卫函数名均已逐一与上述真实文件核对，全部为 `red_p7_*` 集成测试；不加载真实网页、不发网络请求、不落盘。
3. 会话记录与 seq 计数器仅驻留进程内存，进程重启即丢失；`fixture-only` 断言不能升级为持久化审计证据。Fixture 红测通过 **不等于** 群组/对抗计划通过；`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**。
4. 对齐 Test_Design §8 红线：**未构建真实 OS 安全隔离与真实浏览器环境时，任何夹具守卫通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED。
5. 覆盖程度定义：`fixture-only` = 仅有进程内夹具断言；真实环境（内核/网络/浏览器/DOM 与 JS 引擎/持久化/多进程）缺口不因本目录登记而消失。

## 1. 与 v1.0 / v1.1 / v1.2 / v1.3 / v1.4 的关系

- v1.0、v1.1、v1.2、v1.3、v1.4 五个历史目录继续保留，不重写、不删改、不重编号；五者均做整文件 SHA-256 固定校验，任何字节改动都会使 v1.5 校验器失败。
- v1.5 新增 **P7 控制台批量执行与进程内会话记录夹具守卫映射**（第 2 节，按三个守卫文件独立成表，编号 `P7-SEC-01-01` 至 `P7-SEC-03-08`），登记 `red_p7_*` 集成守卫的负例输入/触发、期望错误变体或行为不变量与边界说明；历史目录中既有的 `fixture-only` 或“无守卫（仅计划）”判定不因 v1.5 而升级为真实环境证据。
- v1.5 不改变历史结论：真实网络、真实浏览器隔离、OS 沙箱、SSRF 实测与持久化审计类负例在本环境仍无法执行；`RED-*`/`SEC-*` 计划保持 `未执行`。

## 2. P7 扩展场景映射表

> 列说明：`夹具入口/触发` 指被测夹具的公开入口或构造方式；`期望结果` 为错误变体或行为不变量；`边界说明` 明确该断言只覆盖进程内夹具模型。所有表行均为 `fixture-only`，非安全验收；本目录不加载真实网页，不发网络请求，不落盘。

### 2.1 `session_log`（P7-01 进程内会话记录夹具；守卫文件 `apps/aiweb-console/tests/session_log_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；只检查进程内存中的会话记录、序号与有界淘汰，不启动监听或进程、不发网络请求、不读写文件系统，会话记录仅驻留进程内存、进程重启即丢失。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P7-SEC-01-01 | 会话记录初始非空或报告把夹具标成验收结论 | `session::reset()` 与 `session::reset_seq_for_test()` 后读取 `session::records()` 与 `session::report()` | `records()` 为空；`report.fixture_only` 为真、`acceptance == "fixture_only"`、`boundary` 非空，`total_runs`/`passed_runs`/`step_total`/`expected_rejected_total`/`unexpected_total` 全为 0 且 `records` 为空 | `red_p7_01_session_initially_empty` | fixture-only；进程内存状态，无持久化，非安全验收 |
| P7-SEC-01-02 | 单次记录丢失计数、错配场景或叠加非期望步骤 | 以 `origin-isolation` 的 `ScenarioResult` 调用 `session::record_single`，随后读 `records()` 与 `report()` | `seq == 1`、`kind == "single"`、`scenario == "origin-isolation"`、`ok`、步骤数、`rejected_count`、`unexpected_count` 均与运行结果一致；`report.total_runs == 1`、`passed_runs == 1`，汇总与各计数一致 | `red_p7_01_record_single_counts` | fixture-only；纯内存聚合，不落盘 |
| P7-SEC-01-03 | 批量聚合漏算步骤或把 8 个场景拆成多条记录 | 对 `scenarios::scenario_ids()` 的 8 个结果调用 `session::record_batch` 并校验 `report()` | 仅一条 `seq == 1`、`kind == "batch"`、`scenario == "__batch__"`、`ok` 为真；`step_count`/`rejected_count`/`unexpected_count` 为 8 个场景之和；`report.total_runs == 1` 且汇总一致 | `red_p7_01_record_batch_aggregates` | fixture-only；仅编排既有夹具结果 |
| P7-SEC-01-04 | `reset()` 清空记录后 seq 复用导致序号冲突 | `record_single("handoff")` 两次后调用 `session::reset()`，再记录一次并比对 `seq` | 两次记录 `seq` 为 1、2；`reset()` 后 `records()` 为空；新记录 `seq == 3`（seq 不复用、单调递增），`records()` 仅含该条 | `red_p7_01_seq_monotonic_after_reset` | fixture-only；序号仅驻留进程内存，重启即丢失 |
| P7-SEC-01-05 | 记录无限增长导致内存无界或淘汰后序号断档 | 连续 70 次 `session::record_single(&result)` 后检查 `records()` 与 `report()` | 仅保留 `MAX_RECORDS == 64` 条，首条 `seq == 7`、末条 `seq == 70`，相邻 `seq` 严格 +1；`report.total_runs == 64`（有界淘汰 64 条） | `red_p7_01_bounded_retention` | fixture-only；有界淘汰不等于持久化审计留存 |
| P7-SEC-01-06 | 空批次被当作合法运行并写入记录 | `session::validate_batch_ids(&[])` | 返回 `Err("invalid_scenario")`，空批次显式拒绝，不生成记录 | `red_p7_01_validate_batch_empty_rejected` | fixture-only；纯校验函数，无请求与磁盘 |
| P7-SEC-01-07 | 批次中夹带未知场景 ID 被模糊匹配或部分放行 | `validate_batch_ids` 传入 `["origin-isolation", "does-not-exist"]` 与 `["does-not-exist"]` | 两者均返回 `Err("unknown_scenario")`；整批拒绝，合法项不被部分执行，精确匹配无归一化 | `red_p7_01_validate_batch_unknown_rejected` | fixture-only；无外部场景注册表 |
| P7-SEC-01-08 | 超过 `MAX_BATCH_SIZE` 的批次或边界长度处理错误 | `validate_batch_ids` 传入 `MAX_BATCH_SIZE + 1` 个 `handoff`、完整 8 个 ID 与 2 个 ID | 超限返回 `Err("invalid_scenario")`；8 个 ID（`MAX_BATCH_SIZE`）与 2 个 ID 子集均返回 `Ok` 原序列，边界 inclusive | `red_p7_01_validate_batch_oversize_rejected` | fixture-only；上限为进程内常量，非网络限流 |

### 2.2 `console_batch_api`（P7-01 控制台批量场景 API 夹具；守卫文件 `apps/aiweb-console/tests/console_batch_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅以内存请求字符串调用 `handle_request` 并检查响应形状/错误体与内存会话记录，不启动监听、不发网络请求、不读写文件系统，记录仅驻留进程内存、进程重启即丢失。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P7-SEC-02-01 | `/api/run` 成功却未追加会话记录或记录计数错配 | `POST /api/run` 传入 `{"scenario":"origin-isolation"}`，随后 `GET /api/runs` | 前者 200 OK、`application/json; charset=utf-8` 且含 `"ok":true`；后者返回单条 `seq:1`、`kind:"single"`、`scenario:"origin-isolation"`，步骤/拒绝/非期望计数与运行结果相等 | `red_p7_01_api_run_appends_record` | fixture-only；内存请求分派，无监听 |
| P7-SEC-02-02 | 全量批量运行漏场景、乱序或产生多条会话记录 | `POST /api/run-batch` 传入 `{"all":true}`，随后 `GET /api/runs` | 200 OK，body 含 `"ok":true`、`"batch_id":"batch-1"`、`"count":8` 且 `"ok":true` 共 9 次，8 个场景按固定顺序出现；`/api/runs` 仅一条 `seq:1`、`kind:"batch"`、`scenario:"__batch__"` 且聚合计数正确 | `red_p7_01_api_batch_all_runs_eight` | fixture-only；不启动进程或网络 |
| P7-SEC-02-03 | 显式 ID 批量顺序漂移或聚合与子集不一致 | `POST /api/run-batch` 传入 `{"scenarios":["handoff","page-ownership"]}`，随后 `GET /api/runs` | 200 OK，`"batch_id":"batch-1"`、`"count":2`，`handoff` 出现在 `page-ownership` 之前；`/api/runs` 仅一条 `seq:1`、`kind:"batch"`，聚合计数等于两场景之和 | `red_p7_01_api_batch_explicit_ids` | fixture-only；仅内存调用链 |
| P7-SEC-02-04 | 批次含未知场景被部分执行或错误变体错误 | `POST /api/run-batch` 传入 `{"scenarios":["origin-isolation","does-not-exist"]}`，再查 `GET /api/runs` | 返回 400 Bad Request，body 精确为 `{"ok":false,"error":"unknown_scenario"}`（即 `400 {"ok":false,"error":"unknown_scenario"}`）；整批拒绝不部分执行，`/api/runs` 为 `[]` | `red_p7_01_api_batch_unknown_scenario_400` | fixture-only；无真实请求体解析缓冲 |
| P7-SEC-02-05 | 空/畸形/超量批次输入被放行或错误体不一致 | `POST /api/run-batch` 依次传入 `{}`、`{"scenarios":[]}`、`{"all":false}`、9 个重复 ID、`{"scenarios":[""]}`、尾随逗号、尾随文本、`{"all":"true"}` | 8 种输入均返回 400 Bad Request，body 精确为 `{"ok":false,"error":"invalid_scenario"}`；`/api/runs` 保持 `[]`，整批拒绝不部分执行 | `red_p7_01_api_batch_invalid_input_400` | fixture-only；纯函数 JSON 校验 |
| P7-SEC-02-06 | `/api/runs` 与 `/api/report` 形状漂移、seq 复用或声明弱化 | 依次 `POST /api/run`、`POST /api/run-batch {"all":true}`，再 `GET /api/runs` 与 `GET /api/report` | `/api/runs` 200 OK、无换行，含 `"seq":1,"kind":"single"` 与 `"seq":2,"kind":"batch"` 且顺序正确；`/api/report` 含 `"fixture_only":true`、`"acceptance":"fixture_only"`、`"total_runs":2`、`"passed_runs":2`、`"unexpected_total":0`、`"records":[`，并含 `进程内存` 与 `NOT durable audit evidence` | `red_p7_01_api_runs_and_report_shape` | fixture-only；报告仅描述内存态，非持久化审计证据 |
| P7-SEC-02-07 | `/api/reset` 未清空记录或重置后 seq 复用 | 两次 `POST /api/run` 后 `POST /api/reset`，查 `/api/runs` 与 `/api/report`，再 `POST /api/run` | reset 返回 200 OK 与 `{"ok":true,"reset":true}`；`/api/runs` 为 `[]`、`report` 含 `"total_runs":0`；再次运行后仅一条 `"seq":3,`，不复用 1、2 | `red_p7_01_api_reset_clears_records` | fixture-only；仅清空进程内存，重启同样丢失 |
| P7-SEC-02-08 | 错误方法/路径命中新端点或超大请求未被拒绝 | `GET /api/run-batch`、`POST /api/runs`、`POST /api/report`、`GET /api/reset`，以及长度 > 65,536 的 `POST /api/run-batch`；另查 `GET /` | 四个错误路由均 404 Not Found、`{"ok":false,"error":"not_found"}` 且渲染以 `HTTP/1.1 404 Not Found\r\n` 开头；超大请求返回 400 `{"ok":false,"error":"malformed_request"}`；`GET /` 返回 200 与 `ui::page_html()` | `red_p7_01_api_batch_route_guards` | fixture-only；响应头为字符串渲染，未发网络 |

### 2.3 `console_batch_ui`（P7-02 批量与会话记录 UI 面板夹具；守卫文件 `apps/aiweb-console/tests/ui_batch_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查 `ui::page_html()` 内嵌 HTML 字符串常量，不启动进程、不加载真实网页、不发网络请求、不执行 DOM/JS，不构成浏览器兼容、安全验收或持久化审计证据。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P7-SEC-03-01 | 批量/会话记录面板按钮或容器缺失 | 检查 `page_html()` 中 `btn-run-batch`、`btn-runs`、`btn-report`、`btn-reset`、`runs`、`report` 的 `id="..."` 与标题、`BATCH_ENDPOINTS` 常量 | 6 个 ID 均存在；含 `批量与会话记录 / Batch &amp; session log`、`Run all scenarios` 与 `var BATCH_ENDPOINTS = ['/api/run-batch', '/api/runs', '/api/report', '/api/reset'];` | `red_p7_02_batch_panel_buttons_present` | fixture-only；仅内嵌 HTML 字符串常量 |
| P7-SEC-03-02 | 批量请求绕过 `/api/run-batch` 或缺失 POST/JSON 形状 | 检查 `page_html()` 中 `runBatch` 的 fetch 调用与渲染/状态调用 | 含 `fetch('/api/run-batch', {`、`method: 'POST'`、`'Content-Type': 'application/json'`、`body: body`、`JSON.stringify({all: true})`、`async function runBatch(body)`、`render(data);` 与 `setStatus(` | `red_p7_02_batch_request_uses_run_batch_endpoint` | fixture-only；不加载真实网页、不发网络请求 |
| P7-SEC-03-03 | 新端点文案或说明从页面缺失 | 检查 `page_html()` 中四个新端点字符串与六个端点说明文案 | 含 `'/api/run-batch'`、`'/api/runs'`、`'/api/report'`、`'/api/reset'`，以及 `POST /api/run-batch`、`GET /api/runs`、`GET /api/report`、`POST /api/reset`、`GET /api/scenarios`、`POST /api/run` | `red_p7_02_runs_report_reset_endpoints_listed` | fixture-only；仅文本声明检查，不实际请求 |
| P7-SEC-03-04 | 批量渲染使用 HTML 注入路径或缺失 `textContent` 清空 | 检查 `page_html()` 的渲染实现与危险 token | 含 `textContent`、`document.createElement`、`renderSteps`、`runs.textContent = JSON.stringify(data, null, 2);`、`report.textContent = JSON.stringify(data, null, 2);`、`runs.textContent = ''`、`report.textContent = ''`；不含 `innerHTML`、`eval`、`document.write` | `red_p7_02_batch_render_uses_text_content_only` | fixture-only；无 DOM/JS 引擎执行，非浏览器兼容结论 |
| P7-SEC-03-05 | 页面出现外部 URL、外链标签或动态代码执行入口 | 扫描 `page_html()` 全文中的禁用 token 列表 | `http://`、`https://`、`<link`、`<script src`、`@import`、`url(`、`innerHTML`、`eval`、`document.write` 均不出现 | `red_p7_02_no_external_urls_or_eval` | fixture-only；纯字符串扫描，不联网 |
| P7-SEC-03-06 | 边界声明横幅或进程内存非持久化提示被删除/弱化 | 检查 `page_html()` 中的中英文边界与非持久化文案 | 含 `非浏览器 / 非安全验收 / 仅夹具展示`、`controlled in-process fixture; NOT browser / sandbox / security acceptance`、`localhost-only`、`Localhost-only console for AI invocation`、`不加载真实网页`、`进程内存`、`重启即丢失`、`非持久化审计证据`、`不是持久化审计证据`、`process memory only`、`lost on process restart`、`批量只编排既有夹具`、`不构成安全验收` | `red_p7_02_boundary_banner_and_non_durable_notice_preserved` | fixture-only；文案存在性检查，非安全验收 |
| P7-SEC-03-07 | 既有场景工作台契约被新增面板破坏 | 检查 `page_html()` 中 8 个 `data-scenario`、既有端点与白名单 | 8 个场景 ID 属性齐全；含 `'/api/scenarios'`、`'/api/run'`、`fetch('/api/run', {`、`SCENARIOS.indexOf(id) < 0`、`var SCENARIOS = ['origin-isolation'`、`id="steps"`、`id="output"` | `red_p7_02_existing_scenario_contract_preserved` | fixture-only；仅常量文本匹配 |
| P7-SEC-03-08 | 批量按钮未绑定对应处理器或绕过处理器 | 检查 `page_html()` 中四个按钮的点击监听与异步处理函数 | 含 `addEventListener('click'`、`runBatch(`、`loadRuns(`、`loadReport(`、`resetSession(`，以及四个 `document.getElementById('btn-...').addEventListener('click'` 绑定与 `async function loadRuns()`/`loadReport()`/`resetSession()` | `red_p7_02_batch_buttons_wired_to_handlers` | fixture-only；无真实点击事件执行 |

## 3. 覆盖统计（fixture-only）

| 模块 | 守卫文件 | 场景行数 | 去重守卫数 | 覆盖程度 |
|---|---|---|---|---|
| `session_log` | `apps/aiweb-console/tests/session_log_regressions.rs` | 8 | 8 | fixture-only |
| `console_batch_api` | `apps/aiweb-console/tests/console_batch_regressions.rs` | 8 | 8 | fixture-only |
| `console_batch_ui` | `apps/aiweb-console/tests/ui_batch_regressions.rs` | 8 | 8 | fixture-only |
| 合计 | — | 24 | 24 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

1. 本次**未修改** v1.0、v1.1、v1.2、v1.3、v1.4 五个历史目录的正文字节；v1.5 校验器对五者做整文件 SHA-256 固定校验，任何改动都会失败。
2. 本次**未改动**任何生产代码语义、其它测试、WBS/索引、README 或红绿门禁；`tests/scripts/run_all.sh` 仅在 v1.4 校验行后追加 v1.5 校验行。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，56 项群组/对抗计划全部保持 `未执行`，公网保持关闭，`tests/results/verified_execution.json` 缺失，`release_gate` 仍为 BLOCKED。
4. 在具备真实浏览器、真实 OS 沙箱、可控网络出口与持久化审计的受控环境中，仍需补齐 P7 控制台批量执行与会话记录的真实环境负例证据；在此之前不得以本目录宣称生产防护、浏览器兼容或持久化审计完成。
