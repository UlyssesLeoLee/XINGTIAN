---
document_id: AIPWE-PLAN-POSTP16-001
title: Post-P16 后续开发总体计划（P17–P19 工程波次与 R0–R4 真实出关长程路线）
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
language: zh-CN
baseline_commit: 23ea9994cfb0a84aa93a2e629a4fd26e301756a6
baseline_branch: dev
predecessor_documents:
  - AIPWE-WBS-001 v1.0.0（docs/WBS_v1.0.md）
  - AIPWE-WBS-P16-001 v1.0.0（docs/WBS_Phase16_v1.0.md）
  - AIPWE-ARCH-P16-001（docs/assessment/p16-architecture-plugin-cluster-audit.md）
  - AIPWE-P15-COMP-001（docs/design/P15_Competitor_Feature_Matrix_v1.0.md）
---

# Post-P16 后续开发总体计划 v1.0（提案）

> **文档定位与签署状态**：本文是一份**供权利人/架构委员会审定的开发计划提案**，状态为 `DRAFT_PENDING_SIGNATURE`。在权利人签署前，它**不修改、不替代**母 WBS（`docs/WBS_v1.0.md`）、`tests/results/wbs_index.json`、任何 `WBS_Phase*.md` / `wbs_phase*_index.json`、`test_registry.json`、SEC 目录或任何门禁脚本。
>
> **本提案编写过程中已遵守的边界**：未修改 `Cargo.toml`、`Cargo.lock`、`LICENSE`、`SBOM.json`、SEC v1.0..v1.11 文件、`test_registry.json`（56 项 `status="未执行"`）、`run_all.sh`/`run_all.ps1` 的 27 条校验器行、官方 98 项红绿门禁脚本、任何 ADR/DEC 签署栏，也未创建 `tests/results/verified_execution.json`。
>
> 签署：___
> 日期：___

---

## 0. 执行摘要：一页看懂后续怎么走

1. **当前家底**：`dev` HEAD `23ea999`（CI run `52902265919` `conclusion=success`，墙钟约 6m10s）已经具备：纯 Rust `std` 零第三方依赖的自研 HTML/CSS 子集解析/布局/软件光栅内核、P16 重构后的**按会话并行无头池 + 静态操作插件注册表**（28 个 `CANONICAL_OPS`）、本地 REST（`aiweb-browserd`）、W3C WebDriver 静态子集、双时代 MCP（stdio / Streamable HTTP）。全工作区 **1566 passed / 0 failed / 2 ignored**，官方红绿门禁 **98/98**（红全部 `rc=101`），27 个离线校验器 `rc=0`。
2. **当前没有做到的**：无 JS、无 HTTPS/TLS（`https_tls_unsupported_pure_std`）、无 WebSocket/SSE、公网 `EgressPolicy::LoopbackOnly` 默认关闭、上游抓取只发 `GET` 且 `Connection: close`、表单无 DOM 可写 value 模型、无 OS 沙箱、会话仅驻内存（`NOT durable audit evidence`）。母 WBS 的 **AC-00..AC-04 五个门槛全部 `achieved=false`**，`release_gate.py` 保持 **`rc=4 (BLOCKED)`**。
3. **最重要的路线判断（避免把项目拖入无底洞）**：P17–P19 **主路线坚持纯 `std` 零依赖深化**（路线 A）——优先补“会话级共享 Cookie + 上游 HTTP keep-alive”“可写 DOM 表单值模型与 `fill`/`type`/`input_value`”“全局准入限流与截图内存预算”“事件游标修正与有界长轮询”“受预算外链 CSS”“MCP `outputSchema` 与 WebDriver 静态补缺”。**不建议**用纯 `std` 自研 TLS 1.3 密码栈或完整 JS 引擎；**引入第三方 crate（如 rustls/Boa）或接入外部 Chromium sidecar** 都会正面撞上现有机器强制校验或端口结构缺口，必须由 owner 先签 ADR 解锁（见 §2 决策门 D-1/D-4）。
4. **关于 `release_gate.py` 变 `rc=0` 的真实时间表**：这不是 P17 能诚实交付的结果。调研核实了三条硬事实：
   - **证据提升自锁**：当前 `validate_traceability.py:12`、`validate_sec_catalog_v111.py:501`、`p16_docs_contract_tests.rs:270`（另有 `test_inventory.py`）硬性断言 56 项全部 `未执行` 且 `verified_execution.json` 不存在。一旦真的落盘证据或改测试状态，CI 与测试会立刻变红。真出关前必须有一次**经人类批准、成对更新断言与证据核验逻辑的“门禁迁移 PR”**，绝不能让功能分支顺手删除保护。
   - **`release_gate.py` 判定过薄**：现有 15 行只查 18 个 P0 ID `passed` 与三个字段非空，不查 schema 必填的 `environment_digest`、不查 `code_sha == HEAD`、不查签名内容。应先做防自欺加固（P17 即可做，保持无证据时 `rc=4` 不变）。
   - **硬前置缺口**：18 项 P0 需要真实 JS 引擎、真实网络出口 Broker、OS 沙箱（namespace/seccomp/cgroup）与持久 WAL，上游 16 项 ADR 中有 **12 项连本地草案文件都没有**，且 ADR/DEC 必须由人类签署。现实量级：若走完整真实内核出关路线，`release_gate` 真实 `rc=0` 属于 **P20+（约 9–18 个月）** 的长程目标，而不是未来一个季度的承诺。
5. **推荐的 P17 立即开工组合**（不依赖任何外部下载或新环境，4 条 worktree 并行）：
   - **内核传输线**：会话级 Cookie 罐 + 上游 keep-alive 连接池 + 响应分帧加固（顺手修 `op_tab_new` 忽略 `activate` 的 bug）。
   - **表单交互线**：纯 DOM 表单值模型 + `fill`/`type`/`input_value`（池/REST/WebDriver/MCP 全链路，工具/op 28→31）。
   - **GUI/工程债线**：`aiweb-ego`/`aiweb-headed` 补 `src/lib.rs` 去 `#[path]`（`Cargo.toml` 零改动），并明确 `aiweb-headed` 冻结薄壳定位。
   - **CI 与治理防自欺线**：CI 拆双并行 job（`offline-rust-tests` 与 `red-green-mutation` 两台独立 Linux VM）+ 缓存；`release_gate.py` 加固与 `probe_release_readiness.py` 口径修正；母 WBS 追踪口径对齐说明。
   - 人类 owner 并行做：签署 LICENSE 决策、拍板本计划 §2 的 6 项决策、配置 GitHub `p0-release` Environment 与评审日历。

---

## 1. 基线事实与追踪体系现状核查

### 1.1 技术基线（已在 `23ea999` 实测/复核）

| 维度 | 实测/代码事实 | 来源 |
|---|---|---|
| 工作区包结构 | 5 个包：`aiweb-core`、`aiwebctl`、`aiweb-console`、`aiweb-headed`、`aiweb-ego`；crate 版本均 `0.1.0` | `Cargo.toml` |
| 供应链硬约束 | `Cargo.lock` 必须恰好 5 个包且 0 个 `source =`；`SBOM.json` 必须 `third_party_crates = []` | `tests/scripts/validate_supply_chain.py:174-181,214` |
| 无头内核 | 自研 HTML/CSS 子集（非 WHATWG HTML5 完整树构造；`flex`/`grid` 回退 block），无 JS、无 TLS | `crates/aiweb-core/src/browser.rs:1-16`、`css.rs` |
| 上游 HTTP | 硬编码 `GET` 请求行、`Connection: close`；支持 `Content-Length`/`chunked`/EOF 三种读取；`max_redirects=5` 且每跳查 `LoopbackOnly`；非完整 SSRF/DNS rebinding 沙箱 | `http_client.rs:7-8,305,367,593-601` |
| 池并发模型 | `Arc<PoolInner>` + 目录锁（只护 map/计数）+ 每会话 `Mutex<SessionEntry>`；操作在调用线程直接执行；`PoolOperationPlugin` 静态注册表 | P16-01 合并 `f14329c` |
| 生产模块依赖 | `aiweb-console` lib 细粒度 `use` 图 33 节点/89 边 Tarjan SCC>1 = 0 | 主会话精确 `use` 扫描（P16 交付报告） |
| 测试与门禁 | 1566 passed / 0 failed / 2 ignored（80 结果行）；官方门禁 98/98；27 个校验器；`release_gate.py` `rc=4` | P16 交付实测（`7b1e1d1` 文档同步） |
| 本地服务端 HTTP | `aiweb-browserd` 默认 HTTP/1.1 keep-alive；`aiweb-mcp --http` 显式 `keep-alive` 复用 | P16-02 合并 `88caa89` |
| 基准现状 | `examples/p16_bench.rs`：4 会话并发加速比 3.3x（3 次区间 3.0–3.6x）；1200ms `wait` 下跨会话 `session_info` 0.1ms；keep-alive 100 请求 1 连接 0 失败 | `evidence/p16_bench_after.json` |

### 1.2 双轨追踪编号漂移（必须在 P17 第一项治理工作中对齐说明）

仓库同时存在两套工作包编号，历史追加时未完全同步：

1. **母 WBS 主轴（`WP-x.y`，R0–R4，门槛 AC-00..AC-04）**：定义于 `docs/WBS_v1.0.md` 与 `tests/results/wbs_index.json`，由 `validate_wbs.py` 强制约束：
   - `md` 中 `WP-[1-8].\d{2}` 集合必须与 `wbs_index.json` 的 `work_packages` id 集合完全相等；
   - 只要 `verified_execution.json` 不存在，`WP-7.06` 的 status 就必须含 `release_gate_blocked`；
   - `milestones` 中 `AC-01..AC-04` 必须保持 `achieved == false`；
   - 禁用 `production_ready`/`chromium_compatible` 等状态子串。
2. **阶段交付轴（`P1`–`P16`，`WBS_Phase*.md` + `wbs_phase*_index.json`）**：P15/P16 没有新增 `validate_wbs_phase15.py`/`16.py`（避免触碰 `run_all.sh` 的 27 行限制），而是用 Rust 契约测试（`p15_docs_contract_tests.rs`/`p16_docs_contract_tests.rs`）校验。这类校验器还要求：新阶段 JSON 的 `parent_wps` 必须引用母 WBS 的真实 `WP-x.y` ID，`status` 只能用白名单 token（`planned`/`in_progress`/`dossier_ready_unsigned`/`fixture_tests_passed`/`delivery_synced`），`scope` 只能用 `dossier_only`/`fixture_only`/`planning_only`，`G-Pxx-*` 保持 `achieved=false, evidence_file=null`，md 表格行含精确的 `` `<scope>` / `<status>` ``。

**已发现的口径漂移实例**（本提案不偷改历史表，列入 P17-GOV-1 追加说明）：
- 母 WBS `WP-3.03 HTML→DOM` 写“未开始”，但 P13 已交付 `html.rs`/`css.rs` 自研子集并接入 `BrowserSession`（两者口径差异在于母 WBS 指完整 WHATWG DOM + 未冻结 `DEC-03`，而 P13 是子集实现）。
- `tests/results/wbs_index.json` 的 `next_phase_plan` 字段仍写着 `docs/WBS_Phase3_v1.0.md`（P3 时代遗留指针）。
- 母 WBS §10 里程碑表 M0 备注写 Chromium Oracle“未安装”，而 `wbs_index.json` 的 M0 note 已记录“已安装并参考运行 2/2（仅参考非 Native 兼容）”。

---

## 2. 战略分叉与需要 Owner 拍板的 6 项决策（决策门）

以下 6 项决策中，D-1、D-3、D-4、D-5 直接影响后续哪些工作包可以启动。**代理在 owner 未拍板前不代做、不代签、不改红线文件**。若 owner 希望最快启动，可直接回复“全部按推荐默认”，其中只有 D-3（LICENSE 签署）和 D-5（GitHub 权限配置）仍需人类本人操作。

### D-1：浏览器内核技术路线（P17–P19 走哪条路）

| 路线 | 内容 | 收益 | 成本与硬冲突 | 建议 |
|---|---|---|---|---|
| **A. 纯 `std` 零依赖子集深化** | 继续自研 HTML/CSS/DOM 子集、纯 DOM 表单状态机、HTTP/1.1 连接池、确定性抽取与 MCP 控制面 | 零供应链扩张、可复现、无 JS 漏洞面、适合内网/本地 fixture 与 AI 结构化自动化 | 永远不能宣称兼容现代 SPA/JS 网站；无 HTTPS | **P17–P19 主路线（强烈推荐）** |
| **B. 精选第三方 crate 路线** | 在 workspace 引入 `rustls`（TLS）、`boa_engine`（JS）等 | 补齐 HTTPS 与 JS 的能力上限 | **立即被 `validate_supply_chain.py` 拒绝**（禁 `source`、必须恰好 5 包、SBOM 第三方为空）；需离线 vendor、SBOM/许可证闭包重审、提交 Cargo 包数校验器改造 ADR 并签署 | 仅可在 owner 批准 ADR 修订后做，且必须先在仓库外独立目录 POC |
| **C. 外部 Chromium/CDP sidecar 路线** | 池连接外部真实 Chromium 进程获得真 JS/HTTPS | 现代 Web 兼容性最高 | 现有 `PagePort` 只有 `snapshot`/`generation` 两方法（`ports.rs`），无法承载导航/点击/表单；池 `TabEntry` 直接持有具体 `BrowserSession` 而非 trait 对象；需纯 std WebSocket 客户端（含 SHA-1 握手）与子进程治理；`platform-sandbox-assessment.md` 禁止安全失败时静默回退 Chromium | 不在 P17–P19 写实现；如 owner 感兴趣，仅在 P19 做纯文档预研包（`P19-ROUTE-DOC`） |

