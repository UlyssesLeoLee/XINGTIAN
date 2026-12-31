---
document_id: AIPWE-WBS-PHASE18-001
title: Phase 18 — 池级准入与资源预算、外链样式与事件长轮询、MCP Schema、GUI 深解耦与测量基座
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
predecessor: AIPWE-WBS-P17-001 v1.0（docs/WBS_Phase17_v1.0.md，上一阶段 4 个阶段工作包 / 4 道门槛未达成）
---

# Phase 18 — 池级准入与资源预算、外链样式与事件长轮询、MCP Schema、GUI 深解耦与测量基座

> **Owner 开工授权依据**：Owner 于 2026-12-31 明确回复“全部按推荐默认，开工后续所有内容”，授权依据见 `docs/plans/Post_P16_Development_Plan_v1.0.md` §12。本阶段正式工作包严格为下列六个（编号集合 `P18-01` 至 `P18-06`）；其中 GUI 深解耦的两个内部串行子段 S2 与 S3 合并跟踪为一个正式工作包 `P18-04`。文档保持 `DRAFT_PENDING_SIGNATURE`，签署栏留空，代理不代签。

> **诚实定位与网络边界（不可违背）**：继续执行 **EgressPolicy::LoopbackOnly**（**公网默认关闭 / 公网保持关闭**）：默认出站仅允许回环 `http://`（`127.0.0.1`、`localhost`、`::1`）、本地 `file://` 主文档与内建 `about:` 页面（外链样式表子资源仅允许回环 `http://`）。**不支持 HTTPS/TLS**：`https://` 在建 socket 前以 `https_tls_unsupported_pure_std` 显式拒绝，**绝不降级为明文 HTTP**。**不执行 JavaScript**：`browser_evaluate` 不上架 MCP，WebDriver `/execute/*` 返回 `unsupported operation`；不支持 WebSocket/SSE 推送、表单 action POST 提交、文件上传与 JS `input`/`change` 事件派发。会话、Cookie、表单 live 值与事件仅驻留进程内存，重启即失（`NOT durable audit evidence`）。无真实 OS 沙箱与持久化 WAL，不构成安全验收，不宣称兼容任何竞品浏览器内核。

