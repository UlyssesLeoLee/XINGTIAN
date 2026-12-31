---
document_id: ADR-RED-005
title: Playwright 具体版本、API 子集、actionability 验收矩阵
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-RED-005 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`Playwright 具体版本、API 子集、actionability 验收矩阵`（详细设计 §13、基本设计 §21，状态**未冻结**；基本设计 §21 归属「R2 Bridge」）。
- **上游必要证据/冻结标准**：`POC+可复现红绿测试+ADR审批`。
- **对接的上游章节与决策项**：
  - 上游 DEC-06（Playwright 接入，`原则锁定，版本待定`；冻结证据「API 支持矩阵/版本锁定」）与 DEC-11（Playwright 验收分层，`原则锁定，版本待定`；冻结证据「支持清单/原版脚本兼容比例」）。
  - 详细设计 §9.1–9.3：三层严格分级——**L1/P1** `@aiweb/playwright-fixture` 显式导入测试运行器（调用 Native API、复用 Playwright Test 组织/断言，**不是官方 BrowserType 替身**）；**L2/P2** `aiwebPage` 有限 TS API（`goto`/`locator`/`getByRole`/`click`/`fill`/`waitFor`/`screenshot` 等，仅 Manifest `supported` 项暴露正常行为）；**L3/P3** 官方 `BrowserType`/`Page` 驱动、CDP、WebDriver BiDi 为 Research（当前 `unsupported`）。`networkidle` 不作为默认完成判定；`click` actionability 为 `unique + visible + stable + receivesEvents + enabled + notInert`，`fill` 为 `visible + enabled + editable + notInert`，且必须在 owning Web Agent 提交点重检，缺必要 Style/Layout 能力返回 `UNSUPPORTED_FEATURE` 而非虚假成功。
  - 详细设计 §10.2 客观门槛：Playwright 子集「**已支持 API** 单项用例通过率 ≥98% 并披露覆盖范围」；§14 `DD-019`/`DD-020`/`DD-026`/`DD-069`；§17.2 `DADV-07`（P0 Playwright 风格 Locator 伪兼容，`RED-DD-007`）。
  - 基本设计 §18 `ADV-03`（Locator 与 CAS 快照引用混淆，跨 ADR-RED-002）。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研有限 L1/L2 子集 + 外部 TS fixture 客户端（当前主路线）** | 继续深化 Rust 池 API（`headless_pool`）、REST 与 MCP；L1/L2 TS 包仅封装有限 API，调用自研引擎 HTTP/进程内接口 | 不冒充官方 `BrowserType`；对无 JS 的纯 `std` 子集诚实标注 `UNSUPPORTED_FEATURE`；主 crate 保持零第三方 Rust 依赖 | TS/npm 侧若引入 `@playwright/test` runner 依赖，需要 npm lock、SBOM 与漏洞审查（详细设计 §12.4 要求冻结 `Cargo.lock`/`npm lock` 与 SBOM）；无 JS/完整 CSS 布局时 `getByRole`/`fill`/`networkidle` 大量项只能标 `unsupported`，已支持子集通过率即使 ≥98% 也覆盖面窄；L3 原版 Playwright 脚本无法直接运行 |
