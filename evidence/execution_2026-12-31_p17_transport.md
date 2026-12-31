# P17-01 执行证据：上游会话传输层（Cookie 罐 + keep-alive 池）与 `activate` 修复

- 分支：`wp-p17-transport`
- worktree：`F:/XINGTIAN_wt/p17-transport`（基线 `dev` `054a4b9`）
- 独立 target：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p17-transport`（worktree 外独立目录）
- 范围：`P17-01`（`docs/plans/Post_P16_Development_Plan_v1.0.md` §5.1、§8.1、§9）。全程未改 `Cargo.toml`、`Cargo.lock`、`LICENSE`、`SBOM.json`、`MANIFEST.sha256`、`test_registry.json`、SEC 文件、`run_all.*`、`run_red_green_gate.py` 及 `tests/results/red_green_matrix.json`；未 push；主工作区 `F:/XINGTIAN` 未修改。

## 1. 实现摘要与所有权边界

1. **新增 `crates/aiweb-core/src/cookie_jar.rs`**（纯 `std` RFC 6265 有界子集）：
   - host-only（无 `Domain` 属性）仅精确匹配 origin host（大小写不敏感、尾点规范化）；`Domain` cookie 用点边界匹配（`host == domain` 或 host 后缀以 `.domain` 结尾），`notexample.com` / `evilnotexample.com` 不匹配 `example.com`；`Domain` 属性若与设置方 origin host 不做 domain-match 则直接拒绝设置。
   - **明确不实现 Public Suffix List（PSL）**：模块文档与代码注释明确写出，并采用保守启发式缓解（非 PSL 替代）——拒绝少于 2 个 label 的 `Domain`（如 `.com`）以及一小段静态常见多级公共后缀黑名单（`co.uk`、`com.cn` 等）。未列入的小众公共后缀仍不在防护范围内。
   - path 边界遵循 RFC 6265 §5.1.4：`Path=/foo` 匹配 `/foo`、`/foo/bar`、`/foo/`，不匹配 `/foobar`；缺省 `Path` 取请求路径目录（`/a/b/set` → `/a/b`）。
   - `Secure` cookie 存入内存 jar，但仅当 `is_secure_transport == true` 时匹配；本引擎 `HttpFetcher` 为纯 `std` 明文 HTTP（HTTPS 在建 socket 前拒绝），故 `Secure` cookie 会被存储但**永不在明文 HTTP 上发送**。
   - `Max-Age` 有效整数时优先于 `Expires`；`Max-Age <= 0` 或 `Expires <= now` 立即过期并剔除同名/同域/同路径旧 cookie；`Expires` 支持常见 HTTP-date（含 `06-Nov-1994 ...` 变体）。
   - 内存上限：name ≤256B、value ≤4096B（拒绝控制字符、分号、引号等非法字符）、每 `domain` 上限 50 条（最旧先淘汰）、全局上限 1500 条（最旧先淘汰）。
   - 提供 `lock_cookie_jar(&Mutex<CookieJar>) -> MutexGuard` 以 `unwrap_or_else(|e| e.into_inner())` 做中毒恢复不 panic；`HttpFetcher` 内部全部使用 `lock_cookie_jar`。
2. **`HttpFetcher`（`crates/aiweb-core/src/http_client.rs`）**：
   - 内部持有 `Arc<Mutex<CookieJar>>` 与 `Arc<ConnectionPool>`；手动实现 `Clone`（共享这两个 `Arc`、复制公开配置字段），并提供 `with_shared_cookie_jar`、`with_shared_context`、`cookie_jar`、`share_session_transport`、`pooled_idle_connections`。
   - **会话级共享方式（`browser.rs` 零改动）**：`SessionEntry` 持有 `transport: HttpFetcher`（`pool.rs` 每会话创建一个 `HttpFetcher::default()`）；`util::make_browser_session` 增加 `transport: &HttpFetcher` 参数，统一用 `BrowserSession::with_fetcher(..., Box::new(transport.clone()), target)`（无 initial_url 时 target 为 `about:home`，内建页不经 fetcher）；`op_tab_new` 与 `op_tab_close` 最后一张 tab 的替换 tab 都传 `&entry.transport`。因此同一 session 的所有 tab（含关闭末 tab 后的替代 tab）共享 Cookie 罐与空闲连接池，不同 session 使用各自 `HttpFetcher::default()`，Cookie 与空闲 socket 完全隔离。`browser.rs` 保持 0 diff。
   - 按 origin（`scheme:host:port`）连接池：每 origin 空闲上限 `max_idle_per_origin`（默认 8，另有全局总空闲上限 64），`pool_idle_timeout_ms` 默认 30000ms；请求头改为 `Connection: keep-alive`。
   - 响应 `Connection` token 按逗号拆分、trim、大小写不敏感匹配 `close`/`keep-alive`；带 `close` token 或 HTTP/1.0 无 keep-alive、或 EOF 分帧（无 CL 且非 chunked）、或 body 未完整读完、或 `BufReader` 内还有未消费字节、或超出总 deadline 的 socket **不入池**。
   - 陈旧池连接重试：仅当该连接来自池中（`reused`）且失败前**未收到任何响应字节**（以 `CountingStream` 精确计数 socket 读字节，含写请求失败但未见响应字节）时，在新鲜 TCP 连接上重试最多 **1 次**（`MAX_STALE_RETRIES = 1`）；已收到部分响应字节后出错绝不重试；新鲜连接失败也不重试。
   - 分帧加固：出现 >1 个 `Content-Length` 头（无论数值是否相同，安全口径从严）或任一 CL 值含逗号均拒绝 `invalid_http_response: multiple or comma-separated Content-Length values`；`Transfer-Encoding` 与 `Content-Length` 同时出现直接拒绝 `invalid_http_response: both Transfer-Encoding and Content-Length present`（绝不 TE 优先或 CL 优先）；204/304 按无 body 处理。
   - 总 wall-clock deadline：`fetch` 开始时建立 `deadline = now + timeout_ms`（跨连接+重定向+读取共享总预算），每次读循环按剩余预算刷新 socket read timeout 并检查累计 deadline，防 slow-drip 逐字节拖长（实测 25ms/字节慢滴在 `timeout_ms=150` 时 <800ms 报错）。
   - 重定向逐跳执行 `LoopbackOnly`（`check_policy`）与 `https_tls_unsupported_pure_std` 拒绝；Cookie 每跳按当前 hop 的 host/path 从共享 jar 匹配，跨 host 重定向不泄漏 host-only cookie。
   - 保留既有错误串与全部 6 处门禁 `fixed` 片段（`https_tls_unsupported_pure_std` 仍在 socket 前拒绝、`egress_blocked_public_internet_disabled`、含 `egress_blocked` 子串、`too_many_redirects: exceeded max_redirects {n}` 等）。
3. **`op_tab_new` `activate` 修复**：
   - 核实 `webdriver_compat.rs::new_window` 已将 `activate`（缺省 `true`）写入 `tab_new` args；本分支在 `op_tab_new` 用 `opt_bool(args, "activate")?.unwrap_or(true)` 消费（非布尔值返回 `invalid_argument` 且不改 tab 列表），仅当 `activate == true` 时更新 `entry.active_tab = new_idx`，返回新 tab 自身的 summary（其 `active` 字段为 `entry.active_tab == new_idx`）。`activate:false` 保持原 active tab 不变，`activate` 缺省/true 保持原激活新 tab 行为。

### `p16_parallel_pool_tests.rs` 改动说明（Cookie 相关）
- Cookie 测试段（原 :320-413）：测试改名为 `parallel_four_sessions_and_session_cookie_sharing`，末段断言从“新 tab 拥有独立 jar 无 cookie”更新为“同 session 新 tab 共享 session cookie（含 `sid=secret0`）且不泄漏其他 session 的 cookie”；跨 session 0 泄漏断言保持原样。未触碰 `:747` 附近计数段。
- 额外 1 行 Cookie fixture 调整（`handle_fixture_conn` :122）：`Set-Cookie: sid={val}\r\n` → `Set-Cookie: sid={val}; Path=/\r\n`。原因：RFC 6265 缺省 `Path` 在 `/cookie/set/secret0` 上为目录 `/cookie/set`，旧断言访问 `/cookie/echo` 在合规 path 匹配下不会携带该 cookie（原实现忽略 path 才通过）；为在既有 `/cookie/echo` 端点上测试会话级 Cookie 共享与跨 session 隔离，给 fixture 的 Set-Cookie 明确加 `Path=/`。与 P17-02 改动的 `:747` 段零重叠。

## 2. 测试与质量门实测

环境变量：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p17-transport`，全部 cargo 命令 `--offline`（变异/门禁 cargo 调用另加 `CARGO_NET_OFFLINE=true`）。Windows 下偶发 MSVC `LNK1104`（exe 文件被外部短暂占用）仅对含 `LNK1104` 的链接失败做间隔重跑，不对测试断言失败重跑。

