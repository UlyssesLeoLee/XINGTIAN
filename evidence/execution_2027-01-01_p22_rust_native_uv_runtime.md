---
document_id: EVIDENCE-P22-2027-01-01
title: Phase 22 Rust 原生 DOM/HTTP 补齐与 uv 风格托管外部 Boa 运行时实测证据
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
evidence_scope: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
date: 2027-01-01
baseline_branch: dev
---

# Phase 22 Rust 原生 DOM/HTTP 补齐与 uv 风格托管外部 Boa 运行时实测证据

> **效力声明（最高优先级）**：本文 `status` 为 `DRAFT_PENDING_SIGNATURE`，证据口径 `POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`。所有 Next.js / React hydration / RSC 路由与流式 fetch 结果均为**本地回环生产构建夹具的工程实测**，**不是**浏览器兼容性认证（尤其不是 Chromium 或 WHATWG 全量兼容）、**不是** OS 安全沙箱证明、**不是**安全验收、**不是**发布出关证据。代理不代签任何 ADR/DEC/LICENSE/SEC 文件；`ADR-JS-001` 仍为未签署草案（`docs/design/ADR-JS-001_Uv_Style_Managed_JS_Runtime.md`，签署栏留空）。

## 1. 目标与架构决策（对应用户请求）

用户本轮明确指令：**“这些缺少的内容尽量用 rust 开发，必须用 js 的可以按照 uv 支持 python 的做法结合 rust”**。

本轮采用 `ADR-JS-001` 草案中的推荐工程路线 **R2**（草案仍待人类签署，工程实测不等于 ADR 生效）：

1. **能由 Rust 原生承接的能力全部下沉到 Rust**：
   - `aiweb-core`（纯 `std`）新增原生 `NodeKind::Comment`（`nodeType=8`）与 `NodeKind::DocumentFragment`（`nodeType=11`），HTML 解析器直接产出真实注释节点（React `<!--$-->` 等 SSR 锚点不再丢失或用 Text 伪装），并提供完整 `dom_tree.rs` DOM 树增删改查/属性/克隆/innerHTML/outerHTML 序列化与 `live_values` 受控表单值 API。
   - `aiweb-core`（纯 `std`）新增 `http_stream.rs`：`FetchRequest` 自定义方法/请求头/body、`HttpFetcher::fetch_with` 与 `open_stream`，`HttpBodyStream::read_chunk` 单次增量网络读取（未读尽不入连接池），请求头 CRLF/NUL/控制字符与走私/传输冲突头建 socket 前拒绝，`https://` 在 socket connect 前以 `https_tls_unsupported_pure_std` 拒绝且绝不降级。
   - `aiweb-core`（纯 `std`）新增 `json.rs` 与 `js_runtime/` 运行时管理器，以及独立外部运行时 `runtimes/js-boa` 内部的 Rust 原生 DOM/事件/定时器/`location`/fetch 流宿主绑定（16 个 Rust 源文件，11,503 行）。`xt-js-runtime` 进程内直接以库形式调用 `aiweb-core` 操作 `HtmlDocument`，因此 DOM 查询与变更在 worker 进程内是**内存函数调用**，跨进程 IPC 只承载高层任务与结果。
2. **必须用 JS 的部分按 `uv` 支持 Python 的方式结合（JS 胶水压缩 83%）**：
   - 纯 Rust 的 `uv` 不链接 `libpython` ↔ 纯 `std` 交付 `aiweb-core` **绝不链接 Boa 或任何第三方 crate**（主控通过外部 `p22_e2e` 驱动实测 `client_links_boa=false, client_pure_std_only=true`）。
   - `python-build-standalone` 托管 CPython ↔ 独立非根 `[workspace]` 的 `runtimes/js-boa`（包名 `xt-js-boa`，二进制名 `xt-js-runtime`，`boa_engine`/`boa_parser`/`boa_gc` 精确钉死 `=0.22.0`，独立提交 `Cargo.lock` 共 137 个 `[[package]]`、135 个 `source =` 第三方源条目；根 `Cargo.lock` 仍为 5 个包、0 个 `source =`，`SBOM.json` `third_party_crates=[]`）。
   - `uv python find`（显式路径 > 环境变量 > 托管版本目录 > `PATH`）↔ `resolve_runtime_executable`（`config.executable` > `XT_JS_RUNTIME` > 托管 `<root>/0.22.0/` 且重验收据 SHA-256 > `PATH`；显式路径缺失 fail-closed 不回退）。
   - `uv python install` staging 原子替换与元数据收据 ↔ `stage_local_runtime`（`.staging-`/`.backup-` 目录交换、`runtime-receipt.json` 记录 format/size/sha256/protocol_version、装后重算哈希并跑 `--runtime-info` probe；本地哈希核对非数字签名）。
   - 隔离子进程 ↔ `.env_clear()` + 最小白名单环境（`PATH`、Windows `SystemRoot`/`TEMP`/`TMP`）+ `extra_env`（仅 `--serve` 子进程），stdout/stdin 4 字节大端长度前缀 UTF-8 JSON 帧（32 MiB 上限先校验后分配、请求 `id` 严格匹配、超时即 kill+wait 防迟到响应串号、stderr 独立线程持续排空保留 64 KiB 环形尾部防死锁）。
   - `sitecustomize.py` ↔ `aiweb-core` 内嵌 22 行 `bootstrap.js`（`xt-js-sitecustomize` v1，749 B，仅挂 `__XT_SITE_CUSTOMIZE__` 与 `__xtInvokeCallbackSafe`，无 DOM 实现）。

