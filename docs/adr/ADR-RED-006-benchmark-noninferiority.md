---
document_id: ADR-RED-006
title: A–E 基准/视觉容差/非劣性界限/硬件/统计功效
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-RED-006 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`A–E 基准/视觉容差/非劣性界限/硬件/统计功效`（详细设计 §13、基本设计 §21，状态**未冻结**；基本设计 §21 归属「R3 性能 Gate」）。
- **上游必要证据/冻结标准**：`POC+可复现红绿测试+ADR审批`。
- **对接的上游章节与决策项**：
  - 上游 DEC-07（硬件/基准集，`未冻结`；冻结证据「硬件规格+任务哈希+随机化顺序」）与 DEC-12（兼容性分母，`未冻结`；冻结证据「WPT manifest hash 与报告」，与 ADR-DD-010 交叉）。
  - 详细设计 §10.1（`ResourceBudget` 区分 estimate/reservation 与 OS enforced limit；成本须包含 `aiwebd`、沙箱、broker、sidecar 全链路 CPU/RSS）、§10.2（不可降低的客观门槛表：真实任务正确率 ≥98% 且 skip/timeout 算失败、语义查询延迟 P95 ≤500ms、8/16/32 并发 ×60min 非预期 runtime 崩溃 0、Native 有效吞吐相对等价 Chromium **≥1.20×**（16 或 32 并发至少一档）、CPU·s/有效任务或峰值 RSS 至少改善 **≥15%** 且另一项恶化 **≤10%**、随机化 A/B **≥5 轮**、95% CI）、§10.2.1（基准分母与环境审计规则）、§10.3（A–E 任务集 A 静态提取 / B SPA / C 登录表单 / D 截图 / E 同页竞争，F/G 为安全负例；并发 `1/8/16/32/64`，主要判定 16/32；非劣性绝对阈值、统计功效与 screenshot 容差由 `ADR-RED-006/DEC-07/12` 预注册，签署前仅提供探索性结果，不能发布性能达标声明）。
  - `DD-079`（行为配对非劣性与性能主张门槛）、`DADV-16`（资源成本统计漏算控制面与并行公共服务，`RED-DD-016`）；`RED-BD-031`（Native 98% 通过 vs Chromium 100% + Native 1.2x 吞吐时非劣性 Gate 必须拒绝等价吞吐结论）、`PERF-BD-015`（A–E 同任务吞吐 A/B）、`RED-BD-034`（RSS/PSS 分列）。
  - 基本设计 AC-03（上游非劣性/吞吐优越性验收上下文）：本 ADR 冻结的是预注册参数与统计方案，本身不授予 AC-03 达成。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研基准 harness + 显式预注册参数** | 用纯 Rust（`std::time::Instant`、`/proc` cgroup/RSS 读取或外部只读探针）在独立实验目录实现任务运行器、随机区组顺序生成与配对统计（95% CI）；任务集 A–G 固化为本地离线 fixture + 哈希清单 | 零 crate 供应链扩张；统计方法与阈值完全透明可控；不依赖外部性能框架 | 自研统计功效/power 计算容易出错（样本量与方差估计需交叉核对）；若 A/B 双方任务能力不对等（自研无 JS，B/C 类 SPA/登录任务无法跑），非劣性比较会结构性偏袒纯静态场景；基准运行必须与外部 Chromium 在同等硬件/安全策略下并行计时，宿主隔离要求高 |
