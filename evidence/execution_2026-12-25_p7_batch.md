# P7 控制台批量执行与会话记录交付执行证据（2026-12-25）

- **run_id**: `p7-delivery-2026-12-25`
- **日期**: 2026-12-25
- **计划基线**: `377c3650ae084042d403bec6ccaeb0a0ba9b8a93`（`plan: add Phase 7 batch console baseline`）
- **源 SHA（本 worktree 基线）**: `b4151e11cf460331ab1a2b10b1f7576fb5c37aac`（`merge P7-04 red-green gate 27 into dev`，已含 P7-01..P7-04 全部合并）
- **最终 SHA（P7 合并提交）**: `f8e7568f67efc2d5f7908e1a79a533b649173342`（`merge P7-05 delivery sync into dev`；本文件后续补充提交见 `git log`）
- **隔离 worktree**: `F:/XINGTIAN_wt/p7-05`，分支 `wp-p7-05`（基于 `b4151e1`，已 rebase 到 `dev` 并 `--no-ff` 合并为 `f8e7568`，临时 worktree 已清理）
- **独立 CARGO_TARGET_DIR**: `F:/XINGTIAN_wt/targets/p7-05`
- **工具链**: cargo 1.100.1 / rustc 1.100.1 / Python 3.13.14
- **说明**：本文件只记录真实执行的命令、退出码与计数，不编造日志；本 worktree 的验证独立复跑，不采信子代理自报。本 worktree 未重复运行 `run_red_green_gate.py` 与 `run_all.sh`（避免共享路径 `F:/XINGTIAN_wt/mutation` 并发冲突）；主工作区最终 HEAD 的独立复跑（含两项）见第 8 节。
- **状态语义**：“交付/通过”仅表示交付物存在且可复现执行，不等于浏览器兼容、无头浏览器实现、安全验收、OS 沙箱可用、持久化审计、需求覆盖或门禁达成。

## 1. 并行 worktree、分支、提交与合并

P7-01..P7-04 由独立 worktree/分支并行实现并按序合并到 `dev`，P7-05 在独立 worktree 完成同步。

| 工作包 | 分支 | 实现提交 | 合并提交（dev） | 交付物 |
| --- | --- | --- | --- | --- |
| P7-01 | `wp-p7-01` | `78c9628b01f771ef91db185758ec69d09353d81b` | `bd50018945fd7c9c0449ce6d0c3dc4d9cb0d09f1` | `apps/aiweb-console/src/session.rs`（进程内内存会话记录、有界淘汰 64、seq 单调不复用、validate_batch_ids）、`src/api.rs`（新增 `POST /api/run-batch`、`GET /api/runs`、`GET /api/report`、`POST /api/reset`，`POST /api/run` 追加记录）、`tests/session_log_regressions.rs`（8 红测）、`tests/console_batch_regressions.rs`（8 红测） |
| P7-02 | `wp-p7-02` | `5ba85ffb32c5cb8ad5445616a86dd2e1d3667905` | `d2917f34dd140b04cf40b766b93cfc22177099a6` | `apps/aiweb-console/src/ui.rs` 批量与会话面板扩展、`tests/ui_batch_regressions.rs`（8 红测） |
| P7-03 | `wp-p7-03` | `d2a89ffacab11941f7f577c46ff93607ed8cdbab` | `3aab3e89ffd170d46c891e4eadfca036237abfb2` | `docs/design/SEC_Negative_Catalog_v1.5.md`（AIPWE-SEC-CAT-006，v1.5.0，3 节 24 场景 / 24 守卫）、`tests/scripts/validate_sec_catalog_v15.py`，`run_all.sh` 追加 v15 校验行；v1.0..v1.4 整文件 SHA-256 固定未改 |
| P7-04 | `wp-p7-04` | `5237061171af58055dcbe2ceed07d83364cf1f66` | `b4151e11cf460331ab1a2b10b1f7576fb5c37aac` | `tests/scripts/run_red_green_gate.py` 新增 4 项控制台变异（#24..#27），红绿门禁 23→27 |
| P7-05 | `wp-p7-05` | `78f1381f23d568ff37d767f67614e248b7ae7e19` | `f8e7568f67efc2d5f7908e1a79a533b649173342` | `docs/WBS_Phase7_v1.0.md`、`tests/results/wbs_phase7_index.json`、`tests/results/test_registry.json`、`README.md`、`README.zh-CN.md`、`evidence/execution_2026-12-25_p7_batch.md` |

