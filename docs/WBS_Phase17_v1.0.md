---
document_id: AIPWE-WBS-PHASE17-001
title: Phase 17 — 上游会话传输与可写表单地基、GUI lib 化与 CI/治理防自欺加固
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
predecessor: AIPWE-WBS-P16-001 v1.0（docs/WBS_Phase16_v1.0.md，6 个阶段工作包 / 4 道门槛未达成）
---

# Phase 17 — 上游会话传输与可写表单地基、GUI lib 化与 CI/治理防自欺加固

> **Owner 开工授权依据**：Owner 于 2026-12-31 对话中明确回复“全部按推荐默认，开工后续所有内容”，据此确认 Post-P16 总体计划（`docs/plans/Post_P16_Development_Plan_v1.0.md`，授权记录见其文末 §12）的推荐默认决策：D-1 路线 A（P17–P19 纯 Rust `std` 零依赖深化）、D-2 禁止自研 TLS/JS、D-3 选项 A 纯 MIT（严格遵循“先修备忘录事实 → owner 本人签字 → 再同步 Cargo/SBOM”顺序，备忘录未签署前不改 `LICENSE`/`Cargo.toml`/`SBOM.json`）、D-4 授权在交付仓库之外的 `F:/XINGTIAN_poc/` 做上游决策项隔离 POC（不动交付 workspace 依赖与 Cargo 文件）、D-5 采用托管 `ubuntu-24.04` 尖刺与仓库内 CODEOWNERS/CI 支持（GitHub 网页 Environment 评审人保护仍需人类管理员配置）、D-6 `aiweb-headed` 保留为冻结薄壳并 lib 化。本阶段正式工作包仅下列四个（编号集合为 `P17-01` 至 `P17-04`），其余治理附加项、阶段收口与 ADR 草案可选包用文字单独跟踪，不占正式 WP 编号。计划正文 frontmatter 仍为 `DRAFT_PENDING_SIGNATURE` 且签署栏留空，代理不代签。

> **诚实定位与网络边界（不可违背）**：Phase 17 继续执行 **EgressPolicy::LoopbackOnly**（**公网默认关闭 / 公网保持关闭**）：默认出站仅允许回环 `http://`（`127.0.0.1`、`localhost`、`::1`）、本地 `file://` 与内部 `about:` 页面。**不支持 HTTPS/TLS**：`https://` 在建立 socket 前即以 `https_tls_unsupported_pure_std` 显式拒绝，**绝不降级为明文 HTTP**，且不自研 TLS 密码栈。**不执行 JavaScript**、不自研完整 JS 引擎、不支持 WebSocket/SSE 长流推送；表单值模型只实现纯 DOM live value 状态，不支持表单 action POST 提交、文件上传或 JS input/change 事件派发。会话、标签、Cookie、快照与事件仅驻留**进程内存**，进程重启即丢失（lost on restart），**NOT durable audit evidence**。无真实 OS 沙箱，不构成安全验收，不宣称兼容 Chromium/WebKit/Gecko。

