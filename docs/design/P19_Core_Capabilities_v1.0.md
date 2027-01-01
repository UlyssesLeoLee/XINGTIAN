---
document_id: AIPWE-DESIGN-P19-CAP-001
title: Phase 19 核心能力矩阵与诚实边界
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
---

# Phase 19 核心能力矩阵与诚实边界

> **文档性质**：本文件对照 Phase 19 五个正式工作包当前代码状态与证据编写，**不是**竞品对标矩阵更新（`docs/design/P15_Competitor_Feature_Matrix_v1.0.md` 与 P17 能力矩阵均保持原文未改），也不是安全验收、出关证明或浏览器兼容声明。
>
> **不变边界**：`EgressPolicy::LoopbackOnly`（**公网默认关闭**）；纯 Rust `std` 零第三方 crate；`G-P19-1`..`G-P19-4` 全部 `achieved=false, evidence_file=null`；56 项计划群组测试保持 `未执行`；`verified_execution.json` 不存在；`release_gate.py` 保持 `rc=4`（`BLOCKED`）；`probe_release_readiness.py` 保持 `rc=4 / BLOCKED`。文档状态 `DRAFT_PENDING_SIGNATURE`。

## 1. 对照 Phase 18 的新增与变更总览

| 维度 | Phase 18 合并后 | Phase 19 当前代码状态 | 关联工作包与证据 |
| --- | --- | --- | --- |
| 池操作数 vs MCP 工具数 | `CANONICAL_OPS` **31**；MCP **31** 个工具（与池 op 一一对应） | `CANONICAL_OPS` **33**（尾部索引 31、32 追加 `export_session_state`、`import_session_state`，原 0..30 顺序不变）；静态插件注册表 **33** 项；**MCP 工具仍为 31**（两个状态 op **不上架** MCP） | P19-03；`caps.rs`、`registry.rs`、`ops_state_io.rs` |
| WebDriver locator 与元素状态 | `tag name` 未作为独立白名单策略完整补缺；`enabled`/`selected` 未按真实属性补齐；元素截图返回 unsupported | `tag name` 严格字符白名单；`GET /element/{id}/enabled`、`selected` 读真实 DOM 属性；`GET /element/{id}/screenshot` 上线；池 `screenshot` 增可选 `element_ref`（**不新增池 op**） | P19-01；`webdriver_compat.rs`、`ops_observe.rs` |
| `HttpFetcher` 出站策略扩展 | scheme/host/DNS/重定向检查内联在 `http_client.rs`，无外部只收紧 hook API | 内部 `FetchPolicyChain` + 公开 `with_extra_policy_hook` / `add_policy_hook`（`Fn(&PolicyCheckContext) -> bool`）：只能收紧不能放宽，每跳在连接池取出前执行，拒绝 token `fetch_policy_hook_blocked` | P19-02；`crates/aiweb-core/src/http_client.rs` |
| 会话状态持久化/种子恢复 | 无跨 DOM 代际状态导出/恢复（会话纯内存） | 有界 JSON `format_version=1` 导出 tab URL、`scroll_y`、非密码表单 live 值（稳定 selector 键）与 `active_tab_index`；导入经正常导航+fill 恢复；池与 REST 暴露，MCP 不上架 | P19-03；`ops_state_io.rs` |
| 门禁并行度 | 红绿门禁单进程串行（`--lib` 已支持），CI `red-green-mutation` 单序列跑 98 项 | `run_red_green_gate.py` 新增 `--shards N`（默认 1）、`--dry-run-plan`、`--worktree-root`、`--target-root`，`ShardContext` 显式传参；CI `red-green-mutation` 运行 `--shards 4`；`MUTATIONS` 98 项内容逐 dict 不变 | P19-05；`run_red_green_gate.py`、`.github/workflows/ci.yml` |
| 过载准入 A/B 支持 | `perf_harness` 固定池默认 16 许可 | `perf_harness` 增 `--admission-permits <N>`（正整数，默认 16，经 `with_admission_config` 设置，其余字段默认），场景 JSON 新增 `"admission_permits"` | `perf_harness/main.rs`、`scenarios.rs` |
| 性能实跑与 soak 状态 | 已完成最终 5 对全场景（16 vs 64 许可，4/4 场景严格非劣）与 10 对许可稀缺（16 vs 4）AB/BA 配对 A/B，以及真实墙钟 **7200.051s（完整 2h）**多档并发 soak（8/16/32 全覆盖，`37,627,325` 次尝试全完成、`0 errors`、会话+标签销毁循环 `1,522,565` 次、清理后会话 0、句柄 `82→81`） | `P19-04` 已达 `fixture_tests_passed`（`fixture_only`）；同档位 p95 无时间劣化；许可稀缺下长 `wait` 持许可按 P18 信号量契约拉高短任务 p95（0.128→100.69ms）为既定背压行为；RSS 预热后仍有 ~2.18 MiB/h 缓慢爬升已如实记录 | P19-04；`evidence/execution_2026-12-31_p19_2h_soak_and_ab_results.md` |
| 路线 B/C 预研文档 | 无 `P20_Engine_Route_ADR_Preparation.md` | 新增路线 B/C 预研文档（设计文档，不占独立 WP 编号）：`docs/design/P20_Engine_Route_ADR_Preparation.md`，`DRAFT_PENDING_SIGNATURE`、签署栏空白；不批准路线切换、不引 crate | 路线预研文档与 `evidence/execution_2026-12-31_p19_route_doc.md` |

