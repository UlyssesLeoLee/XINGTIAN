---
document_id: AIPWE-WBS-PHASE22-001
title: Phase 22 — Rust 原生 DOM/HTTP 能力补齐与 uv 风格托管外部 JS 运行时
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2027-01-01
parent_document: AIPWE-WBS-001 v1.0
predecessor: AIPWE-WBS-P19-001 v1.0（docs/WBS_Phase19_v1.0.md，上一阶段正式工作包与 4 道门槛未达成）
---

# Phase 22 — Rust 原生 DOM/HTTP 能力补齐与 uv 风格托管外部 JS 运行时

> **文档效力与开工授权**：Owner 在 P21 Next.js 兼容性 POC 之后明确批准后续方向——缺失能力尽量用 Rust 原生开发，必须执行 JavaScript 的部分按照 `uv` 管理 Python 的方式（纯 Rust 管理器 + 外部托管运行时二进制）结合 Rust。本阶段正式工作包严格为下列五个（`P22-01` 至 `P22-05`，恰好 5 个），机器可读索引为 `tests/results/wbs_phase22_index.json`。本文状态为 `DRAFT_PENDING_SIGNATURE`，代理不代签任何 ADR、DEC、LICENSE 或 SEC 文件。

> **为什么编号从 19 跳到 22（诚实说明，不伪造历史 WP）**：Phase 19 是最近一个正式 WP 编号 WBS 阶段（`AIPWE-WBS-P19-001 v1.0`）。其后的 **P20**（引擎路线预研：Boa OS worker 与 Chromium CDP 原型，及预研 ADR 文档 `docs/design/P20_Engine_Route_ADR_Preparation.md`）与 **P21**（Next.js 兼容性 POC：外部 Boa L1 + Chromium CDP L2 + L0 SSR 基线对照，证据提交 `103ff21`，原始证据归档于 `evidence/p21_nextjs_compat/`）都是用户授权的**预研 / POC 证据轮次**，均**没有正式 WP 编号的 WBS 阶段**。因此正式编号从 19 直接跳至 22，不追溯编造 `P20-xx` 或 `P21-xx` 正式工作包；P20 预研文档也继续放在 `docs/design/` 而不计入 `docs/adr/` 未签署 ADR 扫描数量。本阶段 ADR-JS-001 决策草案同样放在 `docs/design/ADR-JS-001_Uv_Style_Managed_JS_Runtime.md`（`status: DRAFT_PENDING_SIGNATURE`、签署栏留空）。

> **诚实定位与网络边界（不可违背）**：交付的 5 个 crate（`aiweb-core`、`aiwebctl`、`aiweb-console`、`aiweb-headed`、`aiweb-ego`）继续保持**纯 `std`、零第三方 crate**（根 `Cargo.lock` 恰好 5 个 `[[package]]`、0 个 `source =` 键）。JS 引擎 Boa 0.22 只存在于独立非根 workspace 的外部运行时二进制 `xt-js-runtime`（`runtimes/js-boa/`）中，主控通过 `aiweb-core` 纯 `std` 的 `js_runtime` 管理器以本地父子 stdin/stdout 帧协议 IPC 驱动；外部托管 JS 进程不是交付 crate 内嵌的原生 JS 引擎。继续执行 `EgressPolicy::LoopbackOnly`（**公网默认关闭 / 公网保持关闭**）；不支持 HTTPS/TLS，`https://` 在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝且绝不降级明文。子进程隔离是 **OS child process isolation, NOT an OS security sandbox**（子进程以宿主当前 OS 用户权限运行，不能据此打开不可信网页或宣称安全隔离）；本地 `runtime-receipt.json` 的 SHA-256/长度校验是完整性核对而非数字签名或 PKI 信任根；会话与事件驻留内存，`NOT durable audit evidence`。

