---
document_id: ADR-DD-005
title: Accessible Name/Actionability/Navigation 生命周期支持矩阵
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
upstream:
  - AIPWE-DD-001 v1.1
  - AIPWE-BD-001 v1.1
---

# ADR-DD-005 证据包草案（未签署）

## 1. 议题背景与上游目标
- **上游正式议题**：`Accessible Name/Actionability/Navigation 生命周期支持矩阵`（详细设计 §13.2 表，第 1094 行；未签署冻结，核心验证列原文：**Frozen Playwright fixtures**）。
- **对接的上游章节与控制 ID**：
  - 详细设计 §5.7（语义投影接口 `semantic_v1`）：`coverage` 含 `dom_text`/`role`/`accessible_name`/`geometry_if_requested`；`accessible_name` 正确性须用 **ARIA/WPT fixture** 校验；`visible` 只在要求布局且计算完成时有意义，**不能默认用 DOM 是否存在填 `true`**；投影内容均为 `untrusted_web_content`。
  - 详细设计 §9.2.1（Playwright 兼容声明与正确性表）：`getByRole` 依赖真实 accessibility role 与 accessible name 计算（ARIA label/labelledby、hidden、inert、Shadow DOM 边界与 iframe context 须逐项列出支持等级，**不能用 `textContent` 临时拼出误导结果**）；`goto(waitUntil=commit|domcontentloaded|load)` 每项定义独立 Navigation 状态机，加载错误、重定向与 Document 换代有固定触发顺序，`networkidle` 不作默认/伪替代；`locator.click` 自动等待 `unique + visible + stable + receivesEvents + enabled + notInert`，`fill` 需 `visible + enabled + editable + notInert`，在 owning 页面事件循环提交点重检，缺必要 Style/Layout 能力返回 `UNSUPPORTED_FEATURE`。
  - 详细设计 §9.3（Actionability 与等待算法：记录 `locator_retries`、`actionability_reason`、`dispatch_started`，只有后者为 false 才允许重定位/重试；`toBeVisible()` 按 deadline 轮询真实布局）。
  - 对抗项：`DADV-07`（P0 Playwright 风格 Locator 伪兼容，`DD-020`/`DD-026`/`DD-069`，`RED-DD-007`）、`DADV-17`（P1 按需绘制时帧推进与可操作性等待死锁——Headless 无 paint tick 导致 `locator.stable()`/rAF 永不兑现，`DD-003`/`DD-018`/`DD-069`，`RED-DD-017`）、`DADV-18`（P1 `goto(waitUntil=load)` 在子资源未加载时提前 resolve，`DD-015`/`DD-026`/`DD-063`，`RED-DD-018`）。

## 2. 候选技术方案对照

| 路线 | 方案要点 | 利 | 弊 / 供应链与沙箱代价 |
|---|---|---|---|
| **A. 纯 `std` 自研受限 AX 投影 + 显式支持矩阵（不支持的 AX/Actionability 项直接 `Unsupported`）** | 基于现有 `html.rs`/`layout.rs` 计算显式白名单 role（如 `button`/`link`/`heading`）与 accessible name 子集（仅 `aria-label`/`aria-labelledby` 显式 id 引用/特定元素文本），明确排除或标注未实现的 Shadow DOM/复杂 ARIA name-from-content/inert 组合；Actionability 只开放已具备计算依据的检查项，其余标 `unsupported` | 零 crate 依赖；拒绝用 `textContent` 冒充完整 Accessible Name 的计算符合 §9.2.1 精神（通过「不支持」诚实拒绝复杂算法，而不是假装支持）；可与 `layout.rs` 的 `display:none`/`hit_test` 真实结合 | ARIA AccName 1.2 规范本身分支繁多（hidden-not-referenced、label 回绕、select/textarea value 回退等），子集边界必须非常小心；无 JS/rAF 帧推进模型时 `stable` 检查需要定义「无动画且无 DOM 变更窗口」还是直接标 `unsupported`；`DADV-17` 的无 paint tick 等待语义需专门设计 |
| **B. 第三方 crate（无障碍树 / Stylo / html5ever 等生态组件）** | 引入专门的可访问性计算 crate 或更完整布局 crate | 提升 AX/布局规则覆盖率 | `validate_supply_chain.py` 零 `source`/5 包规则拒绝；Rust 生态缺少像浏览器那样成熟且独立可嵌入的轻量 ARIA AccName 实现（多绑定 Servo/Stylo 组件），集成与许可证审查成本高 |
| **C. 外部 Chromium sidecar（CDP Accessibility.getFullAXTree / 官方 Playwright actionability）** | 直接从 Chromium AX 树与 Playwright actionability 拿结果 | 准确性与兼容性最强 | 结果来自 Chromium 而非 Native，必须标 `chromium-oracle`；不能混作自研引擎支持矩阵证据；sidecar 接口、沙箱与进程治理成本高 |

