---
document_id: EVIDENCE-P22-FIX-ROUND-2027-01-02
title: Phase 22 对抗式审核缺陷修复与独立守卫门禁收口
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
evidence_scope: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
date: 2027-01-02
baseline_commit: 2a7b52bd34ac7318779aacf3f362c52397db3aa6
baseline_branch: dev
---

# Phase 22 对抗式审核缺陷修复与独立守卫门禁收口

> 证据口径：`POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`。本轮只修复 `evidence/execution_2027-01-01_adversarial_review.md` 中已实证的实现与证据链缺陷，不代签任何 ADR/DEC、不置位 `G-*`/`AC-*`、不修改官方 98 项变异脚本与其余治理红线文件、不宣称浏览器兼容认证或安全沙箱达成。

## 1. 处置总表（对照 ADV-01..15）

| 审核项 | 级别 | 处置 | 证据 |
| --- | --- | --- | --- |
| ADV-01 `--serve` 退出 `0xC0000005` | BLOCKER | **已修复**：`rpc.rs` 所有退出路径统一 `host::clear_context_locals(); rt.ctx.take(); drop(rt)` 后正常返回；`worker.rs` `shutdown()` 返回 `Result` 判非零退出为错误 | `evidence/p22_fix_mutations/wp_fix_01.json`；本文件 §3.3 |
| ADV-02 `wp_p22_02.json` 两项假红 | HIGH | **已修复**：M1（`if false && value.chars().any(...)`）与 M2（等长 `"content-length",`→`"x-allowed-content-length",`）重做为真实 `test result: FAILED`，现 8/8 全真 | `evidence/p22_mutations/wp_p22_02.json`；`evidence/execution_2027-01-01_p22_fix_04.md` |
| ADV-03 官方门禁零覆盖 P22 | HIGH | **已补强（未改官方脚本）**：新增独立 `tests/scripts/run_p22_guard_gate.py` 16 项守卫变异 `P22G-01..16`，严格红绿判定（rc=101 + `test result: FAILED`，禁编译错误）、超时进程树清理、字节恢复 SHA-256 | `tests/results/p22_guard_matrix.{json,md}`；本文件 §3.5 |
| ADV-04 overwrite 安装失败无回滚 | HIGH | **已修复**：`install.rs` 仅在 `verify_managed_installation` 与 post-install probe 全通过后删除 `backup_dir`，失败 `rename(backup_dir, target_dir)` 回滚 | `evidence/execution_2027-01-01_p22_fix_02.md` |
| ADV-05 缓冲/流式 TE 与 trailer 分歧 | HIGH | **已修复**：`http_client.rs` 严格单 token `chunked` + trailer 控制字符校验，与 `http_stream.rs` 行为一致；官方 #63 锚点 `http_client.rs:747` 字节未变 | `evidence/execution_2027-01-01_p22_fix_02.md` |
| ADV-06 chunk-size 预分配 overflow | MEDIUM | **已修复**：`ChunkStage::Size` 立即校验 `size <= max_body_bytes - decoded_bytes`，`want` clamp 到剩余预算；`read_chunk(usize::MAX)` 面对 `ffffffffffffffff` 返回 `Err(body_too_large)` | `evidence/execution_2027-01-01_p22_fix_02.md` |
| ADV-07 >32MiB 响应静默杀进程 | MEDIUM | **已修复**：回 `js_frame_too_large` 错误帧且 worker 存活 | `runtimes/js-boa/tests/adversarial_ipc_tests.rs` |
| ADV-08 `serve_args` 参数注入 | MEDIUM | **已修复**：`worker.rs` 白名单仅允许 `--serve`，其余返回 `js_runtime_invalid_serve_args` 且不派生 | `runtimes/js-boa/tests/adversarial_ipc_tests.rs` |
| ADV-09 注释闭合与序列化 breakout | MEDIUM | **已修复**：`html.rs` WHATWG 注释闭合（`<!-->`/`<!--->`/`-->`/`--!>`/未闭合）；`dom_tree.rs` 双层防御（`create_comment`/`set_character_data` 拒绝非法注释数据 + `push_safe_comment` 序列化兜底）；`live_values` 子树 detach 有界清理 | `evidence/execution_2027-01-01_p22_fix_03.md` |
| ADV-10 README 第 7 节数字陈旧 | MEDIUM | **已修复**：同步生产端口 `3123/3124` 与耗时 `508/130/190`、`494/126/186`，并注明清单字节/SHA-256 为 LF 规范化 git blob 口径；同时同步修复后清单 379 行/17,761 B | `runtimes/js-boa/README.md` |
| ADV-11 证据报告 18/18 | MEDIUM | **已修复**：改为 19/19 | `evidence/execution_2027-01-01_p22_rust_native_uv_runtime.md:87-88` |
| ADV-12 配额/时间/帧 id/streams 语义 | MEDIUM | **已修复**：时间参数 clamp 60s、定时器与监听器 10,000 配额、严格 u64 id 与对象根校验、`reader.closed`/`pipeTo`/`tee` 补齐 | `runtimes/js-boa/tests/adversarial_ipc_tests.rs` |
| ADV-13 门禁超时与空跑判定 | MEDIUM | **已在新独立门禁修复（官方脚本按红线不动）**：`run_p22_guard_gate.py` 带 timeout + `taskkill /PID /T /F` + `passed > 0` + 锚点存在性预检 | `tests/scripts/run_p22_guard_gate.py` |
| ADV-14 ADR 计数规避与 DEC-02/03 张力 | MEDIUM | **保持红线、显式披露**：不移动/不代签 ADR-JS-001（仍 `DRAFT_PENDING_SIGNATURE`），`probe_release_readiness.py` 仍报 20 项正式未签（实际未签决策文档 22 份）与 DEC-02/03 未冻结；属人类治理裁决事项 | `evidence/execution_2027-01-01_adversarial_review.md` §2 |
| ADV-15 `--self-test` 时序抖动 | LOW | **已加固**：确定性等待 + 有限重试；主会话净环境连跑 5 次均 28/28 rc=0 | 本文件 §3.2 |

