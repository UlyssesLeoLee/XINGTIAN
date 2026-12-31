# P15 MCP 协议层、工具目录与 `aiweb-mcp` 执行证据（D2）

- 分支：`wp-p15-mcp-server`（基点 `247e05c`，无 rebase / merge / push）
- Worktree：`F:/XINGTIAN_wt/p15-mcp`
- 日期：2026-12-31（按任务指定证据文件名）
- 依赖：零第三方 crate，未改 `Cargo.toml` / `Cargo.lock` / `src/lib.rs` / `MANIFEST.sha256` 及任何非本代理所有权文件。

## 1. 交付文件
1. `apps/aiweb-console/src/mcp_protocol.rs`：JSON-RPC 2.0 状态机、双时代兼容、`McpExecutor`（新增带默认实现的 `read_resource`/`get_prompt`）、Streamable HTTP POST/非 POST 守卫、自包含 HTTP 请求读取器、stdio 服务循环及单元测试。
2. `apps/aiweb-console/src/mcp_tools.rs`：固定顺序 28 工具目录（JSON Schema + 5 个 annotations + 根 object `outputSchema`）、resources/templates/prompts、`PoolMcpExecutor`、截图 image content 拆分、诚实的 `unsupported_tool_result` / `tool_not_found` / `isError:true` 错误封装及单元测试。
3. `apps/aiweb-console/src/bin/aiweb-mcp.rs`：Cargo 自动发现的二进制，默认 stdio，可选 `--http`/`--http-port`（默认 8788），仅允许回环 `--host`（非回环退出码 2），HTTP 会话映射、并发上限 64、503 降级、`AIWEB_MCP_INIT_URL` 非致命预导航。
4. `apps/aiweb-console/tests/p15_mcp_tests.rs`：真实 stdio 子进程测试（含通知 500ms 无响应超时断言、坏 JSON `-32700` 后存活、EOF 5s 内退出码 0 且 stdout 每行均为合法 JSON-RPC）、CLI 测试、真实 TCP 分段 HTTP 解析测试、真实 `--http` 子进程端到端 HTTP 测试。
5. 本证据文件。

## 2. 协议兼容设计
- **2025-11-25 及更早握手时代**：`initialize` 请求版本在 5 个 `SUPPORTED_PROTOCOL_VERSIONS` 内则原样协商，否则回退 `DEFAULT_PROTOCOL_VERSION = "2025-11-25"`；返回 `tools/resources/prompts` capabilities、`serverInfo`（`name="aiweb-native"`, `version="0.1.0"`, `title`）与诚实 `instructions`。`ping` 返回 `{}`。
- **2026-07-28 无状态核心**：`server/discover` 无需 initialize 即可调用，返回 `protocolVersion="2026-07-28"` 与 `supportedVersions`；直接 `tools/list` 在无握手新上下文中同样成功。所有列表响应附带 `resultType:"complete"`, `ttlMs:3600000`, `cacheScope:"private"`，支持 `_meta["io.modelcontextprotocol/protocolVersion"]`。
- **通知与批量**：无 `"id"` 或 `notifications/*` 一律返回 `None`；HTTP 通知返回 202 空体；stdio 不写任何响应行。非空混合 batch 只返回请求响应数组；全通知 batch HTTP 202 / stdio 无输出；空数组 batch 回 `-32600`。
- **错误分层**：`tools/call` 的参数缺 `name` 或非 object `arguments` 返回 `-32602`；业务/工具失败一律包装为 MCP `CallToolResult` `isError:true`（带 `code/message/retryable/hint`），绝不转成 JSON-RPC `error`。未知/未上架工具返回 `isError:true` 且文本含 `tool_not_found` 与工具数提示；8 个幻觉高发工具（`browser_evaluate`、`browser_fill`、`browser_type`、`browser_press_key`、`browser_select_option`、`browser_hover`、`browser_drag`、`browser_handle_dialog`）有专门诚实原因和替代建议，绝不出现在目录或 `tool_name_to_op` 中。
- **截图与 structuredContent**：`browser_screenshot` 的 `data_base64` 拆为 `{"type":"image","mimeType":"image/png","data":...}` 块与元数据 text 块；`structuredContent` 始终为 object 且不含大 base64（附 `image_content_included:true`）。普通文本 content 超过 60,000 字符时仅截断 text 预览，`structuredContent` 保留完整 object（非 object 池返回值包为 `{"value":...}`）。
- **Streamable HTTP 安全与守卫**：
  - 自实现 `mcp_origin_allowed`：仅允许 `http(s)://127.0.0.1[:port]`、`localhost[:port]`、`[::1][:port]`（port 纯数字 1..65535），拒绝 `@`、路径、query、fragment、空白；恶意 Origin 一律 **403**（GET/OPTIONS 同样先查 Origin），无 Origin 放行。不依赖 D1 桩 `origin_is_allowed`。
  - `Content-Type` 非 `application/json` -> **415**；`Accept` 不含 `application/json`、`*/*` 或 `text/event-stream` -> **406**。
  - `Mcp-Method` 头与单请求 body method 不一致 -> **400** `-32600`（message 含 `Mcp-Method header mismatch`）；`Mcp-Protocol-Version` 头不在支持列表 -> **400**。
  - 非法 UTF-8/JSON -> **400** `-32700`（id=null）。`initialize` 响应附 `Mcp-Protocol-Version` 与 `Mcp-Session-Id`（`<pid>-<counter>`），客户端回传 `mcp-session-id` 时原样回显并按头维护会话上下文（纯进程内，非鉴权声明）。
  - `GET`（不挂空 SSE）与 `OPTIONS`（不开放 CORS 预检）返回 **405** + `Allow: POST`；`DELETE` 返回 200 空体。
  - 自包含 `read_mcp_http_request`：15s 读 / 10s 写超时、头块 ≤64 KiB、Content-Length body ≤8 MiB、拒绝重复 CL、非 identity TE 与 CL+TE 同现、局部 percent/`+` 解码。
  - stdio 仅用 `eprintln!` 写启动日志到 stderr；stdout 只输出紧凑单行 JSON-RPC，逐行 flush，单行上限 16 MiB，EOF 干净退出 0。

