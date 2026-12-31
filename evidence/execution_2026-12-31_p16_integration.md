---
title: P16 架构审计与高性能无头核心重构集成证据
date: 2026-12-31
status: evidence_only
related_wbs: AIPWE-WBS-P16-001 v1.0
related_audit: AIPWE-ARCH-P16-001 v1.0
---

# P16 架构审计与高性能无头核心重构集成证据

> 边界声明：本证据仅覆盖纯 Rust `std` 自研 HTML/CSS 子集内核的进程内并发调度、静态 trait 插件注册、模块解环、测试源码去重与本地回环 HTTP 传输重构。不声称 Chromium/WebKit/Gecko 兼容、动态第三方二进制插件 ABI 加载或跨机器微服务集群；不开放公网、不支持 HTTPS/TLS/JS/WebSocket，内存态数据 `NOT durable audit evidence`，无 OS 沙箱，非安全验收。`G-P16-1..4` 全部 `achieved=false, evidence_file=null`。

## 1. 并行分支与合并方式

全部采用子代理 + 独立 git worktree + 独立 `CARGO_TARGET_DIR` 开发，子代理先完成自测与局部变异证伪，主会话逐个 `git rebase dev`（显式判断 `REBASE_RC`，未用裸 `&&` 链跨失败 merge）后 `git merge --no-ff` 合回 `dev`，正式 `wp-*` 分支保留：

| 分支 / 提交 | 内容 | 合并方式与证据 |
| --- | --- | --- |
| `wp-p15-headless-api` / `wp-p15-mcp-server` / `wp-p15-webdriver-docs` | P15 池 API、MCP、WebDriver 子集（P15 内已合入） | D1 `cd3b219`、D2 `0ebb82a`、D3 `abf1496`；跨层集成 `ca7f5c5`（CI run `52885014722` success） |
| `wp-p16-bench-harness` → `dev` | P16 可复现基准工具 `examples/p16_bench.rs` | rebase `REBASE_RC=0`，`--no-ff` 合并 `c0c4ec6` |
| 主会话审计基线 `f2a8f83`、`9f6b432` | P16 审计报告、Phase16 WBS/索引/契约测试、`p16_bench_before.json` 与基准格式化 | 主会话直接提交并实测契约测试通过 |
| `wp-p16-lib-unify` → `dev` | P16-03 library 8 模块导出、69 处 `#[path]` 去重、`session.rs` 2 行测试可见性 | worktree 提交 `b6d3715` → rebase 后 `e7a0df2`（`REBASE_RC=0`）→ `--no-ff` 合并 `cccd7e7` |
| `wp-p16-http-keepalive` → `dev` | P16-02 HTTP/1.1 keep-alive 与精确 `BufRead` 分帧 | rebase（`REBASE_RC=0`）→ `--no-ff` 合并 `88caa89`（rebased 提交 `faff4ef`） |
| `wp-p16-mcp-dag` → `dev` | P16-04 `mcp_catalog.rs` 下沉解 `mcp_protocol ↔ mcp_tools` 环 | 提交 `9c82a9c` → `REBASE_RC=0` → `--no-ff` 合并 `0edc364` |
| `wp-p16-parallel-core` → `dev` | P16-01 `PageFetcher: Send`、Cookie `Mutex`、`plugin.rs`、`HeadlessPool` 按会话并行与 `PoolOperationPlugin` 注册表拆分 | 子代理提交 `c054de8` → rebase `REBASE_RC=0`（`c31233f`）→ `--no-ff` 合并 `f14329c` |
| 主会话整理提交 `ea1c413` | `headless_pool` 细分子模块 DAG 收尾（`value_util.rs` 叶子、trait 与句柄同置、`registry` 组合根） | 直接基于已合并 `dev` 验证 fmt/clippy/池与 P15 全测试后提交；最终代码测试 HEAD 即 `ea1c413` |