合并顺序：`bd50018`（P7-01）→ `d2917f3`（P7-02）→ `3aab3e8`（P7-03）→ `b4151e1`（P7-04）。

本轮 P7-05 只改上述文档/索引/注册表/证据文件，未改 `apps/`、`crates/`、`Cargo.*`、`WBS_Phase1..6`、`wbs_index.json`、校验器脚本、SEC 目录、`run_all.sh`、`LICENSE`、ADR/DEC、`red_green_matrix.json`，未代签任何 ADR/DEC/LICENSE。

## 2. 交付物清单与 API / 会话契约

- **会话记录**（`apps/aiweb-console/src/session.rs`）：进程内内存记录，Rust std 同步原语维护；`seq` 从 1 起单调递增、reset 后不复用；最多保留 64 条，超出淘汰最旧；`validate_batch_ids` 校验批量 ID。进程重启即丢失，**不是持久化审计证据**。
- **控制台 API**（`apps/aiweb-console/src/api.rs`）：既有路由保持不变——`GET /`、`GET /api/health`、`GET /api/capabilities`、`POST /api/invoke`（白名单 `capabilities|demo|task-demo|status-demo`）、`GET /api/scenarios`、`POST /api/run`。新增 4 条路由：
  - `POST /api/run-batch`：请求体 `{"all":true}` 或 `{"scenarios":["<id>", ...]}`；空数组、缺失字段、超批量上限（8）→ 400 `invalid_scenario`；任一 ID 不在 8 个固定场景清单中 → **整批拒绝** 400 `unknown_scenario`（不部分执行）；成功返回 200 `{"ok":true,"batch_id":"batch-<seq>","count":N,"results":[...]}`。
  - `GET /api/runs`：按 `seq` 升序返回 JSON 记录数组；记录字段 `seq`、`kind`（`single`/`batch`）、`scenario`（单场景 ID 或 `__batch__`）、`ok`、`step_count`、`rejected_count`、`unexpected_count`。
  - `GET /api/report`：结构化汇总 `fixture_only`/`acceptance`/`boundary`/`total_runs`/`passed_runs`/`step_total`/`expected_rejected_total`/`unexpected_total`/`records`，显式标注 `fixture_only` 与“进程内存、非持久化审计证据”边界。
  - `POST /api/reset`：清空会话记录并返回 `{"ok":true,"reset":true}`；`seq` 继续单调递增，不复用旧编号。
  - `POST /api/run` 每次成功执行追加一条 `kind="single"` 记录；`POST /api/run-batch` 每次成功追加一条 `kind="batch"` 记录。
- **批量与会话面板 UI**（`apps/aiweb-console/src/ui.rs`）：`Run all scenarios` / `Runs` / `Report` / `Reset` 四个操作，仅使用 `textContent`/`createElement` 渲染，无外部资源、无 `innerHTML`/`eval`，保留既有场景面板与边界横幅，并说明记录仅驻留进程内存、非持久化审计证据。
- **SEC 负例目录 v1.5**：`docs/design/SEC_Negative_Catalog_v1.5.md`（AIPWE-SEC-CAT-006，v1.5.0，3 节 24 场景 / 24 守卫）与 `tests/scripts/validate_sec_catalog_v15.py`。
- 控制台仅监听 `127.0.0.1`，不联网、不读写文件系统、无第三方 crate。

## 3. 验证命令与退出码

本 worktree 独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p7-05` 实测：

| 命令 | rc | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo test --workspace --all-targets --quiet` | 0 | 823 passed / 0 failed / 2 ignored（40 个测试目标） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 通过 |
| `python3 tests/scripts/validate_traceability.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase1.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase2.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase3.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase4.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase5.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase6.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase7.py` | 0 | 通过 |
| `python3 tests/scripts/validate_supply_chain.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v12.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v13.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v14.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v15.py` | 0 | 通过 |
| `python3 tests/scripts/release_gate.py` | 4 | BLOCKED：无 `verified_execution.json` 来自真实 Linux 沙箱测试运行 |

- **15 个离线校验器全部 rc=0**。
- 文档修改后复跑 `validate_wbs_phase7.py`、`validate_wbs_phase6.py`、`validate_wbs.py`、`validate_traceability.py`、`validate_supply_chain.py`、`validate_sec_catalog_v15.py` 均 rc=0，`python3 -m json.tool` 校验 `tests/results/wbs_phase7_index.json` 与 `tests/results/test_registry.json` 通过。
- 本 worktree 未运行 `run_red_green_gate.py` 与 `run_all.sh`（共享 mutation 路径留给主会话独立复跑）；主工作区最终 HEAD 独立复跑结果由主会话补充。