## 2. 协作拓扑与合并记录

全部工作包均按约定采用**子代理 + 独立 git worktree + 本地独立 `CARGO_TARGET_DIR`** 并行实现，主会话逐个 `git rebase dev`（单独判 `REBASE_RC=0`）后 `git merge --no-ff` 回 `dev`，保留全部特性分支并清理临时 worktree，且主会话在主工作区独立复跑验证（不采信子代理自报）。

| WP | 分支（全部保留） | 原始 / rebase 后 commit | `dev` merge commit | 状态（`scope=fixture_only`） |
| --- | --- | --- | --- | --- |
| P22-01 | `wp-p22-01-dom-comments-mutations` | `78fa5b3` / `0cf3d75` | `37af33c` | `fixture_tests_passed` |
| P22-02 | `wp-p22-02-http-headers-stream` | `e783ae7`（基线已最新） | `de590f7` | `fixture_tests_passed` |
| P22-03 | `wp-p22-03-js-runtime-manager` | `cb223d7` / `78444e7` | `c4c6d8b` | `fixture_tests_passed` |
| P22-05 | `wp-p22-05-wbs-contract` | `1200b65`（基于 `c4c6d8b`） | `21e75af` | `delivery_synced` |
| P22-04 | `wp-p22-04-boa-runtime` | `0c405ea` / `ba67df7` | `2c1a3a2` | `fixture_tests_passed` |

合并后 `dev` 代码树（`2c1a3a2` 及后续仅文档同步提交）根目录 `git diff` 核对：`Cargo.toml`、`Cargo.lock`、`LICENSE`、`docs/supply_chain/SBOM.json`、`test_registry.json`、`run_all.sh`/`run_all.ps1`、`release_gate.py`、`probe_release_readiness.py`、`run_red_green_gate.py`（98 项 `MUTATIONS`）、`SEC v1.0..v1.11` 全部零改动。`runtimes/js-boa/Cargo.lock` 与 `/target/`（gitignore）均只在 `runtimes/js-boa/` 内。

## 3. Rust 与 JS 代码规模实测

| 组成 | 文件数 | 行数 | 字节数 | 说明 |
| --- | --- | --- | --- | --- |
| 交付 `aiweb-core` 新增核心模块：`dom_tree.rs` | 1 | 975 | — | 纯 `std` DOM 变更/属性/序列化/live value（另 `html.rs` 增加 Comment/Fragment 解析与匹配臂） |
| `aiweb-core` `http_stream.rs` | 1 | 883 | — | 纯 `std` 自定义请求与渐进式流 |
| `aiweb-core` `json.rs` + `js_runtime/`（`mod.rs` 140 + `worker.rs` 357 + `install.rs` 350 + discovery/framing/pool/sha256） | 8 | — | — | 纯 `std` uv 式运行时管理器 |
| 外部运行时 `runtimes/js-boa/src/*.rs` | 16 | 11,503 | 389,648 | Rust 原生 DOM/事件/定时器/`location`/fetch 流/URL/Text 绑定与 RPC 页管理 |
| 外部运行时 `runtimes/js-boa/tests/*.rs` | 5 | 488 | — | 运行时集成测试（含 `stage_roundtrip`/`worker_rpc`/`self_test`/`next_fixture`） |
| 外部运行时 JS 胶水：`bootstrap.js`（126 行 / 7,244 B）+ `streams.js`（143 行 / 6,831 B） | 2 | **269** | **14,075** | 仅转发原生 Rust 的 facade、`ReadableStream` 消费者侧胶合、`__xtGlueInit` 最小桥接 |
| `aiweb-core` `bootstrap.js`（`xt-js-sitecustomize` v1） | 1 | **22** | **749** | 极小引导，无 DOM |