- `Cargo.toml`、各包 `Cargo.toml`、`Cargo.lock`（5 包、0 `source =`）与 `LICENSE` 全程未改（主会话已用 `git diff` 验证）。
- `tests/scripts/run_red_green_gate.py` 保持 98 项计划不变；`preflight_mutations` 全量预检 0 错误（42 个目标文件 `fixed` 片段 LF 规范化后 `count == 1`）。
- `run_all.sh`/`run_all.ps1` 27 条 `validate_*.py` 执行行未改；未新增 SEC v1.12，未改 SEC v1.0..v1.11 任一文件。

## 2. 关键架构与性能改动摘要

1. **P16-01 内核 Send 化 + 按会话并发池 + 静态插件注册表**（详见 `evidence/execution_2026-12-31_p16_parallel_core.md`）：
   - `HttpFetcher` Cookie 罐 `RefCell`→`Mutex`（全部锁操作中毒恢复），`PageFetcher: Send`（`browser.rs` 零改动，`BrowserSession: Send`）。
   - `crates/aiweb-core/src/plugin.rs` 通用 `PluginRegistry<T>`（`Send + Sync` 适配器句柄、原子重复 ID 拒绝、确定性顺序、能力检索）。
   - `HeadlessPool` 去掉单全局 worker actor 与每命令 channel 往返，改为 `Arc` 共享池内 `Mutex` 目录（短持锁）+ 每会话独立 `Mutex`；零常驻后台 worker 线程，跨会话真并行、同会话顺序与状态机语义不变；持锁铁律（不持目录锁做 IO/睡眠/取会话锁，不同时持两个会话锁，`batch` 按步放锁再执行下一步防自死锁）；外层 `catch_unwind` 兜底 `internal_engine_panic`(500)。2791 行单文件拆为 `headless_pool/` 13 个子模块 + `PoolOperationPlugin` 操作插件注册表。修复 `op_wait` 指定非活跃 `tab_id` 时返回活跃标签 URL/title 的错配问题（条件判断与报告同一张标签）。
2. **P16-02 本地 HTTP/1.1 keep-alive 与精确零丢失分帧**（详见 `evidence/execution_2026-12-31_p16_http_keepalive.md`）：基于 `BufRead` 精确消费头部与 Content-Length body（原函数签名保留、防请求走私规则同一实现共享）；`aiweb-browserd` HTTP/1.1 默认 keep-alive（`Connection: close`、HTTP/1.0 未显式 keep-alive、帧解析错误或有界上限时关闭连接，带空闲超时）；`aiweb-mcp --http` 支持显式 `Connection: keep-alive` 复用并保持默认关闭兼容旧客户端。上游 `HttpFetcher` 仍为 `Connection: close`（已在审计中明示）。
3. **P16-03 library 统一与去 `#[path]`**（详见 `evidence/execution_2026-12-31_p16_lib_unify.md`）：`lib.rs` 导出 8 个既有模块，15 个测试文件 69 处 `#[path]` 全部替换为 `use aiweb_console::...`；主会话核对每个测试文件 `#[test]` 函数集合前后逐一相等；`main.rs` `mod` 树保留以兼容门禁 #55/#59/#60 `--bin` 精确路径。
4. **P16-04 MCP 解环**：新增叶子静态目录模块 `apps/aiweb-console/src/mcp_catalog.rs`（738 行），`mcp_protocol` 非测试代码不再引用 `mcp_tools`，`mcp_tools` 通过 `pub use` 保留原公开导入路径；`mcp_tools.rs` 由 1248 行降至 528 行，28 个工具固定顺序与协议契约不变。

## 3. 子代理局部变异证伪汇总（非官方 98 门禁，独立记录）

#### 官方全量门禁（本轮主会话全新实跑，非沿用旧 JSON）

