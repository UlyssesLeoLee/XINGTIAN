# P2 阶段并行执行与集成证据（2026-12-19）

- 文档 ID：`AIPWE-EVIDENCE-2026-12-19-P2`
- 范围：`docs/WBS_Phase2_v1.0.md` 的 8 个工作包（P2-01..P2-08）+ 补充加固 P2-07-T1
- 环境：Windows（win32，Git Bash）、`cargo 1.99.1 (5f94df478 2026-08-27)`、`python 3.13.14`、`git 2.55.0.windows.3`
- 隔离构建：每个 worktree 使用独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/<wp>`；主工作区复跑使用 `F:/XINGTIAN_wt/_targets/main`（不共享全局 target，避免指纹串扰）
- 起点：`dev` @ `da86306`
- 本证据仅记录**夹具级**交付与复现结果；不构成浏览器兼容、安全验收、沙箱或可公网部署证据。

## 1. 规划提交

| 提交 | 内容 |
|---|---|
| `7a50a77` | `docs/WBS_Phase2_v1.0.md`（8 WP / 4 门槛 / 4 轨道）、`tests/results/wbs_phase2_index.json`、`tests/scripts/validate_wbs_phase2.py`、`run_all.sh` 接入 |

## 2. 并行波次与集成记录

### 2.1 第一波（6 worktree + 6 子代理，并行）

| WP | worktree / 分支 | 子代理提交（rebase 前） | 合并提交（`--no-ff`） | 交付文件 | 主会话独立复核 |
|---|---|---|---|---|---|
| P2-01 | `F:/XINGTIAN_wt/p2-01` / `wp-p2-01-license` | `7e27bd6` → rebase `b319567` | `b55ef3d` | `docs/supply_chain/LICENSE_DECISION_MEMO.md`、`tests/scripts/validate_supply_chain.py` | `validate_supply_chain.py` rc=0，`mismatch_documented_pending_owner_decision`；LICENSE/Cargo.toml 无 diff |
| P2-08 | `F:/XINGTIAN_wt/p2-08` / `wp-p2-08-audit` | `3cd0608` → rebase `1d1425d` | `87f5ef7` | `crates/aiweb-core/src/audit_trail.rs`（7 单测）、`tests/audit_trail_regressions.rs`（9 红测）、`lib.rs` +1 行 | `audit_trail_regressions` 9 passed / 0 failed |
| P2-04 | `F:/XINGTIAN_wt/p2-04` / `wp-p2-04-journal` | `70424cb` → rebase `28d268f` | `85cd3d1` | `effect_journal.rs`（6 单测）、`effect_journal_regressions.rs`（11 红测）、`lib.rs` +1 行 | `effect_journal_regressions` 11 passed |
| P2-05 | `F:/XINGTIAN_wt/p2-05` / `wp-p2-05-negotiation` | `258b703` → rebase `657e70b` | `b2679f1` | `negotiation.rs`（8 单测）、`negotiation_regressions.rs`（10 红测）、`lib.rs` +1 行 | `negotiation_regressions` 10 passed |
| P2-03 | `F:/XINGTIAN_wt/p2-03` / `wp-p2-03-clocklease` | `39f6cc6` → rebase `44b1541` | `7b0a93f` | `clock_lease.rs`（5 单测）、`clock_lease_regressions.rs`（8 红测）、`lib.rs` +1 行 | `clock_lease_regressions` 8 passed |
| P2-06 | `F:/XINGTIAN_wt/p2-06` / `wp-p2-06-fairqueue` | `ad9b760` → rebase `5ab48df` | `0ef703d` | `fair_queue.rs`（9 单测）、`fair_queue_regressions.rs`（11 红测）、`lib.rs` +1 行 | 合并后全量 240 passed 中包含 `fair_queue_regressions` 11 passed |

6 个分支 `git rebase dev` 均 rc=0、无冲突（`lib.rs` 各自只按字母序追加一行 `pub mod`，自动合并）；合并后 worktree 全部清理，特性分支保留。

### 2.2 第二波（2 worktree + 2 子代理，并行）

| WP | worktree / 分支 | 提交 | 合并提交 | 交付 | 主会话独立复核 |
|---|---|---|---|---|---|
| P2-02 | `F:/XINGTIAN_wt/p2-02` / `wp-p2-02-seccatalog` | `6c07668` | `8f49c59` | `docs/design/SEC_Negative_Catalog_v1.1.md`（50 条场景：clock_lease 8 / effect_journal 11 / negotiation 10 / fair_queue 11 / audit_trail 10；50 个去重守卫测试名；v1.0 零改动）、`tests/scripts/validate_sec_catalog.py` | `validate_sec_catalog.py` rc=0；`SEC_Negative_Catalog_v1.0.md` 未改 |
| P2-07 | `F:/XINGTIAN_wt/p2-07` / `wp-p2-07-redgreen3` | `4c438c2`、`ad674fc` | `021eea8` | `tests/scripts/run_red_green_gate.py` 8→11（按条目 `target`；新增三条变异：P2-03 过期边界、P2-04 uncertain `retry_safe`、P2-08 敏感键脱敏）、重生成 `red_green_matrix.json`（11 条） | 子代理隔离 worktree 运行 11/11 PASS |

接入提交：`b932c27`（`validate_supply_chain.py`）、`4cb0064`（`validate_sec_catalog.py`）写入 `run_all.sh`。

### 2.3 补充加固 P2-07-T1（门禁抗干扰分类与重试）

主会话在主工作区独立复跑门禁时两次得到 `GATE_RC=1`，诊断发现：Windows 瞬时 `LNK1104`（exe 被短暂占用）使 cargo 返回 101，旧判定 `red_rc != 0` 把**构建错误误计为红**，还原后 green 也因同一瞬时错误返回 101 判失败；数秒后同命令重跑即 rc=0。属于判定语义缺陷，而非代码缺陷。

- worktree `F:/XINGTIAN_wt/p2-07b` / 分支 `wp-p2-07b-gate-robust`；提交 `29d79b8`、`d2373ac`；合并提交 `5a75209`。
- 改动：`classify(rc, output)` → `ok`（rc=0 且 `test result: ok.`）/ `test_failed`（含 `test result: FAILED`）/ `infra_error`（其余）；`run_test_classified` 对 `infra_error` 重试 4 次（间隔 1.5s）；`red_ok = red_kind == "test_failed"`，`green_ok` 要求两次均 `ok`；矩阵每条新增 `red_classification`、`green_baseline_classification`、`green_restored_classification`、`attempts`；顶层新增 `classification` 说明。
- 子代理运行（`F:/XINGTIAN_wt/p2-07b`，独立 `.mutation_target`）：14 次瞬时基础设施错误全部经重试恢复，11/11 PASS，rc=0。
- **主会话独立复跑**（`F:/XINGTIAN`，`.mutation_target`）：`GATE_RC=0`，11/11 PASS；所有条目 `red_classification=test_failed`（rc=101）、`green_baseline_classification=ok`、`green_restored_classification=ok`；33 个步骤共尝试 49 次（16 次瞬时 `infra_error` 被重试吸收，无条目最终落入 `infra_error`）。该次复跑矩阵已提交。

## 3. 统一验证（主工作区，2026-12-19）

| 检查 | 命令 | 结果 |
|---|---|---|
| fmt | `cargo fmt --all -- --check` | rc=0 |
| tests | `cargo test --workspace --all-targets` | **240 passed / 0 failed / 2 ignored**（110 单测 + 130 集成/红测；2 项 stress 按设计 ignored） |
| clippy | `cargo clippy --workspace --all-targets -- -D warnings` | rc=0 |
| traceability | `validate_traceability.py` | rc=0：157 需求 / 81 控制 / 34 继承 + 22 红测，全部未执行 |
| WBS 主 | `validate_wbs.py` | rc=0：44 WP / 5 里程碑 |
| WBS P1 | `validate_wbs_phase1.py` | rc=0：13 WP / 4 门槛 |
| WBS P2 | `validate_wbs_phase2.py` | rc=0：8 WP / 4 门槛，门槛全部未达成 |
| 供应链 | `validate_supply_chain.py` | rc=0：2 workspace crates、0 第三方；`license_consistency=mismatch_documented_pending_owner_decision` |
| SEC 目录 | `validate_sec_catalog.py` | rc=0：50 场景 / 50 去重守卫全部解析 |
| 红绿门禁 | `run_red_green_gate.py` | rc=0，11/11 红→绿（分类后） |
| 发布门禁 | `release_gate.py` | **rc=4 BLOCKED**（无 `verified_execution.json`） |
| 汇总脚本 | `bash tests/scripts/run_all.sh` | 见第 4 节 |

测试分布（240 passed）：lib 单测 110；集成/红测 130 = adversarial 11 / audit_trail 9 / clock_lease 8 / context 5 / effect_journal 11 / error_code 6 / event_cursor 5 / fair_queue 11 / locator 8 / negotiation 10 / page 7 / r0_r1 6 / red 14 / snapshot 8 / storage_key 5 / types_ports 6。P2 新增 84 项（35 单测 + 49 红测）。

## 4. run_all 汇总

`CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/main bash tests/scripts/run_all.sh` → **`RUN_ALL_RC=0`**：
- `cargo fmt --all` 无改动（此前 `--check` rc=0）；
- `cargo test --workspace --all-targets -- --nocapture`：19 个测试目标共 **240 passed / 0 failed / 2 ignored**（2 项为按设计 ignored 的 stress fixture）；
- `cargo clippy --workspace --all-targets -- -D warnings` rc=0；
- 校验器依次输出：traceability（157/81/34+22，全部未执行）、WBS 主（44 WP/5 里程碑）、WBS P1（13 WP/4 门槛）、WBS P2（8 WP/4 门槛）、supply chain（2 workspace crates、0 第三方、`mismatch_documented_pending_owner_decision`）、SEC catalog（5 fixtures / 50 scenarios / 50 distinct guard tests）；
- Chromium oracle 在该脚本中按默认跳过（需 `RUN_BROWSER_ORACLE=1` 单独运行；此前 P1-12 记录 2/2 仅为参考行为，不等于原生兼容）；
- `release_gate.py` 独立运行返回 rc=4（BLOCKED：无 `verified_execution.json`）。

## 5. 治理红线保持项

- **ADR/DEC 与 LICENSE 决策均未签署**；`LICENSE_DECISION_MEMO.md` 状态 `DRAFT_PENDING_OWNER_SIGNATURE`，签署栏留空；`LICENSE`、`Cargo.toml`、`SBOM.json`、`LICENSE_MATRIX.md` 未被代理改动（`validate_supply_chain.py` 只读校验）。
- **56 项群组计划测试**逐项保持 `未执行`（`test_registry.json`）。
- **`verified_execution.json` 不存在**；`release_gate.py` 返回 4（BLOCKED）；G-P2-1..4 全部 `achieved=false`。
- 未新增真实 DOM/JS 引擎、布局渲染、网络/SSE/HTTP 服务、OS 沙箱、持久化存储/WAL/fsync；新模块全部为进程内确定性夹具，模块注释声明 fixture-only、非生产/非安全验收。
- 5 个新夹具与 1 个审计夹具的公开 API、检查顺序与不变量见各模块 `//!` 文档与 `WBS_Phase2_v1.0.md` §6.1；SEC 负例映射见 `docs/design/SEC_Negative_Catalog_v1.1.md`。

## 6. 已知局限与下一步

- 夹具验证不替代真实沙箱/浏览器/性能证据；P2 完成不解除 P1 §8 对真实内核实现的禁令。
- 门禁为变异测试（撤销修复→红、恢复→绿），fixture 级；重试仅针对 `infra_error`，不影响红/绿语义。
- 下一步（未执行）：由权利人决定 LICENSE 口径；由架构委员会签署 ADR/DEC；在真实 Linux 沙箱环境产出可验证证据后，才可讨论 ST/SEC/WPT/PERF 与公网开放。
