# P18-01 执行证据：全局准入闸、加权公平、操作级软 deadline、池级资源账本与截图缓冲预算

- 分支：`wp-p18-admission`（提交后 HEAD 见 `git rev-parse HEAD`）
- worktree：`F:/XINGTIAN_wt/p18-admission`（基线 `dev` `938f3e2`）
- 独立 target：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-admission`（`CARGO_BUILD_JOBS=6`，cargo 全部 `--offline`）
- 范围：`P18-01`（`docs/plans/Post_P16_Development_Plan_v1.0.md` §3.2、§6.1、§8.1、§9、§10.2）。
- 红线自检：未改任何 `Cargo.toml`、`Cargo.lock`、`LICENSE`、`SBOM.json`、`test_registry.json`、SEC 文件、`run_all.sh`/`run_all.ps1`、`run_red_green_gate.py`、`MANIFEST.sha256`、README、`crates/aiweb-core/src/resource_limits.rs`；未创建 `verified_execution.json`；`tests/results/red_green_matrix.json` 零 diff；`CANONICAL_OPS` 数量（31）与顺序逐字未变；未运行 `run_red_green_gate.py` 主入口或 `sync_isolated_worktree`/`main`；未修改主工作区 `F:/XINGTIAN`；未 push。禁用 `rm -rf`（测试无磁盘临时目录残留；变异脚本在系统内存/stdin 执行，不遗留文件在仓库内）。

## 1. 设计与接口

### 1.1 全局准入闸（`headless_pool/admission.rs`）

- 纯 `std`：`Mutex<AdmissionState>` + `Condvar` 计数许可信号量，**不是全局大锁，也不恢复全局单 actor/worker**。拿到许可的调用线程直接在 `HeadlessPool::execute_caught` 内执行 `PoolOperationPlugin::execute`，许可仅在进出队瞬间持锁更新整数与队列。
- 默认 `AdmissionConfig`（`Default`）：
  - `max_in_flight = 16`（全局并发执行许可数，自动下限 1）
  - `max_pending = 256`（全局排队中请求上限，不含在途执行；`0` 表示不排队、无空闲许可即拒绝）
  - `max_per_session_pending = 128`（每 `session_id` 排队 pending 上限，防同会话慢任务堆积；`0` 表示该会话不排队）
  - `command_timeout_ms = 30_000`（`COMMAND_TIMEOUT_SECS * 1000`，请求到达至执行完成的总软预算）
  - `queue_timeout_ms = 30_000`（准入排队 Condvar `wait_timeout` 上限，实际等待上限为 `min(command_deadline, now + queue_timeout_ms)`）
  - 所有超时配置 clamp 到 `1..=3_600_000` ms，避免 `Instant + Duration` 溢出。
- 向后兼容配置方式（`HeadlessPool::new()` / `Default` 签名完全不变）：
  - builder setter：`HeadlessPool::new().with_admission_config(cfg) -> Self`
  - `HeadlessPool::admission_config(&self) -> AdmissionConfig`
  - `AdmissionConfig` 链式方法：`with_max_in_flight`、`with_max_pending`、`with_max_per_session_pending`、`with_command_timeout_ms`、`with_queue_timeout_ms`
  - 每次请求可选参数覆盖：`tenant`（字符串标签，缺省 `"default"` 全部归入同一默认租户，保持默认 FIFO 语义）、`weight` 或 `tenant_weight`（1..=64，缺省 1）、`command_timeout_ms` 或 `timeout_ms`（正整数毫秒，覆盖默认总软预算）。
- 加权公平排队：按 `tenant` 分桶维护 FIFO 队列，许可释放（或扩容配置变更）时用 **Smooth Weighted Round-Robin**（按各非空租户 `weight` 累加 `current_weight`、选最大者减总权重、弹出队首 ticket）挑选下一就绪 waiter。权重 2:1 的确定性发放序列近似 `A,A,B` 循环，无饿死。到期 ticket 在派发时统一清理并标记 `TICKET_EXPIRED`（或 waiter 自己在 `wait_timeout` 超时分支移除），唤醒使用 `notify_all`，无丢失唤醒。
- 嵌套/重入防死锁：`ADMISSION_DEPTH` 线程局部计数器配合 RAII `ExecutionContextGuard`。持有外层许可的线程（如 `batch` 内部调用 `self.execute(step)` 或自定义插件递归调用 `pool.execute`）直接复用外层许可与外层 deadline 执行内层插件，**不再申请第二个许可**，因此 `max_in_flight = 1` 时跑 10 步 `batch` 也不自死锁。注释与专项测试覆盖。
- RAII 与 panic 安全：`AdmissionPermit` 在 `Drop` 中递减 `in_flight` 并触发 `dispatch_locked` 移交释放出的容量（移交时直接把 `in_flight` 计数转给被选中 ticket，不留空闲缝隙）、`notify_all`。插件 panic 时 guard 在 unwind 途中释放许可，外层 `execute` 的 `catch_unwind` 捕获并返回 `internal_engine_panic`（500），许可零泄漏。

### 1.2 错误码与 REST / WebDriver / MCP 映射

| 场景 | `PoolError.code` | `http_status` | `retryable` |
|---|---|---|---|
| 全局队列满或每会话 pending 满 | `pool_overloaded` | **429** | `true` |
| 准入排队超 deadline | `command_timeout` | **504** | `true` |
| `wait` 操作协作式软超时 | `command_timeout` | **504** | `true` |
| 纯计算/socket IO 在软预算后才完成（结果被丢弃） | `command_timeout` | **504** | `true` |

- `error.rs::default_http_status` 新增 `"pool_overloaded" => 429`、`"command_timeout" => 504`。
- REST（`headless_api.rs::error_response`）直接使用 `err.http_status` 输出 429/504 JSON，body 含 `error.code`、`http_status`、`retryable`、`hint`。HTTP `reason_phrase` 已含 `429 => "Too Many Requests"` 与 `504 => "Gateway Timeout"`。
- WebDriver `pool_error_to_w3c`：`pool_overloaded` → `("unknown error", 429)`，`command_timeout` → `("timeout", 500)`（与既有 W3C `timeout` 映射一致）。
- MCP：`call_tool_via_pool` / `format_tool_error_result` 对二者均返回 `isError:true`，`structuredContent.error` 携带完整结构化错误 JSON，绝不 panic、绝不抛 JSON-RPC 协议错误（已有测试覆盖）。

### 1.3 操作级超时：软 deadline 语义与硬取消边界（诚实声明）

`caps.rs` 保留 `command_timeout_secs = 30`，新增 `limits.admission_permit_limit_default` / `admission_max_pending_default` / `admission_max_per_session_pending_default` / `screenshot_intermediate_budget_bytes` 以及顶层 `command_deadline_model` 对象：

- `semantics = "soft_deadline_no_thread_preemption"`、`hard_cancellation_supported = false`。
- **硬取消边界**：纯 `std` 无法安全强杀已在线程上运行的纯计算或阻塞 socket IO，本实现**绝不宣称硬抢占或已杀线程**。
- **实际执行机制**：
  1. 排队等待：Condvar `wait_timeout` 按剩余队列/deadline 预算等待，超时即返回 `command_timeout`。
  2. 协作式长等待 `wait` op（`ops_nav.rs::op_wait`）：每轮循环检查线程局部 `current_command_deadline()`，到达 deadline 立即返回 `command_timeout`；未到时把单次 sleep 上限收紧到剩余预算（毫秒），因此超时可及时返回而不必等满 `time_ms`。
  3. 正在执行的不可中断纯计算/socket IO：由 `execute_caught` 在执行完毕后检查 `Instant::now() > deadline`；若超预算且插件返回 `Ok`，丢弃结果并返回 `command_timeout`（504），调用线程自然结束本次执行并通过 RAII 释放许可。上游 HTTP 抓取另受 `HttpFetcher::timeout_ms`（默认 5000ms，内部已有 connect+read 总预算与 socket read timeout 收紧）约束；为避免并发修改同会话共享 `transport.timeout_ms` 引发竞态，未在 op 执行期改写共享 fetcher 字段。此边界已在 `command_deadline_model.boundary_note` 与错误 `hint` 中写明。

### 1.4 独立池级资源账本（`headless_pool/resource_budget.rs`）

不读取任何 OS RSS/PSS/cgroup，也**绝不调用或修改 `resource_limits.rs`**。账本由原子计数器维护 admission 仪表与累计事件；会话数/tab 数在查询时按锁纪律（先 `lock_dir` 克隆 slot Arc、释放目录锁后逐个锁 session，绝不同时持有目录锁与 session 锁）读取实时值。

公开接口（`HeadlessPool` 方法 + `headless_pool` 导出类型）：

```rust
pub fn pool_admission_metrics(&self) -> crate::headless_json::JsonValue
pub fn pool_admission_snapshot(&self) -> PoolAdmissionMetrics
```

- 注意：项目 JSON 类型是**自研零依赖** `crate::headless_json::JsonValue`（非 `serde_json`）。
- JSON / 结构体字段：`session_count`、`tab_count`、`in_flight`、`peak_in_flight`、`permit_limit`、`queued`、`peak_queued`、`max_pending`、`max_per_session_pending`、`command_timeout_ms`、`queue_timeout_ms`、`admitted_total`、`completed_total`、`completed_error_total`、`rejected_total`（`rejected_queue_full_total + rejected_session_pending_total`）、`rejected_queue_full_total`、`rejected_session_pending_total`、`queue_timeout_total`、`execution_timeout_total`、`timeout_total`（两类超时之和）。
- 只读诊断 REST 端点（非 canonical op，不进 `CANONICAL_OPS`）：`GET /api/v1/pool_metrics` 返回 200 `{ok:true, ...metrics}`，非 GET 返回 405；已放在 Origin 防 DNS-rebinding 检查之后。

### 1.5 `op_screenshot` 去 128MB 中间缓冲放大重构

原实现先 `paint_to_bgra(layout, effective_scroll, draw_w, draw_h)`（最大 4000×8000 BGRA ≈ 122 MiB）再 `nearest_neighbor_downsample` 到新 Vec。现改为 `render_scaled_screenshot_bgra`（`ops_observe.rs`）：

- 目标尺寸规则完全不变：`out_w = min(draw_w, max_width)`，`draw_w > max_width` 时 `out_h = max(1, round(draw_h * max_width / draw_w))`，否则 `out_h = draw_h`；`max_width` 仍 clamp 在 `64..=4000`（导出常量 `SCREENSHOT_MAX_WIDTH_LIMIT = 4000` 并文档化硬上限）。
- 按**源行分块 strip** 渲染：每块最多 `SCREENSHOT_STRIP_TARGET_BYTES / (draw_w * 4)` 源行（目标单块 ≤ 4 MiB，例如 `draw_w=4000` 时 262 行 ≈ 4.0 MiB），以 `paint_to_bgra(layout, effective_scroll + sy0, draw_w, strip_rows)` 绘制源行区间 `[sy0, sy0 + strip_rows)`。利用 `nearest_neighbor` 逆映射 `y ∈ [ceil(sy*out_h/draw_h), ceil((sy+1)*out_h/draw_h))` 把 strip 内源行直接拷贝/采样进最终 `out_w × out_h` 输出缓冲（`out_w == draw_w` 时整行 `copy_from_slice` 快路径）。上一块 strip 离开循环作用域释放后才分配下一块，峰值中间像素 Vec 只有**一个 strip（≤4 MiB 级）**，远低于 16 MiB 预算上限 `SCREENSHOT_INTERMEDIATE_BUDGET_BYTES`。
- 被替换后不再使用的私有 helper `util::nearest_neighbor_downsample` 已删除（全仓 grep 无其他调用）。
- 预算计数钩子（供集成测试/外部 harness 直接断言）：
  - `HeadlessPool::last_screenshot_intermediate_peak_bytes(&self) -> u64`（线程局部记录**当前调用线程最近一次** screenshot 的单个中间像素缓冲峰值字节数，不受多线程并发截图交叉污染）。
  - `SCREENSHOT_INTERMEDIATE_BUDGET_BYTES = 16 * 1024 * 1024`（公开常量）。
- 正确性证明：新增单元测试 `strip_render_matches_full_bgra_reference_pixel_for_pixel` 在 3 组缩放/滚动参数（含多 strip 跨界文本与边框）下断言 strip 渲染结果与“全尺寸 `paint_to_bgra` + 原始最近邻公式”逐字节完全相等；原有 `p15_headless_api_tests` 截图尺寸/highlight SHA 差异测试全部原样通过。

## 2. 新增测试与质量门实测

### 新增测试（共 24 个：23 个集成 + 1 个单元）

- `apps/aiweb-console/tests/p18_pool_admission_tests.rs`：**23 个**（≥16 要求）：
  - 默认参数与 `CANONICAL_OPS` 31 项精确数组顺序钉值、`caps` 软超时模型声明（1）
  - 并发 64 请求：默认 16 许可下 `peak_concurrency <= 16` 且 `>=4`（证明并行非串行）、自定义 8 许可下 `<=8`、4 线程 4 许可并发墙钟证明非大锁（3）
  - 全局队列满（`max_pending=2`、不同 `session_id` 隔离每会话上限）快速 429 `pool_overloaded` 与分原因账本计数；每会话 pending 上限独立生效且其他会话仍能入队（2）
  - REST 429 + WebDriver 映射；MCP 429 过载与 `wait` 超时均 `isError:true`（2）
  - 队列等待 deadline 80ms 超时 504；`wait` 按请求 `timeout_ms` 与池级 `command_timeout_ms` 配置超时；纯计算超预算后软超时丢弃结果且许可恢复、后续请求成功（4）
  - 权重 2:1 加权公平 900ms 多线程吞吐比（断言宽松确定性界 `1.4..3.5` 且双租户样本充足）；缺省 weight=1 无饿死（2）
  - panic 串行 12 次 + `catch_unwind` 多线程争用下许可全恢复（2）
  - 单许可 `batch` 10 步、多线程小许可并发 `batch`、自定义插件重入 `pool.execute` 均不死锁（3）
  - 截图峰值中间缓冲 ≤16 MiB（且 ≤5 MiB 级 strip）与 PNG IHDR 宽高精确匹配；`max_width=999999` 硬上限 4000 + `full_page`/`highlight_refs` 预算；账本 session/tab 计数与 `/api/v1/pool_metrics` REST 方法/GET 校验；错误码默认 HTTP 映射（4，其中与上文分项合并共 23 项）
- `ops_observe.rs` 内新增 1 个 strip 逐像素一致性单元测试。所有断言无 `assert_eq!(x, true)`。

### 包级测试、静态检查与治理门禁

环境：`export CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-admission CARGO_BUILD_JOBS=6`。

| 检查 | 实测结果 |
|---|---|
| `cargo test -p aiweb-console --all-targets --offline` | **rc=0，439 passed / 0 failed**（含全部 P15/P16/P17 契约、池与 WebDriver/MCP 测试，无旧测试改动） |
| `cargo test -p aiweb-core --all-targets --offline` | **rc=0，617 passed / 0 failed** |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | **rc=0** |
| 改动 `.rs` 经 `rustfmt --edition 2021` + `cargo fmt --all -- --check` | **rc=0** |
| 27 个 `tests/scripts/validate_*.py` 逐一实跑 | **27/27 rc=0** |
| `python tests/scripts/release_gate.py` | **rc=4**（符合无真实签署证据预期） |
| `importlib.util` 调 `preflight_mutations(Path(worktree), m.MUTATIONS)`（只读） | **98 项，0 errors**；自行核对 98 项 `fixed` 片段 LF 规范化后 `count == 1` 全部满足（0 个异常） |

## 3. `p16_bench` 并发加速比实测

命令（无额外 CLI 参数，脚本固定输出单个 JSON；先确保 `--bins` 构建 `aiweb-browserd`）：

```bash
cargo build -p aiweb-console --bins --example p16_bench --offline --release
cargo run -p aiweb-console --example p16_bench --offline --release
```

实测输出（原样 JSON 另存于 worktree 外 `F:/XINGTIAN_wt/p18_admission_p16_bench.json`，不入库）：

```json
{"loopback_only":true,"seq_32_nav_extract_ms":58.4,"par_32_nav_extract_wall_ms":15.9,"parallel_speedup_vs_seq":3.7,"fast_nav_while_slow_600ms_fetch_ms":2.5,"slow_still_running_when_fast_nav_done":true,"session_info_during_1200ms_wait_ms":0,"snapshot_during_1200ms_wait_ms":0.3,"wait_still_running_when_fast_ops_done":true,"thousand_session_info_us":2894,"http_close_100_ms":79.1,"http_close_errors":0,"http_keepalive_100_ms":11.4,"http_keepalive_tcp_connections_used":1,"http_keepalive_failures":0}
```

- **4 会话并发加速比 `parallel_speedup_vs_seq = 3.7x`**（要求 **≥2.5x**，且不低于 P16 基线 3.3x）。`seq_32_nav_extract_ms=58.4ms`，`par_32_nav_extract_wall_ms=15.9ms`。默认 16 许可未把池锁回串行，1000 次轻量 `session_info` 总耗时仅 2894µs（约 2.9µs/次），准入信号量开销极小。

## 4. 局部变异证伪（4/4 通过严格红绿闭环）

方法：每个变异独立串行执行；先备份目标源文件原始 bytes 并计算 SHA-256，断言待替换片段在原 bytes 中 `count == 1`；写入 mutant 后定向运行 `cargo test -p aiweb-console --test p18_pool_admission_tests --offline <test_name> -- --exact`；检查 `rc == 101`、输出含 `panicked at` 与 `test result: FAILED` 且**不含** `error[E` 或 `error: linking`（排除编译/链接失败冒充红）；`finally` 恢复原 bytes 并核对 SHA-256 与原始完全一致；再复跑同一 `--exact` 测试确认绿 `rc=0`。原始 JSON 记录存于 `F:/XINGTIAN_wt/p18_admission_mutations_final.json`（worktree 外）。

| # | 变异说明 | 修改文件 | 定向测试 | 红 rc / 失败性质 | 恢复 SHA-256 | 绿 rc | 原文件 SHA-256 |
|---|---|---|---|---|---|---|---|
| 1 | 准入闸改为无条件直接放行（`if true { return Permit{core:None} }`，不占用也不限制许可计数） | `admission.rs` | `concurrency_64_requests_respects_custom_permit_limit_8` | **101**，断言失败（`:345` `peak_seen <= 8` 不成立，64 并发无限制同时执行）；无编译/链接错误 | 完全一致 | **0** | `774f4d5803caa82f9a92c10edba0231a3df9473736907a1b929787750958910d` |
| 2 | 删除全局队列深度上限 `if state.queued_count >= state.config.max_pending { ... }` 检查块 | `admission.rs` | `global_queue_limit_rejects_fast_with_pool_overloaded_429` | **101**，断言/期望失败（`:409` `.expect_err("expected pool_overloaded")` 未得到拒绝而 panic）；无编译/链接错误 | 完全一致 | **0** | 同上 `774f4d58…910d` |
| 3 | 截图 strip 行数上限改为 `draw_h`（恢复单次全尺寸 `draw_w × draw_h` 中间 BGRA 缓冲分配） | `ops_observe.rs` | `screenshot_intermediate_buffer_budget_and_png_ihdr_dimensions` | **101**，断言失败：`intermediate peak 30720000 exceeded 16 MiB budget`（30.72MB > 16MiB）；无编译/链接错误 | 完全一致 | **0** | `cab46cfb39a8034c5e23d5ac5a8c65f9b2ff4267d683d5e94cc388b91d849ad9` |
| 4 | `release_core` 删除 `state.in_flight = state.in_flight.saturating_sub(1)`（permit Drop 不归还许可计数） | `admission.rs` | `pure_compute_overrun_soft_deadline_marks_timeout_and_releases_permit` | **101**，断言失败（`:625` `in_flight == 0` 实际为 1）；无编译/链接错误 | 完全一致 | **0** | `774f4d5803caa82f9a92c10edba0231a3df9473736907a1b929787750958910d` |

注：变异 #3 首次跑批遇到 Windows MSVC 偶发 `LNK1104`（测试 `.exe` 被外部短暂占用导致链接失败，`error: linking`），该轮未被计为有效红；恢复 SHA 校验通过后改用等价且保留常量引用的 mutant 表达式单独重跑，得到干净的断言失败 `rc=101`（`intermediate peak 30720000 exceeded 16 MiB budget`）与恢复后绿 `rc=0`。变异完成后已再次全量核对 clippy、`cargo fmt --all -- --check`、23/23 准入集成测试及 98 项 `preflight_mutations` 0 错。