| **B. 第三方 Rust/Node 桥接 crate（如 Chromiumoxide / Playwright 协议绑定）** | 在交付外目录用第三方 CDP/Playwright 客户端 crate 驱动引擎或外部浏览器 | 减少手写协议编解码工作量 | 撞 `validate_supply_chain.py` 5 包零 `source` 规则；协议绑定本身仍要求目标讲 CDP，而自研引擎不是 Chromium（§9.1 明示模拟少量 CDP 命令不构成 drop-in 认证） |
| **C. 外部 Chromium sidecar 直接承载官方 Playwright** | 让官方 Playwright driver 直接连外部 Chromium 实例，获得原版兼容 | 原版脚本兼容比例最高、actionability 开箱即用 | 测的是 Chromium 而非自研内核；若计入 Native 分母即伪造兼容性（违反 DD §2 `engine_id=aiweb-native` 与 §9.1）；`platform-sandbox-assessment.md` 禁止安全失败时静默回退 Chromium；sidecar 进程/沙箱/CDP 端口治理与版本锁定成本高 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- **Chromium Oracle（仅对照，非 Native 实现）**：`tests/playwright/package.json` 固定 `devDependencies` 中 `"@playwright/test": "1.56.1"`（另有 `typescript ^5.9.3` 范围声明），`tests/playwright/package-lock.json` 与 `playwright.config.ts`（`browserName: 'chromium', headless: true`，输出 JSON 到 `../results/chromium-oracle.json`）已存在。`evidence/chromium_oracle_bootstrap_2026-12-19.md` 记录 Windows 主机上 `installed_and_ran`：Chromium `141.0.7390.37`（playwright build v1194）下载成功，2 个测试 2/2 通过；spec `tests/playwright/specs/chromium-oracle.spec.ts` 首行声明 `Oracle ONLY. This suite does not run aiweb-native and cannot prove native browser compatibility.`，两个用例分别验证 `getByLabel`/`getByRole` 表单交互与「fill 改 `inputValue()` 而不改 HTML `value` 属性」。`run_all.sh` 默认 `RUN_BROWSER_ORACLE:-0` 跳过该套件，并打印 `Chromium oracle skipped... NOT native compatibility`。
- **自研 Native 控制面接口（非 Playwright TS fixture）**：
  - REST/headless pool：`apps/aiweb-console/src/headless_pool/caps.rs` 定义 `CANONICAL_OPS`（28 项，含 `navigate`/`snapshot`/`click`/`find_elements`/`element_info`/`screenshot`/`scroll`/`wait`/`batch` 等）；`selector_subset` 明示为 `tag, *, #id, .class, [attr], [attr='v'], compound, descendant ' ', child '>', comma groups`，不支持伪类显式拒绝；`unsupported_tools` 含 `browser_evaluate`（无 JS）、`browser_fill`/`browser_type`（基线无可写 DOM 值模型）；`capabilities_document()` 明示 `javascript_supported=false`、`https_tls_supported=false`、`chromium_compatible=false`。
  - Locator Fixture：`crates/aiweb-core/src/locator.rs`（`role`/`name`/`node_id` 精确匹配 + 唯一性检查，无 CSS 引擎接入），`caps.rs` 元素引用格式 `e<generation>-<node_id>` 与 `@N` 代际检查快照引用。`locator_regressions.rs` 与 `red_regressions.rs::red_dd_007_dynamic_locator_replacement_and_uniqueness` 覆盖唯一性与陈旧引用拒绝。
  - WebDriver 子集（注意是 W3C WebDriver 而非 Playwright）：`apps/aiweb-console/src/webdriver_compat.rs` 提供 W3C WebDriver REST 子集，JS 端点 `/execute/sync`、`/execute/async` 与表单 `/element/{id}/value` 明确返回 `unsupported operation`（测试见 `apps/aiweb-console/tests/p15_webdriver_tests.rs`）。MCP 工具目录见 `mcp_catalog.rs`（`apps/aiweb-console/tests/p15_mcp_tests.rs`）。
- `crates/aiweb-core/src/capabilities.rs` 中 `native_playwright_driver` 为 `Support::Unsupported`；`docs/WBS_v1.0.md` 亦如实记录 Playwright TS bridge 未开始（仅 Chromium Oracle 参考运行 2/2）。

### 3.2 明确差距
1. **未锁定「支持哪一版本的哪一 API 子集」为决策**：仓库虽在 oracle devDependency 中钉了 `@playwright/test 1.56.1`，但这只是 Chromium oracle 测试工具的版本，**不等于** `ADR-RED-005` 批准了 Native Bridge 的版本承诺；上游 §9.3 要求 actionability 检查项「按冻结版本对照」尚未由 ADR 冻结。
2. **无 `@aiweb/playwright-fixture` TS 包、无 `AIWebPage` TS SDK 实现**：§9.2 的 TypeScript 接口（`PageHandle`/`LocatorSpec`/`AIWebPage`/`AIWebLocator`）上游与仓库均标注为设计原型，未发布 npm 包、无 TS bridge 源码或契约测试。
3. **Actionability 关键项缺失**：`unique` 有 Fixture 与 CSS 选择器子集匹配；但 `visible`/`stable`/`receivesEvents`（hit-test 遮挡）/`enabled`/`editable`/`notInert` 未形成真实布局+渲染机会下的 Playwright 语义闭环——`layout.rs` 有 block/inline 子集 hit_test 与 `display:none` 跳过（变异项 `P13-04 layout display none subtree not skipped`），但没有 JS/rAF 驱动的帧稳定性判定与 `inert`/ARIA 完整语义，也无 `toBeVisible()` 真实布局轮询断言库。
4. **Navigation 生命周期**：`goto(waitUntil='commit'|'domcontentloaded'|'load')` 的独立状态机与子资源参与规则未冻结（关联 `ADR-DD-005` 与 `DADV-18`），当前 `wait` op 与 `navigate` 不具备与 Playwright 官方对照证明的 `load` 触发时机。
5. **验收分母未实测**：上游 §10.2 的「已支持 API 单项用例通过率 ≥98% 并披露覆盖范围」尚无 Frozen Playwright fixture 套件实测报告；`RED-DD-007` 虽映射到 `red_regressions.rs` Fixture 断言，状态列仍为 `未执行`。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **版本与 API 清单冻结包**：明确锁定对标 `@playwright/test` 版本（候选 1.56.1 或委员会选定版本，锁定后连 `package-lock.json` 完整性哈希一起归档），产出逐 API 三档矩阵（`supported` / `partial`（列出精确限制）/ `unsupported`），覆盖 `goto`/`locator`/`getByRole`/`getByLabel`/`click`/`fill`/`textContent`/`screenshot`/`waitFor`/`toBeVisible` 等；未列项默认 `unsupported`。
2. **Frozen Playwright fixtures 验收（对齐 DEC-02-03 POC 红绿纪律与 §9.4 测试隔离）**：
   - 建立版本哈希固定的离线 fixture HTML 集与测试服务器（`TestRunPlan` 带 `test_run_id`/`shard_id`/`test_id`/`namespace_ref`，命名空间须由可验证租约创建而非仅随机字符串，§9.4）；测试套件与 Native 运行环境 commit SHA 绑定。
   - **量化判据**：所有标为 `supported` 的 API 用例通过率 **≥98%**（上游 §10.2 不可修改），`skip`/超时不得悄悄计入 pass（关联 `DADV-19`/`RED-DD-019` 分母纪律）；每个 `unsupported` API 调用 100% 返回结构化 `UNSUPPORTED_FEATURE`（或支持矩阵规定的明确错误），伪装成功次数 = 0；每个标为 `supported` 的 API 至少有 1 组对照 fixture 用例。
