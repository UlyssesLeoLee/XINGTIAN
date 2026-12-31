# P18-06 执行证据：性能与稳定性测量基座（`perf_stats` + `perf_harness`）

- 日期：2026-12-31
- 分支：`wp-p18-perf`（worktree `F:/XINGTIAN_wt/p18-perf`，基线 `dev` `938f3e2280e5d73442fbf47370fdb1826283435c`）
- 独立构建目录：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-perf`，`CARGO_BUILD_JOBS=6`，全部 cargo 命令 `--offline`；纯 `std`，零第三方 crate（仅直接链接系统库 `psapi`/`kernel32`）。
- 范围与计划依据：`docs/plans/Post_P16_Development_Plan_v1.0.md` §6.1 P18-06 行与 §9 质量门。已完整阅读计划对应段落、`p16_bench.rs`、`lib.rs` 与 `headless_pool` 公开接口。

## 1. 边界与未触碰文件声明

- `apps/aiweb-console/examples/p16_bench.rs` **一字未动**（`git diff --exit-code apps/aiweb-console/examples/p16_bench.rs` 返回 0，diff 为空；其指标名与输出契约完全不变）。
- 未改：`Cargo.toml`（任何包）、`Cargo.lock`、`LICENSE`、`SBOM.json`、`test_registry.json`、SEC 文件、`run_all*`、`run_red_green_gate.py`、`MANIFEST.sha256`、`README`、`headless_pool/` 下任何文件、`caps.rs`、`mcp_*`、`webdriver_compat.rs`。
- **未调用** `run_red_green_gate.py` 主入口、`main()` 或 `sync_isolated_worktree`；只用 `importlib.util` 导入模块并对本 worktree 调用只读函数 `preflight_mutations`。未写 `tests/results/red_green_matrix.json`。
- 主工作区 `F:/XINGTIAN` 未被修改；所有代码与文档改动均在正确路径 `F:/XINGTIAN_wt/p18-perf` 内完成，临时核对脚本与编译日志放在 worktree 外的 `F:/XINGTIAN_wt/tmp_p18_perf/`。未使用 `rm -rf`，未 push。

## 2. 新增/修改文件清单

1. `apps/aiweb-console/src/perf_stats.rs`（新增）：
   - `SeededRng(u64)`（SplitMix64）：`next_u64`、无模偏 `gen_range_usize`、Fisher-Yates 原地 `shuffle`、随机化运行顺序采样 `shuffled_indices`。
   - `percentile`（内部 clone 排序、线性插值 `pos=(p/100)*(n-1)`、`p` 夹取 `[0,100]`、空切片返回 `0.0`）、`SummaryStats`/`summarize`（min/max/mean/样本标准差 n-1/p50/p95/p99，空切片全 0 且 count=0）。
   - `paired_diff_stats`（`d_i = b_i - a_i`，均值差、`stddev_diff`（n-1）、标准误、95% CI：df 1..=30 双侧 t 临界值表、df>30 `z=1.96`）与 `bootstrap_mean_diff_ci95`（固定种子 N 次配对索引重采样，2.5%/97.5% 线性插值分位）。
   - 常量 `TASK_SET_CANONICAL_DEFINITION`、`TASK_SET_SHA256`（`1436b33cf4ea93f6fe0b834fdf4776788ea35dbcfcb236da6c472c0c61c2ea53`）、`EVIDENCE_BOUNDARY`。
   - 跨平台只读 `ProcessSample { rss_bytes, peak_rss_bytes, cpu_time_ms }`、`ProcessSampler` 与 `sample_process()`：Linux `/proc/self/status`（VmRSS/VmHWM）+ `/proc/self/stat`（最后 `)` 后字段 14/15 `utime`+`stime`）；Windows `#[repr(C)]` `PROCESS_MEMORY_COUNTERS`/`FILETIME` + `GetProcessMemoryInfo`/`GetProcessTimes` 安全封装（所有 `unsafe` 块附 `// SAFETY:` 注释，FFI 声明 `#[allow(non_snake_case)]`）。