## 2. 池、REST、WebDriver、MCP 四层支持矩阵

| 能力 | HeadlessPool | REST（`aiweb-browserd`） | WebDriver（同端口 `/session...`） | MCP（`aiweb-mcp`） |
| --- | --- | --- | --- | --- |
| `tag name` 定位 | 池本身走 `find_elements` CSS 子集（不单独解释 WebDriver `using`） | 若经通用池 `find_elements` 走 `selector` 参数 | **支持**：`POST /element`（`limit=1`，无匹配 404 `no such element`）与 `POST /elements`（返回数组，可空 `[]`），`{"using":"tag name","value":"<tag>"}`；非法标签名 HTTP **400 `invalid argument`** 且 **0 次池调用**；未知 `using`（含 `xpath`）HTTP 400 `invalid argument` 且 message 含 `xpath is not supported`、0 次池调用 | `browser_find_elements` 仍走池 CSS `selector` 参数（无 WebDriver `using` 概念） |
| `enabled` 状态 | 可通过 `element_info(attr="disabled")` 读取属性存在性 | 通过 `element_info` 读 `attr="disabled"` | **支持**：`GET /element/{id}/enabled`（非 GET **405 `unknown method`** 且 0 池调用）→ `value:true/false`；读池 `element_info` 的 `disabled` 属性 | 经 `browser_element_info` 请求 `attr:"disabled"` 间接读取 |
| `selected` 状态 | 可通过 `element_info(attr="selected")` 读取属性存在性 | 通过 `element_info` 读 `attr="selected"` | **支持**：`GET /element/{id}/selected`（非 GET 405）→ 仅 `<option>` 且有 `selected` 属性为 `true`，其余 `false` | 经 `browser_element_info` 请求 `attr:"selected"` 间接读取 |
| 整页/视口截图 | `screenshot`（`full_page` 默认 false 为视口；`max_width` 64..=4000） | `GET`/`POST /api/v1/screenshot` 与 `/sessions/{sid}/screenshot` | `GET /session/{sid}/screenshot`（不带 `element_ref`）返回视口 PNG base64 `value` | `browser_screenshot`（PNG 在 `image` content 块 + `structuredContent` 元数据） |
| 元素级截图 / `screenshot` 的 `element_ref` | **支持**：`screenshot` 可选参数 `element_ref`（`@ref`、`e<gen>-<id>` 或 CSS selector；缺省/null 走旧整幅路径且字节不变）；**不新增池 op** | **支持**：既有 `screenshot` 路由 `build_args` 原样透传 body/query `element_ref` 给池；返回裁剪 PNG | **支持**：`GET /session/{sid}/element/{id}/screenshot`（percent 解码 id 作 `element_ref`，固定 `highlight_refs:false`、`full_page:false`），`value` 为标准 base64 PNG | **部分/未上架 schema**：`browser_screenshot` 池调用参数原样透传机制存在，但 `inputSchema.properties` **未声明 `element_ref`** 且 `inputSchema.additionalProperties:false`（本阶段未改 `mcp_catalog.rs`），故不宣称 MCP schema 支持该参数 |
| `HttpFetcher` 只收紧策略钩子 | `HttpFetcher::with_extra_policy_hook` / `add_policy_hook` 库级 API；池内默认 fetcher 未由远程参数安装自定义闭包，内置 `LoopbackOnly`/HTTPS 拒绝始终生效 | 无远程注入 hook 的参数/路由；底层 `HttpFetcher` 安全闸照常生效 | 同左（无远程 hook 参数） | 同左（无远程 hook 参数） |
| 导出会话状态 | **`export_session_state`**（`CANONICAL_OPS` 索引 31，`category="session"`、`read_only=true`） | **支持（仅 POST）**：`/api/v1/export_session_state`、`/api/v1/sessions/{sid}/export_session_state`、`/api/v1/sessions/state/export`、`/api/v1/sessions/{sid}/state/export`（GET 405） | **未提供专用 WebDriver 路由**（不在 W3C 标准子集内） | **不上架**：`tools/list` 31 工具中不存在；`tools/call` 无论传 `export_session_state` 或 `browser_export_session_state` 均返回 `isError:true` 且 `structuredContent.error.code=="tool_not_found"` |
| 导入/恢复会话状态 | **`import_session_state`**（`CANONICAL_OPS` 索引 32，`category="lifecycle"`、`read_only=false`） | **支持（仅 POST）**：`/api/v1/import_session_state`、`/api/v1/sessions/{sid}/import_session_state`、`/api/v1/sessions/state/import`、`/api/v1/sessions/{sid}/state/import`（GET 405）；body 含 `state`（对象或 JSON 字符串）与可选 `session_id` | **未提供专用 WebDriver 路由** | **不上架**：`tools/list` 与 `tools/call` 同上（`tool_not_found`）；刻意避免会话 URL/表单文本进入 LLM 上下文 |
| 门禁 `--shards` / `--dry-run-plan` | 不适用（离线测试/变异门禁调度工具，非运行时池能力） | 不适用 | 不适用 | 不适用 |

