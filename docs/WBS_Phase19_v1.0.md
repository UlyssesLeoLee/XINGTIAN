---
document_id: AIPWE-WBS-PHASE19-001
title: Phase 19 — WebDriver 静态补缺、只收紧策略钩子、有界会话状态导出、性能实跑与门禁分片
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
predecessor: AIPWE-WBS-P18-001 v1.0（docs/WBS_Phase18_v1.0.md，上一阶段 6 个阶段工作包 / 4 道门槛未达成）
---

# Phase 19 — WebDriver 静态补缺、只收紧策略钩子、有界会话状态导出、性能实跑与门禁分片

> **Owner 开工授权依据**：Owner 于 2026-12-31 明确回复“全部按推荐默认，开工后续所有内容”，授权依据见 `docs/plans/Post_P16_Development_Plan_v1.0.md` §12。本阶段正式工作包严格为下列五个（编号集合 `P19-01` 至 `P19-05`）。路线 B/C 预研文档（设计文档，不占独立 WP 编号）指 `docs/design/P20_Engine_Route_ADR_Preparation.md`（`status: DRAFT_PENDING_SIGNATURE`、签署栏空白，证据 `evidence/execution_2026-12-31_p19_route_doc.md`），仅作未来候选路线评审材料，不批准路线切换、不改 `Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json`。文档保持 `DRAFT_PENDING_SIGNATURE`，代理不代签。

> **诚实定位与网络边界（不可违背）**：继续执行 **EgressPolicy::LoopbackOnly**（**公网默认关闭 / 公网保持关闭**）。**不支持 HTTPS/TLS**：`https://` 在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝，绝不降级明文 HTTP，额外策略钩子也绝不能放宽该限制。**不执行 JavaScript**：`browser_evaluate` 不上架 MCP（31 工具保持不变），WebDriver `/execute/*` 仍返回 `unsupported operation`；不支持表单 action POST 提交、文件上传、JS `input`/`change` 事件派发、`<img>`/CSS 背景图/`@import` 网络加载。会话与状态仅驻留进程内存（`NOT durable audit evidence`）。无真实 OS 沙箱与 WAL 持久化，非安全验收，不宣称兼容 Chromium/WebKit/Gecko。

