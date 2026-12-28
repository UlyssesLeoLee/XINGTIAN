# P9 步骤级轨迹与可复现快照诊断交付执行证据（2026-12-28）

- **run_id**: `p9-delivery-2026-12-28`
- **日期**: 2026-12-28
- **计划基线**: `667bb56`（P8 交付基线）
- **源 SHA（本 worktree 基线）**: `7d70b6e`（`merge P9-05 red-green gate 43 into dev`，已含 P9-01..P9-05 全部合并）
- **最终 SHA（P9 合并提交）**: `7d70b6e`；本 P9-06 同步提交 SHA 见 `git log`（提交信息 `docs: sync P9 diagnostics console delivery and evidence`）
- **隔离 worktree**: `F:/XINGTIAN_wt/p9-06`，分支 `wp-p9-06`（基于 `7d70b6e`，未 rebase / 未 merge）
- **独立 CARGO_TARGET_DIR**: `F:/XINGTIAN_wt/targets/p9-06`
- **工具链**: cargo 1.100.1 / rustc 1.100.1 / Python 3.13.12
- **说明**：本文件只记录真实执行的命令、退出码与计数，不编造日志；本 worktree 的验证独立复跑，不采信子代理自报。本 worktree 未重复运行 `run_red_green_gate.py` 与 `run_all.sh`（避免与共享路径 `F:/XINGTIAN_wt/mutation` 并发冲突）；43/43 结论采信 P9-05 隔离 worktree 实测与已落盘矩阵 `tests/results/red_green_matrix.json`，主工作区最终 HEAD 的独立复跑由主会话合并后补充（见第 8 节）。
- **状态语义**：“交付/通过”仅表示交付物存在且可复现执行，不等于浏览器兼容、无头浏览器实现、安全验收、OS 沙箱可用、持久化审计、需求覆盖或门禁达成。

## 1. 并行 worktree、分支、提交与合并

P9-01..P9-05 由独立 worktree/分支实现并按序合并到 `dev`，P9-06 在独立 worktree 完成同步。

| 工作包 | 分支 | 实现提交 | 合并提交（dev） | 交付物 |
| --- | --- | --- | --- | --- |
| P9-01 | `wp-p9-01` | `22105b1` | `4780a12` | `apps/aiweb-console/src/session.rs`（`MAX_TRACE_ENTRIES=512`、`StepTraceEntry`、`trace_entries()`、`restore_snapshot()`、5 个 `unit_*` 单测）、`src/transcript.rs`（`canonical_payload_for`/`digest_for`，既有输出逐字节不变）、新增 `src/trace.rs`（纯 std 递归下降 JSON 解析器 `parse_json`/`JsonValue`、规范轨迹与快照及三摘要、`parse_snapshot`/`verify_json`/`import_json`/`diff_json`/`extension_contract_json`、7 个 `unit_*` 单测）、`tests/trace_core_regressions.rs`（7 红测） |
| P9-02 | `wp-p9-02` | `1ac67b1` | `124c08e` | `apps/aiweb-console/src/ui.rs`「快照导出与轨迹诊断 / Snapshot export & trace diagnostics」面板扩展、`tests/ui_diagnostics_regressions.rs`（8 红测） |
| P9-03 | `wp-p9-03` | `ae79acf` | `5481088` | `docs/design/SEC_Negative_Catalog_v1.7.md`（AIPWE-SEC-CAT-008，v1.7.0，3 节 23 场景 / 23 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）、`tests/scripts/validate_sec_catalog_v17.py`（v1.0..v1.6 整文件 SHA-256 固定），`run_all.sh` 追加 v17 校验行 |
| P9-04 | `wp-p9-04` | `c29a474` + 去重清理 `6a114a3` | `f55d5dc` | `src/api.rs` + `src/main.rs` 接入 6 条新路由与严格校验；6 个既有 API 集成测试补齐 `#[path="../src/trace.rs"] mod trace;`，移除 `api.rs` 的 `cfg(test)` 镜像逻辑；`tests/console_diagnostics_regressions.rs`（8 红测） |
| P9-05 | `wp-p9-05` | `3efaa22` | `7d70b6e` | `tests/scripts/run_red_green_gate.py` 35→43（新增 8 项 P9 变异 #36..#43），`tests/results/red_green_matrix.json` 43 条 `all_passed=true` |
| P9-06 | `wp-p9-06` | 本提交（见 `git log`） | 未合并（独立 worktree 同步交付） | `docs/WBS_Phase9_v1.0.md`、`tests/results/wbs_phase9_index.json`、`tests/scripts/validate_wbs_phase9.py`、`tests/results/test_registry.json`、`README.md`、`README.zh-CN.md`、`docs/WBS_v1.0.md`（§11.5）、`tests/scripts/run_all.sh`（phase9 行）、`tests/scripts/run_all.ps1`（全部离线校验器）、`.github/workflows/ci.yml`（红绿门禁步骤）、`evidence/execution_2026-12-28_p9_diagnostics.md` |

