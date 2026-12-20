---
document_id: AIPWE-WBS-P3-001
name: AI 原生并行 Web 内核 — 第三阶段工作分解结构（P3：A2A / 上下文管理 / 协作语义夹具）
version: 1.0.0
status: 受控迭代计划（用于排期与追踪，非进度完成证明）
date: 2026-12-19
language: zh-CN
parent: AIPWE-WBS-001 v1.0（docs/WBS_v1.0.md，44 个工作包）
predecessor: AIPWE-WBS-P2-001 v1.0（docs/WBS_Phase2_v1.0.md，8/8 交付、4 道门槛未达成）
upstream:
  - AIPWE-RD-001 v1.1
  - AIPWE-BD-001 v1.1
  - AIPWE-DD-001 v1.1
  - AIPWE-TD-001 v1.0
---

# 第三阶段工作分解结构（P3）v1.0 — A2A / 上下文管理 / 协作语义夹具批次

> **定位**：P2 的 8 个工作包已全部交付，但 G-P1-1..4 与 G-P2-1..4 按校验器规则**保持未达成**（`verified_execution.json` 缺失、ADR/DEC 与 LICENSE 决策全部未签署、无真实 Linux 沙箱）。真实 DOM/JS/网络/OS 沙箱实现**仍禁止启动**。本计划（P3）来自竞品与协议研究（`docs/assessment/ego-lite-capability-alignment.md`），把 **A2A 协议语义参照、上下文预算/压缩、观察引用新鲜度、人工交接、页面归属与 Space 登记、经验沉淀** 做成**第三批进程内确定性夹具**，并同步把主 WBS 的历史状态校准为事实。
>
> **需求映射诚实声明**：上游 v1.1 并未定义 A2A、上下文预算、人工交接、经验沉淀等条目。P3 是**能力对齐预研夹具**，仅参考映射到邻近设计控制与父工作包，**不宣称新增或覆盖任何上游 FR/NFR**；若要正式立项为新需求，须走委员会变更流程（DEC/ADR 签署），代理不得代签。
>
> **状态语义（不可违背）**：“完成”仅表示交付物存在且可复现执行，不等于“协议一致性”“浏览器兼容”“通过安全验收”“ADR/DEC 已签署”或“可公网部署”。`verified_execution.json` 不存在期间，`release_gate.py` 必须保持 rc=4（BLOCKED），本计划全部门槛保持未达成，56 项群组计划测试逐项保持“未执行”。

## 1. 阶段范围（In / Out）

| 类别 | P3 范围内 | P3 明确不做 |
|---|---|---|
| A2A 参照语义 | `agent_card.rs`（Agent Card 字段校验 scaled 能力发现/显式拒绝）、`a2a_task.rs`（任务状态机与终态吸收）、`handoff.rs`（人机控制权交接/接管/释放、epoch fencing） | 实现 Google A2A 协议、JSON-RPC/HTTP 传输、SSE、Webhook、真实注册中心或网络发现 |
| 上下文管理 | `context_budget.rs`（抽象 token 预算、显式压缩、pinned 不可静默丢弃）、`observation_ref.rs`（临时观察引用与快照版本/代际新鲜度）、`page_ownership.rs`（页面归属、用户页保护、Space 登记） | 真实分词器/固定每页 token 常数、真实快照 DOM、真实浏览器 Space/Profile/Cookie 隔离 |
| 经验沉淀 | `experience.rs`（仅成功运行可沉淀、版本单调、跨域回放拒绝、参数校验） | 自动学习、真实脚本执行、跨域泛化、持久化存储 |
| 治理与门禁 | SEC 负例目录 v1.2（7 个 P3 夹具场景映射）+ 只读校验器；红绿门禁 11→15；主 WBS 状态校准；ego lite 能力对齐备忘录 | 宣称安全验收/协议认证/竞品对等；代签 ADR/DEC；修改 `LICENSE`/`Cargo.toml` |
| 发布 | 无 | 任何发布放行、门禁放宽或伪造 `verified_execution.json` |

## 2. 编码与追踪规则

- 工作包编码 `P3-NN`；每个 WP 声明 `父WP`（指向 v1.0 的 `WP-x.yy`）与 `父工作包映射说明`。
- 必填字段：交付物、依赖、需求/设计映射、阻断决策、责任角色、估算（人日区间）、**退出证据（可复现命令 + 预期结果）**。
- `scope` 取值：`fixture_only` / `dossier_only` / `planning_only` / `environment_dependent`。
- 完成定义 DoD = 交付物合入 + 退出证据可复现 + 索引/追踪同步 + 能力清单一致；缺一不得标记完成。
- 依赖方向遵循 BD §3：新模块只依赖 `crate::{EngineError, EngineResult}` 与 std，不反向依赖 `ports`/适配器；**不新增第三方依赖、不建 build.rs**。
- **并行约定**：多 worktree 并行时各自使用独立 `CARGO_TARGET_DIR`；`lib.rs` 只允许每个 WP 按字母序插入自己的 `pub mod` 一行，冲突由主会话统一解决。

