# P8 AI 调用契约与可复现会话快照交付执行证据（2026-12-27）

- **run_id**: `p8-delivery-2026-12-27`
- **日期**: 2026-12-27
- **计划基线**: `e71237ba97b1b2813d9f620ad20d62f44e0edcf3`（P7 交付基线）
- **源 SHA（本 worktree 基线）**: `ad63cde12a7aba68901e775e2558bb93ade8936b`（`merge P8-05 red-green gate 34 into dev`，已含 P8-01..P8-05 全部合并）
- **最终 SHA（P8 合并提交）**: `ad63cde12a7aba68901e775e2558bb93ade8936b`；本 P8-06 同步提交 SHA 见 `git log`（提交信息 `docs: sync P8 AI contract console delivery and evidence`）
- **隔离 worktree**: `F:/XINGTIAN_wt/p8-06`，分支 `wp-p8-06`（基于 `ad63cde`，未 rebase / 未 merge）
- **独立 CARGO_TARGET_DIR**: `F:/XINGTIAN_wt/targets/p8-06`
- **工具链**: cargo 1.100.1 / rustc 1.100.1 / Python 3.13.14
- **说明**：本文件只记录真实执行的命令、退出码与计数，不编造日志；本 worktree 的验证独立复跑，不采信子代理自报。本 worktree 未重复运行 `run_red_green_gate.py` 与 `run_all.sh`（避免与共享路径 `F:/XINGTIAN_wt/mutation` 并发冲突）；34/34 结论采信 P8-05 隔离 worktree 实测与已落盘矩阵 `tests/results/red_green_matrix.json`，主工作区最终 HEAD 的独立复跑由主会话合并后补充（见第 8 节）。
- **状态语义**：“交付/通过”仅表示交付物存在且可复现执行，不等于浏览器兼容、无头浏览器实现、安全验收、OS 沙箱可用、持久化审计、需求覆盖或门禁达成。

## 1. 并行 worktree、分支、提交与合并

P8-01..P8-05 由独立 worktree/分支并行实现并按序合并到 `dev`，P8-06 在独立 worktree 完成同步。

| 工作包 | 分支 | 实现提交 | 合并提交（dev） | 交付物 |
| --- | --- | --- | --- | --- |
| P8-01 | `wp-p8-01` | `e73d27432e50858a2083c862839d21f6f5079ff9` | `d4d6c5573bad94a4af011494bb2bc745edd7eac2` | `apps/aiweb-console/src/contract.rs`（`CONTRACT_VERSION=1.0.0`、`CONTRACT_BOUNDARY`、纯 std SHA-256 `sha256_hex`/`is_sha256_hex`、`contract_json()` 13 端点/8 错误码/4 示例/8 场景 ID）、`src/transcript.rs`（`canonical_payload`/`transcript_digest`/`transcript_json`/`compare_json`/`parse_runs_query`/`filter_runs`）、`tests/contract_regressions.rs`（5 红测）、`tests/transcript_regressions.rs`（5 红测） |
| P8-02 | `wp-p8-02` | `515b1795e8aa5ad72c346b25da8c6a9b31ec5577` | `e2934a6b68e282e4010ccfb105569916a4ccd7ca` | `apps/aiweb-console/src/ui.rs`「AI 契约与可复现快照 / AI contract & transcript」面板扩展、`tests/ui_contract_regressions.rs`（8 红测） |
| P8-03 | `wp-p8-03` | `338c6f086096169547fcdb68075d4d3aa1b5a656` | `7211da48c5bb4980a14d96dfbb5893e4e8bc5aba` | `docs/design/SEC_Negative_Catalog_v1.6.md`（AIPWE-SEC-CAT-007，v1.6.0，3 节 26 场景 / 26 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）、`tests/scripts/validate_sec_catalog_v16.py`（v1.0..v1.5 整文件 SHA-256 固定），`run_all.sh` 追加 v16 校验行 |
| P8-04 | `wp-p8-04` | `290a49c2ce94221e0472ce4c906a09d1bf1a4235` + 去重清理 `e1ca2e8379fcf57f82800e5a60f8ade8af6a49d6` | `017fe3f6b1d9404890e3d2e7fe9dd44cdd6a49f2` | `src/api.rs` + `src/main.rs` 接入 4 条新路由与严格校验；3 个既有 API 集成测试补充 `contract`/`transcript` 模块声明，移除 `api.rs` 的 `cfg(test)` 镜像逻辑；`tests/console_contract_regressions.rs`（8 红测） |
| P8-05 | `wp-p8-05` | `46f404d10ab3c943b0fb3b64f09081a4589e5a8c` | `ad63cde12a7aba68901e775e2558bb93ade8936b` | `tests/scripts/run_red_green_gate.py` 27→34（新增 7 项 P8 变异 #28..#34），`tests/results/red_green_matrix.json` 34 条 `all_passed=true` |
| P8-06 | `wp-p8-06` | 本提交（见 `git log`） | 未合并（独立 worktree 同步交付） | `docs/WBS_Phase8_v1.0.md`、`tests/results/wbs_phase8_index.json`、`tests/scripts/validate_wbs_phase8.py`、`tests/results/test_registry.json`、`README.md`、`README.zh-CN.md`、`docs/WBS_v1.0.md`（§11.4）、`tests/scripts/run_all.sh`（phase8 行）、`evidence/execution_2026-12-27_p8_contract.md` |