### D-2：是否允许纯 `std` 自研 TLS 密码栈或完整 JS 引擎

- **建议：明确禁止列入工程计划（写入非目标）**。自研 TLS 1.3 密码原语与成熟 JS 引擎分别需要数百至上千人日与持续密码学/安全审计；半成品既不能宣称安全，又会误导 AI 调用方。坚持：无 TLS 时 `https://` 在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝，**绝不降级明文 HTTP**；无 JS 时 `browser_evaluate` 与 WebDriver `/execute/*` 返回 `isError: true` / `unsupported operation`，绝不假装执行成功。

### D-3：LICENSE 不一致收敛（必须权利人签署）

现状：`LICENSE` 为 MIT 全文，`Cargo.toml` 为 `MIT OR Apache-2.0`；`docs/supply_chain/LICENSE_DECISION_MEMO.md` 未签署（且备忘录事实表 F3/F4 仍写“2 个 crate”，与当前 5 包不符）。

- **选项 A（推荐）：统一为纯 MIT**。签署备忘录后，代理机械同步根 `Cargo.toml` `license`、成员继承说明、`SBOM.json`、`LICENSE_MATRIX.md` 与 `validate_supply_chain.py` 核对——现有 `validate_supply_chain.py:299` 对 `declared_is_plain_mit` 可判为 `consistent`。
- **选项 B：保留 `MIT OR Apache-2.0` 双许可**。除补 `LICENSE-APACHE`（或 `LICENSES/`）全文外，**必须同步修复 `validate_supply_chain.py:287` 的分支顺序陷阱**：当前只要 `LICENSE` 含 `MIT License` 且声明非纯 `MIT`，代码就先落入 `license_is_mit and not declared_is_plain_mit` 分支，强制走 `validate_mismatch_documented()`（要求备忘录保持未签且签名空白），即使双许可已签署也会校验失败。

### D-4：DEC-02 / DEC-03 选型隔离 POC 授权（JS 引擎 / HTML-CSS 解析组件）

- 上游协议（`docs/assessment/DEC-02-03-poc-protocol.md`）要求“**先完成隔离 POC、填六维表、再提交委员会冻结签署**”，而不是先签字后补实验。
- 需要 owner 明确授权：允许代理在**交付 workspace 之外的独立目录**（如 `F:/XINGTIAN_poc/dec02-boa`）下载指定版本与许可证已核对的第三方候选 crate（访问 crates.io）做实验，**交付仓库的 `Cargo.toml`/`Cargo.lock`/`Cargo.lock` 校验规则零改动**；POC 结果只作为六维评估材料，是否允许主 crate 打破零依赖红线（回到 D-1 路线 B）由 POC 后的 ADR 表决决定。

### D-5：Linux OS 沙箱测试环境与 GitHub 发布保护配置（人类 DevOps/管理员操作）

- **Linux 测试机**：先用 GitHub 托管 `ubuntu-24.04` 跑 2–3 人日沙箱尖刺（验证 user namespace、seccomp、cgroup v2 委派是否可用）；若 cgroup 委派/AppArmor userns 受限，准备一台 Ubuntu 24.04 x86_64 自托管 VM（建议 ≥4 vCPU / 8GB RAM / 40GB SSD，开 cgroup v2 与 userns）。**安全红线**：self-hosted runner 绝不可跑不可信 PR 代码，只允许受保护分支或手动 `workflow_dispatch` 触发。
- **GitHub 治理配置**：创建 `p0-release` Environment（Required reviewers：安全负责人 + 架构负责人）、分支保护、`CODEOWNERS`（`docs/adr/**`、`LICENSE`、根 `Cargo.toml` 修改必须 owner 团队 approve），确定法定 5 角色（架构/内核/安全/QA 工具链/要件方）签署人名单与两次评审会日历（初审与 POC 终审）。

### D-6：`aiweb-headed` crate 的去留定位

- **建议：保留 crate 与二进制壳、lib 化薄壳并正式标注为“冻结的 P10 fixture 展示层”，不投新功能、不删除、不并入 `aiweb-ego`**。
- 原因：删除或合并会同时击穿 `validate_supply_chain.py` 的 5 包硬编码、`validate_wbs_phase10.py`（要求 `apps/aiweb-headed/Cargo.toml` 与 `src/main.rs` 存在）、`validate_sec_catalog_v18.py`（钉死 24 个守卫函数名与测试文件路径）以及 6 项官方红绿门禁（`main.rs` 2 项、`model.rs` 2 项、`contract.rs` 2 项）。

---

## 3. 关键工程与治理病灶核查（后续排期必须避开的坑）

### 3.1 治理与证据链病灶（实测复核）

| 病灶 | 精确位置与行为 | 后果与对策 |
|---|---|---|
| **证据提升自锁** | `validate_traceability.py:12` 断言 56 项全 `未执行`；`validate_sec_catalog_v111.py:501` 遇 `verified_execution.json` 存在即 `fail`；`p16_docs_contract_tests.rs:270` 断言该文件不存在；`test_inventory.py` 同样钉死 56 项未执行 | 真证据落盘当天 `run_all.sh` 和 `cargo test` 必红。只能由人类批准专门的原子迁移 PR（同步升级断言为“凭不可变证据核验”+ 更新 `release_gate.py` + 同步 WBS/门槛与契约测试）；历史 SEC md 字节有 SHA-256 锁定，**绝不可编辑历史 SEC md 去删锚点文本**，只改校验器对“实时状态”的断言分支 |
| **`release_gate.py` 过薄** | 15 行脚本只查文件存在、18 个 P0 `state=='passed'`、三字段 truthy；`release_gate.py` 在 MANIFEST 42 条内，但不在 98 项变异目标内、也无测试钉死其源码文本 | P17 即可加固（保持无真实证据时 `rc=4`）：校验 schema 必填 `environment_digest`、`code_sha == git rev-parse HEAD`、digest 为 64 位十六进制、拒绝占位字符串（如 `"ok"`/`"pending"`）、核对签署批准对应的 ADR 文件状态；为便于测试加 `--root <dir>` 参数，测试只在系统临时目录构造样本，**绝不在仓库 `tests/results/` 写测试证据** |
| **`probe_release_readiness.py` 恒 BLOCKED 且漏算/误算** | 末尾硬编码 `"verdict": "BLOCKED"` 并恒 `return 4`；未签扫描只看 `docs/adr/*.md` 与 `docs/assessment/*.md` 的两个字符串，把无签署栏的 `p16-architecture-plugin-cluster-audit.md` 误判为未签 ADR，却漏掉 `DEC-05-memo.md` 与 `LICENSE_DECISION_MEMO.md`；`:266` 只匹配 POC 协议原句导致人类签字后仍误报；无脚本/CI 调用它 | P17 修正其扫描清单与签署识别规则（显式区分 ADR/DEC 正式文件、决策备忘录与审计/竞品报告），改为按实际计算返回 `verdict`/`rc`（在真条件未满足时仍返回 `BLOCKED`/`4`） |
| **12 项上游 ADR 无本地证据包草案** | 上游 16 项 ADR（`ADR-RED-001..006`、`ADR-DD-001..010`）中，仅 `ADR-DD-006/007/008` 与 `ADR-RED-004` 有本地草案；`DEC-13` 自述“本包不足以支撑立即冻结” | 代理只可为缺失 ADR 撰写 `status: DRAFT_PENDING_SIGNATURE`、签署栏留空的证据包草案（附已有 fixture 证据与缺失 POC 清单），提交人类评审“冻结 / 退回补证 / 维持未冻结”，绝不凑数签署 |
| **母 WBS 门禁 JSON 规则** | `validate_wbs.py` 要求无 `verified_execution.json` 时 `WP-7.06` status 含 `release_gate_blocked`、AC-01..04 `achieved=false`；`validate_wbs_phaseN.py` 要求 `parent_wps` 在母 WBS id 集合内、md 表格含精确 `` `scope` / `status` ``、形似仓库路径的 `exit_evidence` 必须在磁盘存在 | 新 P17 正式 WBS 沿用 P15/P16 模式：`docs/WBS_Phase17_v1.0.md` + `wbs_phase17_index.json` + 新增 `apps/aiweb-console/tests/p17_docs_contract_tests.rs`（Cargo 自动发现，**不动 `run_all` 27 行**）；`parent_wps` 填母 WBS `WP-x.y`；`exit_evidence` 对尚不存在的产物写描述性文字而非伪路径 |

### 3.2 无头池与性能病灶（代码核实）

1. **全局执行无限流、无公平、无超时执行逻辑**：P16 去掉全局单 worker 后，池最多允许 64 会话 × 16 标签 = 1024 个 `BrowserSession`，高并发下可同时拉起大量线程卡在慢上游 IO（单 IO 超时默认 5000ms、connect 3000ms）；`caps.rs` 广告的 `COMMAND_TIMEOUT_SECS=30` 在代码里**没有超时执行实现**（属于能力广告超前于实现，P17/P18 必须补齐真实执行层超时或修正广告口径）。`scheduler.rs`/`fair_queue.rs`/`clock_lease.rs` 均为未接线的 fixture 模型（`fair_queue.rs` 文件头自述 `NOT wired into scheduler`）。
2. **截图大缓冲放大器**：`ops_observe.rs` 的 `op_screenshot` 先按 `draw_w × draw_h`（最大 4000×8000）分配 BGRA 缓冲再降采样到 `max_width`，单次可瞬时分配约 **128 MB** 像素缓冲，且全程持有该会话锁。
3. **`resource_limits.rs` 不能直接喂真实 OS 指标**：该模块保守拒绝规则要求 `rss_bytes == pss_bytes == cgroup_current_bytes` 三者严格相等，且此规则被官方门禁**第 18 项变异**钉死；真实 Linux 上三者几乎永不相等，硬接会导致 100% 拒绝。池级资源预算必须新建独立的纯 `std` 账本模块。
4. **服务端与上游不对称**：本地 `browserd`/`aiweb-mcp` 已有 keep-alive，上游网页抓取仍是短连接 `Connection: close`；同一会话内不同 tab 的 `HttpFetcher` 各自独立 Cookie 罐（多标签不共享登录态）。

### 3.3 已核实的两个池层功能 bug（P17 优先修）

1. **`window/new` 忽略 `activate:false`**：`webdriver_compat.rs` 的 `new_window` 正确传了 `activate` 参数，但 `headless_pool/ops_session.rs` 的 `op_tab_new` 未读取该参数，无条件执行 `entry.active_tab = entry.tabs.len() - 1` 并把新 tab 设为 active。
2. **`op_events` 分页游标跳页**：`headless_pool/ops_observe.rs` 的 `op_events` 返回的 `next_seq` 是 `entry.next_event_seq`（会话全局下一事件序号），而不是本次返回最后一条事件的 `seq + 1`。调用方若按惯例用 `next_seq` 作为下一页 `since_seq`，当本页因 `limit` 截断时会直接漏掉未读完的事件。因 `next_seq` 当前值被 `p16_parallel_pool_tests.rs:595` 附近断言钉住，**保留 `next_seq` 原语义不动，新增 `next_cursor` 与 `has_more`**。

### 3.4 GUI 与门禁脚本钉点（决定重构顺序）

- 官方 98 项变异中有 **21 项**直接钉在 5 个 GUI/main 文件：`ui.rs` 5 项、`browser_window.rs` 7 项、`toon_chrome.rs` 6 项、`aiweb-ego/src/main.rs` 1 项、`aiweb-headed/src/main.rs` 2 项；另有 `aiweb-headed` 的 `model.rs`/`contract.rs` 4 项（该 crate 共 6 项）。98 项变异目标**全部是 `.rs` 文件**（无 Python 脚本）。
- **比 21 项更硬的隐性钉点**：`validate_sec_catalog_v19.py:79,448-475` 强制扫描 `src/ui.rs` 文件内必须存在 8 个 `fn red_p11_02_*` 函数；`ui.rs` 内部单测还用 `include_str!`/源码字符串断言检查自身含 HTML 字面量与 8 个测试函数声明。因此这 8 个函数**不能搬离 `src/ui.rs`**；正确做法是给门禁脚本增加 `"lib": true` 模式（当前只有 `kind = "--bin" if unit_bin else "--test"`），用 `cargo test -p aiweb-console --lib -- --exact ui::tests::<name>` 运行它们，然后再精简仅为 `--bin` 重复编译而存在的 `main.rs` `mod` 树。
- 剩余 12 处 `#[path]`：`aiweb-ego` 10 处（9 处指向 `src/main.rs` 导致全量 GUI 源码在 9 个测试二进制里重复编译，1 处指向 `toon_chrome.rs`）、`aiweb-headed` 2 处（`src/main.rs`）。Cargo 会自动发现 `src/lib.rs` 作为 lib target，**不需要改 `Cargo.toml`**。
- `run_red_green_gate.py` 被多个 GUI 解耦步骤共享修改，必须严格串行合并链，且每次修改 `MUTATIONS` 的 `file`/`target`/`bin` 后都必须跑 `preflight_mutations`（检查 `fixed`/`mutant` 片段恰 1 次匹配）并实跑受影响变异的 `--exact`（确认 `1 passed` 而非 `0 passed` 空转）。

---

## 4. 总体路线图与阶段编排（P17–P19 主工程 + 条件性治理 POC 轨道）

### 4.1 设计原则

