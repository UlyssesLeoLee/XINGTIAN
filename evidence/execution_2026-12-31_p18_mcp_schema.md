# P18-03 MCP `outputSchema`、注解与分页游标拒绝执行证据

- 日期：2026-12-31
- 工作包：P18-03（计划 `docs/plans/Post_P16_Development_Plan_v1.0.md` §6.1 P18-03 行、§8.1、§9）
- 分支：`wp-p18-mcp-schema`（基线 dev `938f3e2`，已含 P17-02 的 31 个 MCP 工具）
- Worktree：`F:/XINGTIAN_wt/p18-mcp-schema`（全部读写与 git 操作均在本 worktree 完成；未修改 `F:/XINGTIAN` 主工作区）
- 构建环境：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-mcp-schema`（独立于任何其他 worktree/主会话）、`CARGO_BUILD_JOBS=6`、cargo 全部 `--offline`；纯 `std` + 项目自有 `crate::headless_json::JsonValue`（未新增任何 crate 依赖，未改 `Cargo.toml`/`Cargo.lock`）。

## 1. 协议与 `structuredContent` 实际形状核实

阅读 `mcp_catalog.rs`、`mcp_tools.rs`、`mcp_protocol.rs` 与 `headless_pool/ops_*.rs`、`session.rs`、`caps.rs` 核实：

- 双时代协议：经典握手时代（`2025-11-25` 及更早，含 `2024-11-05`）与无状态时代（`2026-07-28`，`server/discover`、`_meta` 版本、`resultType`/`ttlMs`/`cacheScope` 列表元数据）。`tools/list` 在 `mcp_protocol.rs` 的 `handle_json_rpc_message` 返回 `rpc_result`，`result` 含 `tools: [...]`、`resultType: "complete"`、`ttlMs: 3600000`、`cacheScope: "private"`，不返回 `nextCursor`。stdio（`run_stdio_server`）与 Streamable HTTP（`handle_mcp_http_post`）共用同一 `handle_json_rpc_message`。
- `call_tool_via_pool`（`mcp_tools.rs`）：将 `arguments` map 原样透传给 `pool.execute(op, &arg_obj)`（仅 `browser_wait_for` 有 `time`→`time_ms` 兼容转换），因此 `browser_events` 的 `wait_ms` **无需改 `mcp_tools.rs` 透传逻辑**。成功结果经 `format_tool_success_result` 包装：
  - 普通工具：池 op 返回的对象**原样放入 `structuredContent`**（不包 `result`/`data`；若返回值非对象才包 `{"value": val}`，但实测 31 个 op 的 `Ok` 返回全部已是 object）。`content` 为 `type:"text"` JSON 文本块（超长截断到 60000 字符预览，但 `structuredContent` 保留完整对象）。
  - `browser_screenshot`：池 op 原返回 `mime_type`/`data_base64`/`width`/`height`/`bytes`/`sha256`/`scroll_y`/`full_page`/`highlight_refs`/`ref_count`。`format_tool_success_result` 把 `data_base64` **剥离并放入 `content[0]` 的 image 块**（`type:"image"`, `mimeType:"image/png"`, `data: <base64>`），其余元数据加 `image_content_included: true` 放入 `structuredContent`。故 `data_base64` 在 `properties` 中声明为可选 `string`、**不放入 `required`**，`required` 只含 `structuredContent` 成功必有元数据字段。
- 错误路径：返回 `isError: true`、`structuredContent: {"error": {...}}`（MCP 规范允许错误结果不满足成功 `outputSchema` 或错误结果无结构化成功载荷），因此所有 `outputSchema.required` **仅列 `isError:false` 成功返回必有字段**，所有 `outputSchema.additionalProperties` 均为 `true`。

## 2. `outputSchema` 生成方式与 31 工具覆盖说明

- 在 `mcp_catalog.rs` 中由 `tool_definitions()` 遍历 31 个 `ToolSpec` 调 `make_tool`，`make_tool` 统一调用 `output_schema_for(spec.name)` 填充每个工具的 `outputSchema`（不再是无 `properties` 的空壳）。`tool_name_to_op` 的 31 个工具名与 `CANONICAL_OPS` 31 个池 op 经测试断言**集合双射相等**（`browser_evaluate` 等 6 个幻觉工具不在目录中）。
- 每个 `outputSchema` 均具：`type: "object"`、非空具体 `properties`（每个属性都有非空合法 `type` 与 `description`；嵌套数组声明 `items` schema，嵌套对象声明非空 `properties` 并保持 `additionalProperties: true`；可空字段如 `value`/`href`/`rect` 用 `type: ["...", "null"]` 或带类型数组表达，适配 `JsonValue::Null`）、非空 `required`（均为 `properties` 子集且成功必有）、`additionalProperties: true`。
- 多分支返回的关键处理（均对照池源码核实并由真实池调用测试覆盖）：
  - `browser_click` 有 ref/element_ref（含 `activated`/`result_kind`/`target`/`label`/`navigated`/`url`，href 分支另有 `href`）与坐标 xy（`clicked`/`hit`/`navigated`/`url`）分支，三者共有必有字段为 `navigated`+`url`，故 `required` 为 `["navigated","url"]`，其余字段列在 `properties` 中做可选类型约束。
  - `browser_extract` 五种 mode（`selector`/`links`/`headings`/`outline`/`text`）共同必有字段为 `mode`/`url`/`title`/`generation`；`items`/`links`/`headings`/`text`/`count`/`truncated` 按 mode 声明为可选属性并做类型匹配（测试对 5 种 mode 全量调用校验通过）。
  - `num_f64` 生成的浮点字段（如 `scroll_y`、`zoom`、`content_height`、resize 的 `width`/`height`）用 `"number"` 以同时接受整数字面量与小数；`num_u64` 计数/id 用 `"integer"`。
  - `form_result`（fill/type）的 `value` 可能为 `null`（不可取值控件）故声明 `["string","null"]`；`input_value` 的 `value` 声明 `"string"`。
  - `browser_events` 的 `outputSchema` 除当前 `session_id`/`count`/`events`/`next_seq`/`dropped_before_seq`/`in_memory_only` 外，还把 P18-05 将新增的 `next_cursor`(integer)、`has_more`(boolean) 作为**非 required 可选属性**预先声明（对当前基线无影响，合并 P18-05 后无需改本文件即可通过校验）。

## 3. 31 工具注解分类表（与池副作用交叉核对）

口径说明：
- `readOnlyHint=true`：不修改页面内容、DOM 值、tab/session 结构或控制权的只读工具（`browser_snapshot` 只更新服务端 ref 快照簿记、`browser_screenshot` 只在内存事件环追加一条事件日志，按目录既有 `read_only=true` 口径保持；`browser_wait_for` 纯轮询读取）。
- `destructiveHint=true`：销毁会话或标签页状态的工具（仅 `browser_session_close`、`browser_tab_close` 两个）。普通写交互（fill/navigate/click 等）为 `false`。
- `idempotentHint`：重复同一调用是否保证幂等。`browser_navigate` 为 **`false`**（每次导航产生历史/网络副作用）；`fill`（替换同值）、`resize`（设同尺寸）、`session_close`/`tab_close`（幂等销毁目标语义）、`reload`（同 URL 重载）等为 `true`；`type`（追加）、`click`、`scroll`（按 delta 累加）、`snapshot`（推进 ref generation 簿记）、`session_create`（每次新建）等为 `false`。`readOnlyHint=true` 与 `idempotentHint=false` 的组合（如 `snapshot`、`screenshot`）符合 MCP 规范（只读不等于可安全盲重试生成同一快照句柄）。
- `openWorldHint`：**`true` 当且仅当该工具可能触发真实出站 HTTP 抓取（访问外部服务器进程状态）**：`session_create`/`tab_new`（可选 `initial_url`/`url` 初始加载）、`navigate`/`navigate_back`/`navigate_forward`/`reload`（网络/历史加载）、`click`（链接激活触发 `agent_navigate` 抓取 href）、`batch`（子步骤可含 `navigate`/`reload`/`click`）共 8 个。`LoopbackOnly` 虽限制目标只能是回环主机（https 连接前拒绝），但回环 fixture/HTTP 服务器对本进程而言仍是外部世界状态，故标 `openWorldHint=true`（同步修正了 `browser_navigate` description 里旧的 `openWorldHint=false` 说明文字）。其余 23 个工具只操作本进程内存 DOM/布局/状态，`openWorldHint=false`。

完整表（与代码 `tool_definitions()` 和 `p18_mcp_schema_tests.rs` 的 `expected` 表三方完全一致）：

| # | 工具 | readOnlyHint | destructiveHint | idempotentHint | openWorldHint |
|---|---|---|---|---|---|
| 1 | `browser_session_create` | false | false | false | true |
| 2 | `browser_session_list` | true | false | true | false |
| 3 | `browser_session_info` | true | false | true | false |
| 4 | `browser_session_close` | false | true | true | false |
| 5 | `browser_tab_list` | true | false | true | false |
| 6 | `browser_tab_new` | false | false | false | true |
| 7 | `browser_tab_select` | false | false | true | false |
| 8 | `browser_tab_close` | false | true | true | false |
| 9 | `browser_navigate` | false | false | **false** | true |
| 10 | `browser_navigate_back` | false | false | false | true |
| 11 | `browser_navigate_forward` | false | false | false | true |
| 12 | `browser_reload` | false | false | true | true |
| 13 | `browser_snapshot` | true | false | false | false |
| 14 | `browser_click` | false | false | false | true |
| 15 | `browser_find_elements` | true | false | true | false |
| 16 | `browser_element_info` | true | false | true | false |
| 17 | `browser_links` | true | false | true | false |
| 18 | `browser_find` | true | false | true | false |
| 19 | `browser_scroll` | false | false | false | false |
| 20 | `browser_zoom` | false | false | false | false |
| 21 | `browser_resize` | false | false | true | false |
| 22 | `browser_extract` | true | false | true | false |
| 23 | `browser_screenshot` | true | false | false | false |
| 24 | `browser_wait_for` | true | false | true | false |
| 25 | `browser_batch` | false | false | false | true |
| 26 | `browser_events` | true | false | true | false |
| 27 | `browser_handoff` | false | false | false | false |
| 28 | `browser_capabilities` | true | false | true | false |
| 29 | `browser_fill` | false | false | true | false |
| 30 | `browser_type` | false | false | false | false |
| 31 | `browser_input_value` | true | false | true | false |

汇总：`readOnlyHint=true` 14 个（测试断言与预期集合精确相等）、`destructiveHint=true` 2 个、`idempotentHint=false` 13 个、`openWorldHint=true` 8 个。

## 4. `tools/list` 游标与 `browser_events.wait_ms` 约定

- `tools/list` 不分页（在 `mcp_protocol.rs` 模块文档、`tools/list` 分支注释与错误消息中注明：目录小，固定 31 个全量返回，`resultType: "complete"`，无 `nextCursor`）：
  - `params.cursor` 缺省、`params` 缺省、`cursor: null` 或 `cursor: ""`：正常返回全部 31 个工具。
  - `cursor` 为**非空字符串**（含 `"abc"`、`" "`）或任何非空/非 null 非字符串值（如数字 `42`、布尔 `false`）：返回 JSON-RPC error `code = -32602`（`Invalid params`），`message` 为 `"Invalid params: tools/list does not support non-empty pagination cursors because the 31-tool catalog is small and always returned in full (omit cursor or pass cursor='')"`，`data` 含 `{"parameter":"cursor","pagination_supported":false}`。
  - 其他未知 `params` 字段（如 `extra`/`unknown_param`/`other` 或 `_meta`）不受影响，正常返回全量列表。
- `browser_events.inputSchema.properties.wait_ms`（与并行包 P18-05 统一口径）：
  - Schema：`{"type":"integer","minimum":0,"maximum":30000,"default":0,"description":...}`；`wait_ms` **不在 `inputSchema.required` 中**（可选），`inputSchema.additionalProperties` 保持 `false`。
  - 固定语义写进 `description` 与本证据：**范围 `0..=30000` ms；默认 `0` 立即返回（兼容旧行为）；超出范围（`<0` 或 `>30000`）返回 HTTP 400 `invalid_argument`（MCP `isError:true`），不做静默 clamp**。池侧 `wait_ms` 实现归 P18-05（当前基线池忽略 `wait_ms` 未知参数，本包测试用 `wait_ms: 0` 与 `wait_ms: 5` 验证 MCP map 原样透传且声明 schema 合规）。

## 5. 变更文件清单与旧测试适配说明

变更文件（仅限授权范围）：
1. `apps/aiweb-console/src/mcp_catalog.rs`：31 工具具体 `outputSchema` 动态构建、注解 `open_world` 字段与 8 个开放网络工具标注、`browser_navigate` 描述同步修正、`browser_events` `inputSchema` 加 `wait_ms`。
2. `apps/aiweb-console/src/mcp_protocol.rs`：`tools/list` 非空游标 `-32602` 分支与文档说明；新增单测 `mcp_protocol::tests::tools_list_cursor_policy_rejects_nonempty_and_ignores_other_params`。
3. `apps/aiweb-console/tests/p18_mcp_schema_tests.rs`：新增，10 个集成测试。
4. `evidence/execution_2026-12-31_p18_mcp_schema.md`：本证据文件。

未改动 `mcp_tools.rs`（原样透传参数且 `structuredContent` 生成已满足契约，无需任何改动）、未修改任何旧测试断言（`mcp_tools.rs` 既有单测、`p15_mcp_tests.rs`、`p15_cross_integration_tests.rs`、`p16_http_keepalive_tests.rs`、`p17_form_api_tests.rs`、`p15/p16/p17_docs_contract_tests.rs` 均原样通过——grep 核实无 `tools/list` 全 JSON 精确相等或钉死 `outputSchema` 的断言）。未触碰 `Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json`/`SEC`/`test_registry.json`/`run_all*`/`run_red_green_gate.py`/`MANIFEST.sha256`/README/docs 契约测试/`pool.rs`/`ops_*.rs` 等池层文件。

## 6. 测试与验证结果

新增集成测试 `apps/aiweb-console/tests/p18_mcp_schema_tests.rs`（10 个，`#[test]`，无 `assert_eq!(x, true)`）：
1. `tools_list_31_tools_have_concrete_output_schemas_and_additional_properties`：31 工具、`outputSchema.type=="object"`、`properties` 非空、递归拒绝空 `{}` 占位、每个属性有非空合法 `type`、`additionalProperties==true`、`required` 非空且为属性子集、截图 `data_base64` 不在 `required`。
2. `mini_json_schema_validator_self_test_accepts_and_rejects`：测试内纯 Rust mini JSON Schema 校验器（支持 `type` 字符串/多类型数组、`required`、`properties`、`items`、`minimum`/`maximum`、`enum`、`anyOf`）正反样本自测（防校验器恒真摆设）。
3. `real_pool_session_tab_and_navigation_tools_match_output_schemas`：真实回环 HTTP fixture + 真实 `HeadlessPool` 经 MCP `tools/call` handler 调用会话/标签/导航类工具校验 `isError==false`、`structuredContent` 通过 schema（含关闭最后一个 tab 的替代 tab 分支与关闭 session 分支）。
4. `real_pool_observe_form_and_interaction_tools_match_output_schemas`：覆盖 `browser_snapshot`、`browser_click`（xy、`element_ref` 非链接、`ref` 链接三种模式）、`browser_fill`、`browser_type`、`browser_input_value`（含密码遮罩）、`browser_input_value`/`element_info`/`find_elements`/`links`/`find`/`extract`（全部 5 种 mode）/`scroll`/`zoom`/`resize`（改尺寸与查询两分支）/`wait_for`/`batch`/`events`（含 `wait_ms` 透传）/`capabilities`，并比对 `call_tool_via_pool` 与 MCP `tools/call` 的 `structuredContent` 完全一致。
   - 测试 3+4+5 合计在真实 `HeadlessPool` 上校验了**全部 31 个工具**的 `structuredContent` 均满足各自 `outputSchema`。
