# P17 阶段收口（P17-DOC）、POC 证据归档与 D-5 支持文件执行证据

- 执行日期：2026-12-31
- Worktree：`F:/XINGTIAN_wt/p17-doc`（分支 `wp-p17-doc`，基线合并提交 `32d5791e6a98687f88bc376f63c31e04616b257a`；全程未修改主工作区 `F:/XINGTIAN`）
- Cargo target：独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p17-doc`，cargo 命令均带 `--offline`
- 计划依据：`docs/plans/Post_P16_Development_Plan_v1.0.md` §5.2（P17 Wave 2 `P17-DOC` 收口）、§8.1、§9.2 与 §12 owner 授权记录（D-3/D-4/D-5 边界）。注：计划正文 §9 下仅有 §9.1 与 §9.2（无 §9.4 小节），已核对原文。

## 1. P17 WBS 提升与母 WBS 追加

- `docs/WBS_Phase17_v1.0.md` 与 `tests/results/wbs_phase17_index.json` 中 `P17-01`..`P17-04` 全部从 `in_progress` 提升为 `fixture_tests_passed`，`scope` 保持 `fixture_only`；md 表格精确写作 `` `fixture_only` / `fixture_tests_passed` ``；JSON `exit_evidence` 已更新为磁盘真实存在的交付文件与证据文件路径。
- `apps/aiweb-console/tests/p17_docs_contract_tests.rs` 原 :163 钉死初始 `in_progress` 的断言已同步改为断言 `fixture_tests_passed` 且 `scope == "fixture_only"`（未放宽校验）。
- `G-P17-1`..`G-P17-4` 全部保持 `achieved=false, evidence_file=null`；md 与契约测试 `.rs` 中 `P17-\d{2}` token 集合严格等于 `{P17-01, P17-02, P17-03, P17-04}`（收口用文字“本阶段收口”，未写其他编号）。
- 母 WBS `docs/WBS_v1.0.md` 仅在文末追加 `§11.16 P17 阶段交付状态说明`：未删改历史行，`WP-[1-8].\d{2}` token 集合与追加前完全相等（44 个），不含 `production_ready` / `chromium_compatible` 子串；明确 `G-P17-*` 未达成、`AC-00..04` 全部 `achieved=false`、12 份新 ADR 草案（共 16 份 ADR）未签、`release_gate.py` 仍 `rc=4`。`tests/results/wbs_index.json` 未改。
- P15 竞品矩阵与 P15/P16 历史 WBS、README 历史段落零改动。

## 2. `capabilities_document()` 与 MCP `HONESTY_BOUNDARY_TEXT` 核对结果

结论：**已与 31 工具和可写表单事实一致，无残留“28 工具 / 不支持 fill”硬编码错误文案，因此未修改 `caps.rs` 或 `mcp_catalog.rs` 等生产代码。**

- `apps/aiweb-console/src/headless_pool/caps.rs`：
  - `operations` 直接由 `CANONICAL_OPS`（31 项，末尾 `fill`、`type`、`input_value`）映射生成，无硬编码 28 列表；
  - `form_text_value_model: true`、`form_value_max_bytes: 65536`、`form_password_mask: "********"`、`form_fill_semantics: "fill replaces live value; type appends; input_value returns real live value"`、`form_js_events_dispatched: false`、`form_action_post_supported: false`、`file_upload_supported: false`、`image_rendering_supported: false` 均与代码和测试一致；
  - `unsupported_tools` 列出的 3 项为 `browser_evaluate`（无 JS 引擎）、`browser_press_key`（不合成键盘按键，建议用 `browser_type` 追加文本）、`browser_select_option`（建议用 `browser_fill` 传已有 option 值，未单列工具）——均属实，没有把 `browser_fill`/`browser_type` 误列为不支持。
- `apps/aiweb-console/src/mcp_catalog.rs` `HONESTY_BOUNDARY_TEXT`（:23–33）与 `server_instructions()`（:36）：已明确 `browser_fill` 替换、`browser_type` 追加、`browser_input_value` 返回真实 live 值，65536B 上限、拒绝 `type=file`/checkbox/radio/非法 option、密码固定 `********` 掩码、不派发 `input`/`change`、不提交表单 POST、不上传文件；无 `NO writable DOM input value model` 残留（`p17_form_api_tests.rs:1257` 亦钉死此负向断言，本次 console 全量测试通过）。
- `mcp_tools.rs:253` 单测函数已更名为 `catalog_has_exact_31_tools_and_valid_schemas_annotations`（实测存在并通过）；重命名后的 Cookie 测试函数名为 `parallel_four_sessions_and_session_cookie_sharing`（`p16_parallel_pool_tests.rs:320`）。这两个名称已同步写入 P17 WBS §5、能力矩阵与 README 核对口径。

## 3. 能力矩阵、外链 CSS 与仍不支持项代码核对

新建 `docs/design/P17_Core_Capabilities_v1.0.md`，单列仍不支持清单。代码核对事实：

- 外链 CSS：在 `crates/aiweb-core/src/` 全文 grep `stylesheet` / `"link"` 确认，`browser.rs` 只消费内联样式（无 `<link rel="stylesheet">` 抓取），`css.rs:556` 仅把 `"link"` 列入隐藏/非内容标签集合，故当前确实**不抓取外链 CSS**（留待后续外链样式表规划）。
- 上游 form action POST：`browser.rs:20` 与 `ops_form.rs:12` 文档及实现明确不执行 form action POST；上游 `HttpFetcher` 请求构建 `build_request` 只发 GET。
- 图片：`<img>` 与 CSS 背景图不发网络请求、不渲染（`image_rendering_supported=false`，`mcp_catalog.rs` HONESTY 同步声明）。
- OS 沙箱 / WAL：交付二进制执行路径未接入 namespace/seccomp/job-object 隔离或 WAL 落盘恢复（P2/P3 同名夹具仅内存模拟）；`release_gate` `rc=4`、56 项 `未执行`。
- WebDriver `/execute/*`：实测代码 `webdriver_compat.rs:258-259` 返回 HTTP 404、W3C error `"unsupported operation"`；MCP `browser_evaluate` 返回 `isError: true`（code `unsupported_operation`）。

## 4. 双语 README 位置与钉值检查说明

- 新 P17 块位置：`README.md:5-12` 与 `README.zh-CN.md:5-12`（标题下说明行之后、原 P15/P16 块 `:13` 之前），独立顶部小节。`git diff -U0` 核对两个 README 均为 **0 行删除、纯插入**（各新增 8 行块，含行内要点），原 P15/P16 段落里 `28` 工具历史描述、`1566` 基线、keep-alive `50→1` 等历史事实原样未动。
- 钉值扫描：用 Python 扫描全仓全部 `*.rs` 与 `*.py`（排除 target）搜索 `README` 子串，结果**没有任何 `.rs` 测试或 `.py` 校验器断言 README 内容、28 工具数或块位置**（`README.md`/`README.zh-CN.md` 在 `MANIFEST.sha256` 42 条内，本分支按红线**不改 `MANIFEST.sha256`**，留主会话合并后按最终 HEAD 规范 blob 重算）。
- 新块中英文数字一致：工具/op **31**（28→31）、上游 **20** 次同 origin GET TCP accept=**1**（≤3）与本地服务面 keep-alive **100** 请求（1 连接/0 失败）、跨 tab Cookie 共享与跨 session 隔离、表单三语义与 `********` 掩码（仅 `input_value` 真实值）、GUI lib 化 `#[path]` **12→0**（149→149）、CI 双 job（45/60 分钟超时）、`release_gate` 加固后仍 `rc=4`、**56** 项 `未执行`、**27** 校验器（27/27）、**98** 官方门禁项、当前代码基线实测 **1243 passed / 0 failed / 2 ignored**（**88** 结果行）。
- P15/P16 契约测试（含 `run_all` 27 校验器计数、`test_registry` 56 项断言）实测全部通过（见 §7）。

## 5. GOV-POC-A 证据归档与引用文件存在性核对

- 归档目录：`evidence/poc_dec02_dec03/`。源目录 `F:/XINGTIAN_poc/` 全程只读复制，未修改原件。
- 归档规模：共 **79 个文件**（78 个从源目录原样字节复制的文件 + 1 个纯索引 `README.md`）：
  - `POC_REPORT_DEC02_DEC03.md`：与源文件 SHA-256/字节完全一致；frontmatter 仍为 `status: DRAFT_PENDING_SIGNATURE`，§9 签署表 5 行角色栏外单元格全部为空字符串。
  - 根级 JSON：`boa_results.json`、`html_cases_results.json`、`boa_license_closure.json`、`html_license_closure.json`、`stylo_license_closure.json`、`poc_summary.json`，以及报告 §8.1 引用的 `boa_metadata.json`、`html_metadata.json` 与 `license_audit.py`。
  - 报告 §8.1 列出的可复现 POC 源码目录 `dec02-boa/`、`dec03-html/`、`stylo-probe/`、`trait-red/`（不含 `target` 编译目录；其中 POC 自带 `Cargo.toml`/`Cargo.lock` 仅作归档参考，不属交付 workspace，根 `Cargo.toml`/`Cargo.lock` 零改动）。
  - 完整 `logs/` 目录（原目录仅约 970KB）：覆盖全部红绿测试 `.log`、rc 汇总、子进程隔离输出、tree、crates.io API JSON、Stylo metadata 与中间 build log。注：仓库 `.gitignore` 第 7 行有 `*.log`，提交时已对这 32 个归档日志显式 `git add -f`，确保报告内 `logs/*.log` 链接在仓库内全部可打开。
- 引用存在性脚本核对：
  - 扫描报告所有反引号 token 与裸相对路径，凡能在 `F:/XINGTIAN_poc/` 下解析出的相对文件引用（含 `logs/boa_child_*.log`、`logs/boa_red_*.log`、`logs/boa_full_build*.log` 等通配展开）共 **58 个唯一文件**，逐一检查在 `evidence/poc_dec02_dec03/` 下全部存在，**缺失数 0**；并显式核对 `dec02-boa/{Cargo.toml,Cargo.lock,src/main.rs,examples/probe_default_globals.rs}`、`dec03-html/{Cargo.toml,Cargo.lock,src/main.rs}`、`stylo-probe/{Cargo.toml,Cargo.lock,src/main.rs}`、`trait-red/bad_impl.rs` 均存在。
  - 78 个复制文件与源文件逐一字节比对全部一致（78/78）；目录内另写的 `README.md` 仅为索引，无签署栏。

## 6. D-5 支持文件检查

- `.github/CODEOWNERS`：覆盖 `docs/adr/**`、`docs/assessment/**`、`docs/supply_chain/**`、`LICENSE`、`/Cargo.toml`、`Cargo.lock`、`SBOM.json`（及 `/docs/supply_chain/SBOM.json`）与 6 个指定门禁/校验脚本，owner 均为 `@UlyssesLeoLee`；文件头注释说明启用分支保护 “Require review from Code Owners” 后生效并建议后续补充安全/架构团队 handle。
- `.github/workflows/sandbox-spike.yml`：`on` 仅含 `workflow_dispatch`（无 `push`/`pull_request`），`runs-on: ubuntu-24.04`、`timeout-minutes: 20`、`permissions.contents: read`，以 `bash tests/scripts/linux_sandbox_spike.sh ...` 调用并用 `actions/upload-artifact@v4` 上传 JSON/日志目录。
- `tests/scripts/linux_sandbox_spike.sh`（已 `chmod +x`）：脚本名不以 `validate_` 开头，27 校验器计数不变。`bash -n` 语法检查 rc=0；脚本内两段内嵌 Python 均通过 `compile()` 语法编译检查；本地 Git Bash（`MINGW64_NT`）实测 `rc=0`，输出与写入文件的 JSON 均可被 `json.load` 解析且内容一致，`sandbox_spike_feasibility == "skipped_non_linux"`，`note == "spike probe only, NOT sandbox acceptance"`。

## 7. 测试、静态检查与校验器实测结果

在本 worktree（`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p17-doc`，`--offline`）实测：

| 命令 | 实测结果 |
| --- | --- |
| `cargo test -p aiweb-console --test p17_docs_contract_tests --test p15_docs_contract_tests --test p16_docs_contract_tests --offline` | rc=0；三个套件各 **4 passed / 0 failed**（共 12/12） |
| `cargo test -p aiweb-console --all-targets --offline`（未改 `caps.rs`，仍额外加跑确保 console 全绿） | **rc=0，全部测试目标 0 failed**（含 `p17_form_api_tests` 25、`p17_pool_transport_tests` 13、`p17_release_gate_hardening_tests` 20、P15/P16/P17 契约测试各 4 等） |
| `cargo fmt --all -- --check` | rc=0 |
| `cargo clippy -p aiweb-console --all-targets --offline -- -D warnings` | rc=0（0 warning） |
| 27 个 `tests/scripts/validate_*.py` 逐一默认参数执行 | **27/27 rc=0**（含 `validate_wbs.py` rc=0：44 WPs / 5 milestones；`validate_supply_chain.py` rc=0：`5 workspace packages, 0 third-party crates`，`license_consistency=mismatch_documented_pending_owner_decision`） |
| `validate_sec_catalog_v19.py` / `v110` / `v111` `--require-guards` | 3/3 rc=0 |
| `python tests/scripts/release_gate.py` | **rc=4**（`BLOCKED`，`verified_execution.json` 缺失，未创建任何证据文件） |
| `python tests/scripts/probe_release_readiness.py` | **rc=4** 且 JSON `verdict="BLOCKED"` |

### 未触碰红线复核

- `Cargo.toml`（含所有成员 `Cargo.toml`，无 tracked 修改）、`Cargo.lock`、`LICENSE`、`docs/supply_chain/SBOM.json`、`test_registry.json`、SEC v1.0..v1.11 文件、`run_all.sh`、`run_all.ps1`、`run_red_green_gate.py`、`release_gate.py`、`probe_release_readiness.py`、`red_green_matrix.json`、`MANIFEST.sha256` 的 `git diff` 全为空。
- `tests/results/verified_execution.json` 不存在，未创建。
- 不 push、不改 `main`、不改 tag `v0.14.0`；`MANIFEST.sha256` 由主会话在合并后统一重算。
