# P3 并行执行证据 — A2A / 上下文管理 / 协作语义夹具

- 文档 ID：`AIPWE-EVIDENCE-2026-12-19-P3`
- 日期：2026-12-19
- 阶段文档：`docs/WBS_Phase3_v1.0.md`（`AIPWE-WBS-P3-001`，10 个工作包 / 4 道门槛）
- 索引：`tests/results/wbs_phase3_index.json`
- 规划提交：`491673d`（P3 计划、索引与校验器、主 WBS 状态回填、ego(lite) 能力对齐备忘录、`run_all.sh` 接入 `validate_wbs_phase3.py`）

> **性质声明**：P3 交付物全部为**受控进程内语义夹具 / 只读文档与工具**。不是 A2A 协议实现，不是浏览器引擎，无 DOM/JS/网络/沙箱/分词器/持久化能力；不构成浏览器兼容、协议一致性、安全验收或竞品对等结论。所有 ADR/DEC 与 LICENSE 决策仍未签署；56 项群组计划测试逐项保持“未执行”；`release_gate.py` 保持 rc=4（BLOCKED）。
>
> **诚实修订说明（2026-12-19）**：本文件为 P3 初版批次记录（保留原并行过程、特性提交/合并提交与 15/15 门禁重跑历史）。后续代码评审修订的完整执行元数据（run_id、source SHA、环境 digest、退出码与原始日志）见 `evidence/execution_2026-12-19_p3_review_fix.md`。本文件中的数字（`experience.rs` 单测数、SEC 负例目录 v1.2 场景/守卫数与校验器输出）已按评审修订同步；初版运行未单独落盘原始日志，不补造。

## 1. 本轮范围与结论

| 轨道 | WP | 结果 |
|---|---|---|
| A2A 参照语义 | P3-01 Agent Card 清单、P3-02 任务生命周期、P3-03 人机交接控制权 | 3 个夹具已合入并通过回归 |
| 上下文/协作 | P3-04 上下文预算与显式压缩、P3-05 观察引用与快照新鲜度、P3-06 页面归属与 Space 登记、P3-07 经验沉淀与回放 | 4 个夹具已合入并通过回归 |
| 治理/工具 | P3-08 SEC 负例目录 v1.2 + 校验器、P3-09 红绿门禁 11→15、P3-10 ego(lite) 能力对齐研究备忘录 | 全部交付；G-P3-1..4 按规则保持未达成 |

## 2. 并行集成记录（子代理 + 独立 worktree → rebase dev → merge --no-ff）

