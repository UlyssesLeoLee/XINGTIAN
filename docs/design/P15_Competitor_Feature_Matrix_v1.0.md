---
document_id: AIPWE-P15-COMP-001
title: Phase 15 竞品功能矩阵与择优引入论证
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
predecessor: AIPWE-WBS-P14-001 v1.0
---

# Phase 15 竞品功能矩阵与择优引入论证

> **用户需求原话**：“搜集竞品的功能，择优引入。作为无头浏览器，我希望它有丰富的对接api以及配套mcp功能，便于ai操作它”。

> **诚实定位与边界（不可违背）**：本文中的“无头浏览器”在本项目中特指**无 GUI 窗口模式下运行的原生纯 Rust `std` HTML/CSS 子集解析、布局与软件光栅引擎 + 本地 HTTP/REST（`/api/v1/*`）与 W3C WebDriver 子集 API + MCP（stdio / Streamable HTTP）服务**。它**不是** Chromium/WebKit/Gecko 兼容无头浏览器，**无 JavaScript 引擎**、**无 HTTPS/TLS**（`https://` 在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝，绝不降级为明文 HTTP）、**无 WebSocket**；公网出站默认关闭（`EgressPolicy::LoopbackOnly`，公网默认关闭 / 公网保持关闭），仅允许回环 `http://`（`127.0.0.1`/`localhost`/`::1`）、本地 `file://` 与内部 `about:` 页面。会话、标签、Cookie、快照与事件仅驻留**进程内存**，重启即丢失，**NOT durable audit evidence**。本系统不提供 OS 沙箱，不是安全验收产物；`release_gate.py` 保持 `rc=4`（BLOCKED），`tests/results/test_registry.json` 中 56 项计划测试保持 `未执行`，不创建 `verified_execution.json`。本文不代签任何 ADR/DEC，自身状态保持 `DRAFT_PENDING_SIGNATURE`。

> **版本核验说明**：下文竞品特性为截至 2026 年的公开生态调研方向总结（基于各项目公开文档与通用架构共识），**不编造精确小版本号或未经核验的指标数字**；各上游工具的实时工具名、参数与协议细节以各自官方文档为准。本方案的接口与裁剪严格以本仓库内核真实能力（`CANONICAL_OPS`、`HeadlessPool`、`mcp_tools` 与 `headless_pool::capabilities_document()`）为准。

## 1. 竞品横向对比矩阵

