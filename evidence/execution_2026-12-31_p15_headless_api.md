# P15 D1 执行证据：无头会话池、HTTP 解析/Origin 校验、PNG 编码与版本化 REST API

- 日期：2026-12-30 / 2026-12-31（执行跨越午夜；文件名按任务指定 `2026-12-31`）
- Worktree：`F:/XINGTIAN_wt/p15-api`，分支：`wp-p15-headless-api`，基点：`247e05c`
- 子代理：P15 D1（`headless_png.rs`、`headless_http.rs`、`headless_pool.rs`、`headless_api.rs`、`bin/aiweb-browserd.rs`、`tests/p15_headless_api_tests.rs`）

## 1. 治理与诚实边界（代码注释与本文件均声明）

- 引擎是**纯 Rust std 自研 HTML/CSS 子集 + 软件光栅器**（`aiweb-core`），**不是** Chromium/WebKit 兼容浏览器；**不支持 JavaScript、HTTPS/TLS、WebSocket**。`https://` 在建 socket 之前由 `HttpFetcher` 返回 `https_tls_unsupported_pure_std`，池映射为 `PoolError` code `https_unsupported`（HTTP 400，message 含 `https_tls_unsupported_pure_std`），绝不降级明文。
- 出站默认 `EgressPolicy::LoopbackOnly`（`HttpFetcher::default()`）：仅放行 `http://127.0.0.1`/`localhost`/`::1`、`file://` 与内部 `about:`。公网如 `http://example.com/` 返回 `egress_blocked_public_internet_disabled`（池 code `egress_blocked`，HTTP 403）。API **不提供**任何绕过出站策略的参数。
- 所有 session/tab/cookie/event 仅存于进程内存，重启即丢失（`in_memory_only: true`，`durable_audit_evidence: false`，NOT durable audit evidence）。**OS 沙箱 = false，安全验收 = false**。代码与文档中无 `"status": "achieved"` 或 `"headless_browser_implemented": true` 之类的状态声称（`tab_summary.status` 仅为页面 HTTP 整数状态码）。
- 无第三方依赖；`Cargo.lock` 保持恰 5 个 `[[package]]`、0 个 `source =`、版本均 `0.1.0`，未改动 `Cargo.toml`/`Cargo.lock`/`MANIFEST.sha256`。

## 2. 设计与实现要点

### `headless_png.rs`
- `base64_encode`：RFC 4648 标准字母表 + `=` padding、无换行；另提供 `pub fn base64_decode` 供 REST 原始 PNG 输出使用（也经过单测）。
- `sha256_hex_bytes`：纯 std FIPS 180-4 压缩函数（64 轮、标准初始状态与 K 常量、大端 bit-length 填充），输出 64 位小写 hex。
- `encode_bgra_png`：严格校验 `width>0, height>0` 与 `checked_mul` 长度 `== width*height*4`；BGRA -> RGBA（alpha 置 255），每行前置 filter byte `0`；zlib header `0x78 0x01`，DEFLATE stored（BTYPE=00）块每块最多 65535 字节、首字节 `BFINAL=1/0` 字节对齐，`LEN/NLEN` 小端互补，尾部 Adler32 大端；PNG 含 `IHDR`（bit depth 8、color type 6）+ `IDAT` + `IEND`，各 chunk CRC32（多项式 `0xEDB88320`）正确。测试内独立解码 stored 块（含跨 65535 字节的多块情形）核对像素与 Adler32/CRC。
- `draw_rect_outline`（粗 3px 等可指定）与 `fill_rect`：对 NaN/非有限值、负坐标、越界、过小 buffer 安全裁剪，绝不 panic。