- **主工程轨道不被人为外部依赖锁死**：把“纯 std、零下载、无需人类先签字就能写代码”的工作包排入 P17–P19 主线；把依赖“人类批准 crates.io 下载（D-4）”“Linux 沙箱环境（D-5）”“ADR 签署”的重型 POC 单列成**条件性治理 POC 轨道（GOV-POC）**，它们与主线并行但**不阻塞**主线合并。这比把 150+ 人日全塞进一个 P17 更可控。
- **P17–P19 全程保持治理红线不动**：
  - `release_gate.py` 预期输出保持 `rc=4`；56 项 `test_cases` 保持 `status="未执行"`；不创建正式 `verified_execution.json`（P17-GOV-2 的测试只允许在系统临时目录测试 `--root` 样本，测试结束自动清理临时目录，绝不写仓库路径）；
  - `G-P1x-*`/`G-P2x-*` 门槛全部 `achieved=false, evidence_file=null`；ADR/DEC 不代签（新写草案标 `DRAFT_PENDING_SIGNATURE`、签名行留空）；
  - 不改 `Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json`/SEC v1.0..v1.11 文件（唯一例外：owner 签署 D-3 LICENSE 备忘录后，由主会话按签署决议执行一次**专门的 LICENSE 机械同步 PR**，并单独重算 MANIFEST）；
  - `run_all.sh`/`run_all.ps1` 保持 **27 条 `validate_*.py` 行原顺序不变**；官方 `MUTATIONS` 保持 **98 项**（新守卫用自动发现的新 `tests/*.rs` 与分支局部变异证伪覆盖；若未来要扩官方 `MUTATIONS` 数量，必须同步改钉死 98 计数的契约测试，本计划默认不扩）；
  - 不宣称 Chromium/WebKit/Gecko 兼容、不宣称无头浏览器完整实现、不宣称安全验收或 AC-03 优于 Chromium；`p15_docs_contract_tests.rs`/`p16_docs_contract_tests.rs` 钉住的历史 WBS 文案（如 `27 个离线校验器`、`98 项`、`未执行` 等）**保留不动**，P17+ 新能力一律写进新文档与 README 顶部新增块。

### 4.2 时间轴总览（人日为估算假设，非承诺；±30% 属正常波动）

| 阶段 | 建议日历窗口 | 主线工程目标 | 主线代理估算（人日） | 并行条件轨道（仅当 D-3/D-4/D-5 获批） | 阶段末预期治理状态 |
|---|---|---|---|---|---|
| **Week 0（决策周）** | 第 1 周（约 3–5 个工作日日历） | 本计划评审签署；owner 拍板 D-1..D-6；准备 P17 正式 WBS 与契约测试 | 3–5（计划落地与 WBS 起草） | 人类：LICENSE 备忘录签署、GitHub `p0-release` Environment / CODEOWNERS / 评审人名单、自托管 Linux 或托管 runner 尖刺安排 | `release_gate` 仍 `rc=4`；本计划签署后才建正式 P17 WBS |
| **P17（交互与传输地基 + 防自欺与 CI 提速）** | 第 2–5/6 周（约 3.5–5 周） | 会话 Cookie 共享、上游 keep-alive、表单 `fill`/`type`、GUI 两 crate lib 化去 `#[path]`、CI 双 job、`release_gate` 加固与阶段 WBS/文档收口 | **36–52（核心主线，含 WBS/文档收口）；47–71（若叠加全部可选包：12 份 ADR 草案 8–14 + LICENSE 纯 MIT 同步 3–5）** | 若 D-4/D-5 第 1 周已批：启动 **GOV-POC-A**（DEC-02/03 隔离 POC 前置准备）与 **GOV-POC-B**（Linux 沙箱/Broker/WAL 2–3 日尖刺与底座） | `release_gate` `rc=4`、56 未执行；P17 WP 按白名单提升（核心 WP `fixture_tests_passed`） |
| **P18（池级背压公平、事件与样式体验、GUI 深拆、性能测量基座）** | 第 6–11 周（约 5–6 周） | 全局准入闸/截图内存预算/真实超时、长轮询 `next_cursor`、外链 CSS、MCP `outputSchema`、GUI S2/S3 解耦、`perf_harness` 框架 | **43–66**（含阶段 WBS/文档/MANIFEST 收口 5–8） | GOV-POC-A/B 主力实验期（Boa 隔离 POC、Stylo/html5ever 对比、namespace/seccomp/cgroup + Broker + WAL 红绿）→ 第 9–11 周提交委员会终审 | `release_gate` 预期仍 `rc=4`；GOV-POC 产出仅作 ADR/DEC 证据包，不代签 |
| **P19（协议补缺收尾、策略链钩子、性能/稳定性实跑、门禁分片提速）** | 第 12–16 周（约 4–5 周） | WebDriver 静态补缺、收紧型 fetch hook 链、红绿门禁跨 worktree `--shards` 提速为核心必选；会话状态导出/恢复、2h soak 与本地 5 轮 A/B、路线 B/C ADR 预研文档为可选 | **16–24.5（核心必选，含收口）；26–40.5（含全部可选包 10–16）** | 若委员会批准路线 B 或 C 的 ADR，则另立 P20 专项（本计划不预支其排期） | 视人类签署与真实沙箱证据决定是否进入“门禁迁移 PR”评审；**未满足前绝不 promote** |

> **与治理调研原始估算的差异说明**：治理专项独立估算（含 P17 内完成全部 Boa/Stylo/沙箱 POC）给出 52–79 代理工程师人日 + 18–32 人类评审人日、3 轨并行日历 7–10 周；真实 `release_gate` `rc=0` 长程估算为 9–18 个月、300–550 人日。本计划把重型 POC 从“P17 必做主线”移到与主线解耦的 **GOV-POC 条件轨道**，目的是避免纯 `std` 无头产品线因外部授权或 Linux 沙箱环境未到位而整体停摆；GOV-POC 轨道本身的人日/时间估计不打折，仍按上述量级预留（P17 尖刺与准备约 12–18 人日，P18 主力 POC 约 40–60 人日 + 12–20 人类评审人日，POC 失败退回补证另计）。

---

## 5. P17 详细工作包与并行波次（推荐立即执行的下一迭代）

P17 建议 4 条并行 worktree 波次推进。每个工作包独立分支（命名 `wp-p17-<slug>`）、独立 worktree、**独立本地 `CARGO_TARGET_DIR`**（严禁共享全局 target 造成指纹串扰）。完成后逐个 `git rebase dev`（显式检查 `REBASE_RC=0`，失败不得用 `&&` 继续 merge）→ `git merge --no-ff` 合回 `dev`，保留正式 `wp-*` 分支，临时 worktree 用 `git worktree remove` 清理（严禁 `rm -rf`）。严禁触碰用户未跟踪文件（`继续推进开发.miora`、`.workbuddy/memory/*`），严禁杀非本代理启动的进程。

### 5.1 P17 Wave 1（四条完全可并行的轨道）

| 新 WP 编号（建议） | 工作包名称与分支建议 | 核心范围与实现要点 | 主要涉及文件（所有权边界） | 可量化验收标准 | 局部变异证伪点（红 `rc=101` → 字节 SHA-256 恢复 → 绿 `rc=0`） | 估算人日 |
|---|---|---|---|---|---|---|
| **P17-01** | 上游会话传输层：共享 Cookie 罐 + keep-alive 池 + `activate` 修复（`wp-p17-transport`） | ① 新建 `crates/aiweb-core/src/cookie_jar.rs`（RFC 6265 有界子集：host-only/domain 后缀点边界、path 边界、Secure 标记、Max-Age/Expires 简化处理；**不实现 Public Suffix List**；内存 `Mutex` 中毒恢复）；同 session 跨 tab 共享 `Arc<Mutex<CookieJar>>` 与连接池上下文，跨 session 隔离。② `HttpFetcher` 按 origin 连接池（空闲连接上限、idle 超时、`Connection: close` 响应或 EOF 不入池、仅未收到任何响应字节时陈旧连接允许重试 1 次防非幂等放大）。③ 响应分帧加固（多 `Content-Length`/`TE+CL` 冲突拒绝、响应 `Connection` token 解析、总 wall-clock deadline）。④ `op_tab_new` 消费 `activate` 参数修 `window/new` bug（该函数本 WP 独占修改） | `crates/aiweb-core/src/http_client.rs`（保留全部 6 处门禁 `fixed` 片段原样）、新增 `cookie_jar.rs`、`lib.rs`（加一行 mod）、`headless_pool/{session,pool,util,ops_session}.rs`；测试新增 `tests/p17_http_transport_tests.rs`、修改 `p16_parallel_pool_tests.rs` **仅 Cookie 测试段（约 :320-410）**；新增池 `window/new` `activate:false` 测试 | 新增核心/池集成测试 **≥24 个**；20 次同 origin 连续 GET 服务端观测 TCP accept **≤3 次**；跨 tab Cookie 共享、跨 session 0 泄漏、`Path=/foo` 不泄漏到 `/foobar`、`notexample.com` 不收 `example.com` Cookie；`https_tls_unsupported_pure_std`、`egress_blocked`、`too_many_redirects` 错误串不变；`op_tab_new` `activate:false` 时保持原 active tab | ① 删 Cookie path 边界点检查；② 删 domain 点边界检查；③ 入池前忽略 `Connection: close`；④ 允许 TE+CL 共存按 CL 优先；⑤ 陈旧连接超时后无限重试导致服务端收到请求数 >1；⑥ `op_tab_new` 强制改 `active_tab` | **10–14** |
| **P17-02** | 可写 DOM 表单值模型与 `fill`/`type`/`input_value` 全链路（`wp-p17-form-value`） | ① `BrowserSession`/`page` 增加按节点 live value 状态（text/textarea/password/select 初值读取；`select` 校验 option 存在；拒绝 `type=file`、checkbox/radio 非文本模型与 >64KiB 值；重导航清空 live 表、失败导航保留旧值；属性 `value` 与 live `value` 分离）。② 池 `CANONICAL_OPS` **28→31**（`fill`、`type`、`input_value`）+ `PoolOperationPlugin` 注册同步；layout 显示值一致且 password 掩码；接入 `handoff` epoch fencing 与 `@N`/generation 防陈旧。③ MCP 工具 28→31（`browser_fill`/`browser_type`/`browser_input_value`）；WebDriver `/element/{id}/value` 与 `/clear` 上线（`value` 语义定为**追加**并在文档写死，`clear` 清空；或定为替换亦可，但必须写死且全链路一致）。 | **独占**：`caps.rs`、`registry.rs`、`mcp_catalog.rs`、`mcp_tools.rs`、`mcp_protocol.rs`、`webdriver_compat.rs`、`crates/aiweb-core/src/browser.rs`、`layout.rs`；新增 `headless_pool/ops_form.rs` 与 `headless_pool.rs` mod 行、`ops_element.rs`（仅 `element_info` 的 live `value` 字段）；测试新增 `tests/p17_form_value_tests.rs`（core）与 `tests/p17_form_api_tests.rs`（console），更新 `p15_mcp_tests.rs`（`browser_fill` 原 isError 断言改成功）、`p15_webdriver_tests.rs`（把 `/value` `/clear` 移出拒绝数组加正向测试）、`p16_parallel_pool_tests.rs` **仅 :747 附近 28→31 计数段** | 核心表单状态机测试 **≥14**、console 池/REST/WebDriver/真实 stdio MCP 集成测试 **≥20**；密码在 snapshot/layout/element_info 文本中掩码；`file` input/非法 select/超长值返回 HTTP 400 `invalid_argument`（MCP `isError:true`），旧 ref 409 `stale_element_reference`，human 持权 409 `control_owner_conflict`；`browser_evaluate`/`/execute/*` 仍 unsupported；常规页单次 fill+layout 平均 <50ms（宽松上界） | ① `element_info` 退回读 HTML `value` 属性；② 去掉 `fill` 的 handoff epoch 检查；③ `type` 误写成覆盖；④ 移除 `type=file` 拒绝；⑤ 删 password 掩码分支；⑥ `call_tool_via_pool` 残留把 `browser_fill` 路由到 unsupported | **11–15** |
| **P17-03** | `aiweb-ego`/`aiweb-headed` lib 化去 `#[path]` 与冻结壳定位（`wp-p17-gui-lib`） | ① 新增 `apps/aiweb-ego/src/lib.rs` 与 `apps/aiweb-headed/src/lib.rs`（Cargo 自动发现，**不改 `Cargo.toml`/`Cargo.lock`**），把 `main.rs` 中纯模型/窗口/契约模块声明移入 lib 根，`main.rs` 改为薄 `fn main()` 调用 lib 入口；保留必要的 bin 专用导出以兼容门禁。② ego 10 处、headed 2 处测试 `#[path]` 改为 `use aiweb_ego as app;` / `use aiweb_headed as app;`（测试文件名与测试函数名不变，满足 SEC v1.8/v1.9/v1.10 等校验器按文件扫守卫函数名的规则）。③ 若个别官方门禁 `target` 或 `file` 需调整，仅改对应 dict 字段且保证 `fixed`/`mutant` 片段在新路径仍 `count==1`、`--exact` 跑 `1 passed`。④ 文档明确 `aiweb-headed` 为冻结 P10 展示薄壳 | `apps/aiweb-ego/src/{main.rs,lib.rs}`、`apps/aiweb-headed/src/{main.rs,lib.rs}`、两 crate 的 `tests/*.rs`（仅 `#[path]`/use 头部与 `use crate::` 可见性修正）、`tests/scripts/run_red_green_gate.py` **仅必要条目 dict**（若测试全在 tests target 且函数名不变，可能只需极少量改动） | 两 crate `tests/` 的 `#[path` 由 12 → **0**；`cargo test --workspace --all-targets --offline` 全绿且这些测试文件顶层 `#[test]` 函数名集合与基线逐一相等；27 个离线校验器 rc=0（SEC 校验器仍能在原文件路径找到原函数名）；`preflight_mutations` 0 错误；受影响门禁变异实测红 `rc=101` → 绿 `rc=0` | 每调整 1 个门禁 `target`/`file` 映射，就对该条目实跑 1 次 mutant（断言红为 `test_failed` `rc=101` 而非编译错误或 0 测试运行） | **3–5** |
| **P17-04** | CI 双 job 并行与缓存 + `release_gate.py` 加固与追踪口径说明（`wp-p17-ci-gov-hardening`） | 分两个独立提交、同一分支内先后合并（**若评审希望更细粒度也可拆成两个 worktree**：P17-04a 只改 `.github/workflows/ci.yml`，P17-04b 只改 `release_gate.py`/探针/文档）：<br>**04a（CI）**：`.github/workflows/ci.yml` 拆为 `offline-rust-tests`（跑 `bash tests/scripts/run_all.sh`）与 `red-green-mutation`（跑 `python3 tests/scripts/run_red_green_gate.py`，并上传 `red_green_matrix.json` 为独立 artifact 归档，不覆盖仓库跟踪文件）两个独立 `ubuntu-latest` job；设 `timeout-minutes`；用官方 `actions/cache@v4` 缓存 `target` 与 `.mutation_target`（两者路径/缓存键隔离，不与普通开发 target 混用）。<br>**04b（治理加固）**：加固 `release_gate.py`（新增可选 `--root` 供测试注入临时目录；校验 `environment_digest` 等全部 schema 必填字段、`code_sha == git rev-parse HEAD`、digest 格式、非占位批准列表，并默认核对签署 ADR 文件不含 `DRAFT_PENDING_SIGNATURE`）；修正 `probe_release_readiness.py` 扫描集合、原句匹配陷阱与恒 `return 4` 硬编码（无真实证据时仍输出 `BLOCKED` 并 rc=4）；`docs/WBS_v1.0.md` **追加** §11.15 追踪口径对齐说明（不改历史 WP 状态断言所需字段、不动 `WP-x.y` 集合；`wbs_index.json` 仅修正 `next_phase_plan` 指针为最新阶段文档路径并在 `notes` 记录双轨口径，不碰 WP-7.06/M0 门槛状态）。 | `.github/workflows/ci.yml`；`tests/scripts/release_gate.py`、`tests/scripts/probe_release_readiness.py`、`docs/WBS_v1.0.md`（仅文末 §11.15 追加）、`tests/results/wbs_index.json`（仅 `next_phase_plan`/`notes`）；测试新增 `apps/aiweb-console/tests/p17_release_gate_hardening_tests.rs`（调用 `--root` 指向 `std::env::temp_dir()` 下自建临时目录）与 `MANIFEST.sha256`（单独提交重算，`release_gate.py` 在 42 项内） | CI 两个 job 各自 `conclusion=success`；P17-04a 合并后 CI push 总墙钟相对 P16 基线 6m10s 下降 **≥30%**（同仓库同类提交实测对比）；`release_gate.py` 默认无证据仍 `rc=4`；临时目录测试 **≥12 个**（缺 `environment_digest`、`code_sha` 不等于 HEAD、digest 为 `"ok"`、假签名占位、缺证据文件等均拒绝；完整合成结构校验测试通过仅证明脚本逻辑，且显式标记合成 fixture 非出关证据）；母 WBS `validate_wbs.py` 与全部 27 校验器 rc=0；MANIFEST 42/42 与 HEAD blob 一致 | ① 把 `code_sha` 比对改成非空即过 → 错 SHA 临时样本测试变红；② 去掉 `environment_digest` 必填检查 → 缺字段样本测试变红；③ 把占位串黑名单删掉 → `"ok"` digest 样本测试变红；④ 探针恢复恒 `return 4` → 正/负分支单测变红（仅测函数返回值，不碰仓库门禁） | **7–11**（04a 2–3 + 04b 5–8） |

