---
document_id: AIPWE-WBS-P8-001
title: Phase 8 — AI 调用契约与可复现会话快照控制台
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-27
predecessor: AIPWE-WBS-P7-001 v1.0（docs/WBS_Phase7_v1.0.md，5/5 交付、4 道门槛未达成）
---

# Phase 8 — AI 调用契约与可复现会话快照控制台

> **定位**：P7 交付了批量场景执行与进程内会话记录，但 AI 调用方仍缺少机器可读的端点契约、稳定的会话抄本与可复现摘要比对手段。本阶段在本地回环控制台增加**自描述 API 契约**（`GET /api/contract`）、**规范会话抄本与 SHA-256 摘要**（`GET /api/transcript`）、**摘要比对**（`POST /api/compare`）、**严格校验的 `/api/runs` 查询过滤**与对应 UI 面板，便于 AI 一次调用获得可复现的夹具运行快照。所有契约、抄本、摘要与记录仅驻留进程内存，进程重启即丢失，**不是**持久化审计证据。

> **状态语义（不可违背）**：“完成”仅表示交付物存在且可复现执行，**不等于**浏览器兼容、无头浏览器实现、安全验收、OS 沙箱可用、协议一致、持久化审计或 ADR/DEC 签署。`verified_execution.json` 不存在期间，`release_gate.py` 保持 rc=4（BLOCKED），本阶段门槛保持未达成，56 项群组计划测试逐项保持“未执行”。

> **边界声明**：本阶段只编排既有 `aiweb-core` 夹具与 P5..P7 控制台能力，不新增安全语义、不启动真实网页、不发起网络请求、不读写文件系统、不引入第三方 crate。SHA-256 为纯 Rust std 实现（FIPS 180-4 标准向量校验），仅用于进程内会话规范表示的可复现性校验和。控制台只监听 `127.0.0.1`。

## 1. 工作包

| 编号 | 名称 | 交付物 | 状态 |
| --- | --- | --- | --- |
| P8-01 | AI 调用契约与可复现抄本核心 | `apps/aiweb-console/src/contract.rs`、`src/transcript.rs`、`apps/aiweb-console/tests/contract_regressions.rs`、`apps/aiweb-console/tests/transcript_regressions.rs` | 已交付（索引 token：`fixture_tests_passed`） |
| P8-02 | AI 契约与可复现快照面板 UI | `apps/aiweb-console/src/ui.rs`、`apps/aiweb-console/tests/ui_contract_regressions.rs` | 已交付（索引 token：`fixture_tests_passed`） |
| P8-03 | SEC 负例目录 v1.6 与契约守卫映射 | `docs/design/SEC_Negative_Catalog_v1.6.md`、`tests/scripts/validate_sec_catalog_v16.py`、`tests/scripts/run_all.sh`（追加 v16 校验行） | 已交付（索引 token：`fixture_tests_passed`） |
| P8-04 | 契约 / 抄本 / 比对 / runs 查询 API 接线 | `apps/aiweb-console/src/api.rs`、`src/main.rs`、`apps/aiweb-console/tests/console_contract_regressions.rs` | 已交付（索引 token：`fixture_tests_passed`） |
| P8-05 | 红绿门禁 27→34 | `tests/scripts/run_red_green_gate.py`（新增 7 项 P8 变异 #28..#34）、`tests/results/red_green_matrix.json` | 已交付（索引 token：`fixture_tests_passed`） |
| P8-06 | 测试、WBS/索引、注册表、双语 README、证据同步 | `docs/WBS_Phase8_v1.0.md`、`tests/results/wbs_phase8_index.json`、`tests/scripts/validate_wbs_phase8.py`、`tests/results/test_registry.json`、`README.md`、`README.zh-CN.md`、`docs/WBS_v1.0.md`（§11.4）、`tests/scripts/run_all.sh`（phase8 行）、`evidence/execution_2026-12-27_p8_contract.md` | 已交付（索引 token：`delivery_synced`） |
| P8-07 | 本地回环 HTTP Content-Length 分帧修复与第 35 项变异守卫 | `apps/aiweb-console/src/http.rs`、`src/main.rs`、`apps/aiweb-console/tests/http_framing_regressions.rs`、`tests/scripts/run_red_green_gate.py`、`tests/results/red_green_matrix.json`、交付同步文档/索引/注册表/证据 | 已交付（索引 token：`fixture_tests_passed`） |

**明确不做**：不实现真实 DOM/JS/布局/渲染；不启动不可信网页；不创建 namespace/cgroup/seccomp；不做 DNS/网络出站；不落盘审计日志或引入数据库；不引入任何第三方 crate；不新增 `aiweb-core` 安全边界语义；不修改 `LICENSE`/`Cargo.toml` 授权声明；不代签 ADR/DEC；不把夹具通过写成浏览器兼容、安全验收或持久化审计合规。

