# AIWEB — AI 原生并行 Web 引擎 · Rust 受控原型 v0.1

本项目遵循详细设计 `AIPWE-DD-001 v1.1` 的原则：**AI 专用、任务原生并行、状态一致性、按需视觉计算、安全边界与失败关闭**。

> **2026-12-27 进展（P8）**：P8 阶段 WBS（`docs/WBS_Phase8_v1.0.md`，6 个工作包 / 4 道门槛）**全部交付**，产物为**本地回环夹具控制台上的 AI 调用契约与可复现会话快照**（计划基线 `e71237b`）。独立 worktree/分支并行实现并按序合并到 `dev`：P8-01 契约与抄本核心（实现 `e73d274`，合并 `d4d6c55`；`apps/aiweb-console/src/contract.rs` 含 `CONTRACT_VERSION=1.0.0`、`CONTRACT_BOUNDARY`、纯 std SHA-256 `sha256_hex`/`is_sha256_hex`、`contract_json()` 13 端点/8 错误码/4 示例/8 场景 ID；`src/transcript.rs` 含 `canonical_payload`/`transcript_digest`/`transcript_json`/`compare_json`/`parse_runs_query`/`filter_runs`；`tests/contract_regressions.rs` 5 红测、`tests/transcript_regressions.rs` 5 红测）；P8-02 AI 契约与可复现快照面板 UI（实现 `515b179`，合并 `e2934a6`；扩展 `src/ui.rs`，含 `btn-contract`/`btn-transcript`/`btn-verify`、`CONTRACT_ENDPOINTS`、仅 `textContent` 渲染与摘要边界文案；`tests/ui_contract_regressions.rs` 8 红测）；P8-03 SEC 负例目录 v1.6（实现 `338c6f0`，合并 `7211da4`；AIPWE-SEC-CAT-007，v1.6.0，3 节 26 场景 / 26 守卫，状态 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`，`tests/scripts/validate_sec_catalog_v16.py` 固定 v1.0..v1.5 整文件 SHA-256，`run_all.sh` 追加 v16 校验行）；P8-04 契约 API 接线（实现 `290a49c` + 去重清理 `e1ca2e8`，合并 `017fe3f`；`src/api.rs` + `src/main.rs` 接入 `GET /api/contract`、`GET /api/transcript`、`POST /api/compare`、`GET /api/runs?kind=single|batch&limit=N`，严格返回 400 `invalid_query` / `invalid_digest`，既有 10 条路由语义不变，移除 `cfg(test)` 镜像逻辑；`tests/console_contract_regressions.rs` 8 红测）；P8-05 红绿门禁 27→34（实现 `46f404d`，合并 `ad63cde`；新增 7 项 P8 变异 #28..#34，`tests/results/red_green_matrix.json` 34 条 `all_passed=true`，**34/34** 红→绿）；P8-06 为本次文档/索引/校验器/注册表/双语 README/证据同步（`docs/WBS_Phase8_v1.0.md`、`tests/results/wbs_phase8_index.json`、`tests/scripts/validate_wbs_phase8.py`、`evidence/execution_2026-12-27_p8_contract.md`）。主工作区合并后 HEAD `ad63cde` 独立复跑（`CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`）：`cargo fmt --all -- --check` rc=0，`cargo clippy --workspace --all-targets -- -D warnings` rc=0，`cargo test --workspace --all-targets --quiet` rc=0，**44 个测试目标合计 982 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored），**17 个**离线校验器全部 rc=0（已注册 16 个 + 新增 `validate_wbs_phase8.py`），红绿门禁 **34/34**，`release_gate.py` rc=4（BLOCKED，`verified_execution.json` 缺失）。**`aiweb-console` crate 无 lib target，`cargo test -p aiweb-console --lib` 返回 rc=101 属 N/A，不是失败。** **P8 四道门槛全部未达成；`verified_execution.json` 缺失；56 项群组计划保持未执行；ADR/DEC 与 LICENSE 决策未签署。** **控制台仅为本地回环夹具的调用/展示层，不是真实无头浏览器 / DOM / JS 引擎 / OS 沙箱 / 网络实现，不构成浏览器兼容证据、安全验收、持久化审计或需求覆盖；契约、抄本与摘要仅驻留进程内存、进程重启即丢失。** 见 `evidence/execution_2026-12-27_p8_contract.md`。
>
> **2026-12-25 进展（P7）**：P7 阶段 WBS（`docs/WBS_Phase7_v1.0.md`，5 个工作包 / 4 道门槛）**全部交付**，产物为**本地回环夹具控制台上的批量执行与进程内会话记录**（计划基线 `377c365`）。独立 worktree/分支并行实现并按序合并到 `dev`：P7-01 会话记录与批量执行 API（分支 `wp-p7-01`，提交 `78c9628`，合并 `bd50018`；`apps/aiweb-console/src/session.rs` 为进程内内存会话记录，有界淘汰 64、`seq` 单调递增不复用、`validate_batch_ids`；`src/api.rs` 新增 `POST /api/run-batch`、`GET /api/runs`、`GET /api/report`、`POST /api/reset`，`POST /api/run` 追加记录；`tests/session_log_regressions.rs` 8 红测、`tests/console_batch_regressions.rs` 8 红测；批量上限 8，任一未知 ID 整批拒绝并返回 400 `unknown_scenario`）；P7-02 批量与会话记录面板 UI（分支 `wp-p7-02`，提交 `5ba85ff`，合并 `d2917f3`；扩展 `src/ui.rs`，`tests/ui_batch_regressions.rs` 8 红测）；P7-03 SEC 负例目录 v1.5（分支 `wp-p7-03`，提交 `d2a89ff`，合并 `3aab3e8`；AIPWE-SEC-CAT-006，v1.5.0，3 节 24 场景 / 24 守卫，`tests/scripts/validate_sec_catalog_v15.py`，v1.0..v1.4 整文件 SHA-256 固定未改）；P7-04 红绿门禁 23→27（分支 `wp-p7-04`，提交 `5237061`，合并 `b4151e1`；新增变异 #24 未知批量场景被接受、#25 报告丢失 fixture-only 边界标志、#26 会话 reset 无效、#27 单次运行未追加记录，在隔离 worktree 实测 27/27 PASS，`tests/results/red_green_matrix.json` 27 条且 `all_passed=true`）；P7-05 为本次文档/证据同步（分支 `wp-p7-05`，提交 `docs: sync P7 batch console delivery and evidence`）。既有路由 `GET /`、`GET /api/health`、`GET /api/capabilities`、`POST /api/invoke`、`GET /api/scenarios`、`POST /api/run` 保持不变。本 worktree 独立复跑（`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p7-05`）：`cargo test --workspace --all-targets --quiet` rc=0，**823 passed / 0 failed / 2 ignored**（40 个测试目标，2 项 stress 按设计 ignored），`cargo fmt --all -- --check` rc=0，`cargo clippy --workspace --all-targets -- -D warnings` rc=0，**15 个**离线校验器全部 rc=0，红绿门禁 **23→27** 且 **27/27** 红→绿（P7-04 隔离 worktree 实测），`release_gate.py` rc=4（BLOCKED，`verified_execution.json` 缺失）。**`aiweb-console` crate 无 lib target，`cargo test -p aiweb-console --lib` 返回 rc=101 属 N/A，不是失败。** **P7 四道门槛全部未达成；`verified_execution.json` 缺失；56 项群组计划保持未执行；ADR/DEC 与 LICENSE 决策未签署。** **会话记录仅驻留进程内存、进程重启即丢失、不是持久化审计证据；控制台是本地回环夹具的调用/展示层，不是真实无头浏览器 / DOM / JS 实现，不构成浏览器兼容证据或安全验收。** 见 `evidence/execution_2026-12-25_p7_batch.md`。
>
> **2026-12-20 进展（P6）**：P6 阶段 WBS（`docs/WBS_Phase6_v1.0.md`，5 个工作包 / 4 道门槛）**全部交付**，产物为**本地回环夹具控制台上的场景工作台**（计划基线 `a222939`）。独立 worktree/分支并行实现后逐个合并：P6-01 场景运行器与场景 API（分支 `wp-p6-01`，实现 `d81b96a`，合并 `6914961`；`apps/aiweb-console/src/scenarios.rs` 含 8 个场景，`src/api.rs` 新增 `GET /api/scenarios` 与 `POST /api/run`，`tests/scenario_runner_regressions.rs` 10 测试、`tests/console_scenarios_regressions.rs` 10 测试）；P6-02 场景面板 UI（分支 `wp-p6-02`，实现 `0893cb2`，合并 `ea262af`；扩展 `src/ui.rs`，`tests/ui_scenarios_regressions.rs` 8 测试）；P6-03 SEC 负例目录 v1.4（分支 `wp-p6-03`，实现 `4c91720`，合并 `babe072`；`docs/design/SEC_Negative_Catalog_v1.4.md`，AIPWE-SEC-CAT-005，3 节 28 场景 / 28 守卫，`tests/scripts/validate_sec_catalog_v14.py`，`run_all.sh` 追加 v14 校验行；v1.0..v1.3 整文件 SHA-256 固定未改）；P6-04 红绿门禁 19→23（分支 `wp-p6-04`，实现 `1b3a0a8`，合并 `5923bfd`；`run_red_green_gate.py` 支持可选 `package` 字段（默认 `aiweb-core`，控制台用 `aiweb-console`），新增变异 #20 未知场景返回 200、#21 未知 invoke 命令被接受、#22 nosniff 响应头被删、#23 请求大小上限被移除）；P6-05 为本次文档/证据同步（分支 `wp-p6-05`）。8 个场景 id 固定顺序：`origin-isolation`、`ssrf-guard`、`credential-broker`、`resource-limits`、`network-broker`、`sandbox-admission`、`handoff`、`page-ownership`。既有路由 `GET /`、`GET /api/health`、`GET /api/capabilities`、`POST /api/invoke` 保持不变。本 worktree 独立复跑（`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p6-05`）：`cargo test --workspace --all-targets --quiet` **667 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored；37 个测试目标），`cargo fmt --all -- --check` rc=0，`cargo clippy --workspace --all-targets -- -D warnings` rc=0，**13 个**离线校验器全部 rc=0，红绿门禁 **19→23** 且 **23/23** 红→绿（P6-04 在隔离 worktree 实测；`tests/results/red_green_matrix.json` 23 条且 `all_passed=true`），`release_gate.py` rc=4（BLOCKED，`verified_execution.json` 缺失）。**`aiweb-console` crate 无 lib target，`cargo test -p aiweb-console --lib` 返回 rc=101 属 N/A，不是失败。** **P6 四道门槛全部未达成；ADR/DEC 与 LICENSE 决策未签署；56 项群组计划保持未执行。** **这是本地回环夹具控制台的场景编排与展示，不是真实无头浏览器 / DOM / JS 实现，不构成浏览器兼容证据或安全验收；场景只编排既有夹具，不新增安全语义。** 见 `evidence/execution_2026-12-20_p6_workbench.md`。
>
> **2026-12-20 进展（P5）**：P5 阶段 WBS（`docs/WBS_Phase5_v1.0.md`，3 个工作包 / 4 道门槛）**全部交付**，产物为**仅本机回环的夹具控制台**。两个 worktree 并行：P5-01（回环 HTTP 服务 + JSON 调用 API，分支 `wp-p5-01`，提交 `224b5fd`，合并 `4144027`）与 P5-02（内嵌 HTML 控制面板，分支 `wp-p5-02`，提交 `9c2ebaf`，合并 `943a041`）；P5-03 为本次文档/证据同步。独立复跑验证：**554 passed / 0 failed**（来自 `cargo test --workspace --all-targets --quiet`，2 项 stress 按设计 ignored），`cargo fmt --all -- --check` rc=0，`cargo clippy --workspace --all-targets -- -D warnings` rc=0，`validate_wbs_phase5.py` + `validate_supply_chain.py` rc=0，`release_gate.py` rc=4（BLOCKED）。**`aiweb-console` crate 没有 lib target，仅有二进制入口（`main.rs`）；`cargo test -p aiweb-console --lib` 不适用（rc=101），不是失败。控制台测试由 `--bin aiweb-console` 或 `--workspace --all-targets` 覆盖。** **这是本地回环控制面板，不是真实无头浏览器/DOM/JS 实现，不是浏览器兼容证据，也不是安全验收。P5 四道门槛全部未达成（`verified_execution.json` 缺失）；ADR/DEC 与 LICENSE 决策未签署；56 项群组计划测试保持“未执行”。** 见 `evidence/execution_2026-12-20_p5_console.md`。
>
> **2026-12-19 进展（P4）**：P4 阶段 WBS（`docs/WBS_Phase4_v1.0.md`，8 个工作包 / 4 道门槛）**全部交付**。第一波 6 个安全边界夹具（P4-01..06）由子代理在独立 worktree 并行实现（分支 `wp-p4-01`..`wp-p4-06`，提交 `60148c7`/`20e54e3`/`909c20f`/`f94432f`/`6260c76`/`0aa2ecc`），逐个 rebase 到 `dev` 并按序 merge（合并提交 `172ab05`..`08cb6ad`）；第二波 P4-07（SEC 负例目录 v1.3 + `validate_sec_catalog_v13.py`，分支 `wp-p4-07`，提交 `f3d6a21`，合并提交 `9fcfca6`）与 P4-08（红绿门禁 15→19 与交付同步，分支 `wp-p4-08`，提交 `e46ba94`，合并提交 `fd3495a`）并行；最终在主工作区独立复跑 `dev` 全部门禁。新增进程内夹具：`origin_isolation`（Site Lock / Origin 绑定与响应分区）、`ssrf_guard`（默认拒绝的 URL 字面量分类）、`credential_broker`（短期上下文绑定凭据句柄）、`resource_limits`（数值资源准入，口径分歧保守拒绝）、`network_broker`（出站双重权限门与效果意图）、`sandbox_admission`（能力快照 fail-closed）——仅语义参照，无真实 OS 沙箱、DNS/套接字、凭据存储或浏览器。全量验证：**515 passed / 0 failed**（265 单测 + 250 集成/红测；2 项 stress 按设计 ignored），clippy/fmt 通过，10 个已注册校验器 rc=0，**19/19** 变异红→绿（新增 P4-01/03/04/06）。**ADR/DEC 与 LICENSE 决策全部未签署；56 项群组计划测试保持“未执行”；发布门禁保持 BLOCKED（rc=4）；P4 四道门槛全部未达成（`verified_execution.json` 缺失）；不宣称安全验收、沙箱就绪或需求覆盖。** 见 `evidence/execution_2026-12-19_p4_parallel.md` 与 `tests/results/red_green_matrix.json`。
>
> **2026-12-19 进展（P3）**：P3 阶段 WBS（`docs/WBS_Phase3_v1.0.md`，10 个工作包 / 4 道门槛）**全部交付**。第一波 7 个夹具（P3-01..07）由子代理在独立 worktree 并行实现，逐个 rebase 到 `dev` 并 merge；第二波 P3-08（SEC 负例目录 v1.2，50 条场景 / 66 个守卫，v1.0/v1.1 未改动（整文件 SHA-256 校验未改））与 P3-09（红绿门禁 11→15）；P3-10 为未签署的 ego(lite) 能力对齐研究备忘录。新增进程内夹具：`agent_card`（Agent Card 清单校验/能力拒绝/规范 JSON/注册表）、`a2a_task`（任务生命周期/终态吸收）、`handoff`（人机交接与接管，epoch fencing）、`context_budget`（抽象 token 预算账本、显式压缩、pinned 永不静默丢弃）、`observation_ref`（临时引用随快照版本/页代际失效）、`page_ownership`（用户页保护、Space 页面登记；**不是**账号/Cookie 隔离）、`experience`（仅成功运行可沉淀、跨域回放拒绝）——仅语义参照，无真实 A2A 协议、DOM/JS、网络、沙箱、分词器或持久化。全量验证：**376 passed / 0 failed**（180 单测 + 196 集成/红测；2 项 stress 按设计 ignored），clippy/fmt 通过，8 个校验器 rc=0，15/15 变异红→绿。**ADR/DEC 与 LICENSE 决策全部未签署；56 项群组计划测试保持"未执行"；发布门禁保持 BLOCKED（rc=4）；不宣称需求覆盖、协议一致或竞品对等。** 见 `evidence/execution_2026-12-19_p3_parallel.md`；评审修订基线见 `evidence/execution_2026-12-19_p3_review_fix.md`。
>
> **2026-12-19 进展（P2）**：P2 阶段 WBS（`docs/WBS_Phase2_v1.0.md`，8 个工作包 / 4 道门槛）**全部交付**。两波共 8 个子代理在独立 worktree 并行完成，逐个 rebase 到 `dev` 并 `--no-ff` merge。新增进程内夹具：`clock_lease.rs`（租约到期边界、epoch fencing、跨 boot/时钟回拨拒绝）、`effect_journal.rs`（追加日志、崩溃恢复、uncertain 永不 retry_safe）、`negotiation.rs`（版本/能力协商、不隐式降级）、`fair_queue.rs`（加权配额轮询、工作守恒、无饥饿上界）、`audit_trail.rs`（脱敏、有界淘汰计数、租户隔离、哈希链）。另有 `LICENSE_DECISION_MEMO.md`（A/B/C 选项、签署栏留空、`LICENSE` 与 `Cargo.toml` 未改动）+ `validate_supply_chain.py`、SEC 负例目录 v1.1（50 条场景）+ `validate_sec_catalog.py`、红绿变异门禁 8→11。全量验证：**240 passed / 0 failed**（110 单测 + 130 集成/红测；2 项 stress 按设计 ignored），clippy/fmt 通过，6 个校验器 rc=0，11/11 变异红→绿。**ADR/DEC 与 LICENSE 决策全部未签署；56 项群组计划测试保持"未执行"；发布门禁保持 BLOCKED（rc=4）。** 未新增真实 DOM/JS/网络/沙箱/持久化能力。见 `evidence/execution_2026-12-19_p2_parallel.md`。
>
> **2026-12-19 进展（P1）**：P1 阶段 WBS（`docs/WBS_Phase1_v1.0.md`）**13 个工作包全部交付**。7 个子代理在独立 worktree 并行完成 P1-02/06/07/08/11/12/13，逐个 rebase 到 `dev` 并 merge。新增 Fixture 模块：`page.rs`（Page/Realm 代际 + agent-loop 事件顺序）、`snapshot.rs`（版本化语义快照/Diff）、`locator.rs`（动态 Locator + 严格 CAS 仲裁）；另有 DEC-13/DEC-05 草案证据包、8/8 变异红绿门禁、Chromium Oracle 真实引导（参考测试 2/2）、SEC 负例目录。全量验证：**156 passed / 0 failed**。**ADR/DEC 全部未签署；56 项群组计划测试保持"未执行"；发布门禁保持 BLOCKED。** 见 `evidence/execution_2026-12-19_p1_wave2.md`。

> **2026-12-18 进展**：已产出 `docs/WBS_v1.0.md`（44 个工作包，覆盖 R0–R4、治理、测试与运维）。通过 4 个子代理在独立 worktree 并行实现、逐个 rebase 到 `dev` 并 merge，共推进 7 个工作包：`task.rs`（生命周期 + 正交 effects_state + 取消传播）、`action_status.rs`（结构化 ActionStatus wire 契约）、`capability_manifest.rs`（能力发现 manifest）、`context.rs`（Context 隔离生命周期）、`error_codes.rs`（API 错误码/HTTP 语义映射）、`event_cursor.rs`（多流事件游标 watermark/barrier 恢复）、`storage_key.rs`（分区存储隔离键）。全量验证：**100 passed / 0 failed**（2 项 fixture 压力测试按设计 ignored，不计入 ST）。详情见 `evidence/execution_2026-12-18.json` 与 `evidence/execution_2026-12-18_parallel.md`。**仍未实现浏览器内核/沙箱/公网能力，发布门禁保持 BLOCKED。**

## 交付内容

- Rust Workspace：`crates/aiweb-core` + `apps/aiwebctl`。核心采用 Rust 标准库，不依赖第三方 Crate。
- **WBS**：`docs/WBS_v1.0.md` + `tests/results/wbs_index.json` + `tests/scripts/validate_wbs.py`（44 个工作包、5 个里程碑、状态不含无证据完成声明）；阶段计划 `WBS_Phase1_v1.0.md`（13 包）、`WBS_Phase2_v1.0.md`（8 包）、`WBS_Phase3_v1.0.md`（10 包，A2A/上下文/交接/页面归属/经验沉淀语义参照）各带索引与只读校验器。
- 设计：`docs/design/Test_Design_UT_IT_ST_v1.0.md`，分 UT、IT、ST、SEC、WPT/DIFF、PERF。
- Excel：`docs/design/Test_Traceability_v1.0.xlsx`，保留 157 条需求、81 项 DD 控制、34 项基本设计计划及 22 项详细设计红测，附 ADR 阻断。
- 测试脚本：`crates/aiweb-core/tests`（Rust），`tests/scripts`（Shell/PowerShell/Python），`tests/playwright`（Chromium 参考行为）。
- 基线：`docs/upstream` 中含要件定义、基本设计、详细设计和详细设计追踪矩阵 v1.1。
- 证据：`evidence/execution_2026-12-18.json`、`evidence/execution_2026-12-18_parallel.md`（真实执行结果，含工具链版本、并行集成记录与失败关闭门禁验证）。

## 最小使用步骤（Windows PowerShell）

```powershell
# 安装 Rust 工具链后，在本目录执行
cargo test --workspace --all-targets
cargo run -p aiwebctl -- capabilities
cargo run -p aiwebctl -- manifest       # 结构化能力发现（IF-009）
cargo run -p aiwebctl -- task-demo      # 任务生命周期 + 正交 effects_state（WP-2.04）
cargo run -p aiwebctl -- status-demo    # 结构化 ActionStatus（WP-3.06）
cargo run -p aiwebctl -- demo
python3 tests/scripts/validate_traceability.py
python3 tests/scripts/validate_wbs.py
python3 tests/scripts/validate_wbs_phase1.py
python3 tests/scripts/validate_wbs_phase2.py
python3 tests/scripts/validate_wbs_phase3.py
python3 tests/scripts/validate_supply_chain.py
python3 tests/scripts/validate_sec_catalog.py
python3 tests/scripts/validate_sec_catalog_v12.py
.\tests\scripts\run_all.ps1
```

Linux：`bash tests/scripts/run_all.sh`。纯静态校验脚本：`python3 tests/scripts/validate_traceability.py`、`validate_wbs.py`、`validate_wbs_phase1.py`、`validate_wbs_phase2.py`、`validate_wbs_phase3.py`、`validate_supply_chain.py`、`validate_sec_catalog.py`、`validate_sec_catalog_v12.py`。

## Phase 5 夹具控制台（仅本机回环）

```bash
cargo run -p aiweb-console
```

控制台默认绑定 `127.0.0.1` 的 **8787** 端口；可用环境变量 `AIWEB_CONSOLE_PORT` 改端口（非零 `u16`）。它用纯 Rust 标准库提供内嵌 HTML 页面与小型 JSON API，不发起出站连接、不加载外部资源、不含真实浏览器引擎。

API 路径：

| 方法 | 路径 | 用途 |
| --- | --- | --- |
| `GET` | `/` | 内嵌 HTML 控制面板（无外部脚本/字体/样式依赖） |
| `GET` | `/api/health` | `{"status":"ok","engine":"fixture-console","acceptance":"fixture_only"}` |
| `GET` | `/api/capabilities` | 来自 `aiweb_core::capability_manifest` 的 JSON 能力清单 |
| `POST` | `/api/invoke` | 请求体 `{"command":"capabilities\|demo\|task-demo\|status-demo"}`；未知命令返回 400 `{"ok":false,"error":"unknown_command"}` |

该控制台**不是**无头浏览器、DOM/JS 实现，不构成浏览器兼容测试或安全验收证据，仅调用受控进程内夹具用于展示。`aiweb-console` crate 没有 lib target，`cargo test -p aiweb-console --lib` 不适用（rc=101）。见 `evidence/execution_2026-12-20_p5_console.md`。

## 原型具备的功能

任务 DAG 验证、限额队列与租户轮询、内存 Fixture 页面快照、表单值版本控制、严格 CAS、简单 Selector 再定位、动作唯一派发记录、内存 EffectLedger、撤销租约的出站许可模拟、事件游标缺口及跨 Boot 时钟拒绝。提供 `5 读 2 写` 的并发回归脚本。

**新增（R0/R1）**：Task 生命周期状态机（queued/running/blocked/succeeded/failed/cancelled）与正交 `effects_state`（none/confirmed/uncertain）、取消树传播且无孤儿、终止态不清除 uncertain 效果；结构化 ActionStatus（dispatch / transport_observation / business_outcome 三分离，HTTP 200 ≠ 业务成功，uncertain 不可重试）；机器可查询能力清单（feature_id/version/behavior_level/limitations/oracle_test_id，不支持功能显式 `UNSUPPORTED_FEATURE`，无静默回退）；Context 隔离生命周期（跨租户句柄拒绝、代际单调递增、销毁失效、1000 次回收无残留）；API 错误码→HTTP 语义与重试策略（冲突/未知效果禁止盲重放）；多流事件游标 watermark/barrier 恢复（EVENT_GAP、跨租户拒绝、通知≠已处理）；分区存储隔离键（跨租户/跨站点/旧代际拒绝、销毁 0 残留）。CLI 新增 `manifest`、`task-demo`、`status-demo`。

**P2 新增（仍为进程内夹具）**：`clock_lease`（`LeaseClock`/`Lease`/`LeaseManager`：到期闭区间、epoch fencing token 单调不复用、撤销后拒绝、跨 boot 失效、时钟回拨 `InvalidPrecondition`、非持有者 `Unauthorized`）；`effect_journal`（append-only 记录与转移校验、`crash_drop_tail` 模拟尾部丢失、`recover` 幂等：`NotSent`/`Uncertain`/`TransportConfirmedUnverified`/`FailedNoEffect`/`BusinessConfirmed`，`Uncertain` 永不 `retry_safe`，中间缺口→`EventGap`，冲突镜像→`Conflict`）；`negotiation`（`Version`/`ServerPolicy`/`negotiate`/`FeatureCatalog`/`negotiate_features`：最高共同版本、无交集→`UnsupportedFeature` 不隐式降级、strict 模式失败关闭）；`fair_queue`（`WeightedFairQueue`：容量/重复/未知租户拒绝、满轮权重精确、工作守恒、无饥饿上界、`remove_tenant`）；`audit_trail`（`AuditLog`：敏感键与 `bearer `/`basic ` 前缀值脱敏、超长截断、有界淘汰递增 `dropped`、租户隔离查询、FNV-1a 哈希链 `verify_chain`、`export_jsonl` 转义）。均只依赖 std，不接入真实引擎/存储/网络。

**P3 新增（仍为进程内夹具，语义参照非协议实现）**：`agent_card`（`AgentSkill`/`AgentCard`/`CardRegistry`：字段/URL/版本校验、未知能力 `require`→`UnsupportedFeature`、重复 skill id/卡片身份→`Conflict`、规范 JSON 转义、技能发现排序）；`a2a_task`（`A2aState`/`A2aTask`/`TaskBoard`：固定转移表、终态吸收→`InvalidTransition`、InputRequired 恢复、产物非空、重复任务冲突）；`handoff`（`ControlOwner`/`HandoffSession`：交接/接管/释放、epoch 单调、旧 epoch→`StaleLease`、Agent 无法自行收回、空原因原子失败）；`context_budget`（`ContextLedger`：超预算→`ResourceExhausted` 不改状态、显式 `compact` 逐项报告、pinned 永不丢弃、幂等）；`observation_ref`（`Observation`/`RefResolver`：版本单调、页代际推进失效、旧快照/旧代际→`StaleSnapshot`、未知引用→`InvalidLocator`）；`page_ownership`（`SpaceRegistry`：未知来源默认用户页受保护、Agent 关闭用户页→`Unauthorized`、释放递增 epoch、页全局唯一；页面分开 ≠ 账号/Cookie 隔离）；`experience`（`RecipeBook`：仅成功运行可沉淀、版本单调保留、域严格归一、跨域回放→`Unauthorized`、参数严格校验）。

## 严格限制

**当前版本不是 Chrome 兼容浏览器。** 未实现 HTML5 parser、真实 JS 宿主和事件循环、CSS/Layout/截图、真实出站网络、OS 沙箱、持久化数据库、HTTP 服务、Playwright 原生 Driver。所有 `security.rs` 授权都只属于受控进程内模拟，不能构成实际安全保护。不能浏览不可信公网网站。

Playwright 套件运行的浏览器是 Chromium，作用只是建立 Oracle。它无法证明自研 Rust 内核通过任何 Playwright 兼容测试。性能与安全放行也未执行。

## 验收与状态

- **P8 AI 契约控制台交付复跑**（2026-12-27，主工作区 HEAD `ad63cde`，独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`；见 `evidence/execution_2026-12-27_p8_contract.md`）：`cargo test --workspace --all-targets --quiet` rc=0，**982 passed / 0 failed / 2 ignored**（**44** 个测试目标；2 项 stress 按设计 ignored）；fmt/clippy rc=0；**17 个**离线校验器全部 rc=0（已注册 16 个 + `validate_wbs_phase8.py`；SEC 目录 v1.6 26 场景 / 26 守卫）；红绿门禁 **34/34** PASS（`tests/results/red_green_matrix.json` 34 条 `all_passed=true`）；`release_gate.py` rc=4（BLOCKED）。较 P7 的 823 增加 159，来自 4 个新红测目标（`contract_regressions` 5、`transcript_regressions` 5、`ui_contract_regressions` 8、`console_contract_regressions` 8）及经 `#[path]` 引入的模块单测；`aiweb-console` 无 lib target（`--lib` rc=101 属 N/A）。不构成浏览器兼容、无头浏览器实现、安全验收或持久化审计证据；P8 四道门槛全部未达成。
- **P6 场景工作台交付复跑**（2026-12-20，独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p6-05`）：`cargo test --workspace --all-targets --quiet` **667 passed / 0 failed / 2 ignored**（37 个测试目标；2 项 stress 按设计 ignored）；fmt/clippy rc=0；13 个离线校验器全部 rc=0；红绿门禁 **23/23**（19→23，P6-04 隔离 worktree 实测，矩阵 `all_passed=true`）；`release_gate.py` rc=4（BLOCKED）。较 P5 的 554 增加 113，来自新增/扩展的控制台测试目标（`scenario_runner_regressions`、`console_scenarios_regressions`、`ui_scenarios_regressions`）以及经 `#[path]` 引入的模块单测；`aiweb-core` 单测保持 265。`aiweb-console` 无 lib target（`--lib` rc=101 属 N/A）。不构成浏览器兼容、无头浏览器实现或安全验收；P6 四道门槛全部未达成。见 `evidence/execution_2026-12-20_p6_workbench.md`。
- **P5 控制台交付复跑**（2026-12-20，独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p5-03`）：**554 passed / 0 failed**（来自 `cargo test --workspace --all-targets --quiet`，2 项 stress 按设计 ignored）；fmt/clippy rc=0；`validate_wbs_phase5.py` + `validate_supply_chain.py` rc=0；`release_gate.py` rc=4（BLOCKED）。554 含 12 项新增控制台 API 红测与 265 项核心单测；P4 的 515 为上一基线。见 `evidence/execution_2026-12-20_p5_console.md`。
- **Rust Fixture 测试已真实执行**（cargo 1.100.1 / rustc 1.100.1，独立 target 消除缓存串扰；P4 交付复跑见 evidence/execution_2026-12-19_p4_parallel.md）：**515 passed / 0 failed**；含 265 单测、250 项集成/红测（对抗审核 11 / a2a_task 8 / agent_card 8 / audit_trail 9 / clock_lease 8 / context 5 / context_budget 10 / credential_broker 8 / effect_journal 11 / error_codes 6 / event_cursor 5 / experience 10 / fair_queue 11 / handoff 10 / locator 8 / negotiation 10 / network_broker 10 / observation_ref 10 / origin_isolation 8 / page 7 / page_ownership 10 / R0-R1 6 / 既有红测 14 / resource_limits 8 / sandbox_admission 8 / snapshot 8 / ssrf_guard 12 / storage_key 5 / types_ports 6）；变异红绿门禁 **19/19**（撤销变异变红、恢复变绿；infra 错误重试且绝不计红）；2 项 fixture 压力测试按设计 ignored，不计入 ST。见 `evidence/execution_2026-12-19_p4_parallel.md`、`evidence/execution_2026-12-19_p3_review_fix.md`、`evidence/execution_2026-12-19_p2_parallel.md`、`evidence/red_green_report_2026-12-18.md` 与 `tests/results/red_green_matrix.json`。
- **Chromium Oracle 已真实引导**（2026-12-19）：Playwright 1.56.1 + Chromium 141.0.7390.37 安装成功，oracle 参考测试 2 passed / 0 failed。oracle 运行的是真实 Chromium 而非 aiweb-native，**不证明原生引擎兼容性**。见 `evidence/chromium_oracle_bootstrap_2026-12-19.md`。
- 34 项继承群组测试与 22 项新增对抗红测（56 项计划）仍为 **未执行**：单测通过不等于群组整体验收通过。
- 静态检查（追踪矩阵、WBS、inventory、bash 语法）全部通过；`release_gate.py` 仍返回 4（BLOCKED），因无 `verified_execution.json`，不允许用测试脚本或文档代替真实沙箱运行证据。
- ST/SEC/WPT/PERF 与公网浏览未执行/未开放；`DEC-*`、`ADR-*` 均未签署冻结，暂定接口不是稳定公开 API。
