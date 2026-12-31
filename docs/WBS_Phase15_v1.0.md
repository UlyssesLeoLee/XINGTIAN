---
document_id: AIPWE-WBS-P15-001
title: Phase 15 — 无头原生引擎服务 API、W3C WebDriver 兼容与双传输 MCP
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
predecessor: AIPWE-WBS-P14-001 v1.0（docs/WBS_Phase14_v1.0.md，5 个工作包 / 4 道门槛未达成）
---

# Phase 15 — 无头原生引擎服务 API、W3C WebDriver 兼容与双传输 MCP

> **用户需求原话**：“搜集竞品的功能，择优引入。作为无头浏览器，我希望它有丰富的对接api以及配套mcp功能，便于ai操作它”。

> **诚实定位与网络边界（不可违背）**：Phase 15 的“无头浏览器”在本项目中严格指**无 GUI 窗口模式下运行的原生纯 Rust `std` HTML/CSS 子集解析、布局与软件光栅引擎 + 本地 HTTP/REST（`/api/v1/*`）与 W3C WebDriver 静态子集 API + MCP（stdio / Streamable HTTP）服务**，**不是** Chromium/WebKit/Gecko 兼容无头浏览器，也**不是**完整 HTML5/CSS3 实现。本阶段继续执行 **EgressPolicy::LoopbackOnly**（**公网默认关闭 / 公网保持关闭**）：默认出站仅允许回环 `http://`（`127.0.0.1`、`localhost`、`::1`）、本地 `file://` 与内部 `about:` 页面。**不支持 HTTPS/TLS**：`https://` 在建立 socket 前即以 `https_tls_unsupported_pure_std` 显式拒绝，**绝不降级为明文 HTTP**。**不执行 JavaScript**、不支持 WebSocket/SSE 长流推送（事件用游标拉取）。会话、标签、Cookie、快照与事件仅驻留**进程内存**，进程重启即丢失（lost on restart），**NOT durable audit evidence**。无真实 OS 沙箱，不构成安全验收。