> **状态语义与治理红线（不可违背）**：5 个工作包统一 `scope = fixture_only`（受限夹具/本地工程子集范围）。白名单 `status` 为 `planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`；其中 `fixture_tests_passed` 与 `delivery_synced` 均非安全验收、非出关、非浏览器兼容或生产可用声明。`test_registry.json` 的 **56 项**计划测试保持 **`未执行`**；`verified_execution.json` 保持不存在（绝不创建）；`release_gate.py`（`release_gate`）与 `probe_release_readiness.py` 保持 **rc=4（BLOCKED）**。门槛 `G-P22-1`..`G-P22-4` **全部未达成**（`achieved=false`、`evidence_file=null`），母 WBS `AC-00`..`AC-04` 全部 `achieved=false`、`WP-7.06` 仍含 `release_gate_blocked`。**SEC v1.0..v1.11 不改**（保持 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）；`run_all.sh`/`run_all.ps1` 保持 **27 个离线校验器**行不变且不引用 `phase22` Python 脚本；官方红绿门禁计划保持 **98 项**（`MUTATIONS` 不变）；`MANIFEST.sha256`、根 `Cargo.lock`/`LICENSE`/`SBOM.json`/`test_registry.json`/`red_green_matrix.json` 均不由本包改动。

## 1. 工作包清单与退出证据

| 编号 | 名称 | 主要交付物与真实文件 | scope / status | 父工作包引用与决策 | 退出证据（夹具级） |
| --- | --- | --- | --- | --- | --- |
| P22-01 | `aiweb-core` 原生 HTML 注释与 `DocumentFragment` 节点、Rust DOM 变更/属性/序列化/live 表单值 API | `crates/aiweb-core/src/dom_tree.rs`（`NodeKind::Comment`、`NodeKind::DocumentFragment`，`nodeType` 8/11，`create_comment`/`create_document_fragment`、树变更、属性与 `node_value`/`data`、HTML 序列化及 live form value）、`crates/aiweb-core/src/html.rs`、`crates/aiweb-core/tests/p22_dom_comment_tests.rs`；已合并 `dev`（merge `37af33c`，commit `0cf3d75`，分支 `wp-p22-01-dom-comments-mutations`） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.03`/`WP-3.02`；决策：`DEC-03` | 原生注释/片段节点消除 P21 L1 的假注释 override 映射；`p22_dom_comment_tests.rs` 夹具测试通过（仅证明夹具子集，非完整 HTML5 兼容） |
| P22-02 | `HttpFetcher` 自定义方法/请求头/请求体 `FetchRequest` + `fetch_with` 与渐进式响应流 `open_stream`/`HttpBodyStream` | `crates/aiweb-core/src/http_stream.rs`（`FetchRequest`、`fetch_with`、`open_stream`、`HttpBodyStream::read_chunk` 增量网络读取，仅在完整排空后归还连接池）、`crates/aiweb-core/tests/p22_http_stream_tests.rs`；已合并 `dev`（merge `de590f7`，commit `e783ae7`，分支 `wp-p22-02-http-headers-stream`） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.05`/`WP-2.06`；决策：`DEC-03`/`DEC-09` | `p22_http_stream_tests.rs` 回环夹具测试通过；保持 `LoopbackOnly` 公网默认关闭与 `https_tls_unsupported_pure_std`（无 TLS） |
| P22-03 | uv 风格纯 `std` JS 运行时管理器 `js_runtime`（发现、staging、收据、IPC 生命周期与暖池） | `crates/aiweb-core/src/js_runtime/`（`mod.rs`、`discovery.rs`、`install.rs`、`worker.rs`、`framing.rs`、`pool.rs`、`sha256.rs`、严格 `json`；发现顺序显式路径 > `XT_JS_RUNTIME` > 托管版本目录 > `PATH`；`stage_local_runtime` 原子 staging + `runtime-receipt.json` + SHA-256/size 校验；`--runtime-info` 探测 + IPC `hello` 握手；`.env_clear()` 环境白名单子进程；4 字节大端长度前缀 JSON 帧上限 32 MiB、请求 ID 严格匹配、超时即 kill 并回收、stderr 环形 drain、`JsRuntimePool` 暖池；`bootstrap.js` 即 `xt-js-sitecustomize` v1，恰 22 行、无 DOM 逻辑）、`crates/aiweb-core/tests/p22_js_runtime_tests.rs`；已合并 `dev`（merge `c4c6d8b`，commit `78444e7`，分支 `wp-p22-03-js-runtime-manager`） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.04`/`WP-3.08`/`WP-1.03`；决策：`DEC-02`/`DEC-03` | `p22_js_runtime_tests.rs`（编译假运行时进程验证协议/分帧/超时 kill/清理/暖池）通过；明确不证明真实 Boa 语义或 OS 沙箱 |
| P22-04 | 独立外部 Boa 0.22 托管运行时二进制 `xt-js-runtime`（`runtimes/js-boa/` 独立非根 workspace） | 自有非根 `[workspace]` 与独立 `Cargo.lock`（钉死 `boa_engine = "=0.22.0"`）；在 worker 进程内部以库形式链接 `aiweb-core` 直接操作 Rust `HtmlDocument`（避免跨进程逐属性 DOM IPC 往返）；Rust 原生 DOM/事件/定时器/`location`/fetch 流宿主绑定 + 极小 JS 流胶合层；`--runtime-info`/`--serve`/`--self-test` 接口；已合入 `dev`（rebase 后 commit `ba67df7`，merge commit `2c1a3a2`，特性分支 `wp-p22-04-boa-runtime` 保留） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.04`/`WP-3.03`/`WP-3.05`；决策：`DEC-02`/`DEC-03` | 主会话独立验证：`--self-test` 干净环境 28/28 通过、`cargo test --release --offline --locked` 5/5 集成测试通过、纯 `std` 外部驱动 `p22_e2e` 的 `stage`/`drive`/`stream` 全 `passed:true`（原始 JSON 见 `evidence/p22_js_runtime/` 与 `evidence/execution_2027-01-01_p22_rust_native_uv_runtime.md`，证据口径 `POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`） |
| P22-05 | Phase 22 WBS、契约测试、未签署 ADR-JS-001 决策草案与最终交付证据同步 | 本文档、`tests/results/wbs_phase22_index.json`、`apps/aiweb-console/tests/p22_docs_contract_tests.rs`、`docs/design/ADR-JS-001_Uv_Style_Managed_JS_Runtime.md`（未签署草案）；已合入 `dev`（commit `1200b65`，merge commit `21e75af`，分支 `wp-p22-05-wbs-contract` 保留）并完成主会话交付同步 | `fixture_only` / `delivery_synced` | 父 WP：`WP-1.03`/`WP-7.06`/`WP-8.03`；决策：`DEC-01`/`DEC-03` | 4 份契约文件与最终 README/主 WBS/实测证据均已就位并由 `p22_docs_contract_tests.rs` 验证（`delivery_synced` 仅指交付同步完成）；ADR-JS-001 人类签署**尚未进行**、签署栏保持空白 |