## 3. 关键参数、默认值、公式与错误码细节

### 3.1 WebDriver `tag name`、`enabled`/`selected` 与裁剪公式

- **`tag name` 白名单**：`value` 必须为非空字符串；首字符 `is_ascii_alphabetic()`，后续字符必须为 `is_ascii_alphanumeric()` 或 `-`、`_`、`:`。拒绝 `"div, a"`、`"div a"`、`"input[type=text]"`、数字开头、引号/尖括号/括号/`*`/`#`/`.`/空白/非 ASCII 等载荷（HTTP 400 `invalid argument`，0 次池调用）。通过后 `to_ascii_lowercase()`；普通标签直接传 `find_elements` selector（`:` 标签因池 CSS parser 将顶层 `:` 视为伪类分隔符，改用 `selector:"*"`、`limit:500` 再按返回项 `tag` 字段 `eq_ignore_ascii_case` 精确过滤；非 `:` 标签 `limit=1` 或 `500`）。
- **`enabled`**：目标自身 `disabled` 属性存在（`attr_value` 非 `null`，无论值是 `""`、`"disabled"` 还是 `"false"`）→ `false`，否则 `true`；非交互 `<div>` 无 `disabled` 也为 `true`。**不模拟**祖先 `<fieldset disabled>` / `<optgroup disabled>` 传播、form owner、CSS `:enabled`/`:disabled` 语义。
- **`selected`**：仅当 `tag` 为 `option`（大小写不敏感）且 DOM `selected` 属性存在时为 `true`；固定为**初始 DOM 属性存在性**，不维护用户交互后的 `<option>` live selectedness 状态机（表单模型只维护 `<select>` 字符串 live value）。
- **引用与错误映射**：`enabled`/`selected` 的 `id` percent 解码后作 `element_ref` 调 `element_info`；`stale_element_reference`/`stale_snapshot`/`no_such_element` 经 `pool_err_response` 映射为既有 W3C 错误（HTTP 404 `stale element reference` 或 `no such element`）。`element_screenshot` 中 stale ref 为 HTTP 404 `stale element reference`，selector 无匹配为 404 `no such element`。
- **`element_ref` 三种池定位形式**：`@ref`（最新 snapshot 引用解析）、`e<generation>-<node_id>`（`gen != session.generation()` 时池返回 **409 `stale_element_reference`**）、其他字符串按 CSS selector 首个匹配（语法错误 `invalid_selector` 400，无匹配 `no_such_element` 404）。非字符串或空/纯空白 `element_ref` 返回 **400 `invalid_argument`**。
- **裁剪公式**：设元素文档坐标矩形 `R=(x,y,w,h)`，可见截图源区域（文档坐标）`V=[0,draw_w]×[effective_scroll, effective_scroll+draw_h]`（视口 `full_page:false` 时 `effective_scroll == scroll_y`；全页时 `effective_scroll=0`）：
  - 交集端点：`ix0=max(x,0)`、`iy0=max(y,effective_scroll)`、`ix1=min(x+w,draw_w)`、`iy1=min(y+h,effective_scroll+draw_h)`；交集为空即拒绝。
  - 缩放：`scale_x=rendered_w/draw_w`、`scale_y=rendered_h/draw_h`。
  - 已渲染缓冲局部偏移（**只在此处减一次 `effective_scroll`**）：`local_x=ix0*scale_x`、`local_y=(iy0-effective_scroll)*scale_y`。
  - 输出宽高与左上：`bw=min(rendered_w, max(1, round((ix1-ix0)*scale_x)))`（`bh` 同理），`bx0=min(rendered_w-bw, floor(max(local_x,0)))`（`by0` 同理）。
  - 部分超出视口按可见交集裁剪；输出 PNG IHDR 尺寸即 `(bw, bh)`。
