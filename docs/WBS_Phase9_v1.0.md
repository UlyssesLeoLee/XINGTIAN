---
document_id: AIPWE-WBS-P9-001
title: Phase 9 — 步骤级轨迹、可复现快照与诊断工作台
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-28
predecessor: AIPWE-WBS-P8-001 v1.0（docs/WBS_Phase8_v1.0.md，7 个工作包 / 4 道门槛未达成，P8-07 已交付）
---

# Phase 9 — 步骤级轨迹、可复现快照与诊断工作台

> **定位**：P8 交付了机器可读的 AI 调用契约、规范会话抄本与本地回环 HTTP 分帧修复，但会话仅有聚合级 `RunRecord`，无法复现单步轨迹或导出/校验/比对可复现快照。本阶段在本地回环控制台新增**有界步骤级轨迹**（`MAX_TRACE_ENTRIES=512`）、**规范轨迹与快照 SHA-256 三摘要**（session / trace / snapshot）、**快照导出 / 校验 / 导入 / 差异比对 API**（6 条新路由）、**诊断面板 UI**与 SEC 负例目录 v1.7，并将红绿变异门禁从 35 扩展到 43。所有轨迹、快照与摘要仅驻留进程内存，进程重启即丢失，**不是**持久化审计证据。

> **状态语义（不可违背）**：“完成”仅表示交付物存在且可复现执行，**不等于**浏览器兼容、无头浏览器实现、安全验收、OS 沙箱可用、协议一致、持久化审计或 ADR/DEC 签署。`verified_execution.json` 不存在期间，`release_gate.py` 保持 rc=4（BLOCKED），本阶段门槛保持未达成，56 项群组计划测试逐项保持“未执行”。

> **边界声明**：本阶段只编排既有 `aiweb-core` 夹具与 P5..P8 控制台能力，不新增安全语义、不启动真实网页、不发起网络请求、不读写文件系统、不引入第三方 crate。纯 std 递归下降 JSON 解析器（`parse_json` / `JsonValue`，最大深度 64）与纯 std SHA-256 仅用于进程内规范表示的可复现性校验和。控制台只监听 `127.0.0.1`。

## 1. 工作包

