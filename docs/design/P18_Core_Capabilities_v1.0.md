---
document_id: AIPWE-DESIGN-P18-CAP-001
title: Phase 18 核心能力矩阵与诚实边界
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
---

# Phase 18 核心能力矩阵与诚实边界

> **文档性质**：本文件对照 Phase 18 六个正式工作包合入后的代码与本地回环夹具证据编写，**不是**安全验收、出关证明或浏览器兼容声明；上一阶段及更早能力矩阵（含其中“外链 CSS 尚未抓取”等当时历史事实描述）保持原文不动。
>
> **不变边界**：`EgressPolicy::LoopbackOnly`（**公网默认关闭**，仅回环 `http://`、本地 `file://` 主文档与内建 `about:` 页）；纯 Rust `std` 零第三方 crate；`G-P18-1`..`G-P18-4` 全部 `achieved=false, evidence_file=null`；56 项计划群组测试保持 `未执行`；`verified_execution.json` 不存在；`release_gate.py` 保持 `rc=4`（`BLOCKED`）。文档状态 `DRAFT_PENDING_SIGNATURE`。

## 1. 对照上一阶段的新增与变更总览

| 维度 | 上一阶段基线 | Phase 18 合并后 | 关联证据 |
| --- | --- | --- | --- |
| 池操作与 MCP 工具数 | `CANONICAL_OPS` **31**；MCP **31** 个工具 | 本阶段 `CANONICAL_OPS` 仍为 **31**（只给 `events`/`navigate`/`screenshot` 加可选参数或返回字段，不改 op 数量）；MCP 仍为 **31** 个工具 | `caps.rs`、`mcp_catalog.rs` |
| 全局准入与背压 | 调用线程直接按会话锁执行，无全局在途许可闸与 pending 上限 | 纯 `std` `Mutex`+`Condvar` 计数许可准入闸：默认在途许可 **16**、全局排队上限 **256**、每会话排队上限 **128**、command/queue 超时均 **30000ms**；按 `tenant` 分桶 Smooth Weighted Round-Robin 加权公平；429 `pool_overloaded` / 504 `command_timeout` | P18-01；`headless_pool/admission.rs` |
| 命令超时模型 | `command_timeout_secs=30` 仅配置声明，无操作级 deadline 执行 | 软 deadline 真实执行（排队等待、`wait` 协作式循环、不可中断执行完成后超预算丢弃 `Ok` 结果）；`caps.rs` 声明 `command_deadline_model`：`soft_deadline_no_thread_preemption`、`hard_cancellation_supported=false` | P18-01；`admission.rs`、`ops_nav.rs` |
| 池资源账本与诊断 REST | 无准入/队列分原因计数与诊断端点 | `resource_budget.rs` 原子账本 + `pool_admission_metrics()` / `pool_admission_snapshot()`；只读诊断 `GET /api/v1/pool_metrics`（不进 `CANONICAL_OPS`） | P18-01；`resource_budget.rs` |
| 截图中间内存 | 先分配最大 4000×8000 BGRA（约 122MiB）再最近邻降采样 | `render_scaled_screenshot_bgra` 按源行 strip 直写目标缓冲：单 strip 目标 ≤4MiB（`SCREENSHOT_STRIP_TARGET_BYTES`），硬预算常量 `SCREENSHOT_INTERMEDIATE_BUDGET_BYTES = 16 * 1024 * 1024`（16MiB）；`max_width` 仍夹取 `64..=4000`（`SCREENSHOT_MAX_WIDTH_LIMIT=4000`） | P18-01；`ops_observe.rs` |
| 外链样式表 | `<link rel=stylesheet>` 不抓取，只消费内联 `<style>` 与 `style` 属性 | 有预算抓取回环 `http://` 外链 CSS：≤**16** 表、单表 ≤**512KiB**、总 ≤**4MiB**、总时间预算 **3s**；按 DOM 源顺序层叠；失败只记非空 `warnings` 不让主文档失败 | P18-02；`browser/external_css.rs` |
| MCP 工具描述 | 有 `outputSchema` 壳但缺具体属性约束，部分注解旧口径 | **31** 个工具全部具体 `outputSchema`（非空 `properties`、`required` 子集、`additionalProperties=true`）；注解与池副作用交叉核对；`tools/list` 非空 `cursor` 返回 JSON-RPC **`-32602`** | P18-03；`mcp_catalog.rs`、`mcp_protocol.rs` |
| 事件分页与读取等待 | `since_seq` 排他过滤与 `next_seq` 语义易致跳页；无长轮询 | `since_seq` 闭区间 `seq >= since_seq`；新增 `next_cursor`、`has_more`、`session_closed`；保留旧 `next_seq` 原值；新增有界长轮询 `wait_ms`（默认 0，`0..=30000`） | P18-05；`ops_observe.rs`、`session.rs` |
| GUI 深解耦与门禁目标 | `main.rs` 保留 8 个本地 `mod` 以兼容门禁 `bin:true`；`render_toon_chrome` 约 1310 行单函数 | 门禁支持 `lib:true` 跑 `--lib`：#55/#59/#60 迁移，官方计划 `bin:true` **3→0**；`main.rs` 本地 `mod` **8→0**；抽取 `ui_sections/`、`window_input_rules.rs`、`chrome_layout_rules.rs`，`render_toon_chrome` 拆 13 段后顶层 54 行 | P18-04（S2+S3 合并为一个 WP）；`run_red_green_gate.py` |
| 性能测量基座 | `p16_bench.rs` 单一基准 | 新增 `perf_stats.rs` 与 `examples/perf_harness/`（4 场景 + soak + 预注册 JSON + 17 项测试），`p16_bench.rs` 一字未改；后续增补 `--admission-permits` 支持准入配置 A/B | P18-06；`perf_stats.rs`、`perf_harness/` |

