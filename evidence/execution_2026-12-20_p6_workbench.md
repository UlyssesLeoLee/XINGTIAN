# P6 控制台场景工作台交付执行证据（2026-12-20）

- **run_id**: `p6-delivery-2026-12-20`
- **日期**: 2026-12-20
- **计划基线**: `a222939ce5cbfa2a5a9c5f49f563579e750ade58`（`plan: add Phase 6 scenario workbench baseline`）
- **源 SHA（本 worktree 基线）**: `5923bfd384dbfb2cfa571a87e47ede21c44a60c7`（`merge P6-04 red-green gate 23 into dev`，已含 P6-01..P6-04 全部合并）
- **隔离 worktree**: `F:/XINGTIAN_wt/p6-05`，分支 `wp-p6-05`（基于 `5923bfd`，未 rebase / 未 merge）
- **独立 CARGO_TARGET_DIR**: `F:/XINGTIAN_wt/targets/p6-05`
- **工具链**: cargo 1.100.1 / rustc 1.100.1 / Python 3.13.14
- **P6-05 同步提交**: `01fef2c`（`docs: sync P6 scenario workbench delivery and evidence`），由主会话合并到 `dev`：`3d7f2f4`（`merge P6-05 delivery sync into dev`）
- **说明**：本文件只记录真实执行的命令、退出码与计数，不编造日志；本 worktree 的验证独立复跑，不采信子代理自报。
- **状态语义**：“交付/通过”仅表示交付物存在且可复现执行，不等于浏览器兼容、无头浏览器实现、安全验收、沙箱可用、需求覆盖或门禁达成。

## 1. 并行 worktree、分支、提交与合并

P6-01..P6-04 由独立 worktree/分支并行实现并逐个合并到 `dev`，P6-05 在独立 worktree 完成同步。

| 工作包 | 分支 | 实现提交 | 合并提交（dev） | 交付物 |
| --- | --- | --- | --- | --- |
| P6-01 | `wp-p6-01` | `d81b96aaad248bad2401e044eaac593a957553d7` | `69149614321617a90fb9c096b9ffd892f73fe0c8` | `apps/aiweb-console/src/scenarios.rs`（8 场景）、`src/api.rs`（`GET /api/scenarios`、`POST /api/run`）、`tests/scenario_runner_regressions.rs`（10 测试）、`tests/console_scenarios_regressions.rs`（10 测试） |
| P6-02 | `wp-p6-02` | `0893cb22d8aa8f80db12e2883d42d49b1284233e` | `ea262afe2246ea73ddff81cf75d2dfe8a26d7a81` | `apps/aiweb-console/src/ui.rs` 场景面板扩展、`tests/ui_scenarios_regressions.rs`（8 测试） |
| P6-03 | `wp-p6-03` | `4c91720807156191eb232e018a26f064519d73d3` | `babe072260b9b5c2e7149b1a238b75a56103d8d3` | `docs/design/SEC_Negative_Catalog_v1.4.md`（AIPWE-SEC-CAT-005，v1.4.0，3 节 28 场景 / 28 守卫）、`tests/scripts/validate_sec_catalog_v14.py`、`run_all.sh` 追加 v14 校验行；v1.0..v1.3 整文件 SHA-256 固定未改 |
| P6-04 | `wp-p6-04` | `1b3a0a89ad68454a82c8a440d0a522db53878982` | `5923bfd384dbfb2cfa571a87e47ede21c44a60c7` | `tests/scripts/run_red_green_gate.py` 支持可选 `package` 字段（默认 `aiweb-core`，控制台用 `aiweb-console`）；新增 4 项变异（#20..#23） |
| P6-05 | `wp-p6-05` | `01fef2c` | `3d7f2f4` | `docs/WBS_Phase6_v1.0.md`、`tests/results/wbs_phase6_index.json`、`tests/results/test_registry.json`、`README.md`、`README.zh-CN.md`、`evidence/execution_2026-12-20_p6_workbench.md` |

本轮 P6-05 只改上述文档/索引/注册表/证据文件，未改 `apps/`、`crates/`、`Cargo.*`、`WBS_Phase1..5`、`wbs_index.json`、校验器脚本、SEC 目录、`run_all.sh`、`LICENSE`、ADR/DEC、`red_green_matrix.json`，未代签任何 ADR/DEC/LICENSE。

## 2. 交付物清单与 API / 场景契约

