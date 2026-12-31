---
document_id: ADR-DD-010
title: WPT/Playwright 支持分母 + benchmark 预注册
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-010 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`WPT/Playwright 支持分母 + benchmark 预注册`（详细设计 §13.2 表，第 1099 行；未签署冻结，核心验证列原文：**新版本补丁集与统计评审**）。
- **对接的上游章节与控制 ID**：
  - 详细设计 §10.2「已继承的客观门槛（不得修改）」首行：**WPT 固定子集（R1）：HTML/DOM/JS/Event 至少一组冻结候选；支持子集 ≥95%，完整候选分母/holdout 披露**。同表还有真实任务正确率 ≥98%、Playwright 子集「已支持 API」通过率 ≥98% 并披露覆盖范围等。
  - 详细设计 §10.2.1（基准分母与环境审计规则）：`WPT` 结果强制记录 `manifest_git_sha`、`candidate_suite_hash`、`supported_suite_hash`、`holdout_hash`、`harness_version`、`skip/xfail/unsupported`；分母显示**全候选集**与**已支持子集**两张表，后者即使 95% 通过也不能暗示覆盖 Web 全部能力。benchmark 预注册统计计划含 primary workload mix、`primary concurrency=16/32`、power/sample-size 或不确定性声明、CI 计算方法、停止规则；所有预设档位完整公开，不能事后挑最好档位修改目标（与 ADR-RED-006 强绑定）。
  - 详细设计 §12.4（冻结 `Cargo.lock`/`npm lock`、SBOM；**不允许测试跳过器把 WPT 失败隐藏**）与 §11.2 `WPT-BD-018`（固定 WPT + holdout 分母正常与异常分支，输出 `pass/fail/skip/unsupported` 明细）。
  - `DD-059`（WPT 冻结集与留出集：manifest commit/hash、candidate/pass/fail/skip/unsupported 独立列示，**留出集只在评估时开放**）、`DADV-19`（P1 安全门槛和兼容分母被选择性稀释：跳过复杂 WPT 后只在容易子集报告 95% 通过，父 DD `DD-053`/`DD-059`/`DD-080`，红测 `RED-DD-019`——每次 CI 报告固定总分母，任何 skip 不能计入 pass，变更必须 ADR）；`DADV-16`（资源成本统计漏算，`RED-DD-016`）。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研 WPT 清单/分母账本与预注册校验器 + 离线 WPT 子集目录** | 用纯 `std` 计算哈希（仓库已有纯 Rust `apps/aiweb-console/src/contract.rs` `sha256_hex` 或 `headless_png.rs` `sha256_hex_bytes` 可作实现参考，跨模块复用时需按依赖方向核对可见性）对 WPT manifest、候选子集文件与 holdout 文件计算哈希，生成不可变的分母清单 JSON；测试跳过器无权修改清单 | 无第三方依赖；分母哈希、holdout 隔离与「skip 不计 pass」可用简单确定性代码和变异测试强制；适合先在仓库治理层把规则钉死 | WPT 完整仓库体量巨大（数十万文件），下载/托管镜像需要外部网络与存储配额（当前环境外部下载受限，且 DEC-01「受控 fixtures + 授权站点」本身未冻结，需先冻结候选目录与版本哈希）；没有真实 JS/HTML5 完整引擎时，WPT 支持子集通过率离 ≥95% 很远——分母账本建好后**如实呈现的通过分数会很低**，这正是设计意图而非缺陷 |