## 2. 池、REST、WebDriver、MCP 四层支持矩阵

| 能力 | HeadlessPool | REST（`aiweb-browserd`） | WebDriver（同端口 `/session...`） | MCP（`aiweb-mcp` stdio / `--http`） |
| --- | --- | --- | --- | --- |
| 全局准入闸 / 背压 / 超时 | 所有 `execute` 调用统一经过准入闸（含 `batch` 子步骤重入复用外层许可）；参数 `tenant`（缺省 `"default"`）、`weight`/`tenant_weight`（`1..=64`，缺省 1）、`command_timeout_ms`/`timeout_ms`（正整数覆盖默认总预算） | 经 REST 的池操作自动受准入闸保护；过载/超时按 `err.http_status` 返回 **429 `pool_overloaded`** 或 **504 `command_timeout`** JSON（含 `retryable:true` 与 `hint`） | 同一池实例自动受准入闸保护；`pool_overloaded` → W3C `unknown error`（HTTP **429**），`command_timeout` → W3C `timeout`（HTTP **500**） | 同一池实例自动受准入闸保护；过载/超时返回 `isError:true`，`structuredContent.error` 含结构化 `code`（不抛 JSON-RPC 协议错） |
| 准入配置与只读指标 | builder `HeadlessPool::with_admission_config(cfg)`、getter `admission_config()`；`AdmissionConfig` 链式 `with_max_in_flight` 等；`pool_admission_metrics()` / `pool_admission_snapshot()` | **`GET /api/v1/pool_metrics`** 返回 200 `{ok:true, ...metrics}`；非 GET 405；位于 Origin 防 DNS-rebinding 检查之后；该路由**不是** `CANONICAL_OPS` 成员 | 无专用 WebDriver `/pool_metrics` 路由（非 WebDriver 标准端点） | 不单独上架 `pool_metrics` 工具；指标字段随池 API/诊断端点读取，MCP 工具仍 31 个 |
| 操作级软 deadline | `soft_deadline_no_thread_preemption`：排队 `min(command_deadline, now+queue_timeout_ms)` 超时返回 `command_timeout`；`wait` 循环按剩余预算收紧 sleep 并及时返回；不可中断代码完成后超期丢弃 `Ok` 结果返回 `command_timeout`（底层 HTTP 抓取另受 `HttpFetcher::timeout_ms` 默认 5000ms 约束） | 对应 REST op 返回 504 `command_timeout`（超时后线程自然收尾并 RAII 释放许可，不强杀线程） | 映射 W3C `timeout` / HTTP 500 | `isError:true`（`code="command_timeout"`），不 panic |
| 截图 strip 渲染与预算 | `screenshot` 可选 `max_width`（夹取 `64..=4000`）、`full_page`、`highlight_refs`；`SCREENSHOT_INTERMEDIATE_BUDGET_BYTES = 16 MiB`；`last_screenshot_intermediate_peak_bytes()` 供单线程预算核对；不传新参数时输出尺寸/像素公式与旧版一致 | `GET`/`POST /api/v1/screenshot` 与 `/api/v1/sessions/{sid}/screenshot` 支持 `max_width` 等参数，返回 PNG（或按既有 REST 约定返回）；受同一 16MiB strip 预算约束 | `GET /session/{sid}/screenshot` 走池 `screenshot`（视口 PNG）；本阶段池层尚未加 `element_ref` 参数（后续阶段补充） | `browser_screenshot`：PNG 字节放 `content` 的 `image` 块，`structuredContent` 保留元数据与 `image_content_included:true`，`data_base64` 在 `outputSchema` 中可选且非 `required` |
| 有预算外链 CSS 自动加载 | `navigate`（及内部经 `load_target` 的主文档加载）自动抓候选 `<link rel=stylesheet>`：预算 **16 表 / 512KiB 单表 / 4MiB 总量 / 3s 总预算**；`BrowserSession::external_css_warnings()` 读取明细；`navigate` 返回对象**仅当 warnings 非空**时含 `warnings:[{index,href,url,reason}]` | `POST /api/v1/navigate` 与 `/api/v1/sessions/{sid}/navigate` 响应 JSON 含非空 `warnings`（无警告时省略该键） | 导航会自动加载回环外链 CSS（底层走同一 `load_target`），但 WebDriver `POST /session/{sid}/url` 成功固定返回 `{"value":null}`，**不展示** `warnings` 数组 | `browser_navigate` 参数原样透传，`structuredContent` 直接含池返回对象（因此非空 `warnings` 可见） |
| 事件游标分页（`next_cursor`/`has_more`） | `events` 参数 `since_seq`（闭区间 **`seq >= since_seq`**）、`limit`（默认 **100**、上限 **500**）；返回 `session_id`、`count`、`events`、`next_cursor`、`has_more`、`next_seq`（旧语义：全局下一待分配序号）、`session_closed`、`dropped_before_seq`、`in_memory_only:true` | `GET` 或 `POST /api/v1/events`（及 `/sessions/{sid}/events`）返回相同字段 | 无原生 WebDriver `events` 分页路由（非 W3C WebDriver 端点） | `browser_events`：`structuredContent` 含上述运行时字段；`outputSchema` 声明 `next_cursor`/`has_more` 为可选非 required，其余新增字段由 `additionalProperties:true` 容纳 |
| 有界长轮询 `wait_ms` | `events` 可选 `wait_ms`：缺省/`null`→0；仅接受非负整数 JSON Number 且 `<=30000`；负数、>30000、字符串 `"100"`、布尔、浮点 `10.5` 一律 **400 `invalid_argument`（不 clamp）**；内部有效预算 `min(wait_ms, soft_deadline_remaining-10ms)` | `GET` query `wait_ms` 数字字符串解析为整数（`"100"` 接受，`"-1"`/`"abc"`/`"30001"` 原样拒绝为 **400 `invalid_argument`**）；JSON body 字符串 `"100"` 不转换、同样 400；有界等待后正常返回完整 JSON 并复用 HTTP keep-alive | 无独立 `wait_ms` 路由 | `browser_events.inputSchema.properties.wait_ms` 为 `{type:"integer",minimum:0,maximum:30000,default:0}`（非 required，`inputSchema.additionalProperties:false`）；池拒绝时 `isError:true` 且含 `invalid_argument` |
| MCP `outputSchema` 与 `tools/list` cursor | 不涉及池 op | 不涉及 REST 路由 | 不涉及 WebDriver 路由 | `tools/list` 固定全量返回 **31** 工具（`resultType:"complete"`，无 `nextCursor`）；`cursor` 缺省/`null`/`""` 正常返回，**非空字符串或非 null 非字符串值**返回 JSON-RPC **`-32602`**（`data` 含 `pagination_supported:false`）；其他额外 `params` 字段忽略 |