- 场景运行器：`apps/aiweb-console/src/scenarios.rs`，8 个场景 id（固定顺序）：`origin-isolation`、`ssrf-guard`、`credential-broker`、`resource-limits`、`network-broker`、`sandbox-admission`、`handoff`、`page-ownership`。每个场景编排既有 `aiweb-core` 夹具，至少 6 步，步骤含 `step`/`expected`/`outcome`/`detail`，所有步骤结果需与预期一致。
- 控制台 API：既有路由保持不变——`GET /`、`GET /api/health`、`GET /api/capabilities`、`POST /api/invoke`（白名单 `capabilities|demo|task-demo|status-demo`）。新增：
  - `GET /api/scenarios` → JSON 数组 `[{"id":"...","title":"..."}]`，顺序与 `scenarios::scenario_ids()` 一致。
  - `POST /api/run`，请求体 `{"scenario":"<id>"}` → `{"scenario":"...","title":"...","ok":true,"steps":[...]}`；缺失/空场景 → 400 `{"ok":false,"error":"invalid_scenario"}`；未知场景 → 400 `{"ok":false,"error":"unknown_scenario"}`。
- 场景面板 UI：`apps/aiweb-console/src/ui.rs` 内嵌 HTML 扩展，8 个 `data-scenario` 入口，仅通过 `POST /api/run` 触发，使用 `textContent` 渲染，无外部资源、无 `eval`/`innerHTML`，保留 P5 既有命令与边界横幅。
- 控制台仅监听 `127.0.0.1`（默认端口 8787，可用 `AIWEB_CONSOLE_PORT` 覆盖），不联网、不读写文件系统、无第三方 crate。

## 3. 验证命令与退出码

本 worktree 独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p6-05` 实测：

| 命令 | rc | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo test --workspace --all-targets --quiet` | 0 | 667 passed / 0 failed / 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 通过 |
| `python3 tests/scripts/validate_traceability.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase1.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase2.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase3.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase4.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase5.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase6.py` | 0 | 通过 |
| `python3 tests/scripts/validate_supply_chain.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v12.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v13.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v14.py` | 0 | 通过 |
| `python3 tests/scripts/release_gate.py` | 4 | BLOCKED：无 `verified_execution.json` |

- 13 个离线校验器全部 rc=0。
- 本 worktree 未重复执行耗时命令 `run_red_green_gate.py`；其 23/23 结论来自 P6-04 在隔离 worktree 的实测与已落盘的 `tests/results/red_green_matrix.json`。
- 文档修改后复跑 `validate_wbs_phase6.py`、`validate_wbs_phase5.py`、`validate_wbs.py`、`validate_traceability.py`、`validate_supply_chain.py`、`validate_sec_catalog_v14.py` 均 rc=0，`json.tool` 校验两份 JSON 通过。
- 主工作区独立复跑（合并后，HEAD `3d7f2f4633454351da27a64f0a423be8b966348b`，`CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` rc=0，37 个测试套件合计 **667 passed / 0 failed / 2 ignored**；13 个离线校验器全部 rc=0；`run_red_green_gate.py` rc=0 且 **23/23 PASS**（`evidence/logs/2026-12-20_p6_gate.log`，矩阵重生成后仅 `attempts` 计数变化，仍 23 条且 `all_passed=true`）；`run_all.sh` rc=0；`release_gate.py` rc=4（BLOCKED）。原始日志：`evidence/logs/2026-12-20_p6_main_verify.log`、`evidence/logs/2026-12-20_p6_test_full.log`、`evidence/logs/2026-12-20_p6_gate.log`、`evidence/logs/2026-12-20_p6_runall.log`。

## 4. 真实测试计数

对 `cargo test --workspace --all-targets --quiet` 输出中所有 `test result: ok. N passed` 求和：**667 passed / 0 failed / 2 ignored**（37 个测试目标；2 项 stress 按设计 ignored，非 ST 证据）。

增量说明：P4 基线 515 → P5 554 → P6 **667**（+113）。增量全部来自控制台测试目标的新增/扩展，以及集成测试通过 `#[path]` 引入源模块时一并执行的模块单测：

| 测试目标 | 运行数 | 构成 |
| --- | --- | --- |
| `scenario_runner_regressions` | 22 | 10 自身 + `scenarios` 模块单测 12 |
| `console_scenarios_regressions` | 40 | 10 自身 + 模块单测 30（`http` 7 + `scenarios` 12 + `ui` 11） |
| `ui_scenarios_regressions` | 19 | 8 自身 + `ui` 模块单测 11 |
| `console_api_regressions` | 41 | 11 自身 + 模块单测 30（较 P5 的 25 增加 16） |
| `aiweb-console` 二进制单测 | 30 | `http` 7 + `scenarios` 12 + `ui` 11（较 P5 的 14 增加 16） |