- `run_red_green_gate.py` 在其管理的隔离 worktree（同步到代码 HEAD `ea1c413`、使用 `.mutation_target`）端到端执行：
  - 执行前 `preflight_mutations` 全量检查 **0 错误**（98 个 `fixed` 片段在 42 个目标文件中 LF 规范化后均 `count==1`）。
  - 98 项全部 `passed=true`，`all_passed=true`；主会话额外断言 **98/98** 同时满足 `red_mutant_rc == 101`、`red_classification == "test_failed"`、`green_baseline_rc == 0`、`green_restored_rc == 0`（严格证伪红→绿，无编译错误/基础设施错误冒充红）。
  - 矩阵文件 `tests/results/red_green_matrix.json` 的 `note` 明确为 `generated end-to-end by run_red_green_gate.py over 98 mutations in isolated worktree at current HEAD ... no manual JSON edits`。

#### 各子分支局部变异与守卫证伪汇总

1. **P16-01（5 项局部变异，全部红 `rc=101`（断言/panic 测试失败非编译错）→ 原字节 SHA-256 恢复一致 → 绿 `rc=0`；详见 `evidence/execution_2026-12-31_p16_parallel_core.md`）**：
   - `session_cap`：禁用 `MAX_SESSIONS` 检查 → `concurrent_session_create_duplicate_and_capacity_storms` 红（`left: 128, right: 64`）→ 绿。
   - `poison_recovery`：会话锁中毒恢复由 `into_inner()` 改为 `.unwrap()` → `poisoned_session_and_directory_mutexes_recover` 红 → 绿。
   - `batch_nesting`：禁用 `batch` 嵌套拒绝 → `handoff_epoch_fencing_under_concurrency_and_batch_non_nesting` 红（`.unwrap_err()` 处 panic）→ 绿。
   - `wait_tab_select`：`op_wait` 强制返回 active tab → `wait_on_explicit_non_active_tab_reports_that_tabs_url_and_title` 红（`/tab_two` vs `/tab_one`）→ 绿。
   - `plugin_dup_check`：禁用 `plugin.rs` 重复 id 拒绝 → `register_lookup_and_duplicate_atomicity` 红 → 绿。
2. **P16-02（4 项局部变异 M1..M4，均 `compile_failed=False`、红 `rc=101` → SHA-256 恢复一致 → 绿 `rc=0`；详见 `evidence/execution_2026-12-31_p16_http_keepalive.md` §5）**：
  - ### M1 — `Connection: close` 被忽略
  - ### M2 — `BufRead` 过量消费并丢弃后续流水线字节（模拟原始丢字节 bug）
  - ### M3 — 分帧错误后不发送 `Connection: close`
  - ### M4 — MCP keep-alive 忽略 opt-in（即使客户端请求 keep-alive 也总是 close）
3. **P16-03（`#[path]` 去重与 library 迁移）**：69 处 `#[path]` 移除前后 15 个文件顶层 `#[test]` 函数集合逐一相等；门禁全部非 bin 目标与 3 个 `--bin` 目标（#55/#59/#60）抽检验证 `--exact` 均为 `1 passed`（非 `0 passed` 空转）；主会话另在合并后用脚本核对基线 69 个集成测试文件 `#[test]` 函数集合零丢失。P16-03 未改动官方 98 门禁守卫断言语义，官方门禁已在包含全部 P16 改动的最终代码 HEAD 上统一实跑 98/98 覆盖。
4. **P16-04（MCP 解环）**：仅搬移纯静态目录数据（常量/schema/工具与资源/提示目录）到 `mcp_catalog.rs` 并保留 `pub use` 原路径，主会话修回一条孤立 doc 注释后 clippy/fmt/测试全绿，公开工具目录与 28 工具顺序由 `p15_mcp_tests`、`p15_cross_integration_tests` 全绿验证。

## 4. 主会话最终代码 HEAD `ea1c4133c470daa4c9fa07fa23106d248e77d76d` 独立复跑

- 测试环境：Windows 11 x64，Rust/cargo 1.100.0（本机；Rust 1.101 clippy 的 `bool_assert_comparison` 已在代码风格中规避），独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-final-verify`。
- `cargo fmt --all -- --check`：`rc=0`。
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：`rc=0`。
- `cargo test --workspace --all-targets --offline`：`rc=0`，80 个测试目标结果行（76 非空套件）合计 **`1566 passed / 0 failed / 2 ignored`**。
  - 基线（P15 合并 `ca7f5c5`）为 2180 passed / 0 failed / 2 ignored（75 个结果行、71 非空套件）。差值 `-614` 由新增 P16 测试与去重消除的重复模块单测执行次数共同构成；`#[test]` 函数本体在集成测试文件中零删除。
