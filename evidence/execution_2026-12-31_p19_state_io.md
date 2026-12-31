# P19-03 执行证据：有界会话状态导出/恢复（pool op 33，MCP 工具保持 31）

- 日期：2026-12-31
- 分支：`wp-p19-state-io`（worktree `F:/XINGTIAN_wt/p19-state-io`）
- 基线：`dev` 合并头 `cf7dfad3a037dde292ae6139744ffe26d07ea637`（含 P17/P18 全部成果）
- 授权边界：独占 `CANONICAL_OPS`/`caps.rs` 31→33；`mcp_catalog.rs`/`mcp_tools.rs`/`mcp_protocol.rs` 零改动（MCP `tools/list` 仍为 **31** 个工具，`browser_*` 31 不变）；未改 `Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json`/SEC 文件/`MANIFEST.sha256`/`tests/results/red_green_matrix.json`/`run_red_green_gate.py`；`tests/results/verified_execution.json` 不存在；治理红线（`未执行`/`achieved=false`/`98 项`/`27 个离线校验器`/SEC）零改动。未运行官方 `run_red_green_gate.py` 主入口/`main()`/`sync_isolated_worktree()`。

## 1. 架构与接线方式

P16 重构后的池分发为静态插件表分发：`pool.rs::execute_caught` 按 `op_index` 查 `self.inner.ops[idx]`，通过 `PoolOperationPlugin::execute` 执行。准入闸位于 `execute_caught` 顶层（`admission::is_inside_admitted_execution()` 重入保护 + permit RAII）。因此：

- 新增 `apps/aiweb-console/src/headless_pool/ops_state_io.rs`（`HeadlessPool::op_export_session_state` / `op_import_session_state`），在 `headless_pool.rs:37` 加 `mod ops_state_io;`。
- `caps.rs:129-132` 将 `"export_session_state"`、`"import_session_state"` 追加在 `CANONICAL_OPS` 末尾（索引 31、32，原 0..30 顺序不变）。
- `registry.rs:124-129` 加 handler 函数，`registry.rs:355-370` 在 `BUILTIN_PLUGIN_SPECS` 末尾按同一顺序注册两个 `PoolOpDescriptor`（`export_session_state` category=`session`, `read_only=true`；`import_session_state` category=`lifecycle`, `read_only=false`）。`default_operation_plugins` 的 `len == CANONICAL_OPS.len()` 与 `names == CANONICAL_OPS` 断言自动成立。
- `pool.rs` **零改动**：注册表分发天然路由到两个新方法。导入内部调用内层无准入重入的 `self.op_navigate` / `self.op_fill` / `self.op_tab_new`（直接调用方法，不走外层 `execute` 的准入包装；且绝不在持有 session mutex 时调用这些方法，避免非重入 mutex 自死锁）。
- MCP 不上架：`mcp_tools.rs::tool_name_to_op` 采用显式白名单 match，未新增分支，因此 `browser_export_session_state`/`browser_import_session_state`/`export_session_state`/`import_session_state` 在 `tools/list` 中均不存在，`tools/call` 均返回 `isError:true` 且 `structuredContent.error.code == "tool_not_found"`。
- `caps.rs:69-72` 与 `registry.rs` 插件 summary 明确注明设计理由原文：**“intentionally not exposed as MCP tools to keep session data out of LLM tool context”**（导出含会话 URL 与非密码表单实时值，避免敏感表单文本进入 LLM 工具上下文）。

## 2. JSON 格式规格

### 2.1 `export_session_state` 输出

参数：`session_id`（可选，沿用其他池 op 缺省 `"default"` 规则）；可选 `include_cookies`（默认 `false`；为 `true` 或 `"true"` 时返回 **400 `invalid_argument`**，非布尔如 `"yes"` 亦返回 400 `invalid_argument`）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `format_version` | integer | 固定 `1` |
| `source` | string | 固定 `"aiweb-headless-pool"` |
| `note` | string | 固定说明串（不含时间戳/系统时钟；不含 `cookie`/`epoch`/`token`/`data_base64` 字样） |
| `session_id` | string | 被导出会话 id |
| `active_tab_index` | integer | 当前 active tab 下标（0..N-1） |
| `tab_count` | integer | tab 数 |
| `skipped_password_fields` | integer | 所有 tab 跳过的 `type=password` 字段总数 |
| `tabs` | array | 每个元素见下 |

`tabs[i]` 元素字段：

