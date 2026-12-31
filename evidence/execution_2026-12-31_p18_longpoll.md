# P18-05 执行证据：事件游标修正（`next_cursor`/`has_more`）与有界长轮询（`wait_ms`）

- 日期：2026-12-31
- Worktree：`F:/XINGTIAN_wt/p18-longpoll`（**未修改主工作区 `F:/XINGTIAN`**）
- 分支：`wp-p18-longpoll`（基点：P18-01 HEAD `b87c899`）
- 独立构建目录：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-longpoll`、`CARGO_BUILD_JOBS=6`，全部 cargo 命令 `--offline`，纯 `std`、零第三方依赖。
- 性质声明：本文件为本 worktree 上的工程/夹具级测试与局部变异证据（`in_memory_only` 事件流，NOT durable audit evidence），**不是**原生 Linux 沙箱正式 ST 出关证据，也不是 AC-03 Chromium 对比证据。

## 0. 红线与文件所有权自检

- 未改：`mcp_catalog.rs`（`browser_events` 的 `wait_ms` `inputSchema` 由并行包 P18-03 负责添加，两边合并后自动汇合）、`mcp_tools.rs`、`caps.rs`、`headless_http.rs`、`Cargo.toml`/`Cargo.lock`、`LICENSE`、`SBOM.json`、`test_registry.json`、SEC 文件、`run_all*`、`run_red_green_gate.py`、`MANIFEST.sha256`、README。
- **未改 `mcp_tools.rs` 透传白名单**：核查 `call_tool_via_pool`（`mcp_tools.rs:195-244`）发现其对 JSON Object 参数执行 `entries.clone()` 原样透传给 `pool.execute(op, &arg_obj)`，**不存在参数白名单过滤**，因此 `wait_ms` 无需修改 `mcp_tools.rs` 即可直达池 `op_events`，由集成测试 `mcp_browser_events_forwards_wait_ms_to_pool_op` 实证。
- `pool.rs` 仅 2 处最小改动（import `EventNotifier` + `SessionEntry` 字面量补 `event_notifier` 字段初始化），**未触碰 P18-01 准入闸 `execute_caught`/截图 strip 逻辑**；`ops_session.rs` 仅 1 行关闭通知（`op_session_close` 从目录移除 slot 后、加 session 锁读摘要前调用 `removed_slot.notifier.close_and_notify()`）。
- **一处超出白名单的 1 行既有测试适配（显式说明）**：`apps/aiweb-console/tests/p15_headless_api_tests.rs:903` 把 `("since_seq", n(next_seq - 1))` 改为 `("since_seq", n(next_seq))`（另加 1 行注释）。原因见 §1.2 的不变量证明：旧 `next_seq - 1` 是旧排他 `>` 过滤器的 off-by-one 补偿写法，与新游标契约（`next_cursor = last_seq + 1` 且下一页直接传 `since_seq = next_cursor` 必须满足 `seq >= next_cursor`，规格原文亦明确写 `seq >= since_seq`）在数学上不可同时成立。除该 1 行参数与 1 行注释外未改动 `p15` 任何断言，该测试完整保留“读取后发生 1 次 navigate 只返回 1 条新事件且 `seq >= next_seq`”的原验证意图，并在本机 `--all-targets` 中全绿。
- 全程未运行 `run_red_green_gate.py` 的 `main()` / `sync_isolated_worktree()` / `run_one_mutation`；仅通过 `importlib` 只读调用 `preflight_mutations(Path(worktree), MUTATIONS)`。局部变异自写脚本直接改本 worktree 源文件 bytes、跑定向 `cargo test`、恢复并核对 SHA-256（脚本经 stdin 执行，仓库内零残留）。未使用 `rm -rf`，未 push。

## 1. API 字段与游标语义

### 1.1 `events` 返回字段表

| 字段 | 类型 | 语义（P18-05 后） |
|---|---|---|
| `session_id` | string | 所属会话 id（不变） |
| `count` | number(u64) | 本次实际返回的 `events` 条数 |
| `events` | array | 满足 `seq >= since_seq` 的前 `limit` 条事件（按 `seq` 升序，默认 `limit=100`、上限 `min(500)` 与旧规则一致） |
| `next_cursor` | number(u64) | **新增**：本次返回最后一条事件的 `seq + 1`；本次结果为空时**恒等于请求的 `since_seq`**（不前进） |
| `has_more` | bool | **新增**：内部预取 `limit + 1` 条匹配项判定，`has_more = 匹配总数 > limit`。恰剩 `limit` 条时 `false`；剩 `limit+1` 条时 `true` 且只返回前 `limit` 条 |
| `next_seq` | number(u64) | **原值原语义完全不动**：`entry.next_event_seq`（会话全局下一待分配事件序号，不是本页末尾序号） |
| `session_closed` | bool | **新增**：本次结果生成时会话是否已被关闭（长轮询因 session 关闭退出时返回 `true` 且 HTTP 200/pool `Ok`，不是 500/504） |
| `dropped_before_seq` | number(u64) | 事件队列有界截断信息：队首事件 `seq - 1`（空队列 0），原逻辑不变 |
| `in_memory_only` | bool | 恒 `true` |

### 1.2 为什么 `next_seq` 不能当分页游标、`since_seq` 为闭区间（`seq >= since_seq`）

- 事件 `seq` 从 1 起连续递增（`1, 2, ..., N`），`entry.next_event_seq = N + 1` 是**全局下一条**序号。若一页因 `limit` 截断只返回前 7 条（`seq 1..=7`），`next_seq` 仍是 26；把它当下一页 `since_seq` 会跳到日志末尾，直接丢掉 `8..=25` 共 18 条未读事件（即计划 §3.3 第 2 条指出的跳页 bug）。
- `next_cursor` 记录的是**本页末尾** `seq + 1`（上述例子为 `8`），与队列中尚未读取的下一条事件 `seq` 相同，因此 `since_seq` 过滤必须是闭区间 `ev.seq >= since_seq`，下一页传 `since_seq = next_cursor` 才能不重不丢。
- 代数不兼容证明（为何必须同步把 `p15` 的 `next_seq - 1` 改为 `next_seq`）：设 `ev1` 返回 `next_seq = X`，会话事件为 `seq 1..=N` 且 `X = N+1`（全局下一序号）；随后 navigate 产生 `seq = N+1 = X` 的新事件，`ev2` 传 `since_seq = S = X - 1`。`p15` 断言 `count == 1` 且首条 `seq >= X`。若过滤为 `seq >= S`，匹配集为 `{S..=X}`，要 `count == 1` 必须 `S = X`，即 `X - 1 = X`，矛盾；即便把 `X` 换成任意值，`count == 1` 要求 `S = X` 同样导致 `X - 1 = X` 矛盾。故排他 `>`（旧行为）与 `next_cursor = last_seq + 1` 回传当 `since_seq` 零丢失在确定性函数下不可兼得，规格本身明确要求 `seq >= since_seq` 匹配，故采用闭区间语义并将 `p15` 该处补偿参数改为 `next_seq`。
- **队列截断边界约定**：按计划写死“空结果时 `next_cursor == since_seq`”，不做 `max(since_seq, oldest_available_seq)` 静默跳跃。若调用方传入过旧的 `since_seq` 导致部分事件已被 500 容量环形 `VecDeque` 挤出，调用方应结合返回的 `dropped_before_seq` 自行判断是否需要从头/最新重读；正常分页按 `next_cursor` 及时翻页时不会触发截断。
- `limit` 默认值（100）与上限（500）与旧实现保持一致；`next_cursor` 不修改 `next_event_seq`，长轮询读操作本身不产生新事件。

### 1.3 `wait_ms` 参数校验口径（0..=30000，超界 400 不 clamp）

- 池 `op_events`（`opt_wait_ms`）规则：
  - 缺省或 `Null` → `0`（立即返回，兼容旧行为）。
  - 仅接受 JSON Number 且 `as_u64()` 解析成功的非负整数字面量，且 `<= 30000`（含端点 `0` 与 `30000`）。
  - 一律返回 `PoolError::invalid_argument`（`code = "invalid_argument"`，`http_status = 400`）的情况：`-1` 等负数、`30001` 及以上、JSON 字符串 `"100"`、布尔 `true`/`false`、非整数浮点（如 `10.5`/`100.5`）。**绝不静默 clamp 到 30000**。
- 与 MCP schema 对齐：与 P18-03 已写死的 `minimum: 0, maximum: 30000` 完全一致；本包不改 `mcp_catalog.rs`（`mcp_catalog.rs` 既有 `since_seq` 描述文字留给目录所有者，本包未改）。
- REST `/api/v1/events` query 透传：
  - `headless_api.rs` 的 `build_args` 对所有 query 参数仍原样透传，仅对 key 为 `wait_ms` 的值尝试 `parse::<u64>()`：能解析为无符号整数（如 `"100"`）转为 JSON Number 传给池；不能解析（如 `"-1"`、`"abc"`）保留字符串交给池严格校验拒绝。
  - 因此 URL query `wait_ms=100` → 接受并按 100ms 长轮询；query `wait_ms=-1` / `wait_ms=30001` / `wait_ms=abc` → HTTP 400 且 body 含 `"invalid_argument"`。REST JSON body 中的字符串 `"100"` 不做转换，同样返回 HTTP 400 `invalid_argument`（区分了 URL query 字符串与 JSON body 字符串）。
- 与 P18-01 软 deadline 的协同（只在 `op_events` 内部处理，不改准入逻辑）：默认软命令预算 `COMMAND_TIMEOUT_SECS * 1000 = 30000ms`，`execute_caught` 在返回 `Ok` 后若 `Instant::now() > deadline` 会把结果丢弃转为 `command_timeout`。为避免 `wait_ms` 接近 30000 时被软预算尾部误判，长轮询内部有效等待预算取 `min(wait_ms, soft_deadline_remaining - 10ms)`，保证正常超时退出以 `Ok` 空结果返回。

## 2. 长轮询并发正确性设计（无丢唤醒、绝不持会话锁等 Condvar）

- 原语：`session.rs` 新增 `EventNotifier`（`state: Mutex<EventNotifyState { generation: u64, closed: bool }>` + 专属 `condvar: Condvar`）。每个 `SessionEntry` 持有 `Arc<EventNotifier>`；`SessionSlot` 另存同一 `Arc` 的克隆 `slot.notifier`，读取方无需先拿 session 锁即可获得 notifier 句柄。
- 信号点：`push_session_event` 在写入 `entry.events` 并裁剪环形缓冲后调用 `entry.event_notifier.notify_event()`（在 notifier 自己的锁内递增 `generation` 并 `condvar.notify_all()`）。这样 `ops_nav.rs`/`ops_form.rs`/`ops_element.rs` 等所有既有调用点签名零改动即可自动触发唤醒。
- 关闭点：`op_session_close` 从目录移除 slot 后立即 `removed_slot.notifier.close_and_notify()`（置 `closed = true`、递增 `generation`、`notify_all`），另有 `impl Drop for SessionEntry` 兜底在 pool 析构时关闭通知。tab 关闭不置会话关闭标志（会话仍存活），仅通过 `tab_close` 事件正常唤醒。
- 读者循环（`ops_observe.rs` `op_events`）严格顺序：
  1. `observed_gen = notifier.generation()`（拿放 notifier 锁）。
  2. 读会话事件块：先 `notifier.is_closed()`（拿放 notifier 锁），再短暂 `slot.lock()` 取 `collect_events_page` 切片并生成 JSON，**离开块即释放 `SessionEntry` 锁**。若已有匹配事件、`is_closed`、`wait_ms == 0` 或已到截止时刻，立即返回 `Ok(JSON)`。
  3. 计算剩余预算 `remaining`，调用 `notifier.wait_for_change(observed_gen, remaining)`：该函数**只锁 notifier 自己的 `Mutex`**，在 `while !closed && generation == observed_gen` 循环内 `condvar.wait_timeout`（处理伪唤醒，每次唤醒重算剩余时间，防止提前超时），返回前 `drop(guard)` 释放 notifier 锁。
- 无丢唤醒论证：若在步骤 2 读完会话（发现暂无事件）之后、进入 `wait_for_change` 拿 notifier 锁之前，生产者已 push 事件，则 `notify_event` 已经把 `generation` 递增到与 `observed_gen` 不同，`wait_for_change` 进入循环条件即判假、立即返回不睡眠，外层下一轮立刻读到新事件。若在睡前 push 并已 `notify_all`，同样因 `generation` 变化而跳过等待。
- 锁序无环论证：全局唯一嵌套方向是 `SessionEntry -> notifier.state`（`push_session_event` 持有会话锁时递增 notifier 计数），反向边 `notifier.state -> SessionEntry` **从不存在**（`wait_for_change` 持 notifier 锁期间只访问 notifier 字段，释放后才回外层锁会话；`close_and_notify` 在 `ops_session.rs` 中于 session 锁外调用）。且 `Condvar` 只搭配其专属 `Mutex<EventNotifyState>`，从不与 `SessionEntry` 的 Mutex 混用。
- HTTP 层：长轮询是有界应用层等待后正常返回完整 JSON 响应，不改 `headless_http.rs` 连接复用逻辑；测试实测同一 TCP keep-alive socket 长轮询结束后可继续复用。

## 3. 测试清单与实测计时值

新增 `apps/aiweb-console/tests/p18_event_longpoll_tests.rs` 共 **13 个**集成测试（要求 ≥10），全部真实断言、无 flaky sleep 死等（线程交互均用 mpsc + `recv_timeout` 兜底防测试进程永久挂死）：

1. `next_cursor_paginates_without_loss_and_preserves_next_seq`：25 事件 `limit=7` 分 4 页，`seq` 拼起来恰为 `1..=25`（0 丢失 0 重复顺序正确），每页 `next_seq == 26` 不变；并实证旧 `next_seq` 当游标会漏掉 `8..=25`。
2. `empty_result_keeps_next_cursor_equal_to_since_seq`：`since_seq=5` 无事件返回 `events=[]`、`next_cursor=5`、`has_more=false`、`next_seq=3`；尾部游标 `since_seq=next_seq` 亦空且不前进。
3. `exact_limit_boundary_has_more_false`：恰 7 条 `limit=7` → 返回 7 条 `has_more=false`、`next_cursor=8`，下一页空且 `next_cursor=8` 不变。
4. `one_past_limit_has_more_true_and_no_skipped_page`：8 条 `limit=7` → 前 7 条 `has_more=true`、`next_cursor=8`，第二页拿到唯一第 8 条 `has_more=false`、`next_cursor=9`。
5. `wait_ms_default_and_zero_return_immediately`：缺省与 `wait_ms=0` 实测均 <1ms（断言 <500ms）立即返回。
6. `wait_ms_invalid_values_rejected_400_and_upper_bound_accepted`：池层 `-1`/`30001`/`"100"`/`true`/`false`/`10.5` 全返回 `invalid_argument` 且 `http_status==400`；`30000` 边界在有事件时立即正常返回不等待；MCP `isError=true` 含 `invalid_argument`；真实 HTTP JSON body 5 种非法 `wait_ms` 全 HTTP 400 且含 `invalid_argument`。
7. `long_poll_wakes_early_when_event_arrives`：`wait_ms=1000`、另一线程 ~100ms 后 `tab_select` 产事件。
8. `long_poll_timeout_returns_after_wait_ms`：5 次连续 `wait_ms=1000` 无事件超时全部落在 `[1000ms, 1300ms]`，返回空且 `next_cursor == since_seq`、`has_more=false`（实测最大约 1013.8ms，余量充足，采用计划首选 1300ms 上界）。
9. `long_poll_does_not_block_same_session_operations`：`Arc<HeadlessPool>` 跨线程，长轮询 `wait_ms=1500` 挂起期间同 session `session_info` 与 `navigate("about:home")` 实测均 <1ms（断言 <500ms），且长轮询随后被 navigate 事件正常唤醒并收到新事件。
10. `session_close_exits_suspended_long_poll_without_hang`：`wait_ms=10000` 挂起 150ms 后关闭 session，线程 A 在 <1500ms 内通过 `recv_timeout` 收到 `Ok` 空结果（`next_cursor == since_seq`、`session_closed=true`），后续同 sid 查询返回 404 `session_not_found`，线程 join 干净退出。
11. `rest_events_wait_ms_end_to_end_and_keep_alive_reuse`：子进程 `aiweb-browserd` 真实 TCP keep-alive socket：`GET /api/v1/events?...&wait_ms=200` HTTP 200 且耗时 >=200ms，响应 `Connection` 非 `close`；同 socket 连续第二次 `wait_ms=100`（验证 URL 数字字符串解析）HTTP 200 耗时 >=100ms；随后同 socket 发 `wait_ms=-1`/`30001`/`abc` 均 HTTP 400 `invalid_argument`；最后再发普通 `events` 请求 HTTP 200 正常复用。
12. `mcp_browser_events_forwards_wait_ms_to_pool_op`：`call_tool_via_pool` 调 `browser_events` 带 `wait_ms`：`wait_ms=100` 超时路径实测 >=100ms 且返回 `structuredContent` 含 `events`/`next_cursor`/`has_more`；有事件路径返回 `next_cursor = cursor + 2`、`has_more=true`（`limit=2` 共 3 条新事件）。
13. `multiple_concurrent_long_polls_all_woken_by_notify_all`：4 个线程同挂 `wait_ms=2000` 长轮询，单次事件 push 后 4 个线程全部在 800ms 内收到含新事件的结果（实测远小于上界），验证 `notify_all` 广播与多读者无饿死。

### 实测计时汇总（本机 Windows，rustc 1.100.1；两次运行区间）

| 指标 | 断言界 | 实测值（两次 `--nocapture` 记录） |
|---|---|---|
| 提前唤醒：从 push 完成到长轮询返回间隔 `wake_after_push` | `< 200ms` | 0.01–0.02 ms（另有总耗时 101.7–104.1 ms，远小于 1000ms 及 800ms 上界） |
| 超时无事件 `wait_ms=1000` 耗时（连续 5 次） | `[1000, 1300] ms` | 第 1 组：`[1009.76, 1013.49, 1008.25, 1004.76, 1011.86]`；第 2 组：`[1006.45, 1000.27, 1013.38, 1013.78, 1013.52]` ms |
| 长轮询挂起期间同 session `session_info` | `< 500ms` | 0.05–0.08 ms |
| 长轮询挂起期间同 session `navigate("about:home")` | `< 500ms` | 0.57–0.61 ms |
| 关闭 session 操作本身耗时 / 长轮询（`wait_ms=10000`）自启动至返回总耗时（150ms 后发起关闭） | close `< 500ms`、长轮询在关闭后 `< 1500ms` | close 0.02–0.03 ms；长轮询总耗时 147.15–147.80 ms（即在关闭发生后约数毫秒退出，远小于 1500ms） |
| REST `wait_ms=200` / `wait_ms=100` 端到端耗时 | `>= 200ms` / `>= 100ms` | 213.74 / 108.71 ms；复测 204.85 / 110.10 ms（同 socket keep-alive 复用成功） |
| `wait_ms` 缺省 / `0` 立即返回 | `< 500ms` | < 1 ms |

## 4. 本地验证汇总

- `cargo test -p aiweb-console --all-targets --offline`：**rc=0，452 passed / 0 failed / 0 ignored**（34 个测试目标全绿，含 `p15_headless_api_tests` 13 个、`p16_parallel_pool_tests` 11 个、`p18_pool_admission_tests` 及新增 `p18_event_longpoll_tests` 13 个）。恢复变异后再次单独复跑 `p18_event_longpoll_tests` 13/13 绿。
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：**rc=0**（无 `assert_eq!(x, true)`）。
- `cargo fmt --all -- --check`：**rc=0**（只对本次改动的文件运行 `rustfmt`）。
- 27 个 `tests/scripts/validate_*.py`（`validate_sec_catalog*.py` 11 个、`validate_supply_chain.py`、`validate_traceability.py`、`validate_wbs*.py` 14 个）逐个 `subprocess.run` 执行：**27/27 rc=0**（修改后与恢复后均核对）。
- `importlib` 加载 `tests/scripts/run_red_green_gate.py`（`__name__ != "__main__"`，不触发 `main()`）调用 `preflight_mutations(Path(worktree), MUTATIONS)`：**98 项 `MUTATIONS`，0 errors**（所有 `fixed` 片段恰匹配 1 次；本包所改文件未被 98 项 `fixed` 片段钉住）。

## 5. 局部变异证伪明细（逐个串行、恢复并核 SHA-256）

变异文件：`apps/aiweb-console/src/headless_pool/ops_observe.rs`。
- 原始（及每次恢复后）SHA-256：**`5487a8b3634f1981aede91b01ad107b629a04bdc208616adae1d73ef696d7f9c`**（每次 `write_bytes(orig_bytes)` 后重算 SHA-256 严格相等断言通过，锚点替换前 `count == 1` 断言通过）。
- 变异方法：Python 脚本直接读写 bytes，只替换目标片段，跑定向 `cargo test -p aiweb-console --offline --test p18_event_longpoll_tests -- --exact <test> --nocapture`（env 带 `CARGO_TARGET_DIR`/`CARGO_BUILD_JOBS=6`），判定标准：`rc == 101` 且输出含 `panicked at` 与 `test result: FAILED` 且**不含** `error[E` / `error: could not compile`；恢复后立即复跑同一测试断言 `rc == 0`。

| # | 变异内容（bytes 替换） | 定向测试 | 红结果（测试内耗时） | 失败信息（断言失败，非编译错/死锁） | 恢复 SHA 核对 + 复跑绿 |
|---|---|---|---|---|---|
| M1 | `next_cursor` 由最后一条 `seq + 1`（空结果 `since_seq`）改为 `entry.next_event_seq` | `next_cursor_paginates_without_loss_and_preserves_next_seq` | `rc=101`（含编译墙钟 41.9s；测试 0.00s） | `left == right failed: left: 26, right: 8`（第 1 页游标被算成全局下一序号） | SHA 一致；`rc=0` |
| M2 | 长轮询 `notifier.wait_for_change(...)` 行改为 `{ let _held_session_lock = slot.lock(); std::thread::sleep(remaining); observed_gen }`（持会话锁睡眠模拟） | `long_poll_does_not_block_same_session_operations` | `rc=101`（含编译墙钟 39.0s；测试 1.50s 即退出，无死锁） | `session_info blocked by long poll` 耗时断言失败（约 1350ms > 500ms），测试正常 panic 结束未挂死 | SHA 一致；`rc=0` |
| M3 | `has_more` 由 `events.len() > limit` 改为 `events.len() >= limit`（恰 `limit` 条时误报更多） | `exact_limit_boundary_has_more_false` | `rc=101`（含编译墙钟 33.8s；测试 0.00s） | `!jbool(&page1, "has_more")` 断言失败 | SHA 一致；`rc=0` |

最终工作树 `ops_observe.rs` SHA-256 仍为上述原始哈希，`git status` 仅包含本包预期文件改动。
