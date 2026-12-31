# P16-02 HTTP/1.1 Keep-Alive 与零丢字节精确分帧执行证据

- 工作包：P16-02（HTTP/1.1 connection reuse / keep-alive with zero-byte-loss exact framing）
- 隔离 worktree：`F:/XINGTIAN_wt/p16-keepalive`
- 分支：`wp-p16-http-keepalive`（基线 `c0c4ec6` on `dev`，未自行 rebase/merge）
- Cargo target：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-keepalive`，所有构建/测试均带 `--offline -j 4`
- 诚实边界：loopback TCP 与进程内纯 `std` 测试证据；不是外部互联网安全验收、不是持久化审计证据。未新增任何第三方 crate，`Cargo.toml`/`Cargo.lock`/`LICENSE` 逐字节未改，`examples/p16_bench.rs` 未改，既有 P15 测试文件与 `headless_pool.rs`/`lib.rs` 均未修改。

## 1. 实现摘要与精确语义

### 1.1 非过量读取的精确请求分帧（`apps/aiweb-console/src/headless_http.rs`）

- 新增公开接口：
  - `try_read_http_request_buf<R: BufRead>(&mut R) -> Result<Option<HttpRequest>, PoolError>`（约 `:541`）：请求边界处的干净 EOF 返回 `Ok(None)`；半个请求头的 EOF 返回 `invalid_argument("unexpected EOF before end of HTTP headers")`。
  - `try_read_http_request_buf_versioned<R: BufRead>`（`:559`）：同上，并额外返回已校验的协议版本字符串（`HTTP/1.1` 或 `HTTP/1.0`），供 daemon 做版本感知的 keep-alive 判定。未给 `HttpRequest` 增加字段，因此 `p15_webdriver_tests.rs` / `p15_headless_api_tests.rs` 等处的结构体字面量无需改动。
  - `read_http_request_buf<R: BufRead>`（`:653`）：干净 EOF 映射为与旧实现一致的 `invalid_argument` 错误。
  - `read_http_request(&mut TcpStream)`（`:668`）：保留原签名与 10s 读/10s 写超时，内部用临时 `BufReader` 委托给 `read_http_request_buf`。
- 分帧实现要点：在 `reader.fill_buf()` 返回的切片上结合已累积头部字节做 `\r\n\r\n` / `\n\n` 搜索，但只对**确切的头部字节数**调用 `reader.consume(take_from_available)`，随后通过同一个持久 `BufRead` 的 `read_exact` 读取 `Content-Length` 字节 body。因此已经读进 `BufReader` 内部缓冲区的后续流水线请求字节留在 reader 内供下一次调用使用，绝不随局部 `buf` 丢弃。
- 保留全部安全护栏：请求行三要素、`HTTP/1.0`/`HTTP/1.1`、method token 白名单、path 百分号解码与控制字节拒绝、query 解码、header name 白名单与小写化、header value CR/LF 注入拒绝、拒绝多个 `Content-Length`、拒绝非 `identity` `Transfer-Encoding` 与 `TE + Content-Length` 同现（400 `invalid_argument`）、`Content-Length` 数字与 8 MiB 上限（413 `payload_too_large`）、64 KiB 头块上限（`payload_too_large`）、8192 字节请求行上限（`invalid_argument`）、header/body 超时映射为 `code="timeout"`、`http_status=408`、`retryable=true`。

### 1.2 Connection 头与 keep-alive 判定

- `HttpRequest::wants_keep_alive()` / `request_wants_keep_alive`：逗号分隔、大小写不敏感的 token 解析；出现 `close` 一律返回 false。
- `connection_should_keep_alive(version, headers)`（`headless_http.rs:195`）：`close` 优先否决；`HTTP/1.1` 默认 keep-alive；`HTTP/1.0` 必须显式带 `keep-alive` token 才复用。支持 `Connection: keep-alive, foo` 与 `Connection: Close` 等混合写法。
- `HttpResponse::set_connection_keep_alive` / `with_keep_alive`（`headless_http.rs:141`）：大小写不敏感地原位更新已有 `Connection` 项并去重（不会产生两个 `Connection` 头），缺失时新增；`Content-Length` 始终由 `to_http_bytes` 写出。`HttpResponse::json` 默认仍输出 `Connection: close`，既有纯单测保持不变；`png` 响应在 daemon 中被补上 `Connection` 头。

### 1.3 `aiweb-browserd` 持久连接循环（`src/bin/aiweb-browserd.rs:79`）

- 每个连接线程只创建一个 `BufReader<TcpStream>` 并循环处理请求：
  - HTTP/1.1 默认 keep-alive（除非 `Connection: close`）；HTTP/1.0 需显式 `Connection: keep-alive`。
  - 单连接最多 512 个请求；首请求读超时 10s，后续空闲 keep-alive 读超时 5s。
  - 5xx 响应不复用连接；已完整消费 body 的 4xx（404 路由、400 JSON 参数错误等）允许 keep-alive。
  - 请求边界干净 EOF（`Ok(None)`）静默关闭 socket，不写错误响应；空闲超时直接关闭。
  - 分帧/走私错误返回对应错误 JSON，并强制 `Connection: close` 后关闭 socket，绝不在已失步的字节流上继续读第三个请求。
- 保留 `127.0.0.1` 绑定与非 loopback `--host` 退出码 2、`AIWEB_BROWSERD_PORT`、`AIWEB_BROWSERD_INIT_URL`、64 并发连接上限与 503 `worker_unavailable` busy 响应（busy 响应仍 `Connection: close`）。模块文档已更新 keep-alive 边界说明，明确仍无 WebSocket、无 SSE push、无 HTTPS/TLS，session 仅驻留内存且非持久审计证据。

### 1.4 `aiweb-mcp --http` 显式 opt-in keep-alive（`mcp_protocol.rs` + `src/bin/aiweb-mcp.rs`）

- `mcp_protocol.rs` 新增：
  - `try_read_mcp_http_request_buffered<R: BufRead>`（`:755`）与 `read_mcp_http_request_buffered<R: BufRead>`（`:824`）。
  - 原 `read_mcp_http_request(&mut TcpStream) -> io::Result<HttpRequest>`（`:835`）签名不变，仍设 15s 读 / 10s 写超时并委托给 buffered reader（干净 EOF 仍为 `UnexpectedEof` `"EOF before complete HTTP headers"`）。
  - 头部与 JSON 相关 HTTP 解析统一抽取到私有 `parse_mcp_http_request_head`，完整保留原有全部规则：64 KiB 头块、8 MiB body、`HTTP/1.x` 版本检查、URL path/query 解码、拒绝折叠 header、拒绝重复 `Content-Length`、非数值 CL 拒绝、拒绝非 `identity` Transfer-Encoding、拒绝 `TE + Content-Length` 同现。未改动任何 JSON-RPC 方法处理、tool schema、capabilities 字符串或响应体形状。
- `serve_http_connection`（`aiweb-mcp.rs:141`）：
  - **Close-by-default（默认关闭）**：无 `Connection` 头的简单客户端请求完成后回 `Connection: close` 并关闭连接（与 P15 `raw_http_exchange` 用 `read_to_string` 等 EOF 完全兼容）。
  - **Opt-in keep-alive**：仅当请求 `Connection` 头含 `keep-alive` token 且不含 `close` token，且响应状态 `< 400`（含通知的 202 `Content-Length: 0`）时才保持连接并回 `Connection: keep-alive`；HTTP 分帧/解析错误回 400 + `Connection: close` 后关闭。空闲 keep-alive 超时为 10s（首请求 15s），单连接最多 512 请求。
  - Session 上下文：当请求显式携带 `mcp-session-id` 时仍查共享 `sessions` map（跨连接持久会话不变）；同一 keep-alive 连接上后续请求若省略 `mcp-session-id`，则沿用连接当前 `McpSessionContext`（`last_ctx`），因此 `initialize` 服务端签发的 session id 在后续 202 通知、`tools/list`、`tools/call` 响应中保持一致（200 响应继续输出 `Mcp-Session-Id`）；无 `mcp-session-id` 的新 `initialize` 仍开启新上下文并铸造新 session id。`sessions` 插入键保持 `requested_session.or_else(|| ctx.session_id.clone())`。
  - `_permit: ConnectionPermit` 仍在函数退出时由 `Drop` 递减 `active`，并发上限许可不泄漏。

## 2. 新增测试（`apps/aiweb-console/tests/p16_http_keepalive_tests.rs`，共 7 个）

| 测试函数 | 覆盖点 |
| --- | --- |
| `tiny_chunk_bufread_exact_framing_and_connection_helpers` | 自定义 `TinyChunkBufRead` 每次 `fill_buf` 仅暴露 1..=7 字节，连续解析 3 个请求（JSON 中文 body + GET + UTF-8 多字节与 emoji body）无丢字节；`Ok(None)` 干净 EOF、半头 EOF、请求行/头块超限错误码、MCP buffered reader 非过量读取、HTTP/1.0/1.1 keep-alive 与 `Connection` 去重规则 |
| `browserd_pipelined_three_requests_in_one_write` | 单次 `write_all` 写入 3 个请求到同一个 `aiweb-browserd` TCP 连接：前 2 个 200 + `Connection: keep-alive` 且 body 区分不同 session，第 3 个 `Connection: close` 回 `Connection: close` 后 EOF |
| `browserd_fifty_sequential_keepalive_requests_and_close_comparison` | 同一 TCP 连接连续 50 个 keep-alive 请求（info、`about:home` navigate、snapshot、2 次 PNG screenshot、404、400 非法 JSON），状态码/body/`Connection` 全部校验，第 51 个请求确认 socket 仍存活并干净关闭；另测 50 次 close 基线与同路由对比计时 |
| `browserd_honors_connection_close_variants_and_http10` | `Connection: close`、`Close`、`close, upgrade`、`keep-alive, CLOSE` 均回 close 并 EOF；HTTP/1.0 默认 close、`HTTP/1.0 + keep-alive` 可复用 |
| `browserd_smuggling_guard_on_persistent_connection_closes_after_400` | 同包发送正常请求 + `Content-Length`/`Transfer-Encoding` 冲突请求 + 尾随走私请求：第 1 个 200 keep-alive，第 2 个 400 `Connection: close`，随后立即 EOF 且无第三个响应 |
| `mcp_http_keepalive_opt_in_session_context_and_pipelining` | `aiweb-mcp --http` 单 socket 显式 `Connection: keep-alive` 完成 `initialize` 200 -> `notifications/initialized` 202 -> `tools/list` 200 -> `tools/call`(`browser_session_list`) 200；验证带与不带 `mcp-session-id` 请求头时 session 上下文均延续、`Mcp-Session-Id` 响应头一致；再验证单次写入 2 个流水线 JSON-RPC 请求按序返回 id=101/102；最后 `Connection: close` 关闭 |
| `mcp_http_default_close_without_connection_header_and_error_close` | 无 `Connection` 头的 initialize（200）与通知（202）均回 `Connection: close` 且 `read_to_string` 收到 EOF；keep-alive 请求后接走私分帧请求时先回 200 keep-alive、再回 400 close 并断开 |

## 3. 验证命令与结果

所有命令均在 `F:/XINGTIAN_wt/p16-keepalive` 执行，`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-keepalive`。

1. 格式检查：
   - 对 5 个自有改动/新增 Rust 文件执行 `rustfmt --check --edition 2021 ...`：`OWNED_RUSTFMT_RC=0`（rc=0）。
   - 说明：`cargo fmt --all -- --check` 会报告基线已存在的 `apps/aiweb-console/examples/p16_bench.rs` 格式差异（该文件在 `c0c4ec6` 即未按 rustfmt 排版）。由于任务明确要求 `p16_bench.rs` **do NOT edit**，已将其恢复为逐字节等于 HEAD（`git diff --exit-code apps/aiweb-console/examples/p16_bench.rs` rc=0），其余文件格式全部通过 rustfmt 检查。
2. Clippy：
   - `cargo clippy --workspace --all-targets --offline -j 4 -- -D warnings` -> **rc=0**（最终复跑亦 rc=0），覆盖 `p16_bench` example。
3. 全量测试：
   - `cargo test -p aiweb-console --all-targets --offline -j 4` 完整运行 2 次：
     - 第 1 次：26 个测试套件，**983 passed, 0 failed**（`TEST_RC=0`）。
     - 第 2 次：26 个测试套件，**983 passed, 0 failed**（所有 `test result: ok`）。
   - 新增 P16 测试：**7 passed, 0 failed**。
   - Socket 密集测试（`p15_headless_api_tests`、`p15_mcp_tests`、`p15_cross_integration_tests`、`p15_webdriver_tests`、`p16_http_keepalive_tests`）连续循环跑 3 次：全部 **0 failed**。
4. Gate preflight（只读）与清单检查：
   - `python -c "import importlib.util, pathlib; s=importlib.util.spec_from_file_location('g','tests/scripts/run_red_green_gate.py'); m=importlib.util.module_from_spec(s); s.loader.exec_module(m); errs=m.preflight_mutations(pathlib.Path('.'), m.MUTATIONS); print('PREFLIGHT_ERRORS', len(errs)); assert not errs"` -> 输出 `PREFLIGHT_ERRORS 0`，rc=0。
   - `git diff --exit-code Cargo.toml Cargo.lock LICENSE` -> rc=0。

## 4. 计时实测（debug 构建，loopback）

| 场景 | keep-alive | Connection: close / 新连接 | 备注 |
| --- | --- | --- | --- |
| 同一轻量 `GET /api/v1/sessions/{sid}` x50 | **4.85 ms**（首次测量）/ **8.53 ms**（最终复测），单 TCP 连接 | **22.68 ms** / **34.61 ms**，每次新建 TCP | 约 3.5x–4.7x 更快，50 个响应全部 200 |
| `examples/p16_bench` 内置 HTTP 对比 x100（`GET /api/v1/sessions`） | **14.5 ms** / **9.6 ms**，使用 **1** 个 TCP 连接，0 失败 | **75.2 ms** / **72.8 ms**，0 错误 | 基准程序原样未改 |
| 混合负载 50 请求（含 2 次 debug PNG 软栅格化编码、navigate、snapshot、404、400） | **2176.43 ms** | 50 次纯 session_info close 38.49 ms（非同质对比） | 单次 debug PNG 编码约 0.8–1.0s（实测 9 次 PNG 累计 7114 ms，占 7130 ms 总时长的绝大部分）；纯连接复用开销见上行同质对比 |

## 5. 本地变异证伪（4 个 guard，全部 red rc=101 -> 恢复逐字节一致 -> green rc=0）

变异脚本与备份位于仓库外的 `F:/XINGTIAN_wt/targets/p16-keepalive/`（未修改官方 gate 脚本）。每次变异前记录原文件 SHA-256，在 `finally` 中用内存原字节恢复并断言 SHA-256 完全一致（4 次 `restored_sha256_match = true`）。以下 red 均为断言/测试失败导致的 `test result: FAILED` 且 rc=101，无编译错误（`compile_failed=False`）。

### M1 — `Connection: close` 被忽略

- 文件：`apps/aiweb-console/src/headless_http.rs`
- 变异：`connection_should_keep_alive` 中 `if connection_header_has_token(headers, "close")` 改为 `if false && connection_header_has_token(headers, "close")`。
- 命令：`cargo test -p aiweb-console --test p16_http_keepalive_tests browserd_honors_connection_close_variants_and_http10 --offline -j 4 -- --nocapture`
- Red：rc=101，`test result: FAILED. 0 passed; 1 failed; ...`；`browserd_honors_connection_close_variants_and_http10` 在 `p16_http_keepalive_tests.rs:541` 断言失败（`Connection: close` 响应却带 `keep-alive`，read_to_end 未按预期关闭语义）。
- 恢复后 green：rc=0，`test result: ok. 1 passed; 0 failed`。

### M2 — `BufRead` 过量消费并丢弃后续流水线字节（模拟原始丢字节 bug）

- 文件：`apps/aiweb-console/src/headless_http.rs`
- 变异：将 `reader.consume(take_from_available);` 改为消费全部 `available.len()`（头部已精确追加到 `buf`，但超出头部的 body/后续请求字节被从 reader 消耗丢弃）。
- 命令：`cargo test -p aiweb-console --test p16_http_keepalive_tests browserd_pipelined_three_requests_in_one_write --offline -j 4 -- --nocapture`
- Red：rc=101，`test result: FAILED. 0 passed; 1 failed; ...`；`browserd_pipelined_three_requests_in_one_write` 失败（请求流被截断/失步，测试在 `read_line` 期望非空处 panic）。
- 恢复后 green：rc=0，`test result: ok. 1 passed; 0 failed`。

### M3 — 分帧错误后不发送 `Connection: close`

- 文件：`apps/aiweb-console/src/bin/aiweb-browserd.rs`
- 变异：错误分支 `HttpResponse::json(err.http_status, &body).with_keep_alive(false)` 改为 `.with_keep_alive(true)`。
- 命令：`cargo test -p aiweb-console --test p16_http_keepalive_tests browserd_smuggling_guard_on_persistent_connection_closes_after_400 --offline -j 4 -- --nocapture`
- Red：rc=101，`test result: FAILED. 0 passed; 1 failed; ...`；断言 `left: Some("keep-alive")` / `right: Some("close")`（`p16_http_keepalive_tests.rs:591`）。
- 恢复后 green：rc=0，`test result: ok. 1 passed; 0 failed`。

### M4 — MCP keep-alive 忽略 opt-in（即使客户端请求 keep-alive 也总是 close）

- 文件：`apps/aiweb-console/src/bin/aiweb-mcp.rs`
- 变异：`let keep_alive = wants_keep_alive && ...` 改为恒 `false`。
- 命令：`cargo test -p aiweb-console --test p16_http_keepalive_tests mcp_http_keepalive_opt_in_session_context_and_pipelining --offline -j 4 -- --nocapture`
- Red：rc=101，`test result: FAILED. 0 passed; 1 failed; ...`；断言 `left: Some("close")` / `right: Some("keep-alive")`（`p16_http_keepalive_tests.rs:628`）。
- 恢复后 green：rc=0，`test result: ok. 1 passed; 0 failed`。

## 6. 注意事项 / Caveats

- `cargo fmt --all -- --check` 在干净基线上就会因禁止编辑的 `examples/p16_bench.rs` 而返回非 0；本工作包保证所有自有文件 rustfmt 干净且 `p16_bench.rs` 逐字节未改。
- keep-alive 是逐响应控制的，不会在带 `Connection: close`、MCP 未显式 opt-in、达到每连接 512 请求上限、5xx 或分帧错误后继续复用 socket。
- 所有连接仍为纯 `std` 线程模型（`MAX_CONCURRENT_CONNECTIONS=64` / MCP 64），未引入线程池或异步运行时；空闲 keep-alive 连接在超时内会占用一个连接许可槽位，超时时自动释放并由 `Drop`/计数回收。