**最终提升口径（不绑定具体状态的契约断言）**：合并前 `P22-04` 与 `P22-05` 初始状态均为 `in_progress`；现 `P22-04` 已完成合并、主工作区独立构建与纯 `std` 端到端实测并提升为 `fixture_tests_passed`，`P22-05` 已完成交付同步并提升为 `delivery_synced`（契约测试源码无需修改）。即使全部 5 个工作包状态均不再为 `in_progress`，也不代表任何出关门槛（`G-P22-1`..`G-P22-4` 继续 `achieved=false`）、安全验收或浏览器兼容达成。

## 2. 关键设计语义与边界

1. **两种拓扑不能混淆**：纯 `std` 交付主控（`aiweb-core`/`aiweb-console`）只通过 `JsWorkerHandle` 与外部 `xt-js-runtime` 交换 4 字节大端长度前缀的 UTF-8 JSON 帧（上限 32 MiB），不链接 Boa；而 `xt-js-runtime` 自身作为独立进程内嵌的 Rust 二进制，直接以库形式调用 `aiweb-core` 的 `HtmlDocument` 执行 DOM 查询/变更——所以“DOM 在 worker 内直接操作 Rust DOM”指的是**同一进程内的函数调用**，不是每次 `getAttribute` 都跨进程 IPC。跨进程 IPC 只发生在主控向 worker 下发高层任务与接收结果时。
2. **Rust 与 JS 的职责划分**：HTML 解析/注释与片段节点/DOM 树变更/属性/序列化/live 表单值、HTTP 自定义请求与响应流读取、网络策略与重定向/TLS 拒绝、定时器调度与 DOM 事件宿主分发尽量由 Rust 原生承接；JS 侧只承担 ECMAScript 引擎本身的 Promise/微任务语义、消费者侧 Web Streams 规格对象与极小的回调异常隔离/流式胶合。`xt-js-sitecustomize`（`bootstrap.js`，22 行）只做极小引导，不承载 DOM 实现。
3. **未关闭的网络与沙箱缺口**：`HttpFetcher` 无 TLS（`https_tls_unsupported_pure_std`），`EgressPolicy::LoopbackOnly` 默认拒绝公网（公网默认关闭）；Next.js 构建产物或页面若请求公网或 `https://` 资源会被策略拒绝而非自动放行或切换到 Chromium。外部 Boa worker 崩溃或超时会被 kill 回收并返回错误，但子进程没有 cgroup/seccomp/Job Object 安全沙箱边界；不得因此宣称可运行不可信代码。
4. **ADR-JS-001 草案效力**：`docs/design/ADR-JS-001_Uv_Style_Managed_JS_Runtime.md` 记录 `uv` 映射、Rust 原生与 JS 职责边界、R1/R2/R3 备选对比与后果风险，当前仅为 `DRAFT_PENDING_SIGNATURE` 预研材料（状态标签 `POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`），不批准把第三方 crate 引入交付 workspace，也不替代上游未签署 ADR/DEC。