## 3. 当前仓库已有的本地 fixture/子集证据与差距

### 3.1 已核实存在的本地证据
- **HTML/CSS/Layout 纯 `std` 子集（真实计算，非空标签）**：`crates/aiweb-core/src/html.rs`（属性小写化与实体解码、void 元素、文本折叠等，`HtmlDocument`/`NodeId`）、`crates/aiweb-core/src/css.rs`（specificity 与源顺序层叠，变异 `P13-03 css specificity tuple order reversed` 红绿通过）、`crates/aiweb-core/src/layout.rs`（block/inline 布局、`display:none` 子树跳过、几何 `hit_test`；`layout.rs` 提供 `LayoutResult`/`Rect` 等）。相关变异 `P13-02`、`P13-04` 在 `red_green_matrix.json` 中 `passed=true`。
- **池层快照与选择器**：`apps/aiweb-console/src/headless_pool/caps.rs` 明示 `selector_subset`（`tag, *, #id, .class, [attr], [attr='v'], compound, descendant ' ', child '>', comma groups`，伪选择器显式拒绝）；`apps/aiweb-console/src/headless_pool/ops_element.rs`/`ops_observe.rs` 提供 `element_info`/`find_elements`/`snapshot`；`headless_pool/selector.rs` 实现上述 CSS 子集匹配。
- **现有 `wait` op（真实行为已核对源码）**：`apps/aiweb-console/src/headless_pool/ops_nav.rs` 的 `op_wait`（第 97 行起）：`time_ms` 默认 500ms、上限 10,000ms；支持条件仅为 `text`（对当前文档 body 的 `text_content` 折叠空白后做子串包含）和 `url_contains`（URL 子串）；两者都不传时仅 sleep 到 `time_ms`。**没有** locator 唯一性/visible/stable/actionability 等待条件，也没有 navigation lifecycle 事件等待。
- **导航状态与代际**：`browser.rs` `navigate`/`go_back`/`go_forward`/`reload`/`load_generated_html`/`agent_navigate` 有 page/document generation 与 `HandoffSession` epoch 校验（`P13-04 browser agent_navigate epoch fencing bypassed` 变异通过）；`locator.rs` 提供 `FixtureNode{node_id, role, name, value}` 上的 `role`/`name` 精确匹配与唯一性检查（内存 fixture，非从 DOM 计算 AX）。
- **能力诚实声明**：`caps.rs` `javascript_supported=false`、`css_grid_flexbox_spec_layout=false`、`chromium_compatible=false`，`unsupported_tools` 含 `browser_fill`/`browser_type`/`browser_evaluate`；`capabilities.rs` 将 `javascript_execution`、`web_agent_event_loop`、`css_layout_and_geometry` 标为 `Support::Unsupported`。