| 竞品 / 生态 | 核心驱动模型 | 传输与接入 | 代表性能力 | 本仓库借鉴（择优引入） | 本仓库明确不引入（及原因） |
| --- | --- | --- | --- | --- | --- |
| **Playwright MCP**（Microsoft） | 无障碍树（accessibility）快照 + `@eN`/ref 句柄驱动，而非纯像素坐标 | `stdio` 与 `--port` HTTP 服务 | `browser_navigate`、`browser_snapshot`、`browser_click`、`browser_type`、`browser_take_screenshot`、`browser_tabs`、`browser_resize`、`browser_wait_for`、`browser_network_requests`；storage state；`structuredContent` / outputSchema 结构化返回与 annotations | `@N`/`element_ref` 快照 ref 驱动、`StaleSnapshot`/`stale_element_reference` 过期拒绝、多标签 `tab_id`、视口 `viewport`/`browser_resize`、条件 `wait`（超时返回 `satisfied:false`）、截图、MCP `annotations` + `structuredContent` 与文本/图片 content 双通道、stdio + Streamable HTTP 双传输 | `browser_type`/`fill` 键盘文本输入模型（DOM 无可写 input value 模型）；storage state 落盘与持久化 Cookie（合规与内存态边界）；真 JS 执行；完整无障碍树快照替代（本内核用 HTML 子集快照 `@N`） |
| **Puppeteer**（GoogleChromeLabs） | CDP 起家，后增加 WebDriver BiDi；Target / Page 句柄模型 | Node.js 库直连 CDP / BiDi WebSocket | Target/多页面发现、`click` 可视化（`visualizeInput`）、截图、`evaluate` 脚本求值 | Target/多标签句柄（`tab_id` 单调递增、会话内不复用、handle 显式切换）；Set-of-Mark 式截图可视化——`screenshot` 的 `highlight_refs=true` 为可交互元素 `@N`/`element_ref` 绘制彩色标记框，帮助多模态 LLM 对齐视觉与 ref | CDP 协议本身与 DevTools 域命令；WebSocket BiDi 通道；`evaluate`/`page.evaluate` 任意 JS 脚本执行 |
| **Selenium WebDriver / WebDriver BiDi** | W3C 标准 REST `{ "value": ... }` 包络；`sessionId`；BiDi 事件订阅 | HTTP REST（WebDriver）；WebSocket（BiDi） | `capabilities`（`alwaysMatch`/`firstMatch`）、window handles、元素键 `element-6066-11e4-a52e-4f735466cecf`、标准错误码（`invalid session id`、`no such element`、`stale element reference`、`unsupported operation`、`unknown command`、`unknown method`） | 完整实现静态 HTTP W3C WebDriver 兼容子集（`/status`、`/session`、导航、窗口句柄、CSS/链接文本定位、元素点击/文本/属性、截图与标准错误映射），使 Selenium/WebdriverIO 等现成客户端能理解本服务 | WebDriver BiDi 双向事件流与 WebSocket（纯 std 不实现 WS 握手与帧协议）；`execute/sync`、`execute/async` JS 执行；`send_keys`/输入值合成；OS 级窗口 maximize/minimize/fullscreen |
| **Chrome DevTools MCP** | Chromium + CDP + JS 执行 | MCP（stdio / HTTP）+ 内嵌或外接 Chromium | 约 40 个工具量级，重 network、console、performance trace、Lighthouse、debugger、JS 调试 | 借鉴 `browser_events` 有界事件流（会话级环形缓冲上限 `MAX_EVENTS_PER_SESSION=500`，游标拉取）与 `capabilities` 自检端点/资源（客户端先探测引擎能力边界） | 声称实现 DevTools/CDP、performance 火焰图、Lighthouse 评分、console 执行或 debugger；对接真实 Chromium |
| **Stagehand**（Browserbase） | `act` / `extract` / `observe` 语义原语，面向 LLM 减少往返 | LLM SDK + 浏览器后端 | 批量/组合动作降低 LLM 往返次数、面向 token 预算的快照裁剪、超时控制、多模式数据抽取 | `browser_extract` 确定性多模式抽取（链接、文本、表格/属性等内核支持的确定性模式）；`browser_batch`（最多 `MAX_BATCH_STEPS=32` 步、`stop_on_error`、禁止嵌套 batch）；快照 `max_chars` 裁剪防上下文爆炸 | 依赖 LLM 自由生成并执行任意 Playwright/JS 代码的 `act` 模式（本内核无 JS 沙箱，且确定性内核不伪称自然语言代码生成器） |
| **browser-use** | 持久浏览器上下文 + Agent REPL / 任务级会话管理 | Python 框架 + 浏览器后端 | 持久会话句柄与多步上下文保持、长调用超时返回部分输出、任务导向的上下文裁剪 | 持久会话句柄 `session_id` + 多标签 `tab_id` 跨工具调用保持；`browser_wait` 条件/超时结构化返回（超时返回 `satisfied:false` 而非无意义异常崩溃）；`batch` 超时/步数边界与部分结果反馈 | 引入任意 Python/JS 代码执行沙箱（如 `browser_exec` 跑用户脚本）：本引擎无 JS 解释器，不伪造代码执行能力 |

## 2. 分竞品论证详述

### 2.1 Playwright MCP：快照 ref 驱动与双通道结果是最佳范式

Playwright MCP 的核心成功经验是**用结构化快照 ref 取代脆弱像素坐标**，并通过 `stdio` 与 `--port` HTTP 两种形态同时服务本地 Agent 与远程/多客户端场景。本方案直接采纳：

1. **Ref 快照闭环**：`browser_navigate` -> `browser_snapshot`（产生 `@N` ref）-> `browser_click`（传 `@N` 或池层 `e<generation>-<node_id>`）-> 导航后重新快照。代际变化或快照更新后旧 ref 一律失败关闭（`StaleSnapshot` -> `stale_snapshot` -> W3C `stale element reference`），绝不静默命中新页面上的同名位置。
2. **MCP 双通道返回**：工具结果同时给出面向模型的精简文本/图片 `content`（截图 base64 图像块）与机器可读 `structuredContent`（含 `isError` 标记），并配合工具 `annotations`（只读/幂等/破坏性提示）与 `outputSchema`，降低 AI 解析成本。
3. **会话、标签与视口**：`tab_id` 显式管理多标签，视口可配置（`aiweb:viewportWidth`/`aiweb:viewportHeight` 或 `viewport` op），`wait` 支持有界条件等待并以 `satisfied:false` 表达超时未满足。