对照 P21 L1 `prelude.js`（归档于 `evidence/p21_nextjs_compat/src_archive/cargo_l1/src/prelude.js`，**1,587 行 / 81,803 B**）：本轮运行时自带 JS 胶水降至 **269 行 / 14,075 B**，行数减少 **83.05%**（`1 - 269/1587`），字节减少 **82.79%**（`1 - 14075/81803`）；即使把 22 行 `sitecustomize` 一并计入也只有 291 行（减少 81.66%）。P21 L1 中“用 `NodeKind::Text` + `NODE_OVERRIDES` 伪装注释、用 `Document` 伪装 fragment、JS 侧 DOM 桥模拟 DOM 操作”的 workaround 已被 Rust 原生节点与原生绑定取代。

## 4. 主会话独立实测结果（非子代理自报）

### 4.1 交付工作区与独立运行时静态/单元门禁

- 主工作区（隔离 `CARGO_TARGET_DIR=F:/XINGTIAN/target`、`rust-lld` 快速链接器、F 盘临时目录）：
  - `cargo fmt --all -- --check`：`rc=0`。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：`rc=0`（0 警告）。
  - `cargo test --workspace --all-targets --offline`：`rc=0`，**109 个 `test result` 套件行，合计 1412 passed / 0 failed / 2 ignored**（较 Wave 1 的 1407 增加 5 个 P22 契约测试；2 项 stress 按设计 ignored）。
  - 官方 98 项 `preflight_mutations`：`MUTATIONS` 长度 **98**，返回 `errors: []`（`[]`）。
- 独立运行时 `runtimes/js-boa`（主工作区内独立目录、`--locked --offline`）：
  - `cargo build --release --offline --locked`：成功（首次主工作区构建 56.57s）。
  - `cargo fmt --all -- --check`：`rc=0`；`cargo clippy --release --offline --locked --all-targets -- -D warnings`：`rc=0`。
  - `cargo test --release --offline --locked`：5 个集成测试目标全部通过（`next_fixture`、`runtime_info`、`self_test`、`stage_roundtrip`、`worker_rpc` 各 1 项，共 5 passed / 0 failed；未设 `XT_NEXT_FIXTURE_URL` 时 `next_fixture` 按设计跳过外部站点用例仍计 1 项通过）。
  - `env -i`（清空全部环境变量，仅注入最小 `PATH`/`SystemRoot`/F 盘 `TEMP`/`TMP`）执行 `xt-js-runtime.exe --self-test <out_json>`：退出码 **0**，`passed: true`，**28/28** 项自检全为 `true`（原始文件 `evidence/p22_js_runtime/self_test_result.json`），其中含原生注释 `nodeType=8` 且排除出 `textContent`、Fragment 展开清空、`HTMLInputElement` 原生 value descriptor 与原型 setter 查找、事件捕获/冒泡顺序、`timers_and_microtask_fifo_order`、`fetch_custom_headers_307_both_hops`、`fetch_progressive_multi_chunk_reader_done` 等。

### 4.2 uv 式托管安装与纯 `std` 客户端跨进程端到端实测（Next.js 16.5.3 + React 19.3.1）

外部测试驱动 `p22_e2e`（仓库外独立 `[workspace]`，Cargo 依赖只有 `aiweb-core`，绝不链接 Boa）调用合并后的公开 `aiweb-core` API。Next.js 生产构建站点为 P21 同一基准：Turbopack（`site`）与 webpack（`site_webpack`），两者 `app/page.jsx` / `about/page.jsx` / `counter.jsx` / `field.jsx` 完全一致。测试服务由主会话在 `127.0.0.1:3123` 与 `127.0.0.1:3124` 启动，测完用 `TaskStop` 停止并核验端口关闭、无残留 `xt-js-runtime.exe`。

原始 JSON 归档于 `evidence/p22_js_runtime/`（`stage.json`、`drive.json`、`stream.json`、`l0.json`）。

