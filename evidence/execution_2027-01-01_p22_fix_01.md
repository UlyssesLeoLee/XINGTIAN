---
document_id: EVIDENCE-P22-FIX-01-2027-01-01
title: WP-FIX-01 对抗式审核 BLOCKER ADV-01 及 IPC 边界缺陷修复实测证据
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
evidence_scope: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
date: 2027-01-01
baseline_commit: 2a7b52b
branch: wp-fix-01-ipc
worktree: F:/XINGTIAN_wt/fix-01-ipc
---

# WP-FIX-01 对抗式审核 BLOCKER ADV-01 及 IPC 边界缺陷修复实测证据

> **效力声明（最高优先级）**：本文 `status: DRAFT_PENDING_SIGNATURE`、`document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`。仅记录本地工程实测与红绿变异证伪，**不是**安全验收、**不是**发布出关证据、**不代签**任何 ADR/DEC/SEC/MANIFEST 文件；主工作区 `F:/XINGTIAN` 零改动，未 merge/rebase/push。

## 1. 修复清单

| 缺陷 | 文件与位置 | 修复内容 |
| --- | --- | --- |
| ADV-01 (BLOCKER) | `runtimes/js-boa/src/rpc.rs:run_serve`、`runtimes/js-boa/src/main.rs`、`crates/aiweb-core/src/js_runtime/worker.rs:shutdown` | 取消所有 `std::process::exit(0)`；EOF、帧错误、write_frame 失败、shutdown break 全部经 `'serve` 循环统一出口执行 `host::clear_context_locals(); rt.ctx.take(); drop(rt);` 后 `return 0`（main 正常返回）；`JsWorkerHandle::shutdown` 改为 `Result<(), String>`，非零退出码/信号终止/超时 kill 均判为 `js_runtime_abnormal_exit` / `js_runtime_shutdown_timeout` 错误。同步更新 8 处测试调用点。 |
| ADV-07 | `runtimes/js-boa/src/rpc.rs` write_frame 分支 | 响应序列化 > 32 MiB 时回 `response_envelope_err(id, "js_frame_too_large")` 并继续循环，worker 保持存活；父端不再见 `js_runtime_disconnected: eof`。 |
| ADV-08 | `crates/aiweb-core/src/js_runtime/worker.rs:spawn` | 新增 `ALLOWED_SERVE_ARGS = &["--serve"]` 与 `validate_serve_args`；空 `serve_args` 默认 `--serve`，其余返回 `js_runtime_invalid_serve_args`，**不派生子进程**，阻断 `--self-test <任意路径>` 注入。其它 `RuntimeManagerConfig` 字段语义不变。 |
| ADV-12 时间参数 | `runtimes/js-boa/src/rpc.rs:time_param`、`runtimes/js-boa/src/engine.rs:MAX_TIME_MS` | `budget_ms` / `pump_ms` / `ms` > 60,000 ms 或非 u64 一律拒绝并返回错误帧（`js_runtime_time_budget_exceeded` / `js_runtime_invalid_time_param`），worker 存活；`engine::pump` 内 `ms.clamp(1, MAX_TIME_MS)` 作纵深防御；定时器/AbortSignal.timeout 延迟同样 clamp 至 60,000 ms。 |
| ADV-12 配额 | `runtimes/js-boa/src/timers_native.rs`、`events_native.rs`、`host.rs` | `MAX_TIMERS = 10_000`、`MAX_LISTENERS = 10_000`；超限返回 JS 异常 `timer/listener quota exceeded (10000)`，已有定时器与监听器不受影响；`LISTENER_COUNT` 与 `clear_context_locals` 同步。 |
| ADV-12 streams | `runtimes/js-boa/src/streams.js` | `reader.closed` 在 `close`/`error`/`cancel`/`releaseLock` 时均结算（附带内部 `.catch` 避免无监听时污染 rejection 计数）；`pipeTo` 实现逐块写入 `WritableStream` 与错误/close 传递；`tee` 实现共享游标保序双分支缓冲，两分支各自独立读取同一源序列。 |
| ADV-12 帧校验 | `runtimes/js-boa/src/rpc.rs` | 非对象根 JSON 帧回 `js_frame_invalid_root`、缺失/非 u64 `id` 回 `js_frame_invalid_id`（均 id=0 标准错误帧）；不再将 `[]`/`123`/`null` 当作 `method=""`。 |
| ADV-15 | `runtimes/js-boa/src/selftest.rs` | 新增 `wait_settled(timeout, settle_polls, tick)` + `pump_and_run_jobs`：`r.text()`、首轮 fetch 与 rejection 轮询均改为每片泵+排微任务、连续 N 次稳定确认与有限重试。 |

## 2. 实测命令与结果

