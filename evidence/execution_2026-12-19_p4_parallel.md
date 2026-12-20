# P4 并行交付执行证据（2026-12-19）

- **run_id**: `AIPWE-P4-20261219-001`
- **日期**: 2026-12-19
- **源 SHA（本 worktree 基线）**: `08cb6ad7801f3c985b9358710f61e30130031432`（`dev`，已含 P4-01..06 六个夹具合并）
- **隔离 worktree**: `F:/XINGTIAN_wt/p4-08`，分支 `wp-p4-08`（基于 `dev`，未 rebase / 未 merge）
- **独立 `CARGO_TARGET_DIR`**: `F:/XINGTIAN_wt/targets/p4-08`；红绿脚本自身使用 `tests/../.mutation_target` 与 `F:/XINGTIAN_wt/mutation`（运行前确认无残留 worktree，无需清理）
- **说明**：本文件只记录真实执行的命令与退出码，不编造日志；原始终端日志未落盘到独立日志目录。

## 1. worktree / 分支 / 提交

| 工作包 | worktree | 分支 | 提交 | 合并提交（dev） |
| --- | --- | --- | --- | --- |
| P4-01 | `F:/XINGTIAN_wt/p4-01` | `wp-p4-01` | `60148c7` | `172ab05` |
| P4-02 | `F:/XINGTIAN_wt/p4-02` | `wp-p4-02` | `20e54e3` | `d2a5705` |
| P4-03 | `F:/XINGTIAN_wt/p4-03` | `wp-p4-03` | `909c20f` | `f6eaf0e` |
| P4-04 | `F:/XINGTIAN_wt/p4-04` | `wp-p4-04` | `f94432f` | `5e3b002` |
| P4-05 | `F:/XINGTIAN_wt/p4-05` | `wp-p4-05` | `6260c76` | `b6cf722` |
| P4-06 | `F:/XINGTIAN_wt/p4-06` | `wp-p4-06` | `0aa2ecc` | `08cb6ad` |
| P4-07 | `F:/XINGTIAN_wt/p4-07` | `wp-p4-07` | `f3d6a21` | `9fcfca6`（合并后主工作区复跑） |
| P4-08 | `F:/XINGTIAN_wt/p4-08` | `wp-p4-08` | `e46ba94` | `fd3495a`（合并后主工作区复跑） |

第一波 6 个 worktree 并行，逐个 rebase 到 `dev` 后按 P4-01→02→03→04→05→06 顺序 `--no-ff` merge；第二波 P4-07 与 P4-08 并行。

## 2. 验证命令与退出码（子代理在 `F:/XINGTIAN_wt/p4-08` 执行；合并后主工作区独立复跑见 §6）

| 命令 | rc |
| --- | --- |
| `export CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p4-08` | — |
| `cargo fmt --all -- --check` | 0 |
| `cargo test --workspace --all-targets --quiet` | 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 |
| `python3 tests/scripts/validate_wbs_phase4.py` | 0 |
| `python3 tests/scripts/run_red_green_gate.py` | 0 |
| `python3 tests/scripts/validate_traceability.py` | 0 |
| `python3 tests/scripts/validate_wbs.py` | 0 |
| `python3 tests/scripts/validate_wbs_phase1.py` | 0 |
| `python3 tests/scripts/validate_wbs_phase2.py` | 0 |
| `python3 tests/scripts/validate_wbs_phase3.py` | 0 |
| `python3 tests/scripts/validate_supply_chain.py` | 0 |
| `python3 tests/scripts/validate_sec_catalog.py` | 0 |
| `python3 tests/scripts/validate_sec_catalog_v12.py` | 0 |
| `python3 tests/scripts/release_gate.py` | 4（BLOCKED，预期） |

## 3. 测试计数（真实复跑）

