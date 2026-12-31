---
document_id: AIPWE-EVIDENCE-P19-ROUTE-DOC-001
title: P19-ROUTE-DOC 路线 B/C ADR 预研文档只读核查与验证执行说明
version: 1.0.0
status: fixture_evidence_only_not_acceptance
date: 2026-12-31
language: zh-CN
---

# P19-ROUTE-DOC 纯文档包执行与核查证据（2026-12-31）

## 0. 执行边界与诚实声明

- 全部操作在 git worktree `F:/XINGTIAN_wt/p19-route-doc`（分支 `wp-p19-route-doc`）内完成，基线提交 `938f3e2280e5d73442fbf47370fdb1826283435c`（dev `938f3e2`）。
- 未读取后写入、未修改主工作区 `F:/XINGTIAN` 的任何文件；所有源码、校验器、Cargo 清单与锁文件均只读核查。
- 本包仅新建两份文件：主交付文档 `docs/design/P20_Engine_Route_ADR_Preparation.md` 与本执行说明。未修改 `src/`、`apps/`、`crates/` 下任何文件，未修改任何 `Cargo.toml`、`Cargo.lock`、`LICENSE`、`docs/supply_chain/SBOM.json`、`MANIFEST.sha256`、SEC 文件、`test_registry.json`、WBS 索引或 `tests/scripts/` 下脚本，未更新 `MANIFEST.sha256`，未 push，未使用 `rm -rf` 或递归强删。
- 主文档 frontmatter 为 `status: DRAFT_PENDING_SIGNATURE`，文末架构委员会、要件方、安全评审负责人与日期四栏均为下划线空白；主文档中所有路线 B/C、crate 与 ADR 编号均以“待评审候选 / 若委员会批准 / 仅为编号提案”措辞表述，不构成路线批准或 crate 选定。

## 1. 只读核查清单与关键事实核对结果