> **状态语义与治理红线（不可违背）**：`fixture_only` 表示受限夹具/子集范围；`fixture_tests_passed` 表示夹具测试通过，`in_progress` 表示已授权开工但尚未完成验收。所有白名单状态（`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`）均非安全验收或出关声明。`test_registry.json` 的 **56 项**计划群组测试保持 **`未执行`**；`verified_execution.json` 保持不存在（绝不创建）；`release_gate.py`（`release_gate`）保持 **rc=4（BLOCKED）**，`probe_release_readiness.py` 保持 **rc=4 / `BLOCKED`**。门槛 `G-P19-1`..`G-P19-4` **全部未达成**（`achieved=false`、`evidence_file=null`），母 WBS `AC-00`..`AC-04` 全部 `achieved=false`。**SEC v1.0..v1.11 不改**（保持 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`），不新增 SEC 版本；`run_all.sh`/`run_all.ps1` 保持 **27 个离线校验器**行不变，不新增 Python 阶段校验脚本（契约由 `p19_docs_contract_tests.rs` 执行）；官方红绿门禁计划保持 **98 项**（仅调度层分片与此前已批映射调整，`MUTATIONS` 内容不变）；`MANIFEST.sha256` 不在本分支改动。

## 1. 工作包清单与退出证据

| 编号 | 名称 | 主要交付物与真实文件 | scope / status | 父工作包引用与决策 | 退出证据（夹具级） |
| --- | --- | --- | --- | --- | --- |
| P19-01 | WebDriver `tag name` 白名单、`enabled`/`selected` 真实属性与元素截图 `element_ref` | `webdriver_compat.rs`（`POST /element`/`/elements` 的 `tag name` 字符白名单与小写化、含 `:` 标签精确过滤；`GET /element/{id}/enabled`、`/selected`、`/screenshot`）、池 `screenshot` 可选 `element_ref` 可见交集裁剪（`ops_observe.rs`，不新增池 op）、`tests/p19_webdriver_tests.rs`（24 项新增，既有 `p15_webdriver_tests` 13 项保留） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-6.03`/`WP-4.06`/`WP-4.05`；决策：`DEC-03` | 24 个新增 WebDriver 测试与既有 13 项回归全绿、注入 locator 0 次池调用、裁剪 PNG IHDR 与滚动像素断言：`evidence/execution_2026-12-31_p19_webdriver.md` |
| P19-02 | `HttpFetcher` 只许收紧的策略钩子链（`FetchPolicyChain`） | `crates/aiweb-core/src/http_client.rs`（`PolicyCheckContext`、`with_extra_policy_hook`/`add_policy_hook`；钩子按注册顺序在 `pool.take_idle` 连接池取出之前对每一跳执行；内置 scheme/`LoopbackOnly`/DNS loopback 过滤独立先执行不可短路；拒绝串 `fetch_policy_hook_blocked`）、`crates/aiweb-core/tests/p19_fetch_policy_tests.rs`（10 项） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.05`/`WP-2.05`；决策：`DEC-09`/`ADR-DD-003` | 10 个策略钩子测试（恶意放行 hook 无法放行公网/https、重定向每跳拦截、keep-alive 命中仍逐 URL 校验）：`evidence/execution_2026-12-31_p19_fetch_policy.md` |
| P19-03 | 有界会话状态导出/恢复（池 op 31→33、MCP 保持 31 不上架） | `headless_pool/ops_state_io.rs`（`export_session_state`/`import_session_state` 追加至 `CANONICAL_OPS` 尾部索引 31、32，池 op 与插件注册表 **33**，MCP 工具 **31** 且调用返回 `tool_not_found`）、REST `POST` 路由（`format_version=1`、`tabs<=16`、payload `<=1MiB`、`include_cookies:true` 400、跳过 password 值、伪造 epoch 忽略、handoff 冲突 409）、`tests/p19_state_io_tests.rs`（14 项） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.01`/`WP-3.06`/`WP-4.01`；决策：`DEC-03`/`DD-018` | 14 个导出/恢复/REST TCP/MCP 不上架测试全绿，MCP 31 工具断言原样保留：`evidence/execution_2026-12-31_p19_state_io.md` |
| P19-04 | 性能/稳定性实跑与本地配对 A/B（独占机器墙钟 soak 与预注册对比） | 基于 release `perf_harness`（`--admission-permits`）与冻结预注册 `docs/assessment/p18-local-perf-preregistration.json` 完成最终实跑归档（测量代码提交 `0310bb0`，release 二进制 SHA-256 `cb838fd0...6df0`）：实验一 16 vs 64 许可全场景 **5 对 AB/BA**（**4/4 场景满足严格 wall 非劣**，全部配对差 CI 跨 0）、实验二 16 vs 4 许可稀缺 **10 对 AB/BA**（短 p95 `0.128ms→100.686ms`、吞吐 `80272→180 ops/s`、两侧 `0 errors` / `0 excluded`，精确复现上一轮结论；P18 计数信号量契约下 `wait` 持许可为既定语义）。**完整 2h（7200s）独占机器并发 soak 已实跑完成**：真实墙钟 `7200.051s`、尝试/完成操作 `37,627,325/37,627,325`、`errors=0`、并发档 8/16/32 全覆盖、完整会话+标签创建销毁循环 **1,522,565** 次、清理后活跃会话 `0`、句柄 `82→81`；同档位第 2 小时与第 1 小时 p95 无劣化（tier 32 比值 1.0095）；RSS 预热后块均值约 `23.74→27.46 MiB`（斜率 ~2.18 MiB/h）的缓慢爬升已如实记录 | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-7.05`/`WP-7.02`/`WP-5.03`；决策：`DEC-07`/`ADR-RED-006` | 完整 2h soak 与最终 A/B 报告：`evidence/execution_2026-12-31_p19_2h_soak_and_ab_results.md`；原始数据：`evidence/p19_perf_final/`（`soak_7200s.json`、`ab_results.json`、`ab_raw_json.zip`）；早期 30min 记录：`evidence/execution_2026-12-31_p19_perf_ab_results.md` |
| P19-05 | 门禁 `--shards` 跨 worktree 分片并行、`--dry-run-plan` 与 preflight `rc=2` 预检拦截 | `tests/scripts/run_red_green_gate.py`（`--shards N` 默认 1，N<1 返回 `rc=2` 不写文件；`--dry-run-plan` 只读输出计划 JSON `rc=0`；`ShardContext` 显式传 `wt`/`target_dir` 不写全局 `WT`/`ENV`；独立 worktree 与 `.mutation_target/s{k}`；全部分片 `preflight_mutations` 全 0 错后才开跑，预检失败 `rc=2`；编译单元聚类 + 精确配额装箱 `[25,25,24,24]`（编译单元实例 36 个零拆组）+ 默认自动注入 `rust-lld` 快速链接器；按原 `0..97` 索引汇总）、CI `red-green-mutation` 改为 `--shards 4`、`tests/p19_gate_runner_contract_tests.rs`（5 项） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-7.01`/`WP-7.06`/`WP-8.01`；决策：`DEC-12` | 5 项只读门禁契约测试与 3 项聚类装箱只读测试（8/8 绿）：`evidence/execution_2026-12-31_p19_gate_shards.md`；远端 Linux CI 两轮独立实测 run 墙钟 **256.0s / 235.0s**（较 P16 基线 377.0s 分别 **-32.1% / -37.7%**，门禁步骤 -33.1% / -35.7%，均 `rc=0`、98/98 PASS、0 次 infra 重试，远端 matrix SHA-256 两轮一致），**远端 ≥30% 提速目标已达成并复现**；本地 `962c78f` NVMe+`rust-lld` 干净冷对冷实测 `T1_cold=1566.212s`、`T4_cold=1592.147s`（均 98/98 PASS、0 次重试、两轮 matrix 逐字节一致，本地冷对冷 0.9837x，仍未达本地 ≥2.5x；`t1_warm` 因 C 盘仅剩 0.02 GB 报 `os error 112` 中止、`t4_warm` 未跑，详见 `evidence/execution_2026-12-31_p19_gate_shards_bench_v2.md`，旧 1.08x 基线见 `evidence/execution_2026-12-31_p19_gate_shards_bench.md`） |