合并顺序：`d4d6c55`（P8-01）→ `e2934a6`（P8-02）→ `7211da4`（P8-03）→ `017fe3f`（P8-04）→ `ad63cde`（P8-05）。

本轮 P8-06 只改上述文档/索引/校验器/注册表/证据文件与 `run_all.sh` 一行，未改 `apps/`、`crates/`、`Cargo.*`、`docs/WBS_Phase1..7`、`wbs_index.json`、`wbs_phase1..7_index.json`、`SEC_Negative_Catalog_*`、`validate_sec_catalog_*`、`validate_wbs_phase1..7.py`、`run_red_green_gate.py`、`red_green_matrix.json`、`LICENSE`、ADR/DEC，未代签任何 ADR/DEC/LICENSE。

## 2. 交付物清单与 API / 抄本契约

- **契约核心**（`apps/aiweb-console/src/contract.rs`）：`CONTRACT_VERSION=1.0.0`，`CONTRACT_BOUNDARY` 明确 `fixture_only; in-process memory only, lost on restart, NOT durable audit evidence; NOT browser / headless browser / sandbox / security acceptance`；纯 std SHA-256（FIPS 180-4 标准向量校验）`sha256_hex`/`is_sha256_hex`（严格 64 位小写 `[0-9a-f]`）；`contract_json()` 输出 13 端点 / 8 错误码 / 4 示例 / 8 场景 ID 的固定字段顺序单行 JSON。
- **抄本核心**（`apps/aiweb-console/src/transcript.rs`）：`canonical_payload()` 由 `{"contract_version":"1.0.0","records":[<seq 升序 RunRecord>]}` 固定字段顺序构成；`transcript_digest()` 对其取 SHA-256；`transcript_json()` 含 `digest_algorithm`、`digest_scope`、`digest`、`canonical`、`record_count`、`records` 与边界文案；`compare_json()` 返回 `expected`/`actual`/`match` 与边界文案；`parse_runs_query`/`filter_runs` 仅允许 `kind=single|batch` 与 `limit=1..=64`，严格拒绝非法参数。摘要仅是进程内可复现性校验和，**不是**持久化审计证据。
- **控制台 API**（`apps/aiweb-console/src/api.rs`、`src/main.rs`）：既有 10 条路由保持不变——`GET /`、`GET /api/health`、`GET /api/capabilities`、`POST /api/invoke`、`GET /api/scenarios`、`POST /api/run`、`POST /api/run-batch`、`GET /api/runs`、`GET /api/report`、`POST /api/reset`。新增 4 条路由：
  - `GET /api/contract`：返回 `contract_json()`。
  - `GET /api/transcript`：返回 `transcript_json()`。
  - `POST /api/compare`：请求体 `{"digest":"<64 位小写 sha256 hex>"}`；非法格式 400 `invalid_digest`，畸形 JSON 400 `malformed_request`。
  - `GET /api/runs?kind=single|batch&limit=N`：严格校验，非法/未知/重复参数或空值返回 400 `invalid_query`，不静默返回全部记录。
  - 8 个错误码：`malformed_request`(400)、`invalid_command`(400)、`unknown_command`(400)、`invalid_scenario`(400)、`unknown_scenario`(400)、`invalid_query`(400)、`invalid_digest`(400)、`not_found`(404)。
