# DEC-02/03 组件选型 POC 协议

| 项 | 值 |
|---|---|
| document_id | `AIPWE-P1-09-POC-001` |
| title | DEC-02/03 组件选型 POC 协议 |
| status | `PLANNING_ONLY_DEC_NOT_FROZEN` |
| date | 2026-12-18 |
| 对应 WBS | P1-09（状态 `planning_only_no_engine_adoption`） |
| 上游映射 | 基本设计 §13 DEC-02/DEC-03；详细设计 §13.2 `ADR-DD-001..010`、`DD-005`/`DD-017`/`DD-018`；`ADR-RED-001` |
| POC 链接 | `PLAN-DEC-02` / `PLAN-DEC-03`（未执行；实际链接、commit SHA 与证据待实验后填入） |

## 1. 边界声明（审计必读）

1. 当前 crate 仅使用 Rust 标准库，**无第三方依赖**；`Cargo.toml`/`Cargo.lock` 不在本工作包内改动。
2. 本文只是**评估协议**：列出候选与待跑实验，**不表示任何组件进入选用或批准状态**。上游 §13 的措辞为“待 POC”，并明示“推荐决策不代表要件方签署”。
3. DEC-02、DEC-03 均**未冻结**。manifest 中 `html5_parser`、`javascript_execution`、`web_agent_event_loop`、`css_layout_and_geometry` 仍为 `UNSUPPORTED`（`UNSUPPORTED_FEATURE`，无降级后端）；DOM/JS/Layout 能力不得被本文档或任何实验记录改写为已支持。
4. 所有候选实验须在**独立实验目录**中进行，不进入交付 crate 的依赖图；实验结果只写入评估记录，不写入源码、manifest、README 或 WBS。
5. 本文不引入依赖、不实现 DOM/JS/Layout、不宣称浏览器兼容；“通过”仅指 POC 判据达成，不等于决策冻结。

## 2. DEC-02：JS 引擎与 Host Binding 评估协议

上游基线（基本设计 §13）：`POC: Boa 作为 Rust JS 候选；与备选比较 Promise/DOM Host API`；冻结证据为“事件顺序测试+许可证+微基准”；当前状态“待 POC”。详细设计 `DD-017` 要求引擎经 trait 适配，Promise/微任务/事件顺序遵循已支持 Web 规范子集。

### 2.1 候选清单（候选，非决定）

| 候选 | 来源 | 登记要求 |
|---|---|---|
| Boa | 上游点名的 Rust JS 候选 | 实验前登记具体版本、许可证、依赖树哈希 |
| 其他 Rust 可嵌入引擎 | 待筛查类别 | 进入比较前必须登记 crate 名称/版本/许可证；未登记不得参评 |
| std-only fixture 基线 | 现有 crate 行为 | 作为对照，不代表 JS 能力 |

### 2.2 评估维度

| 维度 | 评估问题 | 证据要求 |
|---|---|---|
| 许可证 | 实际 crate 与传递依赖许可证是否可追踪、是否与项目分发相容 | 许可证清单、依赖树、版本哈希 |
| Promise/微任务顺序 | 微任务检查点与 task 顺序是否与冻结 oracle 一致 | 顺序测试日志（含失败红测） |
| DOM host binding 可行性 | 能否经 trait 边界注入 host API 且不破坏 Context 隔离 | 接口草案、隔离红测记录 |
| 内存/启动微基准 | 固定输入下启动耗时与 RSS 表现 | 多轮原始数值、环境、轮次与统计口径（仅数据，不作硬门槛） |
| 错误隔离 | panic/无限循环/异常是否 fail-closed 且不扩散到其他 Context | 故障注入红绿日志 |

### 2.3 可复现实验步骤

1. 在独立实验目录登记候选版本、许可证、依赖树哈希与实验 commit SHA。
2. 用相同 fixture 输入编排 task 与 Promise/微任务序列，先跑红测并记录失败断言。
3. 实现最小 trait 适配与 host API 注入（仅实验目录内），重跑同一序列。
4. 固定硬件/环境，多轮采集启动时间与 RSS；输出原始数值，不以单次结果下结论。
5. 注入 panic/死循环/越权 host 调用，验证单 Context 故障不扩散。
6. 归档命令、输出、日志与 commit SHA；填写第 5 节六维模板，结论栏保持“待填”直至证据齐全。

### 2.4 通过判据（仅针对 POC）

- 五个维度均有可追踪证据，且许可证/依赖树无缺口。
- 微任务顺序与冻结 oracle 一致；host binding 不破坏 Context 隔离。
- 错误隔离红测由红转绿；微基准数据完整并标注口径。
- 评价对象仅为“候选是否值得进入 ADR”，**不表示** DEC-02 的选型结论成立。

### 2.5 红测要求与退出标准

- 必备红测：①微任务顺序错位；②host binding 跨 Context 泄漏；③panic/异常逃逸；④许可证或依赖树不可追踪。红 rc≠0、绿 rc=0；未跑红不得宣称通过。
- 退出标准：产出候选比较报告、证据链接、风险影响评估与 ADR 草案；manifest 保持 `UNSUPPORTED`；不得实现真实 DOM/JS。

## 3. DEC-03：HTML Parser / CSS / Layout 评估协议

