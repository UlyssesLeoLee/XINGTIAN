# P18-06 本地性能与稳定性工具链校准报告

**`NOT_FORMAL_ST_EVIDENCE` · `NOT_AC03_CHROMIUM_COMPARISON`**

- 证据边界常量：`LOCAL_ENGINEERING_BENCHMARK_ONLY; NOT_FORMAL_ST_EVIDENCE; NOT_AC03_CHROMIUM_COMPARISON`
- 分支 / worktree：`wp-p18-perf` / `F:/XINGTIAN_wt/p18-perf`（基线 `dev` `938f3e2280e5d73442fbf47370fdb1826283435c`）
- 测量二进制：纯 `std` example `perf_harness`（debug profile，`cargo run -p aiweb-console --example perf_harness --offline`）
- 独立 target：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-perf`，`CARGO_BUILD_JOBS=6`
- 机器环境：Windows 11（10.0.26300），Intel64 Family 6 Model 183（24 逻辑处理器），`rustc 1.100.1`。
- **负载噪声声明**：测量期间同机存在后台主工作区官方门禁编译负载，本数字为**工具链校准参考，非正式基准**。未在独占机器墙钟条件下测量，严禁据此作正式 ST 出关或 Chromium 对比结论。
- 正式 30min 工程校准 soak、2h soak 与独占机器 5 轮预注册 A/B **留待 P19-04 独占机器墙钟执行**；本报告 soak 仅为 **120s 工程校准冒烟**（实际墙钟 `120.003s`），绝不冒充 30min 或 2h。

## 1. 统计口径与任务集冻结

- 预注册文件：`docs/assessment/p18-local-perf-preregistration.json`（SHA-256 `7b32f1af32eb7b40f98aefed0590f0f8346f176436613c813f11e153f17f5c85`）。
- 任务集规范化定义字符串长度 841 字符，真实 SHA-256（Python `hashlib.sha256` 与 Rust `contract::sha256_hex` 双核对）：
  `1436b33cf4ea93f6fe0b834fdf4776788ea35dbcfcb236da6c472c0c61c2ea53`。
- PRNG：`splitmix64`（`SeededRng`），默认种子 `20261231`；每个场景内部任务顺序及 `all` 场景执行顺序均用 Fisher-Yates 打乱（`execution_order` 字段记录实际执行顺序）。
- 百分位：对内部排序副本做线性插值，`pos = (p/100)*(n-1)`；标准差为**样本标准差（n-1 分母，n<2 时为 0）**。
- 配对差值：`d_i = b_i - a_i`，均值差 95% CI 采用 df=1..30 双侧 Student t 查表、df>30 正态近似 `z=1.96`；另有固定种子 `SeededRng` 配对索引 bootstrap（N=2000，2.5%/97.5% 分位）可选使用。
- 排除规则：仅 `--scenario` 未选中的场景属于用户主动范围排除；**运行期任何失败/异常样本均不排除**，失败操作耗时保留在原始 `latency_ms` 数组中并计入 `errors`，OS 调度抖动不做事后删点（各场景 `excluded_samples = 0`）。

## 2. 5 轮全场景 smoke 实测（`--rounds 5`）

命令：
```text
cargo run -p aiweb-console --example perf_harness --offline -- --rounds 5 --json-out F:/XINGTIAN_wt/p18_perf_smoke.json
```
返回码 `0`；输出 JSON SHA-256：`a8a75f407e817b3fe6cb4b050aaec8789353b3302d273e1b26f186ef04180488`；确定性场景执行顺序：`session_churn` → `l1_pool_nav_extract` → `l2_http_mixed` → `l3_long_short_mix`。

`latency_ms` 口径：L1/L2/churn 为所有 pool 子操作耗时（L2 含 navigate 与 extract），L3 为短任务操作耗时（`session_info` / `navigate about:home`），L3 长任务 `wait(100ms)` 耗时单列于 `long_latency_ms`。RSS 峰值 `rss_peak_bytes` 为场景各轮边界采样与结束采样中的最大当前工作集 RSS；`rss_growth_bytes = rss_end_bytes - rss_start_bytes`（有符号 i64）。

| 场景 | 轮 wall p50/p95/p99 (ms) | 原始 5 轮 wall_ms (ms) | 操作延迟样本数 | 操作延迟 p50/p95/p99 (ms) | 吞吐 (ops/s) | RSS 增量 bytes (MiB) | RSS 峰值 bytes | errors | 结束活跃会话 |
|---|---|---|---:|---|---:|---|---:|---:|---:|
| `session_churn` | 18.425 / 20.168 / 20.415 | `[18.275, 18.274, 18.931, 20.477, 18.425]` | 320 | 0.2335 / 0.6856 / 0.9196 | 3390.49 | 876544 (0.836) | 8134656 | 0 | 0 |
| `l1_pool_nav_extract` | 8.643 / 9.058 / 9.100 | `[8.847, 9.111, 8.630, 8.643, 8.490]` | 240 | 0.1448 / 0.3717 / 0.3887 | 5489.38 | 311296 (0.297) | 8568832 | 0 | 0 |
| `l2_http_mixed` | 113.275 / 132.335 / 133.847 | `[124.774, 134.225, 113.275, 109.232, 102.599]` | 320 | 2.0932 / 25.5231 / 29.0823 | 547.85 | 4845568 (4.621) | 14508032 | 0 | 0 |
| `l3_long_short_mix` | 403.580 / 404.820 / 405.066 | `[405.128, 403.362, 403.580, 403.587, 403.240]` | 31703（短任务） | 0.3467 / 0.7531 / 0.8834 | 15703.13 | 1757184 (1.676) | 13996032 | 0 | 0 |

补充指标：
- L1 纯 `about:home|about:guide|about:styles` 零外部网络池内导航/extract/snapshot，耗时最小（单操作 p50 0.1448ms）。
- L2 本地回环 HTTP 混合 `/fast`（24 任务/轮）与 `/slow?ms=20`（8 任务/轮）：操作 p95 25.523ms 与慢端点 20ms 网络等待量级一致；RSS 增量包含初始 allocator 预热。
- L3 长/短并发（4 长线程 × 4 次 `wait(time_ms=100)` = 16 长任务/轮，共 80 长任务）：`mixed_short_p50_ms=0.3467`、`mixed_short_p95_ms=0.7531`、`mixed_short_p99_ms=0.8834`；`mixed_long_completion_ratio=1.0000`（完成 80 / 计划 80），`mixed_long_throughput_ops_per_sec=39.63`；短/长完成比 `mixed_short_to_long_completed_ratio=396.2875`（共 31,703 次短任务完成）。长任务 `wait` 自身延迟 p50=100.605ms、p95=101.026ms（样本 80），说明长等待未把短 `session_info`/快导航 p95 推高到百毫秒量级。
- `mixed_long_completion_ratio` 定义为本场景已完成长任务数 / 计划长任务数（完成率）；同时提供短长完成数比值 `mixed_short_to_long_completed_ratio` 供公平性参考。P18-01 的 `pool_admission_metrics` 公开接口尚未合入本基线，本 WP **只使用公开 `HeadlessPool::execute` 等公开 API**，不依赖内部 admission 字段；待公开 `pool_admission_metrics` 方法合入后可在此基础上联调补充准入公平性指标断言。

### Python 外部复算验证

用独立 Python 脚本读取 `F:/XINGTIAN_wt/p18_perf_smoke.json`，按 `pos=(p/100)*(n-1)` 线性插值对原始 `wall_ms`（每场景 5 点）与原始 `latency_ms`（全部原始操作耗时数组）重算 p50/p95/p99，并逐项断言与 JSON 顶层 `wall_ms_p50/p95/p99`、`latency_ms_p50/p95/p99` 及 `*_summary` 内嵌值误差 `< 1e-6`；同时断言：
- `task_set_sha256` 与预注册文件一致；
- 每场景 `rss_growth_bytes == rss_end_bytes - rss_start_bytes`、`rss_peak_bytes >= max(rss_start_bytes, rss_end_bytes)`；
- 四个目标场景齐全、`rounds == 5`、`seed == 20261231`。

结果输出 `SMOKE_RECOMPUTE_OK all percentiles and RSS identities verified`，脚本退出码 `0`。

## 3. 120s 短工程校准 soak（`--soak-secs 120`）

命令：
```text
cargo run -p aiweb-console --example perf_harness --offline -- --soak-secs 120 --out F:/XINGTIAN_wt/p18_soak_calibration_120s.json
```
返回码 `0`；输出 JSON SHA-256：`7d259005e213ace6c92ed7ae36364c8dfad5e1dca8bbb61a9517bc41d8cf1b16`。

| 指标 | 实测值 |
|---|---|
| `duration_secs_requested` / `duration_secs_actual` | `120` / `120.003`（真实墙钟 120.003s） |
| `cycles_completed` | `22203` |
| `operations_attempted` / `operations_completed` | `38853` / `38851` |
| `errors` | `2`（失败率 `0.00515%`，未排除，明细见下） |
| `rss_start_bytes` / `rss_end_bytes` | `9187328` (8.762 MiB) / `11935744` (11.383 MiB) |
| `rss_peak_bytes`（样本中最大当前 RSS） | `12058624` (11.500 MiB) |
| `rss_growth_bytes` | `2748416` (+2.621 MiB，恒等式 `11935744 - 9187328 = 2748416` 成立) |
| OS `PeakWorkingSetSize`（最后一次样本记录） | 11.79 MiB（在 11.79 MiB 处封顶未继续抬升） |
| `cpu_time_ms` 首样本 → 末样本 | `46` → `40125`（120s 内累计进程 CPU 40.08s，约 0.33 核均值） |
| `rss_samples` 样本点数（首样本 + 每 5s + 末样本） | `26` |
| `active_sessions` 全部 26 个采样点 | 全为 `4`（`active_series` 26 个值均为 4，`max_active_sessions = 4`） |
| `active_sessions_final` / 清理自有会话后 | `4` / `active_sessions_after_cleanup = 0` |
| `note` | `"NOT_FORMAL_ST_EVIDENCE"` |

周期 RSS（MiB）序列（26 点）：
`[8.76, 10.06, 10.42, 10.97, 11.09, 10.77, 11.28, 10.96, 11.36, 11.03, 11.38, 11.39, 11.23, 10.95, 11.5, 11.47, 10.93, 11.41, 11.41, 10.94, 11.5, 10.59, 11.33, 11.43, 11.38, 11.38]`

观察结论（仅限本次 120s 工具链校准）：
1. **无进程崩溃**，跑满请求的 120s 墙钟后正常退出（rc=0）。
2. **会话数无单调失控增长**：全程周期采样活跃会话恒为 4（另有每 25 cycle 一次的临时会话创建后立即关闭，共 889 次临时会话 churn 亦未残留），结束时工作集会话 4，清理后 0。
3. **RSS 无持续单调抬升**：前 15–20s 从 8.76 MiB 预热至约 10.4–11.4 MiB 后，后续 100s 在 `10.59–11.50 MiB` 区间震荡（末段多次 11.38 MiB，与第 25s 的 11.36 MiB 基本持平），增长主要来自初始分配器预热与缓冲高水位而非会话泄漏。120s 太短不足以证明长期无泄漏，**30min 校准 soak 与 2h soak 必须由 P19-04 在独占机器墙钟执行**。
4. **运行期 2 个错误如实报告（未删除/未重跑掩盖）**：JSON `error_details` 原样记录两条均为 `navigate` 的 `navigation_failed`：`line_read_error: 远程主机强迫关闭了一个现有的连接。 (os error 10054)`。这是本地回环 fixture server `Connection: close` 高并发开关 TCP 连接下出现的瞬时 TCP RST（WSAECONNRESET）读失败；占总尝试操作 38,853 次的 `0.00515%`，已计入 `errors` 与 `error_details` 且保留在统计分母中。首次预跑（120s）亦出现同型 1 次 `errors=1`（当时尚未输出 `error_details`，为确认来源而增强记录后按最终代码完整重跑 120s，本报告只引用最终代码这一次完整结果）。

### soak JSON Python 自洽核对

独立 Python 脚本断言并输出 `SOAK_SELF_CONSISTENCY_OK`（rc=0）：
- `rss_growth_bytes == rss_end_bytes - rss_start_bytes`（`2748416 == 11935744 - 9187328`）；
- `rss_peak_bytes >= max(rss_start_bytes, rss_end_bytes)`；
- `duration_secs_actual >= duration_secs_requested`（`120.003 >= 120`）；
- `operations_attempted == operations_completed + errors`（`38853 = 38851 + 2`）；
- `note == "NOT_FORMAL_ST_EVIDENCE"` 且证据边界字符串精确匹配。

## 4. Windows FFI 只读资源采样正确性

- 采样实现位于 `src/perf_stats.rs`（example 与集成测试共用同一实现）：`GetProcessMemoryInfo`（`#[link(name = "psapi")]`）与 `GetProcessTimes`（`#[link(name = "kernel32")]`），零第三方 crate；`PROCESS_MEMORY_COUNTERS` 按 Windows SDK 精确 `#[repr(C)]` 字段布局声明（指针大小字段用 `usize`，`cb` 传 `size_of::<ProcessMemoryCounters>()`），`FILETIME` 高低位合成 100ns 单位后 `/ 10_000` 换算 CPU ms。
- 集成测试 `process_sampler_reports_nonzero_rss_and_monotonic_cpu_time` 在本机实测断言 `rss_bytes > 0`、`peak_rss_bytes >= rss_bytes`，并在 15ms 忙循环后断言第二次采样 `cpu_time_ms >= 第一次` 且第三次 `ProcessSampler::sample()` 同样单调且 RSS > 0：通过（测试套件 17/17 通过）。
- 本报告 120s soak 的 RSS（8.76→11.38 MiB 非零合理工作集）与 CPU time（46→40,125ms 随负载单调递增）进一步验证 FFI 返回真实合理数据。
- Linux 路径（`#[cfg(target_os = "linux")]`）实现读取 `/proc/self/status` 的 `VmRSS`/`VmHWM`（kB×1024）与 `/proc/self/stat` 最后一个 `)` 后切分的第 14/15 字段（`utime`+`stime`，按 USER_HZ=100 换算 ms）；本机为 Windows，Linux 分支未在本机运行（如实说明）。

## 5. 正式边界与后续动作

- 本报告所有数字仅供 P18-06 测量工具链自校准使用：**非正式 ST 证据，非 AC03 Chromium 对比证据**。
- 后续 P19-04 必须在**独占机器墙钟**（测量期间同机不跑 cargo 构建或其他 benchmark/soak）上执行：30min 工程校准 soak、2h soak、以及基于本预注册种子/任务集 SHA-256/非劣与改善判定公式的 5 轮 A/B。判定公式（详见预注册 JSON）：
  - 非劣：实验组 `p95 <= 1.05 × 对照组 p95` 且配对差值 `mean_diff` 的 95% CI 下界 `> -delta_abs`（延迟默认实用阈值 `5.0ms` 或显式声明的 `0.05*p95_control`）；
  - 改善：实验组 `p95 < 对照组 p95` 且配对差值 95% CI 上界 `< 0`，并由固定种子 bootstrap（N=2000）95% CI 完全小于 0 佐证。