**Wave 1 并行冲突核查**：
- P17-01 与 P17-02：代码源文件几乎不交（P17-01 主改 `http_client.rs` 与 `ops_session.rs`/`pool.rs`/`session.rs`/`util.rs`；P17-02 主改 `browser.rs`/`layout.rs`/`caps.rs`/`registry.rs`/`mcp_*`/`webdriver_compat.rs`/`ops_form.rs`）。共同触碰文件仅为 `p16_parallel_pool_tests.rs`（不同段落：Cookie 段 vs :747 计数段）、`pool.rs`（若 P17-02 需池级辅助构造函数）与 `util.rs`（P17-02 若不动 `op_click` 则完全不碰；约定 `util.rs` 归 P17-01 修改，P17-02 通过 `ops_form.rs` 内部辅助函数实现以避免交叉）。后合并者 rebase 解小冲突即可。
- P17-03 只改 `aiweb-ego`、`aiweb-headed` 与门禁脚本（若改 `run_red_green_gate.py`），与 P17-01/02/04 **零源码重叠**（与 P17-04 的文件完全不同，P17-04 不改 `run_red_green_gate.py`）。
- P17-04 不改任何 `.rs` 生产代码与 `MUTATIONS`（契约测试只新增 `tests/p17_release_gate_hardening_tests.rs`），与 P17-01/02/03 无代码冲突；若后续 owner 批准可选包 `P17-ADR-DRAFT` 新增 `docs/adr/*.md` 未签草案，注意 ADR 格式校验与探针扫描口径同步。

> **P17 可选治理附加包（不阻塞主线，按需另开 worktree）**：
> - **`P17-ADR-DRAFT`（12 项缺失上游 ADR 证据包草案初稿，8–14 代理人日）**：仅在 owner 同意后启动。为缺失的 12 项上游 ADR 各起草一份 `status: DRAFT_PENDING_SIGNATURE`、签署栏留空的 `docs/adr/ADR-*.md`（写明议题、现有 fixture 证据、缺失 POC、回退/未决项），同步确认 `probe_release_readiness.py` 扫描口径能把它们正确识别为“已建草案但未签署”（而非漏扫或误扫非 ADR 文件），并核对 `docs/adr/` 命名与相关校验器规则。只供人类委员会“退回补证/维持未冻结/确认可进入评审”，不代签。
> - **`P17-LICENSE-SYNC`**（纯 MIT 选项 3–5 人日；双许可选项 5–8 人日）：见 §5.2 第 2 条，仅 owner 签署后启动。

### 5.2 P17 Wave 2（Wave 1 合并后，主线剩余收尾与正式 WBS 建立）

1. **P17 正式 WBS 与文档同步（`P17-DOC`）**：
   - 在 P17 代码基线确定后（也可在 Wave 1 开工初先建 `planned` 基线再按合并提升，推荐后者，符合 P15/P16 惯例），建立 `docs/WBS_Phase17_v1.0.md` + `tests/results/wbs_phase17_index.json` + `apps/aiweb-console/tests/p17_docs_contract_tests.rs`（沿用 P15/P16 模式，不加 `run_all` 第 28 个 Python 校验器）。
   - 索引 JSON 中 `parent_wps` 映射到母 WBS 真实 `WP-x.y`（例如 Cookie/传输映射 `WP-3.05` 的相关子集说明、表单/快照映射 `WP-4.02`/`WP-4.03`、公平准入映射 `WP-5.01`、GUI 工程债映射 `WP-7.01`/`WP-8.01`、证据治理映射 `WP-7.06`/`WP-8.03`），`blocking_decisions` 只写合法的 `DEC-xx`/`ADR-RED-xxx`/`ADR-DD-xxx`/`DD-xxx` 格式 ID。
   - `G-P17-1..4` 全部 `achieved=false, evidence_file=null`；`exit_evidence` 不写尚不存在的假文件路径（写描述性交付物或已存在的路径）；md 表格行含精确 `` `<scope>` / `<status>` ``，且 md 中出现的所有 `P17-\d{2}` token 必须恰好等于正式 WP ID 集合（契约测试里不要拿 `P17-99` 举例）。
   - 同步双语 README 顶部新增 P17 更新块（中英文数字一致）、更新 `capabilities_document()` 描述性字段与 MCP `HONESTY_BOUNDARY_TEXT`（注意 P17-02 已改过 `HONESTY_BOUNDARY_TEXT`，文档收尾只做核对不重复改冲突行）；写 `evidence/execution_<date>_p17_*.md` 与交付同步证据。
   - 若 P17-01/02 改变了上游 Cookie/keep-alive/表单能力，在 `docs/design/P17_Core_Capabilities_v1.0.md` 新建能力矩阵（含明确仍不支持项：JS、HTTPS、form action POST 提交、文件上传、JS input/change 事件派发、图片渲染），**不改 P15 竞品矩阵与 P15/P16 历史 WBS 钉值文本**。若 P17-02 未在 Wave 1 全部完成（15 人日上限超期），允许顺延到 P17 Wave 2 首段，其余包先合入。
2. **LICENSE 签署后机械同步（`P17-LICENSE-SYNC`，条件触发）**：
   - 仅当 owner 已签署 `LICENSE_DECISION_MEMO.md`（选 A 纯 MIT）后才启动：先修正备忘录 F3/F4 的“2 个 crate”过时描述为 5 包（在 owner 签署前修正事实再交签，不要签完再改已签文本！——**顺序红线：先修备忘录事实基线 → owner 签字 → 再改 Cargo.toml/SBOM/校验器**）。
   - 代理改根 `Cargo.toml` `license = "MIT"`（及成员 crate 继承核对）、`SBOM.json`、`LICENSE_MATRIX.md`，跑 `validate_supply_chain.py` 达 `consistent`；若 owner 选 B 双许可，则按 D-3 同步修 `validate_supply_chain.py:287` 分支与 `LICENSE-APACHE` 文本（这条路径改动面更大，需额外 +2–3 人日与完整供应链红绿测试）。
   - `Cargo.toml`、`release_gate.py`（若同批变化）等在 42 条 MANIFEST 内的文件变更后，单独重算 `MANIFEST.sha256` 并独立提交。

---

## 6. P18 详细工作包与并行波次（第 6–11 周量级）

P18 围绕“池级背压与资源治理、事件/样式/协议体验、GUI 深解耦、性能测量基座”四条线展开，外加条件性 GOV-POC 重型实验轨道。

### 6.1 P18 主工程工作包