| **B. 第三方 crate（官方 `wpt` 元数据工具链绑定 / `sha2` / 统计 crate）** | 借 wptserve / wpt 元数据解析或 Rust 统计 crate 跑 WPT 清单与置信区间 | 减少手写 manifest 解析与统计代码 | `validate_supply_chain.py` 拒绝非 5 包依赖；WPT 官方工具链本身是 Python 大型依赖集合，离线 vendor/镜像与安全审查成本远高于一个 Rust crate；统计 crate 不能替代预注册与委员会评审 |
| **C. 外部 Chromium sidecar 代跑 WPT 并作为 Native 分母** | 用外部 Chromium 跑 WPT 以「验证兼容性」 | Chromium 跑 WPT 通过率高 | 若把 Chromium 的 WPT 通过结果算作 `aiweb-native` 的兼容性分母，属于根本性证据造假（违反 DD §2 `DD-002` Native 与 Chromium Oracle 分离）；Chromium 只能作为 oracle 参考列，必须与 Native 结果分表呈现 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- **测试注册表追踪机制（已存在且状态诚实）**：`tests/results/test_registry.json` 包含 `WPT-BD-018`（`type: "WPT"`，标题「WPT 冻结集与留出集」，上游映射 DD-059），其当前 `status` 实测为 **`未执行`**；全表 56 项 `test_cases` 的 `status` **全部为 `未执行`**。`docs/WBS_v1.0.md` 也登记了 WPT 分域扩展与 WPT/DIFF 相关条目（未开始/未达标）。`validate_traceability.py` 与 `validate_wbs*.py` 离线校验追踪一致性。
- **哈希与变异红绿基建（真实可运行）**：仓库内有纯 Rust 实现的 SHA-256（变异项 `P8-01 sha256 replaced with fixed digest` 的守卫测试 `red_p8_01_sha256_known_vectors` 在 `tests/results/red_green_matrix.json` 中 `passed=true`，另有 `P9-01 snapshot digest verification disabled` / `red_p9_01_snapshot_verify_detects_tampering` 红绿通过），说明仓库具备不依赖第三方 crate 的内容哈希与防篡改测试技术基础（具体模块复用时仍需按依赖方向核对，不默认跨 crate 私用）。
- **能力 Manifest 诚实性机制**：`crates/aiweb-core/src/capabilities.rs` 规范能力表（`html5_parser`/`javascript_execution`/`web_agent_event_loop`/`css_layout_and_geometry` 均为 `Support::Unsupported`）与 `capability_manifest.rs`（`BehaviorLevel::Unsupported` / `PocFixtureOnly`，`oracle_test_id` 字段位，文件头声明 unsupported 显式失败、无静默回退 Chromium）以及池层 `caps.rs` `capabilities_document()`（含 `unsupported_tools` 与精确 `selector_subset` 字符串）已经建立了「先声明支持边界、未支持显式拒绝」的机制雏形。
- **Chromium Oracle 配置与分母意识**：`tests/playwright/playwright.config.ts` 配置把 JSON 报告写到仓库外的 `../results/chromium-oracle.json`（相对 `tests/playwright` 为 `tests/results/` 下目标产物路径，**当前工作区磁盘上未留存该产物文件**，由 `npm test` 在 Chromium 上运行时生成；`run_all.sh` 默认跳过该套件并标注 `NOT native compatibility`）；`evidence/chromium_oracle_bootstrap_2026-12-19.md` 如实记录 2 个 oracle 测试 2/2 通过且声明不证明 native 兼容。
- **性能门禁阻断**：`tests/scripts/run_native_perf_gate.sh` 输出 BLOCKED 并 `exit 4`，防止未经预注册/非劣性验证的性能声明出关。

### 3.2 明确差距
1. **无 WPT manifest、候选子集与 holdout 实体**：仓库内没有 WPT 仓库 checkout、冻结 manifest 文件、`candidate_suite_hash`/`supported_suite_hash`/`holdout_hash` 清单文件或 WPT harness 运行脚本；`Test_Design_UT_IT_ST_v1.0.md` 中 `WPT-BD-018` 状态为 **`待实现` / `未执行`**。上游 DEC-01（受控 fixtures + 授权站点，冻结证据「候选 WPT/任务目录与版本哈希」）与 DEC-12（兼容性分母，`未冻结`）均未冻结。
2. **无双分母报告 schema 与防稀释门禁**：当前没有任何 CI 脚本或校验器读取 `manifest_git_sha`/`candidate_suite_hash`/`holdout_hash` 并强制输出「全候选集」与「已支持子集」两张分母表；`test_registry.json` 的 `status` 字段是单一字符串（`未执行`），尚不能直接表达 `pass/fail/skip/xfail/unsupported` 五分类明细及「skip 绝不计入 pass」的自动判据。
3. **无「跳过器不得隐藏 WPT 失败」检查**：§12.4 明令禁止测试跳过器隐藏 WPT 失败，但现有 `validate_*.py` 不检查 WPT skip/xfail 配置，需要专门的清单 diff 与变更审计规则（修改 `supported_suite_hash` 或 skip 列表必须绑定 ADR 编号与签署状态）。
4. **Benchmark 预注册未与分母绑定冻结**：§10.2.1 要求的统计计划要素（power/sample-size、CI 计算方法、停止规则等）尚未以签署文件固化（同 ADR-RED-006 差距）；`RED-DD-019`（P1 分母稀释）与 `PERF-BD-015`/`RED-BD-031` 均未执行（`test_registry.json` 全 `未执行`）。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **冻结分母清单与哈希锚定（前置 DEC-01/DEC-12）**：
   - 先确定并冻结候选 WPT 目录/版本（上游 commit SHA 或下载归档 SHA-256），从中按预注册规则（不能只挑当前实现已通过的用例）抽取候选集 `candidate_suite`、显式声明的支持子集 `supported_suite` 以及**独立留出集 `holdout_suite`**；`holdout` 的测试内容哈希在开发期不开放给实现者调参（`DD-059`），仅由独立评估角色在冻结点运行。
   - 产出机器可读 `wpt_freeze_manifest.json`（含 `manifest_git_sha`、`candidate_suite_hash`、`supported_suite_hash`、`holdout_hash`、`harness_version` 与全部文件级哈希清单），计算 `candidate_suite_hash` 与磁盘文件重算值 100% 一致。