| 核查对象 | 只读核对结果 |
|---|---|
| 开发计划 `docs/plans/Post_P16_Development_Plan_v1.0.md` | 核对 §2 D-1（:84-90 路线 A/B/C 表）、D-2（:92-94 禁纯 std 自研 TLS/完整 JS 建议）、D-3（:96-101 LICENSE 与 :287 陷阱）、D-4（:103-106 仓库外隔离 POC）；§7.1 `P19-ROUTE-DOC`（:253）；§7.2 P20-A（:257-260）/P20-B（:261-263） |
| `crates/aiweb-core/src/ports.rs` | `PagePort` 在 :25-29，含 `type Snapshot`、`snapshot(&self, &PageId, &VersionVector)`、`generation(&self, &PageId)` 两方法；文件头 :1-5 声明非真实 OS/网络边界；`WebEngineFactory` :32-35 |
| `apps/aiweb-console/src/headless_pool/caps.rs` | `CANONICAL_OPS` 数组位于 :78-110，逐项计数恰为 **31**；`capabilities_document` 在 :15-69（JS/HTTPS/WebSocket 均 false） |
| `apps/aiweb-console/src/headless_pool/session.rs` | `TabEntry` 在 :9-15，字段名 `session` 直接持有具体 `BrowserSession`（:11）；`SessionEntry` 在 :26-36 含 `tabs`、`active_tab`、`events`、`transport: HttpFetcher`；`tab_summary_json`（:61-102）与 `push_session_event`（:38-59）直接读取 `BrowserSession` 字段 |
| `pool.rs` 与 `registry.rs` | `PoolOperationPlugin`（`pool.rs`:47-50）、`PoolInner.ops`/`op_index`（:58-63）、`execute` 外层 `catch_unwind`（:95-106）、`create_session_slot`（:206-291）；`BUILTIN_PLUGIN_SPECS`（`registry.rs`:133-351）与长度断言（:354-358） |
| 池 31 个 op 实现文件 | 逐一阅读 `ops_session.rs`、`ops_nav.rs`、`ops_form.rs`、`ops_element.rs`、`ops_observe.rs`、`ops_batch.rs`、`error.rs`、`util.rs`，核对每个 op 的参数名、默认值、返回 JSON 字段与 HTTP 错误码映射（`error.rs`:106-121） |
| `crates/aiweb-core/src/browser.rs` 与表单/handoff | `BrowserSession` 字段在 :72-100（含私有 `doc`、`layout`、`handoff`）；公开方法行号逐个核对（`new` :283、`navigate` :384、`take_snapshot` :709、`resolve_ref` :773、`agent_navigate` :797、`hand_off` :818 等）；确认 `BrowserSession` 本身**无 screenshot 方法**（截图在池 `ops_observe.rs`:76-189 合成）；`BrowserSession` 的 `agent_fill`/`agent_type`/`input_value` 位于 `crates/aiweb-core/src/browser/form_value.rs`；`HandoffSession::agent_step` 检查顺序见 `crates/aiweb-core/src/handoff.rs`:214-224 |
| 纯 `std` SHA-256 与 base64 | 位于 `apps/aiweb-console/src/headless_png.rs`：`base64_encode` :15、`base64_decode` :40、`sha256_compress` :109、`sha256_hex_bytes` :161；全仓检索确认**无 SHA-1 实现**，主文档因此要求新写 SHA-1 并引用 RFC 6455 向量（`dGhlIHNhbXBsZSBub25jZQ==` → `s3pPLMBiTxaQ9kYGzzhZRbK+xOo=`） |
| 沙箱评估文档 | 实际文件名确认为 `docs/assessment/platform-sandbox-assessment.md`；禁止安全失败静默切 Chromium 的原文在 **:91**（“不得自动切换到更宽松配置或 Chromium backend 后报告成功”），:44 策略失败拒绝服务、:40-41 Linux/Windows 平台定位 |
| `tests/scripts/validate_supply_chain.py` | 精读 :1-321：`Cargo.lock` 5 包与 `source` 检查 :165-182（`source` 拦截 :174-175，包集合不等 :179-180）；SBOM `third_party_crates=[]` 与 `components==lock_set` 在 :185-214；`validate_members` 只读根 `Cargo.toml` 与 `workspace.members` 对应 `{member}/Cargo.toml`（:223-225），**不递归 glob 所有 `Cargo.toml`**，全部 27 个校验器均无 `vendor/` 递归扫描；许可证分支 :281-307，:287 先于 :293 导致双许可声明落入未签 mismatch 分支，:305-306 内层 else 逻辑不可达；脚本无第三方 SPDX 白名单循环 |
| CI 与 cargo 命令 | `.github/workflows/ci.yml` 本身无直接 cargo 命令（:22 调 `run_all.sh`，:45 调 `run_red_green_gate.py`）；核查发现 `tests/scripts/run_all.sh`:5-7、`run_all.ps1`:5-7 与 `run_red_green_gate.py`:1476 的 cargo test/clippy 命令**当前均未带 `--offline`**，job/目录名含 `offline` 不等于命令参数；仓库根当前无 `.cargo/` 目录；此口径差已如实写入主文档 §4.4 |
| `docs/adr/` 目录 | 共 16 份 `ADR-*.md`：`ADR-DD-001`..`ADR-DD-010`、`ADR-RED-001`..`ADR-RED-006`，全部 `status: DRAFT_PENDING_SIGNATURE`；另有 `DEC-13-freeze-package.md`（非 `ADR-*.md` 命名） |
| `tests/results/wbs_index.json` | 只读解析 44 个真实 `WP-x.y` id；主文档未写入任何 `WP-x.y` token，避免与母 WBS 集合产生偏差；`P17-xx` token 亦未使用 |
| POC 归档 `evidence/poc_dec02_dec03/` | 核对 `POC_REPORT_DEC02_DEC03.md`、`boa_results.json`、`boa_license_closure.json`、`html_cases_results.json`、`html_license_closure.json`、`stylo_license_closure.json`。**路径勘误**：`stylo_tree.txt` 实际位于 `evidence/poc_dec02_dec03/logs/stylo_tree.txt`（而非目录根），主文档已显式说明。实测数字核对：Boa `elapsed_ms=4.7173`、默认限制 kill `2043.312 ms`、host sleep `1202.7353 ms`、host hang kill `1286.89 ms`、冷启动 p50/p95 `1248.6`/`1898.6` µs、build+eval p50/p95 `6563.5`/`9700.0` µs、峰值 RSS `415.832 MiB`、135（Win 131）包与 15 个窄 allowlist 标记包；html5ever 整树 0/18、body 5/18（0.277778）；Stylo 142 第三方包、14 个 MPL-2.0、52 normal + 6 build、未编译 |

## 2. 自动核对脚本与实测输出

### 2.1 31 个 op 映射表集合与顺序核对

核对方法（只读内联 Python 执行，未在仓库落盘临时脚本）：

1. 从 `apps/aiweb-console/src/headless_pool/caps.rs` 的 `pub const CANONICAL_OPS` 数组段用正则提取全部双引号字符串得到 `ops`（长度 31）；
2. 截取主文档 `### 2.3 31 个 CANONICAL_OPS 全量映射表（31/31）` 到 `### 2.4` 之间的文本，用 `^\| \d+\. \`([a-z_]+)\` \|` 多行正则提取表格 op 列得到 `table_ops`；
3. 同时比较数量、集合相等、逐项顺序相等及差集。

实测输出：