> **状态语义与治理红线（不可违背）**：`fixture_only` 表示仅在本地受限夹具/子集范围内交付；`fixture_tests_passed` 表示对应受限夹具测试已通过。所有白名单状态 token（`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`）均**非安全验收、非浏览器兼容、非门槛达成声明**。`tests/results/test_registry.json` 中 **56 项**计划群组测试保持 **`未执行`**；`tests/results/verified_execution.json` 保持缺失（绝不创建）；`release_gate.py`（`release_gate`）保持 **rc=4（BLOCKED）**，`probe_release_readiness.py` 保持 **rc=4 / `BLOCKED`**；本阶段门槛 `G-P18-1`..`G-P18-4` **全部未达成**（`achieved=false`、`evidence_file=null`）。母 WBS 的 `AC-00`..`AC-04` 全部保持 `achieved=false`。**SEC v1.0..v1.11 全部不改**（继续保持 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`），不新增 SEC 版本。`run_all.sh` 与 `run_all.ps1` 的 **27 个离线校验器**注册行清单与顺序不变，不新增 Python `validate_wbs_phase*.py` 校验脚本（本阶段契约由 Rust 测试 `p18_docs_contract_tests.rs` 随 `cargo test` 自动执行）。官方红绿门禁计划保持 **98 项**；`MANIFEST.sha256` 不在本分支改动，由主会话最终统一校准。零第三方 crate：`Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json` 均不改。

## 1. 工作包清单与退出证据

| 编号 | 名称 | 主要交付物与真实文件 | scope / status | 父工作包引用与决策 | 退出证据（夹具级） |
| --- | --- | --- | --- | --- | --- |
| P18-01 | 全局准入闸、加权公平、操作级软 deadline、池级资源账本与截图内存预算 | `headless_pool/admission.rs`（`AdmissionConfig` 默认许可 16、全局 pending 256、每会话 pending 128、command/queue 超时 30000ms，Smooth WRR 租户加权）、`headless_pool/resource_budget.rs` 与 `pool_admission_metrics`、REST `GET /api/v1/pool_metrics`、`ops_observe.rs` 截图 strip 直写（预算 `16 MiB`、`max_width` 上限 4000）、`tests/p18_pool_admission_tests.rs`（23 项） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-2.02`/`WP-2.03`/`WP-5.04`/`WP-4.05`；决策：`DEC-05` | 23 个准入/账本/截图集成测试 + 1 个 strip 逐像素一致单元测试、429 `pool_overloaded` 与 504 `command_timeout` 四层映射：`evidence/execution_2026-12-31_p18_admission.md` |
| P18-02 | 有预算外链 `<link rel=stylesheet>` 加载与非致命 `warnings` | `crates/aiweb-core/src/browser/external_css.rs`（≤16 表、单表 512KiB、总 4MiB、3s 总时间预算，仅经 session `HttpFetcher` 回环抓取，按 DOM 源顺序与 `<style>` 层叠、inline `style` 最高）、`ops_nav.rs` 仅非空时附加 `warnings`、核心 16 项 + 接口 2 项测试 | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.04`/`WP-3.05`/`WP-3.03`；决策：`DEC-03` | 外链成功/失败降级、预算截断、https/公网/`file://` 0 socket、不抓 `@import`/图片：`evidence/execution_2026-12-31_p18_external_css.md` |
| P18-03 | MCP 31 工具具体 `outputSchema`、诚实注解与 `tools/list` 非空 cursor `-32602` | `mcp_catalog.rs`（31 工具具体 `properties`/`required`、全部 `additionalProperties:true`，截图 `data_base64` 非 required；注解修正含 `browser_navigate` `idempotentHint=false`/`openWorldHint=true`；`browser_events` `inputSchema` 增 `wait_ms`）、`mcp_protocol.rs`（非空 `cursor` 返回 `-32602`，目录不分页）、`tests/p18_mcp_schema_tests.rs`（10 项） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.07`/`WP-8.03`；决策：`DEC-03`/`DD-018` | 10 个 schema/真实调用校验/注解/游标测试：`evidence/execution_2026-12-31_p18_mcp_schema.md` |
| P18-04 | GUI 深解耦 S2（门禁 `--lib` 与 `main.rs` `mod` 精简）+ S3（`toon_chrome` 分段与 `chrome_layout_rules.rs`） | S2：门禁 #55/#59/#60 `bin:true`→`lib:true`（全计划 `bin:true` 3→0），`main.rs` 8 个本地 `mod`→0，新增 `ui_sections/` 与 `window_input_rules.rs`；S3：新增 `chrome_layout_rules.rs`（489 行），`render_toon_chrome` 收敛为 54 行编排并拆 13 个私有分段，#90/#91/#92 `file` 迁移；内部 S2→S3 严格串行，合并为一个正式 WP | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-7.01`/`WP-8.01`/`WP-4.05`；决策：`DEC-12` | 受影响官方门禁局部红绿 13/13 与 7/7 PASS（非完整 98 项重跑）、preflight 0 错、30 个代表场景 BGRA 像素 SHA-256 30/30 一致且 overlay+texts 30/30 一致：`evidence/execution_2026-12-31_p18_gui_s2.md` 与 `evidence/execution_2026-12-31_p18_gui_s3.md` |
| P18-05 | 事件 `next_cursor`/`has_more` 游标修正与有界长轮询 `wait_ms` | `ops_observe.rs` `op_events`（`seq >= since_seq` 闭区间，`next_cursor` 末条 `seq+1`/空时等于 `since_seq`，预取 `limit+1` 判 `has_more`，旧 `next_seq` 原语义保留，新增 `session_closed`）、`session.rs` 独立 `EventNotifier`（等待不持会话锁）、REST `/api/v1/events` 与 MCP `browser_events` 透传 `wait_ms`（`0..=30000`，超界 400 `invalid_argument` 不 clamp）、`tests/p18_event_longpoll_tests.rs`（13 项） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.07`/`WP-4.01`；决策：`DD-018` | 13 个游标分页/边界/提前唤醒/同会话不阻塞/会话关闭退出/keep-alive 复用测试：`evidence/execution_2026-12-31_p18_longpoll.md` |
| P18-06 | `perf_stats`、`perf_harness`、预注册配置与 120s 工程校准 | `src/perf_stats.rs`（SplitMix64、百分位/样本标准差、配对 t 区间与 bootstrap、跨平台只读 RSS/CPU 采样）、`examples/perf_harness/`（4 场景 + soak + `--admission-permits` 过载 A/B 参数）、`docs/assessment/p18-local-perf-preregistration.json`（冻结任务集 SHA-256 与判定公式）、`tests/perf_stats_tests.rs`（17 项） | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-5.03`/`WP-7.05`/`WP-7.02`；决策：`DEC-07` | 17 项统计/FFI/哈希测试与 5 轮 smoke 复算；120s 校准 soak 已跑（实际 `120.003s`、2 次回环 `10054` RST 原样保留，`NOT_FORMAL_ST_EVIDENCE`），更长 soak 在性能实跑工作包与证据中记录：`evidence/execution_2026-12-31_p18_perf.md`、`evidence/p18_perf_calibration_report.md` |

