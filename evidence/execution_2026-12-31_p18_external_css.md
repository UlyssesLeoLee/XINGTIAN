# P18-02 有预算外链 CSS 执行证据

- 日期：2026-12-31
- Worktree：`F:/XINGTIAN_wt/p18-external-css`，分支 `wp-p18-external-css`，基线 `938f3e2280e5d73442fbf47370fdb1826283435c`（含 P17-01 传输层、P17-02 表单值模型）
- 独立构建目录：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-external-css`，`CARGO_BUILD_JOBS=6`，全部 cargo 调用 `--offline`、纯 `std` 零第三方 crate。
- 未运行 `run_red_green_gate.py` 的 `main()` 或 `sync_isolated_worktree`；仅通过 `importlib` 调用只读 `preflight_mutations`。未修改 `F:/XINGTIAN` 主工作区，未 push，未改 `MANIFEST.sha256`。

## 1. 实现与规则口径

### 插入点与 fetch 路径
- `crates/aiweb-core/src/browser.rs` `load_target`：主文档抓取成功（含 `HttpFetcher` 重定向）并 `HtmlDocument::parse` 后、Stylesheet 构建、`initial_live_values` 与 `compute_scaled_layout` 前调用 `external_css::load_stylesheet(&doc, &next_url, self.fetcher.as_ref())`，其中 `next_url` 取 `resp.final_url`（空则回退 `target`）。
- 外链请求只经 session 自身的 `PageFetcher`（默认 session 与 headless pool 均为 `HttpFetcher` clone），因此自然复用 `LoopbackOnly` 策略、共享 CookieJar、keep-alive 连接池以及 `HttpFetcher` 自身的 scheme/重定向检查。代码中绝无裸 `TcpStream::connect`。
- `dyn PageFetcher` 不暴露 `max_body_bytes` / `timeout_ms` 字段 setter，按任务规格采用“读回后字节长度检查 + `Instant::now()` 前后预算检查”：
  - 单表字节数以 `resp.body.len() > 512 KiB` 判定并拒绝该表；底层 `HttpFetcher` 本身仍受默认 2 MiB `max_body_bytes` 硬上限约束，不会无界分配。
  - 3s 总时间预算在每次 fetch 前检查累计耗时，且每次 fetch 返回后再次检查：耗时超过 3s 才完成的表被丢弃并记 `external_css_time_budget_exceeded`，后续未抓表直接跳过并记同一 warning、不发请求。测试用单表 3.2s 慢响应证明总耗时约 3.2s、后续表 0 请求、主导航成功。

### 候选、URL 与策略规则
- 候选：`rel` 按空白分隔 token 且任一 token ASCII 大小写不敏感等于 `stylesheet`；带 `disabled` 属性跳过（不记 warning）。`media` 属性本最小子集不评估（文档化；`css.rs` 亦忽略 `@media` 块）。
- 相对 `href` 用现有 `Url::resolve` 基于最终 `next_url` 解析；空 `href` 记 `empty_href`，解析失败记 `invalid_href: ...`。
- 调用 fetcher 前的模块级独立策略闸（保证任何 `PageFetcher` 实现下都不发违规请求）：
  - `https://` → `https_tls_unsupported_pure_std`（0 socket，不降级为 http）；
  - 非 `127.0.0.1`/`localhost`/`::1` 的 `http://` → `egress_blocked_public_internet_disabled: '<host>'`（0 外部连接）；
  - `file://`、`about:` 等其他 scheme → `external_css_scheme_not_allowed: <scheme>`（绝不触发 `HttpFetcher::fetch_file`）。
- 非 2xx 状态记 `http_status_<status>`；fetch Err 直接记底层错误字符串（如 `tcp_connect_failed`）。任何外链失败都不使用 `?` 传播，绝不导致主导航失败。
- 显式不抓 `@import`、不加载 `<img>` 与 CSS `background-image`：模块只请求候选 `<link href>`，从不解析 CSS 内 URL 发请求；`css.rs` 现有 parser 跳过 `@import ...;` 规则并继续解析后续普通规则。

### 预算参数与 warnings 结构
- `MAX_EXTERNAL_CSS_SHEETS = 16`（按候选 link 源顺序索引 `index` 0..15 可抓，索引 ≥16 全部跳过并记 `max_stylesheets_exceeded`；20 个 link 恰好产生 4 条 warning）。
- `MAX_EXTERNAL_CSS_BYTES_PER_SHEET = 512 * 1024`（超出记 `stylesheet_too_large`）。
- `MAX_EXTERNAL_CSS_TOTAL_BYTES = 4 * 1024 * 1024`（累计已接受 CSS 字节；超出记 `total_css_bytes_exceeded`；`total_bytes` 预检无剩余时也跳过请求）。
- `EXTERNAL_CSS_TIME_BUDGET = Duration::from_secs(3)`（原因 token `external_css_time_budget_exceeded`）。
- `BrowserSession::external_css_warnings() -> &[CssLoadWarning]`，结构体字段：`index: usize`、`href: String`（原始属性值）、`url: String`（解析后绝对 URL 或回退文本）、`reason: String`。仅在主导航成功提交时更新；生成页清空；`about:` 主导航不加载外链且为空数组。
- `ops_nav.rs` 仅改 `op_navigate` 段：仅当 `external_css_warnings()` 非空时附加 `"warnings": [{"index","href","url","reason"}, ...]`，空时省略该键（保持旧测试与旧返回 key 集合完全兼容）。