第一波：7 个 worktree + 7 个子代理并行（`F:/XINGTIAN_wt/p3-01..07`，独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/p3-0X`）。第二波：2 个 worktree（`p3-08`、`p3-09`，依赖第一波合入）。全部 rebase 无冲突；主会话逐个 `--no-ff` merge 后在主工作区独立复跑对应集成红测；临时 worktree 清理、特性分支保留。

| 顺序 | WP | 分支 | 特性提交 | 合并提交 | 主工作区独立复跑 |
|---|---|---|---|---|---|
| 1 | P3-03 | `wp-p3-03-handoff` | `9b22b59` | `7b13912` | `handoff_regressions` 10 passed |
| 2 | P3-07 | `wp-p3-07-experience` | `5d16ef1` | `c096914` | `experience_regressions` 10 passed |
| 3 | P3-01 | `wp-p3-01-agentcard` | `a5760c6` | `7ca4ccf` | `agent_card_regressions` 8 passed |
| 4 | P3-04 | `wp-p3-04-contextbudget` | `dd8d275` | `1aff3af` | `context_budget_regressions` 10 passed |
| 5 | P3-05 | `wp-p3-05-obsref` | `ebafa69` | `e0af7b8` | `observation_ref_regressions` 10 passed |
| 6 | P3-02 | `wp-p3-02-a2atask` | `c7b6b94` | `c726e36` | `a2a_task_regressions` 8 passed |
| 7 | P3-06 | `wp-p3-06-pageown` | `d449794` | `6391f69` | `page_ownership_regressions` 10 passed |
| 8 | P3-08 | `wp-p3-08-seccatalog` | `eee1707` | `bc32f33`；接入 `run_all.sh` `ef8fef1` | `validate_sec_catalog_v12.py` rc=0（50 场景 / 66 守卫，评审修订后基线） |
| 9 | P3-09 | `wp-p3-09-gate15` | `5952b8d`、`5beb64e` | `fbbab51` | 主工作区独立复跑门禁 15/15，rc=0 |
| 10 | P3-10 | （规划提交） | `491673d` | — | `validate_wbs_phase3.py` rc=0（研究备忘录未签署） |

## 3. 夹具与测试（P3 新增 136 项）

| 模块 | WP | 单测 | 集成红测 | 变异证伪（子代理执行，恢复后 rc=0） |
|---|---|---|---|---|
| `agent_card.rs` | P3-01 | 9 | 8 | 去掉 `require()` 的 `UnsupportedFeature` 分支 → `red_p3_01_unknown_capability_fail_closed` 红 rc=101 |
| `a2a_task.rs` | P3-02 | 6 | 8 | 允许 InputRequired→Completed → `red_p3_02_input_required_requires_resume_before_complete` 红 rc=101 |
| `handoff.rs` | P3-03 | 6 | 10 | 删除 `handoff_to_user` 的 epoch 递增 → `red_p3_03_handoff_suspends_agent_with_stale_epoch` 红 rc=101 |
| `context_budget.rs` | P3-04 | 14 | 10 | `compact()` 改为丢弃全部项（含 pinned）→ `red_p3_04_compaction_never_drops_pinned` 红 rc=101 |
| `observation_ref.rs` | P3-05 | 9 | 10 | `resolve()` 版本相等放宽为 `<=` → `red_p3_05_stale_snapshot_ref_rejected` 红 rc=101 |
| `page_ownership.rs` | P3-06 | 17 | 10 | 未知来源归 Agent 且不受保护 / 释放不递增 epoch → 对应红测红 rc=101 |
| `experience.rs` | P3-07 | 9 | 10 | `save` 放行 Failed → `red_p3_07_failed_or_canceled_run_cannot_be_distilled` 红 rc=101 |
| 合计 | — | **70** | **66** | 全部恢复后 rc=0 且 `git diff` 干净 |

统一验证（独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/main`）：
- `cargo test --workspace --all-targets`：**376 passed / 0 failed / 2 ignored**（180 单测 + 196 集成/红测；2 项既有 stress fixture 按设计 ignored，不计入 ST）
- `cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0

## 4. 红绿变异门禁 11→15（主工作区独立复跑）

`tests/scripts/run_red_green_gate.py` 保留既有 11 条逐字不变，新增 4 条 P3 变异（目标测试二进制按条目指定）：

| 新增变异 | 目标测试二进制 | 守卫测试 | 结果 |
|---|---|---|---|
| P3-02 A2A terminal states can be escaped | `a2a_task_regressions` | `red_p3_02_terminal_states_are_absorbing` | red rc=101 `test_failed` / green 0/0 `ok` |
| P3-03 stale epoch accepted after handoff | `handoff_regressions` | `red_p3_03_handoff_suspends_agent_with_stale_epoch` | red rc=101 `test_failed` / green 0/0 `ok` |
| P3-04 compaction drops pinned items | `context_budget_regressions` | `red_p3_04_compaction_never_drops_pinned` | red rc=101 `test_failed` / green 0/0 `ok` |
| P3-05 stale snapshot reference accepted | `observation_ref_regressions` | `red_p3_05_stale_snapshot_ref_rejected` | red rc=101 `test_failed` / green 0/0 `ok` |

主工作区独立复跑（2026-12-19，`GATE_RC=0`，约 4 分 22 秒）：**15/15 `[PASS]`**；15 条 red 全为 `test_failed`（rc=101）、green baseline/restored 全为 `ok`（rc=0）；`attempts` 合计 45（每条每步 1 次，**无重试**）；`tests/results/red_green_matrix.json` 15 条、`all_passed=true`、`date=2026-12-19`；隔离 worktree `F:/XINGTIAN_wt/mutation` 与分支 `wp-redgreen-audit` 已清理，特性分支 `wp-p3-09-gate15` 保留。

## 5. SEC 负例目录 v1.2

- `docs/design/SEC_Negative_Catalog_v1.2.md`（`AIPWE-SEC-CAT-003`，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）：7 个 P3 模块共 **50 条场景**（`observation_ref` 模块 8 条，含新增 P3-SEC-05-08 覆盖 `red_p3_05_pages_are_isolated`；其余模块各 7 条）；引用去重后 **66 个真实存在的 `red_p3_*` 守卫测试名**（`observation_ref` 模块 10 个，其余每模块 8–10 个）；`red_p3_07_duplicate_params_or_steps_rejected` 已重命名为 `red_p3_07_duplicate_params_and_blank_steps_rejected`。
- `tests/scripts/validate_sec_catalog_v12.py`：只读、仅标准库、不调用 git；对 `SEC_Negative_Catalog_v1.0.md` 与 `v1.1.md` 做整文件 SHA-256 校验（未改），并以完整语义短语校验诚实锚点；主工作区复跑 rc=0，输出 `OK: SEC negative catalog v1.2 covers 7 P3 fixtures, 50 scenarios, 66 distinct guard tests, all resolved`。
- 负例自检（子代理）：改错一个守卫名 → rc=1 并打印缺失名；恢复后 rc=0。
- `SEC_Negative_Catalog_v1.0.md`（`AIPWE-SEC-CAT-001`）与 `v1.1.md`（`AIPWE-SEC-CAT-002`）零改动（整文件 SHA-256 与 `document_id` 均保持）。评审修订后的完整执行元数据见 `evidence/execution_2026-12-19_p3_review_fix.md`。

## 6. 统一门禁

| 检查 | 结果 |
|---|---|
| 8 个离线校验器：`validate_traceability` / `validate_wbs` / `validate_wbs_phase1` / `validate_wbs_phase2` / `validate_wbs_phase3` / `validate_supply_chain` / `validate_sec_catalog` / `validate_sec_catalog_v12` | 全部 rc=0（主工作区复跑） |
| `bash tests/scripts/run_all.sh`（独立 target） | rc=0（fmt + 全量测试 + clippy + 8 校验器） |
| `python3 tests/scripts/release_gate.py` | rc=4（BLOCKED；`verified_execution.json` 不存在） |
| `tests/results/test_registry.json` | 56 项群组计划逐项保持 `未执行`；`rust_test_execution` 更新为 P3 批次 376 passed |

## 7. 红线保持

- 未实现真实 A2A 协议（无 HTTP/JSON-RPC/SSE/Webhook/注册中心）；`AgentCard`/`A2aTask` 仅元数据与状态机语义参照。
- 未实现真实 DOM/JS/布局/渲染/截图/网络/OS 沙箱/持久化/分词器；`ContextLedger` 的 token 是调用方提供的抽象单位，不宣称固定每页 token 常数。
- `SpaceRegistry` 文档明确声明：页面分组 **不是** 账号/Cookie/会话隔离；用户页默认受保护，Agent 不可关闭或接管。
- `docs/assessment/ego-lite-capability-alignment.md` 为 `DRAFT_PENDING_SIGNATURE` 研究稿，不主张竞品对等，不引用厂商自报基准作为我方证据；不宣称新增或覆盖上游 FR/NFR。
- ADR/DEC 与 LICENSE 决策全部未签署；`LICENSE` 与 `Cargo.toml` 未改动（LICENSE 差异仍待权利人决策）。
- G-P3-1..4 全部 `achieved=false`；M1..M4 保持未达成；无公网能力。

## 8. 经验与后续

- 7 个新模块同时触碰 `lib.rs` 模块列表时，各分支只按字母序插入一行，rebase 全部自动合并，无冲突。
- 门禁在已预热 `.mutation_target` 的机器上 15 条全部一次通过、无 infra 重试；三分类 + 重试逻辑仍保留以对抗 Windows 瞬时链接占用。
- 下一阶段若推进真实实现，唯一前提仍是：真实 Linux 沙箱环境、ADR/DEC 与需求变更正式签署、`verified_execution.json` 真实生成；在此之前所有新增内容只能停留在受控进程内夹具与未签署文档层面。