> **MCP `browser_events` schema 文案一处历史小瑕疵（诚实披露）**：运行时代码过滤条件是闭区间 `seq >= since_seq`（由集成测试与 `next_cursor` 零丢失翻页共同证明），但 `mcp_catalog.rs` 中 `since_seq` 属性 `description` 与 `events` 数组说明文字仍残留旧 `>` 字样，且 `outputSchema` 未逐项列出新增的 `session_closed`（由 `additionalProperties:true` 允许）。这属于描述文案未同步，不影响运行时行为与 schema 类型/边界校验；后续可在目录维护中顺带修订文案。

## 3. 关键参数、默认值、公式与错误码细节

### 3.1 `AdmissionConfig` 默认值与资源账本字段

| 配置字段 | 默认值 | 约束 / 说明 |
| --- | --- | --- |
| `max_in_flight` | **16** | 全局并发执行许可数；归一化自动下限 `max(1)`；builder `with_admission_config` 可替换 |
| `max_pending` | **256** | 全局排队中请求上限（不含在途执行）；`0` 表示不排队、无空闲许可即拒绝 |
| `max_per_session_pending` | **128** | 每 `session_id` 排队 pending 上限；`0` 表示该会话不排队 |
| `command_timeout_ms` | **30000** | `COMMAND_TIMEOUT_SECS * 1000`；配置夹取 `1..=3_600_000` ms |
| `queue_timeout_ms` | **30000** | 准入排队单次 Condvar 等待上限；同样夹取 `1..=3_600_000` ms |

