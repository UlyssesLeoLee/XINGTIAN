---
document_id: AIPWE-SEC-CAT-008
name: "SEC 负例目录 v1.7（P9 步骤级轨迹与可复现快照诊断夹具守卫映射）"
version: 1.7.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-28
language: zh-CN
supersedes_note: "v1.0/v1.1/v1.2/v1.3/v1.4/v1.5/v1.6 保留为历史记录，整文件 SHA-256 固定校验，不修改"
---

# AIPWE — SEC 负例目录 v1.7（P9 步骤级轨迹与可复现快照诊断夹具守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-008 |
| version | 1.7.0 |
| date | 2026-12-28 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001）；`docs/design/SEC_Negative_Catalog_v1.1.md`（AIPWE-SEC-CAT-002）；`docs/design/SEC_Negative_Catalog_v1.2.md`（AIPWE-SEC-CAT-003）；`docs/design/SEC_Negative_Catalog_v1.3.md`（AIPWE-SEC-CAT-004）；`docs/design/SEC_Negative_Catalog_v1.4.md`（AIPWE-SEC-CAT-005）；`docs/design/SEC_Negative_Catalog_v1.5.md`（AIPWE-SEC-CAT-006）；`docs/design/SEC_Negative_Catalog_v1.6.md`（AIPWE-SEC-CAT-007）；以上七者均为历史记录，整文件 SHA-256 固定校验，不修改 |
| 覆盖对象 | P9 步骤级轨迹与可复现快照诊断（本地回环夹具）：`trace_core` 轨迹与快照核心、`console_diagnostics_api` 诊断 API、`console_diagnostics_ui` 诊断 UI 面板 |

## 0. 定位声明（必读）