## 3. P3 工作包总览

### 轨道 A — A2A 参照语义夹具（非协议实现）

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P3-01 | A2A Agent Card 清单夹具 | `agent_card.rs`：`AgentSkill`（id/name/description/tags/modes 校验、skill id 唯一）、`AgentCard`（名称/版本/URL/协议版本/能力集合/默认输入输出模式/技能列表；`require()` 未知能力→`UnsupportedFeature`；规范 JSON 确定性转义）、`CardRegistry`（重复身份→`Conflict`、按技能发现排序确定；`find_by_skill` 按 `(name, version)` 字典序（非 SemVer 优先级）确定）；仅元数据模型，不发网络请求 | P2-05 | WP-3.07、WP-8.03 | 参考映射 DD-008/§8.6（非新增 FR） | DEC-06、DEC-11 | 内核开发 | 4–6 | `fixture_tests_passed` |
| P3-02 | A2A 任务生命周期夹具 | `a2a_task.rs`：`A2aState`（Submitted/Working/InputRequired/Completed/Failed/Canceled）、`A2aTask` 固定转移表（终态吸收、非法转移→`InvalidTransition`、完成需非空产物、input-required 须先恢复 Working 才能完成）、`TaskBoard`（空 id→`InvalidPrecondition`、重复→`Conflict`）；仅进程内状态机 | P1-05 | WP-2.04、WP-3.07 | 参考映射 DD-031/DD-024（非新增 FR） | DEC-13、ADR-DD-001 | 内核开发 | 4–6 | `fixture_tests_passed` |
| P3-03 | 人机交接与接管控制权夹具 | `handoff.rs`：`ControlOwner`（Agent/User）、`HandoffSession`（任务 id、owner、单调 epoch、交接原因、finished）；`handoff_to_user` / `user_takeover` / `user_release` / `agent_step` 固定检查顺序；用户接管后 Agent 持旧 epoch 一律 `StaleLease`、Agent 无法自行收回控制权；固定输入语义（空原因/空动作/重复接管等） | P1-05、P2-03 | WP-2.04、WP-3.06 | 参考映射 DD-031、ADR-DD-006 | ADR-DD-006、DEC-13 | 内核开发 | 5–7 | `fixture_tests_passed` |

### 轨道 B — 上下文管理与协作工作区夹具

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P3-04 | 上下文预算与显式压缩夹具 | `context_budget.rs`：`ContextKind`、`ContextItem`、`ContextLedger`（`new(max_tokens)`、`append` 超预算→`ResourceExhausted` 且不改状态、重复 id→`Conflict`、`pin`/`unpin`、`compact()` 仅丢弃非 pinned 项并逐项报告且直接返回 `CompactionReport`（无 Result，幂等）；明确 token 为调用方提供的抽象单位，**不宣称真实分词器或固定每页预算** | P1-05、P2-08 | WP-3.01、WP-4.01 | 参考映射 DD-011/DD-013（非新增 FR） | ADR-RED-004 | 内核开发 | 5–7 | `fixture_tests_passed` |
| P3-05 | 观察引用与快照新鲜度夹具 | `observation_ref.rs`：`ObservationScope`（Viewport/FullPage/FrameSubtree）、`Observation`（页、页代际、快照版本、作用域、临时引用表；重复引用→`Conflict`）、`RefResolver`（记录要求版本单调/代际前进重置；旧快照/旧代际引用→`StaleSnapshot`、未知引用→`InvalidLocator`、固定检查顺序、`advance_page_generation` 使旧引用失效） | P1-07、P2-05 | WP-4.01、WP-4.02 | 参考映射 DD-013/DD-025/DD-026（非新增 FR） | ADR-RED-002 | 内核开发 | 5–7 | `fixture_tests_passed` |
| P3-06 | 页面归属与 Space 工作区登记夹具 | `page_ownership.rs`：`PageOrigin`（AgentOpened/UserOpened/UnknownSource）、`PageOwner`、`PageHandle`、`SpaceRegistry`（`open_space`、`register_page`：未知来源默认 User 且 protected；`release_to_user` 递增 epoch；`agent_close_page` 对用户页/受保护页/他人页→`Unauthorized`；`user_close_page` 需当前 epoch；页 id 全局唯一、Space 内排序确定）；注释明确**页面分开不等于账号/Cookie/登录态隔离** | P1-05、P1-06 | WP-3.01、WP-3.02 | 参考映射 DD-011/DD-012（非新增 FR） | ADR-RED-004 | 内核开发 | 5–7 | `fixture_tests_passed` |
| P3-07 | 经验沉淀与稳定回放记录夹具 | `experience.rs`：`RunOutcome`（仅 Succeeded 可沉淀）、`Recipe`（域、名称、版本、参数名、步骤、来源运行 id）、`RecipeBook`（`save` 版本单调且旧版本保留；域 strict 归一：拒绝 scheme/路径/端口/查询串 `?`/通配符；`replay` 跨域→`Unauthorized`、缺失/多余/空白/重复参数→`InvalidPrecondition`、取最高版本）；不执行脚本、不落盘 | P1-08 | WP-4.02、WP-8.03 | 参考映射 DD-026/§8.6（非新增 FR） | DEC-06、DEC-11 | 内核开发 | 5–7 | `fixture_tests_passed` |