统一环境：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/fix-01-ipc/target`、`TEMP=TMP=F:/XINGTIAN_wt/tmp_fix`、`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="$(rustc --print sysroot)/lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe"`。

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check`（根工作区 + `runtimes/js-boa`） | 均 `0` |
| `cargo clippy --release --offline --all-targets -- -D warnings`（根工作区 + `runtimes/js-boa`） | 均 `0` |
| `cargo build --release --offline --locked`（根 + `runtimes/js-boa`） | 均 `0` |
| `cargo test --release --offline --locked`（根） | `0`（全量通过） |
| `cargo test -p aiweb-core --offline --test p22_js_runtime_tests` | `0`，`27 passed; 0 failed` |
| `cargo test --release --offline --locked`（`runtimes/js-boa`） | `0`；新增 `runtimes/js-boa/tests/adversarial_ipc_tests.rs` 7/7 通过：`adv01_init_page_shutdown_and_eof_exit_zero`、`adv07_oversized_response_frame_returns_error_and_keeps_worker_alive`、`adv08_serve_args_injection_rejected_without_spawning`、`adv12_huge_time_params_rejected_without_hang`、`adv12_malformed_frames_and_ids_rejected`、`adv12_timer_and_listener_quotas_enforce_bounds`、`adv12_streams_closed_pipe_to_and_tee` |
| `xt-js-runtime.exe --self-test <out.json>` × 5 | 5/5 `rc=0`，`passed=true checks=28 failures=0` |

无挂死进程：所有测试子进程由 `RawServe::wait_exit` 超时 kill+wait，或 `JsWorkerHandle::drop/shutdown` 回收。

## 3. 新 LF 口径 JS 清单数字（供主会话同步 `runtimes/js-boa/README.md`）

`core.autocrlf=true` 检出下 `selftest.rs` 报告的是工作树原始字节（含 CRLF）；下表为 **LF 口径（git blob 字节）**，供主会话同步 README：

| 项目 | 基线 LF | 修复后 LF |
| --- | --- | --- |
| `runtimes/js-boa/src/bootstrap.js` | 126 行 / 7,118 B | 126 行 / 7,118 B（未改） |
| `runtimes/js-boa/src/streams.js` | 143 行 / 6,688 B | **253 行 / 10,643 B** |
| `js_glue_total` | 269 行 / 13,806 B | **379 行 / 17,761 B** |
| `js_glue_sha256`（`streams.js + \0 + bootstrap.js`，LF） | `d80470d416a3d88a394805aec6e5fe5af915e5c10415cc780174c4d6bec79ffb` | **`8cd918046d84f77d231b343b6c9f8be225ba6fde985c3cc230bcd4d376fd259d`** |
| `sitecustomize_sha256`（未改） | `16508b9f0b101579e9d2abf00096fcc41e09f5c5ea3ee959faa2e1caaa8a3185`（CRLF 检出）/ `44471efe4c9ec170fb31c467463fdd7483696811e369fd1a463a9a5c7eeaee81`（LF blob） | 不变 |

`selftest.rs` 内无硬编码行数/字节/SHA-256 断言（全部由 `engine::STREAMS_JS` / `engine::BOOTSTRAP_JS` 动态计算并输出），故无需更改断言常量。

## 4. 红绿变异证伪

归档见 `evidence/p22_fix_mutations/wp_fix_01.json`（6 项，均 `red rc=101` 且输出含 `test result: FAILED`，原始字节恢复 SHA-256 一致，`green rc=0`）。覆盖 ADV-01 清理、ADV-07 错误帧码、ADV-08 serve_args 白名单、ADV-12 非对象根拒绝、定时器配额、streams `reader.closed` 结算。

## 5. 未解决边界与诚实声明

- `serve_args` 白名单只防 `RuntimeManagerConfig::serve_args` 注入；能直接执行 `xt-js-runtime.exe` 的本地用户仍可直接调用 `--self-test <路径>`（未改变进程 OS 权限，故未在 main.rs 限制输出目录）。
- `tee()` 为保序共享缓冲的基本可用实现：单分支消费远快于另一分支时共享缓冲会增长（无背压上限），且未实现完整 WHATWG `ReadableStream` 背压/取消语义。
- `pipeTo` 覆盖逐块写入、close 与错误传递，未完整实现 `preventCancel` / `preventClose` / abort 算法全部分支。
- `MAX_TIMERS` / `MAX_LISTENERS` 为每进程线程本地配额（10,000），不是资源配额系统；`MAX_TIME_MS = 60_000` 为 RPC 拒绝阈值与 pump 上限。
- `JsWorkerHandle::shutdown` 签名由 `()` 变为 `Result<(), String>`，属 crate 公开 API 变更；本仓调用点已同步，外部消费者需处理返回值。