- 账本字段：`session_count`、`tab_count`、`in_flight`、`peak_in_flight`、`permit_limit`、`queued`、`peak_queued`、`max_pending`、`max_per_session_pending`、`command_timeout_ms`、`queue_timeout_ms`、`admitted_total`、`completed_total`、`completed_error_total`、`rejected_total`（= `rejected_queue_full_total + rejected_session_pending_total`）、`queue_timeout_total`、`execution_timeout_total`、`timeout_total`（两类超时之和）。不读取 OS RSS，不改 `resource_limits.rs`。
- 锁纪律与防死锁：先锁目录克隆 slot 再释放目录锁，逐个锁 session；`ADMISSION_DEPTH` + RAII `ExecutionContextGuard` 让 `batch`/重入 `pool.execute` 复用外层许可（`max_in_flight=1` 跑 10 步 `batch` 不自锁）；panic unwind 释放许可，外层返回 500 `internal_engine_panic`。

| 错误码 | 池 `http_status` / `retryable` | REST | WebDriver | MCP |
| --- | --- | --- | --- | --- |
| `pool_overloaded`（全局队列满或每会话 pending 满） | **429** / `true` | HTTP 429 JSON，`code="pool_overloaded"` | `unknown error`，HTTP 429 | `isError:true`，`structuredContent.error.code="pool_overloaded"` |
| `command_timeout`（排队超时、`wait` 软超时或执行超预算） | **504** / `true` | HTTP 504 JSON，`code="command_timeout"` | `timeout`，HTTP 500 | `isError:true`，`structuredContent.error.code="command_timeout"` |

### 3.2 截图 strip 与 `max_width` 公式

- `out_w = min(draw_w, max_width)`；`draw_w > max_width` 时 `out_h = max(1, round(draw_h * max_width / draw_w))`，否则 `out_h = draw_h`；`max_width` 先夹取 `64..=4000`。
- 源行分块大小：`SCREENSHOT_STRIP_TARGET_BYTES / (draw_w * 4)` 行（单块 ≤4MiB，`draw_w=4000` 时约 262 行）；每块调用 `paint_to_bgra(layout, effective_scroll + sy0, draw_w, strip_rows)` 后按最近邻逆映射 `ceil(sy*out_h/draw_h)` 采样写入最终输出，上一块释放后才分配下一块。单元测试证明与“全尺寸 paint + 原最近邻公式”**逐字节相等**。

### 3.3 外链 CSS 预算、URL 策略与 warnings

