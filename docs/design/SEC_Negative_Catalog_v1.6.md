---
document_id: AIPWE-SEC-CAT-007
name: "SEC 负例目录 v1.6（P8 AI 调用契约与可复现会话快照夹具守卫映射）"
version: 1.6.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-27
language: zh-CN
supersedes_note: "v1.0/v1.1/v1.2/v1.3/v1.4/v1.5 保留为历史记录，整文件 SHA-256 固定校验，不修改"
---

# AIPWE — SEC 负例目录 v1.6（P8 AI 调用契约与可复现会话快照夹具守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-007 |
| version | 1.6.0 |
| date | 2026-12-27 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001）；`docs/design/SEC_Negative_Catalog_v1.1.md`（AIPWE-SEC-CAT-002）；`docs/design/SEC_Negative_Catalog_v1.2.md`（AIPWE-SEC-CAT-003）；`docs/design/SEC_Negative_Catalog_v1.3.md`（AIPWE-SEC-CAT-004）；`docs/design/SEC_Negative_Catalog_v1.4.md`（AIPWE-SEC-CAT-005）；`docs/design/SEC_Negative_Catalog_v1.5.md`（AIPWE-SEC-CAT-006）；以上六者均为历史记录，整文件 SHA-256 固定校验，不修改 |
| 覆盖对象 | P8 AI 调用契约与可复现会话快照（本地回环夹具）：`contract_core` 契约与快照核心、`console_contract_api` 契约 API、`console_contract_ui` 契约 UI 面板 |

## 0. 定位声明（必读）