`aiweb-core` 单测保持 265；其余既有集成/红测基线不变。合计增量：22 + 40 + 19 + 16 + 16 = 113。

**crate 布局事实**：`aiweb-console` crate 只有 `main.rs` 二进制入口，**没有 lib target**；`cargo test -p aiweb-console --lib` 会因无 lib target 返回 rc=101，属 N/A，不是失败。控制台测试由 `--bin aiweb-console` 或 `--workspace --all-targets` 覆盖（本轮采用后者）。

## 5. 红绿门禁 23/23

- `tests/results/red_green_matrix.json`：**23 条**变异，`all_passed=true`（P6-04 在隔离 worktree 实测；合并后主工作区在 HEAD `3d7f2f4` 独立复跑 `run_red_green_gate.py` 得 rc=0、23/23 PASS，日志 `evidence/logs/2026-12-20_p6_gate.log`）。
- `run_red_green_gate.py` 支持可选 `package` 字段（默认 `aiweb-core`，控制台变异使用 `aiweb-console`）。
- P6-04 新增 4 项变异，均 red=`test_failed` rc=101、green=`ok` rc=0：

| # | 变异 | 守卫测试 | 包 / 目标 |
| --- | --- | --- | --- |
| 20 | P6-01 unknown scenario accepted by `/api/run`（未知场景返回 200） | `red_p6_01_api_run_unknown_scenario_400` | `aiweb-console` / `console_scenarios_regressions` |
| 21 | P5-01 unknown invoke command accepted | `red_p5_01_unknown_command_400` | `aiweb-console` / `console_api_regressions` |
| 22 | console response security header dropped (`nosniff`) | `red_p6_01_api_run_response_headers` | `aiweb-console` / `console_scenarios_regressions` |
| 23 | console request-size cap removed | `red_p6_01_api_oversized_request_rejected` | `aiweb-console` / `console_scenarios_regressions` |

范围诚实声明：红绿门禁仅为夹具级变异验证，不是浏览器、沙箱或安全证据。

## 6. 未达成项与红线声明

- **G-P6-1..G-P6-4 全部未达成**：G-P6-1 场景工作台可复现、G-P6-2 零依赖与供应链一致、G-P6-3 交付同步、G-P6-4 P6 出关评审，索引中均 `achieved=false`、`evidence_file=null`。
- `tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4（BLOCKED）。
- 56 项群组计划测试逐项保持“未执行”；ADR/DEC 与 LICENSE 决策保持未签署，本轮不代签任何 ADR/DEC/LICENSE、不修改 `LICENSE`/`Cargo.toml`。
- 控制台仅监听 `127.0.0.1`，不发起出站连接，不读写文件系统，不引入第三方 crate；场景只编排既有夹具，不新增安全语义。
- **红线**：本次交付是本地回环夹具控制台的场景编排与展示，**不是**真实浏览器 / 无头浏览器 / DOM / JS 引擎 / OS 沙箱 / 网络实现，**不构成**浏览器兼容证据、安全验收、沙箱可用证明或需求覆盖结论。测试通过、校验器 rc=0 与 23/23 门禁均不得写成任何门槛达成，也不得替代真实 Linux 沙箱执行证据。

## 7. 实机启动验证（2026-12-20，主工作区 HEAD `3a14725` 后）

启动：`CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target cargo run -p aiweb-console --quiet`（默认监听 `127.0.0.1:8787`；可用 `AIWEB_CONSOLE_PORT` 改端口）。

| 请求 | 实测结果 |
| --- | --- |
| `GET /api/health` | `{"status":"ok","engine":"fixture-console","acceptance":"fixture_only"}` |
| `GET /api/scenarios` | 200，返回 8 个场景（顺序 `origin-isolation`、`ssrf-guard`、`credential-broker`、`resource-limits`、`network-broker`、`sandbox-admission`、`handoff`、`page-ownership`） |
| `POST /api/run` body `{"scenario":"origin-isolation"}` | 200，`{"scenario":"origin-isolation","title":"Site Lock / Origin 分区（P4-01）","ok":true,"steps":[...]}`；`read_same_origin` ok（detail `page-a`），`store_duplicate_label` rejected（`Conflict`），`read_cross_origin` rejected（`Unauthorized`），`read_stale_generation` rejected（`StaleLease`） |
| `POST /api/run` body `{"scenario":"nope"}` | HTTP 400（`unknown_scenario`） |
| `GET /` | 内嵌页面返回 8 个 `data-scenario` 按钮，含 `api/run` 调用逻辑；无外部资源 |

说明：以上仅验证本地回环夹具控制台的 HTTP/页面契约；不加载真实网页、不发起出站连接，不构成浏览器兼容或安全验收。