> **状态语义与治理红线（不可违背）**：`fixture_tests_passed` 只表示对应受限夹具/回归测试在本地可复现通过；`delivery_synced` 只表示文档与索引完成同步；`planned`、`in_progress` 与 `dossier_ready_unsigned` 均不表示出关或验收。所有状态 token（`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`）均**非安全验收、非浏览器兼容、非门槛达成声明**。`tests/results/test_registry.json` 中 **56 项**群组/对抗计划测试保持 **`未执行`**；`tests/results/verified_execution.json` 保持缺失（绝不创建）；`release_gate.py`（`release_gate`）保持 **rc=4（BLOCKED）**；本阶段门槛 `G-P15-1`..`G-P15-4` **全部未达成**（`achieved=false`、`evidence_file=null`）。所有 ADR/DEC 保持 `DRAFT_PENDING_SIGNATURE` 且签名行空白，任何人不得代签；`LICENSE`（MIT 文本）与 `Cargo.toml`（`MIT OR Apache-2.0`）许可差异不改，留待所有者决策。**SEC v1.0..v1.11 全部不改**（SEC v1.11 继续保持 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`），P15 **不新增 SEC v1.12** 也不修改 SEC v1.11。`run_all.sh` 与 `run_all.ps1` 的 **27 个离线校验器注册行清单与顺序保持不变**，不新增 `validate_*.py` 脚本（P15 文档契约通过 Rust 测试 `p15_docs_contract_tests.rs` 随 `cargo test` 自动执行）。官方红绿门禁计划本轮保持 **98 项**不新增不修改，由主会话在合并后统一执行与复核。本分支不改 `MANIFEST.sha256`，由主会话合并验收后统一校准。

## 1. 工作包（5 个）

| 编号 | 名称 | 主要交付物与真实文件 | scope / status | 父工作包引用与决策 | 退出证据（夹具级） |
| --- | --- | --- | --- | --- | --- |
| P15-01 | 无头会话池与 REST API 及 `aiweb-browserd` | `apps/aiweb-console/src/headless_pool.rs`（actor worker 池、28 个 `CANONICAL_OPS`、会话/标签/快照/元素 ref 防 stale、LoopbackOnly 围栏、事件环形缓冲、HandoffSession epoch fencing）、`apps/aiweb-console/src/headless_api.rs`（`/api/v1/*` 版本化 REST 路由，并将 `/status` 与 `/session...` 委托给 WebDriver 兼容层）、`apps/aiweb-console/src/headless_http.rs`（纯 std HTTP/1.1 帧解析、Origin 回环校验与 percent 解码）、`aiweb-browserd` 服务二进制（仅绑定 `127.0.0.1`） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.01`/`WP-4.05`/`WP-8.01`；决策：`DEC-03`/`DD-018` | `cargo test -p aiweb-console --lib headless_pool`；`cargo test -p aiweb-console --lib headless_api`；真实回环 HTTP 冒烟（不开放公网）；SEC v1.11 保持原样不改 |
| P15-02 | MCP 工具目录、双时代协议、双传输与 `aiweb-mcp` | `apps/aiweb-console/src/mcp_tools.rs`（28 个 `browser_*` 工具 JSON Schema、annotations、outputSchema、structuredContent、resources/prompts、诚实 `unsupported_tools` 声明）、`apps/aiweb-console/src/mcp_protocol.rs`（2025-11-25 握手式与 2026-07-28 无状态式双时代兼容、`server/discover`、`_meta`/`resultType`/`ttlMs`/`cacheScope`/`Mcp-Method` 校验、`PoolMcpExecutor` 桥接 `HeadlessPool`）、stdio 换行 JSON-RPC（stdout 纯协议）与 Streamable HTTP（POST + 严格回环 Origin 防 DNS rebinding + GET 405）`aiweb-mcp` 二进制 | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.05`/`WP-8.01`/`WP-3.02`；决策：`DEC-03`/`DEC-12` | `cargo test -p aiweb-console --lib mcp_protocol`；`cargo test -p aiweb-console --lib mcp_tools`；真实子进程 stdio 与回环 HTTP MCP 链路测试（由 P15-02 分支与主会话执行） |
| P15-03 | W3C WebDriver 兼容层 | `apps/aiweb-console/src/webdriver_compat.rs`（`PoolCaller` trait 解耦、`handle_webdriver_request`、`handle_webdriver_with`、`pool_error_to_w3c`；统一 `{value}` 包络、`alwaysMatch`/`firstMatch` 合并、`sessionId` 直用池 `session_id`、`element-6066-11e4-a52e-4f735466cecf` 元素键、percent 解码路径段、stale/冲突/导航错误映射；JS `execute/*`、`value`/`clear`、窗口最大化、Cookie、单元素截图恒返回 `unsupported operation` 且不调池；已知路径错方法 405 `unknown method`、未知路由 404 `unknown command`）、`apps/aiweb-console/tests/p15_webdriver_tests.rs` | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.05`/`WP-8.01`；决策：`DEC-03`/`DD-018` | `cargo test -p aiweb-console --test p15_webdriver_tests`；WebDriver 本地变异证伪（session 映射、假 JS 拒绝、空 elements 数组三处变异恢复）记录于 `evidence/execution_2026-12-31_p15_webdriver_compat.md` |
| P15-04 | 竞品矩阵、WBS、索引与文档契约测试 | `docs/design/P15_Competitor_Feature_Matrix_v1.0.md`（Playwright MCP、Puppeteer、Selenium WebDriver/BiDi、Chrome DevTools MCP、Stagehand、browser-use 对比与择优/拒绝清单、人机交接差异化、双时代 MCP 与客户端接入示例）、`docs/WBS_Phase15_v1.0.md`、`tests/results/wbs_phase15_index.json`、`apps/aiweb-console/tests/p15_docs_contract_tests.rs` | `planning_only` / `fixture_tests_passed` | 父 WP：`WP-1.01`/`WP-7.01`/`WP-7.06`；决策：`DEC-12`/`DEC-03` | `cargo test -p aiweb-console --test p15_docs_contract_tests`（校验 JSON 可解析、白名单 status/scope、门槛 `achieved=false` 且 `evidence_file=null`、md/json 一致与诚实边界关键词） |
| P15-05 | 主会话跨层集成、变异证伪汇总与交付同步 | 已由主会话在合并后执行（最终联合验收 HEAD `ea1c4133c470daa4c9fa07fa23106d248e77d76d`，P16 同树验收）：跨层端到端集成测试（HTTP REST -> pool、MCP stdio/HTTP -> pool、Selenium 风格 WebDriver 调用链）、汇总各子代理本地变异红绿证伪、27 个既有离线校验器逐一复跑、官方 98 项红绿门禁实跑复核、主 WBS 与双语 README 状态同步、`MANIFEST.sha256` 重校准 | `planning_only` / `delivery_synced` | 父 WP：`WP-1.01`/`WP-7.01`/`WP-7.06`；决策：`DEC-12`/`DEC-03` | `cargo test -p aiweb-console --lib`；`cargo test -p aiweb-console --test p15_webdriver_tests --test p15_docs_contract_tests`；`python3 tests/scripts/release_gate.py`（预期 rc=4 BLOCKED）；`tests/scripts/validate_wbs_phase14.py` 等 27 个既有只读校验器全绿 |

**允许状态 token（白名单）**：`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`。子代理分支上不提前标记完成；合并验收后由主会话统一提升为：P15-01..P15-04 `fixture_tests_passed`、P15-05 `delivery_synced`（`fixture_tests_passed` / `delivery_synced` 均不表示门槛达成）。最终独立复跑与门禁证据见 `evidence/execution_2026-12-31_p15_integration.md`。

**明确不做**：不开放公网出站；不支持 HTTPS/TLS（`https://` 建 socket 前拒绝且绝不降级明文）；不执行 JavaScript、不支持 WebSocket/SSE 事件推送；不提供可写 DOM input value 输入合成、真实 XPath、持久 Cookie jar API 或 storage state 落盘；不声称 Chromium/WebKit/Gecko/Chrome 兼容、完整 W3C WebDriver/BiDi 符合或 DevTools/CDP 兼容；不提供 OS 沙箱、不进行安全验收；不引入第三方 crate；不修改 `LICENSE`/`Cargo.toml` license 字段，不代签 ADR/DEC，不改 SEC v1.11 或新增 SEC v1.12，不改 27 个离线校验器注册行，不改官方 98 项红绿门禁计划。

## 2. 接口与架构契约

- **分层解耦**：`HeadlessPool`（单专用 worker 线程 actor 模型，内部持有非 `Send` 会话）暴露 `execute(op, args)` 与 28 个 `CANONICAL_OPS`。REST `/api/v1/*`、W3C WebDriver 兼容层与 MCP `PoolMcpExecutor` 都是同一池操作的薄适配层，保证三种接入方式行为一致、能力边界一致。
- **统一错误结构**：池层 `PoolError { code, message, retryable, http_status, hint }` 是唯一错误源。REST 返回结构化 `error` 对象；MCP 返回 `CallToolResult`（`isError: true` + 文本/结构化错误说明）；WebDriver 经 `pool_error_to_w3c` 映射为 W3C `error` 字符串并保留 `aiweb_code`/`hint` 诊断字段。
- **WebDriver 元素与快照 ref 区分**：WebDriver 元素键 `"element-6066-11e4-a52e-4f735466cecf"` 包装池 `element_ref`（形如 `e<generation>-<node_id>`）；MCP 快照 ref 为 `@N`（代际校验），两者过期都失败关闭为 `stale_snapshot`/`stale_element_reference`（WebDriver `stale element reference` HTTP 404），绝不静默命中错误节点。
- **防 DNS rebinding 与纯协议 stdout**：HTTP 监听只绑 `127.0.0.1`；带 `Origin` 头时必须通过严格回环 origin 校验（拒绝 userinfo、路径、查询与外部域名），否则 403。MCP stdio 的 stdout 仅写换行分隔 JSON-RPC 帧，日志只写 stderr。

## 3. 门槛（4 道，全部未达成）

| 门槛 | 名称 | 判据摘要 | 当前判定 |
| --- | --- | --- | --- |
| G-P15-1 | 会话池与 REST API 契约及真实回环集成可复现 | 池操作、会话/标签生命周期、LoopbackOnly 与 `https_tls_unsupported_pure_std` 拒绝、真实回环 socket REST `/api/v1/*` 集成测试通过 | 未达成（`achieved=false`、`evidence_file=null`；单分支局部测试不等于合并后全链路验收） |
| G-P15-2 | MCP stdio 与 Streamable HTTP 真实链路与防护通过 | 28 工具目录与 schema 一致、双时代握手/发现与头校验、真实子进程 stdio 换行 JSON-RPC、HTTP POST 与 Origin 非回环 403 / GET 405 测试通过 | 未达成（`achieved=false`、`evidence_file=null`） |
| G-P15-3 | W3C WebDriver 映射与明确拒绝不支持操作通过 | `p15_webdriver_tests` 全绿；JS/输入/最大化/Cookie 拒绝路径零 pool 调用；`session_not_found`、stale、冲突 409、空 elements `[]` 等语义经本地变异红绿证伪 | 未达成（`achieved=false`、`evidence_file=null`；局部证伪不等于整体出关） |
| G-P15-4 | P15 出关评审（安全验收、OS 沙箱、Chromium 兼容、公网与 HTTPS 不在本轮） | G-P15-1..3 之外仍需真实 OS 沙箱、安全验收、`verified_execution.json`、56 项计划测试正式执行与 ADR/DEC 签署 | 未达成（`verified_execution.json` 不创建，`release_gate.py` 保持 `rc=4` BLOCKED，56 项保持 `未执行`） |

## 4. 验证口径与合并交接

1. **本分支（`wp-p15-webdriver-docs`，worktree `F:/XINGTIAN_wt/p15-docs-compat`，基点 `247e05c`）**：
   - `rustfmt --edition 2021` 格式化本分支 4 个 Rust 文件（`webdriver_compat.rs`、`p15_webdriver_tests.rs`、`p15_docs_contract_tests.rs`）。
   - `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-docs cargo clippy --offline -j 2 -p aiweb-console --lib --test p15_webdriver_tests --test p15_docs_contract_tests -- -D warnings` 零告警。
   - `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p15-docs cargo test --offline -j 2 -p aiweb-console --test p15_webdriver_tests --test p15_docs_contract_tests` 与 `--lib` 全绿。
   - 3 项本地变异红绿证伪（原始字节恢复、非编译错误断言失败 `rc=101`、恢复后 `rc=0`）详情写入 `evidence/execution_2026-12-31_p15_webdriver_compat.md`。
   - 只读运行既有 `python3 tests/scripts/validate_wbs_phase14.py` 确认 P14 未被破坏。
2. **主会话合并后（P15-05）**：
   - 合并 P15-01（池/REST/`aiweb-browserd`）与 P15-02（MCP/`aiweb-mcp`）后，补充真实二进制/真实 socket 跨层集成测试，替换或补强 Mock 级测试。
   - 保持 `run_all.sh`/`run_all.ps1` 27 个离线校验器行与顺序原样复跑；官方红绿门禁保持 98 项计划由主会话完整实跑并核对矩阵。
   - 复核 `test_registry.json` 56 项 `未执行` 未变、`verified_execution.json` 不存在、`release_gate.py` 退出码 rc=4；核对所有 ADR/DEC 与 P15 文档 `DRAFT_PENDING_SIGNATURE` 签名行空白。
   - 仅在合并与全量实测完成后，由主会话将工作包状态按白名单提升（如 `fixture_tests_passed` / `delivery_synced`），同步主 WBS、双语 README 并重新校准 `MANIFEST.sha256`；`G-P15-1..4` 仍因无安全验收与沙箱证据保持 `achieved=false`。

## 5. 索引一致性

本文第 1 节表格中的 `scope / status` 与 `tests/results/wbs_phase15_index.json` 中各工作包的 `scope`/`status` 字段逐一相等（格式 `` `<scope>` / `<status>` ``）；JSON 中 `document_id = AIPWE-WBS-P15-001`、`version = 1.0.0`、`date = 2026-12-31`、`predecessor_document` 指向 `AIPWE-WBS-P14-001 v1.0`；4 道门槛 `G-P15-1..G-P15-4` 的 `achieved` 均为 `false` 且 `evidence_file` 均为 `null`。该一致性由 `apps/aiweb-console/tests/p15_docs_contract_tests.rs` 在 `cargo test` 中自动断言。