## 2. 接口契约

- **契约元数据**（`apps/aiweb-console/src/contract.rs`）：`CONTRACT_VERSION=1.0.0`、`CONTRACT_BOUNDARY="fixture_only; in-process memory only, lost on restart, NOT durable audit evidence; NOT browser / headless browser / sandbox / security acceptance"`。`contract_json()` 输出固定字段顺序的单行 JSON：`fixture_only`、`acceptance`、`boundary`、`version`、`digest_algorithm`、`digest_scope`、`endpoints`（13 条）、`scenario_ids`（8 个固定 ID）、`error_codes`（8 个）、`examples`（4 个）；示例名为 `invoke-demo`、`run-scenario`、`run-batch-all`、`compare-digest`。
- **13 条路由**（既有 10 条语义不变，新增 4 条，`/api/runs` 查询变体复用同一路径）：
  1. `GET /` — 静态嵌入式夹具控制台页面
  2. `GET /api/health` — 夹具健康检查（`{"status":"ok","engine":"fixture-console","acceptance":"fixture_only"}`）
  3. `GET /api/capabilities` — 能力清单条目
  4. `POST /api/invoke` — 调用受控夹具命令（白名单 `capabilities|demo|task-demo|status-demo`），非法命令 400 `invalid_command` / `unknown_command`，畸形请求 400 `malformed_request`
  5. `GET /api/scenarios` — 固定顺序 8 个场景 ID 与标题
  6. `POST /api/run` — 运行单个场景并追加 `kind="single"` 会话记录
  7. `POST /api/run-batch` — 批量运行场景并追加 `kind="batch"` 记录（`{"all":true}` 或 `{"scenarios":[...]}`；上限 8，空数组/缺失字段/超上限 400 `invalid_scenario`，任一未知 ID 整批拒绝 400 `unknown_scenario`）
  8. `GET /api/runs` — 按 `seq` 升序返回进程内运行记录数组；可选查询参数见下
  9. `GET /api/report` — 会话汇总报告，显式标注 `fixture_only` 与“进程内存、非持久化审计证据”边界
  10. `POST /api/reset` — 清空会话记录并返回 `{"ok":true,"reset":true}`，`seq` 继续单调递增不复用
  11. `GET /api/contract` — 返回 13 端点/8 错误码/4 示例/8 场景 ID 的夹具 API 契约 JSON
  12. `GET /api/transcript` — 返回规范会话抄本、SHA-256 摘要、记录数、记录数组与边界文案
  13. `POST /api/compare` — 比较请求中 `digest` 与当前会话抄本摘要，返回 `expected`/`actual`/`match` 与边界文案
- **摘要算法与范围**（`contract.rs` / `transcript.rs`）：纯 std SHA-256（UTF-8 字节、标准填充、64 轮压缩、64 位小写十六进制；FIPS 180-4 空串与 `"abc"` 测试向量校验），`is_sha256_hex` 仅接受恰好 64 个小写 `[0-9a-f]`。`canonical_payload()` 由 `{"contract_version":"1.0.0","records":[<seq 升序 RunRecord>]}` 固定字段顺序构成；`transcript_digest()` 对其取 SHA-256；`digest_scope` 明确为“reproducibility checksum of in-process session; NOT durable audit evidence”。摘要仅是可复现性校验和，**不是**持久化审计证据、签名或安全保证；进程重启即丢失。
- **查询参数与错误码**：`GET /api/runs?kind=single|batch&limit=N` 仅允许 `kind`（`single` 或 `batch`）、`limit`（十进制无前导零的 `1..=64`），禁止重复键、空值、未知键与空 query；任何违规返回 400 `invalid_query`（不静默返回全部记录）。`POST /api/compare` 请求体须为 `{"digest":"<64 位小写 sha256 hex>"}`，非法格式返回 400 `invalid_digest`，畸形 JSON 返回 400 `malformed_request`。契约登记 8 个错误码：`malformed_request`(400)、`invalid_command`(400)、`unknown_command`(400)、`invalid_scenario`(400)、`unknown_scenario`(400)、`invalid_query`(400)、`invalid_digest`(400)、`not_found`(404)。
- **UI 面板**（`apps/aiweb-console/src/ui.rs`）：扩展“AI 契约与可复现快照 / AI contract & transcript”面板，含 `btn-contract`、`btn-transcript`、`btn-verify` 三个操作按钮与端点常量 `CONTRACT_ENDPOINTS = ['/api/contract', '/api/transcript', '/api/compare']`，列出新增 4 条路由与查询变体；仅使用 `textContent`/`createElement` 渲染，无外部资源、无 `innerHTML`/`eval`；保留既有边界横幅与摘要边界文案（仅进程内存、重启即丢失、非持久化审计证据）。
- **代码接线事实**（P8-04）：`src/api.rs` 与 `src/main.rs` 接入 4 条新路由及严格校验分支；3 个既有 API 集成测试补充 `contract`/`transcript` 模块声明，移除 `api.rs` 中的 `cfg(test)` 镜像逻辑；既有 10 条路由语义保持不变。