| 常量 | 值 | 超限/失败 reason（写入 `warnings[].reason`） |
| --- | --- | --- |
| `MAX_EXTERNAL_CSS_SHEETS` | **16** | 源顺序索引 ≥16 的候选跳过记 `max_stylesheets_exceeded`（`disabled` 属性跳过不记 warning；`rel` token 大小写不敏感含 `stylesheet` 即候选） |
| `MAX_EXTERNAL_CSS_BYTES_PER_SHEET` | **512 KiB**（524288B） | 读回 body 超过该字节数跳过记 `stylesheet_too_large`（底层 `HttpFetcher` 另有默认 2MiB `max_body_bytes` 硬上限） |
| `MAX_EXTERNAL_CSS_TOTAL_BYTES` | **4 MiB**（4194304B） | 累计已接受字节超出记 `total_css_bytes_exceeded`（剩余预算不足预检也跳过） |
| `EXTERNAL_CSS_TIME_BUDGET` | **3s**（3 秒总墙钟预算） | fetch 前或 fetch 后累计耗时超 3s 丢弃该表并对后续表记 `external_css_time_budget_exceeded`（后续不再发请求） |

- URL 与协议闸：`https://` → `https_tls_unsupported_pure_std`（0 socket，不改写为 http）；非公网白名单 `http://` → `egress_blocked_public_internet_disabled`；`file://`/`about:` 等其他 scheme → `external_css_scheme_not_allowed`；空 `href` → `empty_href`；解析失败 → `invalid_href: ...`；非 2xx → `http_status_<status>`；fetch `Err` → 底层错误串。
- 层叠：`collect_style_nodes` 先序遍历 DOM 收集 `<style>` 与 `<link>` 节点序列，外链 CSS 存 `HashMap<NodeId, String>` 仅作查找表，按源顺序拼入 `ordered_parts` 调 `Stylesheet::from_ordered_css_parts` 使 `rule.order` 全局单调递增，最后应用元素 `style="..."`。`media` 属性不评估，`@media` 块沿用 `css.rs` 跳过逻辑。
- 相对 URL 基于 `resp.final_url`（空则回退请求目标 URL）解析，重定向后相对 `href` 以最终 URL 为基准。子资源复用 session `HttpFetcher`（共享会话 Cookie 罐与 keep-alive 池），代码内无裸 `TcpStream::connect`。

### 3.4 MCP `outputSchema` 与 31 工具注解核对

- 每个工具 `outputSchema`：`type:"object"`、非空具体 `properties`（属性均有合法 `type` 与非空 `description`，嵌套数组有 `items`、嵌套对象有非空 `properties`，浮点用 `"number"`、计数用 `"integer"`，可空值用类型数组）、非空 `required`（仅列 `isError:false` 成功必有字段，且为 `properties` 子集）、**`additionalProperties:true`**。
- `browser_click` 三分支共有必有字段 `["navigated","url"]`；`browser_extract` 五 mode 共有必有 `["mode","url","title","generation"]`；`browser_screenshot` 的 `data_base64` 为可选 `string`（正常 MCP 路径 PNG 在 `image` content 块而不重复放 `structuredContent`），不在 `required`。
- 注解汇总（31 工具）：`readOnlyHint=true` **14** 个；`destructiveHint=true` **2** 个（`browser_session_close`、`browser_tab_close`）；`idempotentHint=false` **13** 个（含 `browser_navigate`、`browser_type`、`browser_click`、`browser_snapshot`、`browser_screenshot` 等；`browser_navigate` 明确为 **`idempotentHint=false`** 且 `openWorldHint=true`）；`openWorldHint=true` **8** 个（`session_create`、`tab_new`、`navigate`、`navigate_back`、`navigate_forward`、`reload`、`click`、`batch`——虽限回环主机，但访问外部进程 HTTP 状态故标 true）。其余 23 个工具 `openWorldHint=false`。
- 31 个工具名与池 31 个 op 一一对应（过滤掉不上架 MCP 的内部/幻觉工具）；`browser_evaluate` 不在目录。

### 3.5 事件游标代数与长轮询并发不变量