### 轨道 C — 负例目录、门禁与对齐评估

| ID | 名称 | 交付物 | 依赖 | 父WP | 需求/设计映射 | 阻断决策 | 责任角色 | 估算(人日) | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| P3-08 | SEC 负例目录 v1.2（P3 夹具覆盖映射） | `docs/design/SEC_Negative_Catalog_v1.2.md`：为 P3-01..07 七个夹具逐模块登记负例场景（共 50 场景 / 66 去重守卫，每模块≥5 条）、触发入口、期望错误/不变量、真实存在的守卫测试名、边界说明；`tests/scripts/validate_sec_catalog_v12.py` 只读校验守卫名存在、v1.0/v1.1 整文件 SHA-256 未改（既有 `document_id` 检查保留）、无验收类字样 | P3-01..07 | WP-7.03、WP-3.09 | RED-DD 全表参考、IF-009 | ADR-RED-004 | QA/安全 | 3–5 | `catalog_v1_2_fixture_only` |
| P3-09 | 红绿门禁扩展 11→15 项变异 | 扩展 `run_red_green_gate.py`：新增 4 条 P3 守卫变异（A2A 任务终态可被改写、交接后旧 epoch 仍可操作、上下文压缩丢弃 pinned、旧快照引用仍可解析），保持隔离 worktree、三分类与 infra 重试；重生成 `red_green_matrix.json`（15 条） | P3-02..05、P2-07-T1 | WP-7.01、WP-8.01 | 参考映射 DD-081、NFR-014 | — | 工具链/QA | 4–6 | `mutation_gate_15_of_15_passed` |
| P3-10 | 竞品能力对齐评估备忘录（ego lite 研究） | `docs/assessment/ego-lite-capability-alignment.md`：汇总 ego(lite) 公开优势功能（Space、Snapshot、ego-browser Skill、登录态继承、本地免费、人机交接、上下文管理；A2A 官方未实现、仅路线图 ACP 方向），逐项映射 P3 夹具与**未实现缺口**；明确非对等、非兼容、非验收，不引用厂商自报基准作为我方证据 | — | WP-8.03 | 参考映射 DD-008/§8.6（研究用途） | — | 架构/产品 | 1–2 | `dossier_ready_unsigned` |

## 4. 退出证据（DoD 的可复现命令）

| ID | 退出证据命令 | 预期结果 |
|---|---|---|
| P3-01..07 | `cargo test --workspace --all-targets && cargo clippy --workspace --all-targets -- -D warnings` | 全绿；每模块含模块文档声明（受控进程内夹具、非协议/浏览器/沙箱/存储/网络验收）、≥4 单测与 ≥7 集成红测；`fmt --check` rc=0 |
| P3-01..07（变异证伪） | 在各自 worktree 临时改坏一个守卫 → 对应集成红测失败（rc=101）→ 恢复源码 → rc=0 | 报告 red/green 两次 rc 与测试名；恢复后 `git diff` 仅预期改动 |
| P3-08 | `python3 tests/scripts/validate_sec_catalog_v12.py` | rc=0；`OK: SEC negative catalog v1.2 covers 7 P3 fixtures, ... all resolved`；负例自检改错守卫名 rc=1 后恢复 rc=0 |
| P3-09 | `python3 tests/scripts/run_red_green_gate.py` | rc=0；15/15 变异红→绿（旧 11 条逐字未改），每条红为 `test_failed`、绿为 `ok`；矩阵 `all_passed=true` |
| P3-10 | `python3 tests/scripts/validate_wbs_phase3.py` | rc=0；备忘录存在、标明未签署、未宣称对等/兼容 |
| 全部 | `bash tests/scripts/run_all.sh` 及 `python3 tests/scripts/release_gate.py` | run_all rc=0；release_gate 仍 rc=4（BLOCKED） |