| **B. 第三方统计/基准 crate（如 `criterion` 等）** | 用现成基准 crate 管理迭代与置信区间 | 减少手写计时统计代码 | 撞 `validate_supply_chain.py` 零依赖红线；通用微基准框架不解决「浏览器配对非劣性 + 任务成功率门槛 + 资源分摊」问题，仍需自研外层 runner |
| **C. 外部 Chromium sidecar 作为 A/B 的 Oracle 基线（非替代 Native）** | 用官方 Playwright + 锁定版本 Chromium 作为 B 组对照，仅用于 A/B 测量 | 上游 §10.3 本来就要求与等价 Chromium 对照，属于合规且必需的 oracle 角色 | 必须严格区分 `chromium-oracle` 与 `aiweb-native`；Chromium 与 Native 的安全策略、JS 开关、GPU/光栅化差异若处理不当会造成「为了赢而削弱对手」偏差（§10.2.1 明确禁止限制 Chromium 资源或为 Native 去掉 renderer GPU 制造优势）；需要专用 Linux 基准机避免噪声 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- **性能门禁显式阻断**：`tests/scripts/run_native_perf_gate.sh` 仅两行有效逻辑——打印 `BLOCKED: Native Web execution correctness/security equivalence is unverified. No Chromium superiority claim is permitted.` 并 `exit 4`；`run_native_security_gate.sh` 同样声明 `BLOCKED` 并调用 `release_gate.py`。
- **纯 `std` 浏览器/池测量基底（仅功能与并发测试，非性能基准报告）**：`crates/aiweb-core/src/browser.rs`（纯 `std` block/inline 子集布局 + 软件光栅化）与 `apps/aiweb-console/src/headless_pool/`（会话级并行，默认上限 `MAX_SESSIONS=64`、`MAX_TABS_PER_SESSION=16`）已在 P13–P16 落地；`crates/aiweb-core/src/scheduler.rs`（有界队列 + `Budget{cpu_units, memory_units}` 扣减）与 `fair_queue.rs`（`WeightedFairQueue` 租户配额轮转）存在，但 `fair_queue.rs` 文件头明示是**未接入 scheduler 的单线程语义模型**，且声明不构成 AC-03/NFR-020 性能或公平性基准结论。
- **资源口径 Fixture**：`crates/aiweb-core/src/resource_limits.rs` 区分 `rss_bytes`/`pss_bytes`/`cgroup_current_bytes` 三口径并要求三者一致否则保守拒绝；`resource_limits_regressions.rs` 含 `red_p4_04_divergent_memory_signals_rejected` 等测试，对应变异 `P4-04 divergent memory signals admitted by admit` 在 `red_green_matrix.json` 中 `passed=true`（Fixture 决策层证据，非 OS 测量）。
- **Chromium oracle 仅 2 个功能测试**：`evidence/chromium_oracle_bootstrap_2026-12-19.md` 记录 2 个表单/locator 测试通过，不含任何性能计时、视觉 diff 或吞吐数据；`tests/playwright/playwright.config.ts` 无 benchmark 项目。

### 3.2 明确差距
1. **无预注册参数文件**：非劣性绝对阈值（正确率差值上限、各任务类别允许差距）、screenshot 像素/感知容差（如阈值与遮罩规则）、power（统计功效）与最小样本量 n 均未由 ADR 预注册冻结。在签署前即便做实验也只能标为探索性结果（§10.3 第 6 条）。
2. **无 A–G 基准任务集与任务哈希清单**：A（静态提取）、B（SPA）、C（登录表单）、D（截图）、E（同页竞争）任务集未固化为带版本哈希的基准目录；尤其 B（SPA）依赖 JS、C（登录表单）依赖可写表单/凭证流，在当前 `javascript_supported=false`、`browser_fill` unsupported 下 **Native 侧无法与 Chromium 等价执行**——这是比跑分代码更根本的前置缺口。
3. **无吞吐/资源全链路实测**：无 `good_tasks/s`、P50/P95 延迟、CPU·s、进程树 RSS sum/PSS/cgroup `memory.current` 的 ≥5 轮随机区组原始数据；池 `COMMAND_TIMEOUT_SECS=30` 常量存在但无统一执行超时强制（`Post_P16_Development_Plan_v1.0.md` §3.1 已指出）。
4. **门禁与用例状态**：`PERF-BD-015`、`PERF-BD-016`、`RED-BD-031`、`RED-BD-034` 在 `docs/design/Test_Design_UT_IT_ST_v1.0.md` 中均为 `待实现` / `未执行`；`test_registry.json` 56 项全 `未执行`；`release_gate.py` 当前 `rc=4`。`Post_P16_Development_Plan_v1.0.md` 明确定位 A–E 基准与 A/B 预注册工作项为「未开始（门禁禁止提前宣称）」。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **预注册计划文档（冻结对象本身）**：在 ADR 正文中写死并由委员会批准以下数值与规则（不得只写「待定」）：
   - 硬件/OS/内核/CPU 隔离与频率策略、浏览器构建版本（Native commit SHA 与 Chromium 版本如 141.0.7390.37 或委员会重钉版本）、Playwright 版本、字体/viewport/`deviceScale`、网络镜像/回环拓扑与重试/超时；
   - primary workload mix、主判定并发档 `16/32`（辅助档 `1/8/64` 全部报告）、随机区组轮数 **≥5**、95% CI 计算方法、power/样本量声明与提前停止规则；
   - 非劣性绝对界限（例如配对成功率差值下界、视觉 diff 允许比例）与 screenshot 容差（像素差阈值、抗锯齿/字体差异掩码规则）——具体数值须委员会批准，未批准前不得写「已满足」。