| 字段 | 精确定义 |
| --- | --- |
| `events` | 满足 `seq >= since_seq` 的升序前 `limit` 条（默认 100，上限 500） |
| `next_cursor` | 本页最后一条事件的 `seq + 1`；若本页 `events` 为空则**恒等于请求的 `since_seq`**（不做 `max(since_seq, oldest_available_seq)` 跳跃） |
| `has_more` | 内部预取 `limit + 1` 条匹配项：`匹配总数 > limit`。恰剩 `limit` 条为 `false`，`limit+1` 条为 `true` 且只返回 `limit` 条 |
| `next_seq` | **原语义完全保留**：`entry.next_event_seq`（会话全局下一待分配事件序号，非本页尾序号） |
| `session_closed` | 生成结果时会话是否已关闭；长轮询因关闭退出返回 `Ok` / HTTP 200 且 `session_closed=true`（随后新查询该会话为 404 `session_not_found`） |
| `dropped_before_seq` / `in_memory_only` | 队首 `seq - 1`（空队列 0）/ 恒 `true` |

- **无丢唤醒与锁序**：`EventNotifier` 有独立 `Mutex<{generation, closed}>` + `Condvar`。读者先读 `observed_gen = notifier.generation()`，再短暂 `slot.lock()` 读事件并释放会话锁；若有事件/已关闭/`wait_ms==0`/已到期立即返回，否则 `notifier.wait_for_change(observed_gen, remaining)` **只持 notifier 锁**循环 `wait_timeout`。`push_session_event` 在写完事件后 `notify_event()`（generation+1 并 `notify_all`），即使 push 发生在读事件与睡眠之间也因 generation 变化立即跳过睡眠。唯一锁嵌套方向为 `SessionEntry -> notifier.state`。
- **为什么 `p15` 一处 `since_seq` 参数从 `next_seq - 1` 改为 `next_seq`**：旧排他 `>` 用 `next_seq - 1` 补偿；闭区间 `>=` 下若仍传 `next_seq - 1` 会把序号 `next_seq - 1` 的旧事件再匹配一次，与 `count==1` 矛盾。改后该测试只匹配新生成的 `seq == next_seq` 事件，原断言意图不变。

### 3.6 性能测量基座 `perf_stats` 与 `perf_harness`

- **统计与 PRNG**：`SeededRng`（SplitMix64，`--seed` 默认 **20261231**，场景顺序与场景内任务 Fisher-Yates 打乱）；`percentile` 对克隆排序切片线性插值 `pos=(p/100)*(n-1)`（`p` 夹取 `[0,100]`，空切片 0）；样本标准差分母 `n-1`（`n<2` 为 0）；配对差值约定 `d_i = b_i - a_i`（treatment − control），95% CI 对 `df=1..=30` 用双侧 Student t 表、`df>30` 用 `z=1.96`；可选固定种子配对索引 bootstrap（`N=2000`）。
- **跨平台资源采样**：Linux 读 `/proc/self/status`（VmRSS/VmHWM）与 `/proc/self/stat`（utime+stime），Windows 用纯 `std` FFI `GetProcessMemoryInfo`/`GetProcessTimes`（仅链系统 `psapi`/`kernel32`，零 crate）。Linux 分支在本 Windows 开发机未实际运行。
- **场景（`TASK_SET_SHA256 = 1436b33cf4ea93f6fe0b834fdf4776788ea35dbcfcb236da6c472c0c61c2ea53`）**：
  - `l1_pool_nav_extract`：4 会话 `about:` 页，48 ops/轮（navigate + extract text `max_chars=400` + snapshot viewport `max_chars=600`）；
  - `l2_http_mixed`：4 会话 4 线程，32 任务/轮（24 `/fast` + 8 `/slow?ms=20`），每任务 navigate + extract（共 64 pool ops/轮）；
  - `l3_long_short_mix`：4 长线程各 4 次 `wait(time_ms=100)`（16 长任务/轮）与 4 短线程交替 `session_info` / `navigate about:home`（至少 8 短任务且等长任务完成，30s 安全上限）；报告 `mixed_short_p50/p95/p99_ms`、`mixed_long_completion_ratio`、`mixed_short_to_long_completed_ratio` 等；
  - `session_churn`：16 cycle/轮（`session_create`→`tab_new`→`tab_close`→`session_close`，64 ops/轮），校验末态活跃会话为 0。