不采纳的部分：`browser_type`/`browser_fill` 需要 DOM 可写表单值模型，而本内核 `HtmlDocument` 无公开可写 input value 模型，硬做只会“假装输入成功”；storage state 落盘涉及磁盘持久化与隐私边界，与内存态模型冲突，明确拒绝。

### 2.2 Puppeteer：Target 句柄与 Set-of-Mark 可视化高亮

Puppeteer 的 Target/Page 分层句柄启发了本池的 `session_id`（逻辑会话）与 `tab_id`（单调递增、会话内不复用的标签句柄）双层句柄设计，避免标签关闭重开后的 ABA 混淆。针对视觉模型“不知道点哪里”的痛点，借鉴 Puppeteer 的点击可视化（`visualizeInput`）与业界 Set-of-Mark 提示法，在 `screenshot` 提供 `highlight_refs=true`：光栅图在真实绘制结果上叠加 `@N`/ref 彩色边框与编号，让多模态模型能把看到的框直接对应到快照文本里的 `@N`。

### 2.3 Selenium WebDriver / BiDi：标准 REST 兼容换取现成生态

W3C WebDriver 是行业最广泛理解的无头/有头浏览器控制协议。实现其**纯 HTTP 静态子集**（无需 JS 的部分）即可让大量现成客户端（Selenium、WebdriverIO 等）直接连接：

- 包络统一为 HTTP 200 `{"value": <result>}`（含 `DELETE` 成功也返回 200 `{"value":null}`）；错误返回对应 HTTP 状态码与 `{"value":{"error":"<w3c error>","message":"...","stacktrace":""}}`，并在 `value` 内附 `aiweb_code` 与可选 `hint` 便于 AI 自愈。
- `sessionId` **直接等于池 `session_id`**，不维护二次映射表，消除映射表泄漏与生命周期不一致。
- 元素句柄使用 W3C 标准键 `"element-6066-11e4-a52e-4f735466cecf"` 包装池 `element_ref` 字符串，跨调用稳定。
- 能力协商支持 `capabilities.alwaysMatch` 与 `capabilities.firstMatch`（取第一个 object 合并，`alwaysMatch` 冲突优先），提取 `aiweb:viewportWidth`、`aiweb:viewportHeight`、`aiweb:initialUrl`（兼容 `aiweb:initial_url`）与 `aiweb:label`。
- 诚实报告 `browserName: "aiweb"`、`javascriptEnabled: false`、`acceptInsecureCerts: false`、`aiweb:chromiumCompatible: false`、`aiweb:egressPolicy: "LoopbackOnly"`。若请求方传 `browserName: "chrome"`，兼容层宽容忽略该提示但**绝不谎称自己返回 Chrome**。
- 对 `https_unsupported` 统一映射为 `unsupported operation`（HTTP 404，message 保留 `https_tls_unsupported_pure_std` 原始诊断），`egress_blocked` 映射为 `navigation failed`（HTTP 400，message 保留 `egress_blocked_public_internet_disabled`），`timeout` 映射 `("timeout", 500)`，`control_owner_conflict` 映射 `("invalid state", 409)`，`capacity_exceeded` 映射 `("session not created", 500)`，`method_not_allowed`/`not_found` 映射 `("unknown command", 404)`，`navigation_failed` 与未知内部错误映射 `("unknown error", 500)`。
- 已知路径但 HTTP 方法不匹配返回 **405 `unknown method`**；未知路径返回 **404 `unknown command`**。WebDriver 兼容层的路由单测通过轻量 trait `PoolCaller` 解耦，既可用真实 `HeadlessPool` 也可用内存 Mock 验证，不依赖任何第三方 crate。

不采纳 BiDi：BiDi 依赖 WebSocket 全双工帧与事件订阅流，本纯 std 服务不实现 WebSocket；事件需求由 `browser_events` 游标轮询与 REST `/api/v1/events` 承担。

