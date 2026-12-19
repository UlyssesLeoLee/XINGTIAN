---
document_id: AIPWE-ASM-EGO-001
name: 竞品能力对齐评估备忘录 — ego(lite) / A2A / 上下文管理（研究稿）
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-19
language: zh-CN
---

# 竞品能力对齐评估备忘录（研究稿，未签署）

> **定位**：本文件是竞品与协议公开资料的研究材料，**未签署**，不构成产品承诺、法律意见、采购建议或任何验收结论。文中涉及 ego(lite) 的基准数字均为**厂商自报**（官方称开源可复现），本仓库**不引用**其作为我方证据，也不把 fixture 通过解释为“协议一致”或“功能对等”。检索口径截至 2026-12-19；A2A 指 Google Agent2Agent 协议（已捐 Linux Foundation，Apache-2.0），与 Citro Labs 的 ego 产品线无隶属关系。

## 1. 研究目的

把 ego(lite) 公开披露的优势功能、A2A 协议优势及上下文管理做法整理成**可检验的语义条目**，映射到我方 XINGTIAN（AIPWE）已有夹具与 P3 预研包，明确**哪些只做进程内语义参照、哪些明确不做**，避免把营销表述（“快 63%”“200–400 token/页”“独立 cookie 隔离”）带入我方计划与证据链。

## 2. ego(lite) 公开优势功能（研究汇总）

| 维度 | 厂商/公开资料口径 | 我方采信程度 |
|---|---|---|
| 定位 | Citro Labs 出品的 Chromium 浏览器，“供你与你的 AI Agent 共用”；不自带模型，由本地 Agent 通过 `ego-browser` Skill 驱动；个人版免费、无需注册邮箱与 API Key | 定位事实；商业条款可能变化 |
| Space | 同一浏览器内为 Agent 任务提供的隔离工作区，可多 Space 并行；不抢用户标签页/焦点/鼠标；可观看、暂停、接手。官方明确 **Space 不是新窗口、不是第二 Profile、不是 headless，且页面分开 ≠ 账号/登录态隔离** | 采信官方边界口径；不采信第三方“独立 cookie/94% 内存节省”推断 |
| Snapshot | 面向模型的结构化精简文本，控件带临时引用（如 `@3`/`@5`），可按 `scope` 取视口 / 整页 / iframe 子树；不发送原始样式脚本；页面变化后引用需重取；重复流程应改用稳定选择器。官方否认固定 token 常数 | 采信机制与边界；**不采信“200–400 token/页”通用数字** |
| ego-browser | 一个 Skill（非 SDK/MCP），任意能跑本地命令的 Agent 可用；三层架构（视觉动作 / 封装方法 / 底层访问）；支持一次 JS 调用批量执行多步；内置 V8 裁剪版 Node 运行时（安装包约 +6MB） | 机制汇总；未验证安装包数字 |
| 登录态继承 | Chrome 数据导入/复制：书签、密码、Cookie、扩展、标签组、登录会话、Profile | 机制汇总；不推断隔离属性 |
| 人机交接 | `task.handOff()` 交还控制权并结束本次调用；用户处理后经 `takeOverTaskSpace(id)` 回到同一 Space；界面控制状态优先于脚本；用户接管后 Agent 不得擅自收回；`task.finish({keep})` 决定保留哪些页、释放句柄 | 核心参照，直接映射 P3-03 / P3-06 |
| 上下文管理 | 任务级会话上下文靠 Space ID + Page label 显式续跑；JS 变量不跨调用保留；**lite 版无长期记忆系统**（完整版另有个人 Agent / 云端沙盒 / 记忆系统）；Experience 自动积累为限量内测；保存脚本≠自动学习 | 核心参照，直接映射 P3-04 / P3-05 / P3-07 |
| 路线图 | 开放 ACP 方向以便更多 Agent 框架接入；Electron/原生应用；Experience 自动积累 | 路线图信息，非已落地能力 |

## 3. A2A 协议优势与 ego(lite) 的事实处境