1. 本目录是 **P8 AI 调用契约与可复现会话快照（本地回环夹具）守卫覆盖映射（FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE）**，全部条目均为 `fixture-only`，**非安全验收 / 非浏览器兼容 / 非持久化审计证据 / 非渗透测试**，也不构成生产防护或真实环境门禁通过依据。这里只登记进程内夹具测试对指定非法输入、非法状态转换与边界不变量是否显式拒绝、失效或保持。
2. 本目录覆盖的守卫测试引用路径以 `apps/aiweb-console/tests/...` 为基准：`contract_core` 对应 `apps/aiweb-console/tests/contract_regressions.rs` 与 `apps/aiweb-console/tests/transcript_regressions.rs`，`console_contract_api` 对应 `apps/aiweb-console/tests/console_contract_regressions.rs`，`console_contract_ui` 对应 `apps/aiweb-console/tests/ui_contract_regressions.rs`。所有守卫函数名均按 P8 守卫映射逐项登记，全部为 `red_p8_*` 集成测试；不加载真实网页、不发网络请求、不落盘。
3. 会话快照、摘要比对结果与 seq 计数器仅驻留进程内存，进程重启即丢失；`fixture-only` 断言不能升级为持久化审计证据。Fixture 红测通过 **不等于** 群组/对抗计划通过；`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**。
4. 对齐 Test_Design §8 红线：**未构建真实 OS 安全隔离与真实浏览器环境时，任何夹具守卫通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED。
5. 覆盖程度定义：`fixture-only` = 仅有进程内夹具断言；真实环境（内核/网络/浏览器/DOM 与 JS 引擎/持久化/多进程）缺口不因本目录登记而消失。

## 1. 与 v1.0 / v1.1 / v1.2 / v1.3 / v1.4 / v1.5 的关系

- v1.0、v1.1、v1.2、v1.3、v1.4、v1.5 六个历史目录继续保留，不重写、不删改、不重编号；六者均做整文件 SHA-256 固定校验，任何字节改动都会使 v1.6 校验器失败。
- v1.6 新增 **P8 AI 调用契约与可复现会话快照夹具守卫映射**（第 2 节，按三个守卫模块独立成表，编号 `P8-SEC-01-01` 至 `P8-SEC-03-08`），登记 `red_p8_*` 集成守卫的负例输入/触发、期望错误变体或行为不变量与边界说明；历史目录中既有的 `fixture-only` 或“无守卫（仅计划）”判定不因 v1.6 而升级为真实环境证据。
- v1.6 不改变历史结论：真实网络、真实浏览器隔离、OS 沙箱、SSRF 实测与持久化审计类负例在本环境仍无法执行；`RED-*`/`SEC-*` 计划保持 `未执行`。

## 2. P8 扩展场景映射表

> 列说明：`夹具入口/触发` 指被测夹具的公开入口或构造方式；`期望结果` 为错误变体或行为不变量；`边界说明` 明确该断言只覆盖进程内夹具模型。所有表行均为 `fixture-only`，非安全验收；本目录不加载真实网页，不发网络请求，不落盘。

### 2.1 `contract_core`（P8-01 AI 调用契约与可复现会话快照核心夹具；守卫文件 `apps/aiweb-console/tests/contract_regressions.rs` 与 `apps/aiweb-console/tests/transcript_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查进程内存中的契约定义、SHA-256 摘要计算、会话快照与比对/查询纯函数，不启动监听或进程、不发网络请求、不读写文件系统，会话快照仅驻留进程内存、进程重启即丢失，非浏览器兼容、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P8-SEC-01-01 | 契约夹具把内存态误标为验收结论或边界声明缺失 | 读取契约夹具的边界标记与报告字段 | `fixture-only` 边界标记保持，非安全验收、非持久化审计证据，不得给出生产防护或浏览器兼容结论 | `red_p8_01_contract_fixture_only_boundary` | fixture-only；进程内存状态，无持久化，非安全验收 |
| P8-SEC-01-02 | 契约端点清单或场景 ID 清单漂移、漏项或重复 | 读取契约夹具公开的端点与场景标识清单 | 端点与场景 ID 集合与约定一致，不多不少、顺序稳定，不引入臆造端点 | `red_p8_01_contract_endpoints_and_scenarios` | fixture-only；仅内存契约常量，无监听 |
| P8-SEC-01-03 | 契约示例缺失或错误码变体错配、吞错 | 读取契约示例集与错误码变体表 | 合法与非法输入示例齐全，错误变体彼此区分且不混用、不吞错 | `red_p8_01_contract_examples_and_error_codes` | fixture-only；纯契约文本/结构断言 |
| P8-SEC-01-04 | SHA-256 对已知向量给出偏差摘要 | 以固定已知向量（含空串与边界长度）调用摘要函数 | 各向量输出与固定十六进制摘要逐项一致，不因输入边界出现偏差 | `red_p8_01_sha256_known_vectors` | fixture-only；纯计算，不落盘、不联网 |
| P8-SEC-01-05 | 非十六进制、长度错误或空摘要被放行 | 向摘要合法性校验传入畸形 hex、长度不符与空字符串 | 非法摘要显式拒绝，合法 64 位十六进制摘要通过，不静默归一或截断 | `red_p8_01_sha256_hex_validation` | fixture-only；纯校验函数，无请求与磁盘 |
| P8-SEC-01-06 | 相同会话快照重复计算产生不同摘要 | 对同一内存会话快照重复调用摘要计算 | 同输入同输出，摘要确定性一致，不引入时间、随机数或进程外状态 | `red_p8_01_transcript_digest_deterministic` | fixture-only；仅进程内确定性，非持久化证据 |
| P8-SEC-01-07 | 会话记录变更后摘要未随之变化 | 变更内存会话记录（追加/修改步骤）后重新计算摘要 | 摘要随会话内容变化，遗漏步骤或篡改均导致摘要不一致并可被检出 | `red_p8_01_transcript_reflects_session_changes` | fixture-only；进程内存快照，进程重启即丢失 |
| P8-SEC-01-08 | 会话快照越界或字段形状漂移并伪装为审计证据 | 构造越界/空会话快照并读取结构与边界声明 | 形状字段与 `fixture-only` 边界声明保持，越界输入被拒绝或明确标记，不伪装持久化审计证据 | `red_p8_01_transcript_boundary_and_shape` | fixture-only；边界仅覆盖内存快照模型 |
| P8-SEC-01-09 | 摘要比对把不一致判为匹配或漏报差异 | 以一致与不一致的 JSON/摘要对调用比对夹具 | 一致判为匹配、不一致判为不匹配并给出可辨识差异，不漏报、不吞错 | `red_p8_01_compare_json_match_and_mismatch` | fixture-only；纯内存比对，无真实网页 |
| P8-SEC-01-10 | 会话记录查询过滤失效或非法 query 被放行 | 按 kind 过滤与传入非法/未知 query 参数查询内存记录 | 过滤仅返回匹配 kind 的记录，非法或未知参数被显式拒绝，不返回臆造数据 | `red_p8_01_runs_query_filter_and_reject` | fixture-only；仅内存集合查询，不落盘 |