2. `apps/aiweb-console/src/lib.rs`：仅新增 1 行 `pub mod perf_stats;`（位于 `mcp_tools` 与 `webdriver_compat` 之间，保持列表字母序；`git diff` 恰为 `1 insertion(+)`）。
3. `apps/aiweb-console/examples/perf_harness/`（目录式 example，Cargo 自动识别为名为 `perf_harness` 的 target，无需改 `Cargo.toml`）：
   - `main.rs`：纯 `std::env::args` CLI 解析、`--json-out` 与 `--out` 文件输出、stdout 输出单一完整合法 JSON、种子确定性随机化场景执行顺序。
   - `fixture.rs`：本地回环 `127.0.0.1:0` `TcpListener` fixture server（`/fast`、`/slow?ms=20` 可配 ms 上限 5000），带停止标志与 `Drop` 清理，不与外网通信。
   - `scenarios.rs`：`l1_pool_nav_extract`（4 会话 `about:` 零外部网络 48 ops/轮）、`l2_http_mixed`（4 线程 `/fast` + `/slow?ms=20` 32 navigate+extract 任务/轮）、`l3_long_short_mix`（4 长线程各 4 次 `wait 100ms` + 4 短线程并发 `session_info`/`navigate about:home` 至长任务完成且 ≥8 短任务，输出 `mixed_short_p50/p95/p99_ms`、`mixed_long_completion_ratio` 等公开 API 指标）、`session_churn`（16 轮次 cycle/轮：create→tab_new→tab_close→session_close，校验结束活跃会话为 0）。
   - `soak.rs`：混合任务循环 + 每 25 cycle 有界临时会话 churn，每 5s（及首尾）采样 RSS/peak RSS/CPU time/操作数/错误数/活跃会话数，记录 `error_details`（前 16 条 op/code/message），输出规格要求的全部字段与 `note: "NOT_FORMAL_ST_EVIDENCE"`。
4. `apps/aiweb-console/tests/perf_stats_tests.rs`（新增）：**17 个**集成测试（要求 ≥12）。
5. `docs/assessment/p18-local-perf-preregistration.json`（新增）：`schema_version`、`frozen_at`、`code_sha`（基线完整 sha 并注明正式 A/B 测量时需另记合并后 commit）、`seed=20261231`、`rounds_min=5`、`scenarios`、`task_set_canonical_definition` 与真实 SHA-256、`prng_algorithm="splitmix64"`、`statistical_conventions`、`exclusion_rules`（仅范围排除、运行期失败绝不排除、无事后 OS 抖动删点、轮次不重跑替换）、`decision_rule`（非劣 `p95_t <= 1.05*p95_c` 且配对差值 95% CI 下界 `> -delta_abs`；改善 `p95_t < p95_c` 且 CI 上界 `< 0` 加 bootstrap 佐证）、`evidence_boundary`。
6. `evidence/p18_perf_calibration_report.md`（新增）与 `evidence/execution_2026-12-31_p18_perf.md`（本文件）。

### CLI 参数说明（`perf_harness`）

- `--scenario <all|l1_pool_nav_extract|l2_http_mixed|l3_long_short_mix|session_churn>`（默认 `all`）
- `--rounds <N>`（默认 `5`，`0` 夹取为最小 `1`）
- `--seed <u64>`（默认 `20261231`）
- `--json-out <path>`（写 benchmark 完整 JSON 到文件；stdout 同时打印完整 JSON）
- `--soak-secs <N>`（默认 `0` 不跑 soak；`>0` 时进入 soak 模式并跳过 benchmark 场景）
- `--out <path>`（soak JSON 输出路径；若未给 `--out` 而给了 `--json-out` 则兼容写入 `--json-out`）
- `--help` / `-h`：打印用法，rc=0。未知参数或未知场景名返回 rc=2。

## 3. 测试、格式、Clippy 与门禁预检实测