## 5. 关键路径与并行建议

```text
第一波（7 个独立 worktree + 7 子代理并行）：
P3-01 ∥ P3-02 ∥ P3-03 ∥ P3-04 ∥ P3-05 ∥ P3-06 ∥ P3-07

第二波（依赖第一波合入，2 个独立 worktree + 2 子代理）：
P3-08（负例目录 v1.2） ∥ P3-09（红绿门禁 11→15）

主会话：P3-10 对齐备忘录 + 主 WBS/P1 状态校准 + 统一验证与证据归档
```

每个分支合并前由主会话在 worktree 内 `git rebase dev` 并复跑验证，再 `--no-ff` merge 回 `dev`；特性分支保留，临时 worktree 清理。真实实现禁令不因本批次任何交付而解除。

## 6. P3 阶段门槛（Gate）

| 门槛 | 名称 | 必备证据 | 当前判定 |
|---|---|---|---|
| G-P3-1 | A2A 参照语义夹具可复现 | P3-01..03 测试全绿 + 变异证伪记录 + 红绿矩阵对应守卫行 | 未达成（工作包交付不等于门槛达成） |
| G-P3-2 | 上下文管理与协作夹具可复现 | P3-04..07 测试全绿 + 变异证伪记录 | 未达成 |
| G-P3-3 | 负例与门禁齐备 | P3-08 目录校验 rc=0；P3-09 15/15 变异红→绿、矩阵无空守卫 | 未达成 |
| G-P3-4 | P3 出关评审 | G-P3-1..3 + 真实 Linux 沙箱证据 + ADR/DEC 与需求变更正式签署 | 未达成（`verified_execution.json` 缺失） |

**P3 不等于竞品对等或协议认证**：ego lite 的能力对齐只是研究参照，A2A 状态机只是协议语义参照；P3 不解除 `WBS_Phase1_v1.0.md` §8 的实现禁令。M1..M4 保持未达成。

## 6.1 集成记录（2026-12-19，P3 全部 10 个工作包）

