---
document_id: AIPWE-WBS-P6-001
title: Phase 6 — 控制台场景工作台（跨夹具场景运行与展示）
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-20
predecessor: AIPWE-WBS-P5-001 v1.0（docs/WBS_Phase5_v1.0.md，3/3 交付、4 道门槛未达成）
---

# Phase 6 — 控制台场景工作台

> **定位**：P5 交付了本地回环控制台，但 `POST /api/invoke` 只暴露 4 个单点命令（capabilities / demo / task-demo / status-demo）。本阶段把 P3/P4 已有夹具组织成**结构化多步场景**，通过 `GET /api/scenarios` 与 `POST /api/run` 暴露给 AI 调用，并在内嵌面板逐步骤展示。所有场景都是**受控进程内夹具**的编排，只复用既有 `aiweb-core` 语义，不新增安全断言、不启动真实网页。

> **状态语义（不可违背）**：“完成”仅表示交付物存在且可复现执行，**不等于**浏览器兼容、无头浏览器实现、安全验收、OS 沙箱可用、协议一致或 ADR/DEC 签署。`verified_execution.json` 不存在期间，`release_gate.py` 保持 rc=4（BLOCKED），本阶段门槛保持未达成，56 项群组计划测试逐项保持“未执行”。

> **边界声明**：场景运行器只在进程内调用 `aiweb_core` 夹具并返回确定性步骤结果；它**不是**浏览器 / 无头浏览器 / DOM/JS 引擎 / 沙箱 / 网络 broker，**不构成**浏览器兼容或安全验收证据。控制台只监听 `127.0.0.1`，不发起出站连接，不加载外部资源，不读写文件系统，不引入第三方 crate。

## 1. 工作包

| 编号 | 名称 | 交付物 | 状态 |
| --- | --- | --- | --- |
| P6-01 | 场景运行器与场景 API | `apps/aiweb-console/src/scenarios.rs`、`src/api.rs`、`apps/aiweb-console/tests/scenario_runner_regressions.rs`、`apps/aiweb-console/tests/console_scenarios_regressions.rs` | 计划中（索引 token：`planned`） |
| P6-02 | 场景面板 UI | `apps/aiweb-console/src/ui.rs`、`apps/aiweb-console/tests/ui_scenarios_regressions.rs` | 计划中（索引 token：`planned`） |
| P6-03 | SEC 负例目录 v1.4 与控制台守卫映射 | `docs/design/SEC_Negative_Catalog_v1.4.md`、`tests/scripts/validate_sec_catalog_v14.py` | 计划中（索引 token：`planned`） |
| P6-04 | 红绿门禁 19→23 | `tests/scripts/run_red_green_gate.py`（支持 `package` 字段）、新增 4 项控制台变异 | 计划中（索引 token：`planned`） |
| P6-05 | 测试、WBS/索引、注册表、双语 README、证据同步 | `docs/WBS_Phase6_v1.0.md`、`tests/results/wbs_phase6_index.json`、`tests/results/test_registry.json`、`README.md`、`README.zh-CN.md`、`evidence/execution_2026-12-20_p6_workbench.md` | 计划中（索引 token：`planned`） |

**明确不做**：不实现真实 DOM/JS/布局/渲染；不启动不可信网页；不创建 namespace/cgroup/seccomp；不做 DNS/网络出站；不引入任何第三方 crate；不新增 `aiweb-core` 安全边界语义（场景只编排既有夹具）；不修改 `LICENSE`/`Cargo.toml` 授权声明；不代签 ADR/DEC；不把场景步骤通过写成浏览器兼容或安全验收。

## 2. 接口契约

- `GET /api/scenarios`：返回 JSON 数组 `[{"id":"...","title":"..."}]`，顺序与 `scenarios::scenario_ids()` 一致。
- `POST /api/run`：请求体 `{"scenario":"<id>"}`；返回 `{"scenario":"...","title":"...","ok":true,"steps":[{"step":"...","expected":"ok|rejected","outcome":"ok|rejected","detail":"..."}]}`。缺字段或空值 → 400 `{"ok":false,"error":"invalid_scenario"}`；未知场景 → 400 `{"ok":false,"error":"unknown_scenario"}`；非 POST 或其它路径 → 404 `not_found`。
- 既有路由与行为保持不变：`GET /`、`GET /api/health`、`GET /api/capabilities`、`POST /api/invoke`（白名单 `capabilities|demo|task-demo|status-demo`）。
- 场景清单（8 个，固定顺序）：`origin-isolation`、`ssrf-guard`、`credential-broker`、`resource-limits`、`network-broker`、`sandbox-admission`、`handoff`、`page-ownership`。每个场景至少 6 步，所有步骤结果必须与场景预期一致（`all_expected == true`）；预期被拒绝的步骤 `expected`/`outcome` 均为 `rejected`。
- UI：新增场景面板，按钮通过 `POST /api/run` 触发并在页面逐步骤展示（`textContent` 渲染，禁止 `innerHTML`/`eval`/外部 URL）；页面仍保留 P5 全部命令与边界横幅。

## 3. 门槛

| 门槛 | 名称 | 判据 | 当前判定 |
| --- | --- | --- | --- |
| G-P6-1 | 场景工作台可复现 | 场景/API/UI 红测全绿、变异证伪（19→23） | 未达成（计划中） |
| G-P6-2 | 零依赖与供应链一致 | 供应链校验器 rc=0、Cargo.lock 仍仅三个本地包 | 未达成（计划中） |
| G-P6-3 | 交付同步 | 索引/注册表/双语 README/证据齐备、13 个离线校验器 rc=0 | 未达成（计划中） |
| G-P6-4 | P6 出关评审 | G-P6-1..3 + 真实 Linux 沙箱证据 + ADR/DEC 签署 | 未达成（`verified_execution.json` 缺失） |

## 4. 验证

交付前：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`、13 个离线校验器（含 `validate_wbs_phase6.py` 与 `validate_sec_catalog_v14.py`）、红绿门禁 23 项、`run_all.sh`、`release_gate.py`（预期 rc=4）。主工作区独立复跑，不采信子代理自报。

## 5. 集成记录

待 P6-05 交付同步时填写（实际提交、测试计数、门禁矩阵与未达成项）。