1. 本目录是 **P9 步骤级轨迹与可复现快照诊断（本地回环夹具）守卫覆盖映射（FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE）**，全部条目均为 `fixture-only`，**非安全验收 / 非浏览器兼容 / 非持久化审计证据 / 非渗透测试**，也不构成生产防护或真实环境门禁通过依据。这里只登记进程内夹具测试对指定非法输入、非法状态转换、篡改检出与边界不变量是否显式拒绝、失效或保持。
2. 本目录覆盖的守卫测试引用路径以 `apps/aiweb-console/tests/...` 为基准：`trace_core` 对应 `apps/aiweb-console/tests/trace_core_regressions.rs`，`console_diagnostics_api` 对应 `apps/aiweb-console/tests/console_diagnostics_regressions.rs`，`console_diagnostics_ui` 对应 `apps/aiweb-console/tests/ui_diagnostics_regressions.rs`。所有守卫函数名均按 P9 守卫映射逐项登记，全部为 `red_p9_*` 集成测试；不加载真实网页、不发网络请求、不落盘。
3. 步骤级轨迹、会话快照、快照摘要与比对结果仅驻留进程内存，进程重启即丢失；`fixture-only` 断言不能升级为持久化审计证据，快照摘要仅用于进程内可复现性校验。Fixture 红测通过 **不等于** 群组/对抗计划通过；`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**。
4. 对齐 Test_Design §8 红线：**未构建真实 OS 安全隔离与真实浏览器环境时，任何夹具守卫通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED。
5. 覆盖程度定义：`fixture-only` = 仅有进程内夹具断言；真实环境（内核/网络/浏览器/DOM 与 JS 引擎/持久化/多进程）缺口不因本目录登记而消失。

## 1. 与 v1.0 / v1.1 / v1.2 / v1.3 / v1.4 / v1.5 / v1.6 的关系

- v1.0、v1.1、v1.2、v1.3、v1.4、v1.5、v1.6 七个历史目录继续保留，不重写、不删改、不重编号；七者均做整文件 SHA-256 固定校验，任何字节改动都会使 v1.7 校验器失败。
- v1.7 新增 **P9 步骤级轨迹与可复现快照诊断夹具守卫映射**（第 2 节，按三个守卫模块独立成表，编号 `P9-SEC-01-01` 至 `P9-SEC-03-08`），登记 `red_p9_*` 集成守卫的负例输入/触发、期望错误变体或行为不变量与边界说明；历史目录中既有的 `fixture-only` 或“无守卫（仅计划）”判定不因 v1.7 而升级为真实环境证据。
- v1.7 不改变历史结论：真实网络、真实浏览器隔离、OS 沙箱、SSRF 实测与持久化审计类负例在本环境仍无法执行；`RED-*`/`SEC-*` 计划保持 `未执行`。

## 2. P9 扩展场景映射表

> 列说明：`夹具入口/触发` 指被测夹具的公开入口或构造方式；`期望结果` 为错误变体或行为不变量；`边界说明` 明确该断言只覆盖进程内夹具模型。所有表行均为 `fixture-only`，非安全验收；本目录不加载真实网页，不发网络请求，不落盘。

### 2.1 `trace_core`（P9-01 步骤级轨迹与可复现快照核心夹具；守卫文件 `apps/aiweb-console/tests/trace_core_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查进程内存中的步骤轨迹采集、有界与重置、会话快照构造/校验/导入/比对及扩展契约声明，不启动监听或进程、不发网络请求、不读写文件系统，轨迹与会话快照仅驻留进程内存、进程重启即丢失，快照摘要仅作进程内可复现性校验而非持久化审计证据，非浏览器兼容、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P9-SEC-01-01 | 步骤级轨迹漏记步骤、顺序漂移或摘要与步骤不一致 | 对内存会话执行多步骤调用并读取轨迹条目与摘要 | 轨迹逐步记录步骤类型与输入/输出并按序排列，摘要覆盖全部步骤且与轨迹内容一致，不漏记、不错序 | `red_p9_01_trace_captures_steps_and_digest` | fixture-only；进程内存状态，无持久化，非安全验收 |
| P9-SEC-01-02 | 轨迹无界增长或重置后残留旧步骤/复用序号 | 追加超过上限的步骤，随后调用重置并继续采集 | 轨迹按进程内上限有界截断，重置清空既有步骤且序号不复用，不残留旧会话数据 | `red_p9_01_trace_bounded_and_reset` | fixture-only；上限为进程内常量，进程重启即丢失 |
| P9-SEC-01-03 | 同一会话快照重复构造产生不同摘要或字段自相矛盾 | 对同一内存会话与轨迹重复调用快照构造 | 同输入同输出，快照版本号、会话摘要与轨迹摘要自洽一致，不引入时间、随机数或进程外状态 | `red_p9_01_snapshot_deterministic_and_self_consistent` | fixture-only；摘要仅作进程内可复现性校验，非持久化审计证据 |
| P9-SEC-01-04 | 快照内容被篡改或摘要被替换后仍被判为有效 | 修改快照步骤/摘要字段后调用校验函数 | 篡改显式检出并返回校验失败，合法快照通过，不静默归一或忽略不一致字段 | `red_p9_01_snapshot_verify_detects_tampering` | fixture-only；纯内存校验，不落盘、不联网 |
| P9-SEC-01-05 | 快照导入覆盖会话与轨迹失败或导入非法快照被放行 | 导入合法快照与篡改/畸形快照并读取会话与轨迹 | 合法快照还原会话与步骤轨迹及其摘要；非法快照显式拒绝且不污染既有内存状态 | `red_p9_01_snapshot_import_restores_session_and_trace` | fixture-only；仅进程内存还原，进程重启即丢失 |
| P9-SEC-01-06 | 快照比对把不一致判为匹配或漏报差异项 | 以一致与篡改后的快照对调用比对函数 | 一致判为匹配，不一致判为不匹配并报告可辨识差异项，不漏报、不吞错 | `red_p9_01_snapshot_diff_reports_differences` | fixture-only；纯内存比对，非持久化审计证据 |
| P9-SEC-01-07 | 扩展契约漏列或错列 P9 诊断路由与边界声明 | 读取扩展契约夹具公开的 P9 路由清单与边界字段 | 路由清单与约定一致、不多不少且不臆造端点，`fixture-only` 与非安全验收声明保持 | `red_p9_01_extension_contract_describes_p9_routes` | fixture-only；仅内存契约常量，无监听 |