| WP 编号（建议） | 工作包与范围 | 依赖与串行/并行约束 | 主要涉及文件 | 量化验收与变异证伪重点 | 估算人日 |
|---|---|---|---|---|---|
| **P18-01**（全局准入与资源预算，对应 Scale S4） | `HeadlessPool` 纯 `std` 全局准入闸（Mutex+Condvar 许可计数，不恢复全局 actor）：默认全局并发执行许可（如 16，可配置）、有界队列与每会话 pending 上限（防同会话慢任务堆积 OOM）、按 `tenant` 标签的加权公平准入（权重来自可选参数，缺省 1）；新建 `resource_budget.rs` 独立池级资源账本（会话/tab 数、累计在途字节、并发许可、拒绝计数），**不把 OS RSS 喂给要求三值相等的 `resource_limits.rs`**；实现 `COMMAND_TIMEOUT_SECS` 对应的真实操作级 deadline 执行与超时可取消边界（或在 `caps.rs` 明确区分软 deadline 与硬抢占）；重构 `op_screenshot` 消除“先分配最大 4000×8000（~128MB）再降采样”的峰值放大（按目标缩放直接分块光栅化/裁剪缓冲上限，或收紧 `max_width` 硬上限并文档化） | **不与其他改 `pool.rs`/`ops_observe.rs`/`ops_batch.rs` 的包并行改同函数**。与 P18-02（外链 CSS，改 core `browser.rs`）和 P18-04（GUI 深拆 S2，改 `ui.rs`/`browser_window.rs`）**可并行**；与 P18-05（长轮询）串行（P18-01 先合） | 新增 `headless_pool/admission.rs`、`resource_budget.rs`、`tests/p18_pool_admission_tests.rs`；改 `headless_pool.rs`、`pool.rs`、`ops_batch.rs`、`ops_observe.rs`（截图部分）、`caps.rs`（**不改 `CANONICAL_OPS` 数量与顺序**，只加描述字段）、`error.rs`（如加 `pool_overloaded` 429 映射，同步检查 WebDriver/MCP 错误映射测试） | 新增集成测试 **≥16 个**：并发 64 请求下在途执行数 ≤ 许可上限；超额请求按契约排队或快速返回 429 `pool_overloaded`（不无限建线程/队列）；有界 pending 拒绝；权重 2:1 多窗口统计吞吐比落在合理区间（用确定性受控慢任务与宽松统计界防 flaky）；慢操作超 deadline 返回超时错误；截图在限制参数下峰值分配显著下降（如 ≤16MB 级，按最终实现目标写死）且图像尺寸正确。<br>变异证伪：① 准入闸计数改为不阻塞直接放行 → 并发上限测试红；② 队列深度上限检查删掉 → pending 上限测试红；③ 截图恢复全尺寸中间 BGRA 缓冲（用预算账本分配计数钩子断言分配上限）→ 峰值预算测试红 | **8–12** |
| **P18-02**（有预算外链 CSS，对应 Core P18-B） | `<link rel=stylesheet>` 有预算外链加载：按 DOM 源顺序与内联 `<style>`/`style` 属性做正确层叠；上限 ≤16 表、单表 512KiB、总 4MiB、总时间预算 3s；相对 `href` 解析；只经 `HttpFetcher`（仅回环 `http://`）抓取；外链 404/超时/`https`/公网/`file://` 主文档链接/超预算均**跳过并记结构化 `warnings`**，绝不让主文档 http 导航失败；显式不抓 `@import`、不加载 `<img>` 与 CSS 背景图（不发网络请求） | 依赖 **P17-02（表单 `browser.rs` 改动）已合并**（`load_target` 顺序：parse DOM → 外链 CSS 收集合并 → Stylesheet 构建 → 初始化表单值与 layout）。与 P18-01、P18-03、P18-05 无 core `browser.rs` 交集；若把 warnings 附加到 navigate 返回的 `ops_nav.rs`，独占该文件的 `op_navigate` 函数段 | 改 `crates/aiweb-core/src/{browser.rs,css.rs}`、可选 `ops_nav.rs` 单点；新增 `crates/aiweb-core/tests/p18_external_css_tests.rs` | 新增测试 **≥12 个**（cascade 源顺序、相对 URL、16 表/512KiB/4MiB 截断、3s 预算跳过、外链失败保留 inline/`<style>`、https/公网外链监听计数 0、图片/`@import` 请求计数 0）。<br>变异证伪：① 子资源绕过 `self.fetcher` 裸连 → https/公网 0 请求测试红；② 数量/字节预算检查禁用 → 上限测试红；③ 外链失败改 `?` 传播中断主导航 → 降级测试红；④ `<link>` 与 `<style>` 顺序颠倒 → cascade 顺序测试红 | **5–8** |
| **P18-03**（MCP `outputSchema` 与注解，对应 Core P18-C） | 为当前全部 MCP 工具（P17 落地后 31 个；按实际 `CANONICAL_OPS` 动态遍历）编写具体 `outputSchema`（描述 `structuredContent` 而非原始文本 content；截图二进制走 image content 块，`data_base64` 不设为 `required`；`additionalProperties` 在 output 保持 `true` 防未来新增字段违约）；`openWorldHint`/`readOnlyHint`/`idempotentHint`/`destructiveHint` 与池副作用一致；`tools/list` 收到非空未知 `cursor` 返回 JSON-RPC `-32602`（文档声明工具目录小、不分页返回全量）；若 P18-05 未加 `browser_events.wait_ms` 的 MCP schema，统一由本包补 `browser_events` 那一个 schema 函数 | 依赖 **P17-02 已合并**；与 P18-05 协调 `mcp_catalog.rs`：**本包独占 `mcp_catalog.rs` 除 `browser_events` 外的 schema/注解**，`browser_events` 的 `wait_ms` schema 行统一放在本包改（P18-05 只改池与 REST），从而两者**零 `mcp_catalog.rs` 冲突、完全并行** | 改 `mcp_catalog.rs`、`mcp_tools.rs`（单测断言）、`mcp_protocol.rs`（`tools/list` cursor 分支及单测）；新增 `tests/p18_mcp_schema_tests.rs`（不改旧测试断言，只加新文件） | 新增测试 **≥8 个**：全部工具 `outputSchema` 含非空具体 `properties`（非纯占位 `{}`）；对真实池调用典型工具校验 `structuredContent` 满足 schema required/类型；注解与只读 op 分类表交叉一致；未知非空 `cursor` 返回 `-32602`；`browser_evaluate` 仍不在工具目录。<br>变异证伪：① `browser_screenshot` required 强加 `data_base64`；② `browser_navigate` `idempotentHint` 改 `true`；③ 忽略未知 `cursor` 返回全量；④ 某工具 `outputSchema` 退回纯占位 | **3–5** |
| **P18-04**（GUI 深解耦与门禁 `--lib` 迁移，对应 Scale S2→S3 **严格串行子链**） | 分两段先后合并（不可并行）：<br>**S2（5–8 人日）**：① 给 `run_red_green_gate.py` 的 `run_test` 增加 `"lib": true` 分支（`kind = "--lib" if m.get("lib") else ...`，保持未标 `lib` 的条目行为 100% 不变），同步契约测试验证 `cargo_mode` 字段。<br>② `ui.rs` 内 8 个 `red_p11_02_*` 函数**保留在 `ui.rs` 原文件不动**（满足 `validate_sec_catalog_v19.py` 与 `include_str!` 自断言），把 3 个 `bin: true` 且指向 `ui::tests::red_p11_02_*` 的门禁条目改为 `lib: true` 跑 `--lib`（`#55/#59/#60` 中若还有其他 `ui::tests::*` 条目，在 SEC 校验器允许的前提下把纯逻辑测试移到 `tests/` 集成目标并更新 `target`/`file`；受 SEC v1.9 钉住的 8 个函数一律走 `--lib`）。<br>③ 把 `ui.rs` 中可独立纯函数/非钉住 HTML 段落抽到新子模块 `ui_sections/`，`browser_window.rs` 的平台/Chrome 逻辑抽纯模块，随后精简 `aiweb-console/src/main.rs` 仅为兼容而保留的冗余 `mod` 树（改前全量核对 98 项无任何 `bin:true` 依赖它）。<br>**S3（5–8 人日）**：`toon_chrome.rs` 纯几何/热区/安全槽位计算抽到 `chrome_layout_rules.rs`（`aiweb-ego/src/lib.rs` 加 mod），1310 行 `render_toon_chrome` 拆为多个职责明确的私有分段函数（纯移动不改像素输出），迁移门禁 #80/#90–#94 等对应 `file`/`target` 并逐项红绿实测 | **强依赖 P17-03（ego/headed lib 化）已合并**；S2 与 S3 **内部串行**；与 P18-01、P18-02、P18-03、P18-05 **源码文件零重叠**（除 `run_red_green_gate.py` 只允许 S2→S3 顺序修改，其他包一律不改门禁脚本）。`red_green_matrix.json` 不在开发分支局部提交，统一在合并验收时由官方脚本生成 | `tests/scripts/run_red_green_gate.py`（本阶段唯一改它的轨道）、`apps/aiweb-console/src/{ui.rs,main.rs,lib.rs}` 与新增 `ui_sections/*.rs`、`apps/aiweb-ego/src/{browser_window.rs,toon_chrome.rs,chrome_layout_rules.rs,lib.rs}`、相关集成测试文件头部与断言增强（不减少测试函数） | S2/S3 每段完成均满足：① `preflight_mutations` 98 项 **0 错误**；② 所有被改 `file`/`target`/`lib`/`bin` 的条目逐条实跑 `--exact` 输出 `1 passed`；③ 合并前在干净分支 HEAD 跑一次**官方 98 项端到端红绿门禁 98/98 PASS**；④ `validate_sec_catalog_v19.py`（含 `--require-guards`）及全部 27 校验器 rc=0；⑤ `cargo fmt --all -- --check` 与 `clippy -D warnings` rc=0；⑥ 抽取纯函数的新模块另有新集成测试与局部变异证伪，证明不是只搬测试不改产品 | **10–16**（S2 5–8 + S3 5–8） |
| **P18-05**（事件游标修正与有界长轮询，对应 Core P18-A） | 池 `events` op 新增 `next_cursor`（返回最后一条事件 `seq+1`，空结果时 `== since_seq`）与 `has_more`（预取 `limit+1` 判定精确边界），**保留旧 `next_seq` 原值不变兼容既有测试**；新增 `wait_ms` 参数（默认 0 立即返回兼容旧行为，上限 clamp 或超范围 400，文档写死一种并测试）；用每会话 `Arc` 通知原语（`Mutex`+`Condvar` 或独立事件 Condvar，回调 push 事件时 notify_all）实现**等待时不持 `SessionEntry` 锁**的长轮询；REST `/api/v1/events` 支持 `wait_ms`；MCP 的 `browser_events.wait_ms` schema 按约定交给 P18-03 添加（本包若先于 P18-03 合并则保留 schema 后补单测说明） | **必须排在 P18-01（全局准入闸）合并之后**启动/合并（因两者都碰 `pool.rs` 与 `ops_observe.rs` 邻近区域；约定 P18-01 只改截图函数与准入包装，P18-05 只改 `op_events` 与 session 通知字段，错峰合并冲突极小） | `headless_pool/{ops_observe.rs,session.rs,pool.rs}`（仅在 push_session_event 加 notify 点）、`headless_api.rs`（确认 `wait_ms` query 白名单透传）；新增 `tests/p18_event_longpoll_tests.rs`；**不改 `headless_http.rs` 连接复用主逻辑**（长轮询在应用层有界 sleep/wait 后正常返回 JSON 响应，不是无限流式 socket） | 新增集成测试 **≥10 个**：`next_cursor` 多页遍历 0 丢失 0 重复、空结果不前进、恰等于 limit 边界 `has_more` 正确、`wait_ms` 缺省立即返回、有事件在 100ms 产生时唤醒延迟 <200ms、无事件 `wait_ms=1000` 返回耗时在 [1000ms, 1300ms] 且等待期间同 session `navigate`/`session_info` 不被卡死、长轮询期间 session 被关闭能退出不永久挂起。<br>变异证伪：① `next_cursor` 改用 `entry.next_event_seq` → 边界翻页测试红；② 把长轮询放进 `with_session` 持锁睡眠 → 同会话不阻塞测试超时变红；③ `has_more` 边界计算错 → 边界测试红 | **4–6** |
| **P18-06**（性能与稳定性测量基座，对应 Scale S5 前半） | 新建独立 `apps/aiweb-console/examples/perf_harness.rs`（**不改 `p16_bench.rs` 的指标名与输出契约**）与 `src/perf_stats.rs`（确定性种子 PRNG、样本排序、p50/p95/p99、均值/标准差、配对差值 bootstrap 或 t 区间近似纯 std 实现）；分层场景集（L1 纯池内导航/extract/快照、L2 含本地 fixture HTTP 与慢端点混合、L3 公平性长/短任务混合——公平性断言接入 P18-01 的 `pool_admission_metrics`）；跨平台只读进程资源采样：Linux 读 `/proc/self/status`（VmRSS/VmHWM）与 `/proc/self/stat`（utime+stime），Windows 用最小 `extern "system"` FFI（`GetProcessMemoryInfo`/`GetProcessTimes`）封装为安全函数（仅标准库链接 `kernel32`/`psapi` 系统库，不引 crate）；预注册配置 JSON（冻结任务集 SHA-256、随机化种子、轮数 ≥5、非劣/改善判定公式）与单元测试；跑 30min 工程校准 soak（非正式 ST 出关） | 框架开发可在 P18 初基于 `dev` 并行启动；`mixed_long_short_fairness` 指标断言在 P18-01 接口冻结后联调。性能实跑测量期间**同机不得并行跑 cargo 构建或其他 benchmark/soak**（可与其他只写代码不跑测试的 worktree 错时） | 新增 `apps/aiweb-console/src/perf_stats.rs`、`lib.rs` 一行 mod、`examples/perf_harness.rs`（或拆 `examples/perf_harness/*.rs` 子模块，避免单文件超大）、`tests/perf_stats_tests.rs`、预注册配置 `docs/assessment/p18-local-perf-preregistration.json` 与报告 md | `perf_stats` 已知样本集百分位/均值/区间单测 **≥12 个**；`p16_bench` 原输出 key 集合与语义不变；同一场景 `--rounds 5` 产出含 p50/p95/p99/RSS 峰值增量的结构化 JSON；预注册文件含任务集哈希与排除规则；30min 校准 soak 无进程崩溃、句柄/会话数无单调失控增长（给出实测区间） | **8–11** |

### 6.2 条件性治理 POC 轨道（GOV-POC，仅在 D-4/D-5 人类批准后启动）

该轨道不阻塞上述 P18 主工程合并，产出**仅供人类委员会评审签署的 POC 证据包**（`DRAFT_PENDING_SIGNATURE`）。代理绝不把 POC 代码塞进交付 workspace 主依赖图，也不代签结论。

| 子轨道 | 内容 | 前置人类批准 | 关键产出与红绿证据 | 估算 |
|---|---|---|---|---|
| **GOV-POC-A1（DEC-02 JS 引擎隔离 POC）** | 在仓库外独立目录（如 `F:/XINGTIAN_poc/dec02-boa/`）建立独立 Cargo 项目，测试 Boa 候选版本的 `interrupt` 死循环中断、微任务次序、跨 Context 隔离、启动耗时与 RSS 微基准、DOM host trait 适配可行性与许可证闭包 | D-4（crates.io 下载授权）、owner 对许可证闭包的预审 | 4 类必备红绿日志（死循环中断、跨 realm 污染拒绝、超时预算、host 绑定错误）、许可证闭包清单与六维评估表草案 | 12–18 人日（另需人类评审 3–5 人日） |
| **GOV-POC-A2（DEC-03 HTML/CSS 解析与样式对比 POC）** | 独立目录对比 html5ever / Stylo 限时 spike（建议 Stylo 限 3–4 人日封顶，超时即按实测成本记录“集成代价高”）与现有自研子集在畸形 HTML 树构造、CSS 层叠、Chromium 几何差分容差上的差异；填 trait 可替换性与迁移成本六维表 | D-4 | 畸形 HTML 红测、几何差分报告（容差预登记，超容差如实记失败而非放宽阈值）、维护/许可证成本表 | 12–16 人日（人类评审 3–4 人日） |
| **GOV-POC-B（Linux OS 沙箱 + 网络 Broker + 持久 WAL POC）** | 在 Linux 环境（托管或自托管 VM）实现：namespace/mount/seccomp/cgroup v2 沙箱启动器与进程树回收（fail-closed）；独立网络出口 Broker（支持 GET/POST 真实 socket、完整 `EffectPermit` 字段校验、重定向与 DNS rebinding 负例，netns/veth 隔离拓扑测试）；纯 std 写前日志 WAL（`fsync` 落盘 + SIGKILL 崩溃恢复对账） | D-5（Linux 环境、cgroup 委派）、安全评审人提前介入设计 | 沙箱逃逸/资源超限拒绝测试、无 `EffectPermit` 的 POST 拒绝、重定向跳公网拒绝、崩溃恢复账实一致测试日志与 `run_id`/环境 digest；提交安全评审。**仅作 POC，不改交付 workspace** | 20–28 人日（含 3–5 人日安全评审返工缓冲；人类安全评审 6–11 人日） |

---

## 7. P19 详细工作包与并行波次（第 12–16 周量级）

### 7.1 P19 主工程工作包