### 3.2 明确差距
1. **无 Accessible Name 计算算法**：`locator.rs` 的 `FixtureNode.name` 是由调用方直接填入的字符串字段，不是按 ARIA `aria-label`/`aria-labelledby`/host language label 计算出来的；`html.rs`/`browser.rs` 快照里的文本主要是 DOM text 或简单属性，未实现 AccName 1.2（labelledby 优先级、hidden/inert 排除、Shadow DOM 边界、`option`/`select` 值回退等）。§9.2.1 明确禁止用 `textContent` 临时拼出误导结果。
2. **Actionability 检查项不齐**：`unique`（CSS 选择器计数）与部分 `visible`（`display:none` 检查、布局矩形非空）有子集基础；但 `stable`（跨渲染机会边界框不变）、`receivesEvents`（完整 hit-test 目标及祖先遮挡链判定）、`enabled`/`editable`/`notInert` 的完整语义均未冻结实现；`click` 池操作（`op_click`）当前不执行这套完整检查链。
3. **Navigation 生命周期（commit/DCL/load）未严格建模**：`navigate` 在当前纯 `std` 无子资源并发调度模型（`HttpFetcher` 无 keep-alive、无图片/脚本子资源加载，`http_client.rs` 文件头声明 minimal cookie jar、无持久连接）下，`load` 事件与子资源完成关系没有独立状态机；若直接把 HTML 主文档到达当作 `load` 就会触发 `DADV-18` 假通过。
4. **`wait` 与官方等待语义差距**：现有 `op_wait` 只支持文本/URL 子串和固定 sleep，不支持 locator/actionability/`toBeVisible` 断言轮询；不支持时须显式拒绝而非静默降级。
5. **测试证据范围**：`p15_webdriver_tests.rs`/`p15_mcp_tests.rs`/`locator_regressions.rs` 覆盖现有池/协议子集；`RED-DD-007` 在 `Test_Design` 中为「仅 Fixture 断言、`未执行`」，而 `DADV-17`/`RED-DD-017`、`DADV-18`/`RED-DD-018` 在 `test_registry.json` 中均为 **`status="未执行"`**（对应 `Test_Design` 待实现/未执行状态），无 Frozen Playwright fixtures 对照报告。

## 4. 冻结前必须补齐的 POC / 证据清单与量化验收判据

1. **支持矩阵冻结文档（必须逐项到 API/检查项粒度）**：产出三张子表并冻结版本号（与 ADR-RED-005 的 Playwright 版本一致）：
   - Accessible Name/Role 表：`role` 计算支持列表、`aria-label`、`aria-labelledby`（含多 id 引用、链式引用与环路保护）、`<label>` 关联、native 元素名称来源、`hidden`/`aria-hidden`/`inert`/Shadow DOM/iframe 各自 `supported`/`unsupported`；
   - Actionability 表：6 项 `click` 检查（`unique`/`visible`/`stable`/`receivesEvents`/`enabled`/`notInert`）与 4 项 `fill` 检查逐项标支持等级；未实现项不得包含在 `supported` 动作里，调用该动作返回 `UNSUPPORTED_FEATURE`；
   - Navigation 表：`commit`/`domcontentloaded`/`load` 触发条件、重定向与错误页行为、子资源参与清单（哪些子资源计入 `load`）、`networkidle` 明确 `unsupported`。
2. **Frozen Playwright fixtures + ARIA/WPT 对照 POC**：
   - 固定测试 HTML 集（冻结 hash）与 ARIA/WPT accessible-name 冻结子集，与锁定版本 Chromium（oracle 标注 `chromium-oracle`）在相同 fixture 上的计算结果逐项 diff。
   - **量化判据**：所有标为 `supported` 的 AX/Actionability 项对照一致率 **≥98%**（对齐 §10.2 Playwright 子集门槛）或委员会选定的更严值；「`aria-label`/`aria-labelledby` 存在时被 `textContent` 错误覆盖」的错名次数 = **0**；「无布局时 `visible` 被默认填 `true`」次数 = **0**；所有标为 `unsupported` 的项 100% 返回明确 `UNSUPPORTED_FEATURE`，伪装支持次数 = 0。
3. **`DADV-17`（等待死锁）与 `DADV-18`（提前 resolve）红测**：
   - 无 paint tick 的 headless 语义路径下，渲染机会（rAF/几何稳定检查）与光栅化绘制分离——请求 `wait`/`stable` 检查在 deadline（含默认上界）内返回结果或明确超时错误，永久挂起次数 = **0**（`RED-DD-017`）；
   - 对 `goto` 的每个 `waitUntil` 档位构造「DCL 前子资源慢响应」「load 前慢资源」「重定向链」fixture，提前 resolve 与迟到不报错次数均为 **0**，且不依赖 `networkidle` 推断 `load`（`RED-DD-018`）。纯 `std` 尚不支持子资源并发加载时，`load` 档位须先声明精确语义或标 `unsupported` 并在红测中验证拒绝。