## 4. 真实测试计数

对 `cargo test --workspace --all-targets --quiet` 输出中所有 `test result: ok. N passed` 求和（40 个测试目标）：**823 passed / 0 failed / 2 ignored**（`FAILED` 出现 0 次；2 项 stress 按设计 ignored，非 ST 证据）。

增量说明：P4 基线 515 → P5 554 → P6 667 → P7 **823**（+156）。增量来自 3 个新测试目标（`session_log_regressions`、`console_batch_regressions`、`ui_batch_regressions`，各 8 项自身红测）以及集成测试通过 `#[path]` 引入源模块时一并执行的模块单测：

| 测试目标 | P6 | P7 | 构成 / 变化 |
| --- | --- | --- | --- |
| `aiweb-console` 二进制单测 | 30 | 45 | `http` 7 + `scenarios` 12 + `session` 11 + `ui` 15（+15，`session` 模块单测） |
| `console_api_regressions` | 41 | 56 | +15 模块单测增量 |
| `console_scenarios_regressions` | 40 | 55 | +15 模块单测增量 |
| `ui_scenarios_regressions` | 19 | 23 | +4 模块单测增量 |
| `scenario_runner_regressions` | 22 | 22 | 无变化 |
| `session_log_regressions` | — | 31 | 8 自身红测 + `scenarios` 12 + `session` 11 |
| `console_batch_regressions` | — | 53 | 8 自身红测 + `http` 7 + `scenarios` 12 + `session` 11 + `ui` 15 |
| `ui_batch_regressions` | — | 23 | 8 自身红测 + `ui` 15 模块单测 |

合计增量：15 + 15 + 15 + 4 + 31 + 53 + 23 = 156。`aiweb-core` 单测保持 265，其余既有集成/红测基线不变。

**crate 布局事实**：`aiweb-console` crate 只有 `main.rs` 二进制入口，**没有 lib target**；`cargo test -p aiweb-console --lib` 因无 lib target 返回 rc=101，属 N/A，不是失败。控制台测试由 `--bin aiweb-console` 或 `--workspace --all-targets` 覆盖（本轮采用后者）。

## 5. 红绿门禁 23→27（27/27）

- `tests/results/red_green_matrix.json`：**27 条**变异，`all_passed=true`。
- **27/27 红→绿由 P7-04 在隔离 worktree 实测，并在主工作区 HEAD `f8e7568` 独立复跑确认**（见第 8 节）；本 worktree 未重复运行 `run_red_green_gate.py`，避免与共享路径 `F:/XINGTIAN_wt/mutation` 并发冲突。
- P7-04 新增 4 项变异（均 `package=aiweb-console`、`test_target=console_batch_regressions`，red=`test_failed` rc=101、green=`ok` rc=0）：

| # | 变异 | 守卫测试 |
| --- | --- | --- |
| 24 | P7-01 unknown batch scenario accepted | `red_p7_01_api_batch_unknown_scenario_400` |
| 25 | P7-01 report drops fixture-only boundary flag | `red_p7_01_api_runs_and_report_shape` |
| 26 | P7-01 session reset is a no-op | `red_p7_01_api_reset_clears_records` |
| 27 | P7-01 single run not appended to session log | `red_p7_01_api_run_appends_record` |

范围诚实声明：红绿门禁仅为夹具级变异验证，不是浏览器、沙箱或安全证据。

## 6. 校验器 15 个 rc=0 与 release_gate rc=4

15 个离线校验器（见第 3 节表）全部 rc=0，覆盖需求追踪、主/阶段 WBS、供应链与 SEC 目录 v1.0..v1.5。`python3 tests/scripts/release_gate.py` 返回 rc=4（BLOCKED），原因是 `tests/results/verified_execution.json` 缺失（无真实原生 Linux 沙箱测试运行证据）。

## 7. 未达成项与红线声明