| WP 编号（建议） | 工作包与范围 | 依赖与并行约束 | 量化验收标准与变异证伪 | 估算人日 |
|---|---|---|---|---|
| **P19-01**（WebDriver 静态补缺，对应 Core P19-A 收敛版） | `webdriver_compat.rs` 补缺：① `tag name` locator（严格校验合法标签名字符，防 `"div, a"` 选择器注入，未知 `using` 如 `xpath` 继续返回含 `xpath is not supported` 的 `invalid argument` 且不调池）；② `enabled`/`selected` 接真实属性（`disabled` 属性判断、option `selected` 判断，注明不模拟祖先 fieldset 完整 CSS 语义）；③ `GET /element/{id}/screenshot` 用已有 `screenshot` op 加**可选参数 `element_ref`** 做页面空间裁剪（**不新增池 op，不改 `CANONICAL_OPS`**），超视口/0 面积错误码固定并测试；④ 可选：会话内 Cookie 只读/写入 API 若需新池 op，**必须并入 P19-03 统一改 `CANONICAL_OPS`**，本包首版默认不做 Cookie 新 op（保持现状 `unsupported operation`） | 依赖 P17-02 已合并（`/value` `/clear` 已上线）；**独占 `webdriver_compat.rs` 与 `p15_webdriver_tests.rs`**。与 P19-02、P19-03（只要 P19-03 不动 `ops_observe.rs` 的 screenshot 参数实现，约定元素裁剪参数实现放在 P19-01，P19-03 只加自己的 `ops_state_io.rs`）并行可行；若 P19-03 改 `ops_session.rs`/`caps.rs` 与 P19-01 不交叉则安全 | 新增/改写测试 **≥16 个**：混合大小写 tag 匹配、`"div, a"` 400、xpath 拒绝且 mock caller 调用次数 0、`enabled`/`selected` 真实值、元素截图 PNG 签名与 IHDR 裁剪尺寸正确、滚动后裁剪坐标正确、0 面积错误码稳定。变异：① 元素截图忽略 `scroll_y` → 裁剪像素断言红；② `tag name` 未做字符白名单 → 注入 locator 测试红；③ `enabled` 恒 true → disabled 测试红 | **4–6.5** |
| **P19-02**（`HttpFetcher` 只许收紧的策略钩子链，对应 Core P19-B） | 把 `http_client.rs` 分散的 scheme/host 检查、DNS 后 loopback IP 复核、逐跳重定向检查整理为清晰的内部 `FetchPolicyChain` 检查点；暴露 `with_extra_policy_hook`（自定义闭包/trait 只能返回“放行/拒绝”，底层 `LoopbackOnly` 与 HTTPS 拒绝**永远在额外 hook 之前/之外独立执行**，额外 hook 绝不可短路放宽）；keep-alive 命中连接池时仍逐 URL 执行 path 级 hook（只复用 TCP 连接，不复用上一次 path 的授权）；自定义 hook 拒绝返回统一 `fetch_policy_hook_blocked` | **P19 唯一修改 `http_client.rs` 的 WP**（依赖 P17-01 传输层已合并）。与 P19-01、P19-03 源码零重叠可完全并行。不硬接 `network_broker`/`ssrf_guard` 等 P2/P3 模拟沙箱夹具，不改 `ports.rs` | 新增测试 **≥8 个**：hook 拒绝 `/private` 后首跳与所有重定向跳均被拦；恶意/误配 hook 试图放行公网或 `https://` 时底层仍拒绝；keep-alive 复用连接仍逐请求执行 path hook。变异：① hook 放行即短路底层 `check_policy` → 公网放行样本测试红；② 只在首跳跑 hook → 重定向跳拦截测试红；③ 池取连接跳过 path hook → 同连接换 path 测试红 | **3–5** |
| **P19-03**（可选：有界会话状态导出/恢复，对应 Core P19-C） | 新增池 op `export_session_state`/`import_session_state`（`CANONICAL_OPS` 31→33，**本阶段唯一改 `CANONICAL_OPS`/`caps.rs` 工具注册计数的 WP**，故 P19-01 不得加新池 op）：导出 tab URL/滚动位置/表单 live 值（用稳定 selector 路径定位），**首版不导出 Cookie/凭证**（`include_cookies:true` 明确拒绝 `invalid_argument`），不序列化 DOM 树/epoch/handoff owner；导入走正常 `agent_navigate` 重新抓取（遵守当时 `LoopbackOnly` 与 egress）+ 正常 `agent_fill` 重放值 + 实时 handoff epoch；仅池与 REST 暴露，**不上架 MCP**（避免会话数据/敏感字段进入 LLM 工具上下文）；`format_version` 非 1、payload >1MiB 或 tabs >16 拒绝 400 | 依赖 P17-01 与 P17-02 已合并；若 owner 不需要会话种子恢复，本 WP 可整体标记 `planned` 顺延，不影响 P19 其余包交付。与 P19-01/02 文件交集小（若 P19-01 元素截图需 `ops_observe.rs`，P19-03 只新增 `ops_state_io.rs`） | 新增测试 **≥10 个**：导出→关 tab→导入恢复 URL/滚动/表单值、目标 URL 被 egress 拦截时保留原页且记 warning、DOM 变化找不到 selector 时诚实报告 `restored_fields` 部分计数、`handoff` 用户持权返回 409 `control_owner_conflict` 且页面不变、导出 JSON 不含 Cookie 与 base64 图像、伪造 `epoch` 字段被忽略。变异：① 导入绕过 `agent_navigate` 直接改 `self.url` → egress 测试红；② 信任 JSON 里 epoch → 实时 epoch fencing 测试红；③ selector 未命中仍计入 `restored_fields` → 计数诚实测试红 | **4–7**（可选） |
| **P19-04**（性能/稳定性实跑与本地配对 A/B 报告，对应 Scale S5 后半） | 在**独占机器墙钟**（不与其他 cargo/测试并发）执行：① **2h 工程 soak**（覆盖 8/16/32 并发档位与混合长/短任务、≥1000 次会话与标签创建销毁循环，统计 RSS/句柄增长曲线与 p95/p99 漂移）；② **本地预注册配对 A/B ≥5 轮**（对比预先冻结的两个代码版本/配置开关，如 P16 基线 vs P19 池在相同任务集下的吞吐与尾延迟，或开/关准入闸在过载下的尾延迟改善；随机化运行顺序、报告 95% CI 与资源开销） | 依赖 P18-06 工具链已合并、P18-01 准入闸已合并。结果只声明**本机本地基准与工程 soak 结论**（非原生 Linux 沙箱 ST 出关、非 AC-03） | 产出完整原始样本 JSON、统计计算脚本可复算（重算 p50/p95/p99 与 CI 一致）、soak 泄漏/崩溃报告（异常如实列出而非删点）；报告头部明确 `NOT_FORMAL_ST_EVIDENCE`、`NOT_AC03_CHROMIUM_COMPARISON` | **3–4**（另占机器墙钟约 6–10h） |
| **P19-05**（红绿门禁跨 worktree 分片并行，对应 Scale S6-C2） | 重构 `tests/scripts/run_red_green_gate.py` 调度层：新增 `--shards N`（显式传入 N>1 时分片并行，CI 的 red-green job 传 `--shards 4`）；消除模块级全局 `WT`/`ENV` 在并发线程中的共享写入——把 `wt: Path`、`target_dir: Path`、`branch: str` 作为**显式函数参数**透传到 `run_test`/`run_one_mutation`；shard k 使用独立 worktree 路径与独立 `CARGO_TARGET_DIR`（放 `.mutation_target/s{k}` 下）；**全部分片先完成 `preflight_mutations` 且 0 错误后才启动任何变异**，预检失败 `rc=2` 不写源文件不写 matrix；每个分片内部串行执行原封不动的完整 `green baseline → mutant red → byte-exact restore → restored green`（保留 4 次 infra 重试逻辑）；按原 0..97 索引汇总 98 条结果，写 JSON 的字段与 `note` 格式保持原契约；`--shards 1` 行为与改造前完全等价 | **必须排在 P18-04（S2/S3 对门禁脚本的 `--lib` 与映射改动）全部合并之后**，是 `run_red_green_gate.py` 的最后一个大改 WP。与 P19-01/02/03/04 源码文件零重叠，但本地实测 wall time 时不得与 P19-04 性能/soak 压测同机同时跑 | 新增门禁 runner 契约测试（如 `tests/p19_gate_runner_contract_tests.rs` 调用脚本 `--dry-run-plan`/`--shards 1` 等只读模式）：98 项索引集合完整、无重复无遗漏、分片 plan 覆盖 42 个文件、`MUTATIONS` 列表顺序未变；在干净已提交 HEAD 实测 `--shards 1` 与 `--shards 4`：4 shard 墙钟相比 1 shard 加速比目标 **≥2.5x**（若因单 crate 大编译瓶颈落在 1.8–2.5x，必须附 profile 与装箱权重优化说明，禁止虚报），两者产出的 98 项结果均 `passed=true` 且红 `rc=101`；27 校验器保持 27 行不变 | **5–7** |
| **P19-ROUTE-DOC**（可选，仅 ADR 决策预研文档，对应 Core P19-D） | 仅当 owner 想认真考虑未来走路线 B（第三方 crate：rustls/JS 引擎）或路线 C（CDP/Chromium sidecar）时执行：产出 `docs/design/P20_Engine_Route_ADR_Preparation.md`（`DRAFT_PENDING_SIGNATURE`，签名空白）。含：覆盖池全部 op 的多引擎会话 `EngineSession` trait 设计、CDP 最小 WebSocket 客户端与 Chromium 二进制供应链/进程治理/防静默 fallback 方案、或路线 B 需修改的供应链/离线 vendor/SBOM/许可证 ADR 全清单 | 无代码前置（需 owner 明确表态想评估路线 B/C）；**纯文档，不写 `src/` 生产代码、不改任何 `Cargo.toml`/`Cargo.lock`** | 文档内所有引用的现有模块/校验器事实经只读核对；`DRAFT_PENDING_SIGNATURE` 签署栏空白；不含对任何路线已获批的暗示 | **3–5** |

### 7.2 P19 之后（P20+）的两条候选方向（不在本计划承诺范围内）

- **方向 P20-A：原生真实引擎出关长路线（对接母 WBS AC-01..AC-04 与 `release_gate` 真放行）**
  - 触发条件：人类委员会依据 P18 的 DEC-02/03 与沙箱/Broker/WAL POC 结果签署冻结决议（可能选择路线 B 引入 JS 引擎 crate，或批准维护外部引擎适配层），且 LICENSE、SBOM、供应链与 ADR 前置获批。
  - 核心工作：真实 DOM/JS Host Binding 与事件循环（WP-3.04）、真实 TLS 网络 Broker 与 `EffectPermit`（WP-3.05）、Linux namespace/seccomp/cgroup OS 沙箱接入交付二进制（WP-3.08）、分区存储与审计（WP-3.09）、Playwright TS Bridge 子集（WP-4.06）与真实 SSE 事件流（WP-4.07）、预注册 A–E 与 Chromium 对比（WP-5.03，含 NFR-003 非劣/优于 ≥1.20× 及统计功效门槛）。
  - **放行门禁迁移 PR（原子、人类多签审批）**：仅在独立 Linux P0 工作流已在原生沙箱二进制上跑出 18 项 P0 真实 `passed` 之后执行。该 PR 一次性完成：① 升级 `validate_traceability.py`（允许凭 `verified_execution.json` 中真实 `passed` 与证据哈希更新对应 case 状态，而非允许手填）；② 升级 `validate_sec_catalog_v111.py:501` 等实时断言为核验证据签名与不可变字段（**不改历史 SEC md 字节**）；③ 同步更新 `p15/p16/p17...` 契约测试中对“文件绝对不存在/绝对未执行”的断言为受控核验、WBS 门槛 `achieved`/`evidence_file` 与 `validate_wbs*` 对齐；④ 验证 `release_gate.py` 加固后在真实产物上 `rc=0`，并用故意错 SHA/缺签名的负样本证明仍 `rc=4`。
- **方向 P20-B：纯 `std` 子集产品化专精（不追 JS/AC-01，做强确定性 AI 浏览器工具）**
  - 若 owner 在 P19 后仍希望坚持零第三方依赖，则可把产品定位收敛为“**高确定性、零脚本攻击面、可复现的内网/本地语义浏览与抽取引擎 + 最佳 AI 对接面（REST/WebDriver 子集/MCP）**”：继续做 CSS 选择器/布局子集完善、可访问性树精简视图、确定性表格/列表/JSON-LD 结构化抽取、Playwright 兼容的纯 HTTP 静态 fixture 测试驱动子集、多机客户端路由（客户端侧 session 亲和路由到固定 `browserd` 实例，避免引入服务端共享存储）。
  - 这条路线**同样有价值且远更现实**：明确服务“AI 需要干净网页结构、快照引用、确定性交互与可审计轨迹，而不需要任意 JS”的场景，不与 Chromium 拼全兼容。

---

## 8. 跨包文件所有权矩阵与依赖关键路径

### 8.1 热点文件单一所有者规则（防 worktree 并行互相踩踏）