- **固定失败 token**：元素 `rect` 不存在（如 `display:none`）、`w<=0`/`h<=0`/非有限值、与可见源区域交集为空（完全超视口）均返回池 **`invalid_argument`（HTTP 400）**；WebDriver 映射为 HTTP **400 `"error":"invalid argument"`** 并附 `"aiweb_code":"invalid_argument"`。

### 3.2 `HttpFetcher` 策略钩子执行顺序（`FetchPolicyChain`）

公开类型与签名（`crates/aiweb-core/src/http_client.rs`）：
- `PolicyCheckContext<'a>` 字段：`url: &Url`、`scheme: &str`、`host: &str`、`port: u16`（有效端口）、`path: &str`（不含 query）、`query: Option<&str>`、`redirect_hop: usize`（首跳 0，首次重定向目标 1，依此类推）、`resolved_ips: &[IpAddr]`（预连接调用时为空）。
- `ExtraPolicyHook = Arc<dyn Fn(&PolicyCheckContext<'_>) -> bool + Send + Sync>`；builder `with_extra_policy_hook<F>(self, hook: F) -> Self` 与原地 `add_policy_hook<F>(&mut self, hook: F)`（`F: Fn(&PolicyCheckContext<'_>) -> bool + Send + Sync + 'static`）。`true` 表示“本 hook 不反对，继续”，`false` 表示拒绝。`Clone for HttpFetcher` 克隆 `Vec<Arc<...>>`，hook 随克隆共享（与会话共享 Cookie/连接池一致）。

每跳线性执行顺序（无任何可短路放宽的分支）：
1. **scheme 闸（先于任何 hook）**：`https` → 直接 `Err("https_tls_unsupported_pure_std")`（0 socket）；`about` / `file` / 其他非 http scheme 按原分支处理（`file://` 主文档本地守卫不变；`file://` 不会被当成 http 子资源放行）。
2. `request_target_has_unsafe_chars(url)?`（CRLF/空白安全闸）。
3. `FetchPolicyChain::check_pre_connect` 线性执行：
   - Step 1 `check_egress_host(url)?`：内置 `LoopbackOnly` → 公网仍返回 `egress_blocked_public_internet_disabled: '<host>'`；
   - Step 2 按注册顺序遍历全部 `extra_hooks`：任一返回 `false` 立即返回 **`fetch_policy_hook_blocked: extra policy hook rejected '<path>' (redirect_hop=<n>)`**；后续 hook 不再执行。
4. **连接池 `pool.take_idle` 检查**：仅在 Step 1 与 Step 2 全部通过后才到达。因此 hook 拒绝的路径**绝不触碰已缓存 keep-alive socket、不往网络写任何字节**；命中池连接也只复用 TCP 连接，不复用上一次的 path 授权。
5. 池未命中或陈旧连接重试时：`connect_tcp` 做 DNS `to_socket_addrs()` 后仍经 `filter_loopback_addrs`（非 `AllowAll` 下仅允许 loopback IP）再 `TcpStream::connect_timeout`。
6. 收到 301/302/303/307/308：先检查 `max_redirects`/`too_many_redirects`，解析 `Location` 后进入下一轮循环，**每个重定向跳都以 `redirect_hop = hops` 重跑完整链条（含全部 hook）**。

即使恶意/误配 hook 对一切 URL 返回 `true`，也无法放行 `https://`、公网 host、非公网 DNS 解析 IP、CRLF 注入或超次数重定向。

### 3.3 有界会话状态导出/恢复规格（池 33 / MCP 31）