合并顺序：`4780a12`（P9-01）→ `124c08e`（P9-02）→ `5481088`（P9-03）→ `f55d5dc`（P9-04）→ `7d70b6e`（P9-05）。

本轮 P9-06 只改上述文档/索引/校验器/注册表/脚本/证据文件，未改 `apps/`、`crates/`、`Cargo.*`、`docs/WBS_Phase1..8`、`wbs_index.json`、`wbs_phase1..8_index.json`、`SEC_Negative_Catalog_*`、`validate_sec_catalog_*`、`validate_wbs_phase1..8.py`、`run_red_green_gate.py`、`red_green_matrix.json`、`LICENSE`、ADR/DEC，未代签任何 ADR/DEC/LICENSE。

## 2. 交付物清单与 API / 快照契约

- **轨迹核心**（`apps/aiweb-console/src/session.rs`、`src/transcript.rs`）：`MAX_TRACE_ENTRIES=512`；`StepTraceEntry` 含 `seq`、`scenario`、`step`、`expected`、`outcome`、`detail`；`trace_entries()` 与 `restore_snapshot(records, entries)` 支持有界轨迹读取与严格校验后的会话恢复，并保持 `seq` 单调不复用；`transcript.rs` 新增 `canonical_payload_for`/`digest_for`，既有 `canonical_payload()`/`transcript_digest()`/`transcript_json()`/`compare_json()` 输出逐字节不变。
- **规范轨迹 / 快照与三摘要**（新增 `apps/aiweb-console/src/trace.rs`）：`TRACE_VERSION="1.0.0"`、`P9_CONTRACT_VERSION="1.1.0"`、`BOUNDARY` 明确 `fixture_only; in-process memory only, lost on restart, NOT durable audit evidence; NOT browser / headless browser / sandbox / security acceptance`。纯 std 递归下降 JSON 解析器 `parse_json`/`JsonValue`（最大嵌套深度 64，保留对象键插入顺序与数字字面量，拒绝尾随垃圾与非法转义）。`canonical_trace_for(entries)` 固定字段顺序 `{"contract_version":"1.0.0","entries":[{"seq":N,"scenario":"...","step":"...","expected":"...","outcome":"...","detail":"..."},...]}`；`canonical_snapshot_for(records, entries, session_digest, trace_digest)` 固定字段顺序 `{"contract_version":"1.0.0","trace_version":"1.0.0","session_digest":"<hex>","trace_digest":"<hex>","records":[...],"entries":[...]}`。`session_digest` 复用 `transcript::digest_for(records)`，`trace_digest` 为规范轨迹 SHA-256，`snapshot_digest` 为规范快照 SHA-256；三个摘要均仅为进程内可复现性校验和，**不是**持久化审计证据。
- **严格解析语义**：`parse_snapshot` 校验边界文案、版本号、三个 64 位小写十六进制摘要、`records <= MAX_RECORDS`、`entries <= MAX_TRACE_ENTRIES`、记录/步骤字段与枚举，并重新计算三摘要逐一比对，任何不符返回 `Err("invalid_snapshot")`。`verify_json` 返回 `valid`、三摘要、当前会话/轨迹摘要与 `matches_current_session`/`matches_current_trace`；`import_json` 通过校验后调用 `restore_snapshot`；`diff_json` 返回 `equal`、`session_digest_equal`、`trace_digest_equal`、左右计数与 `first_record_mismatch`/`first_entry_mismatch`。
- **控制台 API**（`apps/aiweb-console/src/api.rs`、`src/main.rs`）：既有 P8 13 条路由语义逐字节不变，新增 6 条路由：
  - `GET /api/trace`：返回 `trace_json()`。
  - `GET /api/export`：返回 `snapshot_json()`。
  - `POST /api/verify`：请求体 `{"snapshot":"<snapshot json string>"}`；非法快照 400 `invalid_snapshot`。
  - `POST /api/import`：请求体 `{"snapshot":"<snapshot json string>"}`；非法快照 400 `invalid_snapshot`。
  - `POST /api/diff`：请求体 `{"left":"<snapshot json string>","right":"<snapshot json string>"}`；非法请求或快照 400 `invalid_diff`。
  - `GET /api/contract-p9`：返回 `extension_contract_json()`（P9 扩展契约、6 条端点、请求形状与错误码）。