| 热点文件/资源 | 谁可以改（按阶段先后顺序） | 并行纪律 |
|---|---|---|
| `crates/aiweb-core/src/http_client.rs` | P17：`P17-01` → P19：`P19-02` | 同一时刻只允许一个 worktree 改它；改完必查其中 6 处官方门禁 `fixed` 片段 `count==1` |
| `crates/aiweb-core/src/browser.rs` | P17：`P17-02`（表单值模型）→ P18：`P18-02`（外链 CSS） | 必须 P17-02 先合、P18-02 后开，不可并行改 `load_target` |
| `webdriver_compat.rs` + `p15_webdriver_tests.rs` | P17：`P17-02`（`/value` `/clear`）→ P19：`P19-01`（tag/enabled/元素截图） | 独占修改；WebDriver 静态补缺不得提前塞进 P17 并行做 |
| `CANONICAL_OPS` / `caps.rs` 工具列表与数量 | P17：`P17-02`（28→31）→ P19：`P19-03`（31→33，可选，若不做则保持 31） | 每个阶段指定**唯一**包拥有 `CANONICAL_OPS` 变更权；其余包只给已有 op 加**可选参数/可选返回字段**（如 `screenshot` 加 `element_ref`、`events` 加 `wait_ms`/`next_cursor`） |
| `mcp_catalog.rs` / `mcp_tools.rs` / `mcp_protocol.rs` | P17：`P17-02`（工具 28→31）→ P18：`P18-03`（outputSchema/注解/cursor）独占 `mcp_catalog.rs` | P18 长轮询（`P18-05`）只改池与 REST，`browser_events` 的 `wait_ms` schema 统一由 `P18-03` 加，消除交叉 |
| `run_red_green_gate.py` | P17：`P17-03`（如需改 target 映射）→ P18：`P18-04`（S2 `--lib` → S3 映射）→ P19：`P19-05`（`--shards` 参数化与分片 main） | **严格串行合并链**：每次合并都重跑 `preflight_mutations` 与受影响变异实测；P19-05 绝不可与 S2/S3 并行改 `run_test` 签名与 `MUTATIONS` 行 |
| `headless_pool/pool.rs` 与 `ops_observe.rs` | P17：`P17-01`（`pool.rs` 会话上下文）→ P18：`P18-01`（准入闸/截图预算）→ P18：`P18-05`（长轮询 `op_events`） | P18-01 与 P18-05 错峰合并（P18-01 先合，P18-05 rebase 后合）；P18-01 不碰 `op_events`，P18-05 不碰截图与准入包装 |
| `aiweb-console/src/main.rs` `mod` 树 | P17：`P17-03` 不动它；P18：`P18-04` S2 在迁移完所有 `bin:true` 依赖后精简 | 任何时候精简前先 grep `run_red_green_gate.py` 中全部 `"bin": true` 条目，确保 `--exact` 仍 `1 passed` |
| `Cargo.toml` / `Cargo.lock` / `LICENSE` / `SBOM.json` / `validate_supply_chain.py` | 仅 owner 签署 LICENSE 或路线 ADR 后的**专门治理 PR**（P17-LICENSE-SYNC 或 P20 专项） | 所有常规功能/重构 WP 一律禁止触碰；`Cargo.toml` 根 `license` 字段变更后重算 MANIFEST |
| `MANIFEST.sha256` | 仅主会话在代码/文档提交完成后按 `git show HEAD:<path>` 重算并**独立提交** | 并行开发分支各自不重算 MANIFEST，避免全部分支互相冲突；由主会话合并后统一校准 |
| `tests/results/red_green_matrix.json` | 仅由官方 `run_red_green_gate.py` 端到端运行写出 | 子代理开发分支不提交手工或局部运行改写的 matrix |

### 8.2 依赖关键路径图

```text
Week 0 人类决策（D-1..D-6、LICENSE 签署、Linux/GitHub 环境）
   │
   ├── P17-01 传输层(Cookie/keep-alive/activate) ──────┐
   │                                                   ├──► P18-01 全局准入闸/截图预算 ──► P18-05 长轮询 ──┐
   ├── P17-02 表单值模型(28→31 ops/tools) ──────────────┤                                   │           │
   │        │                                          └──► P19-02 策略钩子链(http_client)    │           │
   │        ├──► P18-02 有预算外链 CSS(browser.rs)       │                                   │           │
   │        └──► P18-03 MCP outputSchema(mcp_catalog) ───┼───────────────────────────────────┼──► P19 验收
   │                                                   │                                   │           │
   ├── P17-03 ego/headed lib 化 ──► P18-04 S2(ui/lib门禁) ─► P18-04 S3(toon_chrome) ──► P19-05 门禁分片加速
   │                                                                                                
   ├── P17-04a CI 双 job 并行（先行，独立无冲突）                                              │
   ├── P17-04b release_gate 加固/探针修正/追踪口径说明 ──► P17 正式 WBS + P17-DOC 同步 ◄─────────┘
   │
   └── [条件轨道 GOV-POC]（需 D-4/D-5 人类先批）
            DEC-02 Boa 隔离 POC（仓库外目录）──┐
            DEC-03 html5ever/Stylo 对比 POC ──┼──► 人类架构委员会六维评审与签署（冻结/退回补证）──► 决定 P20 路线 A 延长 or 路线 B/C 立项
            Linux 沙箱 + Broker + WAL POC ────┘

   P18-06 perf_harness 框架（基于 P18-01 接口联调）──► P19-04 2h soak + 本地 5 轮预注册 A/B（独占机器墙钟）
```

---

## 9. 统一质量门、验收标准与工程纪律（所有 WP 必须遵守）

### 9.1 每个子分支合并前（子代理/分支 owner）

1. **零越界自检**：`git status --short` 与 `git diff --name-only dev...HEAD` 只含本 WP 授权文件；`Cargo.toml`、`Cargo.lock`、`LICENSE`、`SBOM.json`、SEC 文件、`test_registry.json` 无 diff；`run_all.sh`/`run_all.ps1` 无 diff（或仅在专门批准时只改非校验器行）。
2. **格式与静态检查**：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets --offline -- -D warnings` rc=0（严禁 `assert_eq!(expr, true)` 这类在 CI Rust 1.101 触发 `bool_assert_comparison` 的写法；`apps/aiweb-console` 无 lib 目标专属 `--lib` 限制已随 P16-03 解决，但单测仍可用 `--all-targets` 稳妥运行）。
3. **包级与相关集成测试**：本 WP 涉及包 `cargo test -p <pkg> --all-targets --offline` 0 failed；新增测试目标自动发现，不改 `Cargo.toml`。
4. **门禁预检与局部变异证伪**：
   - 用 `importlib.util` 导入 `tests/scripts/run_red_green_gate.py`，调用 `preflight_mutations(worktree_path, m.MUTATIONS)` 返回 **0 错误**，并自行断言 98 条 `fixed` 片段在对应文件 LF 规范化后 `count == 1`；
   - 所有新增守卫/关键安全不变量必须有至少 1 个局部变异：制造断言/panic 失败（**红 `rc=101` 且经输出检查分类为 `test_failed`**；cargo 编译错误同样会返回 `rc=101`，必须排除编译失败与基础设施错误冒充红）→ 恢复原文件并核对 **SHA-256 字节完全一致** → 复跑同测试 **绿 `rc=0`**；变异记录写进 `evidence/execution_<date>_<slug>.md`；
   - 若改动影响任何官方门禁的 `target`/`bin`/`lib` 映射，必须抽验所有受影响条目 `--exact` 输出 `1 passed`（防止 `0 passed` 假绿）。
5. **独立 `CARGO_TARGET_DIR`**：每个 worktree 用独立 target 目录（放在 worktree 目录之外，如 `F:/XINGTIAN_wt/targets/<branch>`），严禁共享全局 target。

### 9.2 主会话合并与阶段收口（每个 WP 合入后及每阶段末）

1. 合并顺序：worktree 内 `git rebase dev` → **显式 `REBASE_RC=$?` 且仅当 0 才继续** → 主工作区 `git merge --no-ff wp-p17-xxx` → 保留正式 `wp-*` 分支 → 确认 worktree 干净后用 `git worktree remove` 清理。冲突解决后必须重跑相关测试与 preflight。
2. 主会话在合并后的 `dev` 上用独立干净 target **亲自复跑**（不采信子代理自报）：
   - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --all-targets --offline`；
   - 对既有测试做 `#[test]` 函数名集合对比脚本（确认去 `#[path]`/重构无测试函数丢失；测试总 passed 数若有变化，按包给出精确加减公式闭合对账，如同 P16 的 2180→1566 对账）；
   - `bash tests/scripts/run_all.sh`：**必须从 Git Bash 直接调用**，不要在 Python 里 `Popen(["bash", ...])`——Windows `CreateProcess` 会优先解析到 `C:\Windows\System32\bash.exe`（WSL 启动器，本机无 WSL 发行版时 0.1s 假 `rc=1`）。本坑在 P16 验证时已实测确认；
   - 27 个校验器逐一复跑计数 + `validate_sec_catalog_v19.py`/`v110`/`v111 --require-guards`；`release_gate.py` 预期 `rc=4`；
   - 涉及官方门禁映射或全阶段收口时：在干净已提交代码 HEAD 上全新端到端实跑 `python tests/scripts/run_red_green_gate.py`，核对 `all_passed=true`、98/98 `passed=true`、`red_mutant_rc==101` 且 `red_classification=="test_failed"`、`green_baseline_rc==0`、`green_restored_rc==0`。
3. 测试基线预期变化（P17 规划参考，不硬编码死数）：
   - P16 最终基线为 **1566 passed**；
   - P17-03 去 `aiweb-ego`/`aiweb-headed` 的 12 处 `#[path]` 后，集成测试对 `src/` 单测的重复执行次数会进一步下降（与 P16-03 console 去 69 处 `#[path]` 同理），同时 lib 自身会新增一份单测运行、P17 新功能会新增数十个测试。收口时必须用与 P16 相同的“按包 `src/` 单测函数名集合 + 集成文件 `#[test]` 函数名集合零丢失核对 + 差值公式闭合”方式解释，**绝不因为 passed 总数变少就误判为删测试，也绝不靠删测试凑数**。
4. 文档与 MANIFEST：
   - 双语 `README.md`/`README.zh-CN.md` 顶部新增对应阶段块（中英文数字、测试总数、校验器 27、门禁 98 保持一致；写清新增能力与仍不支持边界）；
   - 母 WBS 仅在文末追加新的 `§11.x` 阶段状态说明（不改历史段落），不改 `wbs_index.json` 中无证据的 AC/门槛 `achieved`；
   - 所有代码与文档先提交，再用 `git show HEAD:<path>` 读取 42 条固定路径的规范 git blob 计算 SHA-256 重写 `MANIFEST.sha256` 并**单独提交**（路径顺序不变、LF 行尾），验证 42/42 一致，并确认代码测试 HEAD 到最终 HEAD 之间除约定的状态钉值契约测试外 `crates/`、`apps/` 产品源码零差异。
5. 推送与发布边界：
   - 计划阶段本身只合本地 `dev`（本提案合入后是否推 `origin/dev` 由用户决定）；
   - 后续功能阶段 push 前必须用户确认或遵循用户明确指令；不动 `main`，不改已发布 `v0.14.0` 标签（保持 `bacc7cb`），不新建 tag/Release 除非用户明确要求发布。推送后必须用 `gh run view` 核验 GitHub Actions 两个 job `conclusion=success`（不能只看外层 watch 命令退出码，也不轻信日志尾部）。

---

## 10. 资源投入、时间线与风险登记

### 10.1 人力配置与容量估算汇总

| 轨道（对应 §5–§7 工作包） | P17（人日） | P18 主线（人日） | P19（人日） | 说明 |
|---|---:|---:|---:|---|
| 内核与无头 API/MCP 核心线 | 21–29（P17-01 10–14 + P17-02 11–15） | 12–19（P18-02 5–8 + P18-03 3–5 + P18-05 4–6） | 7–11.5（P19-01 4–6.5 + P19-02 3–5） | 纯 `std`、无需第三方下载授权 |
| 池级并发与资源治理 | — | 8–12（P18-01） | —（支撑 P19-04） | 全局准入闸与长轮询错峰合并 |
| 性能测量与 soak/A/B | — | 8–11（P18-06 工具链） | 0–4（可选 P19-04 实跑） | P19-04 另占独占机器墙钟约 6–10h |
| GUI 解耦与工程债 | 3–5（P17-03） | 10–16（P18-04 S2 5–8 + S3 5–8） | — | 严格 `S1→S2→S3` 串行链 |
| CI 与门禁提速 | 2–3（P17-04a） | — | 5–7（P19-05） | P17 先拿 CI 双 job 收益，P19 再拿本地分片收益 |
| 治理加固、WBS/README/MANIFEST 收口 | 5–8（P17-04b 核心）+ 5–7（P17-DOC 收口）= 10–15 | 5–8（阶段收口、README/WBS/证据与 MANIFEST） | 4–6（同左） | 含重算 MANIFEST 与合并后独立复跑验证 |
| **核心主线合计（各列精确相加）** | **36–52**（=21+3+2+10 至 29+5+3+15 得 31–45 编码包，再加 5–7 DOC） | **43–66**（=38–58 编码包 + 5–8 收口） | **16–24.5**（=7–11.5 + 5–7 + 4–6） | 3–4 条代理 worktree 并行，单阶段日历 3.5–6 周 |
| **可选包叠加（不与核心混算）** | `P17-ADR-DRAFT` 8–14 + `P17-LICENSE-SYNC` 3–5（纯 MIT）或 5–8（双许可）→ 全叠加后 P17 为 **47–71**（双许可则 **49–74**） | — | P19-03（4–7）+ P19-04（3–4）+ P19-ROUTE-DOC（3–5）= 10–16 → 全叠加后 P19 为 **26–40.5** | 仅 owner 批准对应可选项后启动 |
| **条件性 GOV-POC 轨道（另计，不入上表主线合计）** | 准备与沙箱尖刺约 12–18（若 Week 0 批准启动） | 主力 POC 约 44–62 + 人类评审 12–20 | 按委员会结论补证或转 P20 | 人类评审/签署日历不到位的部分 1:1 顺延，代理不可代替 |

> 人日口径提醒：子代理在独立 worktree 的实际编码/编译/测试耗时受机器 CPU 负载影响很大（P16 期间本机同时存在其他大型 Rust 工程编译，单个子任务墙钟可达 60 分钟级）。因此上表日历按 **“3–4 个代理并行、人类评审及时、机器构建不长期饱和”** 假设给出；若只有单代理串行执行，P17–P19 主线总人日（约 125–175 人日）应按 6–9 个月日历理解。

