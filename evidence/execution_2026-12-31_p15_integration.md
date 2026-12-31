---
title: P15-05 主会话跨层集成验收与交付收尾证据
date: 2026-12-31
status: evidence_only
related_wbs: AIPWE-WBS-P15-001 v1.0
---

# P15-05 主会话跨层集成验收与交付收尾证据

> 边界声明：本文记录纯 Rust `std` 自研 HTML/CSS 子集无头服务（非 Chromium/WebKit/Gecko/Chrome 兼容）的合并后测试与门禁复跑事实。`LoopbackOnly` 公网默认关闭，无 HTTPS/TLS（`https_tls_unsupported_pure_std` 绝不降级明文）、无 JavaScript、无 WebSocket/SSE 推送，会话/Cookie/事件仅驻留进程内存重启丢失（`NOT durable audit evidence`），无 OS 沙箱，不构成安全验收。所有状态提升只使用白名单 token，`G-P15-1..4` 全部 `achieved=false, evidence_file=null`。

## 1. 合并与提交链（全部 `--no-ff` 保留正式分支，rebase 显式检查 `REBASE_RC`）

- P15-02 MCP：`wp-p15-mcp-server` rebase 后 `--no-ff` 合入 `dev`（合并提交 `0ebb82a`）。
- P15-03 WebDriver 与 P15-04 文档：`wp-p15-webdriver-docs` 合入 `dev`（合并提交 `abf1496`，提交 `6079484`）。
- P15-01 无头池/REST/`aiweb-browserd`：`wp-p15-headless-api`（提交 `85469fb`）合入（合并提交 `cd3b219`）；跨层真实链路测试 `apps/aiweb-console/tests/p15_cross_integration_tests.rs` 与审查修整于 `02cf16b`（clippy 1.101 `bool_assert_comparison` 兼容）与 `ca7f5c5` 合入 `dev` 并推送 `origin/dev`。
- `v0.14.0` Pre-Release 严格在 P15 合并前发布，annotated tag 指向不可变提交 `bacc7cb`（未因 P15/P16 回移标签）。
- 跨平台与工具链修复：SEC v1.0..v1.10 校验器钉值由 Windows CRLF 磁盘哈希改为 LF 规范化后 git blob 哈希（提交 `b54ddce`，**历史 `.md` 文件字节零改动**，篡改恢复实测见提交说明与 CI 记录）。P15 CI run `52885014722` 在 `ca7f5c5` 上 `conclusion=success`。
- P15-05 为避免在紧接着的大规模架构重构前重复消耗一次完整 98 项门禁机时，状态收尾与官方全量门禁统一在包含 P16 重构的最终测试代码 HEAD **`ea1c4133c470daa4c9fa07fa23106d248e77d76d`** 上由主会话独立执行。随后仅提交文档/状态同步 commit，主会话以 `git diff ea1c4133c470daa4c9fa07fa23106d248e77d76d..<doc_commit>` 核实产品源码（`crates/` 与 `apps/` 下除本状态钉值断言文件 `p15_docs_contract_tests.rs` 外的全部文件）零改动，并在文档 commit 上复跑 `p15_docs_contract_tests`/`p16_docs_contract_tests` 与 27 个校验器。当时 CI（`ca7f5c5`）已经独立证明 P15 自身代码在干净 Linux 环境通过 `run_all.sh` 与 98 项门禁。

## 2. 交付面与跨层测试清单（cargo test 自动执行）

- 单元测试（`cargo test -p aiweb-console --lib`）：`aiweb-console` 自 P15 起已有 library target，`--lib` 有效（历史 README 中“无 lib target”只适用于 P5..P9 当时快照，本次在 README 顶部新块中澄清，不改写历史条目）。覆盖 `headless_pool`、`headless_api`、`headless_http`、`headless_json`、`headless_png`、`mcp_protocol`、`mcp_tools`、`webdriver_compat`。
- 集成测试目标：
  - `p15_headless_api_tests`（28 个 canonical op、会话/标签/快照/元素引用防陈旧、handoff 人机交接、HTTP 路由与回环 TCP 守护进程）；
  - `p15_mcp_tests`（工具 schema/annotations/输出包络、双时代协议 `2025-11-25` 与 `2026-07-28` `server/discover`、stdio 真实子进程换行 JSON-RPC、Streamable HTTP 与 DNS rebinding Origin 防护）；
  - `p15_webdriver_tests`（`{value}` 包络、能力合并与诚实声明、W3C element key、元素/窗口/导航路由、不支持操作拒绝且不调 Mock 池）；
  - `p15_cross_integration_tests`（同一真实二进制/回环 socket 跨协议链路）；
  - `p15_docs_contract_tests`（P15 WBS/JSON 白名单、md/json 一致、`G-P15-*` 未达成）。

## 3. 主会话最终 HEAD `ea1c4133c470daa4c9fa07fa23106d248e77d76d` 独立复跑结果（隔离 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-final-verify`）