### `headless_http.rs`
- `origin_is_allowed`：严格防 DNS rebinding。拒绝空串、任何空白/控制字符、`@`、`/`（含末尾 `/`）、`?`、`#`、`\`；仅接受 `http://`/`https://` 前缀，host 精确为 `127.0.0.1`、`localhost`（大小写不敏感）或括号 `[::1]`（拒绝裸 `::1` 与多重冒号）；端口可选，若给则必须纯数字 `1..=65535`。`bound_port` 仅作说明参数，不强制端口相等（允许本地不同回环端口页面调用），已在注释注明。
- `percent_decode`：`%XX` 解码字节后按 UTF-8 校验（`%FF`、孤立 `%`、`%GG` 返回 Err）；`plus_as_space=true` 时 `+` 转空格。`parse_query` 按 `&` 分段（跳过空段）、首个 `=` 切分、按 form 规则解码。
- `read_http_request`：读/写超时 10s；读取至 `\r\n\r\n`（兼容 `\n\n`），头部块上限 `MAX_HEADER_BLOCK_BYTES=65536`（超限 413 `payload_too_large`），请求行 >8192 拒绝 400；版本仅 `HTTP/1.1`/`HTTP/1.0`，方法转大写；path 以 `plus_as_space=false` 解码并拒绝解码后控制字符（防 CRLF 注入），query 走 `parse_query`；header 名转小写、值 trim。
- 反走私分帧：多个 `Content-Length` 拒绝 400；`Transfer-Encoding` 与 `Content-Length` 同时出现或非 `identity` 的 TE 一律 400 `invalid_argument`；`Content-Length` 必须纯数字且 `<= MAX_BODY_BYTES`（8 MiB，否则 413，无需等待 body 到达即拒绝）；已读预读字节精确截取并按 `read_exact` 补足，EOF -> 400 `invalid_argument`。