### 新增测试数量
- `crates/aiweb-core/tests/p17_http_transport_tests.rs`：**24** 个集成测试。
- `apps/aiweb-console/tests/p17_pool_transport_tests.rs`：**13** 个集成测试（含真实 `HeadlessPool` 的 WebDriver `/window/new` `activate:false`/缺省/`activate:true` 端到端测试与参数转发测试）。
- 核心/池新增集成测试合计 **37 个**（≥24 要求）；另 `cookie_jar.rs` 内有 2 个单元测试。
- 同时 `p15_webdriver_tests.rs` 12/12 通过（未改该文件）、`p16_parallel_pool_tests.rs` 11/11 通过、`p15_docs_contract_tests.rs` 与 `p16_docs_contract_tests.rs` 原样全绿（无需改治理断言）。

### 包级测试与静态检查
- `cargo test -p aiweb-core --all-targets --offline`：rc=0，38 个测试目标结果合计 **600 passed, 0 failed**（含 2 个 ignored 的历史项，汇总行 0 failed）。
- `cargo test -p aiweb-console --all-targets --offline`：rc=0，29 个测试目标结果合计 **365 passed, 0 failed**。
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：rc=0。
- `cargo fmt --all -- --check`：rc=0（对改动 `.rs` 文件另用 `rustfmt --edition 2021` 格式化；无 `assert_eq!(x, true)` 写法）。