5. `screenshot_structured_content_has_no_required_base64_and_valid_image_block`：截图 `data_base64` 不在 `required` 且不在 `structuredContent`、`image_content_included==true`、image content block `mimeType=="image/png"` 且 base64 非空、`additionalProperties:true` 兼容未来字段。
6. `annotations_cross_checked_against_pool_side_effect_table`：31 工具四注解与分类表全量交叉相等、`readOnlyHint` 集合精确相等、`browser_navigate` `idempotentHint==false`、写操作 `readOnlyHint==false`。
7. `tools_list_cursor_rejection_in_process_and_streamable_http`：进程内 handler 与 `handle_mcp_http_post`（Streamable HTTP）各验证非空游标 `-32602`、空/缺省游标与无关未知参数正常返回 31 工具。
8. `tools_list_cursor_rejection_over_real_stdio_subprocess`：真实 `aiweb-mcp` 二进制 stdio 子进程验证 `cursor:"stdio-next-page"` 返回 `-32602`、`cursor:""` 返回 31 工具、stdin EOF 后正常退出码 0。
9. `browser_events_wait_ms_schema_declares_bounded_0_to_30000_integer`：`wait_ms` 类型/minimum=0/maximum=30000/default=0/可选及 description 400 `invalid_argument` 口径断言。
10. `browser_evaluate_absent_and_31_tools_biject_canonical_ops`：`browser_evaluate` 不在 31 工具中、31 工具与 31 个 `CANONICAL_OPS` 一一对应。