### 2.2 `console_contract_api`（P8-04 契约 API 夹具；守卫文件 `apps/aiweb-console/tests/console_contract_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅以内存请求字符串调用 `handle_request` 并检查响应形状、错误体与内存会话记录，不启动监听、不发网络请求、不读写文件系统，记录仅驻留进程内存、进程重启即丢失，非浏览器兼容、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P8-SEC-02-01 | `/api/contract` 响应形状漂移或边界声明丢失 | 以内存请求字符串调用 `GET /api/contract` | 200 OK、JSON 响应形状与契约边界/示例字段齐全，不夹带安全验收或生产防护结论 | `red_p8_04_contract_route_shape` | fixture-only；内存请求分派，无监听 |
| P8-SEC-02-02 | `/api/transcript` 摘要与快照字段形状漂移 | 以内存请求字符串调用 `GET /api/transcript` | 返回确定性摘要与快照字段，并声明 `fixture-only` 与进程内存边界，非持久化审计证据 | `red_p8_04_transcript_route_shape` | fixture-only；不启动进程或网络 |
| P8-SEC-02-03 | 比对路由把不匹配判为匹配或错误形状 | 以一致与不一致的摘要对调用 `POST /api/compare` | 匹配与不匹配结果各自正确且响应形状一致，不吞错、不误判 | `red_p8_04_compare_route_match_and_mismatch` | fixture-only；仅内存调用链 |
| P8-SEC-02-04 | 非法摘要被比对路由接收或错误码不一致 | 向 `POST /api/compare` 传入非十六进制、长度不符或空摘要 | 返回 400 Bad Request 与非法摘要错误变体，显式拒绝且不更新内存会话记录 | `red_p8_04_compare_route_invalid_digest_400` | fixture-only；纯函数 JSON 校验，无真实请求缓冲 |
| P8-SEC-02-05 | `/api/runs` 的 kind 过滤与 limit 截断错误 | 以不同 `kind`、`limit` 组合调用 `GET /api/runs` | 仅返回匹配 kind 的记录，按 limit 有界返回，顺序与计数一致 | `red_p8_04_runs_query_kind_and_limit` | fixture-only；有界内存查询，非持久化留存 |
| P8-SEC-02-06 | 非法 kind 或非数字/负数/超界 limit 被放行 | 向 `GET /api/runs` 传入未知 kind、非数字与越界 limit | 返回 400 Bad Request 与对应错误变体，整次查询拒绝、不返回部分结果 | `red_p8_04_runs_query_invalid_400` | fixture-only；上限为进程内常量，非网络限流 |
| P8-SEC-02-07 | 错误方法/路径命中契约端点或 reset 未清空状态 | 调用 `GET /api/compare`、`POST /api/contract`、`POST /api/transcript`、`POST /api/reset` 后查 `/api/runs` | 错误路由返回 404 与 `not_found`；reset 返回 200 并清空内存记录且不复用序号 | `red_p8_04_contract_route_guards_and_reset` | fixture-only；仅清空进程内存，重启同样丢失 |
| P8-SEC-02-08 | 新增契约路由破坏既有端点契约 | 依次调用 `GET /`、`GET /api/scenarios`、`POST /api/run`、`POST /api/run-batch`、`GET /api/runs`、`GET /api/report` | 既有端点响应形状与错误变体保持原语义，不被契约路由覆盖或弱化声明 | `red_p8_04_existing_routes_unchanged` | fixture-only；响应头为字符串渲染，未发网络 |