### 层叠合并方式
- `collect_style_nodes` 对 DOM 做先序遍历，把内联 `<style>` 与候选 `<link>` 节点按文档源顺序收集为一个节点序列；外链抓取结果存 `HashMap<NodeId, String>`（查找表，不参与顺序）。
- 按节点序列依次把成功外链 CSS 文本和 `<style>` 文本推入 `ordered_parts: Vec<String>`，调用新增的 `Stylesheet::from_ordered_css_parts(&parts)`（内部 `Self::parse(&parts.join("\n"))`），使 `rule.order` 跨样式表全局单调递增；`style_for` 仍在所有规则之后应用 inline `style="..."` 属性。原 `from_html_styles` 委托给同一函数，行为不变。

## 2. 测试与静态检查结果

- `crates/aiweb-core/tests/p18_external_css_tests.rs`：16 个新集成测试（要求 ≥12），全部基于 `127.0.0.1` 临时 TCP server（支持 keep-alive 循环读请求、Content-Length 精确分帧、精确请求路径计数）：
  1. 外链改变 layout（宽度 333px、背景色、文字颜色与 font-size）；
  2-4. link 在 style 前被 style 覆盖、style 在 link 前被外链覆盖、inline `style` 属性最高；
  5. 302 重定向后相对 href（`/root.css`、`b.css`、`../c.css`）基于最终 URL 解析且请求路径精确匹配；
  6. 20 个 link 只抓前 16 且产生索引 16..19 的 4 条 `max_stylesheets_exceeded`，第 16 表生效；
  7. 512KiB+1 字节超大单表跳过且后续合法外链正常生效；
  8. 8×480KiB（3840KiB）接受后第 9 张 480KiB 使总量超 4MiB 被拒绝，主页面正常；
  9. 3.2s 慢表超 3s 预算被丢弃、`/after.css` 请求计数 0、耗时 <5s 且主导航成功；
  10. 404 / 500 / 拒绝连接端口三类失败均记 warning，内联 `<style>` 与后续合法外链仍生效；
  11. `https://127.0.0.1:<本监听端口>/secure.css` 记 `https_tls_unsupported_pure_std`，`server.paths() == ["/page"]`（0 HTTPS/HTTP 子资源 socket）；
  12. `http://example.com/x.css` 与 `http://203.0.113.1/y.css` 被 LoopbackOnly 拦截（1s 内返回，warning 含 `egress_blocked_public_internet_disabled`），本机 server 仅收到 `/page`；
  13. `file:///etc/passwd`、空 `href`、非法 `href` 三条 warning，0 子资源请求；
  14. `@import url("/imported.css")`、CSS `background-image: url("/bg.png")`、`<img src="/pixel.png">` 请求计数全 0（路径集合恰为 `/page` 与 `/style.css`），`@import` 后普通规则生效；
  15. 两个合法外链夹一个 500 坏外链，两个合法外链全部生效；
  16. `disabled` 与非 stylesheet `rel="icon"` 不抓，混合大小写 `rel="StyleSheet alternate"` 正常加载。
- `apps/aiweb-console/tests/p18_external_css_api_tests.rs`：2 个测试，验证 pool `navigate` 与 REST `/api/v1/sessions/{sid}/navigate` 在部分外链失败时返回 2 条结构化 `warnings`（字段类型完整），干净导航省略 `warnings` 键。
- 全量测试：
  - `cargo test -p aiweb-core --all-targets --offline`：rc=0，40 个测试目标合计 **633 passed, 0 failed, 2 ignored**（2 个 ignored 为既有 `stress_fixture` fixture-only 项）。表单/截图/旧测试无回归。
  - `cargo test -p aiweb-console --all-targets --offline`：rc=0，33 个测试目标合计 **417 passed, 0 failed, 0 ignored**。
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：rc=0。
- `cargo fmt --all -- --check`：rc=0（仅对本次修改/新增的 Rust 文件执行过 rustfmt）。
- 27 个 `tests/scripts/validate_*.py`：全部 rc=0；额外 `validate_sec_catalog_v19.py` / `v110` / `v111` 加 `--require-guards` 也全部 rc=0。