2. **A–G 任务集与哈希冻结**：每个任务固化输入 URL/fixture 包、期望语义结果/selector 断言、超时与跳过判定（skip/timeout 一律算失败），生成 `task_suite_hash`；B/C 任务若在 Native 上因无 JS/表单模型而失败，必须如实计入失败分母，**不得移出任务集制造等价性**（否则触发 `RED-BD-031` 拒绝规则）。
3. **非劣性 Gate 实跑判据**（上游 §10.2/§10.3 硬数值原样对齐）：
   - 先审行为正确性与非劣性：真实任务正确率 **≥98%**；当 Native 正确率低于阈值（如 98% vs 100%）时，即使测出 ≥1.20× 吞吐也**必须判非劣性失败**（对应 `RED-BD-031` 红测场景）；
   - 非劣性全部通过后，才比较 16 或 32 并发档 `good_tasks/s` **≥1.20×** Chromium；资源效率 CPU·s/有效任务或峰值 RSS 改善 **≥15%** 且另一项恶化 **≤10%**；
   - 稳定性 8/16/32 并发 ×60min 非预期 runtime 崩溃 **0**；语义查询延迟 P95 **≤500ms**（网络除外，队列与执行分列）；
   - 成本口径必须包含 control/sandbox/broker/SDK/监控全链路（`DADV-16`），共享服务既报总成本也报分摊模型；RSS/PSS/cgroup memory 分列，整机占用另报。
4. **红绿可复现证据**：为「正确率不达标时吞吐再快也判失败」「控制面成本被剔除」「挑选单一优势并发档隐藏其余档」编写自动红测（红 `rc != 0` → 绿 `rc = 0`），归档原始逐轮 CSV/JSON、环境 digest、任务哈希与 commit SHA；满足条件后才可申请解除 `run_native_perf_gate.sh` 的 BLOCKED（脚本修改另走独立变更，本草案不动它）。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：非劣性任一预设 Gate 未过、或实验环境/版本/任务哈希与预注册不符时，自动回退为「无性能结论」，只保留探索性标注；绝不通过删失败任务、调低并发到有利档位、关掉 Chromium 功能或换更弱对手来挽救吞吐声明；`run_native_perf_gate.sh` 保持 `rc=4`。
- **未决风险**：纯 `std` 子集与 Chromium 能力不对称导致 R3 吞吐对比在长程内不具同等任务条件；自研 block/inline 布局与软件光栅化截图和 Chromium 像素差天然巨大，视觉容差若定得过宽会失真、过严则 D 类任务无法非劣；基准硬件获取与 Linux 环境依赖。
- **委员会处置选项**（三选一）：
  1. **冻结**：须先批准完整预注册参数并通过 POC 验证统计与红测逻辑；当前不具备。
  2. **退回补证**：若视觉容差、非劣性界限或 power 计算需要修改，退回补证。
  3. **维持未冻结（基于当前证据的建议项）**：维持 DEC-07/DEC-12 未冻结与性能门禁 BLOCKED，禁止一切 Native 优于/等价 Chromium 的对外声明。

## 6. 风险影响评估（六维）
- **兼容性**：非劣性要求 Native 在相同任务上行为/视觉达标，不能靠降低正确性换速度。
- **安全性**：A/B 对照必须保持同等安全策略与隔离政策；不能为 Native 关掉安全检查再比吞吐。
- **资源效率**：本 ADR 直接约束资源计量诚实性（全链路 CPU/RSS、三内存口径分列）。
- **Playwright Bridge**：B–E 任务依赖 Bridge API 行为，若 Bridge 只支持静态 DOM，A–E 分母与权重必须如实披露其局限。
- **测试覆盖**：当前只有性能相关的 Fixture 资源准入测试（`resource_limits`）与公平队列模型测试，无任何端到端性能 Gate 实跑数据。
- **Agent 信任边界**：性能报告与吞吐数字属对外声明，未预注册/未签署前只能标探索性，Agent 与控制面 capabilities 不得据探索数据声称性能优势。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC-03/NFR 门槛、不修改 `run_native_perf_gate.sh` 或任何校验器，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。预注册数值与 ADR 冻结须由人类架构委员会签署批准。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成性能达标、非劣性通过或浏览器兼容证明。
