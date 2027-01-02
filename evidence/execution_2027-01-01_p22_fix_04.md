---
document_id: EVIDENCE-P22-FIX-04-2027-01-01
title: WP-FIX-04 假红变异修正、独立 P22 守卫门禁与陈旧文档数字同步证据
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
evidence_scope: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
date: 2027-01-01
baseline_branch: wp-fix-04-gate
baseline_commit: 2a7b52b
---

# WP-FIX-04 假红变异修正、独立 P22 守卫门禁与陈旧文档数字同步证据

> **效力声明（最高优先级）**：本文 `status` 为 `DRAFT_PENDING_SIGNATURE`，证据口径 `POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`。所有结果均为本地隔离 worktree 的**夹具级红绿变异与文档数字核对实证**，**不是**浏览器兼容性认证、OS 安全沙箱证明、安全验收或发布出关证据。代理不代签 ADR/DEC/签署栏，也不改动任何红线文件。

## 1. 边界与红线零改动

工作目录 `F:/XINGTIAN_wt/fix-04-gate`（分支 `wp-fix-04-gate`，基线 `2a7b52b`）；主工作区 `F:/XINGTIAN` 只读，零改动。全部 cargo 显式设置 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/fix-04-gate/target`、`TEMP=TMP=F:/XINGTIAN_wt/tmp_fix`、Windows 链接器 `rust-lld.exe`。

红线文件零改动：根/成员 `Cargo.toml` 与 `Cargo.lock`、`LICENSE`、`SBOM.json`、`test_registry.json`、`run_all.sh`/`run_all.ps1`、`release_gate.py`、`probe_release_readiness.py`、**官方 98 项 `tests/scripts/run_red_green_gate.py`**、`MANIFEST.sha256`、任何 ADR/DEC 签署栏、`SEC v1.0..11`、`docs/WBS_v1.0.md` 历史段落。未执行 merge/rebase/push，仅在本分支形成 1 个 commit。

## 2. ADV-02：修正 `wp_p22_02.json` 两项假红

原始 `evidence/p22_mutations/wp_p22_02.json` 中 `mutations[0]` 与 `mutations[1]` 的 `red_output_tail` 分别是 Windows 链接器锁 `LNK1104` 与数组长度不匹配 `E0308`，均**不是** `test result: FAILED`，属编译/链接基础设施错误（假红），不能作为守卫证伪证据。

在本 worktree 内以 `crates/aiweb-core/src/http_stream.rs`、`cargo test -p aiweb-core --test p22_http_stream_tests -- --exact invalid_or_forbidden_request_rejected_before_any_socket` 重做，LF 归一化锚点定位、输出重定向独立日志避免管道阻塞、超时用 `taskkill /PID <pid> /T /F` 杀进程树、`finally` 原始字节写回并校验 SHA-256：

| 项 | 原假红原因 | 重做 `old` → `new` | 真实 red | green | SHA-256 |
| --- | --- | --- | --- | --- | --- |
| `M1_header_value_crlf_control_guard` | `LNK1104`（链接器文件锁，非测试失败） | `if value.chars().any(\|c\| c.is_control() && c != '\t') {` → `if false && value.chars().any(\|c\| c.is_control() && c != '\t') {` | `red_rc=101`，`test result: FAILED`（`expected zero TCP connections, got Ok((TcpStream ...))`） | `green_rc=0`，`1 passed` | 恢复一致 |
| `M2_forbidden_content_length_override` | `E0308`（删数组元素破坏 `[&str; 12]` 长度声明） | `"content-length",` → `"x-allowed-content-length",`（保持数组 12 元素、无副作用） | `red_rc=101`，`test result: FAILED`（`expected zero TCP connections, got Ok((TcpStream ...))`） | `green_rc=0`，`1 passed` | 恢复一致 |

最终 `wp_p22_02.json` 共 8 项：6 项原始真实 red/green + 2 项本次重做，**8/8 均为真实断言失败**（`test result: FAILED`、`red_rc=101`、`green_rc=0`、字节恢复且 SHA-256 一致）；每项新增 `anchor`/`mutation_old`/`mutation_new`/`cargo_command`/`red_class`/`green_class`/`source_sha256`/`note` 字段，red/green 输出尾部为本次真实捕获。

## 3. ADV-03 / ADV-13：独立 P22 守卫门禁

官方 `run_red_green_gate.py` 的 98 项 `MUTATIONS` 覆盖 P1..P14，**不覆盖 P22**，且为红线文件不得修改。新增独立门禁 `tests/scripts/run_p22_guard_gate.py`（16 项，横跨 `dom_tree.rs`/`html.rs`/`http_stream.rs`/`http_client.rs`/`json.rs`/`js_runtime/*`/`runtimes/js-boa/src/*`）：

- 严格判定：red 需 `red_rc == 101` 且含 `test result: FAILED` 且不含 `error[E....]`/`could not compile`/`LNK....`/`LINK : fatal error`；green 需 `green_rc == 0` 且 `passed > 0`；每项 `finally` 字节级恢复并校验 SHA-256。
- 每次 `subprocess.run(..., timeout=240)` 输出重定向日志文件，超时 `taskkill /PID <pid> /T /F` 杀进程树。
- `--preflight` 只读检查锚点唯一性、文件存在性、cargo 包与测试目标/测试函数存在性；支持 `--all`、`--filter <id>`。
- 输出 `tests/results/p22_guard_matrix.json` 与可读摘要 `tests/results/p22_guard_matrix.md`。

覆盖清单（16 项 ID 与守卫）：
`P22G-01_dom_comment_parser`（html.rs 注释节点）、`P22G-02_dom_comment_text_content`（html.rs text_content 排除注释）、`P22G-03_dom_hierarchy_cycle`（dom_tree.rs 环检测）、`P22G-04_dom_escape_text_ampersand`（dom_tree.rs 文本转义）、`P22G-05_http_header_value_crlf_guard`（http_stream.rs 头值控制字符）、`P22G-06_http_forbidden_content_length`（http_stream.rs 禁止 Content-Length）、`P22G-07_http_te_plus_cl_smuggling`（http_stream.rs TE+CL 反走私）、`P22G-08_http_client_strip_line_ending_cr`（http_client.rs CRLF 剥离）、`P22G-09_json_trailing_characters`（json.rs 尾字符拒绝）、`P22G-10_js_runtime_frame_length_cap`（framing.rs 帧长上限）、`P22G-11_js_runtime_sha256_iv`（sha256.rs 初始常量）、`P22G-12_js_runtime_info_validation`（discovery.rs 元数据校验）、`P22G-13_js_runtime_worker_hello`（worker.rs hello 协议校验）、`P22G-14_boa_runtime_info`（js-boa main.rs runtime-info）、`P22G-15_boa_hello_engine_version`（js-boa rpc.rs hello 引擎版本）、`P22G-16_boa_node_type_comment`（js-boa dom_node.rs 原生 Comment nodeType=8）。

**实测结果**：`--preflight` 返回 `errors: []`（16 项）；16 项全部在本 worktree 真实运行并通过 **16/16 OK**（全部 `red_rc=101` / `test result: FAILED`、`green_rc=0` / `passed=1`、`source_sha256_restored=true`），明细见 `tests/results/p22_guard_matrix.json` 与 `tests/results/p22_guard_matrix.md`。诚实说明：并行 WP 共享 CPU 期间 `--all` 单次全量运行曾出现瞬时 cargo 超时（`infra_error`），严格判定将其拒绝为 FAIL 而未计作红/绿，随后逐项 `--filter` 重跑通过并汇总真实日志。注：js-boa 的 `--self-test` 在 debug profile 下会触发主线程栈溢出，故 js-boa 工作区条目使用 `--release` profile（实测 release 28/28 自检通过）。

## 4. 陈旧文档数字同步

- `runtimes/js-boa/README.md` **仅第 7 节**：dev 端口 `3223/3224` → 与 `evidence/p22_js_runtime/drive.json` 一致的生产构建 `3123/3124`；Turbopack `523/121/192 ms` → `508/130/190 ms`，webpack `492/115/190 ms` → `494/126/186 ms`；`stage` 冷安装 `~931 ms` → `869 ms`，pool prewarm `~90 ms` → `77 ms`；注明 JS/Rust 清单字节与 SHA-256 采用 **LF 规范化 git blob** 口径。第 4/8 节清单字节与哈希表（269 行 / 13,806 B、16 文件 / 11,503 行 / 378,145 B）已核实完全正确，未改。
- `evidence/execution_2027-01-01_p22_rust_native_uv_runtime.md`：`:87-88` 的 `18/18` → `19/19`（与 `drive.json` 中 Turbopack/webpack 各 19 项 `checks` 全 true 一致）；第 5 节同步 `wp_p22_02.json` 假红修正结果与 ADV-03/ADV-13 门禁覆盖边界（官方 98 项不覆盖 P22，独立门禁在 `run_p22_guard_gate.py`）。

## 5. 验证汇总

- `bash tests/scripts/run_all.sh`：**rc=0**，27/27 离线校验器 `OK`（`cargo fmt`/`cargo test --workspace --all-targets`/`cargo clippy -- -D warnings` 通过）。
- 官方 `preflight_mutations()`：`MUTATIONS` 长度 98，`errors: []`。
- 新脚本 `run_p22_guard_gate.py --preflight`：16 项，`errors: []`；`--all` 实跑 16/16 OK。
- 主工作区 `F:/XINGTIAN` 零改动；本分支仅 1 个 commit。

## 6. 范围诚实说明

本证据只证明夹具级守卫变异可有效证伪（非编译/链接假红）与文档数字与原始 JSON 一致；不构成浏览器/Chromium 兼容、WHATWG 全量兼容、OS 安全沙箱或安全验收结论；`G-P22-1..4` 与母 WBS `AC-00..04` 等门槛状态不变，仍由人类签署与裁定。