4. **红绿与沙箱证据**：`RED-DD-007`（P0）及 `RED-DD-017`/`RED-DD-018`（P1）先红后绿，红 `rc != 0`、绿 `rc = 0`；P0 按 DD §17.3 在 Linux 沙箱实跑并带齐 14 个证据字段；将「`visible` 无布局填 true」「跳过 hit-test」「`load` 忽略子资源」做成变异纳入官方门禁。

## 5. 回退与未决风险、委员会处置选项
- **回退与 fail-closed 规则**：当动作所需任一 actionability 项或 AX 计算依赖不支持/未就绪时，返回 `UNSUPPORTED_FEATURE`（或在支持矩阵允许的有限等待超时 `TIMEOUT`），绝不跳过该项检查直接派发点击；`networkidle` 请求显式拒绝；导航生命周期不支持指定 `waitUntil` 值时拒绝参数。
- **未决风险**：AX/ARIA 规则范围膨胀导致 `supported` 子集长期很小；无 JS 时 SPA 导航与 `popstate`/`history` 生命周期有限（`browser.rs` 支持 URL 历史前进/后退，但 History API 脚本修改 `navigation_revision` 场景需 JS）；`DADV-17` 的 rAF 推进规则与 ADR-RED-001 Event Loop 方案强耦合。
- **委员会处置选项**（三选一）：
  1. **冻结**：须 Frozen Playwright fixtures 对照结果、AX/Actionability/Navigation 三表批准与红绿齐备；当前不具备。
  2. **退回补证**：若支持矩阵粒度或子集定义有争议，退回补证。
  3. **维持未冻结（基于当前证据的建议项）**：维持 `javascript_supported=false` 等现状诚实声明，继续补受限子集与拒绝路径测试。

## 6. 风险影响评估（六维）
- **兼容性**：细分子集 `supported` 比笼统声称「兼容 Playwright」更窄，但每个 `supported` 项经得起对照；客户端能按 Manifest 提前分流。
- **安全性**：避免点错隐藏/遮挡按钮（DADV-07 与 ADV-02 交叉）；但动作本身的网络副作用仍需 ADR-RED-003/DD-002 治理。
- **资源效率**：`stable`/AX 计算需要布局重算，频繁轮询有 CPU 开销，须设 deadline 与轮询间隔上界；`op_wait` 已采用释放 session 锁睡眠的设计（源码注释明确避免长等待阻塞同会话观察）。
- **Playwright Bridge**：本 ADR 与 ADR-RED-005 是 Bridge 双层契约（本 ADR 定语义支持矩阵，RED-005 定版本/API 子集/验收比例），两者必须同步冻结，不可单边宣称兼容。
- **测试覆盖**：已有纯 `std` HTML/CSS/layout 测试（`html_css_regressions.rs` 等）与池集成测试，但没有 ARIA AccName 专项测试、Frozen Playwright fixtures 或 `RED-DD-017/018` 实跑。
- **Agent 信任边界**：DOM 文本、`aria-label` 与 `role` 全部属于 `untrusted_web_content`；一个恶意按钮标 `role=button name="取消"` 但实际提交支付时，Agent 不得仅凭 accessible name 免除高风险外部审批（§6.5）。

## 7. 治理边界声明与签署栏
本草案**不修改母 WBS（`docs/WBS_v1.0.md`）或上游 AC 门槛、不修改 SEC/Cargo/`test_registry.json` 文件，不宣称 `release_gate` 可放行（当前实测 `rc=4`）**。支持矩阵冻结与 ADR 签署须由人类架构委员会决定。

架构委员会：______
要件方：______
日期：______

**本文件为草案，未签署；不得据以宣称决策已冻结。** 本包不构成浏览器兼容、Playwright 兼容、ARIA 规范符合认证或生产可用证明。