**状态口径说明**：`P19-01`..`P19-05` 全部 5 个正式工作包当前均为 **`fixture_tests_passed`**（`scope=fixture_only`，表示受限夹具/本地工程范围验证通过，**非安全验收或阶段出关**）。其中 `P19-04` 的完整 2h（7200s）独占机器并发 soak 与预注册配对 A/B 已实跑归档（见上表报告），故由 `in_progress` 提升为白名单状态 `fixture_tests_passed`；但 56 项计划群组测试的真实沙箱执行**尚未执行**，`G-P19-1`..`G-P19-4` 仍须人类评审且保持未达成。契约测试断言状态属于白名单且 md 与 JSON 一致。

## 2. 关键语义与诚实边界

1. **WebDriver 静态子集补缺不等于完整协议兼容**：`tag name` 仅接受 ASCII 字母开头、后续 ASCII 字母数字或 `-`/`_`/`:`，拒绝 `"div, a"` 等选择器注入；`enabled` 只看目标自身 `disabled` 属性存在性（不模拟祖先 `<fieldset>`/`<optgroup>` 传播），`selected` 只看 `<option>` 的 DOM `selected` 属性存在性（不维护用户交互后的 live selectedness）。池 `screenshot` 支持 `element_ref` 与 REST 透传；MCP `browser_screenshot` 的 `inputSchema` 未声明 `element_ref`（本阶段未改该 schema 属性），不宣称 MCP schema 已上架该参数。WebDriver 元素截图端点只走 GET。
2. **策略钩子只能收紧**：`ExtraPolicyHook` 返回 `false` 即拒绝并返回 `fetch_policy_hook_blocked`；返回 `true` 仅表示“本 hook 不反对”，绝不跳过 `https_tls_unsupported_pure_std`、`LoopbackOnly` 公网拦截、DNS 后 loopback IP 过滤、CRLF 安全或 `too_many_redirects`。钩子在每跳连接池 `take_idle` 之前执行，复用 TCP 连接不复用 path 授权。该钩子为 `HttpFetcher` 库级 API，无远程请求参数可直接注入闭包。
3. **状态导出安全边界**：池 op 与 REST 暴露，**不上架 MCP**（避免 URL 与非密码表单文本进入 LLM 工具上下文）；不导出 Cookie、凭证、password 值、截图 base64、DOM 树、epoch 或 handoff owner。恢复走正常导航（服从当时 egress/HTTPS 策略）与正常 `fill`（实时 epoch），部分失败记 `warnings`/`skipped_fields`，不整页回滚已成功 tab；human 持权在写前预检返回 409 `control_owner_conflict`。
4. **分片不破坏单变量变异因果**：每片独立 worktree 与独立 `CARGO_TARGET_DIR`，片内仍串行执行完整 baseline green → mutant red（`rc=101` 且 `test_failed`）→ byte-exact restore → restored green；worker 线程不写模块全局 `WT`/`ENV`。

