---
document_id: AIPWE-P15-EVD-WD-001
title: P15 D3 WebDriver 兼容层与文档契约执行证据
date: 2026-12-31
status: DRAFT_PENDING_SIGNATURE
---

# P15 D3 WebDriver 兼容层与文档契约执行证据

> 本证据只记录分支 `wp-p15-webdriver-docs`（worktree `F:/XINGTIAN_wt/p15-docs-compat`，基点 `247e05c`）在本地可复现的夹具/单元级测试与变异证伪结果。**不构成安全验收、不构成 Chromium/Chrome 兼容声明、不表示 G-P15-1..4 门槛达成**（门槛全部 `achieved=false`、`evidence_file=null`）。`tests/results/test_registry.json` 的 56 项计划测试保持 `未执行`，不创建 `verified_execution.json`，`release_gate.py` 保持 `rc=4`（BLOCKED）。所有会话/Cookie/事件仅存内存，重启丢失，`NOT durable audit evidence`；公网默认关闭（`EgressPolicy::LoopbackOnly`），`https://` 以 `https_tls_unsupported_pure_std` 拒绝。

## 1. 交付文件范围（互斥所有权内）

1. `apps/aiweb-console/src/webdriver_compat.rs`：实现 `PoolCaller` trait（含 `HeadlessPool` 与 `&T` 委托实现）、`pool_error_to_w3c` 纯函数、`handle_webdriver_request` 与 `handle_webdriver_with`；标准 `{value}` 包络、`alwaysMatch`/`firstMatch` 合并、`aiweb:*` 能力提取、无二次映射表的 `sessionId`、元素键 `element-6066-11e4-a52e-4f735466cecf`、纯 std 本地 `percent_decode_segment`（不依赖本分支尚未实现的 `headless_http::percent_decode` 桩）、全部字段防御性解析（缺字段返回 500 `unknown error`，绝不 unwrap panic）。对 JS `execute/sync`/`execute/async`、`element/{el}/value`/`clear`、窗口 `maximize`/`minimize`/`fullscreen`、`cookie`、`element/{el}/screenshot` 明确返回 `unsupported operation`（404）且**零 pool 调用**；已知路径错误方法 405 `unknown method`，未知路由 404 `unknown command`。
2. `apps/aiweb-console/tests/p15_webdriver_tests.rs`：基于 `MockPool`（`RefCell<Vec<(String, JsonValue)>>` 记录每次调用）的 12 个集成测试。
3. `apps/aiweb-console/tests/p15_docs_contract_tests.rs`：基于 `parse_json` 的 4 个文档契约测试（替代新增 `validate_*.py`，不改 27 个离线校验器注册行）。
4. `docs/design/P15_Competitor_Feature_Matrix_v1.0.md`（`AIPWE-P15-COMP-001`）、`docs/WBS_Phase15_v1.0.md`（`AIPWE-WBS-P15-001`）、`tests/results/wbs_phase15_index.json`。

## 2. WebDriver 本地变异证伪（3 项全部按预期红->绿）

- 脚本：`F:/XINGTIAN_wt/d3_mutants.py`（工作区外辅助脚本，未入库，不新增 `tests/scripts/validate_*.py`）。
- 机器可读结果：`F:/XINGTIAN_wt/d3_mutants.json`（`all_passed: true`，`byte_exact_restored: true`）。
- 方法：读取原始字节 `orig_bytes`，每次变异写入前断言模式串恰出现 1 次；在 `try/finally` 中无条件 `SRC.write_bytes(orig_bytes)` 恢复原始字节；变异后再次执行同一测试过滤条件确认恢复绿。
- 统一命令参数：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-docs`，`cargo test --offline -j 2 -p aiweb-console --test p15_webdriver_tests <filter>`。

| 编号 | 变异内容 | 测试过滤器 | 基线 | 变异后结果（断言失败，非编译错误） | 恢复后 |
| --- | --- | --- | --- | --- | --- |
| M1 | `"session_not_found"` 的 W3C 映射从 `("invalid session id", 404)` 改为 `("no such element", 404)` | `session_not_found_maps_to_404_invalid_session_id_envelope` | rc=0 | **rc=101**；`panicked ... assertion left == right failed`：`left: Some("no such element")` / `right: Some("invalid session id")`；`test result: FAILED. 0 passed; 1 failed`；无 `error[E` 编译错误 | rc=0（字节级恢复） |
| M2 | 将 `/execute/sync`、`/execute/async` 的 `unsupported` 短路分支替换为透传 `simple_nav_op(caller, sid, "execute")`（假执行返回 200 `{"value":null}`） | `explicitly_unsupported_operations_never_touch_pool` | rc=0 | **rc=101**；`panicked ... assertion left == right failed`：`left: 200` / `right: 404`；`test result: FAILED. 0 passed; 1 failed`；无编译错误 | rc=0（字节级恢复） |
| M3 | 将 `/elements` 的 `wrap_many(items)` 改为 `items.is_empty()` 时返回 `no_such_element` 404 | `find_element_wraps_standard_key_and_empty_multiple_returns_array` | rc=0 | **rc=101**；`panicked ... assertion left == right failed`：`left: 404` / `right: 200`；`test result: FAILED. 0 passed; 1 failed`；无编译错误 | rc=0（字节级恢复） |

脚本运行汇总输出：

```text
[OK] M1_session_not_found_maps_to_no_such_element: baseline rc=0, mutant rc=101 (assertion_panic=True, compile_error=False), restored rc=0
[OK] M2_execute_sync_passes_through_to_pool: baseline rc=0, mutant rc=101 (assertion_panic=True, compile_error=False), restored rc=0
[OK] M3_empty_elements_array_returns_no_such_element: baseline rc=0, mutant rc=101 (assertion_panic=True, compile_error=False), restored rc=0
wrote F:\XINGTIAN_wt\d3_mutants.json; all_passed=True
```

## 3. 静态检查、单元/集成测试与治理只读校验

本节数字由最终提交前实测填写（见下方“实测记录”小节）。

### 实测记录

- `rustfmt --edition 2021`：已对 `webdriver_compat.rs`、`p15_webdriver_tests.rs`、`p15_docs_contract_tests.rs` 格式化（`--check` 无差异）。
- `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-docs cargo clippy --offline -j 2 -p aiweb-console --lib --test p15_webdriver_tests --test p15_docs_contract_tests -- -D warnings`：退出码 0，`Finished dev profile`，**0 warning**。
- `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-docs cargo test --offline -j 2 -p aiweb-console --test p15_webdriver_tests --test p15_docs_contract_tests`：退出码 0，`p15_webdriver_tests` **12 passed; 0 failed**，`p15_docs_contract_tests` **4 passed; 0 failed**。
- `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-docs cargo test --offline -j 2 -p aiweb-console --lib`：退出码 0，**5 passed; 0 failed**（基线脚手架自带 lib 单测）。上述目标合计 **21 passed; 0 failed**。
- 治理只读核验：`python3 tests/scripts/validate_wbs_phase14.py` 通过（rc=0，`OK: 5 P14 work packages, 4 unachieved gates`，P14 文件未改动）；`test_registry.json` 未修改（56 项仍为 `未执行`）；`tests/results/verified_execution.json` 不存在（未创建）；`release_gate.py` 未改动且治理要求保持 `rc=4`（BLOCKED）；`MANIFEST.sha256`、`LICENSE`、`Cargo.toml`、`Cargo.lock`、`run_all.sh`/`run_all.ps1` 与所有非所有权文件均未改动。

文档签名：____________________　日期：____________（`DRAFT_PENDING_SIGNATURE`）
