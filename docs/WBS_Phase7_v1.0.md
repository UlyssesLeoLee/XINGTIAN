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
| P7-01 | 会话记录与批量执行 API | `apps/aiweb-console/src/session.rs`、`src/api.rs`、`apps/aiweb-console/tests/session_log_regressions.rs`、`apps/aiweb-console/tests/console_batch_regressions.rs` | 计划中（索引 token：`planned`） |
| P7-02 | 批量与会话记录面板 UI | `apps/aiweb-console/src/ui.rs`、`apps/aiweb-console/tests/ui_batch_regressions.rs` | 计划中（索引 token：`planned`） |
| P7-03 | SEC 负例目录 v1.5 与批量守卫映射 | `docs/design/SEC_Negative_Catalog_v1.5.md`、`tests/scripts/validate_sec_catalog_v15.py` | 计划中（索引 token：`planned`） |
| P7-04 | 红绿门禁 23→27 | `tests/scripts/run_red_green_gate.py`、新增 4 项控制台变异 | 计划中（索引 token：`planned`） |
| P7-05 | 测试、WBS/索引、注册表、双语 README、证据同步 | `docs/WBS_Phase7_v1.0.md`、`tests/results/wbs_phase7_index.json`、`tests/results/test_registry.json`、`README.md`、`README.zh-CN.md`、`evidence/execution_2026-12-25_p7_batch.md` | 计划中（索引 token：`planned`） |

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

待 P7-01..P7-05 完成后由 P7-05 填写。