- **池 op 与 MCP 边界**：`CANONICAL_OPS` 长度 **33**（末尾新增索引 31 `export_session_state`、32 `import_session_state`），插件描述符长度同步为 33 且名称顺序与 `CANONICAL_OPS` 完全一致；`pool.rs` 静态插件分发零改动接入。MCP `tool_name_to_op` 显式白名单未新增分支，因此 `tools/list` 仍为 **31** 工具、31 个工具与池 op 中除去这两个状态 op 后的 31 个集合双射，`browser_evaluate` 仍不在目录。理由原文（`caps.rs`/`registry.rs` 注释）：`intentionally not exposed as MCP tools to keep session data out of LLM tool context`。
- **导出参数与输出**：
  - 参数：`session_id`（可选，缺省 `"default"`）、`include_cookies`（可选，默认 `false`；为布尔 `true` 或字符串 `"true"` 返回 **400 `invalid_argument`**，非布尔非法值如 `"yes"` 亦返回 400）。
  - 顶层字段：`format_version: 1`、`source: "aiweb-headless-pool"`、固定 `note`（无时间戳，不含敏感键字样）、`session_id`、`active_tab_index`、`tab_count`、`skipped_password_fields`、`tabs` 数组。
  - `tabs[i]` 字段：`index`、`url`、`active`、`scroll_y`（f64）、`form_values`（`{stable_selector: live_value}`，键字典序排序确定性输出）、`skipped_password_fields`。
  - **绝不导出**：Cookie/浏览器凭证、`type=password` 的实时值（明文密码不出现在序列化文本中）、`hidden`/`file`/`checkbox`/`radio`/button 类非文本输入值、DOM 树、`data_base64` 截图、epoch、handoff owner/control_label/token。
- **稳定 selector 生成**：不用池选择器子集不支持的 `nth-of-type`/`:nth-child` 等伪类，也不用跨导航失效的 `@N`/`e<gen>-<id>`；按优先级尝试 `#<id>` → `<tag>[id='...']` → `<tag>[name='...']` → 根到节点的子代 `>` 链（含精化/短链候选），每个候选都用池自身 `selector_query(doc, sel, 2)` 做**唯一命中自验证**（`ids == vec![node_id]`）。全部不唯一时**宁可跳过也不导出可能误填兄弟控件的歧义 selector**；selector 长度限制 1024（小于引擎 2048 上限）。
- **导入参数校验（全部 `code="invalid_argument"`、`http_status=400`）**：`state`（兼容别名 `payload`）接受 JSON 对象或 JSON 字符串；序列化字节数或字符串本身 **>1,048,576B（1 MiB）** 拒绝；非法 JSON 字符串拒绝；`format_version` 必须为整数 **1**（缺失、`0`、`2`、`"1"`、布尔均 400）；`tabs` 必须为数组且长度 **<=16**（17 个拒绝）。
- **恢复执行语义**：
  1. **预检 handoff**：任何导航/fill 前遍历目标会话所有现存 tab 调 `ensure_agent_owner`，任一 tab 为 human 持权立即返回 **409 `control_owner_conflict`**，页面与表单零变化；每个 tab 导航前再次检查。导航/fill 过程中若收到 409 `control_owner_conflict` 立即中止整个导入返回 409（不降级成 warning 200）。
  2. **按位置映射 tab**：第 `i` 个导出 tab 恢复到目标会话现存位置 `i` 的 tab；不足时经 `op_tab_new(activate=false)` 新建。直接调用内部 `op_navigate`（内部 `agent_navigate(session.epoch(), url)`，完整经过 `LoopbackOnly`、HTTPS 拒绝、实时 epoch 检查，且先 fetch 成功再提交 DOM/url，失败原子保留原页）。`pool.rs` 外层准入包装不重入，且调用前不持有 session mutex，避免非重入锁自死锁。
  3. **失败降级与诚实计数**：导航 `Err`（非 409）记入 `warnings`（`{tab_index, url, stage:"navigate", code, reason:"<code>: <message>"}`），保留原 tab 页面与 live 值，计入 `failed_tabs`/`skipped_fields` 并继续后续 tab（不回滚已成功 tab）。
  4. **正常 `fill` 与实时 epoch**：对每个 `form_values` 调 `op_fill` 时传**刚从会话读取的实时 `session.epoch()`**；导入 JSON 顶层或 tab 内伪造的 `epoch` 字段一律忽略（导入过程本身不改变会话 epoch）。继承 `type=file` 拒绝、65536B 上限与 select option 校验。selector 未命中或值非法计入 `skipped_fields`（**不计入 `restored_fields`**），写入 `missing_selectors`（每 tab 最多 20 条）与 `stage:"fill"` warning（全局 warnings 上限 **100** 条）；只有 `op_fill` 返回 `Ok` 才 `restored_fields += 1`。
  5. **滚动与 active tab**：导航+fill 后 `session.scroll_to_y` 恢复滚动（引擎按内容高度自然截断）；最后按 `active_tab_index`（缺省取 `active==true` 的 tab）设 active tab。
  - 返回字段：`format_version`、`session_id`、`requested_tabs`、`restored_tabs`/`imported_tabs`、`failed_tabs`、`restored_fields`、`skipped_fields`、`active_tab_index`、逐 tab 明细（`tab_id/url/navigated/requested_fields/restored_fields/skipped_fields/missing_selectors/scroll_y/scroll_restored`）与 `warnings`（REST 层另附顶层 `ok:true`）。