- **诊断面板 UI**（`apps/aiweb-console/src/ui.rs`）：按钮 `btn-export`、`btn-trace`、`btn-verify-snapshot`（避免与 P8 `btn-verify` 冲突）、`btn-import`、`btn-diff`，输入框 `snapshot-input`、`compare-input`，输出区 `diagnostics`，端点常量 `TRACE_ENDPOINTS = ['/api/trace', '/api/export', '/api/verify', '/api/import', '/api/diff', '/api/contract-p9']`；仅 `textContent`/`createElement` 渲染，无外部资源、无 `innerHTML`/`eval`，保留边界横幅与非持久化文案。
- **SEC 负例目录 v1.7**：`docs/design/SEC_Negative_Catalog_v1.7.md`（AIPWE-SEC-CAT-008，v1.7.0，3 节 23 场景 / 23 守卫，状态 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）与 `tests/scripts/validate_sec_catalog_v17.py`。
- 控制台仅监听 `127.0.0.1`，不联网、不读写文件系统、无第三方 crate。

## 3. 验证命令与退出码

本 worktree 独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p9-06` 实测：

| 命令 | rc | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 通过 |
| `cargo test --workspace --all-targets --quiet` | 0 | 1309 passed / 0 failed / 2 ignored（48 个测试目标） |
| `python3 tests/scripts/validate_traceability.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase1.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase2.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase3.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase4.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase5.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase6.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase7.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase8.py` | 0 | 通过 |
| `python3 tests/scripts/validate_wbs_phase9.py` | 0 | 通过（P9-06 新增） |
| `python3 tests/scripts/validate_supply_chain.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v12.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v13.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v14.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v15.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v16.py` | 0 | 通过 |
| `python3 tests/scripts/validate_sec_catalog_v17.py` | 0 | 通过 |
| `python3 -m json.tool tests/results/wbs_phase9_index.json` | 0 | 通过 |
| `python3 -m json.tool tests/results/test_registry.json` | 0 | 通过 |
| `python3 tests/scripts/release_gate.py` | 4 | BLOCKED：无 `verified_execution.json` 来自真实 Linux 沙箱测试运行 |

- **19 个离线校验器全部 rc=0**（traceability、WBS 主、phase1..phase9、supply_chain、SEC v1.0/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7）。
- 本 worktree 未运行 `run_red_green_gate.py` 与 `run_all.sh`（共享 mutation 路径留给主会话独立复跑）。

## 4. 真实测试计数

对 `cargo test --workspace --all-targets --quiet` 输出中所有 `test result: ok. N passed` 求和（**48 个测试目标**）：**1309 passed / 0 failed / 2 ignored**（`FAILED` 出现 0 次；2 项 stress 按设计 ignored，非 ST 证据）。

测试计数演进：P4 515 → P5 554 → P6 667 → P7 823 → P8-06 982 → P8-07 **1074** → P9 **1309**（较 P8-07 +235）。3 个新增 P9 红测目标自身红测合计 23 项：`trace_core_regressions` 7、`ui_diagnostics_regressions` 8、`console_diagnostics_regressions` 8；其余增量来自集成测试通过 `#[path]` 引入 `trace`/`session`/`ui` 等源模块时一并执行的模块单测。

**crate 布局事实**：`aiweb-console` crate 只有 `main.rs` 二进制入口，**没有 lib target**；`cargo test -p aiweb-console --lib` 因无 lib target 返回 rc=101，属 N/A，不是失败。控制台测试由 `--bin aiweb-console` 或 `--workspace --all-targets` 覆盖（本轮采用后者）。