### 2.4 Chrome DevTools MCP：只借鉴自检与有界事件流，不蹭 DevTools 名义

Chrome DevTools MCP 约 40 个工具的能力高度绑定 Chromium、CDP 域与 V8 调试器。本内核没有 V8/CDP，因此只借鉴两点通用工程经验：

1. **有界事件流**：每会话事件环形缓冲（上限 500）+ 游标增量拉取（`events` / `browser_events`），避免事件无限堆积或长连接挂死。
2. **能力自检**：通过 `capabilities` op、REST `/api/v1/capabilities`、MCP resource 与 WebDriver `/status` 明确暴露 `javascript_supported: false`、`https_tls_supported: false`、`chromium_compatible: false` 等边界，让 AI 在调用前先读边界，减少无效试错。

### 2.5 Stagehand：确定性抽取、批量编排与快照 token 裁剪

Stagehand 的 `extract`/`observe`/`act` 提醒我们：LLM 最需要的不是无穷底层命令，而是高信号、低 token 的原语。本方案落地：

- `browser_extract`（`extract` op）：纯内核确定性多模式抽取，输出结构化 JSON，不经过 LLM 幻觉，也不执行 JS。
- `browser_batch`（`batch` op）：单请求串行执行最多 32 步操作（导航、点击、滚动、抽取等），支持 `stop_on_error` 提前止损，明确禁止 `batch` 内嵌套 `batch` 以防失控递归；返回每步结果或首错位置，显著降低 MCP 往返延迟。
- 快照 `max_chars`：长页面快照按字符预算裁剪并附带截断提示，保护 LLM 上下文窗口。

### 2.6 browser-use：持久会话句柄与结构化超时返回

browser-use 强调跨步骤持久浏览器上下文与任务级状态管理。本方案以 `session_id` + `tab_id` 保持跨调用状态，由池的专用 worker 线程（actor 模型）串行处理非 `Send` 会话对象，保证线程安全。`wait` 在超时未满足条件时返回结构化 `{satisfied: false, ...}` 结果而非硬崩溃，方便 Agent 自主决定重试、回退或 `browser_handoff`。不引入 browser-use 式的任意 Python/JS `browser_exec` 执行沙箱。

### 2.7 人机协同差异化：HandoffSession 与 epoch fencing

与上述纯脚本/纯 AI 框架不同，本内核原生具备 **`HandoffSession`（epoch fencing）** 人机交接语义：

- **Hand off（AI 交给人）**：AI 通过 `browser_handoff`（`handoff` op）或宿主界面把控制权交给人类操作员，控制权 epoch 递增。
- **Take over（人接管）/ Release（人释放）**：人类接管后，所有携带旧 epoch 或越权身份的写操作被 fencing 拒绝；Release 后产生新 epoch，**Agent 不可自行 reclaim 夺回控制权**。
- **跨 API 一致表达**：在 MCP/REST 与 W3C WebDriver 兼容层中，用户持权期间 AI 发起的写操作（如 `click`、`navigate`）返回 `PoolError.code = "control_owner_conflict"`；WebDriver 映射为标准 **`("invalid state", 409)`** 并附 `hint`（“用户当前持有控制权，请等待释放”）。
- **只读观察仍然放行**：用户持权时，AI 仍可执行只读观察（`snapshot`、`screenshot`、`extract`、`session_info`），便于 AI 在一旁辅助观察屏幕而不干扰人类输入。
- **诚实边界**：这是**进程内语义模型与租约 fencing**，**不是**真实 OS 输入锁、不是跨进程安全权限边界，也不构成防恶意进程篡改的安全沙箱。

## 3. 择优采纳清单对照表（落点到本仓库真实接口）