| 场景 | 主会话实测关键数据（`passed=true`） | 原始文件 |
| --- | --- | --- |
| `stage`（uv 式 staging 安装/收据/发现） | `outcome=Installed`、`staged_ms=869`（含目录交换、SHA-256 计算与 `--runtime-info` probe）、`idempotent_already_present=true`（第二次安装返回 `AlreadyPresent`）、`receipt_sha256_and_size_verified=true`、`resolved_via_managed_root_discovery=true`（仅凭 `runtime_root` 解析到托管 exe）、`engine_version=0.22.0`、`protocol_version=1` | `stage.json` |
| `drive` 公共层（暖池与进程隔离） | `pool_prewarmed_count=1`、`pool_prewarm_ms=77`、`pool_acquire1_ms=0`（命中预热空闲实例）、`pool_acquire2_ms=79`、Turbopack 与 webpack 分别在**两个独立 worker PID** 内运行、`same_managed_binary_shared=true`、`client_links_boa=false` | `drive.json` |
| `drive` Turbopack（端口 3123） | 19/19 `checks` 全 true：`navigate_rpc_wall_ms=508`（客户端 `Instant` 墙钟 RPC 往返口径，含 SSR 抓取+脚本执行+hydrate），`effect_mark=effect-ran`、`ssr_text=SSR ready`；计数 `0→1→2`；受控输入 `input_value=rust-uv-next` 且 `echo_text=echo:rust-uv-next`；点击 `<Link>` 到 `/about`（`about_wall_ms=130`、`about_poll_ms=0`、`about_title=About Page`、`ssr_text=null` 已卸载、`spa_marker=xt-keep-marker-42` 保留），再 `<Link>` 回 `/`（`home_wall_ms=190`，`#count` 重新挂载，marker 保留）；`navigation_log` 仅 `replaceState:http://127.0.0.1:3123/`、`pushState:.../about`、`pushState:.../`，**无 `location.assign`**；`dyn_scripts_loaded=2`、`dyn_scripts_failed=0`、`console_error_count=0`、`uncaught_error_count=0`、`promise_rejection_count=0` | `drive.json` |
| `drive` webpack（端口 3124） | 19/19 `checks` 全 true：`navigate_rpc_wall_ms=494`、`count 0→1→2`、受控输入与 echo 一致、`about_wall_ms=126`、`about_poll_ms=0`、回 `/` `home_wall_ms=186`、`spa_marker` 全程保留；`navigation_log` 仅 `replaceState` + 两次 `pushState`（无 `location.assign`）；`dyn_scripts_loaded=1`、`dyn_scripts_failed=0`、三项错误计数全 `0` | `drive.json` |
| `stream`（渐进式流网络因果证明） | `chunk_count_delivered=3`、`chunk_sizes=[1041, 1041, 1043]`、`expected_total_bytes=3125`、`reassembled_bytes=3125`、`done_poll_elapsed_ms=107`；服务端先只发 chunk 1 并阻塞等待 JS `reader.read()` resolve 第 1 块后由 JS 发出独立 HTTP `GET /ack-chunk1`（`ack_received=1`、`server_saw_chunk1_acked_before_release=true`），服务端确认收到该网络 ack 后才放行 chunk 2/3——排除“客户端收满全量再假分块”假象；自定义请求头 `X-Stream-Test: stream-1` 到达服务端；8/8 `checks` 全 true | `stream.json` |
| `l0`（交付纯 `std` 内核无 JS 对照） | 对 3123 与 3124 直接用 `HttpFetcher` + `HtmlDocument`（无任何 JS）：HTTP 200，两者均解析出 **5 个**真实 `NodeKind::Comment` 节点、`html_contains_dollar_comment_anchor=true`、`text_content` 排除注释且含 `SSR ready`（body 分别 5,691 B / 5,189 B） | `l0.json` |

进程卫生：测试前与测试后 `p22_e2e proc-count` 均为 **0**；`TaskStop` 后 `netstat` 确认 `3123/3124` 无 LISTENING，`tasklist` 无 `xt-js-runtime.exe`（宿主其他无关 node 进程未触碰）。

## 5. 新守卫红绿变异证伪与官方门禁