## 5. 红绿门禁 35→43（43/43）

- `tests/results/red_green_matrix.json`：**43 条**变异，`all_passed=true`；red 均 `test_failed` rc=101、green 均 `ok` rc=0。
- **43/43 红→绿由 P9-05 在隔离 worktree 实测**，并在主工作区 HEAD `7d70b6e` 独立复跑确认；本 worktree 未重复运行 `run_red_green_gate.py`，避免与共享路径 `F:/XINGTIAN_wt/mutation` 并发冲突。
- P9-05 新增 8 项变异（#36..#43）：

| # | 变异 | 守卫测试 | 目标 |
| --- | --- | --- | --- |
| 36 | P9-01 step trace not captured on record | `red_p9_01_trace_captures_steps_and_digest` | `trace_core_regressions` |
| 37 | P9-01 snapshot digest verification disabled | `red_p9_01_snapshot_verify_detects_tampering` | `trace_core_regressions` |
| 38 | P9-01 import skips session restore | `red_p9_01_snapshot_import_restores_session_and_trace` | `trace_core_regressions` |
| 39 | P9-01 diff always reports equal | `red_p9_01_snapshot_diff_reports_differences` | `trace_core_regressions` |
| 40 | P9-02 diagnostics endpoint list missing | `red_p9_02_diagnostics_endpoints_listed` | `ui_diagnostics_regressions` |
| 41 | P9-02 diagnostics panel buttons missing | `red_p9_02_diagnostics_panel_buttons_present` | `ui_diagnostics_regressions` |
| 42 | P9-04 diagnostics routes missing | `red_p9_04_export_route_shape` | `console_diagnostics_regressions` |
| 43 | P9-04 invalid snapshot accepted by verify route | `red_p9_04_verify_route_valid_and_tampered` | `console_diagnostics_regressions` |

范围诚实声明：红绿门禁仅为夹具级变异验证，不是浏览器、沙箱或安全证据。

## 6. 校验器 19 个 rc=0 与 release_gate rc=4

19 个离线校验器（见第 3 节表）全部 rc=0，覆盖需求追踪、主/阶段 WBS（phase1..phase9）、供应链与 SEC 目录 v1.0/v1.2..v1.7。`python3 tests/scripts/release_gate.py` 返回 rc=4（BLOCKED），原因是 `tests/results/verified_execution.json` 缺失（无真实原生 Linux 沙箱测试运行证据）。

## 7. 未达成项与红线声明

- **G-P9-1、G-P9-2、G-P9-3、G-P9-4 全部未达成**：在 `tests/results/wbs_phase9_index.json` 与 `docs/WBS_Phase9_v1.0.md` §3 中均保持 `achieved=false`、`evidence_file=null`、判定“未达成”。
- `tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4（BLOCKED）。
- ADR/DEC 与 LICENSE 决策保持未签署，本轮不代签任何 ADR/DEC/LICENSE、不修改 `LICENSE`/`Cargo.toml`。
- 56 项群组计划测试逐项保持“未执行”；本阶段不宣称需求覆盖或 AC-01..AC-04 达成。
- 控制台仅监听 `127.0.0.1`，不发起出站连接，不读写文件系统，不引入第三方 crate；轨迹与快照只描述既有 `aiweb-core` 夹具，不新增安全语义。
- 轨迹、快照、三摘要与会话记录仅驻留进程内存、进程重启即丢失、非持久化审计证据。
- **红线**：本次交付是本地回环夹具控制台的步骤级轨迹与可复现快照诊断调用/展示层，**不是**真实浏览器 / 无头浏览器 / DOM / JS 引擎 / OS 沙箱 / 网络实现，**不构成**浏览器兼容证据、安全验收、持久化审计或沙箱可用证明。测试通过、19 个校验器 rc=0 与 43/43 门禁均不得写成任何门槛达成，也不得替代真实 Linux 沙箱执行证据。

## 8. 主工作区最终 HEAD 的独立复跑记录

> **合并前基线（HEAD `7d70b6e`，独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）**：主工作区已独立复跑 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet`，均 rc=0，**48 个测试目标合计 1309 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored，非 ST 证据；日志 `evidence/logs/2026-12-28_p9_pre_sync_test.log`）；18 个已注册离线校验器全部 rc=0，`release_gate.py` rc=4（BLOCKED）；本 P9-06 新增 `validate_wbs_phase9.py` 后为 **19 个离线校验器**。