## 3. 门槛（全部未达成）

- `G-P19-1`：WebDriver 静态补缺与只收紧策略钩子链在受限回环夹具下可复现——`achieved=false`，`evidence_file=null`。
- `G-P19-2`：有界会话状态导出/恢复保持敏感字段不导出、不上架 MCP 且服从 egress 与 handoff epoch 围栏——`achieved=false`，`evidence_file=null`。
- `G-P19-3`：独占机器墙钟 soak 与预注册本地配对 A/B 实跑（2h soak 与 A/B 工程实测已完成归档，但门槛置位须经人类出关评审确认，且 56 项真实沙箱测试尚未执行）——`achieved=false`，`evidence_file=null`。
- `G-P19-4`：阶段出关评审（分片加速或本地 A/B 不代表出关；JS/HTTPS/OS 沙箱/持久审计/56 项真实执行与安全验收均不在本轮）——`achieved=false`，`evidence_file=null`。

## 4. 与机器可读索引的一致性

本文第 1 节表格中的 `scope / status` 与 `tests/results/wbs_phase19_index.json` 中各工作包的 `scope`/`status` 字段逐一相等（格式 `` `<scope>` / `<status>` ``）；JSON 中 `document_id = AIPWE-WBS-PHASE19-001`、`version = 1.0.0`、`date = 2026-12-31`、`predecessor_document = AIPWE-WBS-P18-001 v1.0`；4 道门槛 `G-P19-1..G-P19-4` 的 `achieved` 均为 `false` 且 `evidence_file` 均为 `null`。本文与契约测试中所有本阶段两位数字编号 token 恰好等于 5 个正式工作包 ID 集合，由 `apps/aiweb-console/tests/p19_docs_contract_tests.rs` 自动断言。

## 5. 工程与治理记录

- 路线 B/C 预研文档（设计文档，不占独立 WP 编号）为 `docs/design/P20_Engine_Route_ADR_Preparation.md`（`DRAFT_PENDING_SIGNATURE`、签署栏空白），内容涵盖 `EngineSession` 多引擎会话抽象、CDP/WebSocket 与 Chromium 供应链/进程治理候选设计、或引入第三方 crate 所需的离线 vendor/SBOM/许可证 ADR 清单；不暗示任何路线已获批。
- 能力矩阵见 `docs/design/P19_Core_Capabilities_v1.0.md`（池 op **33** 与 MCP 工具 **31** 分层口径、WebDriver 补缺、策略钩子、状态导出、门禁分片与仍不支持项）。
