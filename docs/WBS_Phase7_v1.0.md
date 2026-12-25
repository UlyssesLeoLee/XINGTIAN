---
document_id: AIPWE-WBS-P7-001
title: Phase 7 — 控制台批量执行与可复现会话记录
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-25
predecessor: AIPWE-WBS-P6-001 v1.0（docs/WBS_Phase6_v1.0.md，5/5 交付、4 道门槛未达成）
---

# Phase 7 — 控制台批量执行与可复现会话记录

> **定位**：P6 交付了 8 个结构化场景与逐场景 `POST /api/run`，但 AI 调用方要完整跑一遍夹具矩阵仍需 8 次请求并自行维护结果。本阶段给本地回环控制台增加**批量场景执行**、**进程内会话记录**与**结构化汇总报告**，便于 AI 一次调用获得可复现的夹具运行结果与统计摘要。所有记录仅驻留进程内存，进程重启即丢失，**不是**持久化审计证据。

> **状态语义（不可违背）**：“完成”仅表示交付物存在且可复现执行，**不等于**浏览器兼容、无头浏览器实现、安全验收、OS 沙箱可用、协议一致、持久化审计或 ADR/DEC 签署。`verified_execution.json` 不存在期间，`release_gate.py` 保持 rc=4（BLOCKED），本阶段门槛保持未达成，56 项群组计划测试逐项保持“未执行”。

> **边界声明**：本阶段只编排既有 `aiweb-core` 夹具与 P6 场景运行器，不新增安全语义、不启动真实网页、不发起网络请求、不读写文件系统、不引入第三方 crate。会话记录用 Rust std 同步原语在进程内存中维护，确定性取决于调用序列；不提供跨进程或跨重启持久化。控制台只监听 `127.0.0.1`。

## 1. 工作包

| 编号 | 名称 | 交付物 | 状态 |
| --- | --- | --- | --- |
| P7-01 | 会话记录与批量执行 API | `apps/aiweb-console/src/session.rs`、`src/api.rs`、`apps/aiweb-console/tests/session_log_regressions.rs`、`apps/aiweb-console/tests/console_batch_regressions.rs` | 已交付（索引 token：`fixture_tests_passed`） |
| P7-02 | 批量与会话记录面板 UI | `apps/aiweb-console/src/ui.rs`、`apps/aiweb-console/tests/ui_batch_regressions.rs` | 已交付（索引 token：`fixture_tests_passed`） |
| P7-03 | SEC 负例目录 v1.5 与批量守卫映射 | `docs/design/SEC_Negative_Catalog_v1.5.md`、`tests/scripts/validate_sec_catalog_v15.py` | 已交付（索引 token：`fixture_tests_passed`） |
| P7-04 | 红绿门禁 23→27 | `tests/scripts/run_red_green_gate.py`、新增 4 项控制台变异 | 已交付（索引 token：`fixture_tests_passed`） |
| P7-05 | 测试、WBS/索引、注册表、双语 README、证据同步 | `docs/WBS_Phase7_v1.0.md`、`tests/results/wbs_phase7_index.json`、`tests/results/test_registry.json`、`README.md`、`README.zh-CN.md`、`evidence/execution_2026-12-25_p7_batch.md` | 已交付（索引 token：`delivery_synced`） |

**明确不做**：不实现真实 DOM/JS/布局/渲染；不启动不可信网页；不创建 namespace/cgroup/seccomp；不做 DNS/网络出站；不落盘审计日志或引入数据库；不引入任何第三方 crate；不新增 `aiweb-core` 安全边界语义；不修改 `LICENSE`/`Cargo.toml` 授权声明；不代签 ADR/DEC；不把夹具通过写成浏览器兼容、安全验收或持久化审计合规。

## 2. 接口契约