### `headless_pool.rs`
- 保留 actor 模型：`HeadlessPool`（Clone，持 `mpsc::Sender<PoolCommand>`）+ 专属 `worker_loop` 线程独占 `PoolState`；所有非 `Send` `BrowserSession` 只在该线程创建使用；外层保留 `catch_unwind` 包容（`internal_engine_panic` 500）；`execute` 超时 `COMMAND_TIMEOUT_SECS=30`；`not_implemented` 的默认 HTTP 状态改为 **501**。
- 会话/标签：`session_create` 未给 id 时铸造单调 `"s1"`, `"s2"`…（全局 `next_session_num`）；显式重复 id 返回 `session_already_exists` 409。`session_id` 缺省/空串自动创建 `"default"`（首次使用后创建；关闭后下次再自动创建）。`tab_id` 为池级单调 `u64`（从 1 起，跨 session 永不复用），兼容 JSON Number 或数字字符串。
- 初始 URL 在插入 map/vec 前先构造 `BrowserSession`（`with_fetcher` 或 `new`）成功再入池，失败不留半初始化 session（已测 `initial_url` 为公网/https 时 `session_list` 数量不变）。viewport 默认 1280x800，调用 `set_viewport_size` 并按内核夹紧规则 [120,4000]x[100,4000] 记录。
- 容量：`MAX_SESSIONS=64` 与 `MAX_TABS_PER_SESSION=16` 超限返回 `capacity_exceeded`（429）。关闭最后一个 tab 自动新建 `about:home` tab（新分配 `tab_id` 不复用），其余按 `min(idx, len-1)` 激活相邻 tab。`session_close` 返回 `{closed, removed_tabs}`。
- 写操作 `navigate/back/forward/reload/click` 统一先过 `ensure_agent_owner`（`owner_is_user()` 时返回 `control_owner_conflict` 409），使用内核 `agent_navigate`/`agent_activate_ref`（带当前 `epoch()`）；`back/forward` 无历史时返回 Ok 且 `changed:false`；`navigate` 支持 `action: "back"|"forward"|"reload"` 别名。`click` 三种定位互斥校验：`ref`（**不重拍快照**，先 `resolve_ref` 预检再 `agent_activate_ref`，StaleSnapshot -> `stale_snapshot` 409，按 URL 变化或 target 判定 `result_kind`）、`element_ref`（`e<gen>-<node_id>`，gen 不符 -> `stale_element_reference` 409，node 不存在 -> `no_such_element` 404，有 href 解析绝对 URL 导航、无 href 返回 `non_link_label` 与 label）、`x+y`（`activate_at`）。
- 只读操作（`snapshot/screenshot/links/find/extract/find_elements/element_info/events` 等）在用户持控期间依然可用，不被 owner 拦截。`snapshot` 返回 `refs`（含 rect/role/href）与 `text` 截断（默认 12000，上限 100000，`text_truncated`）。
- `screenshot`：`paint_to_bgra` 绘制视口或整页（`full_page` 高 = `content_height` 与 viewport 取大后夹在 `[1,8000]`，scroll 0）；超 `max_width`（默认 1600，夹紧 [64,4000]）做**纯像素最近邻下采样**、不改变会话状态；`highlight_refs=true` 先 `take_snapshot` 更新最新 `@N` refs，按 page-space rect 与缩放/scroll 换算画 3px 彩色描边（link/input/button/other 不同色）与左上角实心色块；返回 PNG `data_base64`、`width/height/bytes/sha256` 等。高亮与否 PNG SHA-256 实测不同。
- `selector_query`：纯 std 手写 tokenizer + compound 解析 + 祖先链匹配，前序遍历文档序去重收集，支持逗号组、`tag/*/#id/.class(多个)/[attr]/[attr="v"]/[attr='v']/[attr=v]`、后代空白与子代 `>`；括号/引号平衡检查；显式拒绝所有括号外 `:` 伪类/伪元素、`+`/`~` 兄弟组合符、空组/悬垂 `>`，返回 `Err`；`max_items=0` 返回空。`element_ref` 统一 `e<generation>-<node_id>`。
- `extract` 五种 mode（`selector/links/headings/outline/text`）、`links`（注意内核 `doc.links()` 元组实际顺序为 `(NodeId, raw_href, label)`，已核实源码并按 `text/href` 正确映射并解析绝对 URL）、`find`、`scroll`、`zoom`、`viewport`（两参都缺不改状态）、`wait`（50ms/100ms 步进轮询，超时返回 `Ok` 且 `satisfied:false`）。
- `batch`：先**整批预校验**（长度 1..=32，超限 `batch_limit_exceeded` 400；空批/非对象步/嵌套 `batch`/`args` 非对象一律 `invalid_argument`，保证后续步失败前不执行前面的步）；继承外层 `session_id` 与（同 session 条件下）外层 `tab_id`；逐步调用 `dispatch`，单步结果 `{index, op, ok, result|error}`，`stop_on_error`（默认 true）控制中断；整体返回 `Ok({completed, total, executed, stopped_on_error, results})`。
- `events`：每会话 `VecDeque` 上限 500 弹最旧，单调 `seq`（从 1 起），支持 `since_seq/limit`（默认 100，上限 500），返回 `next_seq`、`dropped_before_seq`、`in_memory_only: true`。
- `handoff`：`handoff`/`takeover`/`release` 幂等（已在目标 owner 态则 `changed=false` 不重复调内核）；空白 `reason` 替换为默认 `"ai_requested_handoff"`；无 `tab_id` 时作用于会话全部 tabs；返回活动 tab 的 `owner/control_label/epoch/changed` 及每 tab `tabs` 状态。

### `headless_api.rs`
- `/status`、`/session`、`/session/...` 直接委托 `crate::webdriver_compat::handle_webdriver_request(pool, req)`；`GET /healthz` 返回固定健康 JSON。
- `/api/v1` 下若请求带 `Origin` 且 `origin_is_allowed` 为 false 返回 403 `origin_forbidden`。
- 路由覆盖 `/sessions` CRUD、`/tabs` 列表/新建/`select`/`close`/`DELETE /tabs/{tab_id}`、`/sessions/{sid}/{op}` 嵌套路由与扁平 `/api/v1/{op}`；方法严格匹配（不匹配 405 `method_not_allowed`，未知路径 404 `not_found`）。成功包络 `200` 对象加 `"ok": true`（非对象包 `items`/`data`），失败 `{"ok": false, "error": err.to_json()}` 带 `err.http_status`。GET query 参数与 JSON body、path 参数合并（path 优先；pool 数值/bool 解析兼容字符串值）。
- `screenshot` 在 `format=png` 或 `Accept: image/png` 时把 `data_base64` 解码后直接 `HttpResponse::png(bytes)` 返回二进制 PNG。