| 字段 | 类型 | 说明 |
|---|---|---|
| `index` | integer | tab 位置序号（0 起） |
| `url` | string | `BrowserSession::current_url()`（普通 http/about 导航 URL） |
| `active` | bool | 是否当前 active tab |
| `scroll_y` | number | 当前视口滚动值 `session.scroll_y()`（f64） |
| `form_values` | object | `{ "<stable_selector>": "<live_value>" }`，键按字典序排序保证确定性 |
| `skipped_password_fields` | integer | 该 tab 跳过的密码字段数 |

绝不导出：Cookie/浏览器凭证、`type=password` 实时值（导出测试填入 `s3cr3t-pass` 后序列化全文不含该明文）、`hidden`/`file`/`checkbox`/`radio`/button 类非文本输入值、DOM 树、`data_base64` 截图、epoch、handoff owner/control_label/token。

### 2.2 `import_session_state` 输入与输出

入参：`session_id`（可选，缺省 default），`state`（兼容 JSON 对象或 JSON 字符串；亦兼容别名 `payload`）。`state` 含 `format_version`（必须整数 `1`）、`tabs`（必须为数组且长度 `<= 16`，即 `MAX_TABS_PER_SESSION`）。序列化后（或字符串本身）字节数 `> 1,048,576`（1 MiB）拒绝 400；字符串非法 JSON 拒绝 400；`format_version` 缺失/0/2/`"1"`/布尔拒绝 400；`tabs` 非数组或长度 17 拒绝 400（全部 `code="invalid_argument"`, `http_status=400`）。

恢复语义：
1. **预检 handoff**：在任何导航或表单写入前，遍历目标会话所有现存 tab 调用 `ensure_agent_owner`，任一 tab 为 human 持权立即返回 **409 `control_owner_conflict`**，页面与表单完全不变。
2. **按位置映射 tab**：导出第 `i` 个 tab 恢复到目标会话现存位置 `i` 的 tab（通过 `op_navigate` 导航该 `tab_id`）；目标 tab 不足时通过 `op_tab_new`（`activate=false`）新建。每个 tab 在导航前再次 `ensure_agent_owner`。
3. **正常导航路径**：调用池内 `op_navigate`（内部执行 `session.agent_navigate(session.epoch(), url)`），完整经过 `LoopbackOnly` egress 拦截、`https_tls_unsupported_pure_std` 拒绝、实时 handoff epoch 检查、正常 Cookie/传输层策略与 generation/epoch 递增。`load_target` 本身先 fetch 成功再提交 DOM/url，失败原子保留原页。
   - 导航 `Err`（非 409）→ 记入 `warnings`：`{tab_index, url, stage:"navigate", code, reason:"<code>: <message>"}`，**原 tab 页面与 live 值不动**，计入 `failed_tabs`/`skipped_fields`，继续后续 tab（不 panic、不回滚已成功 tab）。
   - 导航/fill 收到 `control_owner_conflict` 或 HTTP 409 → 立即中止整个导入并返回 **409 `control_owner_conflict`**（不吞成 warning 200）。
4. **正常 fill 路径 + 实时 epoch**：对每个 `form_values` 条目调用 `op_fill`（内部 `session.agent_fill(effective_epoch, node_id, value)`），显式传入刚从 `live_tab_epoch` 读取的 **实时 `session.epoch()`**——导入 JSON 里顶层/tab 内伪造的 `epoch` 字段一律忽略。继承 `type=file` 拒绝、64 KiB 上限、`select` option 校验。selector 未命中（`no_such_element` 404）或值非法（`invalid_argument`）→ 计入 `skipped_fields`（不计入 `restored_fields`），selector 列入该 tab `missing_selectors`（最多 20 条），并写 `stage:"fill"` warning（全局 warnings 上限 100 条防超大响应）；只有 `op_fill` 返回 `Ok` 才 `restored_fields += 1`。
5. **滚动恢复**：导航+fill 后调用 `BrowserSession` 公开方法 `session.scroll_to_y(y as f32)`（沿用 `scroll` op 同款接口；越界由引擎按 `content_height - viewport_height` 自然截断），返回该 tab 实际 `scroll_y` 与 `scroll_restored`。
6. **active tab 恢复**：导入结束后按 `active_tab_index`（缺省取 `active==true` 的 tab）设置会话 active tab。