- **AI 契约与可复现快照面板 UI**（`apps/aiweb-console/src/ui.rs`）：按钮 `btn-contract`/`btn-transcript`/`btn-verify`，端点常量 `CONTRACT_ENDPOINTS = ['/api/contract', '/api/transcript', '/api/compare']`，仅 `textContent`/`createElement` 渲染，无外部资源、无 `innerHTML`/`eval`，保留既有边界横幅并明示摘要边界文案。
- **SEC 负例目录 v1.6**：`docs/design/SEC_Negative_Catalog_v1.6.md`（AIPWE-SEC-CAT-007，v1.6.0，3 节 26 场景 / 26 守卫，状态 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）与 `tests/scripts/validate_sec_catalog_v16.py`。
- 控制台仅监听 `127.0.0.1`，不联网、不读写文件系统、无第三方 crate。

## 3. 验证命令与退出码

本 worktree 独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p8-06` 实测：

| 命令 | rc | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 通过 |
| `cargo test --workspace --all-targets --quiet` | 0 | 982 passed / 0 failed / 2 ignored（44 个测试目标） |
| `python3 tests/scripts/validate_traceability.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase1.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase2.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase3.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase4.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase5.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase6.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase7.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase8.py` | 0 | 通过（P8-06 新增） |
| `python3 tests/scripts/validate_supply_chain.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v12.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v13.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v14.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v15.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v16.py` | 0 | 通过 |
| `python3 -m json.tool tests/results/wbs_phase8_index.json` | 0 | 通过 |
| `python3 -m json.tool tests/results/test_registry.json` | 0 | 通过 |
| `python3 tests/scripts/release_gate.py` | 4 | BLOCKED：无 `verified_execution.json` 来自真实 Linux 沙箱测试运行 |

- **17 个离线校验器全部 rc=0**（traceability、WBS 主、phase1..phase8、supply_chain、SEC v1.0/v1.2/v1.3/v1.4/v1.5/v1.6）。
- 本 worktree 未运行 `run_red_green_gate.py` 与 `run_all.sh`（共享 mutation 路径留给主会话独立复跑）。

## 4. 真实测试计数

对 `cargo test --workspace --all-targets --quiet` 输出中所有 `test result: ok. N passed` 求和（**44 个测试目标**）：**982 passed / 0 failed / 2 ignored**（`FAILED` 出现 0 次；2 项 stress 按设计 ignored，非 ST 证据）。

测试计数演进：P4 515 → P5 554 → P6 667 → P7 823 → P8 **982**（较 P7 +159）。4 个新增 P8 红测目标自身红测合计 26 项：`contract_regressions` 5、`transcript_regressions` 5、`ui_contract_regressions` 8、`console_contract_regressions` 8；其余增量来自集成测试通过 `#[path]` 引入 `contract`/`transcript`/`ui` 等源模块时一并执行的模块单测。

**crate 布局事实**：`aiweb-console` crate 只有 `main.rs` 二进制入口，**没有 lib target**；`cargo test -p aiweb-console --lib` 因无 lib target 返回 rc=101，属 N/A，不是失败。控制台测试由 `--bin aiweb-console` 或 `--workspace --all-targets` 覆盖（本轮采用后者）。

## 5. 红绿门禁 27→34（34/34）

- `tests/results/red_green_matrix.json`：**34 条**变异，`all_passed=true`；red 均 `test_failed` rc=101、green 均 `ok` rc=0。
- **34/34 红→绿由 P8-05 在隔离 worktree 实测**，并在主工作区 HEAD `ad63cde` 独立复跑确认；本 worktree 未重复运行 `run_red_green_gate.py`，避免与共享路径 `F:/XINGTIAN_wt/mutation` 并发冲突。
- P8-05 新增 7 项变异（#28..#34）：