- 子代理隔离工作树证据（已随代码归档于 `evidence/p22_mutations/`）：
  - `wp_p22_01.json`：6 项变异 red `rc=101` → 字节恢复后 green `rc=0`。
  - `wp_p22_02.json`：原 8 项记录中 `M1_header_value_crlf_control_guard`（`LNK1104` 链接器锁）与 `M2_forbidden_content_length_override`（`E0308` 数组长度声明破坏）属**假红**（基础设施错误，非 `test result: FAILED`），已在 `WP-FIX-04` 用真实守卫变异重做：M1 用 LF 归一化锚点关闭 header 控制字符拒绝并配 `rust-lld.exe` / 独立日志 / 超时 `taskkill /PID <pid> /T /F`；M2 用保持 `[&str; 12]` 长度的 `"content-length",` → `"x-allowed-content-length",` 替换。现 6 项原始有效 + 2 项重做共 **8/8 均为真实断言失败**（`test result: FAILED`、`red_rc=101`、`green_rc=0`、原始字节恢复且 SHA-256 一致），详见 `wp_p22_02.json` 新增 `anchor`/`mutation_old`/`mutation_new`/`note` 字段与 `evidence/execution_2027-01-01_p22_fix_04.md`。
  - `wp_p22_03.json`：7 项变异 red `rc=101` → green `rc=0`，恢复字节一致。
  - P22-05 契约守卫：3 项本地变异（`achieved=true`、`status` 改越权词、`scope` 改 `full_browser`）均 `rc=101` 红、字节恢复后 `rc=0` 绿。
- **主会话独立重放与新增变异证伪**（在 detached 隔离 worktree `F:/XINGTIAN_wt/p22-mut` 上逐项执行“记录原始字节与 SHA-256 → 写入 mutant → 跑目标测试期望 `rc=101` → `finally` 写回原始字节 → 跑目标测试期望 `rc=0` 且 SHA-256 完全一致”，绝不使用 `git checkout` 恢复）：

主会话独立执行 **16 项**新守卫变异，结果 **16/16 全部满足** `red rc=101`（测试断言证伪，非编译错误或进程异常）→ 原始字节恢复且 `sha256_restored=true` → `green rc=0`，结束时隔离 worktree `git status --porcelain` 为空（`worktree_clean_at_end=true`）。完整机器可读记录（含每次红绿输出尾部与耗时）见 `evidence/p22_mutations/main_session_replay.json`（脚本与 worktree 的 CRLF 检出用 LF 归一化匹配定位锚点，恢复时写回原始字节）：

| # | WP | 变异 ID / 守卫 | 目标文件 | red rc (s) | green rc (s) |
| --- | --- | --- | --- | --- | --- |
| 1 | `P22-01` | `P22-01-comment_parser_emits_comment_node` | `crates/aiweb-core/src/html.rs` | `101` (5.91s) | `0` (6.55s) |
| 2 | `P22-01` | `P22-01-element_text_content_excludes_comment_da` | `crates/aiweb-core/src/html.rs` | `101` (6.09s) | `0` (5.92s) |
| 3 | `P22-01` | `P22-01-append_cycle_rejected` | `crates/aiweb-core/src/dom_tree.rs` | `101` (9.16s) | `0` (6.25s) |
| 4 | `P22-01` | `P22-01-outer_html_escapes_text_entities` | `crates/aiweb-core/src/dom_tree.rs` | `101` (6.57s) | `0` (6.77s) |
| 5 | `P22-01` | `P22-01-fragment_children_moved_out_on_insert` | `crates/aiweb-core/src/dom_tree.rs` | `101` (7.45s) | `0` (8.73s) |
| 6 | `P22-01` | `P22-01-remove_child_clears_parent_pointer` | `crates/aiweb-core/src/dom_tree.rs` | `101` (5.93s) | `0` (6.14s) |
| 7 | `P22-03` | `P22-03-M01` | `crates/aiweb-core/src/js_runtime/framing.rs` | `101` (7.55s) | `0` (6.0s) |
| 8 | `P22-03` | `P22-03-M03` | `crates/aiweb-core/src/js_runtime/worker.rs` | `101` (13.45s) | `0` (14.68s) |
| 9 | `P22-03` | `P22-03-M05` | `crates/aiweb-core/src/js_runtime/worker.rs` | `101` (14.88s) | `0` (14.62s) |
| 10 | `P22-03` | `P22-03-M07` | `crates/aiweb-core/src/js_runtime/install.rs` | `101` (14.66s) | `0` (13.78s) |
| 11 | `P22-02` | `P22-02-MAIN-CRLF` | `crates/aiweb-core/src/http_stream.rs` | `101` (46.1s) | `0` (6.98s) |
| 12 | `P22-02` | `P22-02-MAIN-TECL` | `crates/aiweb-core/src/http_stream.rs` | `101` (6.15s) | `0` (6.52s) |
| 13 | `P22-04` | `P22-04-MAIN-HELLO-PROTO` | `runtimes/js-boa/src/rpc.rs` | `101` (14.97s) | `0` (8.58s) |
| 14 | `P22-04` | `P22-04-MAIN-NODE-TYPE-8` | `runtimes/js-boa/src/dom_node.rs` | `101` (77.8s) | `0` (41.66s) |
| 15 | `P22-04` | `P22-04-MAIN-HELLO-ENGINE` | `runtimes/js-boa/src/rpc.rs` | `101` (8.75s) | `0` (8.66s) |
| 16 | `P22-05` | `P22-05-MAIN-GATE-TRUE` | `tests/results/wbs_phase22_index.json` | `101` (7.56s) | `0` (0.3s) |