### 2.2 `console_diagnostics_api`（P9-04 诊断 API 夹具；守卫文件 `apps/aiweb-console/tests/console_diagnostics_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅以内存请求字符串调用 `handle_request` 并检查响应形状、错误体与内存会话/轨迹状态，不启动监听、不发网络请求、不读写文件系统，轨迹与快照仅驻留进程内存、进程重启即丢失，非浏览器兼容、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P9-SEC-02-01 | 轨迹路由形状漂移或边界声明丢失 | 以内存请求字符串调用轨迹诊断路由 | 200 OK、JSON 响应形状与步骤/摘要字段齐全，声明 `fixture-only` 与进程内存边界，不夹带安全验收结论 | `red_p9_04_trace_route_shape` | fixture-only；内存请求分派，无监听 |
| P9-SEC-02-02 | 快照导出响应字段缺失或摘要非确定性 | 以内存请求字符串调用快照导出路由 | 返回确定性摘要与完整快照字段，形状稳定且声明非持久化审计证据 | `red_p9_04_export_route_shape` | fixture-only；不启动进程或网络，不落盘 |
| P9-SEC-02-03 | 快照验签路由把篡改判为有效或错误码混用 | 以合法与篡改后的快照调用验签路由 | 合法判为有效、篡改显式判为无效并返回可区分错误变体，不吞错、不误判 | `red_p9_04_verify_route_valid_and_tampered` | fixture-only；摘要仅作进程内可复现性校验 |
| P9-SEC-02-04 | 快照导入路由接收非法快照或污染既有状态 | 以合法与畸形/篡改快照调用导入路由并复查轨迹 | 合法导入还原会话与轨迹，非法导入返回显式错误且不修改既有内存状态 | `red_p9_04_import_route_valid_and_invalid` | fixture-only；进程内存状态，进程重启即丢失 |
| P9-SEC-02-05 | 快照比对路由把差异判为相等或漏报差异 | 以相等与不一致快照对调用比对路由 | 相等与不同各自给出正确结果与一致响应形状，差异项可辨识，不漏报 | `red_p9_04_diff_route_equal_and_different` | fixture-only；纯内存调用链，非持久化证据 |
| P9-SEC-02-06 | 扩展契约路由漏项、臆造端点或弱化边界声明 | 以内存请求字符串调用扩展契约路由 | 200 OK 且 P9 路由清单与约定一致，不臆造端点，`fixture-only` 与非安全验收声明保持 | `red_p9_04_extension_contract_route_shape` | fixture-only；仅内存响应文本检查 |
| P9-SEC-02-07 | 畸形/越界/空请求体被诊断路由放行或错误码不一致 | 向诊断类 POST 路由传入非法 JSON、缺字段与空请求体 | 返回 400 Bad Request 与明确错误变体，显式拒绝且不更新内存会话与轨迹 | `red_p9_04_invalid_bodies_return_400` | fixture-only；纯函数 JSON 校验，无真实请求缓冲 |
| P9-SEC-02-08 | 新增 P9 诊断路由破坏既有 P8 端点契约 | 依次调用既有 `/`、`/api/scenarios`、`/api/run`、`/api/runs`、`/api/report` 与契约端点 | 既有端点响应形状与错误变体保持原语义，不被诊断路由覆盖或弱化声明 | `red_p9_04_existing_p8_routes_unchanged` | fixture-only；响应头为字符串渲染，未发网络 |