### 10.2 关键风险与应对

| 风险 | 概率/影响 | 应对措施（写入 DoD） |
|---|---|---|
| **Owner 决策延迟（LICENSE、D-4 下载授权、Linux 环境）** | 高 / 中 | 主线 P17-01/02/03、P17-04a/b 的加固与 CI 部分**全部不依赖这些决策**，照常推进；只有 LICENSE 同步与 GOV-POC 顺延，绝不因外部审批未完成而让代理越权代做 |
| **表单上架引发大面积旧测试/文案回归** | 中 / 中 | P17-02 独占所有 28/31 计数文件与 `mcp_*`/`webdriver_compat.rs`；合并前全量跑 console `--all-targets`；`HONESTY_BOUNDARY_TEXT` 与 prompt 文案同步改写“不要用 fill”的旧建议，防止 AI 被工具说明误导 |
| **Cookie/连接池引入会话串号或请求走私漏洞** | 中 / 高 | 跨 session Cookie 隔离与重定向跨源 Cookie 测试为强制项；TE+CL/多 CL 拒绝与分帧 fuzz 测试为强制项；连接复用仅针对完整消费完响应体的 socket；保留 `LoopbackOnly` 与 HTTPS 拒绝的全部官方门禁红测 |
| **长轮询持锁导致新死锁/假并发** | 中 / 高 | 专项测试断言长轮询挂起时同 session 读写不阻塞；用独立事件锁而非 `SessionEntry` 锁做 Condvar 等待；session 销毁发通知防止挂起到超时上限 |
| **准入闸把 P16 并行收益重新锁回串行** | 中 / 高 | 准入闸是**计数信号量（许可数默认如 16）+ 有界队列**，不是全局大锁；拿到许可后仍在调用线程并行执行；`p16_bench` 的 4 会话并发加速比不得显著回退（复跑 `p16_bench` 对比 P16 的 3.3x，若低于 2.5x 需解释或调整默认许可数） |
| **GUI 深拆误改 `fixed` 片段或造成 `0 passed` 门禁空转** | 中 / 高 | 严格执行 S1→S2→S3 串行；每次改映射跑 preflight + 受影响条目 mutant 实测；`ui.rs` 被 SEC v1.9 钉住的 8 个函数绝不搬离原文件 |
| **门禁分片并行破坏“单变量变异”因果隔离** | 中 / 高 | 严禁同 worktree/同 target 内并发变异；必须显式传参 `wt`/`target_dir` 到函数，禁止线程共享改全局 `rg.WT`；全量 preflight 通过后才并行开跑；P19-05 完成后同 HEAD 跑 `--shards 1` 与 `--shards 4` 两次全量 98/98 对比一致 |
| **有人试图用占位串/合成测试证据“提前点亮 `release_gate` rc=0”** | 低–中 / 极高（治理红线） | P17-04b 加固 `release_gate.py` 拒绝非 HEAD SHA、缺 `environment_digest` 与占位 digest；所有临时目录测试显式标注合成 fixture；PR 模板与 CODEOWNERS 要求 `release_gate.py`、`validate_traceability.py` 等门禁文件改动必须人类安全/架构双 approve；历史 SEC md 哈希锁定不动 |

---

## 11. 本周立即行动清单（可执行起手式）

1. **Owner 审阅并回复本计划决策门**（在对话中直接回复即可，例如“D-1 选 A，其余按推荐默认”或“全部按推荐默认”）：
   - 默认推荐汇总：**D-1 路线 A**（P17–P19 纯 std 深化）；**D-2 禁止自研 TLS/JS 密码与引擎**；**D-3 LICENSE 选 A 纯 MIT**（先修备忘录“5 个 crate”事实表 → owner 签字 → 代理同步）；**D-4 暂可授权隔离目录 POC**（仅做仓库外实验、不动交付依赖，若想 P18 跑 GOV-POC-A 则需 crates.io 访问许可；若不批，GOV-POC-A 自动搁置不影响主线）；**D-5 先跑托管 `ubuntu-24.04` 沙箱尖刺 + 建 GitHub `p0-release` Environment/CODEOWNERS**；**D-6 `aiweb-headed` 保留为冻结 lib 薄壳**。
2. **若 owner 批准立即开工 P17 主线**（无需等重型 POC）：
   - 主会话按 §5 建立 `docs/WBS_Phase17_v1.0.md`、`tests/results/wbs_phase17_index.json` 与 `apps/aiweb-console/tests/p17_docs_contract_tests.rs`（初始 `planned`/`in_progress`，全部 `G-P17-*` `achieved=false, evidence_file=null`），连同本计划的批准状态更新（如 owner 愿意签署则改 `status` 并填签署栏——由人类填或 owner 明确授权记录其签署事实，代理不伪造签名），在独立 worktree 提交并 `--no-ff` 合入 `dev`。
   - 同时起 4 个独立 worktree（独立 `CARGO_TARGET_DIR`）并行派发：`wp-p17-transport`（P17-01）、`wp-p17-form-value`（P17-02）、`wp-p17-gui-lib`（P17-03）、`wp-p17-ci-gov-hardening`（P17-04，先 04a 后 04b）。
   - 人类并行办理：修正后签署 `LICENSE_DECISION_MEMO.md`、在 GitHub 网页配置 Environment/CODEOWNERS 与评审日历。
3. **若 owner 希望先聚焦某一条线**（例如只想把无头 AI 浏览器 API/MCP 做强，暂不管 GUI 和真实出关治理）：
   - 最小聚焦组合只需启动 `P17-01` + `P17-02` + `P17-DOC`（再加 `P17-04a` CI 双 job 提速），3 个 worktree 即可跑完，预计 3–4 周交付一个特性明显增强的 `v0.15.0` 候选（届时是否发版另由用户决定，且仍可发布为标注纯 std 子集边界的 Pre-Release，不需要 `release_gate.py` 变 `rc=0`，但发布说明必须继续诚实写明 `rc=4` 与全部能力边界，如同 `v0.14.0` 的做法）。

---

## 附：本计划关键结论的可复核证据位置

- `release_gate.py` 15 行判定与 `verified_execution.schema.json` 必填字段 `environment_digest`：`tests/scripts/release_gate.py:5-14`、`schemas/verified_execution.schema.json`
- 自锁断言：`tests/scripts/validate_traceability.py:12`、`tests/scripts/validate_sec_catalog_v111.py:501-509`、`apps/aiweb-console/tests/p16_docs_contract_tests.rs:269-272`、`tests/scripts/test_inventory.py:7-11`
- 供应链 5 包/零 `source`/SBOM 约束与许可证分支：`tests/scripts/validate_supply_chain.py:174-181,214,281-307`、`docs/supply_chain/LICENSE_DECISION_MEMO.md`
- 12 项缺失 ADR 草案与 DEC/ADR 冻结规则：`docs/upstream/AI_Parallel_Web_Engine_Detailed_Design_v1.1.md` §13、`docs/adr/`、`docs/assessment/DEC-02-03-poc-protocol.md`
- `PagePort` 两方法签名：`crates/aiweb-core/src/ports.rs`（`trait PagePort`）
- `HttpFetcher` GET/`Connection: close`/redirect：`crates/aiweb-core/src/http_client.rs:305,590-601`
- `op_tab_new` 无条件设 active、`op_events` 返回 `entry.next_event_seq`：`apps/aiweb-console/src/headless_pool/ops_session.rs`（`op_tab_new`）、`ops_observe.rs`（`op_events`）、`webdriver_compat.rs`（`new_window`）
- GUI 门禁与 SEC 钉点：`tests/scripts/run_red_green_gate.py`（98 项 `MUTATIONS`，`kind = "--bin" if unit_bin else "--test"`）、`tests/scripts/validate_sec_catalog_v19.py:79,448-475`、`apps/aiweb-console/src/ui.rs`
- 阶段 WBS 校验规则：`tests/scripts/validate_wbs.py`、`tests/scripts/validate_wbs_phase14.py`（`allowed_scopes`/`allowed_status`/`check_exit_evidence_files`/`check_md_table_scope_status` 与 `parent_wps` 检查，P15/P16 对应 `apps/aiweb-console/tests/p15_docs_contract_tests.rs`/`p16_docs_contract_tests.rs`）

---

## 12. Owner 开工授权记录（2026-12-31）

> **记录性质说明**：本节仅如实记录 owner 在对话中的授权事实与代理执行边界，**不构成代理代签**。本计划 frontmatter 的 `status: DRAFT_PENDING_SIGNATURE` 与文首签署栏（`签署：___` / `日期：___`）保持原样不动，仍待 owner 本人决定是否及何时正式签署。

### 12.1 Owner 授权原话与确认范围

Owner 于 2026-12-31 对话中明确回复：“**全部按推荐默认，开工后续所有内容**”。据此确认 §2 全部 6 项决策门采用推荐默认选项，并授权启动 P17–P19 全部主线工作包及计划内可选包。

### 12.2 D-1 至 D-6 逐项确认结果

| 决策门 | 已确认选项 | 执行边界与硬约束 |
|---|---|---|
| **D-1** 内核技术路线 | **路线 A：纯 `std` 零依赖子集深化** | P17–P19 主线坚持零第三方 crate；不引入 rustls/Boa 等依赖到交付 workspace，不接入外部 Chromium sidecar 到交付主线。 |
| **D-2** 自研 TLS / JS | **明确禁止** | 禁止在工程计划中自研 TLS 1.3 密码栈或完整 JS 引擎；`https://` 继续在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝且绝不降级明文；JS 相关接口继续显式返回不支持。 |
| **D-3** LICENSE 收敛 | **选项 A：统一为纯 MIT** | 严格遵循“**先修备忘录事实基线（F3/F4 改为 5 包事实）→ owner 本人签字 → 再机械同步 Cargo.toml / SBOM.json / LICENSE_MATRIX 与校验器**”顺序。**当前 `LICENSE_DECISION_MEMO.md` 尚未由 owner 签署，因此本授权不触发 `LICENSE`、`Cargo.toml`、`SBOM.json` 任何改动。** |
| **D-4** 上游决策隔离 POC | **授权仓库外隔离 POC** | 授权在交付仓库之外的 `F:/XINGTIAN_poc/` 目录开展上游 DEC-02（JS 引擎）/ DEC-03（HTML/CSS 解析）候选组件隔离实验（含访问 crates.io 获取已核对版本与许可证的候选包）；**绝不改动交付 workspace 的依赖与任何 `Cargo.toml` / `Cargo.lock`**，POC 产出仅作六维评估材料，是否解锁路线 B 由后续 ADR 人类表决决定。 |
| **D-5** Linux 环境与 GitHub 治理 | **托管 `ubuntu-24.04` 尖刺 + 仓库内 CODEOWNERS/CI 支持** | 授权在 CI 中使用 GitHub 托管 `ubuntu-24.04` 环境开展 Linux 沙箱尖刺与门禁运行，并在仓库内提交 `CODEOWNERS` 与工作流支持文件。**GitHub 网页端 `p0-release` Environment 的 required reviewers（必需评审人）保护规则仍需人类管理员在网页配置，代理不越权替代。** |
| **D-6** `aiweb-headed` 定位 | **保留为冻结薄壳并 lib 化** | 保留 crate 与二进制壳，补 `src/lib.rs` 去 `#[path]` 重复编译，正式标注为“冻结的 P10 fixture 展示层”，不投新功能、不删除、不并入 `aiweb-ego`。 |

### 12.3 授权开工范围、推送边界与持续红线

1. **授权启动的工作包范围**：P17–P19 全部主线工作包（含 P17 正式 WBS 先行基线、P17 各主线轨道、P18/P19 各主线包）以及**计划内可选包**——包括缺失上游 ADR 证据包草案（仅写 `DRAFT_PENDING_SIGNATURE`、签署栏留空的初稿）、有界会话状态导出/恢复（计划中标记为可选的 P19 会话状态导出包）、路线 B/C 纯文档预研文档（不触碰交付 `src/` 生产代码与 Cargo 文件）、性能/稳定性 soak 与本地预注册配对 A/B 校准实跑（结果标注非正式 ST 出关证据）。
2. **D-3 与外部配置的例外**：D-3 纯 MIT 机械同步仍须待备忘录事实修正并经 **owner 本人签字**后方可单独执行；GitHub 网页 `p0-release` Environment required reviewers 由人类管理员配置；ADR/DEC/计划/备忘录签署栏一律由人类本人签署，代理绝不代签。
3. **Git 推送授权与边界**：授权主会话在完成本地合并验收与质量门后推送至 **`origin/dev`**。**严禁改动 `main` 分支，严禁修改已发布 `v0.14.0` tag（保持原指向提交），严禁自行创建或发布任何新 tag / GitHub Release**（是否发版由 owner 另行明确决定）。
4. **持续治理红线**：`test_registry.json` 56 项保持 `未执行`；绝不创建正式 `tests/results/verified_execution.json`（临时目录样本测试不得写入仓库路径）；母 WBS `AC-01..AC-04` 与阶段 `G-P1x-*`/`G-P17-*`/`G-P18-*`/`G-P19-*` 门槛在无真实签署证据前保持 `achieved=false` 且 `evidence_file=null`；`release_gate.py` 无真实证据时保持 `rc=4`；`run_all.sh`/`run_all.ps1` 保持 27 个离线校验器行与顺序不变；官方红绿门禁计划保持 98 项（除获批映射修正外不改）；`SEC v1.0..v1.11` 文件不改；`MANIFEST.sha256` 由主会话在合并后按 HEAD 规范 blob 统一重算并独立提交；并行开发使用独立 worktree 与独立 `CARGO_TARGET_DIR`，严禁使用 `rm -rf`。
