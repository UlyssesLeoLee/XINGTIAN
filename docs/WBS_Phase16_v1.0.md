---
document_id: AIPWE-WBS-P16-001
title: Phase 16 — 架构审计、端口/插件化解耦与高性能无头核心重构
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
predecessor: AIPWE-WBS-P15-001 v1.0（docs/WBS_Phase15_v1.0.md，6 个计划工作包 / 4 道门槛未达成）
---

# Phase 16 — 架构审计、端口/插件化解耦与高性能无头核心重构

> **用户需求原话**：“整体架构是否处于解耦原子化的plugin集群组成的app集群？各个模块之间协作是否正确，从架构重构的角度，把这个项目改良成高性能高品质的rust浏览器和无头浏览器核心”。

> **诚实定位与网络边界（不可违背）**：Phase 16 的高性能“无头浏览器核心”在本项目中严格指**既有纯 Rust `std` 自研 HTML/CSS 子集解析、布局与软件光栅内核（`aiweb-core`）在本地服务进程内的并发调度、端口/插件注册与协议适配重构**，不是 Chromium/WebKit/Gecko 兼容内核，不是完整 HTML5/CSS3 实现，也不新增动态链接库 ABI 插件宿主或跨机器微服务集群。本阶段继续执行 **EgressPolicy::LoopbackOnly**（**公网默认关闭 / 公网保持关闭**）：默认出站仅允许回环 `http://`（`127.0.0.1`、`localhost`、`::1`）、本地 `file://` 与内部 `about:` 页面。**不支持 HTTPS/TLS**：`https://` 在建立 socket 前即以 `https_tls_unsupported_pure_std` 显式拒绝，**绝不降级为明文 HTTP**。**不执行 JavaScript**、不支持 WebSocket/SSE 长流推送。会话、标签、Cookie、快照与事件仅驻留**进程内存**，进程重启即丢失（lost on restart），**NOT durable audit evidence**。无真实 OS 沙箱，不构成安全验收。