- `cargo fmt --all -- --check`：`rc=0`。
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：`rc=0`（0 告警）。
- `cargo test --workspace --all-targets --offline`：`rc=0`，`80` 个测试目标结果行（`76` 个非空套件）合计 **`1566 passed / 0 failed / 2 ignored`**。细分关键目标实测用例数见下表：

| 包 | 基线 `ca7f5c5` passed | 最终 HEAD passed | 当前结果行 / 当前 ignored | 精确差值原因 |
| --- | ---: | ---: | ---: | --- |
| `aiweb-console` | 976 | 352 | 28 / 0 | **−624** = `−647`（去 69 处 `#[path]` 消除 723 次重复模块单测副本 + 净增 76 次 lib 单测）`+1`（`poisoned_session_and_directory_mutexes_recover`）`+7`（HTTP keep-alive）`+11`（并发池）`+4`（P16 契约） |
| `aiweb-core` | 564 | 574 | 37 / 2 | **+10** = `plugin.rs` 5 个单测 + `p16_plugin_tests.rs` 5 个集成测试（src 单测 277→282、0 丢失） |
| `aiweb-ego` | 535 | 535 | 11 / 0 | **0**（包源码未改） |
| `aiweb-headed` | 105 | 105 | 3 / 0 | **0**（包源码未改） |
| `aiwebctl` | 0 | 0 | 1 / 0 | **0**（包源码未改） |
| **合计** | **2180** | **1566** | **80 行（76 个非空套件，按 passed+failed+ignored>0 计）/ 2** | **−614** = `+10 − 624`；基线目标结果行 75 → 80（新增 3 个 console 集成测试文件 + 1 个 benchmark example 单测目标行 + 1 个 core 插件集成测试文件） |

> 补充说明：`test_cases` 56 项保持 `status="未执行"`。主会话首次用 Python `subprocess` 直接以裸 `"bash"` 调 `run_all.sh` 时，Windows `CreateProcess` 命中 `C://Windows//System32//bash.exe`（WSL 启动器，本机无可用 WSL 发行版，0.1s 报 `rc=1`），未进入任何项目命令；随即改用 Git Bash 执行同一命令 `bash tests/scripts/run_all.sh`（同一隔离 `CARGO_TARGET_DIR`），实测 **`rc=0`**（含内部 `cargo fmt --all`、`cargo test`、`cargo clippy -D warnings` 与全部 27 校验器），执行后 `git diff` 确认 0 个源码文件变动。

- `bash tests/scripts/run_all.sh`：`rc=0`；27 个离线校验器 **`27/27 rc=0`**；SEC v1.9/v1.10/v1.11 `--require-guards` **`3/3 rc=0`**（夹具覆盖映射，非安全验收）。
- 官方红绿门禁 `python3 tests/scripts/run_red_green_gate.py`：全新隔离 worktree 端到端实跑，退出码 `rc=0`，矩阵 `tests/results/red_green_matrix.json` 记录 **`98/98` `passed=true`（`all_passed=true`）**，每条红阶段 `rc=101` 且 `red_classification="test_failed"`（非编译错误冒充红），绿基线与恢复后绿 `rc=0`。
- `python3 tests/scripts/release_gate.py`：`rc=4 (BLOCKED)`（符合预期）。`test_registry.json` 56 项仍为 `未执行`，`verified_execution.json` 仍不存在。

## 4. 状态同步与 `MANIFEST.sha256`

- `docs/WBS_Phase15_v1.0.md` 与 `tests/results/wbs_phase15_index.json` 一致更新：P15-01..P15-04 `status=fixture_tests_passed`（P15-04 scope 保持 `planning_only`），P15-05 `status=delivery_synced`（scope `planning_only`）；`p15_docs_contract_tests.rs` 的 P15-05 预占保护断言同步改为校验最终 `delivery_synced`；`G-P15-1..4` 保持 `achieved=false`、`evidence_file=null`。
- 主 WBS 追加 §11.13，双语 `README.md` / `README.zh-CN.md` 顶部追加 P15/P16 实测与运行说明块。
- `MANIFEST.sha256` 保持固定 42 条路径与顺序，由主会话在文档提交完成后按 `git show HEAD:<path>` 规范 blob 字节重算（避免 Windows CRLF 磁盘漂移），并在下一单独提交中记录；自身不列入清单。重算复核结果：`代码测试 HEAD `ea1c413` 上因 P16-01 新增 `pub mod plugin;` 修改了 42 条内的 `crates/aiweb-core/src/lib.rs`，以及后续文档提交将修改 README.md/README.zh-CN.md；主会话严格在上述代码与文档各自提交完成后运行 `recalc_manifest.py`（按固定 42 条原路径与顺序读取 `git show HEAD:<path>` 规范 blob 计算 SHA-256 并逐条回读断言）并单独提交 MANIFEST 变更，避免 CRLF 工作区字节漂移`。