## 3. 门槛

| 门槛 | 名称 | 判据 | 当前判定 |
| --- | --- | --- | --- |
| G-P8-1 | AI 契约与可复现快照可复现 | 契约/抄本/UI/API 四组红测全绿、变异证伪（27→35） | 未达成（夹具红测与 35/35 门禁已实测，门槛未评审） |
| G-P8-2 | 零依赖与供应链一致 | 供应链校验器 rc=0、Cargo.lock 仍仅三个本地包 | 未达成（供应链 rc=0，门槛未评审） |
| G-P8-3 | 交付同步 | 索引/注册表/双语 README/证据齐备、17 个离线校验器 rc=0 | 未达成（交付已同步，门槛未评审） |
| G-P8-4 | P8 出关评审 | G-P8-1..3 + 真实 Linux 沙箱证据 + ADR/DEC 签署 | 未达成（`verified_execution.json` 缺失） |

## 4. 验证

交付前：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet`、17 个离线校验器（含 `validate_wbs_phase8.py` 与 `validate_sec_catalog_v16.py`）、红绿门禁 35 项、`run_all.sh`、`release_gate.py`（预期 rc=4）。主工作区独立复跑，不采信子代理自报。P8-07 在独立 worktree `F:/XINGTIAN_wt/p8-07` 实测 35/35 门禁并落盘 35 条矩阵；主会话合并最终 HEAD 后独立复跑 `run_red_green_gate.py` 与 `run_all.sh`。

## 5. 集成记录

- **计划基线**：`e71237ba97b1b2813d9f620ad20d62f44e0edcf3`（P7 交付基线）。P8-01..P8-05 由独立 worktree/分支并行实现，按序合并到 `dev`；P8-06 在独立 worktree `F:/XINGTIAN_wt/p8-06`（分支 `wp-p8-06`，基于 `ad63cde`，未 rebase / 未 merge）完成文档、索引、校验器、注册表与证据同步。
- **第一波（契约核心、UI、目录）**：P8-01（实现提交 `e73d27432e50858a2083c862839d21f6f5079ff9`，合并 `d4d6c5573bad94a4af011494bb2bc745edd7eac2`）交付 `contract.rs`（`CONTRACT_VERSION=1.0.0`、`CONTRACT_BOUNDARY`、纯 std SHA-256 `sha256_hex`/`is_sha256_hex`、`contract_json()` 13 端点/8 错误码/4 示例/8 场景 ID）、`transcript.rs`（`canonical_payload`/`transcript_digest`/`transcript_json`/`compare_json`/`parse_runs_query`/`filter_runs`）、`tests/contract_regressions.rs`（5 红测）、`tests/transcript_regressions.rs`（5 红测）。P8-02（实现提交 `515b1795e8aa5ad72c346b25da8c6a9b31ec5577`，合并 `e2934a6b68e282e4010ccfb105569916a4ccd7ca`）扩展 `src/ui.rs` 面板、`tests/ui_contract_regressions.rs`（8 红测）。P8-03（实现提交 `338c6f086096169547fcdb68075d4d3aa1b5a656`，合并 `7211da48c5bb4980a14d96dfbb5893e4e8bc5aba`）交付 `docs/design/SEC_Negative_Catalog_v1.6.md`（AIPWE-SEC-CAT-007，v1.6.0，3 节 26 场景 / 26 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）、`tests/scripts/validate_sec_catalog_v16.py`（v1.0..v1.5 整文件 SHA-256 固定），`run_all.sh` 追加 v16 校验行。
- **第二波（API 接线与门禁）**：P8-04（实现提交 `290a49c2ce94221e0472ce4c906a09d1bf1a4235` + 去重清理 `e1ca2e8379fcf57f82800e5a60f8ade8af6a49d6`，合并 `017fe3f6b1d9404890e3d2e7fe9dd44cdd6a49f2`）交付 `src/api.rs` + `src/main.rs` 接线、`tests/console_contract_regressions.rs`（8 红测）；3 个既有 API 集成测试补充 `contract`/`transcript` 模块声明，移除 `api.rs` 中的 `cfg(test)` 镜像逻辑。P8-05（实现提交 `46f404d10ab3c943b0fb3b64f09081a4589e5a8c`，合并 `ad63cde12a7aba68901e775e2558bb93ade8936b`）将 `run_red_green_gate.py` 从 27→34（新增 7 项 P8 变异 #28..#34），`tests/results/red_green_matrix.json` 34 条 `all_passed=true`，34/34 PASS（red 均 `test_failed` rc=101、green 均 `ok` rc=0）。
- **主工作区复跑（合并后 HEAD `ad63cde`，独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）**：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` rc=0，**44 个测试目标合计 982 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored，非 ST 证据；日志 `evidence/logs/2026-12-27_p8_pre_sync_test.log`）。当前已注册 16 个离线校验器（traceability、WBS 主、phase1..phase7、supply_chain、SEC v1.0/v1.2/v1.3/v1.4/v1.5/v1.6）全部 rc=0，`release_gate.py` rc=4（BLOCKED）；本 P8-06 新增 `validate_wbs_phase8.py` 后为 **17 个离线校验器**。主工作区最终 HEAD 的独立复跑由主会话合并后补充。
- **本 worktree 独立实测**（`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p8-06`）：按第 4 节执行 fmt/clippy/test、17 个离线校验器与 `release_gate.py`，结果见 `evidence/execution_2026-12-27_p8_contract.md` §3。本 worktree 未重复运行 `run_red_green_gate.py` 与 `run_all.sh`（共享 mutation 路径留给主会话独立复跑）。
- **布局事实**：`aiweb-console` crate 仅有 `main.rs` 二进制入口，无 lib target，`cargo test -p aiweb-console --lib` 返回 rc=101 属 N/A，不是失败；控制台测试由 `--workspace --all-targets` 覆盖。
- **P8-07（HTTP 请求分帧修复与第 35 项变异守卫）**：在独立 worktree `F:/XINGTIAN_wt/p8-07`（分支 `wp-p8-07`，基线 `c11e6df`）修复 `apps/aiweb-console/src/http.rs` 单次 `stream.read` 不遵守 `Content-Length` 的缺陷：新增 `read_request<R: Read>` 以 4096 字节缓冲循环读取至声明 body 收齐或 EOF，严格校验 `Content-Length`（大小写不敏感、仅十进制非负整数、重复/非法拒绝）、按 `MAX_RAW_LEN=65536` 截断超限并拒绝截断 body；`src/main.rs` 改用 `let Some(request) = http::read_request(&mut stream) else { continue };`，保留 127.0.0.1 监听、默认 8787、`AIWEB_CONSOLE_PORT` 与全部固定响应头不变。新增 5 个 `unit_*` 单测与 `tests/http_framing_regressions.rs` 4 个确定性分块 `Read` 红测；`run_red_green_gate.py` 由 34→35（新增变异 #35 `P8-07 HTTP request reader stops after first read`，守卫 `red_p8_07_chunked_post_body_complete`），`tests/results/red_green_matrix.json` 35 条 `all_passed=true`、**35/35 PASS**（red 均 `test_failed` rc=101、green 均 `ok` rc=0）。主工作区合并前基线复跑（HEAD `ad63cde`，`CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet` 均 rc=0，**44 个测试目标合计 982 passed / 0 failed / 2 ignored**（日志 `evidence/logs/2026-12-27_p8_pre_sync_test.log`）；P8-07 独立 worktree 实测 **45 个测试目标合计 1074 passed / 0 failed / 2 ignored**（新增 `http_framing_regressions` 目标及相关 `#[path]` 模块单测），实机 urllib `GET /api/transcript` 取当前 digest 后 `POST /api/compare` 返回 200 `"match":true`。主工作区合并最终 HEAD 后的独立复跑由主会话补充。
- **未达成项与红线**：G-P8-1、G-P8-2、G-P8-3、G-P8-4 全部未达成（索引中 `achieved=false`、`evidence_file=null`）；`tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4；56 项群组计划逐项保持“未执行”；ADR/DEC 与 LICENSE 决策未签署，本轮不代签任何 ADR/DEC/LICENSE。控制台仅监听 `127.0.0.1`，是本地回环夹具的调用/展示层，**不是**真实浏览器 / 无头浏览器 / DOM / JS 引擎 / OS 沙箱 / 网络实现，**不构成**浏览器兼容证据、安全验收、持久化审计或需求覆盖结论；测试通过、17 个校验器 rc=0 与 35/35 门禁均不代表任何门槛达成。详见 `evidence/execution_2026-12-27_p8_contract.md`。