> 两波并行：第一波 7 个独立 worktree + 7 个子代理（P3-01..07），第二波 2 个（P3-08/09，依赖第一波）；P3-10 研究备忘录由主会话在规划提交中一并落盘。每个分支先在自身 worktree 内 `git rebase dev`（全部无冲突），再由主会话在主工作区 `--no-ff` merge 并独立复跑；每 worktree 使用独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/<wp>`；临时 worktree 已清理，特性分支保留。证据见 `evidence/execution_2026-12-19_p3_parallel.md`。

| WP | 分支 | 交付 | 主会话独立复核 |
|---|---|---|---|
| P3-03 | `wp-p3-03-handoff` | `handoff.rs` + 6 单测 + 10 集成红测 | 合并 `7b13912`；`handoff_regressions` 10 passed |
| P3-07 | `wp-p3-07-experience` | `experience.rs` + 9 单测 + 10 集成红测 | 合并 `c096914`；`experience_regressions` 10 passed |
| P3-01 | `wp-p3-01-agentcard` | `agent_card.rs` + 9 单测 + 8 集成红测 | 合并 `7ca4ccf`；`agent_card_regressions` 8 passed |
| P3-04 | `wp-p3-04-contextbudget` | `context_budget.rs` + 14 单测 + 10 集成红测 | 合并 `1aff3af`；`context_budget_regressions` 10 passed |
| P3-05 | `wp-p3-05-obsref` | `observation_ref.rs` + 9 单测 + 10 集成红测 | 合并 `e0af7b8`；`observation_ref_regressions` 10 passed |
| P3-02 | `wp-p3-02-a2atask` | `a2a_task.rs` + 6 单测 + 8 集成红测 | 合并 `c726e36`；`a2a_task_regressions` 8 passed |
| P3-06 | `wp-p3-06-pageown` | `page_ownership.rs` + 17 单测 + 10 集成红测 | 合并 `6391f69`；`page_ownership_regressions` 10 passed |
| P3-08 | `wp-p3-08-seccatalog` | `SEC_Negative_Catalog_v1.2.md`（50 场景 / 66 守卫，v1.0/v1.1 整文件 SHA-256 校验未改）+ `validate_sec_catalog_v12.py` | 合并 `bc32f33`；校验器 rc=0；接入 `run_all.sh`（`ef8fef1`） |
| P3-09 | `wp-p3-09-gate15` | `run_red_green_gate.py` 11→15（新增 P3-02 终态逃逸、P3-03 旧 epoch、P3-04 压缩丢 pinned、P3-05 旧引用可解析）+ 重生成矩阵 | 合并 `fbbab51`；主工作区独立复跑 15/15 红→绿，rc=0，45 次尝试无重试 |
| P3-10 | （规划提交 `491673d`） | `docs/assessment/ego-lite-capability-alignment.md`（未签署研究稿） | `validate_wbs_phase3.py` rc=0 |

统一验证（独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/main`）：**376 passed / 0 failed**（180 单测 + 196 集成/红测；P3 新增 136 项 = 70 单测 + 66 集成红测），2 项 stress fixture 按设计 ignored；`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；traceability / WBS 主 / WBS P1 / WBS P2 / WBS P3 / supply chain / SEC catalog v1.1 / SEC catalog v1.2 共 8 个校验器 rc=0；`bash tests/scripts/run_all.sh` rc=0；`release_gate.py` 仍 rc=4（BLOCKED）。`test_registry.json` 56 项群组计划逐项保持 `未执行`。

**评审修订（2026-12-19）**：依据代码评审完成一致性修订，测试计数保持 376 passed / 0 failed / 2 ignored（180 单测 + 196 集成/红测；P3 新增 136 = 70 单测 + 66 集成红测）。修订内容：① `P3-01` `CardRegistry::find_by_skill` 排序明确为 `(name, version)` 字典序（非 SemVer 优先级）；② `P3-04` `compact()` 直接返回 `CompactionReport`（无 Result，infallible）；③ `P3-05` 方法名统一为 `advance_page_generation`；④ `P3-07` `experience.rs` 实为 **9 单测**（此前文档误写 10；P3 单测合计仍 70），`normalize_domain` 拒绝查询串 `?`；⑤ P3-01..07 七个模块文档均补全“controlled in-process fixture；非 protocol/browser/sandbox/storage/network acceptance”声明；⑥ `P3-08` SEC 负例目录 v1.2 更新为 **50 场景 / 66 去重守卫**（新增 P3-SEC-05-08 场景覆盖 `red_p3_05_pages_are_isolated`；observation_ref 模块 8 场景 / 10 守卫；`red_p3_07_duplicate_params_or_steps_rejected` 已重命名为 `red_p3_07_duplicate_params_and_blank_steps_rejected`），`validate_sec_catalog_v12.py` 对 `SEC_Negative_Catalog_v1.0.md` 与 `v1.1.md` 做整文件 SHA-256 校验（未改），并以完整语义短语校验诚实锚点；主工作区复跑输出 `OK: SEC negative catalog v1.2 covers 7 P3 fixtures, 50 scenarios, 66 distinct guard tests, all resolved`（rc=0）。主工作区独立复跑全量测试 rc=0、8 个校验器 rc=0；`release_gate.py` 仍 rc=4（BLOCKED），56 项群组计划保持未执行，ADR/DEC 与 LICENSE 决策未签署、门槛未达成结论不变。完整执行元数据（run_id、source SHA、环境 digest、退出码与原始日志）见 `evidence/execution_2026-12-19_p3_review_fix.md`。

**门槛结论**：G-P3-1..4 按索引规则全部维持未达成（`verified_execution.json` 缺失、ADR/DEC 与 LICENSE 决策未签署、无真实 Linux 沙箱）。P3 夹具仅为语义参照，不构成 A2A 协议一致性、浏览器兼容、竞品对等或安全验收；不解除真实 DOM/JS/网络/沙箱实现禁令。

## 7. 维护规则

- 任何 P3 WP 状态改为“完成”，必须同时提交可复现命令、真实退出码、代码 SHA，并同步 `wbs_phase3_index.json`、`test_registry.json` 与 README 双语。
- ADR/DEC 与许可证决策只能由人类签署变更；代理不代签、不改授权口径、不改 `LICENSE`/`Cargo.toml`。
- 禁止用 Fixture 通过替代 ST/SEC/WPT/PERF；禁止把 `not_available` 写成 `passed`；禁止宣称 A2A 协议一致性、浏览器兼容、竞品对等或安全验收。
- 需求 ID（FR/NFR/BR/IF）、设计控制 ID（DD/BD）、ADR/DEC ID 保持稳定；P3 只引用既有 ID 作参考映射，新增需求须委员会流程。
- 估算为人日区间，属排期假设，不得作为性能或成本承诺。