- `cargo test --workspace --all-targets --quiet`：**515 passed / 0 failed / 2 ignored**（32 个 `test result:` 汇总行）。
- 构成：265 单测 + 250 集成/红测；P4 新增 139 项（85 单测 + 54 集成红测，来自 origin_isolation / ssrf_guard / credential_broker / resource_limits / network_broker / sandbox_admission 六个夹具）。
- 2 项 ignored 为按设计的 stress fixture，不是 ST 证据。

## 4. 红绿门禁（19/19）

- 由 15 项扩至 19 项，新增 4 项针对 P4 夹具守卫红测的变异：P4-01（`origin_isolation.rs` read 的 stale generation 分支）、P4-03（`credential_broker.rs` use_handle 的过期检查）、P4-04（`resource_limits.rs` admit 的内存口径分歧保守拒绝）、P4-06（`sandbox_admission.rs` admit 的 fail-closed）。
- 19/19 全部 `red=test_failed`（rc=101，断言失败）→ `green=ok`（rc=0）；无 infra_error 被计入红或绿。
- 脚本 rc=0；`tests/results/red_green_matrix.json` 更新为 19 条且 `all_passed=true`。
- 重试说明：一次探索性运行中 P4-01 曾出现 infra 噪声，脚本按内建策略重试后取得 `test_failed` / `ok`，分类正确、未伪造结果；最终提交复跑中 19 项均单次通过（attempts 全为 1），矩阵为最终复跑结果。

## 5. 未达成项与红线声明

- G-P4-1..4 四道门槛全部 `achieved: false`；`tests/results/verified_execution.json` 缺失；`release_gate.py` rc=4（BLOCKED）。
- ADR/DEC 与 LICENSE 决策全部未签署；56 项群组计划测试保持“未执行”。
- P4-07 的 `validate_sec_catalog_v13.py` 已随 `9fcfca6` 并入 `dev`；合并后主工作区已复跑，10 个已注册校验器全部 rc=0（含 v13）。
- 未修改 `crates/` 下任何源码与测试；未改 `LICENSE` / `Cargo.toml`；未代签任何 ADR/DEC；未改 SEC v1.0..v1.3 目录或 `validate_sec_catalog_v13.py`；未改 `run_all.sh`。
- 所有 P4 交付物均为受控进程内确定性夹具，**不是**浏览器 / OS 沙箱 / 网络 / 存储 / 安全验收证据，不构成任何门禁达成或需求覆盖结论，也不解除 `WBS_Phase1_v1.0.md` §8 的实现禁令。

## 6. 合并后主工作区独立复跑（不采信子代理自报）

- 基线：`dev` HEAD `fd3495a`（P4-08 合并提交）；独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`。
- `cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0。
- `cargo test --workspace --all-targets --quiet` rc=0：**515 passed / 0 failed / 2 ignored**（32 个测试套件；265 单测 + 250 集成/红测；2 项 stress 按设计 ignored）。原始输出 `evidence/logs/2026-12-19_p4_test_full.log`。
- 10 个离线校验器全部 rc=0：`validate_traceability` / `validate_wbs` / `validate_wbs_phase1` / `validate_wbs_phase2` / `validate_wbs_phase3` / `validate_wbs_phase4` / `validate_supply_chain` / `validate_sec_catalog` / `validate_sec_catalog_v12` / `validate_sec_catalog_v13`（后者输出 6 夹具、48 场景、48 守卫，v1.0/v1.1/v1.2 SHA-256 固定）。
- `run_red_green_gate.py` rc=0：19/19 全部 `red=test_failed`（rc=101）→ `green=ok`（rc=0），`attempts` 全为 1，无 infra 噪声；`red_green_matrix.json` 为 19 条、`all_passed=true`。
- `bash tests/scripts/run_all.sh` rc=0；`python3 tests/scripts/release_gate.py` rc=4（BLOCKED，无 `verified_execution.json`，符合预期）。
- 完整原始日志：`evidence/logs/2026-12-19_p4_main_verify.log`。本轮结论仍是 fixture 可复现，不是安全验收、沙箱就绪或任何门禁达成。