> **主工作区最终 HEAD 独立复跑（HEAD `913f67f3c84c10a04ea036157652f08ae62a5555`，独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）**：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` rc=0，**48 个测试目标合计 1309 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored，非 ST 证据；日志 `evidence/logs/2026-12-28_p9_final_test.log`）。**19 个离线校验器**全部 rc=0（traceability、WBS 主、phase1..phase9、supply_chain、SEC v1.0/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7）；`python3 tests/scripts/run_red_green_gate.py` rc=0、**43/43 PASS**（日志 `evidence/logs/2026-12-28_p9_final_gate.log`，0 次 INFRA_ERROR，`tests/results/red_green_matrix.json` 43 条 `all_passed=true`，red 均 `test_failed` rc=101、green 均 `ok` rc=0）；`bash tests/scripts/run_all.sh` rc=0（日志 `evidence/logs/2026-12-28_p9_final_runall.log`）；`python3 tests/scripts/release_gate.py` rc=4（BLOCKED，`verified_execution.json` 缺失）。总控日志 `evidence/logs/2026-12-28_p9_final_verify.log`。

> **实机回环验证（`cargo run -p aiweb-console`，Python `urllib`）**：`GET /api/health` 200；`GET /api/contract-p9` 200（`version=1.1.0`，6 端点 / 2 新错误码 / 3 示例）；空白会话 `GET /api/trace`（`entry_count=0`）与 `GET /api/export`（三摘要 64 位小写 hex）；`POST /api/verify` 对当前快照返回 200 `valid:true`、`matches_current_session:true`；运行单场景与批量 8 场景后 `GET /api/trace` 得 85 条步骤轨迹、`GET /api/export` 得 2 条记录 / 85 条轨迹，`POST /api/verify` 对当前快照 `matches_current_session:true` / `matches_current_trace:true`，对旧快照 `matches_current_session:false`，`POST /api/diff` 比较新旧快照得 `valid:true`、`equal:false`；`POST /api/reset` 后 `POST /api/import` 恢复旧快照得 200 `ok:true`、2 条记录 / 85 条轨迹，恢复后的 `/api/transcript` 与 `/api/trace` 摘要与导出前一致；篡改 `snapshot_digest` 的导入返回 400 `{"ok":false,"error":"invalid_snapshot"}` 且会话不变；非法 verify/ diff 请求体分别返回 400 `invalid_snapshot` / `invalid_diff`；`GET /` 含 P9 面板 `btn-verify-snapshot`、`TRACE_ENDPOINTS`、`/api/contract-p9` 与 P5–P8 既有面板元素。验证结束后已终止控制台进程。

> **未达成项与红线**：G-P9-1..G-P9-4 全部保持未达成（`achieved=false`、`evidence_file=null`）；`verified_execution.json` 缺失，`release_gate.py` 保持 rc=4；56 项群组计划逐项保持“未执行”；ADR/DEC 与 LICENSE 决策未签署；公网保持关闭。轨迹、快照、三摘要与会话记录仅驻留进程内存、重启即丢失、**不是**持久化审计证据；控制台是本地回环夹具的 AI 调用/展示层，**不是**真实无头浏览器 / DOM / JS / OS 沙箱 / 网络实现，不构成浏览器兼容、安全验收或需求覆盖结论。

## 10. P9-07 交付清单与 WBS 口径收尾

> **范围与基线**：独立 worktree `F:/XINGTIAN_wt/p9-07`（分支 `wp-p9-07`，基线 `6025b93`）仅针对两项交付滞后缺口做清单与文档一致性修整，不触碰 `apps/`、`crates/`、`Cargo.*`、`LICENSE`、ADR/DEC、SEC 负例目录、校验器、红绿门禁脚本/矩阵、P1..P8 文档与索引、CI 与 `run_all.*`，不代签任何 ADR/DEC/LICENSE，不创建 `tests/results/verified_execution.json`，未运行 `run_red_green_gate.py` 与 `run_all.sh`。

- **`MANIFEST.sha256` 42/42 同步**：原 42 条文件路径与顺序完全不变，仅按当前磁盘真实字节更新每条 SHA-256（`hashlib.sha256(path.read_bytes()).hexdigest()`，`<64位小写hex>  <path>`）；逐条复核 42/42 一致；未新增或删除行，未改动排序。该清单为完整性清单，仓库内无脚本/校验器/CI 引用。
- **P9 WBS 最终复跑口径校准**：`docs/WBS_Phase9_v1.0.md` §5 第 70 行末尾「主工作区最终 HEAD 的独立复跑由主会话合并后补充。」已校准为主工作区最终 HEAD `913f67f3c84c10a04ea036157652f08ae62a5555` 的独立复跑已由主会话完成并回填至本证据 §8（48 套件 1309 passed / 0 failed / 2 ignored、19 校验器 rc=0、43/43 门禁、`release_gate.py` rc=4）；同节其余内容逐字不变。
- **本 worktree 复核结果**：19 个离线校验器（traceability、WBS 主、phase1..phase9、supply_chain、SEC v1.0/v1.2..v1.7）全部 rc=0；`python3 tests/scripts/release_gate.py` 保持 rc=4（BLOCKED，`verified_execution.json` 缺失）；`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0（`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p9-07`）。`tests/results/wbs_phase9_index.json` 无需同步，保持未改动。
- **红线与门槛状态不变**：本项仅为清单与文档一致性修整，不改变任何门槛/红线状态；G-P9-1..G-P9-4 仍全部未达成（`achieved=false`、`evidence_file=null`），`release_gate.py` 保持 rc=4，56 项群组计划仍“未执行”，ADR/DEC 与 LICENSE 决策仍未签署；43/43 门禁与 19 校验器 rc=0 均不代表门槛达成。