### 20 次同 origin 连续 GET 服务端 accept 实测
- 核心 `keep_alive_twenty_consecutive_gets_accept_at_most_three -- --exact --nocapture`：服务端观测 TCP accept = **1**（断言 ≤3，20 个请求全部收到且无重复，`requests.len() == 20`），输出 `P17_20_GET_ACCEPTS=1`。
- 池 `pool_twenty_navigations_reuse_tcp_connections -- --exact --nocapture`：20 次 `navigate` 服务端观测 TCP accept = **1**，输出 `P17_POOL_20_GET_ACCEPTS=1`。

### 官方门禁 `http_client.rs` 核查与实跑
- `http_client.rs` 在 `MUTATIONS` 中共 **6** 条（1-based 序号 #62、#63、#83、#84、#85、#86），每条 `fixed` 在 LF 规范化文件中 `count == 1`。
- 用 `importlib.util` 导入 `tests/scripts/run_red_green_gate.py`：
  - `preflight_mutations(Path(worktree), MUTATIONS)` 对全部 **98** 条返回 **0 错误**（`len(MUTATIONS) == 98`）。
  - 覆写模块 `WT` 指向本 worktree、`ENV` 指向独立 target 后调用官方 `run_one_mutation` 实跑全部 **6** 条 `http_client.rs` 条目（超过“至少 2 条”要求），结果 **6/6 `passed=True`**：红 `rc=101` 且 `red_classification == "test_failed"`，绿 baseline/restored `rc=0/0`；跑完 `http_client.rs` 字节 SHA-256 与运行前完全一致。未调用 `main()`，未写 `tests/results/red_green_matrix.json`。
  - 明细：
    - #62 `P13-01 https refusal bypassed` → red 101 `test_failed` / green 0/0
    - #63 `P13-01 http content-length body cap bypassed` → red 101 `test_failed` / green 0/0
    - #83 `P14-ADV-01 ... request line/Host CRLF ...` → red 101 `test_failed` / green 0/0
    - #84 `P14-ADV-02 Bare CR ...` → red 101 `test_failed` / green 0/0
    - #85 `P14-ADV-03 Percent-encoded ...` → red 101 `test_failed` / green 0/0
    - #86 `P14-ADV-04 HttpFetcher file scheme ...` → red 101 `test_failed` / green 0/0
    - `http_client.rs` 前后 SHA-256：`d3cfddf2a1c61a5fafd3c485296d5d825beee820e56c6af5afeed9f92281bed0`