| 编号 | 名称 | 交付物 | 状态 |
| --- | --- | --- | --- |
| P9-01 | 步骤级轨迹与可复现快照核心 | `apps/aiweb-console/src/session.rs`（`MAX_TRACE_ENTRIES=512`、`StepTraceEntry`、`trace_entries()`、`restore_snapshot()`、5 个 `unit_*` 单测）、`src/transcript.rs`（`canonical_payload_for`/`digest_for`，既有输出逐字节不变）、新增 `src/trace.rs`（`parse_json`/`JsonValue`、`canonical_trace_for`/`canonical_trace`/`trace_digest`/`trace_json`、`canonical_snapshot_for`/`canonical_snapshot`/`snapshot_digest`/`snapshot_json`、`parse_snapshot`/`verify_json`/`import_json`/`diff_json`/`extension_contract_json`、7 个 `unit_*` 单测）、`apps/aiweb-console/tests/trace_core_regressions.rs`（7 红测） | 已交付（索引 token：`fixture_tests_passed`） |
| P9-02 | 快照导出与轨迹诊断面板 UI | `apps/aiweb-console/src/ui.rs`（「快照导出与轨迹诊断 / Snapshot export & trace diagnostics」面板、`btn-export`/`btn-trace`/`btn-verify-snapshot`/`btn-import`/`btn-diff`、`snapshot-input`/`compare-input`/`diagnostics`、`TRACE_ENDPOINTS`、仅 `textContent` 渲染、边界文案）、`apps/aiweb-console/tests/ui_diagnostics_regressions.rs`（8 红测） | 已交付（索引 token：`fixture_tests_passed`） |
| P9-03 | SEC 负例目录 v1.7 与诊断守卫映射 | `docs/design/SEC_Negative_Catalog_v1.7.md`（AIPWE-SEC-CAT-008，v1.7.0，3 节 23 场景 / 23 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）、`tests/scripts/validate_sec_catalog_v17.py`（v1.0..v1.6 整文件 SHA-256 固定）、`tests/scripts/run_all.sh`（追加 v17 校验行） | 已交付（索引 token：`fixture_tests_passed`） |
| P9-04 | 轨迹 / 导出 / 校验 / 导入 / 差异 / 扩展契约 API 接线 | `apps/aiweb-console/src/api.rs`、`src/main.rs`、`apps/aiweb-console/tests/console_diagnostics_regressions.rs`（8 红测）；6 个既有 API 集成测试补齐 `#[path="../src/trace.rs"] mod trace;`，移除 `api.rs` 中 `cfg(test)` 镜像 | 已交付（索引 token：`fixture_tests_passed`） |
| P9-05 | 红绿门禁 35→43 | `tests/scripts/run_red_green_gate.py`（新增 8 项 P9 变异 #36..#43）、`tests/results/red_green_matrix.json`（43 条 `all_passed=true`，43/43 PASS） | 已交付（索引 token：`fixture_tests_passed`） |
| P9-06 | 测试、WBS/索引、校验器、注册表、双语 README、证据同步 | `docs/WBS_Phase9_v1.0.md`、`tests/results/wbs_phase9_index.json`、`tests/scripts/validate_wbs_phase9.py`、`tests/results/test_registry.json`、`README.md`、`README.zh-CN.md`、`docs/WBS_v1.0.md`（§11.5）、`tests/scripts/run_all.sh`（phase9 行）、`tests/scripts/run_all.ps1`（全部离线校验器）、`.github/workflows/ci.yml`（红绿门禁步骤）、`evidence/execution_2026-12-28_p9_diagnostics.md` | 已交付（索引 token：`delivery_synced`） |

**明确不做**：不实现真实 DOM/JS/布局/渲染；不启动不可信网页；不创建 namespace/cgroup/seccomp；不做 DNS/网络出站；不落盘审计日志或引入数据库；不引入任何第三方 crate；不新增 `aiweb-core` 安全边界语义；不修改 `LICENSE`/`Cargo.toml` 授权声明；不代签 ADR/DEC；不把夹具通过写成浏览器兼容、安全验收或持久化审计合规。

## 2. 接口契约

- **轨迹与摘要核心**（`apps/aiweb-console/src/session.rs`、`src/trace.rs`、`src/transcript.rs`）：
  - `MAX_TRACE_ENTRIES=512`：`StepTraceEntry` 记录 `seq`、`scenario`、`step`、`expected`、`outcome`、`detail`；`record_single`/`record_batch` 按步骤执行顺序追加轨迹，超出上限按 FIFO 淘汰；`trace_entries()` 返回当前轨迹拷贝；`restore_snapshot(records, entries)` 在严格校验后恢复进程内会话与轨迹并保持 `seq` 单调不复用；`reset()` 同时清空会话记录与轨迹。
  - `transcript.rs` 新增 `canonical_payload_for(records)`/`digest_for(records)`，使快照可复用会话规范表示与 SHA-256 摘要，既有 `canonical_payload()`/`transcript_digest()`/`transcript_json()`/`compare_json()` 输出逐字节不变。
  - 纯 std 递归下降 JSON 解析器 `parse_json`/`JsonValue`：支持对象（保留键插入顺序）、数组、字符串（转义与 `\uXXXX`）、数字（保留原始字面量）、`true`/`false`/`null`，最大嵌套深度 64，拒绝尾随垃圾、非法转义与控制字符。
  - 规范轨迹形状：`canonical_trace_for(entries)` 输出固定字段顺序 `{"contract_version":"1.0.0","entries":[{"seq":N,"scenario":"...","step":"...","expected":"...","outcome":"...","detail":"..."},...]}`；`TRACE_VERSION="1.0.0"`、`P9_CONTRACT_VERSION="1.1.0"`、`trace_digest()` 为其 SHA-256；`trace_json()` 含 `fixture_only`、`acceptance`、`boundary`、`version`、`digest_algorithm`、`digest_scope`、`digest`、`canonical`、`entry_count`、`entries`。
  - 规范快照与三摘要：`canonical_snapshot_for(records, entries, session_digest, trace_digest)` 输出固定字段顺序 `{"contract_version":"1.0.0","trace_version":"1.0.0","session_digest":"<64 位小写 hex>","trace_digest":"<64 位小写 hex>","records":[...],"entries":[...]}`。`session_digest` 复用 `transcript::digest_for(records)`，`trace_digest` 为规范轨迹 SHA-256，`snapshot_digest` 为规范快照 SHA-256；三摘要均为进程内可复现性校验和，**不是**持久化审计证据、签名或安全保证。
  - `snapshot_json()` 含 `fixture_only:true`、`acceptance:"fixture_only"`、`boundary`、`snapshot_version`、`contract_version`、`trace_version`、`digest_algorithm:"sha256"`、`digest_scope`、`session_digest`、`trace_digest`、`snapshot_digest`、`records`、`entries`。
  - `parse_snapshot(input)` 严格校验边界文案、版本号、三个 64 位小写十六进制摘要、`records <= MAX_RECORDS` 与 `entries <= MAX_TRACE_ENTRIES`、记录/步骤枚举与字段，并**重新计算**三摘要与声明值逐一比对，任何不符返回 `Err("invalid_snapshot")`。