| 择优功能 | 竞品来源 | 本仓库落点 |
| --- | --- | --- |
| `@N` 快照 ref + `element_ref`（`e<gen>-<node>`）代际防 stale | Playwright MCP | 28 个 `CANONICAL_OPS` 中的 `snapshot`/`find_elements`/`element_info`/`click`；28 个 `browser_*` MCP 工具；WebDriver 元素键包装 |
| 多会话 `session_id` + 多标签 `tab_id` 句柄池（actor worker） | Puppeteer Target / browser-use | `HeadlessPool`（`session_create`/`tab_new`/`tab_select`/`tab_close` 等 28 ops 之一部）；REST `/api/v1/sessions*`、`/api/v1/tabs*`；MCP 工具 |
| W3C `{value}` 包络、capabilities 合并与标准错误码 | Selenium WebDriver | `webdriver_compat.rs`（`handle_webdriver_request` / `handle_webdriver_with` / `pool_error_to_w3c`），由 REST 入口 `/status` 与 `/session*` 委托 |
| 截图 Set-of-Mark 高亮（`highlight_refs=true`） | Puppeteer visualizeInput + SoM | `screenshot` op / `browser_screenshot` / REST `/api/v1/screenshot`（WebDriver `/screenshot` 保持默认纯净截图 `highlight_refs:false`） |
| 确定性抽取 + 批量（≤32、stop_on_error、禁嵌套）+ `max_chars` 裁剪 | Stagehand | `extract`、`batch` ops（`MAX_BATCH_STEPS=32`）；`browser_extract`、`browser_batch`；`snapshot` 裁剪参数 |
| 有界事件流游标拉取 + 能力自检 | Chrome DevTools MCP | `events` / `capabilities` ops（`MAX_EVENTS_PER_SESSION=500`）；`browser_events`；REST `/api/v1/capabilities`、`/api/v1/events`；MCP resources |
| 持久句柄 + `wait` 超时 `satisfied:false` | browser-use | `wait` op 与 `browser_wait`；`session_id`/`tab_id` 跨调用状态保持 |
| 人机交接 epoch fencing（`control_owner_conflict` 409，只读放行） | 项目原生差异化（HandoffSession） | `handoff` op 与 `browser_handoff`；REST handoff 端点；WebDriver 写操作 409 `invalid state` |
| 双传输 MCP（stdio + Streamable HTTP）与双时代协议 | Playwright MCP / MCP 规范演进 | `mcp_protocol.rs`（`run_stdio_server`、`handle_mcp_http_post`、`handle_json_rpc_message`）与 `aiweb-mcp` 二进制（P15-02） |

> 注：MCP 工具名以 `mcp_tools::tool_definitions()` 最终发布的 28 个工具目录为准；所有 28 个 MCP 工具与 `CANONICAL_OPS` 的 28 个操作桥接。REST 路由统一挂在 `/api/v1` 前缀下（`headless_api::API_PREFIX`），`/status` 与 `/session...` 委托给 W3C 兼容层。服务监听严格绑定 `127.0.0.1`。

## 4. 明确不引入 / 不假装支持清单（诚实红线）

| 不引入项 | 诚实行为与错误表达 | 根本原因 |
| --- | --- | --- |
| `browser_evaluate`、W3C `execute/sync` 与 `execute/async` | MCP 工具目录显式列入 `unsupported_tools`（或返回结构化不支持错误）；WebDriver 恒返回 HTTP 404 `unsupported operation`（message：`JavaScript execution is not supported by the pure-std native engine`），**绝不调用 pool** | 纯 std 内核无 JavaScript 引擎，返回 `{"value":null}` 冒充执行成功属于造假 |
| `browser_fill`、`browser_type`、`send_keys`、WebDriver `/element/{el}/value` 与 `/clear` | MCP 返回明确不支持错误；WebDriver 返回 HTTP 404 `unsupported operation`（message 说明无 DOM 可写 input value 模型），**绝不调用 pool** | `HtmlDocument` 无公开可写 input value 模型，拒绝假输入 |
| 真实 XPath、`tag name` 等未支持 WebDriver locator | WebDriver 返回 HTTP 400 `invalid argument`，message 列出支持项（`css selector`、`link text`、`partial link text`）并明确 xpath 不支持 | `selector_query` 仅支持 CSS 子集（tag、`*`、`#id`、`.class`、`[attr]`、`[attr='v']`、复合、后代、子 `>`、逗号组）；不支持伪类/完整 XPath |
| 非链接控件的表单 submit / 链接激活伪装 | `activate_ref`/`click` 对非链接控件返回其文本/label 并在结果中如实标注 `non_link_label`，不伪造表单提交或跳转 | 无表单提交与 JS 默认行为引擎；非链接元素无导航语义 |
| HTTPS/TLS 与公网出站 | `https://` 建 socket 前返回 `https_tls_unsupported_pure_std`（`PoolError.code="https_unsupported"` -> WebDriver `unsupported operation` 404），绝不降级明文；非公网回环目标 `egress_blocked`（含 `egress_blocked_public_internet_disabled`，WebDriver `navigation failed` 400） | 纯 std 无 TLS 实现；`EgressPolicy::LoopbackOnly` 安全围栏默认开启 |
| OS 窗口 maximize / minimize / fullscreen | WebDriver 返回 404 `unsupported operation`，不调用 pool | 无头模式无真实 OS 窗口状态机 |
| WebSocket / SSE 事件推送 | HTTP `GET` 事件流/升级请求明确返回 **405**，不挂死连接；事件通过 `browser_events` / `events` 游标拉取 | 纯 std 未实现 WebSocket/SSE 长流协议，避免资源悬挂 |
| 持久 Cookie jar API 与 storage state 落盘 | WebDriver `/session/{sid}/cookie`（GET/POST）返回 `unsupported operation`；所有会话/Cookie/历史/快照仅存内存，重启丢失（`NOT durable audit evidence`） | 无持久化合规审批与磁盘存储模型；文档严禁把内存状态当作可审计证据 |
| 单元素裁剪截图 | WebDriver `/element/{el}/screenshot` 返回 `unsupported operation`（提示使用整页 `/screenshot`），不拿整页冒充元素图 | 当前未提供按节点矩形裁剪 PNG 接口 |
| OS 沙箱 / 安全验收 / Chrome 兼容 | `capabilities_document()` 明示 `chromium_compatible:false`、`security_acceptance:false`；`release_gate.py` 保持 `rc=4`（BLOCKED） | 无真实 OS 隔离与第三方安全评估证据 |