返回对象（REST 层再附加顶层 `ok:true`）主要字段：`format_version`(1)、`session_id`、`requested_tabs`、`restored_tabs`/`imported_tabs`、`failed_tabs`、`restored_fields`（跨 tab 汇总）、`skipped_fields`（跨 tab 汇总）、`active_tab_index`、`tabs[]`（每 tab 含 `tab_index, tab_id, url, navigated, requested_fields, restored_fields, skipped_fields, missing_selectors, scroll_y, scroll_restored`）、`warnings[]`。`reason` 格式为 `"<PoolError.code>: <engine message>"`，因此同时包含 `egress_blocked`（如 `egress_blocked: ...egress_blocked_public_internet_disabled`）与 `https_tls_unsupported_pure_std`。

## 3. 稳定 selector 生成策略与兼容性证明

先读 `apps/aiweb-console/src/headless_pool/selector.rs` 确认选择器子集：`tokenize_group` 对深度 0 的 `:` **显式拒绝**（第 95-100 行），故 **`nth-of-type` / `:nth-child` 不可用**；支持的是 tag、`*`、`#id`、`.class`、`[attr]`、`[attr='v']`（引号内空格/特殊字符受引号状态保护）、compound、后代空格、子代 `>`、逗号分组。

因此 `ops_state_io.rs` 的 `stable_selector_for` 不用任何伪类，也不用 `@N` 或 `e<gen>-<node>`（跨导航失效），而是按优先级构造候选并在导出端用池自身的 `selector_query(doc, sel, 2)` 做**唯一命中自验证**（必须 `Ok(ids)` 且 `ids == vec![node_id]`）：
1. `#<id>`（id 为安全标识符 `[A-Za-z0-9_-]` 时）；
2. `<tag>[id='<id>']`（id 含 `.`/`:` 等不能用于 `#` 语法但可安全引用的值）；
3. `<tag>[name='<name>']`（name 安全，不含 `'`、`]`、控制字符）；
4. 从根元素到目标节点的子代链 `t0 > t1 > ... > tk`（带 `[name=...]`/`[type=...]`/`#id` 精化版本与纯 tag 版本，以及末两级短链版本）。

若全部候选都不能唯一命中该节点（例如两个完全无 `id`/`name`/可区分属性的相同兄弟 input），则**宁可跳过该字段也不导出会误填兄弟节点的歧义 selector**。`selector_query` 长度限制 1024（小于引擎 2048 上限）。

兼容性证明：`ops_form.rs:129` 的 `resolve_form_node` 对 `selector` 正是调用同一个 `selector_query`（按 preorder 取首个匹配），而导出 selector 已通过该函数唯一性验证。测试 `export_import_restores_url_and_live_form_values_via_selector_engine` 额外通过公开池 op `find_elements` 验证每个导出 selector 在页面上恰好命中 1 个元素，并在**重导航（重新 HTTP 抓取生成新 DOM/generation）后**的导入中恢复出精确 live 值（含同名 tag 多个 input 靠 `name` 区分、`textarea`、`select`），直接证明跨导航可用。

## 4. REST 路由

`headless_api.rs` 采用 `flat_op_spec` 映射表 + `resolve_route` 显式路由（非自动生成命名），两处均已添加：

- `flat_op_spec`（`headless_api.rs:101-102`，`POST` only）：
  - `POST /api/v1/export_session_state`、`POST /api/v1/import_session_state`（`session_id` 放 body）
  - `POST /api/v1/sessions/{sid}/export_session_state`、`POST /api/v1/sessions/{sid}/import_session_state`
- 显式别名路由（`headless_api.rs:203`、`headless_api.rs:215`，位于 `["sessions", sid, op_seg]` 之前避免把 `state` 当 session id；仅 POST，GET 返回 405）：
  - `POST /api/v1/sessions/state/export`、`POST /api/v1/sessions/state/import`（`session_id` 放 body）
  - `POST /api/v1/sessions/{sid}/state/export`、`POST /api/v1/sessions/{sid}/state/import`

导入 body 形如 `{"state": { ...导出对象... }}`（或直接含 `state` 为 JSON 字符串），`build_args` 合并 body 与 `session_id` 后交 `pool.execute`。非对象 body 或非法 JSON body 由 `json_object_body()` 直接返回 400 `invalid_argument`。