> **状态语义与治理红线（不可违背）**：`fixture_tests_passed` 只表示对应受限夹具/回归测试在本地可复现通过；`delivery_synced` 只表示文档与索引完成同步；`planned`、`in_progress` 与 `dossier_ready_unsigned` 均不表示出关或验收。所有状态 token（`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`）均**非安全验收、非浏览器兼容、非门槛达成声明**。`tests/results/test_registry.json` 中 **56 项**群组/对抗计划测试保持 **`未执行`**；`tests/results/verified_execution.json` 保持缺失（绝不创建）；`release_gate.py`（`release_gate`）保持 **rc=4（BLOCKED）**；本阶段门槛 `G-P16-1`..`G-P16-4` **全部未达成**（`achieved=false`、`evidence_file=null`）。所有 ADR/DEC 保持 `DRAFT_PENDING_SIGNATURE` 且签名行空白，任何人不得代签；`LICENSE`（MIT 文本）与 `Cargo.toml`（`MIT OR Apache-2.0`）许可差异不改，留待所有者决策。**SEC v1.0..v1.11 全部不改**（SEC v1.11 继续保持 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`），P16 **不新增 SEC v1.12** 也不修改 SEC v1.11。`run_all.sh` 与 `run_all.ps1` 的 **27 个离线校验器**注册行清单与顺序保持不变，不新增 `validate_*.py` 脚本（P16 文档契约通过 Rust 测试 `p16_docs_contract_tests.rs` 随 `cargo test` 自动执行）。官方红绿门禁计划本轮保持 **98 项**不新增不修改；P16 新增守卫用子分支局部变异证伪并由主会话记录证据。`MANIFEST.sha256` 由主会话在合并验收后按最终 HEAD 规范 blob 统一校准（仍固定原 42 条路径与顺序）。零第三方 crate：`Cargo.lock` 保持恰 5 个无 `source` 字段的工作区包，包版本均保持 `0.1.0`。

## 1. 工作包清单与退出证据

| 编号 | 名称 | 主要交付物与真实文件 | scope / status | 父工作包引用与决策 | 退出证据（夹具级） |
| --- | --- | --- | --- | --- | --- |
| P16-01 | 内核 `Send` 化、按会话并发的 `HeadlessPool`、池模块拆分与操作插件注册表、核心 `plugin` 注册表 | `crates/aiweb-core/src/http_client.rs`（Cookie `RefCell`→`Mutex`、`PageFetcher: Send`）、`crates/aiweb-core/src/plugin.rs`（静态组件插件注册表）、`apps/aiweb-console/src/headless_pool.rs` 与 `headless_pool/` 子模块（每会话独立锁、目录锁短暂持有、防跨会话队头阻塞、防锁中毒、trait 操作插件注册）、`apps/aiweb-console/tests/p16_parallel_pool_tests.rs` | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.01`/`WP-8.01`；决策：`DEC-03`/`DD-018` | `cargo test -p aiweb-core --all-targets`；`cargo test -p aiweb-console --test p16_parallel_pool_tests`；`evidence/execution_2026-12-31_p16_parallel_core.md` 局部变异红→绿记录 |
| P16-02 | 本地 HTTP/1.1 长连接与零丢失精确分帧、MCP HTTP 显式 keep-alive | `apps/aiweb-console/src/headless_http.rs`（基于 `BufRead` 精确消费头部与 Content-Length 字节、防请求走私原检查保留、连接复用语义）、`apps/aiweb-console/src/bin/aiweb-browserd.rs`（持久连接循环、有界空闲超时与单连接最大请求数、`Connection: close` 与错误关连接）、`apps/aiweb-console/src/mcp_protocol.rs`（缓冲式读取助手、保留原函数签名）、`apps/aiweb-console/src/bin/aiweb-mcp.rs`（显式 `Connection: keep-alive` 选择复用，默认关闭兼容既有客户端）、`apps/aiweb-console/tests/p16_http_keepalive_tests.rs` | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.01`/`WP-8.01`；决策：`DEC-03`/`DD-018` | `cargo test -p aiweb-console --test p16_http_keepalive_tests`；P15 既有 HTTP/MCP 回环测试原样通过；`evidence/execution_2026-12-31_p16_http_keepalive.md` |
| P16-03 | 控制台 library 模块树统一与集成测试去除 `#[path]` 源码重复编译 | `apps/aiweb-console/src/lib.rs`（导出 8 个既有夹具控制台模块，保留 P15 模块与诚实边界文档）、15 个既有 `aiweb-console` 集成测试文件由 69 处 `#[path]` 改为 `use aiweb_console::...`；`main.rs` 保留 `mod` 树以兼容官方门禁 #55/#59/#60 的 `--bin` 测试目标 | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-1.01`/`WP-4.05`；决策：`DEC-12` | 集成测试 `#[test]` 函数集合前后逐一相等；`cargo test -p aiweb-console --all-targets`；27 个离线校验器全绿；`evidence/execution_2026-12-31_p16_lib_unify.md` |
| P16-04 | MCP 协议层与工具目录层解环、模块协作边界规整 | 新增 `apps/aiweb-console/src/mcp_catalog.rs`（静态工具/资源/提示模板与版本常量目录，零反向依赖 `mcp_protocol`），`mcp_tools.rs` 保留 `PoolMcpExecutor` 与 `pub use` 兼容导出，`mcp_protocol.rs` 改为依赖叶子目录模块使 `mcp_protocol ↔ mcp_tools` 生产代码模块环消除；同步 `aiweb-console` bin 文档注释中的过时“无浏览器引擎”口径 | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.05`/`WP-8.01`；决策：`DEC-03`/`DD-018` | `cargo test -p aiweb-console --all-targets`（含全部 MCP 契约测试原样通过）；模块依赖 Tarjan SCC 检查非测试生产边无 size>1 环；P15 工具列表 28 项顺序不变 |
| P16-05 | 架构审计报告、可复现基准测量与 Phase 16 WBS/索引/文档契约测试 | `docs/assessment/p16-architecture-plugin-cluster-audit.md`（逐题回答 plugin 集群与模块协作，附实测依赖图、SCC、函数规模、基准数字与未解决项）、`apps/aiweb-console/examples/p16_bench.rs`、`evidence/p16_bench_before.json` 与 `evidence/p16_bench_after.json`（若执行 after 实测）、`docs/WBS_Phase16_v1.0.md`、`tests/results/wbs_phase16_index.json`、`apps/aiweb-console/tests/p16_docs_contract_tests.rs` | `planning_only` / `delivery_synced` | 父 WP：`WP-1.01`/`WP-7.01`；决策：`DEC-12`/`DEC-03` | `cargo test -p aiweb-console --test p16_docs_contract_tests`；基准 JSON 可解析且指标键齐全；审计文档含诚实边界与未达成声明 |
| P16-06 | 主会话合并验收、全量质量门、98 项官方红绿门禁全量实跑、P15-05 收尾与交付同步 | 逐个 `rebase dev`（显式检查 `REBASE_RC`）后 `--no-ff` 合回 `dev` 并保留正式 `wp-p16-*` 分支；独立 `CARGO_TARGET_DIR` 主会话复跑 fmt/clippy/全工作区测试/`run_all.sh`/27 校验器；官方 98 项红绿门禁全新实跑；提升 P15-01..P15-05 与 P16 白名单状态 token（`G-P15-*`/`G-P16-*` 门槛仍全部 `achieved=false`）；追加主 WBS §11.13/§11.14、同步双语 README、重校准 `MANIFEST.sha256` 42 条 | `planning_only` / `delivery_synced` | 父 WP：`WP-1.01`/`WP-7.06`；决策：`DEC-12`/`DEC-03` | `bash tests/scripts/run_all.sh` rc=0；`python3 tests/scripts/run_red_green_gate.py` 全新 98/98 PASS 矩阵；`python3 tests/scripts/release_gate.py` 预期 rc=4（BLOCKED）；`MANIFEST.sha256` 42/42 匹配最终代码 HEAD blob |

**允许状态 token（白名单）**：`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`。所有状态提升均不代表出关、安全验收、浏览器兼容或公网/HTTPS 开放。

## 2. 设计原则与边界（不可违背）

1. **为什么是进程内静态插件/端口注册，而非动态 DLL 或微服务拆分**：项目红线为零第三方 crate、纯 `std`、不新增 workspace 包、不改 `Cargo.toml`；Rust 没有稳定的跨动态库 Rust trait ABI，而把一个浏览器的 DOM/布局/绘制拆成跨机器微服务会引入大量序列化与 IPC 开销。高性能浏览器内核的合理解耦粒度是：**静态链接的 trait 端口与插件注册表（进程内、可测试替换适配器、原子注册拒绝重复 ID）** + **按会话隔离并发** + **本地进程间协议边界（HTTP REST / W3C WebDriver 子集 / MCP stdio/HTTP）**。
2. **并发正确性优先于吞吐数字**：同一会话内的标签栈、历史栈、快照代际、`HandoffSession` epoch 必须保持严格顺序，因此同会话操作继续串行；不同会话之间互不持有对方锁，慢网络导航与 `wait` 不得阻塞无关会话或 `session_list`/`session_info` 目录查询。任何锁中毒必须被显式恢复（`.lock().unwrap_or_else(|e| e.into_inner())`），禁止持目录锁做网络 IO 或睡眠，禁止同时持有两个会话锁。
3. **协议层与工具目录解环**：`mcp_protocol`（协议状态机与传输）不应反向依赖具体工具目录实现模块；通过把纯静态目录数据下沉到叶子模块 `mcp_catalog.rs`，使 `mcp_tools → mcp_protocol`、`mcp_tools → mcp_catalog`、`mcp_protocol → mcp_catalog` 形成无环 DAG，并用 `pub use` 保持既有公开路径不破坏。
4. **不为性能牺牲门禁与诚实性**：42 个被官方门禁钉住的 `fixed` 片段在所有重构后必须保持 `count == 1`（`preflight_mutations` 零错误）；新测试不靠删除或弱化既有断言换取通过；`test_registry.json` 56 项仍为 `未执行`，`release_gate.py` 保持 `rc=4`。

## 3. 门槛（全部未达成）

- `G-P16-1`：按会话并发隔离与插件注册表在受限夹具下可复现（非浏览器兼容或沙箱验收）——`achieved=false`，`evidence_file=null`。
- `G-P16-2`：本地 HTTP/1.1 长连接精确分帧与 MCP 显式 keep-alive 在回环链路通过（非公网 HTTP/TLS 服务验收）——`achieved=false`，`evidence_file=null`。
- `G-P16-3`：模块解环与 library 统一后全量测试和 27 个既有离线校验器可复现通过——`achieved=false`，`evidence_file=null`。
- `G-P16-4`：P16 出关评审（Chromium/WebKit/Gecko 兼容、JavaScript、公网开放、HTTPS/TLS、OS 沙箱、安全验收、持久化审计证据均不在本轮）——`achieved=false`，`evidence_file=null`。

## 4. 与机器可读索引的一致性

本文第 1 节表格中的 `scope / status` 与 `tests/results/wbs_phase16_index.json` 中各工作包的 `scope`/`status` 字段逐一相等（格式 `` `<scope>` / `<status>` ``）；JSON 中 `document_id = AIPWE-WBS-P16-001`、`version = 1.0.0`、`date = 2026-12-31`、`predecessor_document` 指向 `AIPWE-WBS-P15-001 v1.0`；4 道门槛 `G-P16-1..G-P16-4` 的 `achieved` 均为 `false` 且 `evidence_file` 均为 `null`。该一致性由 `apps/aiweb-console/tests/p16_docs_contract_tests.rs` 在 `cargo test` 中自动断言。