### `src/bin/aiweb-browserd.rs`
- 默认 `127.0.0.1:8790`；`--port` 覆盖或环境变量 `AIWEB_BROWSERD_PORT`；`--help` 输出用法到 stdout 并退出 0；日志全走 stderr。
- 只绑定 `127.0.0.1`；传 `--host` 非 `127.0.0.1`（如 `0.0.0.0`、`192.168.1.20`、`::`）一律退出码 **2**。
- `TcpListener::incoming()` + 有界并发：同时连接数超过 64 直接写 503 关闭；每连接一个线程（`thread::Builder` 失败也回退计数并记录），`read_http_request` 失败返回对应 `PoolError` HTTP 响应不 panic；写响应后 `flush`，`Connection: close`。所有请求共享同一 `HeadlessPool` 克隆。
- 若 `AIWEB_BROWSERD_INIT_URL` 非空，启动时预创建 `"default"` 会话（失败仅 stderr 警告继续）。

## 3. 实测命令与结果（全部带独立 target 目录与 `--offline -j 2`）

环境变量：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-api`（所有 cargo 命令均设置）。

1. 格式化（仅自有 6 个 `.rs` 文件）：
   - `rustfmt --edition 2021 <6 owned files>`，随后 `rustfmt --edition 2021 --check <6 owned files>` -> **rc=0，clean**（未对任何他人文件执行格式化）。
2. Clippy：
   - `cargo clippy --offline -j 2 -p aiweb-console --lib --bins --tests -- -D warnings` -> **通过，0 warning**（含 `main.rs` 与所有既有回归测试 target）。耗时约 31s（含共享 package cache 锁等待）。
3. 测试：
   - `cargo test --offline -j 2 -p aiweb-console --lib --bins --tests` -> **全部通过，共 934 passed / 0 failed / 0 ignored**。
     - lib unit：16 passed（含新增 `headless_png` 4 个、`headless_http` 4 个、`headless_pool` 3 个 = 11 个新单测，另有基线 `headless_json` 5 个）。
     - `aiweb-browserd` bin unit：0；既有 `aiweb-console` `main.rs` unit：76 passed。
     - 新增集成 `tests/p15_headless_api_tests.rs`：**13 passed / 0 failed**，单独整套运行约 **3.5–4.5s**（最后一次完整套件显示 4.46s），内部自带纯 std `127.0.0.1:0` 本地 HTML 站点。
     - 其余 15 个既有 `tests/*.rs` 回归 target 全部通过（87+84+84+84+86+29+80+22+36+54+45+37+37+37+37 = 833 passed）。
   - 测试覆盖（任务第 2 条逐项落实）：session CRUD/容量（会话 64、单会话 tab 16）/`session_not_found`/`tab_not_found`；navigate->snapshot->click 跳转、非链接 label、旧 `@N` `stale_snapshot` 409；back/forward/reload 与 `changed:false`；`links/find/scroll/zoom/viewport/find_elements/element_info`（含 stale generation 409）/`extract` 5 mode；batch 正常/超 32/嵌套整批原子拒绝/`stop_on_error` 两态；screenshot PNG magic+IHDR 宽高+base64 解码+高亮前后 SHA-256 不同+`full_page` 下采样；handoff 持控期间写拒绝 `control_owner_conflict` 且只读允许、takeover/handoff/release 幂等与 epoch 递增；`selector_query` 组合器/属性/逗号去重/伪类拒绝；公网 `egress_blocked`（403、含 egress 字样）与 `https_tls_unsupported`；真实 socket 半包分段 POST body 按 Content-Length 完整读取、超大 CL 413 不读 body、TE+CL/多 CL/非 identity TE/非法版本/非法 UTF-8 path 400；`origin_is_allowed` 正反例；`handle_request` 直连与真实 socket 端到端（`%20` session_id 路径、GET query、`format=png` 与 `Accept: image/png` 原始 PNG、405/404、恶意 Origin 403、WebDriver 桩委托验证）；`aiweb-browserd` 二进制 `--help` rc=0、`--host` 非回环 rc=2、`--port 0` 实际启动查询 `/healthz` 200。
4. 守护进程手工冒烟（Python `http.client` + `subprocess`，端口 18791）：
   - `GET /healthz` -> `200 {"ok":true,"service":"aiweb-browserd","engine":"aiweb-core pure-std subset"}`
   - `POST /api/v1/sessions` -> `200 session_id="s1"`
   - `POST /api/v1/sessions/s1/navigate` (`url="about:home"`) -> `200`，HTTP status 字段 `200`，标题 `XINGTIAN 3D Browser — Native Core Home`
   - `GET /api/v1/sessions/s1/screenshot?format=png` -> `200`，`Content-Type: image/png`，**4,097,178 字节**，前 8 字节 PNG magic 校验 `True`（stored 未压缩块 PNG 体积较大属预期，可用 `max_width` 缩小）
   - `--host 0.0.0.0` 子进程退出码 **2**。

## 4. 本地红绿变异证伪（5 项核心守卫全部红绿成立 + 1 项纵深防御探针）

脚本：`F:/XINGTIAN_wt/d1_mutants.py`（单进程串行、每次变异只改自有文件单处、`try/finally` 以 `read_bytes`/`write_bytes` 恢复原始字节并校验逐字节一致，且红/绿两次都要求日志出现 `Compiling aiweb-console` 证明重新编译而非复用缓存二进制）；完整结果 JSON：`F:/XINGTIAN_wt/d1_mutants.json`（及单 mutant 完整日志 `F:/XINGTIAN_wt/d1_mut_results/final_*.json`）。每次测试命令：`cargo test --offline -j 2 -p aiweb-console --test p15_headless_api_tests <test_filter> -- --exact`（带 `CARGO_TARGET_DIR`）。

| 编号 | 守卫与变异点 | 测试过滤名 | 红 rc | 绿 rc | 红失败实证（断言失败而非编译错） |
|---|---|---|---|---|---|
| m1 | `element_info` generation 检查 `if gen != session.generation()` 失效 | `navigate_snapshot_click_stale_and_history` | 101 | 0 | 期望 `stale_element_reference` 实得 `no_such_element`（`left: "no_such_element"`, `right: "stale_element_reference"`） |
| m2b | `origin_is_allowed` host 精确回环钉扎弱化为子串 `host.contains("127.0.0.1")` | `http_reader_framing_percent_and_limits` | 101 | 0 | `origin_ok` 中 `localhost`/`[::1]` 被拒断言失败（放行逻辑被破坏） |
| m3 | `steps.len() > MAX_BATCH_STEPS` 改为 `> 1024` | `batch_limits_nesting_stop_on_error_and_events_cursor` | 101 | 0 | 33 步 batch 返回 Ok 导致 `unwrap_err` panic（`batch_limit_exceeded` 断言失败） |
| m4 | `ensure_agent_owner` 的 `owner_is_user()` 写拦截失效 | `handoff_owner_conflict_fencing_and_readonly_during_handoff` | 101 | 0 | 用户持控下 `click` 返回 `stale_snapshot` 而非 `control_owner_conflict`（`left: "stale_snapshot"`, `right: "control_owner_conflict"`） |
| m5 | `Combinator::Child` 分支改为沿祖先链后代匹配（`>` 退化为空白后代） | `selector_query_combinators_attributes_and_pseudo_rejection` | 101 | 0 | `#a > p.text` 命中数 `left: 2`, `right: 1` |

补充纵深防御观察（m2，分层防护实测）：单独把 `origin_is_allowed` 中 `rest.contains('@')` 置为不生效后，测试仍全绿（rc **0 -> 0**，两次均重编译，恢复字节一致）。原因是后续 `:` 切分 + 精确 host 相等判断仍然拒绝了 `127.0.0.1@evil.com` 与 `evil.com@127.0.0.1`（host 字符串含 `@` 不等于 `127.0.0.1`/`localhost`）。因此 `@` 显式拒绝是额外的冗余防线；真正承载回环防 rebinding 的精确 host 钉扎由 m2b 变异成功证伪（101 -> 0）。

注：m4 中 `navigate`/`agent_activate_ref` 除池守卫外还有内核 `agent_step` 保护，但 `back/forward/reload/xy-click` 没有内核 `agent_step`，故池层 `ensure_agent_owner` 守卫不可或缺；m4 红测在 `click` 分支提前因池守卫缺失先触到 ref 解析而报 `stale_snapshot`，同样被测试精确捕获。

## 5. 复现/启动示例

构建：
```bash
CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-api cargo build --offline -j 2 -p aiweb-console --bin aiweb-browserd
```
启动（仅回环）：
```bash
F:/XINGTIAN_wt/targets/p15-api/debug/aiweb-browserd.exe --port 8790
# 或 AIWEB_BROWSERD_PORT=8790 AIWEB_BROWSERD_INIT_URL=http://127.0.0.1:8080/ F:/XINGTIAN_wt/targets/p15-api/debug/aiweb-browserd.exe
```
调用示例（假设本地测试站点在 `http://127.0.0.1:8080/`）：
```bash
curl -s http://127.0.0.1:8790/healthz
curl -s http://127.0.0.1:8790/api/v1/capabilities
curl -s -X POST http://127.0.0.1:8790/api/v1/navigate -H 'Content-Type: application/json' -d '{"url":"http://127.0.0.1:8080/"}'
curl -s -X POST http://127.0.0.1:8790/api/v1/snapshot -H 'Content-Type: application/json' -d '{"scope":"viewport"}'
curl -s -X POST http://127.0.0.1:8790/api/v1/click -H 'Content-Type: application/json' -d '{"ref":"@1"}'
curl -s -X POST http://127.0.0.1:8790/api/v1/screenshot -H 'Content-Type: application/json' -H 'Accept: image/png' -d '{"highlight_refs":true}' --output shot.png
curl -s -X POST http://127.0.0.1:8790/api/v1/handoff -H 'Content-Type: application/json' -d '{"action":"handoff","reason":"human_review"}'
curl -s -X POST http://127.0.0.1:8790/api/v1/handoff -H 'Content-Type: application/json' -d '{"action":"release"}'
```

## 6. 已知边界与留给主会话跨层集成注意事项

- **模块桩委托**：本 worktree 中 `webdriver_compat.rs` 与 `mcp_*` 仍为骨架桩；`headless_api` 对 `/status`、`/session`、`/session/*` 直接透传 `handle_webdriver_request`（当前桩返回 `not_implemented` 501 载荷，D1 测试只断言被正确委托而不依赖 D3 行为）。跨模块合并后应由主会话运行 REST↔WebDriver↔MCP 端到端联调。
- **`doc.links()` 元组顺序**：内核返回 `(NodeId, raw_href, label)`（源码 `html.rs` 第 572–583 行），并非规格注释里口误的 `(NodeId, text, href)`；D2/D3 若直接读池 `links` 结果，池输出 JSON 字段统一为 `{node_id, text, href}`（`href` 已解析为绝对 URL），不会暴露顺序歧义。
- **历史栈含初始 `about:home`**：内核 `BrowserSession::navigate` 首次从 `about:home` 导航会把 `about:home` 压入 back stack，因此导航一次后连续 `back` 第二次会退到 `about:home` 才耗尽（`changed:false`）。池如实返回 `changed` 与 `can_go_back`。
- **PNG 体积**：DEFLATE stored 块不压缩像素，1280x800 RGBA PNG 约 4.1 MB（base64 约 5.4 MB），在 HTTP body 8 MiB 限制与守护进程 10s 写超时内正常返回；客户端可用 `max_width` 或视口高度缩小图幅。
- **`tab_summary` / `session_info` / `owner` 约定**：`owner` 与 `control_label` 均为 `"AGENT"`/`"USER"` 字符串；`element_ref` 形如 `e<generation>-<node_id>`；快照引用为 `@N`；`batch` 内单步失败包在 `results[i].error`（`err.to_json()`），外层 HTTP 仍为 200（除 batch 整体参数校验失败 400）。