## 3. 工具、资源与提示词目录摘要
- 固定 28 工具顺序：`browser_session_create`, `browser_session_list`, `browser_session_info`, `browser_session_close`, `browser_tab_list`, `browser_tab_new`, `browser_tab_select`, `browser_tab_close`, `browser_navigate`, `browser_navigate_back`, `browser_navigate_forward`, `browser_reload`, `browser_snapshot`, `browser_click`, `browser_find_elements`, `browser_element_info`, `browser_links`, `browser_find`, `browser_scroll`, `browser_zoom`, `browser_resize`, `browser_extract`, `browser_screenshot`, `browser_wait_for`, `browser_batch`, `browser_events`, `browser_handoff`, `browser_capabilities`。
- 每个工具 `inputSchema.type="object"`, `additionalProperties=false`；`required` 均存在于 `properties`；`outputSchema.type="object"`；`annotations` 五字段（`title` + 四个布尔 hint）齐全，`openWorldHint=false`（默认公网关闭 LoopbackOnly）。`browser_navigate` 描述明确 `url` 与 `action` 二选一。
- 资源：`aiweb://capabilities`（application/json）、`aiweb://sessions`（application/json）、`aiweb://boundary`（text/plain），模板 `aiweb://session/{session_id}/info`；`resources/read` 未知 URI 映射 `-32602`。
- 提示词：`browse_and_extract`（`url` 必填、`goal` 可选）、`ref_safe_browsing_workflow`、`human_handoff_workflow`，均写明 navigate→snapshot→`@N` click/extract、stale 重拍、无 JS/fill、LoopbackOnly、batch 与 handoff 边界。
- `browser_wait_for` 适配：有 `time`（秒）无 `time_ms` 时移除 `time` 并传 `time_ms = time * 1000`。

## 4. 执行的命令与测试数字
工作目录均为 `F:/XINGTIAN_wt/p15-mcp`，cargo 均带 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-mcp --offline -j 2`：

```text
rustfmt --edition 2021 apps/aiweb-console/src/mcp_protocol.rs apps/aiweb-console/src/mcp_tools.rs apps/aiweb-console/src/bin/aiweb-mcp.rs apps/aiweb-console/tests/p15_mcp_tests.rs
CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-mcp cargo clippy --offline -j 2 -p aiweb-console --lib --bin aiweb-mcp --test p15_mcp_tests -- -D warnings
  -> rc=0，0 warning
CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-mcp cargo test --offline -j 2 -p aiweb-console --lib --test p15_mcp_tests
  -> lib: 14 passed, 0 failed（新增 9 个 MCP 单测 + 既有 headless_json 5 个测试全绿）
  -> p15_mcp_tests: 4 passed, 0 failed（真实 stdio 子进程、CLI、真实 TCP HTTP reader、真实 HTTP 子进程）
CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-mcp cargo test --offline -j 2 -p aiweb-console --bin aiweb-mcp
  -> 0 tests, rc=0
```

合计目标测试套件 **18 passed / 18 total, 0 failed**（其中本代理新增测试 **13 个**）。

## 5. 本地变异证伪（5/5 红绿符合预期）
脚本：`F:/XINGTIAN_wt/d2_mutants.py`；结果 JSON：`F:/XINGTIAN_wt/d2_mutants.json`。每次以原始字节写入变异、在 `try/finally` 中恢复原始字节，随后立即复跑同一测试确认恢复为绿。每项均断言 `red_rc == 101`、输出含 `test result: FAILED`（测试断言失败而非编译失败）且恢复后 `rc == 0`。

| 变异 | 红 rc | 恢复后绿 rc | 通过 | 失败测试 |
|---|---:|---:|---|---|
| `origin_host_allowlist_disabled` | 101 | 0 | True | `test mcp_protocol::tests::http_origin_content_type_headers_batch_and_methods_guards ... FAILED` |
| `notification_emits_response` | 101 | 0 | True | `test real_stdio_subprocess_protocol_and_honesty_smoke ... FAILED` |
| `tool_error_turned_into_jsonrpc_error` | 101 | 0 | True | `test mcp_protocol::tests::tools_call_and_rpc_error_paths_keep_tool_errors_as_results ... FAILED` |
| `fake_browser_evaluate_advertised_in_mapping` | 101 | 0 | True | `test mcp_tools::tests::catalog_has_exact_28_tools_and_valid_schemas_annotations ... FAILED` |
| `initialize_echoes_unsupported_version` | 101 | 0 | True | `test mcp_protocol::tests::initialize_negotiation_notifications_ping_and_discover ... FAILED` |

## 6. 真实子进程冒烟输出（逐字）
### 6.1 stdio（一次输入 8 行：6 个正常请求 + 1 个通知 + 1 行坏 JSON，产生 7 个响应，`notifications/initialized` 无响应）
输入序列：`initialize(id=1)`、`notifications/initialized`（通知）、`server/discover(id=2)`、`browser_capabilities(id=4)`、`browser_evaluate(id=5)`、`browser_fill(id=6)`、`{not json`（坏 JSON）、`ping(id=7)`。

退出码：`0`；stderr（仅日志）：`aiweb-mcp: stdio JSON-RPC server ready (no banners on stdout)`

stdout 全部 7 行逐字如下（每行均通过严格 JSON 解析且 `jsonrpc=="2.0"`，无任何横幅/杂行）：

```json
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25","capabilities":{"tools":{"listChanged":false},"resources":{"subscribe":false,"listChanged":false},"prompts":{"listChanged":false}},"serverInfo":{"name":"aiweb-native","version":"0.1.0","title":"XINGTIAN AIWEB Native Engine MCP"},"instructions":"aiweb native pure-std HTML/CSS subset engine (not Chromium-compatible). Core loop: browser_navigate -> browser_snapshot (@N refs) -> browser_click(ref='@N') or browser_extract. Always snapshot before clicking and re-snapshot after navigation or DOM changes; stale @refs fail with stale_snapshot. Use element_ref ('e<gen>-<node_id>') when referring to element_info/find_elements output. Honesty boundary: no JavaScript (browser_evaluate is intentionally absent), no DOM input-value typing (browser_fill/browser_type absent), no https:// (refused before connect), no WebSocket; outbound HTTP is LoopbackOnly plus local file:// and about:. Cookies, sessions and events are process-memory only (lost on restart, NOT durable audit evidence). Use browser_batch (1..=32 non-nested steps) to reduce LLM round-trips, browser_handoff for in-process human control handoff (semantic model, not an OS lock), and browser_capabilities for exact capability flags. Tool failures return CallToolResult isError:true with code/message/hint."}}
{"jsonrpc":"2.0","id":2,"result":{"protocolVersion":"2026-07-28","supportedVersions":["2026-07-28","2025-11-25","2025-06-18","2025-03-26","2024-11-05"],"capabilities":{"tools":{"listChanged":false},"resources":{"subscribe":false,"listChanged":false},"prompts":{"listChanged":false}},"serverInfo":{"name":"aiweb-native","version":"0.1.0"},"instructions":"aiweb native pure-std HTML/CSS subset engine (not Chromium-compatible). Core loop: browser_navigate -> browser_snapshot (@N refs) -> browser_click(ref='@N') or browser_extract. Always snapshot before clicking and re-snapshot after navigation or DOM changes; stale @refs fail with stale_snapshot. Use element_ref ('e<gen>-<node_id>') when referring to element_info/find_elements output. Honesty boundary: no JavaScript (browser_evaluate is intentionally absent), no DOM input-value typing (browser_fill/browser_type absent), no https:// (refused before connect), no WebSocket; outbound HTTP is LoopbackOnly plus local file:// and about:. Cookies, sessions and events are process-memory only (lost on restart, NOT durable audit evidence). Use browser_batch (1..=32 non-nested steps) to reduce LLM round-trips, browser_handoff for in-process human control handoff (semantic model, not an OS lock), and browser_capabilities for exact capability flags. Tool failures return CallToolResult isError:true with code/message/hint.","resultType":"complete"}}
{"jsonrpc":"2.0","id":4,"result":{"content":[{"type":"text","text":"{\"engine\":\"aiweb-core native HTML/CSS subset\",\"headless_mode\":true,\"pure_std_rust\":true,\"javascript_supported\":false,\"https_tls_supported\":false,\"websocket_supported\":false,\"css_grid_flexbox_spec_layout\":false,\"chromium_compatible\":false,\"egress_policy\":\"loopback_http_plus_file_and_about\",\"network_persistence\":\"in_memory_only_restart_lost\",\"durable_audit_evidence\":false,\"security_acceptance\":false,\"supported_protocol_versions\":[\"2026-07-28\",\"2025-11-25\",\"2025-06-18\",\"2025-03-26\",\"2024-11-05\"],\"limits\":{\"max_sessions\":64,\"max_tabs_per_session\":16,\"max_batch_steps\":32,\"max_events_per_session\":500,\"command_timeout_secs\":30},\"element_ref_format\":\"e<generation>-<node_id>\",\"snapshot_ref_format\":\"@N (generation-checked)\",\"unsupported_tools\":[{\"name\":\"browser_evaluate\",\"reason\":\"No JavaScript engine in native core.\"},{\"name\":\"browser_fill\",\"reason\":\"DOM has no writable input value model; form typing is not emulated.\"},{\"name\":\"browser_type\",\"reason\":\"DOM has no writable input value model; keyboard typing is not emulated.\"}],\"selector_subset\":\"tag, *, #id, .class, [attr], [attr='v'], compound, descendant ' ', child '>', comma groups; unsupported pseudo-selectors rejected explicitly\",\"operations\":[\"capabilities\",\"session_create\",\"session_list\",\"session_info\",\"session_close\",\"tab_list\",\"tab_new\",\"tab_select\",\"tab_close\",\"navigate\",\"back\",\"forward\",\"reload\",\"snapshot\",\"screenshot\",\"click\",\"find_elements\",\"element_info\",\"links\",\"find\",\"scroll\",\"zoom\",\"viewport\",\"extract\",\"wait\",\"batch\",\"events\",\"handoff\"]}"}],"structuredContent":{"engine":"aiweb-core native HTML/CSS subset","headless_mode":true,"pure_std_rust":true,"javascript_supported":false,"https_tls_supported":false,"websocket_supported":false,"css_grid_flexbox_spec_layout":false,"chromium_compatible":false,"egress_policy":"loopback_http_plus_file_and_about","network_persistence":"in_memory_only_restart_lost","durable_audit_evidence":false,"security_acceptance":false,"supported_protocol_versions":["2026-07-28","2025-11-25","2025-06-18","2025-03-26","2024-11-05"],"limits":{"max_sessions":64,"max_tabs_per_session":16,"max_batch_steps":32,"max_events_per_session":500,"command_timeout_secs":30},"element_ref_format":"e<generation>-<node_id>","snapshot_ref_format":"@N (generation-checked)","unsupported_tools":[{"name":"browser_evaluate","reason":"No JavaScript engine in native core."},{"name":"browser_fill","reason":"DOM has no writable input value model; form typing is not emulated."},{"name":"browser_type","reason":"DOM has no writable input value model; keyboard typing is not emulated."}],"selector_subset":"tag, *, #id, .class, [attr], [attr='v'], compound, descendant ' ', child '>', comma groups; unsupported pseudo-selectors rejected explicitly","operations":["capabilities","session_create","session_list","session_info","session_close","tab_list","tab_new","tab_select","tab_close","navigate","back","forward","reload","snapshot","screenshot","click","find_elements","element_info","links","find","scroll","zoom","viewport","extract","wait","batch","events","handoff"]},"isError":false}}
{"jsonrpc":"2.0","id":5,"result":{"content":[{"type":"text","text":"{\"code\":\"unsupported_operation\",\"message\":\"Engine has no JavaScript engine; browser_evaluate is intentionally not exposed and never executes scripts.\",\"retryable\":false,\"http_status\":501,\"hint\":\"Use browser_extract, browser_snapshot, browser_links or browser_find_elements to read page state without JS.\"}"}],"structuredContent":{"error":{"code":"unsupported_operation","message":"Engine has no JavaScript engine; browser_evaluate is intentionally not exposed and never executes scripts.","retryable":false,"http_status":501,"hint":"Use browser_extract, browser_snapshot, browser_links or browser_find_elements to read page state without JS."}},"isError":true}}
{"jsonrpc":"2.0","id":6,"result":{"content":[{"type":"text","text":"{\"code\":\"unsupported_operation\",\"message\":\"DOM has no writable input value model; browser_fill cannot set form field values and is not exposed.\",\"retryable\":false,\"http_status\":501,\"hint\":\"Extract or inspect the form with browser_extract/browser_snapshot; if human input is required, use browser_handoff.\"}"}],"structuredContent":{"error":{"code":"unsupported_operation","message":"DOM has no writable input value model; browser_fill cannot set form field values and is not exposed.","retryable":false,"http_status":501,"hint":"Extract or inspect the form with browser_extract/browser_snapshot; if human input is required, use browser_handoff."}},"isError":true}}
{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}
{"jsonrpc":"2.0","id":7,"result":{}}
```

### 6.2 Streamable HTTP（`aiweb-mcp --http --http-port 0` 真实子进程）
- stderr 监听日志：`aiweb-mcp Streamable HTTP listening on http://127.0.0.1:51129/mcp`
- POST `initialize`：`HTTP/1.1 200 OK`
- POST `notifications/initialized`：`HTTP/1.1 202 Accepted`
- POST 带 `Origin: http://evil.example`：`HTTP/1.1 403 Forbidden`
- GET `/mcp`：`HTTP/1.1 405 Method Not Allowed`

## 7. 启动与客户端配置示例
### stdio（推荐，Claude Desktop / WorkBuddy）
构建：`cargo build --release --offline -p aiweb-console --bin aiweb-mcp`（或调试构建 target 下的 `aiweb-mcp.exe`）。

```json
{
  "mcpServers": {
    "aiweb": {
      "command": "F:/path/to/aiweb-mcp.exe"
    }
  }
}
```

### Streamable HTTP（回环）
启动：`aiweb-mcp --http`（监听 `http://127.0.0.1:8788/mcp`；亦接受 `/` 等任意路径 POST）。客户端配置：

```json
{
  "mcpServers": {
    "aiweb": {
      "type": "http",
      "url": "http://127.0.0.1:8788/mcp"
    }
  }
}
```

## 8. 已知边界与合并 D1 后需补测的真实链路
- 本分支 `HeadlessPool::execute` 除 `capabilities` 外仍是 `not_implemented` 骨架：本分支已验证 `browser_capabilities` 真实池成功，以及其余工具真实池返回 `isError:true` 且 `structuredContent.error.code="not_implemented"` 的合法 MCP 错误结构。
- 合并 D1 后必须补测：
  1. 真实 `session_create/list/info/close` 与 `tab_*` 全链路；`aiweb://sessions` 与 `aiweb://session/<id>/info` 当前因池桩错误经 `resources/read` 映射为 `-32603`（非 `not_implemented` 内部错误语义），D1 就绪后应变为 200/`contents`。
  2. 真实 `navigate(url)` 与 `navigate(action=back|forward|reload)`、https 建 socket 前拒绝、公网 egress 拒绝及 `@N` stale_snapshot 自愈。
  3. `call_tool_via_pool` 中 `browser_wait_for` 的 `time`→`time_ms` 转换参数被真实池接受（本分支单测覆盖格式化与分发框架，池参数断言需 D1）。
  4. 真实 `screenshot` 返回 `data_base64` 的端到端图像块与 outputSchema 校验（格式化函数已单测覆盖）；`batch` 32 步/禁嵌套、`handoff` epoch fencing 和 events 内存边界。
  5. 非 Chromium 兼容、无 JS/无 TLS、内存态非持久审计、非 OS 沙箱/安全验收的诚实声明不得被后续合并弱化。