测试 `rest_endpoints_end_to_end_over_real_browserd_tcp_server` 通过真实子进程 `aiweb-browserd` + TCP socket 验证了 200 导出/导入恢复与 400 `invalid_argument`（版本 `"1"`、`include_cookies:true`、原始非法 JSON body），另 `rest_in_process_handle_request_and_method_guards` 覆盖进程内 `handle_request` 200/405/404。

## 5. 旧测试计数/双射断言最小适配明细

`mcp_catalog.rs` 的 31 工具断言（`mcp_tools.rs` 单测、`mcp_protocol.rs:1100/1177` 单测、`p15_mcp_tests.rs:118`、`p18_mcp_schema_tests.rs:391/896/1029` 等、`p17_form_api_tests.rs:1198/1639`）**全部原样保留并通过**（MCP 确实仍为 31 工具）。只改了把池 `CANONICAL_OPS`/插件数钉为 31 或要求 MCP 31 与池集合完全相等的 **4 个文件中的 4 处**：

| 文件 | 行号（格式化后） | 原断言 | 适配后断言与理由注释 |
|---|---|---|---|
| `apps/aiweb-console/tests/p16_parallel_pool_tests.rs` | :748-750 | `assert_eq!(plugins.len(), 31);`（`operation_plugin_registry_descriptors_and_unknown_op_contract`） | 加注释后改 `assert_eq!(plugins.len(), 33);`（`names == CANONICAL_OPS` 等其余断言不动） |
| `apps/aiweb-console/tests/p17_form_api_tests.rs` | :217-230 | `pool_ops_31_plugins_and_capabilities_reflect_form_support` 内 `CANONICAL_OPS.len()==31`、`plugins.len()==31` | 注释说明后改两处为 `33`，并在包含循环里追加检查 `export_session_state`/`import_session_state` 在 `CANONICAL_OPS` 中 |
| `apps/aiweb-console/tests/p18_mcp_schema_tests.rs` | :1207-1235 | `browser_evaluate_absent_and_31_tools_biject_canonical_ops` 内 `mapped_ops == CANONICAL_OPS 全集` 双射 | 保留 `tools.len()==31`；新增 4 个 state IO 名 `tool_name_to_op(...) == None` 断言；`canonical` 改为 `CANONICAL_OPS` 过滤掉 `{"export_session_state","import_session_state"}` 后的集合，断言 `CANONICAL_OPS.len()==33`、`canonical.len()==31`、`mapped_ops.len()==31`、`mapped_ops == canonical`，注释写明不上架 MCP 的安全理由 |
| `apps/aiweb-console/tests/p18_pool_admission_tests.rs` | :277-282 | `expected_ops` 数组 31 项且 `CANONICAL_OPS.len()==31` | `expected_ops` 末尾追加 `"export_session_state"`、`"import_session_state"` 两项并加注释，`len()` 断言改 `33` |

未修改任何治理红线断言（`未执行`/`achieved=false`/`98`/`27`/`verified_execution.json`/SEC 等）。

## 6. 新增测试与验证结果

新增 `apps/aiweb-console/tests/p19_state_io_tests.rs` **14 个测试**（覆盖要求 1–11 全部场景，含真实 `aiweb-browserd` TCP REST 端到端、MCP 进程内 `handle_json_rpc_message` `tools/list`/`tools/call` 与 `call_tool_via_pool` 拒绝验证）：

1. `canonical_ops_33_and_mcp_catalog_31_separate`
2. `export_import_restores_url_and_live_form_values_via_selector_engine`
3. `scroll_position_roundtrips_on_export_and_import`
4. `egress_blocked_url_keeps_original_tab_page_and_continues_other_tabs`
5. `https_url_rejected_with_tls_reason_and_preserves_original_page`
6. `missing_selector_after_dom_drift_counts_only_actual_restored_fields`
7. `human_handoff_owner_returns_409_and_leaves_page_and_values_unchanged`（非 active tab human takeover 亦触发全 session 409 不变）
8. `include_cookies_rejected_and_export_omits_cookie_password_and_epoch_fields`
9. `forged_epoch_fields_in_import_json_are_ignored_in_favor_of_live_epoch`（先 takeover+release 使实时 epoch>0，再分别塞 `epoch:0` 与 `epoch:999999` 到顶层和 tab 内，验证导入成功、值恢复、会话 epoch 不变）
10. `format_version_tab_count_and_1mib_payload_bounds_enforced`
11. `multi_tab_export_close_and_new_session_import_restores_active_tab`
12. `rest_endpoints_end_to_end_over_real_browserd_tcp_server`
13. `mcp_tools_list_and_tools_call_do_not_expose_state_io`
14. `rest_in_process_handle_request_and_method_guards`