- 官方红绿门禁：`MUTATIONS` 保持 **98 项**未增删改，`preflight_mutations` 在合并后 `dev` 上实测返回 `errors: []`。完整官方 98 项 `--shards 4` 红绿门禁由远端 GitHub Actions `red-green-mutation` job 在本次推送的干净提交上执行（Linux 隔离 worktree + 独立 target），远端 `red_green_matrix.json` 将与上一轮 CI（run `53121669573`）产物比对核验门禁零漂移。**时点诚实说明**：本报告随代码提交后才触发远端 CI，因此本文件不预写任何尚未发生的 CI run ID、job 结论或远端矩阵哈希；远端 CI 运行号、两 job 状态与远端矩阵比对结果由主会话在推送完成后用 `gh` 实测核验，并如实写入本轮最终交付汇报与项目工作日志。
- **ADV-03 / ADV-13 门禁覆盖边界**：官方 98 项 `run_red_green_gate.py` 的 `MUTATIONS` 覆盖 P1..P14 对抗修复，**不覆盖 P22 的原生 DOM/HTTP/JSON/JS 运行时/Boa 守卫**，且该文件为红线文件不得改动。P22 守卫由独立门禁 `tests/scripts/run_p22_guard_gate.py` 覆盖：声明 16 项变异，横跨 `dom_tree.rs`、`html.rs`、`http_stream.rs`、`http_client.rs`、`json.rs`、`js_runtime/*` 与 `runtimes/js-boa/src/*`，要求严格红绿判定（`red_rc=101` 且 `test result: FAILED` 且无编译/链接错误；`green_rc=0` 且 `passed > 0`）、`finally` 字节级恢复并校验 SHA-256、锚点唯一性与 cargo 目标存在性预检；`--preflight` 返回 `errors: []`，实测明细见 `tests/results/p22_guard_matrix.json` 与 `evidence/execution_2027-01-01_p22_fix_04.md`。

## 6. 质量门汇总（最终交付 HEAD 实测）

最终交付代码与文档同步树（提交前已在合并 HEAD `2c1a3a2` 之上仅叠加文档/README/WBS 状态同步与实测证据）主会话实跑：

- `bash tests/scripts/run_all.sh`：**rc=0**（墙钟 **67.6s**，隔离 `CARGO_TARGET_DIR=F:/XINGTIAN/target`、`rust-lld` 链接器、`TEMP`/`TMP` 指向 F 盘）。脚本内部依次完成：
  - `cargo fmt --all`（执行后 `git status` 无任何意外 `.rs` 格式改动）；
  - `cargo test --workspace --all-targets -- --nocapture`：rc=0，**109 个 `test result` 结果行，合计 1412 passed / 0 failed / 2 ignored**；
  - `cargo clippy --workspace --all-targets -- -D warnings`：rc=0（0 警告）；
  - **27/27** 离线校验器全部 `OK`（traceability、主 WBS、P1..P11/P13/P14 WBS、SEC v1.1..v1.11、supply_chain 含 SBOM `[]` 与 LICENSE 差异已记录待 owner 签署、27 项清单与 `run_all.sh` 行数均不变）；Chromium oracle 按默认跳过（非原生兼容证据）。