- 既有路由与行为逐字保持不变：`GET /`、`GET /api/health`、`GET /api/capabilities`、`POST /api/invoke`（白名单 `capabilities|demo|task-demo|status-demo`）、`GET /api/scenarios`、`POST /api/run`。
- `POST /api/run-batch`：请求体为 `{"all":true}` 或 `{"scenarios":["<id>", ...]}`。空数组、缺失字段、超批量上限（8）→ 400 `invalid_scenario`；任一 ID 不在 8 个固定场景清单中 → **整批拒绝** 400 `unknown_scenario`（不部分执行）。成功返回 200 `{"ok":true,"batch_id":"batch-<seq>","count":N,"results":[...]}`，每项与 `POST /api/run` 的成功结果结构一致。
- `POST /api/run` 每次成功执行追加一条 `kind="single"` 的记录；`POST /api/run-batch` 每次成功追加一条 `kind="batch"` 的记录。记录字段：`seq`（单调递增，reset 后仍不复用）、`kind`、`scenario`（单场景为 ID，批次为 `__batch__`）、`ok`、`step_count`、`rejected_count`、`unexpected_count`。有界保留（最多 64 条，超出淘汰最旧）。
- `GET /api/runs`：返回按 `seq` 升序的 JSON 记录数组；`GET /api/report`：返回结构化汇总 `fixture_only`/`acceptance`/`boundary`/`total_runs`/`passed_runs`/`step_total`/`expected_rejected_total`/`unexpected_total`/`records`，必须显式标注 `fixture_only` 与“进程内存、非持久化审计证据”边界。
- `POST /api/reset`：清空会话记录并返回 `{"ok":true,"reset":true}`；`seq` 仍单调递增，不复用旧编号。
- UI：新增“批量与会话记录”面板，含 `Run all scenarios` / `Runs` / `Report` / `Reset` 操作与 `<pre>` 展示区；仍只用 `textContent`/`createElement`，无外部资源、无 `innerHTML`/`eval`；必须说明记录仅驻留进程内存、非持久化审计证据。

## 3. 门槛

| 门槛 | 名称 | 判据 | 当前判定 |
| --- | --- | --- | --- |
| G-P7-1 | 批量与会话记录可复现 | 会话/批量/UI 红测全绿、变异证伪（23→27） | 未达成（夹具红测与 27/27 门禁待复跑，门槛未评审） |
| G-P7-2 | 零依赖与供应链一致 | 供应链校验器 rc=0、Cargo.lock 仍仅三个本地包 | 未达成（供应链待复跑，门槛未评审） |
| G-P7-3 | 交付同步 | 索引/注册表/双语 README/证据齐备、14 个离线校验器 rc=0 | 未达成（交付待同步，门槛未评审） |
| G-P7-4 | P7 出关评审 | G-P7-1..3 + 真实 Linux 沙箱证据 + ADR/DEC 签署 | 未达成（`verified_execution.json` 缺失） |

## 4. 验证