## 3. 门禁 preflight 与局部变异证伪

- `importlib.util` 导入 `tests/scripts/run_red_green_gate.py` 后调用 `preflight_mutations(worktree, m.MUTATIONS)`：`len(MUTATIONS)==98`，返回 `[]`（0 错误）；逐条对对应文件 LF 规范化后核验 `fixed` 片段 `count == 1`，0 例外（实现后与变异恢复后各核验一次均通过）。

### 局部变异方法
自写脚本（存放于独立 target 目录 `F:/XINGTIAN_wt/targets/p18-external-css/p18_logs/run_local_mutations.py`，不在 git 仓库内）逐项串行执行：读取原始 bytes 并计算 SHA-256 → 断言替换片段出现次数恰为 1 → 写入 mutant bytes → 运行定向 `cargo test -p aiweb-core --test p18_external_css_tests --offline <test_filter>` → `finally` 写回原始 bytes 并核验 SHA-256 完全一致 → 复跑同一测试确认绿 rc=0 且输出 `1 passed`。所有红结果均同时满足 `rc == 101`、含 `test result: FAILED.`、不含 `error[E` 与 `error: could not compile`（确认是断言/panic 失败而非编译错）。

| 变异点 | 变异内容 | 定向测试 | 红结果 | 恢复后 SHA-256 | 复跑绿 |
|---|---|---|---|---|---|
| ① 子资源 HTTPS/策略绕过 | `base_url.resolve` 成功后把 `https` URL 降级改写为 `http`，绕过 `check_external_url_policy` 的 HTTPS 拒绝 | `https_stylesheet_refused_without_opening_any_tls_or_http_socket` | rc=101，`test result: FAILED.`（warning reason 不再是 https_tls 且 fixture 收到 `/secure.css` 请求，0 请求/拒绝断言失败） | 与原始 `6cb7d1228b40...cbe9` 一致 | rc=0，`1 passed` |
| ②a 数量预算禁用 | `if index >= MAX_EXTERNAL_CSS_SHEETS` → `if false` | `stylesheet_link_count_budget_caps_at_16_with_four_warnings` | rc=101，`test result: FAILED.`（请求 20 张、warning 0 条断言失败） | 与原始一致 | rc=0，`1 passed` |
| ②b 单表字节预算禁用（额外补充） | `if resp.body.len() > MAX_EXTERNAL_CSS_BYTES_PER_SHEET` → `if false` | `single_stylesheet_over_512kib_is_skipped_without_failing_page` | rc=101，`test result: FAILED.`（超大表被接受、无 warning 断言失败） | 与原始一致 | rc=0，`1 passed` |
| ③ 外链失败中断主导航 | `load_target` 合并结果分支在 `!loaded.1.is_empty()` 时 `return Err(loaded.1[0].reason.clone())`（等价外链错误 `?` 传播） | `multiple_good_external_sheets_survive_one_failing_sheet` | rc=101，`test result: FAILED.`（`session_on` 的 expect 因 Err panic） | 与原始 `browser.rs`（`5ab7e5ce3f81...b71a3`）一致 | rc=0，`1 passed` |
| ④ link 与 style 源顺序颠倒 | 先遍历 `style_nodes` 只收集所有 `<style>`，再第二遍收集所有已加载 `<link>` CSS，把外链统一放到所有 `<style>` 之后 | `cascade_link_before_style_inline_style_block_wins` | rc=101，`test result: FAILED.`（颜色断言期望 `(0,0,255)` 实得 `(255,0,0)`） | 与原始一致 | rc=0，`1 passed` |

各次 red/green 完整 cargo 输出与 `local_mutations_summary.json` 保存在 worktree 外的 `F:/XINGTIAN_wt/targets/p18-external-css/p18_logs/`。

## 4. 文件清单（零越界核对）

- 修改：`crates/aiweb-core/src/browser.rs`、`crates/aiweb-core/src/css.rs`、`apps/aiweb-console/src/headless_pool/ops_nav.rs`（仅 `op_navigate` 函数段）。
- 新增：`crates/aiweb-core/src/browser/external_css.rs`（`browser.rs` 内 `mod external_css;`，未改 `lib.rs`）、`crates/aiweb-core/tests/p18_external_css_tests.rs`、`apps/aiweb-console/tests/p18_external_css_api_tests.rs`、`evidence/execution_2026-12-31_p18_external_css.md`。
- 未触碰 `http_client.rs`、`layout.rs`、`pool.rs`、`caps.rs`、`registry.rs`、`mcp_*`、`webdriver_compat.rs`、`lib.rs`、`Cargo.toml`、`Cargo.lock`、`LICENSE`、`SBOM.json`、SEC、`test_registry.json`、`run_all*`、`run_red_green_gate.py`、`MANIFEST.sha256` 或 `red_green_matrix.json`。