### 2.3 `console_contract_ui`（P8-02 契约 UI 面板夹具；守卫文件 `apps/aiweb-console/tests/ui_contract_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查 `ui::page_html()` 内嵌 HTML 字符串常量，不启动进程、不加载真实网页、不发网络请求、不执行 DOM/JS，不构成浏览器兼容、安全验收或持久化审计证据。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P8-SEC-03-01 | 契约面板按钮或容器缺失 | 检查 `page_html()` 中契约面板的按钮与输出区 `id="..."` | 契约面板按钮与输出容器 ID 齐全，文案标明 `fixture-only` 与非安全验收 | `red_p8_02_contract_panel_buttons_present` | fixture-only；仅内嵌 HTML 字符串常量 |
| P8-SEC-03-02 | 契约端点说明从页面缺失或被弱化 | 检查 `page_html()` 中契约相关端点字符串与说明文案 | 契约端点列表与说明齐全，不宣称真实网络、浏览器兼容或安全验收 | `red_p8_02_contract_endpoints_listed` | fixture-only；仅文本声明检查，不实际请求 |
| P8-SEC-03-03 | 契约请求绕过预期端点或缺失 POST/JSON 形状 | 检查 `page_html()` 中契约请求的 fetch 调用与参数序列化 | 请求指向预期端点，使用正确方法与 JSON 头，请求体按约定序列化 | `red_p8_02_contract_requests_use_expected_endpoints` | fixture-only；不加载真实网页、不发网络请求 |
| P8-SEC-03-04 | 校验摘要按钮未绑定处理器或绕过处理器 | 检查 `page_html()` 中摘要校验按钮的点击监听与异步处理函数 | 点击监听绑定到校验处理器，校验结果写入纯文本输出区，不绕过校验端点 | `red_p8_02_verify_digest_ui_wiring` | fixture-only；无真实点击事件执行 |
| P8-SEC-03-05 | 契约渲染使用 HTML 注入路径或缺失 `textContent` 清空 | 检查 `page_html()` 的契约渲染实现与危险 token | 仅使用 `textContent` 与 `createElement` 等安全文本路径；不含 `innerHTML`、`eval`、`document.write` | `red_p8_02_contract_render_uses_text_content_only` | fixture-only；无 DOM/JS 引擎执行，非浏览器兼容结论 |
| P8-SEC-03-06 | 页面出现外部 URL、外链标签或动态代码执行入口 | 扫描 `page_html()` 全文中的禁用 token 列表 | `http://`、`https://`、`<link`、`<script src`、`@import`、`url(`、`innerHTML`、`eval`、`document.write` 均不出现 | `red_p8_02_no_external_urls_or_eval` | fixture-only；纯字符串扫描，不联网 |
| P8-SEC-03-07 | 边界声明横幅或进程内存非持久化提示被删除/弱化 | 检查 `page_html()` 中的中英文边界与非持久化文案 | 非浏览器/非安全验收、localhost-only、不加载真实网页、进程内存、重启即丢失、非持久化审计证据等文案齐全 | `red_p8_02_boundary_banner_and_non_durable_notice_preserved` | fixture-only；文案存在性检查，非安全验收 |
| P8-SEC-03-08 | 既有批量与场景工作台契约被新增面板破坏 | 检查 `page_html()` 中 8 个 `data-scenario`、既有按钮与端点白名单 | 8 个场景 ID 与既有批量/场景端点、面板契约保持原样，不被新增契约面板覆盖 | `red_p8_02_existing_batch_and_scenario_contract_preserved` | fixture-only；仅常量文本匹配 |

## 3. 覆盖统计（fixture-only）

| 模块 | 守卫文件 | 场景行数 | 去重守卫数 | 覆盖程度 |
|---|---|---|---|---|
| `contract_core` | `apps/aiweb-console/tests/contract_regressions.rs` 与 `apps/aiweb-console/tests/transcript_regressions.rs` | 10 | 10 | fixture-only |
| `console_contract_api` | `apps/aiweb-console/tests/console_contract_regressions.rs` | 8 | 8 | fixture-only |
| `console_contract_ui` | `apps/aiweb-console/tests/ui_contract_regressions.rs` | 8 | 8 | fixture-only |
| 合计 | — | 26 | 26 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

1. 本次**未修改** v1.0、v1.1、v1.2、v1.3、v1.4、v1.5 六个历史目录的正文字节；v1.6 校验器对六者做整文件 SHA-256 固定校验，任何改动都会失败。
2. 本次**未改动**任何 Rust 源码、其它测试、WBS/索引、README、LICENSE、ADR、DEC 或红绿门禁；`tests/scripts/run_all.sh` 仅在 v1.5 校验行后追加 v1.6 校验行。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，56 项群组/对抗计划全部保持 `未执行`，公网保持关闭，`tests/results/verified_execution.json` 缺失，`release_gate` 仍为 BLOCKED。
4. 在具备真实浏览器、真实 OS 沙箱、可控网络出口与持久化审计的受控环境中，仍需补齐 P8 AI 调用契约与会话快照的真实环境负例证据；在此之前不得以本目录宣称生产防护、浏览器兼容或持久化审计完成。