## 5. WebDriver 兼容子集支持/拒绝端点速查

路径按 `/` 切分非空段精确匹配并忽略末尾 `/`；`{el}`、`{name}` 路径段支持安全 percent-decode。

| 端点 | 方法 | 池 op / 行为 | 成功 `value` |
| --- | --- | --- | --- |
| `/status` | GET | 不调池 | `{ready:true, message:"aiweb native pure-std..."}` |
| `/session` | POST | `session_create`（合并 `alwaysMatch`/`firstMatch` 与 `aiweb:*`） | `{sessionId, capabilities:{browserName:"aiweb",...}}` |
| `/session/{sid}` | DELETE | `session_close` | `null` |
| `/session/{sid}/url` | GET / POST | `session_info`（取 active tab url）/ `navigate` | `url` 字符串 / `null` |
| `/session/{sid}/back`、`/forward`、`/refresh` | POST | `back` / `forward` / `reload` | `null` |
| `/session/{sid}/title` | GET | `session_info` 取 active tab `title` | 标题字符串 |
| `/session/{sid}/window/rect` | GET / POST | `session_info` / `viewport`（正数 width/height） | `{x:0,y:0,width,height}` |
| `/session/{sid}/window` | GET / POST / DELETE | 当前 handle / `tab_select` / `tab_close`（active） | `"<tab_id>"` / `null` / `null` |
| `/session/{sid}/window/handles` | GET | `tab_list` | `["<id1>","<id2>"]` |
| `/session/{sid}/window/new` | POST | `tab_new`（默认 `activate:true`） | `{handle:"<id>", type:"tab"}` |
| `/session/{sid}/element` | POST | `find_elements`（limit 1；link text 用 selector `"a"` 过滤） | `{element-6066-...: ref}`，无匹配 404 `no such element` |
| `/session/{sid}/elements` | POST | `find_elements`（limit 500） | `[{element-6066-...: ref}, ...]`，无匹配 `[]`（200） |
| `/session/{sid}/element/{el}/click` | POST | `click` | `null` |
| `/session/{sid}/element/{el}/text`、`/name`、`/rect` | GET | `element_info` | 文本 / tag / `{x,y,width,height}` |
| `/session/{sid}/element/{el}/attribute/{name}`、`/property/{name}` | GET | `element_info`（`attr=name`） | `attr_value` 或 `null` |
| `/session/{sid}/element/{el}/enabled`、`/selected` | GET | `element_info` 校验存在性（可捕获 stale） | `true` / `false` |
| `/session/{sid}/screenshot` | GET | `screenshot`（`highlight_refs:false, full_page:false`） | base64 PNG 字符串 |
| `/session/{sid}/execute/sync`、`/execute/async` | POST（任意方法） | **拒绝，不调池** | 404 `unsupported operation` |
| `/session/{sid}/element/{el}/value`、`/clear` | POST | **拒绝，不调池** | 404 `unsupported operation` |
| `/session/{sid}/window/maximize`、`/minimize`、`/fullscreen` | POST | **拒绝，不调池** | 404 `unsupported operation` |
| `/session/{sid}/cookie...` | 任意方法 | **拒绝，不调池** | 404 `unsupported operation` |
| `/session/{sid}/element/{el}/screenshot` | GET | **拒绝，不调池** | 404 `unsupported operation` |
| 已知路径 + 错误方法 | 其他 | **拒绝，不调池** | 405 `unknown method` |
| 未知路径 | 任意 | **拒绝，不调池** | 404 `unknown command` |