## 2. 合并记录（逐个 REBASE_RC 判定、`--no-ff` 回 dev）

| 工作包 | 分支 | 分支提交 | `REBASE_RC` | 合并提交 |
| --- | --- | --- | --- | --- |
| WP-FIX-04 | `wp-fix-04-gate` | `eb33301` | 0 | 见 `git log --merges -4` |
| WP-FIX-02 | `wp-fix-02-http` | `5c14981` | 0 | 同上 |
| WP-FIX-03 | `wp-fix-03-html` | `acac887` | 0 | 同上 |
| WP-FIX-01 | `wp-fix-01-ipc` | `70350c1` | 0 | 同上 |

四路零冲突；四条特性分支保留，四个临时 worktree 已清理；主工作区独立复跑验证，不采信子代理自报。

## 3. 主会话独立验证结果

### 3.1 根 workspace
- `cargo fmt --all -- --check`：rc=0
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：rc=0
- `cargo test --workspace --all-targets --offline`：rc=0，**109 套件 / 1419 passed / 0 failed / 2 ignored**（基线 1412 + 7 项新守卫）
- `bash tests/scripts/run_all.sh`：跑至末尾，27/27 离线校验器 OK，无 `|| true` 放宽
- 官方 `run_red_green_gate.py`：`MUTATIONS=98` 未改，`preflight_mutations(Path('.'), MUTATIONS) == []`

### 3.2 独立外部运行时（`runtimes/js-boa`）
- `cargo fmt --all -- --check`、`cargo clippy --release --offline --all-targets -- -D warnings`、`cargo build --release --offline --locked`：全 rc=0
- `cargo test --release --offline --locked`：**6/6 集成测试文件、12 项测试全过**（含 `adversarial_ipc_tests.rs` 7/7）
- `xt-js-runtime.exe --self-test <out>` 净环境连跑 5 次：**5/5 均 `rc=0`、28/28 checks true、failures=[]**
- 新 LF 规范化清单：`bootstrap.js` 126 行 / 7,118 B（`05452d81…`），`streams.js` 253 行 / 10,643 B（`cc92a2c9…`），合计 **379 行 / 17,761 B**，combined SHA-256 `8cd918046d84f77d231b343b6c9f8be225ba6fde985c3cc230bcd4d376fd259d`；较 P21 L1 `prelude.js` 1,587 行 / 81,803 B 减少 **76.12% 行数 / 78.29% 字节**

### 3.3 BLOCKER 复现对照（净环境长度前缀 JSON 帧，主会话亲手执行）
| 输入帧序列 | 修复前（2a7b52b） | 修复后（本轮 HEAD） |
| --- | --- | --- |
| `hello + shutdown` | `rc=0` | `rc=0`, stdout 331 B |
| `hello + init_page(about:blank) + shutdown` | `rc=3221225477 (0xC0000005)` | `rc=0`, stdout 394 B |
| `hello + init_page(about:blank) + EOF` | `rc=3221225477 (0xC0000005)` | `rc=0`, stdout 351 B |