**状态口径说明**：六个工作包代码与测试均已合入当前基线，本正式 WBS 统一记录为 `fixture_tests_passed`（`scope=fixture_only`），契约测试只断言状态属于白名单且 md 与 JSON 一致。`P18-06` 的 `fixture_tests_passed` 指测量工具链与其测试夹具通过，**不表示** 30min 正式校准 soak、2h 独占 soak 或正式独占配对 A/B 已完成。

## 2. 设计原则与关键边界

1. **准入不是全局串行大锁**：`Mutex`+`Condvar` 仅在进出队瞬间持锁更新计数与 ticket；拿到许可后由调用线程直接执行插件。嵌套 `batch`/重入 `execute` 通过线程局部深度与 RAII guard 复用外层许可，避免单许可自死锁。
2. **软 deadline 诚实口径**：`semantics="soft_deadline_no_thread_preemption"`、`hard_cancellation_supported=false`。排队超时即返回 504 `command_timeout`；协作式 `wait` 循环检查 deadline；不可中断纯计算/socket IO 完成后若超预算则丢弃 `Ok` 结果并返回 `command_timeout`，**绝不宣称强杀线程**。
3. **外链失败不毁主文档**：外链只抓候选 `<link>`，显式不抓 `@import`、`<img>` 与 CSS 背景图；`media` 属性不评估；https/公网/`file://` 在子资源层 0 socket 拦截并写 `warnings`；失败绝不中断主文档导航。`warnings` 仅在非空时出现在池 `navigate`、REST navigate 响应及 MCP `structuredContent` 中（WebDriver `POST /url` 返回 `value:null`，不展示该数组但样式加载已生效）。
4. **事件游标不跳页**：`since_seq` 改为闭区间 `>=` 后，`next_cursor` 可直接作为下一页 `since_seq`；旧 `next_seq` 仍是全局下一待分配序号，不能当本页翻页游标。长轮询使用独立 `EventNotifier` 的 `Condvar` 等待，不持 `SessionEntry` 锁，会话关闭时返回 `session_closed=true` 的正常响应。

## 3. 门槛（全部未达成）

- `G-P18-1`：全局准入、资源账本与截图内存预算在受限回环夹具下可复现（软 deadline 非硬抢占）——`achieved=false`，`evidence_file=null`。
- `G-P18-2`：有预算外链 CSS、MCP `outputSchema`/注解与事件长轮询在纯 `std` 受限子集内通过夹具测试——`achieved=false`，`evidence_file=null`。
- `G-P18-3`：GUI S2/S3 深解耦与门禁 `--lib` 迁移保持 SEC 钉点、测试集合与像素输出可复现——`achieved=false`，`evidence_file=null`。
- `G-P18-4`：阶段出关评审（工具链校准非正式 ST 或 AC-03 对比；JS/HTTPS/公网开放/OS 沙箱/持久审计/56 项真实执行与安全验收均不在本轮）——`achieved=false`，`evidence_file=null`。

## 4. 与机器可读索引的一致性

本文第 1 节表格中的 `scope / status` 与 `tests/results/wbs_phase18_index.json` 中各工作包的 `scope`/`status` 字段逐一相等（格式 `` `<scope>` / `<status>` ``）；JSON 中 `document_id = AIPWE-WBS-PHASE18-001`、`version = 1.0.0`、`date = 2026-12-31`、`predecessor_document = AIPWE-WBS-P17-001 v1.0`；4 道门槛 `G-P18-1..G-P18-4` 的 `achieved` 均为 `false` 且 `evidence_file` 均为 `null`。本文与契约测试中所有两位数字编号 token 恰好等于 6 个正式工作包 ID 集合，由 `apps/aiweb-console/tests/p18_docs_contract_tests.rs` 在 `cargo test` 中自动断言。

## 5. 当前基线实测与 CI 记录

- **合并基线主会话实测**：当前基线 HEAD `68ce5a3` 上主会话实测 `cargo fmt` rc=0、`clippy --workspace --all-targets --offline -- -D warnings` rc=0、`cargo test --workspace --all-targets` **1323 passed / 0 failed / 2 ignored**（102 个 `test result:` 结果行）。
- **上一阶段远端 CI 实测记录（如实写墙钟降幅）**：上一阶段 CI run `52946619373` 双 job `conclusion=success`（`offline-rust-tests` 58s、`red-green-mutation` 330s），run 总墙钟 **335s**，较更早基线 377s 首次拆 job 总墙钟降幅 **11.1%**（未达到原计划预估的 30%，不虚报）；后续门禁 `--shards 4` 的本地对比墙钟由主会话推送/收口验证后实测补充。
- **能力矩阵**：本阶段四层能力与仍不支持清单见 `docs/design/P18_Core_Capabilities_v1.0.md`；路线 B/C 预研材料属于后续候选方向，不在本阶段冻结任何依赖或许可证变更。