- **CLI 与 A/B 参数**：`--scenario <all|...>`、`--rounds <N>`（默认 5，`0` 夹为 1）、`--seed`、`--json-out`、`--soak-secs`（默认 0，`>0` 时只跑 soak）、`--out`、`--help`（未知参数或未知场景 `rc=2`）。新增可选 **`--admission-permits <N>`**（正整数，默认 **16**，`0` 或非整数报参数错误 `rc=2`）：四个 benchmark 场景创建 `HeadlessPool` 时调用 `with_admission_config(AdmissionConfig::default().with_max_in_flight(N))`，其余 `max_pending=256`、每会话 pending=128、超时 30000ms 不变；每个场景 JSON 对象**新增 `"admission_permits": <实际值>`**（原有指标 key 名与含义全部不变，`task_set_sha256` 不变）。该参数专门用于过载准入配置 A/B 对比（例如 16 vs 4 许可下 L2/L3 尾延迟与公平性）。
- **排除与判定规则**：仅 `--scenario` 未选中的场景算范围排除；运行期失败/异常样本**绝不排除**（保留在 `latency_ms` 并计入 `errors`，`excluded_samples=0`），不做事后 OS 抖动删点、不重跑替换轮次。非劣：`p95_t <= 1.05 * p95_c` 且配对均值差 95% CI 下界 `> -delta_abs`（默认 5.0ms）；改善：`p95_t < p95_c` 且配对差值 95% CI 上界 `< 0` 并由 bootstrap CI 全负佐证。
- **本阶段已实跑校准（非正式证据）**：5 轮 smoke 经独立 Python 重算 p50/p95/p99 误差 `<1e-6`；120s soak 实测 `duration_secs_actual=120.003`、22,203 cycles、尝试 38,853 次操作、`errors=2`（均为回环 HTTP `10054` TCP RST，原样记录未剔除）、RSS 预热后在 `10.59–11.50 MiB` 区间、活跃会话采样恒 4 且清理后 0；测量时有同机后台编译负载，结论标记 `NOT_FORMAL_ST_EVIDENCE`、`NOT_AC03_CHROMIUM_COMPARISON`。**30min 正式校准与 2h soak 未在本阶段执行。**

### 3.7 GUI S2/S3 与门禁 `--lib` 工程结果

- 门禁 `cargo_target_kind(unit_bin, unit_lib)`：`unit_lib` 优先返回 `--lib`，命令为 `cargo test -p <pkg> --lib -- --exact <test>`（不带位置 target）；仅 `unit_bin` 为 `--bin <target>`，默认 `--test <target>`。`MUTATIONS` 保持 **98 项**且顺序/`fixed`/`mutant` 序列不变；`bin:true` 由 **3→0**，`lib:true` 为 #55/#59/#60 三项（均指向 `ui.rs` 的测试， SEC v1.9 钉住的 8 个 `red_p11_02_*` 函数原样留在 `ui.rs`）。
- `aiweb-console/src/main.rs` 本地 `mod` 从 8 个（`api/contract/http/scenarios/session/trace/transcript/ui`）减为 **0 个**，直接复用 `aiweb_console::{api, http}`；该 bin 内 76 个重复编译单测副本消除（全部在 `--lib` 下运行 1 次，`src/` 内 102 个 `#[test]` 函数零丢失）。
- 新纯模块：`ui_sections/`（`theme.rs`、`stage.rs`、`panels.rs`、`mod.rs`，`page_html()` 用 `OnceLock<String>` 组合且拼接结果与旧版一致）、`window_input_rules.rs`（从 `browser_window.rs` 抽 7 个纯逻辑函数与 Esc/Focus 类型并原路径 `pub use` 再导出）。
- `chrome_layout_rules.rs`（489 行）承接 `RectI` 等纯几何/热区/安全槽位逻辑（#90/#91/#92 `fixed` 迁入且 `count==1`；#80/#93/#94 留在 `toon_chrome.rs`）；`toon_chrome.rs` 从 2519 行收敛到 2326 行，`render_toon_chrome` 变为 54 行编排并依次调用 **13 个私有分段函数**。30 个代表性场景的原始 BGRA 缓冲 **SHA-256 30/30 完全一致**（且字节逐一相等），`ChromeOverlay + TextDraw` 元数据哈希 **30/30 一致**。
- 局部红绿实测（各 worktree 自有驱动，未跑完整 98 项官方端到端矩阵）：S2 受影响 13/13 PASS、S3 受影响 7/7 PASS；新模块集成测试局部变异全部变红后恢复。`preflight_mutations` 0 错误。`aiweb-ego` S3 后 **163 passed / 0 failed**。