| 包 | 基线 `ca7f5c5` passed | 最终 HEAD passed | 当前结果行 / 当前 ignored | 精确差值原因 |
| --- | ---: | ---: | ---: | --- |
| `aiweb-console` | 976 | 352 | 28 / 0 | **−624** = `−647`（去 69 处 `#[path]` 消除 723 次重复模块单测副本 + 净增 76 次 lib 单测）`+1`（`poisoned_session_and_directory_mutexes_recover`）`+7`（HTTP keep-alive）`+11`（并发池）`+4`（P16 契约） |
| `aiweb-core` | 564 | 574 | 37 / 2 | **+10** = `plugin.rs` 5 个单测 + `p16_plugin_tests.rs` 5 个集成测试（src 单测 277→282、0 丢失） |
| `aiweb-ego` | 535 | 535 | 11 / 0 | **0**（包源码未改） |
| `aiweb-headed` | 105 | 105 | 3 / 0 | **0**（包源码未改） |
| `aiwebctl` | 0 | 0 | 1 / 0 | **0**（包源码未改） |
| **合计** | **2180** | **1566** | **80 行（76 个非空套件，按 passed+failed+ignored>0 计）/ 2** | **−614** = `+10 − 624`；基线目标结果行 75 → 80（新增 3 个 console 集成测试文件 + 1 个 benchmark example 单测目标行 + 1 个 core 插件集成测试文件） |

> 补充说明：`test_cases` 56 项保持 `status="未执行"`。主会话首次用 Python `subprocess` 直接以裸 `"bash"` 调 `run_all.sh` 时，Windows `CreateProcess` 命中 `C://Windows//System32//bash.exe`（WSL 启动器，本机无可用 WSL 发行版，0.1s 报 `rc=1`），未进入任何项目命令；随即改用 Git Bash 执行同一命令 `bash tests/scripts/run_all.sh`（同一隔离 `CARGO_TARGET_DIR`），实测 **`rc=0`**（含内部 `cargo fmt --all`、`cargo test`、`cargo clippy -D warnings` 与全部 27 校验器），执行后 `git diff` 确认 0 个源码文件变动。
- `bash tests/scripts/run_all.sh`：`rc=0`；27/27 校验器 `rc=0`（主会话另单独复跑 27 个 `validate_*.py` 与 v1.9/v1.10/v1.11 `--require-guards` 全 0）。
- 官方 `run_red_green_gate.py` 全新 98 项端到端实跑：`rc=0`，`98/98` PASS，`tests/results/red_green_matrix.json` 已更新为本次全新实测记录（每条红 `rc=101 test_failed`、绿 `rc=0 ok`）。
- `release_gate.py`：`rc=4`（`BLOCKED`）；56 项仍 `未执行`；`verified_execution.json` 不存在；G-P15/G-P16 门槛全 `achieved=false, evidence_file=null`。

## 5. 基准对比与文件/模块解环实测

同一 `examples/p16_bench.rs`（重构前后程序逻辑不变，仅做过 `cargo fmt` 排版）在主会话隔离 target 下测量。`evidence/p16_bench_after.json` 保存 3 次独立运行中按 `parallel_speedup_vs_seq` 排序取**中位数的那一次**完整原始 JSON（第 2 次运行：加速比 3.3x）。3 次运行的关键区间如下，证明改善稳定而非单次偶然：