### 3.4 子代理新守卫变异证伪归档
- `evidence/p22_fix_mutations/wp_fix_01.json`：6/6（严格 red=101 + `test result: FAILED`、原始字节恢复且 SHA-256 一致、green=0）
- `evidence/p22_fix_mutations/wp_fix_02.json`：5/5（同上）
- `evidence/p22_fix_mutations/wp_fix_03.json`：6/6（同上）
- `evidence/p22_mutations/wp_p22_02.json`：8/8（含重做 M1/M2，无 LNK1104/E0308 假红）

### 3.5 合并后主会话独立重放独立 P22 守卫门禁
`python tests/scripts/run_p22_guard_gate.py --preflight` → `declared_count=16, errors=[]`。
`python tests/scripts/run_p22_guard_gate.py --all` → **16/16 OK**（`P22G-01..16`，每项 `red=101` 含 `test result: FAILED`、`green=0`、`passed=1`、`sha_restored=True`），归档 `tests/results/p22_guard_matrix.json` / `.md`。工作树恢复零脏文件。

## 4. 治理红线保持

未修改根/成员 `Cargo.toml` 与 `Cargo.lock`、`LICENSE`、`docs/supply_chain/SBOM.json`、`tests/results/test_registry.json`（56 项仍「未执行」）、`run_all.sh`/`run_all.ps1`（27 校验器同序）、`release_gate.py`/`probe_release_readiness.py`（均 `rc=4`）、`run_red_green_gate.py`（98 项 `MUTATIONS`）、SEC v1.0..v1.11、`MANIFEST.sha256` 的 42 条固定路径与顺序；未代签任何 ADR/DEC；`G-P22-1..4` 与母 `AC-*` 仍 `achieved=false`/`evidence_file=null`；`tests/results/verified_execution.json` 不存在；`main` 与 `v0.14.0` 未动。

## 5. 关于「对标主流浏览器水准」的诚实边界

**已实质达成（本轮与 P22 累计）**：纯 `std` 交付核心零第三方、Rust 原生 DOM/注释/fragment/属性/事件/live 表单值（975+ 行 `dom_tree.rs`）、严格 HTTP/1.1 分帧与渐进流、uv 风格纯 `std` 托管外部运行时管理器（SHA-256 收据、原子 staging、净环境、32 MiB 帧协议、暖池）、独立 Boa 0.22 外部运行时以 Rust 原生宿主绑定驱动真实 Next.js 16.5.3 + React 19.3.1 生产夹具（SSR、hydration、计数、受控输入、RSC SPA 往返、渐进流因果证明），以及对抗审核发现的全部已实证缺陷修复 + 16 项独立红绿守卫门禁。这使**受控回环夹具下的正确性、健壮性与规范子集符合度**显著提升。

**仍不能宣称达成（需人类裁决与外部条件）**：Chrome/Firefox 级完整 Web 标准与渲染引擎兼容、真实公网站点矩阵与 Web Platform Tests 通过率、OS 级安全沙箱与站点隔离、`verified_execution.json` 与 56 项群组执行、CEF/V8 类生产级 JS 引擎性能。上游 `DEC-02/03` 未冻结，探针仍明示「real DOM/JS/layout implementation prohibited」且 `rc=4`；`ADR-JS-001` 仍为未签署草案。代理不擅自解冻、不代签、不置位门槛，以上需人类评审决定路线与验收口径。

## 6. 远端 CI 核验

仅推送 `origin/dev`（`2a7b52b..a70fae8`）；`main` 仍 `b087c5e`，`v0.14.0` 仍 `111458ff`，未新建 tag/Release。远端 CI run `53321232218`（commit `a70fae8`）两个 job `offline-rust-tests` 与 `red-green-mutation` 均 `success`；下载 `red_green_matrix.json` 为 98/98 PASS，SHA-256 `c2daa2765a869c9c154ee48e9541e4869c671799f47f4559bb5d35c88d1efbb9`，与上一轮 `53136605002` 原始字节完全一致，官方门禁零漂移。注意 CI 只跑根 workspace 与官方 98 项，不构建 `runtimes/js-boa`、也不运行独立 `run_p22_guard_gate.py`；P22 守卫与 Boa 运行时的覆盖证据以本文件 §3.2–§3.5 的本地主会话独立实测为准。