### 计划 6 个局部变异证伪（红 rc=101 → SHA 恢复 → 绿 rc=0）

每个变异均：读取原文件 `bytes` 并记 SHA-256 → 断言被替换串恰好 1 处并写入变异 bytes → 跑定向测试（带超时保护）→ 核对红结果 → `finally` 恢复原始 bytes 并核对 SHA-256 完全一致 → 复跑同测试绿 `rc=0`。
所有红步骤输出均含 `test result: FAILED`，且不含 `error[E`、`error: could not compile` 或 `error: aborting`（非编译错误/非基础设施错误冒充红）。分类全部 `test_failed`。

| # | 变异点 | 文件 | 定向测试 | 红 rc / 分类 | SHA-256 前后核对 | 恢复后绿 rc |
|---|---|---|---|---|---|---|
| ① | 删 Cookie path 边界检查（改为 `req.len() > cookie_path.len()`） | `crates/aiweb-core/src/cookie_jar.rs` | `cookie_path_boundary_foo_not_foobar_and_default_path` | `101` / `test_failed` | `16aff7c3...28515` == `16aff7c3...28515`（完全一致） | `0` |
| ② | 删 domain 点边界检查（`... == b'.'` → `true`） | `crates/aiweb-core/src/cookie_jar.rs` | `cookie_domain_matches_subdomains_but_rejects_non_dot_suffix` | `101` / `test_failed` | `16aff7c3...28515` == `16aff7c3...28515`（完全一致） | `0` |
| ③ | 入池忽略 `Connection: close`（`keep_alive` 强制 `true`） | `crates/aiweb-core/src/http_client.rs` | `connection_close_token_case_and_comma_parsed_not_pooled` | `101` / `test_failed` | `d3cfddf2...1bed0` == `d3cfddf2...1bed0`（完全一致） | `0` |
| ④ | 允许 TE+CL 共存按 CL 优先（`if has_te && has_cl` → `if false && ...`，落入 CL 分支） | `crates/aiweb-core/src/http_client.rs` | `te_and_cl_together_rejected_never_te_or_cl_preference` | `101` / `test_failed` | `d3cfddf2...1bed0` == `d3cfddf2...1bed0`（完全一致） | `0` |
| ⑤ | 陈旧连接无限重试（`0..=MAX_STALE_RETRIES` → `0..`，条件去掉 reused/次数上限，持续无响应字节重试） | `crates/aiweb-core/src/http_client.rs` | `stale_retry_never_exceeds_one_and_stops_on_budget` | `101` / `test_failed` | `d3cfddf2...1bed0` == `d3cfddf2...1bed0`（完全一致） | `0` |
| ⑥ | `op_tab_new` 强制改 `active_tab`（删 `if activate` 条件） | `apps/aiweb-console/src/headless_pool/ops_session.rs` | `tab_new_activate_false_keeps_previous_active_tab` | `101` / `test_failed` | `fe844b73...4ff8f3` == `fe844b73...4ff8f3`（完全一致） | `0` |

完整 64 位 SHA-256（三组文件各自全部变异共用同一恢复后原文件）：
- `cookie_jar.rs`：`16aff7c30851d73fdc9799c4a11245b341b7bdb8fb2c8ab208e1249008529515`
- `http_client.rs`：`d3cfddf2a1c61a5fafd3c485296d5d825beee820e56c6af5afeed9f92281bed0`
- `ops_session.rs`：`fe844b737deb34a6e7f3d8a57a2fed0899dfd706eecda3bbba99e164e34ff8f3`

### 27 个离线校验器
按 `run_all.sh` 顺序/无参数方式用 `python tests/scripts/validate_*.py` 逐个执行全部 **27** 个校验器，全部 `rc=0`，失败列表为空。

## 3. 未决/诚实边界说明
- 仍仅支持明文 HTTP；HTTPS 无 TLS 支持并在 socket 前拒绝，`Secure` cookie 在纯明文引擎中只存不发。
- 不实现 PSL（仅启发式限制过宽 `Domain`）；不实现持久 Cookie 存储、Cookie WebDriver API、JS 或公共网络 egress 开放。