### P9-08 清单哈希口径校准（2026-12-28）

> **缺陷现象**：本机 `core.autocrlf=true`。主工作区 `F:/XINGTIAN` 中 27 个清单文件磁盘为 CRLF、git blob 为 LF，另 13 个文件磁盘与 blob 均为 LF；新 worktree checkout 后全部 40 个文本文件磁盘均为 CRLF。P9-07 按「磁盘字节」（`hashlib.sha256(path.read_bytes()).hexdigest()`）生成的 `MANIFEST.sha256` 在主工作区 42/42 一致，但合并到新 checkout 的工作树时 13 条不匹配；反之若按新 worktree 磁盘字节生成，在主工作区有 27 条不匹配——磁盘字节口径在任何混合行尾环境中都不可复现。
>
> **口径修正**：`MANIFEST.sha256` 保持原有 42 条路径与顺序完全不变，每条哈希改为基于仓库中已提交的规范 git blob 字节的 `hashlib.sha256(subprocess.run(['git','show','HEAD:'+path], capture_output=True, check=True).stdout).hexdigest()`；`MANIFEST.sha256` 自身不在清单内，无需自引用。**不按工作区磁盘字节校验，以免 core.autocrlf 造成误报**。
>
> **双目录只读校验结果**：在 `F:/XINGTIAN_wt/p9-08`（分支 `wp-p9-08`，基线 `6d77a2e`）与 `F:/XINGTIAN` 分别仅以 `git show HEAD:<path>` 只读口径逐条比对，均为 **42/42 一致**（主工作区未改动任何文件）。可复现只读校验命令（Python 一行）：`python3 -c "import hashlib,subprocess;lines=open('MANIFEST.sha256',encoding='utf-8').read().splitlines();print(sum(1 for l in lines if l.split('  ',1)[0]==hashlib.sha256(subprocess.run(['git','show','HEAD:'+l.split('  ',1)[1]],capture_output=True,check=True).stdout).hexdigest()),'/',len(lines))"`，或逐条用 `git show HEAD:<path> | sha256sum` 与清单比对。
>
> **红线与门槛状态不变**：本项仅为清单哈希口径与文档一致性校准；G-P9-1..G-P9-4 仍全部未达成，`verified_execution.json` 仍缺失，`release_gate.py` 保持 rc=4（BLOCKED），未运行 `run_red_green_gate.py` 与 `run_all.sh`；19 个离线校验器 rc=0，`cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets -- -D warnings` rc=0。