- **ego(lite) 官方文档没有实现 Google A2A 协议**；第三方文章中的 `ACPSpace` 等为概念化解读。多 Agent 协作在 ego(lite) 中通过 Space/Page 分工、页面归属与 handoff/takeOver 工程化实现。
- 通用 A2A 协议的可借鉴优势：Agent Card 能力发现、任务状态机（submitted / working / input-required / completed / failed / canceled）、不透明执行（不暴露内部记忆与工具实现）、多模态消息与产物、JSON-RPC 2.0 over HTTP(S) + SSE 流式 + push webhook、与 MCP 互补（MCP 管 Agent↔工具/数据，A2A 管 Agent↔Agent）。
- **我方边界**：P3 只做 Agent Card 元数据校验与任务状态机的**进程内确定性语义模型**；**不做** HTTP/JSON-RPC/SSE/Webhook、不做真实注册中心、不做协议一致性认证。

## 4. 映射到 P3 夹具（只做语义参照，不是对等）

| 研究条目 | P3 工作包 | 已固化的不变量（计划/交付） | 明确未做 |
|---|---|---|---|
| Agent Card 能力声明/发现 | P3-01 `agent_card.rs` | 字段与 URL/版本校验、未知能力显式拒绝、重复身份冲突、确定性规范化输出、按技能发现排序稳定 | 协议传输、注册中心、OAuth/鉴权、网络解析 |
| A2A 任务生命周期 | P3-02 `a2a_task.rs` | 固定转移表、终态吸收、`InvalidTransition`、产物非空、任务板重复冲突 | 远程任务、流式事件、重试/超时、持久化 |
| 人机交接 / 接管 | P3-03 `handoff.rs` | epoch 单调 fencing、用户接管后旧 epoch 一律 `StaleLease`、Agent 不能自行收回、空原因/空动作拒绝 | 真实 UI 暂停、浏览器控制权、截图/输入注入 |
| 上下文预算与压缩 | P3-04 `context_budget.rs` | 超预算失败关闭不改状态、pinned 永不静默丢弃、压缩逐项报告且幂等、token 为抽象单位 | 真实分词器、固定每页 token 常数、模型上下文窗口估算 |
| Snapshot 临时引用 | P3-05 `observation_ref.rs` | 版本单调、代际前进失效、旧快照/旧代际引用 `StaleSnapshot`、未知引用 `InvalidLocator`、作用域记录 | 真实 DOM/布局快照、截图范围、iframe 抓取 |
| 页面归属 / Space 登记 | P3-06 `page_ownership.rs` | 未知来源默认用户页且受保护、Agent 关闭用户页 `Unauthorized`、释放递增 epoch、页全局唯一 | 真实浏览器 Space/Profile/Cookie/账号隔离、页面关闭能力 |
| Skills / 经验沉淀 | P3-07 `experience.rs` | 仅成功运行可沉淀、版本单调旧版保留、域严格归一拒绝通配符与路径、跨域回放 `Unauthorized`、参数严格校验 | 自动学习、脚本执行、持久化、跨站泛化 |

## 5. 未实现缺口与红线（不得外推）

- 没有真实浏览器引擎：无 HTML5 DOM、JS 执行、布局渲染、截图、导航、网络出口、OS 沙箱或持久化；56 项群组计划测试逐项保持“未执行”，`release_gate.py` 保持 rc=4（BLOCKED）。
- 没有真实 A2A 协议实现与一致性声明；没有真实分词器与 token 预算结论；没有云端沙盒或完整版 Memory 系统。
- 不主张与 ego(lite) 功能对等或兼容；不以厂商自报基准（完成率/成本/耗时）作为我方证据；不在任何对外材料中使用未经复核的营销数字。
- 若要把 A2A、上下文预算、人工交接、经验沉淀转为正式需求，须经架构委员会/要件方走需求变更流程并签署 DEC/ADR；本备忘录不代签。

## 6. 建议（待委员会决策，未签署）

1. 把 P3 夹具作为**语义参照与负例来源**，不进入任何兼容/安全/性能结论。
2. 后续若启动真实实现，优先评估：真实快照摘要在什么边界内可验证、用户接管后的控制权撤销如何与 OS/浏览器权限模型结合、上下文压缩的丢弃审计规则如何外部化；均需先满足 P1/P2 门槛。
3. ego(lite) 的“Space 非账号隔离”“Snapshot 无固定 token 常数”等诚实边界表述，可纳入我方对外文档口径参考。

签署栏（留空）：

委员会/架构负责人签署：____________________

日期：__________