- **6 条新路由**（既有 P8 13 条路由语义逐字节不变，控制台合计 19 条路径 / 查询变体）：
  1. `GET /api/trace` — 返回 `trace_json()`（步骤级轨迹与轨迹摘要、边界文案）。
  2. `GET /api/export` — 返回 `snapshot_json()`（可复现进程内快照与三摘要）。
  3. `POST /api/verify` — 请求体 `{"snapshot":"<snapshot JSON 字符串>"}`；`verify_json` 返回 `valid`、`snapshot_digest`、`session_digest`、`trace_digest`、`current_session_digest`、`current_trace_digest`、`matches_current_session`、`matches_current_trace`；缺失/畸形字段或快照校验失败返回 400 `invalid_snapshot`。
  4. `POST /api/import` — 请求体 `{"snapshot":"<snapshot JSON 字符串>"}`；通过 `parse_snapshot` 后调用 `restore_snapshot`，返回 `ok`、`restored_records`、`restored_entries` 与三摘要；非法快照 400 `invalid_snapshot`。
  5. `POST /api/diff` — 请求体 `{"left":"<snapshot JSON 字符串>","right":"<snapshot JSON 字符串>"}`；返回 `valid`、`equal`、`session_digest_equal`、`trace_digest_equal`、`records_left`/`records_right`、`entries_left`/`entries_right`、`first_record_mismatch`、`first_entry_mismatch`；缺失/畸形字段或任一快照非法返回 400 `invalid_diff`。
  6. `GET /api/contract-p9` — 返回 `extension_contract_json()`（P9 扩展契约：`P9_CONTRACT_VERSION=1.1.0`、6 条端点、请求形状、错误码与示例）。
- **错误码**：新增 `invalid_snapshot`(400) 与 `invalid_diff`(400)，与 P8 的 `malformed_request`(400)、`invalid_command`(400)、`unknown_command`(400)、`invalid_scenario`(400)、`unknown_scenario`(400)、`invalid_query`(400)、`invalid_digest`(400)、`not_found`(404) 并列。
- **UI 面板**（`apps/aiweb-console/src/ui.rs`）：扩展「快照导出与轨迹诊断 / Snapshot export & trace diagnostics」面板，含 5 个操作按钮 `btn-export`、`btn-trace`、`btn-verify-snapshot`（避免与 P8 `btn-verify` 冲突）、`btn-import`、`btn-diff`，输入框 `snapshot-input`、`compare-input`，输出区 `diagnostics`；端点常量 `TRACE_ENDPOINTS = ['/api/trace', '/api/export', '/api/verify', '/api/import', '/api/diff', '/api/contract-p9']`；仅 `textContent`/`createElement` 渲染，无外部资源、无 `innerHTML`/`eval`；保留既有边界横幅与非持久化审计证据文案。
- **代码接线事实**（P9-04）：`src/api.rs` + `src/main.rs` 接入 6 条新路由与严格校验分支；6 个既有 API 集成测试补齐 `#[path="../src/trace.rs"] mod trace;`，移除 `api.rs` 中 `cfg(test)` 镜像逻辑；既有 P8 13 条路由语义不变。