| 指标 | 重构前单次基线 | 重构后 3 次区间 | 中位次（写入 `p16_bench_after.json`） |
| --- | ---: | ---: | ---: |
| 并行加速比（4 会话并发 vs 顺序 32 次） | 0.7x | 3.0x – 3.6x | **3.3x**（顺序 133.5 ms → 并发 40.3 ms） |
| 慢抓取 600ms 期间快会话导航 (ms) | 526.1 | 3.5 – 3.9 | **3.9**（慢任务在快导航完成时仍在跑：true） |
| 1200ms `wait` 期间无关会话 `session_info` (ms) | 1140.6 | 0.1 – 0.1 | **0.1**（快操作完成时 `wait` 仍在跑：true） |
| 1000 次轻量 `session_info` (µs) | 47065 | 7129 – 7899 | **7306**（约 7.3 ms，降幅 ~84.5%，无 mpsc 往返/线程切换） |
| HTTP keep-alive 100 请求 (ms / TCP 连接数 / 失败数) | 40.7 / 50 / 50 | 4.9–6.8 / 1 / 0 | **4.9 / 1 / 0** |

> 读数细节（诚实解释）：基线中 `snapshot_during_1200ms_wait_ms` 看似只有 2.4 ms，并非基线 `snapshot` 不阻塞，而是基准代码在同一线程里先同步调用被卡住的 `session_info`（等了 ~1140 ms 直到 `wait` 结束）再调用 `snapshot`，此时 `wait` 已结束、全局 worker 空闲，所以 `snapshot` 立即完成但整个测试序列实际仍被 `wait` 卡住；`wait_still_running_when_fast_ops_done=false` 正是这一顺序阻塞的铁证。重构后 `session_info` 为 0.1 ms 且 `wait` 仍在运行，直接证明按会话锁隔离消除了队头阻塞。

生产代码模块 SCC 复检：生产模块 Tarjan SCC 复检通过：① `aiweb-console` lib 顶层模块图与精确到子模块的细粒度 `use`/`crate::` 生产依赖图（33 个节点、89 条边，脚本剥离 `#[cfg(test)]` 模块与注释后计算）**SCC>1 均为 0**；`mcp_catalog` → `headless_json`/`headless_pool`，`mcp_protocol` → `headless_http`/`headless_json`/`headless_pool`/`mcp_catalog`（不再引用 `mcp_tools`），`mcp_tools` → `mcp_catalog`/`mcp_protocol` 等下层模块（DAG 方向清晰）。② `headless_pool` 内部子模块同样无环：`session -> value_util`、`util -> session`、`value_util -> error/headless_json`；`registry -> pool` 单向，`pool` 不再 import `registry`；`ops_*` 只依赖 `pool`/`session`/`util`/`value_util`/`error`/`caps`/`selector` 等下层模块。③ `aiweb-core` 模块由 45 增至 **46**（新增纯 `std` 叶子 `plugin.rs`，无反向依赖），模块 `use` 图仍无 SCC 环；其既有审计遗留项（`ports.rs` 9 trait 生产 0 消费方、`{browser, http_client}` 入口沿 `use` 边只达 9/45 原模块等）本轮未接线，如实保留在 §6 未竟事项中。

## 6. 未竟事项（诚实清单）

- GUI 上帝模块（`apps/aiweb-ego/src/browser_window.rs` 3478 行、`toon_chrome.rs` 2519 行、`render_toon_chrome` 1310 行）因官方门禁 `fixed` 片段精确钉住，本轮有意未做大拆；消除 `main.rs` 与 `lib.rs` 之间最后一份模块副本亦需先将门禁 #55/#59/#60 迁移到集成测试 target。
- `ports.rs` 中旧的 9 个夹具契约 trait 保持原样（`types_ports_regressions.rs` 仍在使用），未强行替换真实引擎接口；新运行期插件化由 `plugin.rs`、`PageFetcher` 与 `PoolOperationPlugin` 承担，旧 `ports.rs` 已在审计中明确标注为夹具契约层。
- 同一 `session_id` 下不同标签仍各自持有独立 Cookie 罐（未改变 P15 Cookie 作用域契约）；`aiweb-browserd` 与 `aiweb-mcp` 各自进程内池不跨进程共享会话；上游抓取仍短连接；无动态 ABI 插件、无 OS 沙箱、无 HTTPS/JS。