### 2.3 `console_diagnostics_ui`（P9-02 诊断 UI 面板夹具；守卫文件 `apps/aiweb-console/tests/ui_diagnostics_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查 `ui::page_html()` 内嵌 HTML 字符串常量，不启动进程、不加载真实网页、不发网络请求、不执行 DOM/JS，不构成浏览器兼容、安全验收或持久化审计证据。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P9-SEC-03-01 | 诊断面板按钮或输出容器缺失 | 检查 `page_html()` 中诊断面板的按钮与输出区 `id="..."` | 诊断面板按钮与输出容器 ID 齐全，文案标明 `fixture-only` 与非安全验收 | `red_p9_02_diagnostics_panel_buttons_present` | fixture-only；仅内嵌 HTML 字符串常量 |
| P9-SEC-03-02 | 诊断端点说明从页面缺失或被弱化 | 检查 `page_html()` 中轨迹/快照诊断相关端点字符串与说明文案 | 诊断端点列表与说明齐全，不宣称真实网络、浏览器兼容或安全验收 | `red_p9_02_diagnostics_endpoints_listed` | fixture-only；仅文本声明检查，不实际请求 |
| P9-SEC-03-03 | 诊断请求绕过预期端点或缺失 POST/JSON 形状 | 检查 `page_html()` 中诊断请求的 fetch 调用与参数序列化 | 请求指向预期端点，使用正确方法与 JSON 头，请求体按约定序列化 | `red_p9_02_diagnostics_requests_use_expected_endpoints` | fixture-only；不加载真实网页、不发网络请求 |
| P9-SEC-03-04 | 导出/导入/比对按钮未绑定处理器或绕过处理器 | 检查 `page_html()` 中导出、导入、比对按钮的点击监听与异步处理函数 | 点击监听绑定到对应处理器，结果写入纯文本输出区，不绕过诊断端点 | `red_p9_02_export_import_diff_ui_wiring` | fixture-only；无真实点击事件执行 |
| P9-SEC-03-05 | 诊断渲染使用 HTML 注入路径或缺失 `textContent` 清空 | 检查 `page_html()` 的诊断渲染实现与危险 token | 仅使用 `textContent` 与 `createElement` 等安全文本路径；不含 `innerHTML`、`eval`、`document.write` | `red_p9_02_diagnostics_render_uses_text_content_only` | fixture-only；无 DOM/JS 引擎执行，非浏览器兼容结论 |
| P9-SEC-03-06 | 页面出现外部 URL、外链标签或动态代码执行入口 | 扫描 `page_html()` 全文中的禁用 token 列表 | `http://`、`https://`、`<link`、`<script src`、`@import`、`url(`、`innerHTML`、`eval`、`document.write` 均不出现 | `red_p9_02_no_external_urls_or_eval` | fixture-only；纯字符串扫描，不联网 |
| P9-SEC-03-07 | 边界声明横幅或进程内存非持久化提示被删除/弱化 | 检查 `page_html()` 中的中英文边界与非持久化文案 | 非浏览器/非安全验收、localhost-only、不加载真实网页、进程内存、重启即丢失、非持久化审计证据等文案齐全 | `red_p9_02_boundary_banner_and_non_durable_notice_preserved` | fixture-only；文案存在性检查，非安全验收 |
| P9-SEC-03-08 | 既有 P8 面板与场景工作台契约被新增诊断面板破坏 | 检查 `page_html()` 中既有面板按钮、端点白名单与场景标记 | 既有 P8 面板与场景端点、面板契约保持原样，不被新增诊断面板覆盖 | `red_p9_02_existing_p8_panels_preserved` | fixture-only；仅常量文本匹配 |

## 3. 覆盖统计（fixture-only）

| 模块 | 守卫文件 | 场景行数 | 去重守卫数 | 覆盖程度 |
|---|---|---|---|---|
| `trace_core` | `apps/aiweb-console/tests/trace_core_regressions.rs` | 7 | 7 | fixture-only |
| `console_diagnostics_api` | `apps/aiweb-console/tests/console_diagnostics_regressions.rs` | 8 | 8 | fixture-only |
| `console_diagnostics_ui` | `apps/aiweb-console/tests/ui_diagnostics_regressions.rs` | 8 | 8 | fixture-only |
| 合计 | — | 23 | 23 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

1. 本次**未修改** v1.0、v1.1、v1.2、v1.3、v1.4、v1.5、v1.6 七个历史目录的正文字节；v1.7 校验器对七者做整文件 SHA-256 固定校验，任何改动都会失败。
2. 本次**未改动**任何 Rust 源码、其它测试、WBS/索引、README、LICENSE、ADR、DEC 或红绿门禁；`tests/scripts/run_all.sh` 仅在 v1.6 校验行后追加 v1.7 校验行。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，56 项群组/对抗计划全部保持 `未执行`，公网保持关闭，`tests/results/verified_execution.json` 缺失，`release_gate` 仍为 BLOCKED；步骤级轨迹与会话快照摘要仅为进程内可复现性校验，而非持久化审计证据。
4. 在具备真实浏览器、真实 OS 沙箱、可控网络出口与持久化审计的受控环境中，仍需补齐 P9 步骤级轨迹与可复现快照诊断的真实环境负例证据；在此之前不得以本目录宣称生产防护、浏览器兼容或持久化审计完成。