### 3.4 门禁 `--shards` 参数化、隔离与预检拦截

| 参数 | 类型/默认值 | 行为与返回码 |
| --- | --- | --- |
| `--shards N` | `int`，默认 `1` | `N < 1`（如 `0`、`-3`）：stderr 打印错误并返回 **`rc=2`**，**不写源文件、不写 matrix、不建 worktree**。`N == 1` 顺序跑 `0..97`，默认 worktree 路径、默认 `<ROOT>/.mutation_target` 与 matrix 顶层字段/`note` 原契约不变（保留 `mutation` worktree 供下次复用）。`N > 1` 用 `ThreadPoolExecutor(max_workers=N)` 并行跑 N 个 shard，片内按升序串行跑分配到的索引 |
| `--dry-run-plan` | flag，默认关闭 | **纯只读**：stdout 输出计划 JSON 后立即 **`rc=0`** 退出；不 sync worktree、不跑 cargo、不改任何文件、不写 matrix。JSON 含 `shards`（每项含 `shard/indices/names/worktree/target_dir/weight/count`）、`num_shards`/`shard_count`、`total`/`total_mutations`(98)、`mutation_order`（98 项 `defect` 原顺序） |
| `--worktree-root <dir>` | 路径，默认 `None` | 非默认时 shard worktree 为 `<worktree_root>/<WT.name>_s{k}`（`--shards 1` 显式传时为 `<worktree_root>/<WT.name>`）；缺省保持原 sibling `mutation` / `mutation_s{k}` 定位 |
| `--target-root <dir>` | 路径，默认 `None` | 非默认（或 `shards>1`）时 target_dir 为 `<target_root>/s{k}`；`shards>1` 缺省 `<ROOT>/.mutation_target/s{k}`；`shards=1` 缺省严格为 `<ROOT>/.mutation_target` |

- **显式上下文与 worktree 隔离**：`@dataclass(frozen=True) ShardContext { wt, target_dir, branch="" }` 透传到 `run_test`/`run_test_classified`/`run_one_mutation`；worker 线程**绝不写全局 `rg.WT`/`rg.ENV`**。新 worktree 默认 `git worktree add --detach <wt> <HEAD>`（不抢占 `wp-redgreen-audit` 分支）。`shards>1` 或自定义 `worktree_root` 的分片 worktree 跑完清理；target_dir 在 ROOT 下不被清理。
- **全量 preflight 前置与 `rc=2`**：任何变异执行前，先把各 shard worktree 同步到调用 repo 当前 HEAD（detached），并对**每个** shard worktree 运行完整 `preflight_mutations`（文件存在、`fixed` 非空且异于 `mutant`、LF 规范化 `fixed` 恰 `count==1`）。汇总错误数 >0 或任一 worktree 同步失败 → 返回 **`rc=2`**，不执行任何 cargo 测试、不改源文件、不写 matrix，只清理本次分片 worktree。
- **编译单元聚类装箱与结果汇总**：`assign_shards` 按 `(package, cargo_target_kind, target)` 编译单元聚类（同一测试二进制不拆到不同分片重复冷编译），以 beam 搜索 + 精确配额兜底做确定性负载均衡，桶内索引升序、跨 `PYTHONHASHSEED` 确定。`shards=4` 各片 `count=[25,25,24,24]`、预估权重和 `[446,494,449,420]`（max/min=1.176），各片不同编译单元数 `[8,9,8,11]`（合计 36 实例零拆组，旧 LPT 为 82 实例）。各片内部保持完整 `green baseline → mutant red (rc=101/test_failed) → finally byte-exact restore (SHA-256 一致) → restored green`（含原 4 次 infra 重试）；主线程按原 `0..97` 索引顺序汇总 `matrix["mutations"]`。
- **链接器与已实测范围**：脚本默认经 `_fast_linker_env()` 注入 `rust-lld`（可用 `AIWEB_GATE_NO_FAST_LINKER=1` 退出，不覆盖用户显式 linker 配置），`MUTATIONS` 列表与 `dev` **逐项完全相等（98 项）**。`p19_gate_runner_contract_tests.rs` **5 passed** 与 `p19_gate_shard_packing_tests.rs` **3 passed** 共 8 项只读契约测试全绿（不触碰 matrix 字节/mtime）。CI `.github/workflows/ci.yml` 的 `red-green-mutation` 运行 `--shards 4`：远端 run `53055631599`（`ebd1a06`）与 `53056551912`（`0310bb0`）run 总墙钟分别为 **256.0s / 235.0s**（较 P16 基线 377.0s **-32.1% / -37.7%**），门禁步骤 **210.0s / 202.0s**（-33.1% / -35.7%），均 `success`、98/98 PASS、红 `rc=101` `test_failed`、0 次 infra 重试且两轮 matrix SHA-256 相同（**远端 ≥30% 提速目标达成并复现**）。本地 Windows MSVC 主机干净冷对冷（`962c78f`，独立 NVMe 目标根 + `rust-lld`）实测 `T1_cold=1566.212s`、`T4_cold=1592.147s`（均 98/98 PASS、0 重试、两轮 matrix SHA-256 同为 `764fcfaf…0bd5a9f`），本地冷对冷 **0.9837x** 未达 ≥2.5x（受 4 路 cargo 默认 jobserver 超订与 Windows 链接成本限制；`t1_warm` 因 C 盘写满至 0.02 GB 可用触发 `os error 112` 中止，`t4_warm` 未执行），完整数据见 `evidence/execution_2026-12-31_p19_gate_shards_bench_v2.md`。