| # | 变异 | 守卫测试 | 目标 |
| --- | --- | --- | --- |
| 28 | P8-01 contract drops fixture-only boundary flag | `red_p8_01_contract_fixture_only_boundary` | `contract_regressions` |
| 29 | P8-01 sha256 replaced with fixed digest | `red_p8_01_sha256_known_vectors` | `contract_regressions` |
| 30 | P8-01 transcript drops durable-audit boundary | `red_p8_01_transcript_boundary_and_shape` | `transcript_regressions` |
| 31 | P8-01 compare ignores expected digest | `red_p8_01_compare_json_match_and_mismatch` | `transcript_regressions` |
| 32 | P8-01 runs query accepts unknown parameter | `red_p8_01_runs_query_filter_and_reject` | `transcript_regressions` |
| 33 | P8-04 contract and transcript routes missing | `red_p8_04_contract_route_shape` | `console_contract_regressions` |
| 34 | P8-04 invalid runs query silently serves all runs | `red_p8_04_runs_query_invalid_400` | `console_contract_regressions` |

范围诚实声明：红绿门禁仅为夹具级变异验证，不是浏览器、沙箱或安全证据。

## 6. 校验器 17 个 rc=0 与 release_gate rc=4

17 个离线校验器（见第 3 节表）全部 rc=0，覆盖需求追踪、主/阶段 WBS（phase1..phase8）、供应链与 SEC 目录 v1.0/v1.2..v1.6。`python3 tests/scripts/release_gate.py` 返回 rc=4（BLOCKED），原因是 `tests/results/verified_execution.json` 缺失（无真实原生 Linux 沙箱测试运行证据）。

## 7. 未达成项与红线声明

- **G-P8-1、G-P8-2、G-P8-3、G-P8-4 全部未达成**：在 `tests/results/wbs_phase8_index.json` 与 `docs/WBS_Phase8_v1.0.md` §3 中均保持 `achieved=false`、`evidence_file=null`、判定“未达成”。
- `tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4（BLOCKED）。
- ADR/DEC 与 LICENSE 决策保持未签署，本轮不代签任何 ADR/DEC/LICENSE、不修改 `LICENSE`/`Cargo.toml`。
- 56 项群组计划测试逐项保持“未执行”；本阶段不宣称需求覆盖或 AC-01..AC-04 达成。
- 控制台仅监听 `127.0.0.1`，不发起出站连接，不读写文件系统，不引入第三方 crate；契约与抄本只描述既有 `aiweb-core` 夹具，不新增安全语义。
- 契约、抄本、摘要与会话记录仅驻留进程内存、进程重启即丢失、非持久化审计证据。
- **红线**：本次交付是本地回环夹具控制台的 AI 调用契约与可复现快照调用/展示层，**不是**真实浏览器 / 无头浏览器 / DOM / JS 引擎 / OS 沙箱 / 网络实现，**不构成**浏览器兼容证据、安全验收、持久化审计或沙箱可用证明。测试通过、17 个校验器 rc=0 与 34/34 门禁均不得写成任何门槛达成，也不得替代真实 Linux 沙箱执行证据。

## 8. 主工作区最终 HEAD 的独立复跑记录（由主会话合并后补充）

> **占位说明**：P8-06 合并到主工作区 `F:/XINGTIAN` 后，最终 HEAD 的独立复跑（含 `run_red_green_gate.py` 与 `run_all.sh`）由主会话补充，本 worktree 不编造尚未执行的命令与结果。

已真实测得的主工作区合并前基线复跑（HEAD `ad63cde12a7aba68901e775e2558bb93ade8936b`，独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`，日志 `evidence/logs/2026-12-27_p8_pre_sync_test.log`）：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` rc=0，**44 个测试目标合计 982 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored，非 ST 证据）；已注册 16 个离线校验器全部 rc=0（本 P8-06 新增 `validate_wbs_phase8.py` 后为 17 个）；`release_gate.py` rc=4（BLOCKED）。测试计数与本 P8-06 隔离 worktree 实测一致，无冲突或回归。