交付前：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`、14 个离线校验器（含 `validate_wbs_phase7.py` 与 `validate_sec_catalog_v15.py`）、红绿门禁 27 项、`run_all.sh`、`release_gate.py`（预期 rc=4）。主工作区独立复跑，不采信子代理自报。

## 5. 集成记录

- **计划基线**：`377c365`（`plan: add Phase 7 batch console baseline`）。P7-01..P7-04 由独立 worktree/分支并行实现，按序合并到 `dev`；P7-05 在独立 worktree `F:/XINGTIAN_wt/p7-05`（分支 `wp-p7-05`，基于 `b4151e1`，未 rebase / 未 merge）完成文档、索引、注册表与证据同步。
- **第一波（控制台能力）**：P7-01（分支 `wp-p7-01`，实现提交 `78c9628`，合并提交 `bd50018`）交付 `apps/aiweb-console/src/session.rs`（进程内内存会话记录、有界淘汰 64、seq 单调不复用、validate_batch_ids）、`src/api.rs`（新增 `POST /api/run-batch`、`GET /api/runs`、`GET /api/report`、`POST /api/reset`，`POST /api/run` 追加记录）、`tests/session_log_regressions.rs`（8 红测）、`tests/console_batch_regressions.rs`（8 红测）；P7-02（分支 `wp-p7-02`，实现提交 `5ba85ff`，合并提交 `d2917f3`）交付 `src/ui.rs` 扩展、`tests/ui_batch_regressions.rs`（8 红测）。
- **第二波（治理与门禁）**：P7-03（分支 `wp-p7-03`，实现提交 `d2a89ff`，合并提交 `3aab3e8`）交付 `docs/design/SEC_Negative_Catalog_v1.5.md`（AIPWE-SEC-CAT-006，v1.5.0，3 节 24 场景 / 24 守卫）、`tests/scripts/validate_sec_catalog_v15.py`，`run_all.sh` 追加 v15 校验行；v1.0..v1.4 整文件 SHA-256 固定未改。P7-04（分支 `wp-p7-04`，实现提交 `5237061`，合并提交 `b4151e1`）新增 4 项变异（#24 unknown batch scenario accepted、#25 report drops fixture-only boundary flag、#26 session reset is a no-op、#27 single run not appended to session log），红绿门禁 23→27，在 P7-04 隔离 worktree 实测 27/27 PASS，`tests/results/red_green_matrix.json` 27 条且 `all_passed=true`。
- **主工作区独立复跑**（合并后 HEAD `f8e7568`，`CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` rc=0，40 个测试目标合计 **823 passed / 0 failed / 2 ignored**；15 个离线校验器全部 rc=0；`run_red_green_gate.py` rc=0、**27/27** PASS（矩阵 27 条 `all_passed=true`）；`run_all.sh` rc=0；`release_gate.py` rc=4（BLOCKED）。日志见 `evidence/logs/2026-12-25_p7_main_verify.log`、`_test_full.log`、`_gate.log`、`_runall.log`。
- **本 worktree 独立实测**（`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p7-05`）：`cargo fmt --all -- --check` rc=0；`cargo test --workspace --all-targets --quiet` rc=0，40 个测试目标合计 **823 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored；较 P6 667 增加 156，来自 3 个新红测目标及 `session.rs` 模块单测与既有控制台测试目标的模块单测增量）；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；15 个离线校验器全部 rc=0；`release_gate.py` rc=4（BLOCKED，`verified_execution.json` 缺失）。本 worktree 未重复运行 `run_red_green_gate.py` 与 `run_all.sh`（避免与共享路径 `F:/XINGTIAN_wt/mutation` 并发冲突），27/27 结论采信 P7-04 隔离 worktree 实测及已落盘矩阵；主工作区最终 HEAD 的独立复跑由主会话另行补充。
- **布局事实**：`aiweb-console` crate 仅有 `main.rs` 二进制入口，无 lib target，`cargo test -p aiweb-console --lib` 返回 rc=101 属 N/A，不是失败；控制台测试由 `--workspace --all-targets` 覆盖。
- **会话记录语义**：仅驻留进程内存、进程重启即丢失、非持久化审计证据；`seq` 从 1 起单调递增、reset 后不复用；最多保留 64 条，超出淘汰最旧；批量上限 8，任一未知 ID 整批拒绝（400 `unknown_scenario`，不部分执行）。既有路由 `GET /`、`GET /api/health`、`GET /api/capabilities`、`POST /api/invoke`、`GET /api/scenarios`、`POST /api/run` 保持不变。
- **未达成项与红线**：G-P7-1、G-P7-2、G-P7-3、G-P7-4 全部未达成（索引中 `achieved=false`、`evidence_file=null`）；`tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4；56 项群组计划逐项保持“未执行”；ADR/DEC 与 LICENSE 决策未签署，本轮不代签任何 ADR/DEC/LICENSE。控制台仅监听 `127.0.0.1`，是本地回环夹具的调用/展示层，**不是**真实浏览器 / 无头浏览器 / DOM / JS 实现，**不构成**浏览器兼容证据、安全验收、持久化审计或需求覆盖结论；测试通过、校验器 rc=0 与 27/27 门禁均不代表任何门槛达成。详见 `evidence/execution_2026-12-25_p7_batch.md`。