## 4. 明确仍不支持项与边界清单（诚实更新）

1. **JavaScript 执行**：无 JS 引擎；`browser_evaluate` 不上架 MCP 工具目录且直接调用返回 `unsupported_operation` `isError:true`，WebDriver `/execute/sync`、`/execute/async` 返回 HTTP 404 `unsupported operation` 且不调用池。
2. **HTTPS/TLS 与公网出站**：纯 `std` 无 TLS；`https://`（含外链 CSS、策略钩子包裹的任何 URL）在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝，**绝不降级明文 HTTP**，禁止自研 TLS 密码栈；`LoopbackOnly` 下公网 HTTP 仍拒绝，公网默认关闭。
3. **上游 form action POST 提交**：表单 `fill`/`type` 只改内存 live value；点击 submit 或 `activate_ref` 不触发上游 form action POST，上游文档抓取仍只发 HTTP **GET**（重定向 GET 属导航 fetch，不是表单 POST）。
4. **文件上传**：`<input type=file>` 写入仍被 400 `invalid_argument` 拒绝，无 multipart 上传实现。
5. **JS `input`/`change` 事件与合成键盘事件**：表单写值不派发 DOM/JS `input` 或 `change` 事件；`browser_press_key` 不上架，不模拟真实键盘事件流。
6. **图片与 CSS 资源加载**：`<img>` 不发网络请求、不解码不绘制像素；CSS `background-image: url(...)` 不发网络请求；CSS `@import` 不抓取（`css.rs` 跳过该规则但继续解析后续普通规则）。
7. **外链 CSS 受限子集**：外链加载只保证回环 `http://` 与 §3.3 预算；**不保证支持全部 CSS3 或现代浏览器选择器/布局**（如 CSS Grid/Flexbox 规范布局、完整伪类、`@media` 评估、`media` 属性过滤均未支持）；外链失败仅记 `warnings` 而非保证样式完整呈现。
8. **Cookie 与 PSL 边界**：Cookie 罐**不实现完整 Public Suffix List 列表**（仅拒绝单 label 公共后缀与少量静态多级后缀如 `co.uk`/`com.cn` 的启发式保护）；`Secure` cookie 在纯明文 HTTP 下永不发送；不实现完整 RFC 6265bis 现代 Cookie 政策。
9. **软 deadline 与多会话隔离限制**：软 deadline **不硬强杀线程**（`hard_cancellation_supported=false`）；不可中断的纯计算或阻塞 socket IO 在线程内继续运行直到自然返回后才丢弃超预算结果，因此突发慢任务仍会暂时占用 CPU/许可直到完成（HTTP fetch 有自身 socket timeout 上限缓解）。同会话操作仍受同一会话互斥锁串行化；`tenant` 加权公平作用于全局准入队列派发顺序，不是 OS 级 CPU/内存配额隔离或租户安全沙箱。`HttpFetcher` 自定义策略钩子为库级 API，远程请求参数不能直接注入闭包。
10. **OS 沙箱、持久化与审计证据**：无真实 namespace/cgroup/seccomp/job-object OS 沙箱接入交付执行链路；无持久化 WAL/崩溃恢复；会话、Cookie、live 表单值、事件环（有界 500 容量内存队列）均驻留内存、重启即失（`NOT durable audit evidence`）；无持久化审计证据。
11. **工程与出关治理红线**：无 Chromium/WebKit/Gecko/Chrome 兼容或 CDP/BiDi 完整协议兼容；`release_gate.py` 仍为 **`rc=4`（BLOCKED）**，`probe_release_readiness.py` 仍为 **`rc=4` / `BLOCKED`**；`test_registry.json` **56 项**仍为 **`未执行`**；母 WBS **AC-00..AC-04**（含 AC-01..AC-04）全部未达成；`verified_execution.json` 不存在；`G-P18-1..4` 全部 `achieved=false`。性能校准数字不是正式 ST 或 Chromium 对比证据；GUI S2/S3 分支只实跑了受影响门禁子集红绿与像素对账，完整 98 项端到端矩阵由主会话在干净 HEAD 上统一复跑。