## 3. 门槛

| 门槛 | 名称 | 判据 | 当前判定 |
| --- | --- | --- | --- |
| G-P9-1 | 轨迹与可复现快照可复现 | 轨迹/快照核心、UI、API 三组红测全绿、变异证伪（35→43） | 未达成（夹具红测与 43/43 门禁已实测，门槛未评审） |
| G-P9-2 | 零依赖与供应链一致 | 供应链校验器 rc=0、Cargo.lock 仍仅三个本地包 | 未达成（供应链 rc=0，门槛未评审） |
| G-P9-3 | 交付同步 | 索引/注册表/双语 README/证据齐备、19 个离线校验器 rc=0 | 未达成（交付已同步，门槛未评审） |
| G-P9-4 | P9 出关评审 | G-P9-1..3 + 真实 Linux 沙箱证据 + ADR/DEC 签署 | 未达成（`verified_execution.json` 缺失） |

## 4. 验证

交付前：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet`、19 个离线校验器（含 `validate_wbs_phase9.py` 与 `validate_sec_catalog_v17.py`）、红绿门禁 43 项、`run_all.sh`、`release_gate.py`（预期 rc=4）。主工作区独立复跑，不采信子代理自报。P9-01..P9-05 在各隔离 worktree 实测并落盘 43 条变异矩阵；本 P9-06 在独立 worktree `F:/XINGTIAN_wt/p9-06` 完成文档/索引/校验器/注册表/脚本/证据同步。本 worktree 未重复运行 `run_red_green_gate.py` 与 `run_all.sh`（共享 mutation 路径留给主会话独立复跑）；主会话合并最终 HEAD 后的独立复跑由主会话补充（见证据 §8）。

## 5. 集成记录

- **计划基线**：`667bb56`（P8 交付基线，P9 全部工作包在其上展开）。P9-01..P9-05 由独立 worktree/分支实现并按序合并到 `dev`；P9-06 在独立 worktree `F:/XINGTIAN_wt/p9-06`（分支 `wp-p9-06`，基于 `7d70b6e`，未 rebase / 未 merge）完成同步交付。
- **第一波（轨迹核心、UI、目录）**：P9-01（实现提交 `22105b1`，合并 `4780a12`）交付 `apps/aiweb-console/src/session.rs` 的 `MAX_TRACE_ENTRIES=512`、`StepTraceEntry`、`trace_entries()`、`restore_snapshot()` 与 5 个 `unit_*` 单测；`src/transcript.rs` 的 `canonical_payload_for`/`digest_for`（既有输出逐字节不变）；新增 `src/trace.rs`（纯 std 递归下降 JSON 解析器 `parse_json`/`JsonValue`，`canonical_trace_for`/`canonical_trace`/`trace_digest`/`trace_json`，`canonical_snapshot_for`/`canonical_snapshot`/`snapshot_digest`/`snapshot_json`，`parse_snapshot`/`verify_json`/`import_json`/`diff_json`/`extension_contract_json`，7 个 `unit_*` 单测）；`tests/trace_core_regressions.rs` 7 红测。P9-02（实现提交 `1ac67b1`，合并 `124c08e`）扩展 `src/ui.rs`「快照导出与轨迹诊断 / Snapshot export & trace diagnostics」面板（`btn-export`/`btn-trace`/`btn-verify-snapshot`/`btn-import`/`btn-diff`、`snapshot-input`/`compare-input`/`diagnostics`、`TRACE_ENDPOINTS`、仅 `textContent` 渲染与边界文案）；`tests/ui_diagnostics_regressions.rs` 8 红测。P9-03（实现提交 `ae79acf`，合并 `5481088`）交付 `docs/design/SEC_Negative_Catalog_v1.7.md`（AIPWE-SEC-CAT-008，v1.7.0，3 节 23 场景 / 23 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）、`tests/scripts/validate_sec_catalog_v17.py`（v1.0..v1.6 整文件 SHA-256 固定）、`run_all.sh` 追加 v17 校验行。
- **第二波（API 接线与门禁）**：P9-04（实现提交 `c29a474` + 去重清理 `6a114a3`，合并 `f55d5dc`）交付 `src/api.rs` + `src/main.rs` 接入 6 条新路由（非法 snapshot 400 `invalid_snapshot`、非法 diff 400 `invalid_diff`），既有 P8 13 条路由语义逐字节不变；`tests/console_diagnostics_regressions.rs` 8 红测；6 个既有 API 集成测试补齐 `#[path="../src/trace.rs"] mod trace;`，移除 `api.rs` 中 `cfg(test)` 镜像。P9-05（实现提交 `3efaa22`，合并 `7d70b6e`）将 `run_red_green_gate.py` 由 35→43（新增 8 项 P9 变异 #36..#43），`tests/results/red_green_matrix.json` 43 条 `all_passed=true`，**43/43 PASS**（red 均 `test_failed` rc=101、green 均 `ok` rc=0）。
- **主工作区复跑（合并后 HEAD `7d70b6e`，独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）**：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` rc=0，**48 个测试目标合计 1309 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored，非 ST 证据；日志 `evidence/logs/2026-12-28_p9_pre_sync_test.log`）。已注册 18 个离线校验器（traceability、WBS 主、phase1..phase8、supply_chain、SEC v1.0/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7）全部 rc=0，`release_gate.py` rc=4（BLOCKED）；本 P9-06 新增 `validate_wbs_phase9.py` 后为 **19 个离线校验器**。主工作区最终 HEAD `913f67f3c84c10a04ea036157652f08ae62a5555` 的独立复跑已由主会话完成并回填至 `evidence/execution_2026-12-28_p9_diagnostics.md` §8（48 套件 1309 passed / 0 failed / 2 ignored、19 校验器 rc=0、43/43 门禁、`release_gate.py` rc=4）。
- **本 worktree 独立实测**（`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p9-06`）：按第 4 节执行 fmt/clippy/test、19 个离线校验器与 `release_gate.py`，结果见 `evidence/execution_2026-12-28_p9_diagnostics.md` §3。本 worktree 未重复运行 `run_red_green_gate.py` 与 `run_all.sh`（共享 mutation 路径留给主会话独立复跑）。
- **布局事实**：`aiweb-console` crate 仅有 `main.rs` 二进制入口，无 lib target，`cargo test -p aiweb-console --lib` 返回 rc=101 属 N/A，不是失败；控制台测试由 `--workspace --all-targets` 覆盖。
- **未达成项与红线**：G-P9-1、G-P9-2、G-P9-3、G-P9-4 全部未达成（索引中 `achieved=false`、`evidence_file=null`）；`tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4；56 项群组计划逐项保持“未执行”；ADR/DEC 与 LICENSE 决策未签署，本轮不代签任何 ADR/DEC/LICENSE。控制台仅监听 `127.0.0.1`，是本地回环夹具的调用/展示层，**不是**真实浏览器 / 无头浏览器 / DOM / JS 引擎 / OS 沙箱 / 网络实现，**不构成**浏览器兼容证据、安全验收、持久化审计或需求覆盖结论；测试通过、19 个校验器 rc=0 与 43/43 门禁均不代表任何门槛达成。详见 `evidence/execution_2026-12-28_p9_diagnostics.md`。