## 6. 双时代 MCP 协议与传输兼容策略

本方案同时兼容两代 MCP 协议纪元，由客户端在握手或元数据中选择：

| 维度 | 握手时代（`2025-11-25` 为默认握手版本；亦兼容 `2025-06-18`、`2025-03-26`、`2024-11-05`） | 无状态时代（`2026-07-28`） |
| --- | --- | --- |
| 初始化 | `initialize` 交换 `protocolVersion`/`capabilities`/`serverInfo` -> 客户端发 `notifications/initialized`；`ping` 保活 | `server/discover` 无状态发现服务器能力与协议版本，不要求长会话握手 |
| 元数据与缓存 | 传统 `tools/list`、`resources/list`、`resources/templates/list`、`prompts/list`、`tools/call` | 请求携带 `_meta` 协议版本标识；列表/资源返回携带 `resultType`/`ttlMs`/`cacheScope` 缓存提示 |
| 句柄与跨调用状态 | 工具参数显式传 `session_id`/`tab_id`；HTTP 层如需会话头可映射，但核心状态在池内 | 无状态 HTTP 请求间不依赖传输层隐式会话，跨调用状态仍通过 `session_id`/`tab_id` 句柄传参，符合无状态扩展语义 |
| HTTP 方法头校验 | 兼容传统 Streamable HTTP POST | 校验 `Mcp-Method` 头与 JSON-RPC body 方法一致性（若提供），不一致返回错误，防中间代理误路由 |

传输纪律：

1. **stdio（`run_stdio_server`）**：换行分隔的 JSON-RPC 消息（newline-delimited JSON）；**stdout 只写协议帧**，任何日志、诊断、横幅一律写 stderr，严禁污染 stdout 导致宿主客户端解析崩溃。
2. **Streamable HTTP**：`POST http://127.0.0.1:8788/mcp` 接收 JSON-RPC 消息并返回 JSON 响应（`application/json`）；`GET` 长流订阅在本纯 std 子集中明确返回 **405 Method Not Allowed**（带 `Allow` 说明或 JSON 错误说明），不挂起 TCP 连接、不伪造 SSE。
3. **DNS rebinding 防护**：监听地址严格绑定 `127.0.0.1`；若请求带 `Origin` 头，必须满足严格回环校验（仅允许 `http://127.0.0.1`、`http://localhost`、`http://[::1]` 或对应 HTTPS 回环 origin，禁止 userinfo `@`、路径、查询与片段；非回环或不合法 Origin 返回 **403**），无 `Origin` 头的非浏览器 CLI 客户端正常放行。响应带 `Cache-Control: no-store`、`X-Content-Type-Options: nosniff`，**不开启通配符 CORS**。

## 7. 客户端配置与接入示例

### 7.1 MCP stdio 配置（Claude Desktop / WorkBuddy `mcpServers`）

先在工作区构建 P15-02 提供的 `aiweb-mcp` 二进制（例如 `cargo build --release -p aiweb-console --bin aiweb-mcp`，具体 target 声明以 P15-02 合入后的 Cargo 配置为准）：

```json
{
  "mcpServers": {
    "aiweb-native": {
      "command": "F:\\XINGTIAN\\target\\release\\aiweb-mcp.exe",
      "args": ["--stdio"],
      "env": {}
    }
  }
}
```

客户端应在启动后调用 `tools/list` 获取 28 个 `browser_*` 工具，并读取 server instructions：核心循环为 `browser_navigate` -> `browser_snapshot`（`@N`）-> `browser_click` 或 `browser_extract`；导航后必须重新快照。