上游基线（基本设计 §13）：`HTML parser 复用成熟 Rust 库；CSS/Layout 用可替换 trait，Stylo 等须验证`；冻结证据为“Layout/geometry 差分与许可审查”；当前状态“待 POC”。详细设计 `DD-005` 要求基于稳定 crate 接口替换 parser/JS/layout/renderer，`DD-018` 要求 style→layout→geometry 按依赖计算且不伪造可见性或几何位置。

### 3.1 候选类别（类别，非决定）

| 类别 | 说明 | 登记要求 |
|---|---|---|
| 成熟 Rust HTML parser | 上游建议复用方向 | 实验前登记具体 crate/版本/许可证 |
| 可替换 CSS/Layout trait | 与 `DD-005`/`DD-018` 对齐的自有接口 | 以 trait 边界可替换性为评估对象 |
| Stylo 类方案 | 上游明确“须验证” | 未验证 API 稳定性、许可证与构建成本前不得假定可用 |

### 3.2 评估维度

| 维度 | 评估问题 | 证据要求 |
|---|---|---|
| API 稳定性 | 接口变更频率与替换成本 | 版本差异记录、trait 替换实验 |
| 许可证 | 与传递依赖许可证是否可追踪、与分发相容 | 许可证清单、依赖树哈希 |
| 错误恢复 | 畸形 HTML 是否 panic/静默丢弃 | 畸形输入红测日志 |
| geometry 差分 oracle | 与冻结 oracle 的几何差分是否在容差内 | 差分报告、容差定义、oracle 版本 |
| 维护成本 | 依赖更新与接口变动的持续开销 | 更新记录、变更次数统计 |

### 3.3 可复现实验步骤

1. 在独立实验目录登记候选版本、许可证、依赖树哈希与 commit SHA。
2. 用固定畸形 HTML 语料验证错误恢复，先跑红测并记录失败断言。
3. 以 trait 边界接入 CSS/Layout，产出 style→layout→geometry 结果，不伪造可见性或几何。
4. 与冻结 oracle 做几何差分；oracle 未安装时维持 `partial_oracle_not_installed`，不得用 fixture 自证兼容。
5. 统计依赖更新与 API 变动次数，归档命令、输出、日志与 commit SHA，填写第 5 节模板。

### 3.4 通过判据与红测要求

- 通过判据：五个维度均有证据；畸形输入不 panic；差分报告含容差与 oracle 版本；trait 可替换且许可证可追踪。
- 必备红测：①错误恢复差异；②几何差分超容差必须失败；③trait 替换破坏编译（可替换性）；④许可证不可追踪。红 rc≠0、绿 rc=0；未跑红不得宣称通过。
- 退出标准：产出候选比较报告、证据链接与风险影响评估；`css_layout_and_geometry` 保持 `UNSUPPORTED`；不得实现真实布局。

## 4. 与未冻结 ADR 的衔接

| 决策 | 衔接要求 | 本 POC 的边界 |
|---|---|---|
| `ADR-RED-001`（Event Loop/Realm/Frame 所有权与时序，未冻结） | DEC-02 的 Promise/微任务顺序必须复用同一事件顺序 fixture 与代际 token；引擎选型不能替代事件循环所有权决定 | 只提供顺序差分数据，不解除 ADR-RED-001 阻断 |
| `ADR-DD-001`（PageVersion form/interaction/layout read-footprint，未冻结） | DEC-03 的 geometry 输出须标明哪些字段进入 read-footprint，避免把布局副作用误算为快照变更；双写 CAS/非 DOM 改值验证由 P1-07/P1-08 承担 | 只提供 trait 接口约束与差分证据，不定义快照语义 |

两项 ADR 均须各自完成 POC + 可复现红绿测试 + ADR 审批后方可解除阻断；本工作包不产生该证据。

## 5. 六维影响评估模板（每个候选填写一份，结论栏保持“待填”）

| 维度 | 评估问题 | 证据要求 | 结论 |
|---|---|---|---|
| 兼容性 | 与已支持规范子集/fixture 的差分如何？是否引入未声明能力？ | 差分报告、oracle 版本、UNSUPPORTED 清单 | 待填 |
| 安全性 | 是否扩大攻击面、跨 Context 泄漏或绕过 fail-closed？ | 故障注入与隔离红测日志 | 待填 |
| 资源效率 | 启动/RSS/维护开销如何？统计口径是否明确？ | 多轮原始数值与环境说明 | 待填 |
| Playwright Bridge | 是否影响 Locator/Actionability 与 API 支持矩阵？ | 支持矩阵草案、fixture 记录 | 待填 |
| 测试覆盖 | 红测是否可复现、是否纳入 test_registry 计划？ | 红绿日志、测试 ID 映射 | 待填 |
| Agent 信任边界 | 是否误把候选结果当作已授权能力或放宽 Agent 权限？ | trust-boundary 说明、审批记录 | 待填 |

## 6. 签署栏（留空）

| 角色 | 姓名 | 日期 | 结论 |
|---|---|---|---|
| 架构评审 |  |  |  |
| 内核评审 |  |  |  |
| 安全评审 |  |  |  |
| QA/工具链 |  |  |  |
| 要件方签署 |  |  |  |

> 未冻结前不得实现真实 DOM/JS/布局，不得宣称浏览器兼容。DEC-02/03 未冻结，签署栏为空；任何实验记录、候选比较或本文均不构成组件选定、ADR 解除或发布证据。