```text
CANONICAL_OPS count=31, doc_table_count=31, set_equal=True, order_equal=True, missing=[], extra=[]
```

### 2.2 引用路径存在性核对

核对脚本逻辑：从主文档提取所有反引号包裹的 token，筛选以 `crates/`、`apps/`、`tests/`、`docs/`、`evidence/` 开头且不含通配符（`*`）或占位符（`<`/`>`/`|`）和空格的字符串，用 `pathlib.Path(token).exists()` 在 worktree 根下检查；另扩展检查所有形如带 `/` 的 `.rs`/`.py`/`.md`/`.json`/`.yml`/`.toml`/`.sh`/`.ps1` 反引号文件路径（含 `.github/...`，排除外部绝对路径）。对主文档中有意提及但磁盘不存在的产物（`verified_execution.json`）改为只写文件名反引号、不写 `tests/...` 路径形式；对尚未创建的 `.cargo/config.toml` 提案路径去掉路径反引号并明确标注未创建。

最终结果（本文件落盘后复跑）：见 §2.4 最终复跑汇总，引用路径缺失数为 **0**。

### 2.3 编号 token、frontmatter 与签署栏检查

- 正则 `\bWP-[1-8]\.\d{2}\b` 在主文档命中集合为空（`wbs_index.json` 差集为空，不会引入任何不存在 WP token）；正则 `P17-\d{2}` 命中为空（未造 P17-05 等编号）。
- 提案 ADR 编号 `ADR-SUPPLY-001`、`ADR-SUPPLY-002`、`ADR-JS-001`、`ADR-TLS-001` 均不带 `docs/adr/` 文件路径反引号，主文档明确声明未起草对应文件、未签署；`release_gate.py` 对引用不存在 ADR 文件的输入仍 fail-closed。
- 主文档 frontmatter 含全部必需键：`document_id: AIPWE-DESIGN-P20-ROUTE-001`、`title`、`version: 1.0.0`、`status: DRAFT_PENDING_SIGNATURE`、`date: 2026-12-31`、`language: zh-CN`；文末四行签署栏全部为 `________` 下划线。

### 2.4 27 个校验器、发布门禁与路径/表格核对最终输出

在 worktree 根目录用 Python 枚举 `tests/scripts/validate_*.py`（共 27 个）逐一以 `subprocess.run([sys.executable, script], capture_output=True, text=True)` 执行（不修改任何脚本），并单独执行 `python tests/scripts/release_gate.py`：

- 27 个校验器文件名与返回码：`validate_sec_catalog.py`、`validate_sec_catalog_v110.py`、`validate_sec_catalog_v111.py`、`validate_sec_catalog_v12.py`..`validate_sec_catalog_v19.py`、`validate_supply_chain.py`、`validate_traceability.py`、`validate_wbs.py`、`validate_wbs_phase1.py`..`validate_wbs_phase11.py`（含 phase10、phase11，不含不存在的 phase12）、`validate_wbs_phase13.py`、`validate_wbs_phase14.py`——按 `sorted(glob)` 实际展开共 27 项，**每一项 rc=0（27/27 rc=0，nonzero=[]）**。
- `python tests/scripts/release_gate.py`：**rc=4**（预期 BLOCKED；`verified_execution.json` 不存在，输出报告说明保持 fail-closed）。
- 纯文档变更未运行 cargo 编译（任务约定纯 md 不需要 cargo 编译）。

最终复跑机器输出原样记录（两份目标文件均已写入、提交前执行）：

```text
CANONICAL_OPS count=31, doc_table_count=31, set_equal=True, order_equal=True, missing=[], extra=[]
main_doc repo-prefixed backtick paths checked=40, missing=[]
evidence_doc repo-prefixed backtick paths checked=24, missing=[]
validators_total=27, rc0_count=27, nonzero=[]
release_gate_rc=4
main_doc_lines=578
```

## 3. 提交前最终核验记录

- 主文档章节清单（与最终文件标题一一对应）：§0 定位、基线与不可逾越红线；§1 现有代码结构核查；§2 多引擎会话 `EngineSession` 设计（覆盖 31 个 op，含 31/31 全量映射表与 CDP 同步桥接）；§3 路线 C（外部 Chromium / CDP sidecar 工程预研）；§4 路线 B（第三方 crate 落地阻塞与 ADR 全清单）；§5 P17 仓库外隔离 POC 实测证据约束；§6 人类委员会一页式 Go/No-Go 决策核对表；§7 签署栏（留空）。
- 变更文件列表与 git 提交信息：提交时仅暂存上述两份新增 `.md` 文件，提交后 `git status --short` 应为空、`git show --stat --oneline HEAD` 仅显示这 2 个文件变更。

签署：________

日期：________