3. **Actionability 差分红测**：
   - 构造隐藏按钮、遮挡 overlay、动画中按钮（不稳定）、`disabled`/`readonly`/`inert`、多匹配节点、重渲染替换等用例，与冻结版本官方 Playwright 在 Chromium 上的行为逐项对照（oracle 运行结果标注 `chromium-oracle`，Native 结果标注 `aiweb-native`，分开统计）。
   - **量化判据**：已声明 `supported` 的 actionability 场景中，错误元素被点击次数 = 0，`dispatch_started=false` 外的重定位次数 = 0，永久挂起（超 deadline 不返回）次数 = 0；`DADV-07`/`RED-DD-007` 在 Linux 沙箱环境先红后绿并带齐 DD §17.3 证据字段。
4. **类型/包与供应链证据**：若交付 TS 包或修改 npm 依赖，提供 `package-lock.json` 冻结记录、npm 依赖 SBOM、许可证清单与离线可复现安装证明（§12.4）；Rust 侧若新增任何 crate 必须先获 owner 签署的供应链解锁决议。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：某 actionability 前置条件依赖的能力（如 `inert`、hit-test 或 rAF 稳定）在运行时缺失，返回 `UNSUPPORTED_FEATURE` 而非降级为 DOM 存在检查；原版 Playwright `BrowserType`/`CDP` 层保持 `unsupported`，绝不将 `aiweb-native` 操作静默转发给 Chromium 后标为 Native 通过。
- **未决风险**：L1/L2 自定义 TS fixture 与「用户期待原版 Playwright 脚本直接跑」之间存在认知落差（上游 `DADV-07` 核心）；无 JS 导致 `getByRole`/`fill` 等高价值 API 短期内只能留在 `unsupported`，支持面很窄；TS 工具链离线 vendor 成本。
- **委员会处置选项**（三选一）：
  1. **冻结**：需 Frozen Playwright fixtures 通过率与红绿证据达标并签署，当前不具备。
  2. **退回补证**：若支持矩阵草稿需要扩充或收紧，退回补证。
  3. **维持未冻结（基于当前证据的建议项）**：维持 `native_playwright_driver = Unsupported` 与 DEC-06/11 `版本待定`，仅继续完善 Rust 侧接口与诚实能力声明。

## 6. 风险影响评估（六维）
- **兼容性**：明确拒绝 drop-in 宣传可避免「伪兼容」；但 L1/L2 子集与原版 Playwright 生态脚本之间不兼容，需文档强提示。
- **安全性**：actionability 检查可减少误点危险控件；但 `untrusted_web_content` 与点击副作用仍依赖未完成的网络 Broker（ADR-RED-003），本矩阵不构成安全边界。
- **资源效率**：自动等待轮询间隔与 deadline 开销需有界实测；当前池 `MAX_SESSIONS=64`、`MAX_TABS_PER_SESSION=16` 下的高并发轮询成本无数据。
- **Playwright Bridge**：本 ADR 即 Bridge 本体决策；当前证据仅为 Rust 内部池/REST/WebDriver 与 Chromium oracle 对照基线。
- **测试覆盖**：有 `locator`/`webdriver`/`mcp` Rust 测试与 2 个 Chromium oracle 测试；无 TS bridge 测试、无 Frozen Playwright fixtures 通过率报告。
- **Agent 信任边界**：桥接 API 不得把网页内可点击文本直接转成高危授权动作；网页自报 `visible`/`role` 不可信，须由引擎布局/AX 投影给出。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC（含 §10.2 通过率）门槛、不修改任何测试/SEC/Cargo 文件，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。Playwright 版本与子集冻结须人类架构委员会签署决定。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、Playwright 兼容、安全验收或生产可用证明。