### 3.5 性能实跑与路线 B/C 预研的状态事实

- **过载准入 A/B**：`perf_harness --admission-permits <N>` 使各 benchmark 场景池 `max_in_flight=N`（默认 16，其余 `AdmissionConfig` 默认不变），输出场景 JSON 含 `"admission_permits": N` 且原有指标 key 不变；适合做默认许可与收紧许可（如 16 vs 4）在 `l2_http_mixed`/`l3_long_short_mix` 下的本地配对对比。
- **`P19-04` 完整 2h soak 与最终 A/B 已完成工程实测**：release `perf_harness` 在干净提交 `0310bb0` 上完成 5 对 16 vs 64 全场景配对（4/4 严格非劣）、10 对 16 vs 4 许可稀缺配对（0 errors）以及真实墙钟 `7200.051s` 并发 soak（8/16/32 档、长短混合、152 万次会话+标签闭环、0 错误、清理后 0 会话、句柄净减 1）。`P19-04` 在正式 WBS 提升为 **`fixture_tests_passed`**（`fixture_only`），但 **`G-P19-3`/`G-P19-4` 等全部 `G-P19-1..4` 门槛仍保持 `achieved=false`**（须人类出关评审），`release_gate` 仍 `rc=4`。RSS 预热后 ~2.18 MiB/h 的缓慢爬升不作“零泄漏”宣称，详见 `evidence/execution_2026-12-31_p19_2h_soak_and_ab_results.md`。
- **路线 B/C 预研文档（设计文档，不占独立 WP 编号）**：`docs/design/P20_Engine_Route_ADR_Preparation.md` 为 `DRAFT_PENDING_SIGNATURE`（含空白 `签署：___`/`日期：___`），只梳理路线 B（第三方 rustls/JS crate：离线 vendor、SBOM、许可证 ADR 清单）与路线 C（CDP/Chromium sidecar：最小 WebSocket 客户端、供应链、进程治理、防静默 fallback、`EngineSession` 多引擎 trait 设想）的 ADR 前置问题。它不批准引入任何 crate，不改变路线 A 主线定位，且明确外部 Chromium **绝不能**作为安全失败时的静默兜底引擎。

## 4. 明确仍不支持项与边界清单（诚实更新）