- `release_gate.py`：`rc=4`（BLOCKED，未通过）；`probe_release_readiness.py`：`rc=4`（BLOCKED）。
- 官方 98 项 `preflight_mutations`：`errors: []`；`tests/results/test_registry.json` 中 `test_cases` 共 **56** 项，全部状态为 `未执行`；`tests/results/verified_execution.json` 不存在；`G-P22-1`..`G-P22-4` 与母 WBS `AC-00`..`AC-04` 均保持 `achieved=false` 且 `evidence_file=null`。
- `MANIFEST.sha256`：由主会话在本文档提交之后按固定 42 条路径与顺序用 `git show HEAD:<path>` 原始 blob 字节重算，并以独立提交 `chore(manifest): ...` 提交（保持纯 LF 与两空格分隔格式），提交后另核 42/42 匹配。

## 7. 治理红线与已知能力边界（全部未放宽）

1. **交付纯 `std` 与供应链**：5 个交付 crate 保持纯 `std`、根 `Cargo.lock` 恰 5 包零 `source =`、`SBOM.json` `third_party_crates=[]`。`runtimes/js-boa` 的 137 包独立 lockfile（含 Boa 生态 135 个第三方源 crate）**严格隔离**于交付 workspace 与 SBOM 之外，仅作为本地按需构建的外部托管运行时二进制源码；其第三方许可证合规与分发条款如需对外发布该运行时二进制，须另经人类法务/供应链评审（本轮只本地构建自测，不发布二进制 Release）。
2. **网络边界**：`EgressPolicy::LoopbackOnly` 默认公网关闭（公网保持关闭）；无 HTTPS/TLS，`https://` 在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝且不降级；`cookie`/`accept-encoding`/`host` 等 12 个禁止请求头不可由页面 JS 任意走私（runtime 跳过或拒绝由 `http_stream.rs` 守卫）；非 `identity` Content-Encoding、非 `chunked` TE、TE+CL/多 CL 均拒绝。`HttpBodyStream` 与 `timeout_ms` 为含流读取全程的总预算。
3. **非 OS 安全沙箱与信任边界**：`xt-js-runtime` 是 OS 子进程隔离而**非 OS 安全沙箱**（无 seccomp/cgroup/Job Object 权限收缩），以宿主当前用户权限运行，不能据此执行不可信 JS。`runtime-receipt.json` 的 SHA-256 是本地完整性核对而非数字签名或 PKI 信任根；IPC 只走父子 stdin/stdout，不监听任何 TCP 端口。
4. **DOM/Web 平台子集边界（来自 `runtimes/js-boa/README.md` 与实测）**：无样式/布局计算，`getBoundingClientRect()`/`getClientRects()`/`clientWidth`/`clientHeight` 返回固定零尺寸桩；`MutationObserver`/`IntersectionObserver`/`ResizeObserver` 为惰性桩（不回调）；`Response.clone()` 未独立 tee body；`customElements`/`getComputedStyle`/`matchMedia` 为最小桩；`Event`/DOM 仅覆盖夹具与自检所需 WebIDL 子集；微任务单次泵预算上限 50,000 防失控死循环。因此**不宣称** Next.js 完整兼容、Chromium 兼容或通用浏览器能力（L1 在 P21 也仅针对该夹具）。R3（Chromium CDP）仅作离线参考对照，不做自动 fallback。
5. **未出关与人类保留事项**：`G-P22-1`..`G-P22-4` 与母 WBS `AC-00`..`AC-04` 全部 `achieved=false`、`evidence_file=null`；`test_registry.json` **56 项**仍为 `未执行`；`verified_execution.json` 不存在；`release_gate.py` 与 `probe_release_readiness.py` 保持 **rc=4（BLOCKED）**；`SEC v1.0..v1.11` 不改；`run_all.sh`/`run_all.ps1` 保持 27 个离线校验器；`test_registry.json`、`run_all.*` 与门禁脚本零改动；会话与事件驻留内存非持久审计证据。以下事项**只能由人类本人完成**，代理未代做：
   - 签署 `LICENSE_DECISION_MEMO.md` 后决定 `LICENSE`（MIT）与 `Cargo.toml`（`MIT OR Apache-2.0`）不一致的处理；
   - 签署 `ADR-JS-001`（以及上游 ADR/DEC）或将相关 `DRAFT_PENDING_SIGNATURE` 文档转为正式生效；
   - 评审是否满足任何阶段门槛或安全验收、是否允许对外分发含第三方 crate 的 `xt-js-runtime` 二进制。