环境变量：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p19-state-io`、`CARGO_BUILD_JOBS=6`，cargo 全部 `--offline`。

- `cargo test -p aiweb-console --all-targets --offline`：**rc=0**，40 个 test target 全部 `ok`，合计 **425 passed / 0 failed**（基线 411 + 新增 14；适配的 4 处旧测试全部通过，31 工具 MCP 断言全绿）。
- `cargo fmt --all -- --check`：**rc=0**（仅对 `-p aiweb-console` 执行过格式化，无越界文件变动）。
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：**rc=0**（无 `assert_eq!(x, true)` 写法）。
- 27 个 `tests/scripts/validate_*.py` 逐一运行：**27/27 rc=0**。
- `tests/scripts/release_gate.py`：**rc=4**（预期值）。
- `importlib.util` 加载 `run_red_green_gate.py` 调 `preflight_mutations(worktree_path, m.MUTATIONS)`：**0 错误**；自行核对 98 项 `fixed` 片段 LF 规范化后 `count == 1`：**98/98 符合（0 异常）**。
- `MANIFEST.sha256`、`tests/results/red_green_matrix.json`、`mcp_catalog.rs`、`Cargo.toml`、`Cargo.lock` diff 均为空；`tests/results/verified_execution.json` 不存在。

## 7. 局部变异证伪明细（bytes 备份/恢复 + SHA-256）

仅对 `apps/aiweb-console/src/headless_pool/ops_state_io.rs` 在 worktree 内做 bytes 级备份→单点替换→运行定向测试→恢复 bytes 并核对 SHA-256→复跑绿。原文件 SHA-256（备份与三次恢复后完全一致）：

`0466da85d2bc3933bf4b95db8f34cbf36efdd0fd2bb466695218d009c1c1a9c9`

Windows MSVC `link.exe` 在并行链接/杀软扫描下偶发 `LNK1104` 文件占用（rc=101 但属于链接基础设施错误而非测试失败）。严格按计划要求将 LNK1104 归类为 infra 失败并等待后重试，**绝不把链接失败当作变异红**；下表记录的均为干净的编译成功 + 测试断言/panic 失败（含 `panicked at`、`test result: FAILED`、`1 failed`）。

| 变异 | 修改点 | 运行测试（`--exact`） | 红结果 | 恢复 SHA 核对 | 恢复后绿结果 |
|---|---|---|---|---|---|
| ① 导入绕过 `op_navigate` 正常导航直接改页 | 把 `match self.op_navigate(&nav_args) {` 替换为在 session 内直接 `navigate_generated_html("about:direct-url-bypass", ...)` 写 DOM/url 的表达式（绕过 `agent_navigate`/fetch/egress） | `egress_blocked_url_keeps_original_tab_page_and_continues_other_tabs` | **rc=101**，`panicked at` / `test result: FAILED` / `1 failed`，无编译错误（原 URL 被改、`egress_blocked` warning 缺失断言失败） | 一致（SHA 同上） | **rc=0**，`1 passed` |
| ② 信任导入 JSON 的 `epoch` 替代实时 epoch | `let live_epoch = self.live_tab_epoch(&sid, tid)?;` 改为优先读 `tab_spec.get("epoch")` 或 `state.get("epoch")` 的 `as_u64` | `forged_epoch_fields_in_import_json_are_ignored_in_favor_of_live_epoch` | **rc=101**，测试 `expect` panic（伪造 epoch 传给 `op_fill`→`agent_fill` 触发 `control_owner_conflict` 409，`test result: FAILED`），无编译错误 | 一致（SHA 同上） | **rc=0**，`1 passed` |
| ③ selector 未命中仍计入 `restored_fields` | `op_fill` 非冲突 `Err` 分支的 `skipped_fields += 1;` 改为 `restored_fields += 1;` | `missing_selector_after_dom_drift_counts_only_actual_restored_fields` | **rc=101**，`assert_eq!(ju64(&imp, "restored_fields"), 2)` 断言失败（实际变 3，`test result: FAILED`），无编译错误 | 一致（SHA 同上） | **rc=0**，`1 passed` |

最终再次完整复跑全量 `cargo test -p aiweb-console --all-targets --offline`、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 均 rc=0。