所有 cargo 命令均带 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-perf`、`CARGO_BUILD_JOBS=6`、`--offline`：

| 命令 | rc | 结果 |
|---|---:|---|
| `cargo test -p aiweb-console --test perf_stats_tests --offline` | 0 | **17 passed; 0 failed**（含已知样本百分位/stddev 手算值、空/单样本、PRNG 确定性与 shuffle 排列、bootstrap 确定性、任务集 SHA 与预注册文件一致性、Windows FFI RSS>0 与 CPU time 单调递增） |
| `cargo test -p aiweb-console --lib --offline` | 0 | **102 passed; 0 failed** |
| `cargo test -p aiweb-console --all-targets --offline`（最终恢复后复跑） | 0 | **34 个测试目标合计 432 passed, 0 failed**（含自动发现的 example `perf_harness`（`examples/perf_harness/main.rs`）与 `p16_bench.rs` 目标编译通过） |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | 0 | 0 warnings（最终代码复跑确认） |
| `cargo fmt --all -- --check` | 0 | 通过（仅 rustfmt 格式化本 WP 新增文件） |

preflight（只读，Python `importlib.util.spec_from_file_location` 导入本 worktree `tests/scripts/run_red_green_gate.py`，未运行 `main`）：
- `m.preflight_mutations(Path(r'F:/XINGTIAN_wt/p18-perf'), m.MUTATIONS)` 返回 **0 个错误**（`len(errors) == 0`）；
- 额外独立断言 98 条 `fixed` 片段在各自文件 LF 规范化文本中 `count == 1`：实测 **98/98**（`fixed_count1 == 98`）；
- 本 WP 未改动任何官方门禁 `target`/`bin`/`lib` 映射文件或测试函数，无需受影响条目 `--exact` 映射复核（新增测试走自动发现的独立集成测试文件）。

27 个 `tests/scripts/validate_*.py`：在 worktree 根目录逐一以 `python3 <script>` 执行，**27/27 返回码均为 0**（`validate_sec_catalog*.py` 11 个、`validate_supply_chain.py`、`validate_traceability.py`、`validate_wbs*.py` 14 个），失败数 0。

## 4. 局部变异证伪（≥2，bytes 备份 + SHA-256 核对）

目标文件：`apps/aiweb-console/src/perf_stats.rs`；原始与恢复后字节 SHA-256 均为：
`c3ffe2089fd6cb94f4fda69b471131ec5b61fb4765dbea0f57c0d0a85d081f5a`。

流程（自写 Python 脚本，在 worktree 内改文件）：读取原始 `bytes` 并写外部备份文件 → 计算 SHA-256 → 断言替换片段恰好 1 处后写入 mutant bytes → 跑定向测试（`--exact`）→ 核对红 `rc=101` 且含 `test result: FAILED` 且无编译错误 → `finally` 恢复原始 bytes 并断言 SHA-256 完全一致 → 复跑同定向测试绿 `rc=0`。

| 变异 | 定向测试 | 红 rc / 分类 / 断言失败点 | 变异后 SHA-256 | 恢复 SHA-256 核对 | 恢复后绿 rc |
|---|---|---|---|---|---|
| ① `percentile` 位置公式把 `(p_clamped/100.0)` 改为固定 `50.0`（p95 取成 p50） | `percentile_1_to_100_known_values_and_unsorted_input -- --exact` | `101` / `test_failed`（无 `error[E`/`could not compile`）/ `assertion failed: (percentile(&v, 95.0) - 95.05).abs() < 1e-9`（tests 行 20） | `618175dd129fa300dda9a1315fbf3638e5f3a8693b901e74555a22e16b27980c` | 完全一致 `c3ffe208...081f5a` | `0`（输出 `1 passed`） |
| ② `paired_diff_stats` 差值方向 `b[i] - a[i]` 反转为 `a[i] - b[i]` | `paired_diff_stats_mean_stddev_and_ci_symmetry -- --exact` | `101` / `test_failed` / `assertion failed: approx(st.mean_diff, 3.5)`（实际 -3.5，tests 行 137） | `08f6c49037739bac1f4c539a023f9851abb91040d4ce7c26967721cdf858e868` | 完全一致 `c3ffe208...081f5a` | `0`（输出 `1 passed`） |

恢复后再次跑完整 `cargo test -p aiweb-console --all-targets --offline`（432 passed, 0 failed）与 `cargo clippy --workspace --all-targets --offline -- -D warnings`（rc=0）全绿。

## 5. 5 轮校准与 120s soak 实跑及可复算验证摘要

详细数字与完整表格见 `evidence/p18_perf_calibration_report.md`；两份 JSON 存于 worktree 外指定路径。

### 5 轮 smoke（最终代码二进制重跑）

- 输出：`F:/XINGTIAN_wt/p18_perf_smoke.json`（SHA-256 `a8a75f407e817b3fe6cb4b050aaec8789353b3302d273e1b26f186ef04180488`），命令 rc=0。
- 场景结果速览：
  - `l1_pool_nav_extract`：wall p50/p95/p99 = `8.643 / 9.058 / 9.100 ms`，操作延迟 p50/p95/p99 = `0.1448 / 0.3717 / 0.3887 ms`，RSS 增量 `311296 B`，errors=0，结束会话 0。
  - `l2_http_mixed`：wall p50/p95/p99 = `113.275 / 132.335 / 133.847 ms`，操作延迟 p50/p95/p99 = `2.0932 / 25.5231 / 29.0823 ms`，吞吐 `547.85 ops/s`，RSS 增量 `4845568 B`，errors=0。
  - `l3_long_short_mix`：`mixed_short_p95_ms = 0.7531`、`mixed_short_p99_ms = 0.8834`，`mixed_long_completion_ratio = 1.0`（80/80），长任务吞吐 `39.63 ops/s`，短任务样本 31,703，errors=0。
  - `session_churn`：wall p50/p95/p99 = `18.425 / 20.168 / 20.415 ms`，操作延迟 p50/p95/p99 = `0.2335 / 0.6856 / 0.9196 ms`，RSS 增量 `876544 B`，errors=0，结束会话 0。
- Python 复算核对：从 JSON 原始 `wall_ms` 与 `latency_ms` 数组重算全部 p50/p95/p99，与 JSON 报告值误差 `< 1e-6`（实际 IEEE754 双精度完全相等）；RSS 恒等式与 task_set_sha256 全部断言通过 → `SMOKE_RECOMPUTE_OK`，脚本 rc=0。

### 120s 工程校准 soak（明确非 30min / 非 2h）

- 输出：`F:/XINGTIAN_wt/p18_soak_calibration_120s.json`（SHA-256 `7d259005e213ace6c92ed7ae36364c8dfad5e1dca8bbb61a9517bc41d8cf1b16`），命令 rc=0。
- `duration_secs_requested=120`、`duration_secs_actual=120.003`、`cycles_completed=22203`、`operations_attempted=38853`、`operations_completed=38851`、`errors=2`（两条均为回环 HTTP `navigate` 的瞬时 `os error 10054` TCP RST，已原样记入 `error_details`，未排除）。
- RSS：`rss_start_bytes=9187328`、`rss_end_bytes=11935744`、`rss_peak_bytes=12058624`、`rss_growth_bytes=2748416`（Python 断言 `rss_growth_bytes == rss_end_bytes - rss_start_bytes` 等全部自洽关系通过，`SOAK_SELF_CONSISTENCY_OK` rc=0）。
- 会话稳定性：26 个周期采样点 `active_sessions` 恒为 `4`（无单调增长），结束工作集 `active_sessions_final=4`，清理后 `active_sessions_after_cleanup=0`；RSS 预热后在 `10.59–11.50 MiB` 区间震荡。
- 测量期间同机有后台门禁编译负载，报告已明确注明数字仅为工具链校准参考；正式 30min 校准与 2h soak 留待 P19-04 独占机器执行。

## 6. 开发过程中发现并修正的自检问题（透明记录）

- 首轮 `perf_harness` 冒烟在 L3 场景暴露 harness 自身计数 bug：`remaining_long` 误初始化为长任务总数 16，但按线程只递减 4 次，导致短任务循环的长任务完成标志未触发。已终止该次卡住的 `perf_harness.exe` 进程，将计数改为长工作线程数 `LONG_THREADS`（每个长线程结束递减 1），并额外增加 30s 短循环安全上限（触发时计入 `errors`）。修复后 smoke 正常约 2s 内完成并 5/5 轮 `wall ~403ms`、`mixed_long_completion_ratio=1.0`。
- soak 首次 120s 预跑记录到 `errors=1` 但原 JSON 无错误明细；为不猜测原因，在 `soak.rs` 增加有界 `error_details` 与 `operations_attempted` 后重跑 clippy 与完整 120s soak，最终报告引用含明细的最终运行（2 次 `10054` RST 已如实定位并披露）。