验证实测结果（最终代码状态）：
- `cargo test -p aiweb-console --all-targets --offline`：**rc=0，33 个测试目标全 ok，合计 426 passed / 0 failed**（基线 415 + 新增 11（lib 单测 +1、新集成文件 +10）= 426，无删改旧测试函数）。含 `p15_mcp_tests.rs`（4 passed）、`mcp_protocol`/`mcp_tools` 单测、MCP HTTP keep-alive、P17 表单 MCP/stdio 测试、全部 docs contract 测试。
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：**rc=0**。
- `cargo fmt --all -- --check`：**rc=0**。
- 27 个 `tests/scripts/validate_*.py`（与 `run_all.sh` 列表集合完全一致）：**全部 rc=0**。额外 `validate_sec_catalog_v19.py`/`v110`/`v111` 加 `--require-guards` 也全部 rc=0。
- 门禁预检（仅 `importlib.util.spec_from_file_location` 导入并调 `preflight_mutations(wt, m.MUTATIONS)`，**从未调用 `main()` 或 `sync_isolated_worktree`**）：98 条 `MUTATIONS` 返回 **0 错误**，独立复核 98 条 `fixed` 片段 LF 规范化后 `count==1` 全部成立。本包改动的 3 个 Rust 文件不在门禁 `fixed` 片段中。