### 7.2 Streamable HTTP 接入

启动 MCP HTTP 监听（绑定回环）后，客户端配置 URL 为：

```
http://127.0.0.1:8788/mcp
```

`POST` 请求示例（无状态时代 `server/discover`）：

```json
{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":{"protocolVersion":"2026-07-28"}}}
```

### 7.3 REST `/api/v1/*` 与 W3C WebDriver 接入

- REST 基础前缀：`http://127.0.0.1:8790/api/v1`（具体端口以 P15-01 `aiweb-browserd` 启动参数为准；监听仍限 `127.0.0.1`）。能力自检：`GET http://127.0.0.1:8790/api/v1/capabilities`。
- W3C WebDriver 基础地址：`http://127.0.0.1:8790`（`/status` 与 `/session...` 由 `headless_api` 委托给 `webdriver_compat`）。

外部 Selenium Python 客户端接入示例（**注意：Selenium Python 包是客户端机器上的外部工具，本仓库自身零第三方 crate、Cargo.lock 不引入任何新依赖**）：

```python
from selenium import webdriver
from selenium.webdriver.common.options import ArgOptions

options = ArgOptions()
options.set_capability("browserName", "aiweb")
options.set_capability("aiweb:viewportWidth", 1280)
options.set_capability("aiweb:viewportHeight", 800)
# 也可用 aiweb:initialUrl 指定初始回环页面；若用 ChromeOptions 携带 browserName="chrome"，
# 本兼容层会宽容忽略，但响应 capabilities 恒报告 browserName="aiweb"。
driver = webdriver.Remote(
    command_executor="http://127.0.0.1:8790",
    options=options,
)
try:
    driver.get("http://127.0.0.1:8000/index.html")  # 仅回环 http、本地 file:// 或 about:
    print(driver.title, driver.current_url)
    el = driver.find_element("css selector", "a")
    print(el.text, el.get_attribute("href"))
finally:
    driver.quit()
```

预期限制（必须在接入文档与测试中向用户明示）：

- 若客户端使用默认 `ChromeOptions()` 发出 `browserName="chrome"`，服务可宽容建会话，但返回 `browserName="aiweb"`；部分 Selenium 客户端在会话后校验浏览器名或尝试 Chrome 专有 CDP 命令（`/goog/cdp`），这些专有命令不在 W3C 子集中，会返回 `unknown command`（404）。推荐使用原始 `Remote` capabilities（`browserName="aiweb"`）或 WebdriverIO 自定义 capabilities。
- `driver.execute_script` / `execute_async_script` 返回 `unsupported operation`（404）。
- `element.send_keys(...)` 与 `element.clear()` 返回 `unsupported operation`（404）；表单填写请改由本地测试页预置参数或 `file://`/`about:` 页面验证导航与抽取。
- `driver.get("https://...")` 返回 `unsupported operation`（`https_tls_unsupported_pure_std`）或 `navigation failed`（`egress_blocked`），绝不访问公网或降级明文。
- 元素截图 `el.screenshot(...)`、Cookie 读写 `driver.get_cookies()`/`add_cookie()` 返回 `unsupported operation`；整页截图 `driver.get_screenshot_as_base64()` 可用。

## 8. 治理一致性与不代签声明

- 本文与 WBS P15 保持 `DRAFT_PENDING_SIGNATURE`，签名行留空，不代签任何 ADR/DEC。
- P15 不新增 SEC v1.12，也不修改 SEC v1.11（SEC v1.11 继续保持 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）及 SEC v1.0..v1.10。
- 56 项群组/对抗计划测试保持 `未执行`，`verified_execution.json` 不创建，`release_gate.py` 保持 `rc=4`（BLOCKED），`release_gate` 出关保持未达成。
- `run_all.sh`/`run_all.ps1` 中既有 27 个离线校验器清单与顺序不变；P15 文档契约通过 Rust 集成测试 `p15_docs_contract_tests.rs` 随 `cargo test` 自动验证。`LICENSE`（MIT 文本）与 `Cargo.toml`（`MIT OR Apache-2.0`）差异维持原状待所有者决策。

文档签名：____________________　日期：____________（当前 `DRAFT_PENDING_SIGNATURE`，待负责人签署）