2. **五分类分母报告与防稀释 POC（对齐 `RED-DD-019`）**：
   - 每次评估输出两张表：全候选集（分母 = `|candidate_suite|`，恒为冻结值）与已支持子集（分母 = `|supported_suite|`，附 `supported/candidate` 占比），两表均独立列示 `pass`/`fail`/`skip`/`xfail`/`unsupported` 计数；`skip`、`xfail`、`unsupported` 一律**不计入 `pass` 分子**（支持子集通过率公式固定为 `pass / |supported_suite|` 或上游规定的支持子集通过口径，须在 ADR 中写死唯一公式）。
   - **量化判据（不可修改的上游目标 + 防稀释硬约束）**：上游要求「支持子集 ≥95%」——注意只有在 `|supported_suite| / |candidate_suite|` 覆盖比例达到预注册阈值（本 ADR 须建议具体比例并交委员会批准，例如 HTML/DOM/Event 冻结候选的核心文件覆盖规则，严禁事后改小 `supported_suite`）时才允许宣称达成；未达预注册覆盖比例时，只能报「窄子集通过率」而不得写「WPT ≥95% 通过」。篡改任何 `skip` 使通过率提升或把 `skip` 计入 `pass` 的红测必须 100% 失败（红 `rc != 0`）。每次 CI 校验冻结 manifest 哈希，任何分母/`supported_suite` 变更未附**已签署** ADR 审批则校验退出码非零。
3. **Native 实跑与 Oracle 分表对照**：WPT 用例必须在 `aiweb-native` 真实引擎进程（Linux 沙箱内）上执行；涉及 `javascript_execution`/`web_agent_event_loop` 的用例当前在 Native 上为 `Unsupported`，必须如实计入 `unsupported`（不得交给 Chromium 跑出 pass 后填进 Native 的 pass 列）；Chromium oracle 结果单列 `backend: chromium-oracle`。验收证据须带 `code_sha`、镜像 digest、环境信息与原始结果文件哈希，并关联 `WPT-BD-018`。
4. **Benchmark 预注册统计评审闭环**：与 ADR-RED-006 联合提交一份预注册统计附件，写明 primary workload mix、`primary concurrency=16/32`、power 或不确定性声明（给出具体数值与推导方法，非「待定」）、95% CI 算法（含小样本方法选择依据）、提前停止规则与多档位完整披露承诺；补丁集（新版本 WPT patchset 或 Chromium/Playwright 版本升级）触发重新预注册评审流程。`run_native_perf_gate.sh` 与 `release_gate.py` 在全部证据真实签署前保持原阻断状态。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：发现分母哈希不匹配、`holdout` 在开发期泄漏、或 `skip`/`unsupported` 被计入 `pass` 时，整次兼容性/性能报告作废并标记 `invalid_denominator`，门禁 fail-closed；在 WPT 引擎子集与 holdout 未冻结前，禁止在 README、capabilities 描述或发布说明中写任何「WPT 通过率 ≥95%」表述。
- **未决风险**：WPT 离线镜像获取与存储空间/外部下载授权（§12.4 供应链审查同样适用于 WPT harness 自身的 Python/JS 依赖——WPT harness `wptserve` 不是纯 Rust，若运行官方 harness 需单独评估 harness 供应链与执行环境）；当前 Native 无 JS 导致 WPT 分母中 JS/DOM/Event 大类大量 `unsupported`，需要委员会理性接受长程差距而非行政调分母。
- **委员会处置选项**（三选一）：
  1. **冻结**：须候选/支持/holdout 分母哈希已产出、预注册统计方案定稿且红绿通过；当前不具备。
  2. **退回补证**：若分母公式、`supported` 覆盖比例阈值或预注册统计参数需调整，退回补证。
  3. **维持未冻结（基于当前证据的建议项）**：保持 DEC-01/DEC-12 未冻结与 `WPT-BD-018` `未执行`，仅推进分母账本工具与离线清单规范的设计。

## 6. 风险影响评估（六维）
- **兼容性**：本 ADR 是防止兼容性数字被「自我定义分母」美化的核心防线；双分母表让窄子集 100% 与全候选 5% 同时可见。
- **安全性**：防止跳过器把安全隔离类 WPT 失败隐藏（§12.4）；但 WPT 通过本身不等于 OS 沙箱安全 Gate 通过（§11.3）。
- **资源效率**：全量 WPT 运行耗时巨大，分片与并行资源预算需纳入基准成本，不能靠超时过短把慢测试批量刷成 timeout/skip。
- **Playwright Bridge**：Playwright 子集分母同样适用「已支持 API 通过率 ≥98% + 披露覆盖范围」双指标（§10.2），与 ADR-RED-005 共享分母纪律。
- **测试覆盖**：现有 `test_registry.json` 与变异矩阵提供了状态追踪与哈希红绿样板，但没有任何 WPT 测试或分母校验器实跑。
- **Agent 信任边界**：`capabilities`/`capabilities_document` 的声明必须与实际分母一致；Agent 读到 `unsupported` 时不能从其它后端借结果冒充 Native 能力。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC/§10.2 门槛、不修改 `test_registry.json`、性能门禁或任何校验器，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。分母阈值、预注册参数与 ADR 冻结均须人类架构委员会签署批准。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成 WPT 兼容率、Playwright 通过率或性能达标证明。