- **G-P7-1、G-P7-2、G-P7-3、G-P7-4 全部未达成**：在 `tests/results/wbs_phase7_index.json` 与 `docs/WBS_Phase7_v1.0.md` §3 中均保持 `achieved=false`、`evidence_file=null`、判定“未达成”。
- `tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4（BLOCKED）。
- ADR/DEC 与 LICENSE 决策保持未签署，本轮不代签任何 ADR/DEC/LICENSE、不修改 `LICENSE`/`Cargo.toml`。
- 56 项群组计划测试逐项保持“未执行”；本阶段不宣称需求覆盖或 AC-01..AC-04 达成。
- 控制台仅监听 `127.0.0.1`，不发起出站连接，不读写文件系统，不引入第三方 crate；批量只编排既有 `aiweb-core` 夹具，不新增安全语义。
- 会话记录仅驻留进程内存、进程重启即丢失、有界淘汰 64、seq 不复用，**不是持久化审计证据**。
- **红线**：本次交付是本地回环夹具控制台的批量调用与展示层，**不是**真实浏览器 / 无头浏览器 / DOM / JS 引擎 / OS 沙箱 / 网络实现，**不构成**浏览器兼容证据、安全验收、持久化审计或沙箱可用证明。测试通过、15 个校验器 rc=0 与 27/27 门禁均不得写成任何门槛达成，也不得替代真实 Linux 沙箱执行证据。

## 8. 主工作区独立复跑记录（合并后 HEAD `f8e7568`）

主工作区 `F:/XINGTIAN`、`CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`，在 P7-05 合并后的 HEAD `f8e7568f67efc2d5f7908e1a79a533b649173342` 上独立复跑全部质量门，不采信子代理自报。原始日志：`evidence/logs/2026-12-25_p7_main_verify.log`、`evidence/logs/2026-12-25_p7_test_full.log`、`evidence/logs/2026-12-25_p7_gate.log`、`evidence/logs/2026-12-25_p7_runall.log`。

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | rc=0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | rc=0 |
| `cargo test --workspace --all-targets --quiet` | rc=0；40 个测试目标合计 **823 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored，非 ST 证据） |
| 15 个离线校验器（traceability、WBS 主、phase1..phase7、supply_chain、SEC v1.0/v1.2/v1.3/v1.4/v1.5） | 全部 rc=0 |
| `python3 tests/scripts/run_red_green_gate.py` | rc=0，**27/27 PASS**（红 rc=101 `test_failed`、绿 rc=0 `ok`；矩阵 `tests/results/red_green_matrix.json` 27 条且 `all_passed=true`） |
| `bash tests/scripts/run_all.sh` | rc=0（Chromium oracle 默认跳过，非原生兼容结论） |
| `python3 tests/scripts/release_gate.py` | rc=4（BLOCKED：无 `verified_execution.json`） |

测试计数演进：P4 515 → P5 554 → P6 667 → P7 **823**（较 P6 +156，来自 3 个新红测目标及 `session.rs` 模块单测与既有控制台测试目标的模块单测增量）。主工作区独立复跑结果与 P7-05 隔离 worktree 实测一致，无冲突或回归。

### 8.1 主工作区实机验证（P7 控制台，`127.0.0.1:8787`）

在 HEAD `b934c2c` 启动 `cargo run -p aiweb-console`（`CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）后对本地回环端点实测：

- `GET /api/health` → `{"status":"ok","engine":"fixture-console","acceptance":"fixture_only"}`。
- `POST /api/run-batch {"all":true}` → HTTP 200，`ok:true`、`batch_id:"batch-1"`、`count:8`，8 个场景 id 顺序与清单一致且全部 `ok:true`。
- `GET /api/runs` → 1 条 `kind:"batch"` 记录：`seq:1`、`scenario:"__batch__"`、`step_count:77`、`rejected_count:38`、`unexpected_count:0`。
- `GET /api/report` → `fixture_only:true`、`acceptance:"fixture_only"`、`total_runs:1`、`passed_runs:1`、`step_total:77`、`expected_rejected_total:38`、`unexpected_total:0`，`boundary` 明确“进程内存、重启即丢失、非持久化审计证据 / in-process memory only, lost on restart, NOT durable audit evidence”。
- `POST /api/run-batch {"scenarios":["origin-isolation","nope"]}` → HTTP 400 `{"ok":false,"error":"unknown_scenario"}`（整批拒绝，不部分执行）。
- `POST /api/reset {}` → `{"ok":true,"reset":true}`，随后 `GET /api/runs` 返回 `[]`。
- `GET /` → 内嵌页面包含 `btn-run-batch`、`btn-runs`、`btn-report`、`btn-reset` 四个 P7 按钮及 8 个 `data-scenario` 场景按钮，端点区列出 `/api/run-batch`。

上述仅为进程内夹具的本地回环调用与展示，不构成浏览器兼容、安全验收、持久化审计或沙箱可用证明。