## 3. 门槛（全部未达成）

- `G-P22-1`：原生 DOM 注释/片段/变更与 HTTP 自定义请求/渐进式流在回环受限夹具可复现——`achieved=false`，`evidence_file=null`（夹具复现不等于完整 HTML5/HTTP 兼容或门槛出关）。
- `G-P22-2`：uv 风格运行时管理器 staging/校验/净环境/帧协议/超时回收契约可复现——`achieved=false`，`evidence_file=null`（子进程非 OS 安全沙箱、本地 SHA-256 收据非签名）。
- `G-P22-3`：外部 Boa `xt-js-runtime` 宿主绑定与目标客户端夹具链路核验——`achieved=false`，`evidence_file=null`（`P22-04` 夹具实测已归档但外部进程引擎非交付 crate 原生 JS 引擎，且非完整浏览器兼容；门槛置位仍须人类评审）。
- `G-P22-4`：阶段出关与人类治理评审——`achieved=false`，`evidence_file=null`（ADR-JS-001 未签署；公网默认关闭、无 HTTPS/TLS、无 OS 沙箱；56 项计划测试仍为 `未执行`、`verified_execution.json` 不存在，`release_gate` 保持 `rc=4`）。

## 4. 与机器可读索引及契约测试的一致性

本文第 1 节每个正式工作包行首编号与 `tests/results/wbs_phase22_index.json` 的 `work_packages` 顺序一一对应，且当前 `` `scope` / `status` `` 与 JSON 一致；JSON 中 `document_id = AIPWE-WBS-PHASE22-001`、`version = 1.0.0`、`date = 2027-01-01`、`predecessor_document` 以 `AIPWE-WBS-P19-001` 开头、`parent_document = AIPWE-WBS-001 v1.0`。本文与 `p22_docs_contract_tests.rs` 中的本阶段两位数字编号 token 集合恰好等于 `{P22-01, P22-02, P22-03, P22-04, P22-05}`。契约测试同时校验 `scope` 恒为 `fixture_only`、`status` 属于白名单且不含越权词、父 `WP-*` 引用均真实存在于 `tests/results/wbs_index.json`、决策编号格式合法、退出证据文件当前真实存在、`parent_wps` 引用的 `WP-x.y` 均真实存在，并断言 27 个离线校验器、98 项官方变异、56 项 `未执行`、`release_gate` `rc=4` 与根 `Cargo.lock` 5 包零第三方约束不被本包改变。