> **状态语义与治理红线（不可违背）**：`fixture_only` 表示仅在本地受限夹具范围内交付；`in_progress` 表示工作包已获授权开工但尚未完成验收，`fixture_tests_passed` 表示对应受限夹具测试已通过（仍非安全验收或出关声明）。所有白名单状态 token（`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`）均**非安全验收、非浏览器兼容、非门槛达成声明**。`tests/results/test_registry.json` 中 **56 项**群组/对抗计划测试保持 **`未执行`**；`tests/results/verified_execution.json` 保持缺失（绝不创建）；`release_gate.py`（`release_gate`）保持 **rc=4（BLOCKED）**（防自欺加固后无真实证据仍须 rc=4）；本阶段门槛 `G-P17-1`..`G-P17-4` **全部未达成**（`achieved=false`、`evidence_file=null`）。所有 ADR/DEC 与新增草案保持 `DRAFT_PENDING_SIGNATURE` 且签名行空白，任何人不得代签。**SEC v1.0..v1.11 全部不改**（SEC v1.11 继续保持 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`），P17 **不新增 SEC v1.12**。`run_all.sh` 与 `run_all.ps1` 的 **27 个离线校验器**注册行清单与顺序保持不变，不新增 `validate_*.py` 脚本（P17 文档契约通过 Rust 测试 `p17_docs_contract_tests.rs` 随 `cargo test` 自动执行）。官方红绿门禁计划本轮保持 **98 项**不新增不修改；`run_red_green_gate.py` 除 GUI lib 化必要映射外不改，且本工作包不提交 `red_green_matrix.json` 改动。`MANIFEST.sha256` 由主会话在合并验收后按最终 HEAD 规范 blob 统一校准（仍固定原 42 条路径与顺序），本基线分支不改 `MANIFEST.sha256`。零第三方 crate：`Cargo.lock` 保持恰 5 个无 `source` 字段的工作区包，`Cargo.toml`/`LICENSE`/`SBOM.json` 在本阶段主线零改动。

## 1. 工作包清单与退出证据

| 编号 | 名称 | 主要交付物与真实文件 | scope / status | 父工作包引用与决策 | 退出证据（夹具级） |
| --- | --- | --- | --- | --- | --- |
| P17-01 | 上游会话传输层：共享 Cookie 罐、上游 keep-alive 连接池、响应分帧加固与 `window/new` `activate` 修复 | `crates/aiweb-core/src/http_client.rs`（分帧与连接复用加固，保留 6 处官方门禁 `fixed` 片段）、新增 `crates/aiweb-core/src/cookie_jar.rs`（有界 RFC 6265 子集）、`headless_pool` 会话上下文共享 Cookie 罐/连接池与 `ops_session.rs` `op_tab_new` 消费 `activate` 参数、新增 `tests/p17_http_transport_tests.rs` | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.05`/`WP-3.01`/`WP-4.01`；决策：`DEC-03`/`DD-018` | 核心 24 + 池 13 新增集成测试、20 次同 origin 连续 GET 服务端 TCP accept=1、局部变异证伪记录：`evidence/execution_2026-12-31_p17_transport.md` |
| P17-02 | 可写 DOM 表单值模型与 `fill`/`type`/`input_value` 全链路（池、REST、WebDriver、MCP） | `crates/aiweb-core/src/browser.rs`/`layout.rs`（live value 与 password 掩码）、`caps.rs`/`registry.rs`/`mcp_*`/`webdriver_compat.rs`（`CANONICAL_OPS` 与 MCP 工具 28→31、WebDriver `/value` 与 `/clear`）、新增 `headless_pool/ops_form.rs`、新增核心与接口测试文件 | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.02`/`WP-4.03`/`WP-4.01`；决策：`DEC-03`/`DD-018` | 核心 17 + console 25 接口测试（含真实 stdio MCP 子进程）、局部变异证伪记录：`evidence/execution_2026-12-31_p17_form_value.md`；`browser_evaluate` 与 `/execute/*` 仍 unsupported |
| P17-03 | `aiweb-ego` 与 `aiweb-headed` lib 化去 `#[path]` 与 `aiweb-headed` 冻结薄壳定位 | 新增 `apps/aiweb-ego/src/lib.rs` 与 `apps/aiweb-headed/src/lib.rs`（不改 `Cargo.toml`/`Cargo.lock`）、`main.rs` 收敛薄壳、两 crate `tests/*.rs` 12 处 `#[path]` 归零；`aiweb-headed` 文档标注冻结 P10 fixture 展示薄壳 | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-7.01`/`WP-8.01`；决策：`DEC-12` | `#[path]` 12→0、测试函数名 149→149 零丢失、27 校验器通过、`preflight_mutations` 零错误与 #44/#45/#50 变异红绿实测：`evidence/execution_2026-12-31_p17_gui_lib.md` |
| P17-04 | CI 双 job 并行与缓存、`release_gate.py` 防自欺加固、出关就绪探针修正与母 WBS 追踪口径说明 | `.github/workflows/ci.yml`（拆 `offline-rust-tests` 与 `red-green-mutation` 双 job）、`tests/scripts/release_gate.py`（`--root` 临时目录测试注入、schema 必填/HEAD SHA/digest 校验）、`tests/scripts/probe_release_readiness.py` 扫描口径修正、`docs/WBS_v1.0.md` 仅文末追加口径说明、新增 `p17_release_gate_hardening_tests.rs` | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-8.01`/`WP-7.06`/`WP-7.01`；决策：`DEC-12`/`DEC-03` | `p17_release_gate_hardening_tests.rs` 20 测试与探针口径修正测试：`evidence/execution_2026-12-31_p17_ci_gov.md`；无真实证据时 `release_gate.py` 仍 rc=4，仓库内绝不写测试证据文件 |

**允许状态 token（白名单）**：`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`。四个工作包初始基线统一为 `in_progress`；Wave 1 全部合入 `dev`（合并 HEAD `32d5791`）后，本阶段收口将其同步提升为 `fixture_tests_passed`（`scope` 保持 `fixture_only`）。所有状态提升均不代表出关、安全验收、浏览器兼容或公网/HTTPS 开放。

## 2. 设计原则与边界（不可违背）

1. **路线 A 纯 `std` 零依赖深化**：Cookie 罐与连接池只在 `aiweb-core` 内用标准库实现；隔离 POC（上游 DEC-02 JS 引擎与 DEC-03 HTML/CSS 解析候选）只发生在交付仓库之外的 `F:/XINGTIAN_poc/`，POC 结果仅作人类委员会评审材料，绝不自动引入交付 `Cargo.toml`/`Cargo.lock`。
2. **安全失败与防走私优先**：`https://` 在建 socket 前拒绝且不降级；连接入池前必须完整消费响应体且非 `Connection: close`；`Transfer-Encoding` 与 `Content-Length` 冲突或多 `Content-Length` 冲突一律拒绝；连接池陈旧连接仅在未收到任何响应字节时有限重试，避免非幂等副作用放大。
3. **表单诚实边界**：`value` 属性与 DOM live value 分离；密码字段在快照、layout 与 `element_info` 中掩码；拒绝 `type=file`、非法 `select` 值与超长输入；handoff 持权与 epoch fencing 保持强制；`browser_evaluate` 与 WebDriver `/execute/*` 继续返回不支持。
4. **工程重构不丢测试、不破门禁钉点**：`aiweb-ego`/`aiweb-headed` 只借 Cargo 自动发现 `src/lib.rs` 去 `#[path]` 重复编译，不改包数与清单；SEC 校验器钉住的文件路径与守卫函数名保持不变；官方 98 项红绿门禁 `fixed` 片段保持 `count == 1`。

## 3. 门槛（全部未达成）

- `G-P17-1`：会话级共享 Cookie 罐、上游 keep-alive 连接池与 `window/new` `activate` 修复在回环受限夹具下可复现（非公网或 HTTPS 验收）——`achieved=false`，`evidence_file=null`。
- `G-P17-2`：可写 DOM 表单值模型与 `fill`/`type`/`input_value` 在池/REST/WebDriver/MCP 链路回环夹具测试通过（不含 JS 事件、文件上传或表单 POST 提交）——`achieved=false`，`evidence_file=null`。
- `G-P17-3`：`aiweb-ego` 与 `aiweb-headed` library 化去 `#[path]` 且保持冻结薄壳定位后，测试集合与既有离线校验器/门禁可复现通过——`achieved=false`，`evidence_file=null`。
- `G-P17-4`：P17 出关评审（CI 双 job 与 `release_gate` 加固不代表出关；Chromium/WebKit/Gecko 兼容、JavaScript、公网开放、HTTPS/TLS、OS 沙箱、安全验收、持久化审计证据均不在本轮）——`achieved=false`，`evidence_file=null`。

## 4. 与机器可读索引的一致性

本文第 1 节表格中的 `scope / status` 与 `tests/results/wbs_phase17_index.json` 中各工作包的 `scope`/`status` 字段逐一相等（格式 `` `<scope>` / `<status>` ``）；JSON 中 `document_id = AIPWE-WBS-PHASE17-001`、`version = 1.0.0`、`date = 2026-12-31`、`predecessor_document` 指向 `AIPWE-WBS-P16-001 v1.0`；4 道门槛 `G-P17-1..G-P17-4` 的 `achieved` 均为 `false` 且 `evidence_file` 均为 `null`。该一致性由 `apps/aiweb-console/tests/p17_docs_contract_tests.rs` 在 `cargo test` 中自动断言。

## 5. 本阶段收口与实测证据（Wave 1 合并后）

- **合并与首轮实测基线**：P17-01..04 已合入 `dev`（合并 HEAD `32d5791`）。主会话在隔离 `CARGO_TARGET_DIR` 首轮实测：`cargo fmt` rc=0、`clippy --workspace --all-targets --offline -- -D warnings` rc=0、`cargo test --workspace --all-targets` **1243 passed / 0 failed / 2 ignored**（88 个结果行）。与 P16 基线 1566 的差值 **−323 = −429（`#[path]` 去重消除重复单测副本）+ 106（净增用例）**；既有测试函数零丢失（仅 8 个 `unit_main_*` 从 `main.rs` 移至 `lib.rs`；2 个函数因行为变更重命名：`catalog_has_exact_28_tools_and_valid_schemas_annotations` → `catalog_has_exact_31_tools_and_valid_schemas_annotations`，`parallel_four_sessions_and_per_tab_cookie_isolation` → `parallel_four_sessions_and_session_cookie_sharing`）。
- **能力矩阵与接口口径**：见 `docs/design/P17_Core_Capabilities_v1.0.md`（对照 P16 基线、池/REST/WebDriver/MCP 矩阵、Cookie/keep-alive/表单语义、明确仍不支持项）。`capabilities_document()` 与 MCP `HONESTY_BOUNDARY_TEXT` 已核对为 31 工具与可写表单事实一致。
- **GOV-POC-A 与 D-5 治理附加项（文字跟踪，不占正式 WP 编号）**：仓库外隔离 POC 证据已归档至 `evidence/poc_dec02_dec03/`（`DRAFT_PENDING_SIGNATURE`、签署栏空白，代理建议退回补证或维持未冻结）；12 份新 ADR 草案连同原有共 16 份 ADR 全部未签；`LICENSE_DECISION_MEMO.md` 事实已修正为 5 包但仍 `DRAFT_PENDING_OWNER_SIGNATURE`。D-5 仅提交仓库内 `.github/CODEOWNERS` 与手动触发的 `.github/workflows/sandbox-spike.yml`（`workflow_dispatch` only，不含自动 push/PR 触发）及非破坏性探针脚本 `tests/scripts/linux_sandbox_spike.sh`；GitHub 网页端 Environment required reviewers 与 CODEOWNERS 分支保护启用仍需人类管理员配置。
- **收口执行记录**：`evidence/execution_2026-12-31_p17_doc_closeout.md`。