## 7. 局部变异证伪记录（4/4 通过）

方法：自写 Python 脚本在本 worktree 内执行（不调用门禁 `main`/`sync_isolated_worktree`）。每次变异前核对原文件 bytes SHA-256 → 变异写入 → 运行 `cargo test -p aiweb-console --test p18_mcp_schema_tests --offline` → 确认红 `rc=101` 且分类为 `test_failed`（含 `test result: FAILED` 与 `panicked at`，且**不含** `error[E` 或 `error: could not compile`，排除编译/链接错误冒充红）→ `finally` 恢复原始 bytes 并核对 SHA-256 完全一致 → 复跑同目标确认绿 `rc=0`（10 passed）。

环境备注：本机后台主工作区官方门禁并行运行期间，Windows MSVC `link.exe` 偶发 `LNK1104`（并行链接/杀软实时扫描瞬时文件锁）。本地复跑参照门禁官方 `classify`/`run_test_classified` 的 `infra_error` 重试策略处理基础设施链接失败，任何 `LNK1104` 结果均归类为 `infra_error` 而非红，绝不计入变异证伪。下表 4 个变异的红与恢复绿**全部第 1 次尝试即出结果，无 infra 重试**：

| # | 变异内容 | 文件 | 红 rc / 分类 | 变红的守卫测试 | 原 SHA-256 = 恢复后 SHA-256 | 恢复后复跑 |
|---|---|---|---|---|---|---|
| 1 | `browser_screenshot` `outputSchema.required` 强加 `"data_base64"` | `mcp_catalog.rs` | 101 / `test_failed` | `screenshot_structured_content_has_no_required_base64_and_valid_image_block ... FAILED`（另 `tools_list_31_tools...` 也红） | `baea0ed54597807442ad3b7d05c81761dc68e17ad84c9d760c39e4275dc59649`（完全一致，bytes 相同） | `rc=0`，10 passed |
| 2 | `browser_navigate` `idempotentHint` 改 `false`→`true` | `mcp_catalog.rs` | 101 / `test_failed` | `annotations_cross_checked_against_pool_side_effect_table ... FAILED` | `baea0ed54597807442ad3b7d05c81761dc68e17ad84c9d760c39e4275dc59649`（一致） | `rc=0`，10 passed |
| 3 | `tools/list` 忽略非空游标（`let allowed = true;`） | `mcp_protocol.rs` | 101 / `test_failed` | `tools_list_cursor_rejection_in_process_and_streamable_http ... FAILED`（进程内+HTTP+stdio 游标测试均红） | `00c84872804092397de11e73acb100c87f0eae63a1ac70c070ad15fbc97a207d`（一致） | `rc=0`，10 passed |
| 4 | `browser_navigate` `outputSchema.properties` 退回空占位对象 | `mcp_catalog.rs` | 101 / `test_failed` | `tools_list_31_tools_have_concrete_output_schemas_and_additional_properties ... FAILED` | `baea0ed54597807442ad3b7d05c81761dc68e17ad84c9d760c39e4275dc59649`（一致） | `rc=0`，10 passed |

变异日志与字节备份保存在 worktree 外 `F:/XINGTIAN_wt/targets/p18-mcp-schema/logs/`（不进 git）。提交后未 push，未改 `MANIFEST.sha256`（留主会话统一校准）。