1. **JavaScript 执行与动态脚本协议**：仍无 JS 引擎；`browser_evaluate` 不上架 31 个 MCP 工具（直接调用返回 `isError:true` / `unsupported_operation`），WebDriver `/execute/sync` 与 `/execute/async` 固定返回 HTTP 404 `"unsupported operation"` 且不调用池；不支持 CDP/BiDi 完整域兼容、WebSocket/SSE 推送。
2. **HTTPS/TLS 与公网出站**：仍不支持 HTTPS/TLS，所有 `https://`（含额外策略 hook 返回 true 时）在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝，绝不降级明文 HTTP，禁止自研 TLS；默认 `LoopbackOnly` 公网关闭。策略钩子只收紧、不能放宽该边界，且钩子闭包无远程请求参数入口。
3. **上游表单 POST 与文件上传**：上游网络文档抓取仍**只发 GET**，不支持 form action POST 提交（点击 submit 不发 POST）；`<input type=file>` 文件上传仍 400 `invalid_argument` 拒绝，无 multipart 实现。
4. **JS `input`/`change` 事件与键盘合成**：`fill`/`type`/状态恢复 `fill` 均不派发 DOM/JS `input` 或 `change` 事件；不模拟键盘按键流（`browser_press_key` 不上架）。
5. **图片与未支持 CSS 网络加载**：`<img>`、CSS `background-image`、`@import` 仍**不发网络加载请求**；不支持图片解码/像素绘制（外链 `<link rel=stylesheet>` 仅加载回环 CSS 文本本身，预算见上一阶段能力矩阵，且不保证完整 CSS3/现代选择器支持，也不评估 `media` 属性）。
6. **Cookie PSL 与安全属性边界**：Cookie 罐仍**不实现完整 Public Suffix List 列表**（仅保守启发式后缀拦截）；纯 HTTP 下 `Secure` cookie 不发送；状态导出首版**不导 Cookie、凭证或密码值**（`include_cookies:true` 直接 400），也不导出 `hidden`/`file`/checkbox/radio 值；密码字段恢复需外部后续正常 `navigate`+`fill` 或调用方显式 `fill`（导入不会替你恢复被跳过的密码）。
7. **状态导出的其他边界**：`export_session_state`/`import_session_state` **未上架 MCP**（仅池与 REST）；仅支持 `format_version=1`、单会话 `tabs<=16`、payload `<=1MiB`；不序列化 DOM 结构本身，因此目标页 DOM 结构漂移导致 selector 找不到时只能部分恢复（`skipped_fields`/`missing_selectors` 如实报告，不回滚已成功 tab）；不导出也不恢复 handoff 控制权、epoch、Cookie 罐或连接池内部状态。进程内状态本身仍是内存态，重启即失。
8. **WebDriver 语义子集限制**：`enabled` 不模拟祖先 `fieldset`/`optgroup` disabled 传播或表单 owner；`selected` 只反映 `<option>` DOM `selected` 属性存在性而非用户交互后的完整 live selectedness 状态机；`xpath` 等策略仍拒绝；元素截图只裁剪当前已渲染视口/全页可见交集（完全超视口元素报 400 `invalid_argument`，不做滚动后自动重截）。MCP `browser_screenshot` 的 `inputSchema` 未声明 `element_ref`；MCP `browser_events` 描述文案仍有旧 `>` 字样残留（运行时为 `>=`，见上一阶段能力矩阵说明）。
9. **软超时、多会话隔离与策略边界**：操作超时仍是**软 deadline、不硬强杀线程**；不可中断计算/阻塞 IO 自然结束前许可仍被占用。同会话互斥锁仍串行化同会话操作，跨会话不共享状态（Cookie/连接池跨 session 隔离，仅同 session 跨 tab 共享）；`tenant` 加权准入不是 OS CPU/内存硬隔离。无完整 PSL、无完整 SSRF/DNS rebinding 防护沙箱（仅 `LoopbackOnly` host 检查、DNS 后 loopback IP 复核与重定向逐跳复核）。
10. **OS 沙箱、持久化 WAL 与出关治理**：仍无真实 OS 沙箱（namespace/cgroup/seccomp/job-object）接入执行链路，无持久 WAL/崩溃恢复，无持久化审计证据（`NOT durable audit evidence`），不构成安全验收。`release_gate.py` 仍 **`rc=4`**（`BLOCKED`），`probe_release_readiness.py` 仍 **`rc=4`（`BLOCKED`）**；56 项计划群组测试仍 **`未执行`**，`verified_execution.json` 不存在；母 WBS **AC-00..AC-04**（含 AC-01..04）全部 `achieved=false`；`G-P19-1..4` 全部 `achieved=false`；官方红绿门禁计划保持 **98 项**，`run_all.sh`/`run_all.ps1` 保持 **27** 个离线校验器不变；SEC v1.0..v1.11 与历史能力矩阵未改；16 份 ADR 草案及路线预研文档均未签，`LICENSE`/`Cargo.toml`/`SBOM.json` 未改。
