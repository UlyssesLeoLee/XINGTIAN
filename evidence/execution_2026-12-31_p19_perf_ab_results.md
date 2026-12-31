# P19-04 本地配对 A/B 与 30min 工程校准 soak 实跑报告

**`LOCAL_ENGINEERING_BENCHMARK_ONLY` · `NOT_FORMAL_ST_EVIDENCE` · `NOT_AC03_CHROMIUM_COMPARISON`**

## 1. 测量口径、版本与诚实边界

- 测量代码 commit：`5614ae0b9f5babbc6e89b14762eb09864f82e65f`（release 构建；此后仓库改动仅限文档/YAML/JSON，无 Rust 源码变化）。
- `perf_harness` 二进制 SHA-256：`10170205bee49e635081bd2053d16ab589abf15285178055a2bc12d6774abed6`；工具链：`rustc 1.100.1 (20ddd0171 2026-11-25)`。
- 预注册文件：`docs/assessment/p18-local-perf-preregistration.json`（`seed=20261231`，`task_set_sha256=1436b33cf4ea93f6fe0b834fdf4776788ea35dbcfcb236da6c472c0c61c2ea53`，全部原始 JSON 内字段逐项断言相等）。
- 内层每轮 `5` 次场景内部轮；外层配对采用 **AB/BA 交替**顺序抵消顺序漂移。所有运行期 `errors`、`setup_errors` 与 `excluded_samples` 均如实统计，不做任何 OS 抖动删点或失败重跑替换。
- 证据边界常量：`LOCAL_ENGINEERING_BENCHMARK_ONLY; NOT_FORMAL_ST_EVIDENCE; NOT_AC03_CHROMIUM_COMPARISON`；回环夹具 `loopback_only=true`。
- **完整 2h（7200s）独占机器 soak 尚未执行**：本报告 soak 为如实标称的 **1800s（30min）工程校准 soak**。因此 `P19-04` 在正式 WBS 中**继续保持 `in_progress`**（`scope=fixture_only`），`G-P19-3` 保持 `achieved=false, evidence_file=null`。本报告不作为 30min/2h 正式出关证据或 Chromium 非劣证明。

## 2. 实验一：默认准入许可 `16`（A/对照）vs 宽松许可 `64`（B/处理）非劣配对检验

- 参数：`--scenario all --rounds 5 --seed 20261231`，A 固定 `--admission-permits 16`，B 固定 `--admission-permits 64`。
- 配对结构：**5 个外层配对**，奇数对顺序 `[A, B]`、偶数对顺序 `[B, A]`；每个场景取 5 个内层轮 `wall_ms` 的均值作为该次调用的配对观测值；处理−对照差值 `d_i = B_i - A_i`。
- 95% CI：双侧 Student t（df=4，t=2.776）；bootstrap 为 SplitMix64 固定种子配对索引重采样 N=2000 的 2.5%/97.5% 线性插值分位。
- 原始汇总：`evidence/p19_perf_ab/ab_results.json`（SHA-256 `4a7b5989541b0c92d034aa59377f2c064f54e8db85c10b671ad1ef8ee338883c`，含全部 30 次配对的原始 `wall_ms` 数组、统计与每个原始 JSON 的 SHA-256）。30 个原始 `perf_harness` 输出 JSON 已逐一核验 SHA-256 与汇总记录一致后，无损压缩归档于 `evidence/p19_perf_ab/raw_json.zip`（共 30 个条目，CRC 校验通过）。

| 场景 | A 轮均 wall (ms) | B 轮均 wall (ms) | 配对差均值 (ms) | 95% t-CI (ms) | bootstrap 95% CI (ms) | 严格 wall 非劣规则 | 操作 p95 A→B (ms) | p95 比值 B/A |
|---|---:|---:|---:|---|---|---:|---:|
| `l1_pool_nav_extract` | 2.348 | 2.479 | +0.131 | [-0.295, +0.557] | [-0.110, +0.405] | false | 0.1088 → 0.1270 | 1.1674 |
| `l2_http_mixed` | 95.408 | 96.093 | +0.684 | [-3.301, +4.670] | [-2.126, +2.746] | true | 23.6383 → 23.6428 | 1.0002 |
| `l3_long_short_mix` | 403.847 | 404.273 | +0.426 | [-0.416, +1.268] | [-0.043, +0.977] | true | 0.1476 → 0.1551 | 1.0505 |
| `session_churn` | 4.519 | 4.762 | +0.242 | [-0.630, +1.115] | [-0.335, +0.789] | false | 0.1827 → 0.1796 | 0.9833 |

严格非劣规则按预注册公式 `B_mean <= 1.05 * A_mean` 且 `CI95_low(d_i) > -5.0 ms` 判定。结果：**4 个场景中 2 个（`l2_http_mixed`、`l3_long_short_mix`）满足严格 wall 非劣**；另外 2 个小基线场景未满足严格 1.05 相对比率，但绝对差极小且 CI 跨 0，如实分析如下：

- `l1_pool_nav_extract`：基线轮 wall 仅约 2.35ms，B 均值差 **+0.131ms**，配对 t-CI `[-0.295, +0.557]` 与 bootstrap CI 均跨 0，远低于 5.0ms 绝对实用界；只是相对比率 1.056 略超 1.05 相对阈值。其操作 p95 均值比值 1.167 对应绝对差也仅 `0.109ms → 0.127ms`（亚毫秒级计时分辨率抖动量级，配对 p95 差 CI `[-0.0083, +0.0448]` 跨 0）。
- `session_churn`：基线轮 wall 约 4.52ms，B 均值差 **+0.243ms**，配对 t-CI `[-0.630, +1.115]` 跨 0；其操作 p95 反而更低（`0.1827ms → 0.1796ms`，比值 0.983）。
- `l3_long_short_mix`：wall 非劣通过，操作 p95 均值比值 `1.0505` 处于 1.05 边缘（`0.1476ms → 0.1551ms`，配对差 CI `[-0.0023, +0.0172]` 跨 0）。
- 这揭示了预注册 `1.05` 相对阈值对毫秒级/亚毫秒级超短场景过于敏感的特性：在无过载差异的配置对照（16 vs 64 许可对最多 8 并发线程均无排队压力）下，微小计时噪声也会被放大为超过 5% 的相对比值。结论仅作本地工程观察，不外推为正式基准非劣证明。
- 实验一全部 10 次调用 × 4 场景合计：`errors + setup_errors = 0`，`excluded_samples = 0`。

## 3. 实验二：许可稀缺过载 A/B（`16` 许可对照 A vs `4` 许可处理 B）

- 参数：`--scenario l3_long_short_mix --rounds 5 --seed 20261231`，**10 个外层配对**（AB/BA 交替），`d_i = B_i - A_i`。
- 场景并发结构：4 个长线程各执行 4 次 `wait(time_ms=100)`（每轮共 16 个长任务），4 个短线程交替执行 `session_info` 与 `navigate about:home` 短操作直至长任务完成且短操作 ≥8。8 个并发 worker 在许可数降至 4 时直接触发准入排队。

| 指标 | A（16 许可）均值 | B（4 许可）均值 | 配对差 B−A | 95% t-CI | bootstrap 95% CI |
|---|---:|---:|---:|---|---|
| 轮均 wall (ms) | 404.3085 | 405.1067 | +0.7982 | [+0.4002, +1.1963] | [+0.4817, +1.1187] |
| 短任务 p95 (ms) | 0.1569 | 100.8033 | +100.6464 | [+100.5012, +100.7916] | [+100.5268, +100.7625] |
| 短任务 p99 (ms) | 0.2053 | 101.1748 | +100.9695 | [+100.7504, +101.1885] | [+100.8054, +101.1605] |
| 短操作吞吐 (ops/s) | 56743.6116 | 153.2047 | -56590.4069 | [-60553.8775, -52626.9364] | [-59571.4162, -53198.0989] |

- 错误与排除样本：A 侧 errors=0、B 侧 errors=0；两侧 `excluded_samples` 均为 0（`{"A_total_errors": 0, "B_total_errors": 0, "A_total_excluded_samples": 0, "B_total_excluded_samples": 0}`）。
- **关键结论**：许可数从 16 收紧到 4 后，**请求没有被报错丢弃（0 errors）**，而是被准入闸真实节流排队；但短任务 p95 从约 **0.157ms 跃升至 100.80ms**（配对差 95% CI 完全在 `+100.5ms` 以上，远离 0），短吞吐下降约 370 倍，而场景轮 wall 只增加约 0.80ms（因轮 wall 由长线程 4×100ms `wait` 主导）。
- **架构含义（诚实暴露的改进点）**：约 100ms 的短任务 p95 增量与长任务 `wait(time_ms=100)` 的持锁许可时长精确吻合——纯 `wait` 睡眠类操作持有准入许可时，会让无差别全局许可池中的短任务排在长 `wait` 后面。当前准入闸实现了“防过载、零拒绝错误”的背压目标，但**未做操作类型/资源类别分池或 `wait` 期间让出许可**。本轮不临时改生产准入语义（避免超出已验证 WBS 范围引入风险），将其记录为后续准入公平性优化候选。

## 4. 真实墙钟 30min（1800s）工程校准 soak 实测

- 原始文件：`evidence/p19_perf_ab/soak_1800s.json`（SHA-256 `30b80e6e9eaed14f2a4bb92fa34f9c3e4850c45e34cd79b2cd87475b92a0337c`）。

| 指标 | 实测值 |
|---|---|
| `duration_secs_requested` / `duration_secs_actual` | `1800` / `1800.001`（真实墙钟 ≥1800s，非 2h） |
| `cycles_completed` | `347819` |
| `operations_attempted` / `operations_completed` | `607491` / `607457` |
| `errors`（失败率） | `34`（`0.00560%`；明细前 16 条记录于 JSON `error_details`，长度 `16`） |
| `rss_start_bytes` / `rss_end_bytes` | `8650752` (8.250 MiB) / `13312000` (12.695 MiB) |
| `rss_growth_bytes` | `4661248`（`+4.445 MiB`；恒等式 `end-start` 成立：`True`） |
| 样本当前 RSS 峰值 / OS PeakWorkingSetSize 峰值 | `13643776` (13.012 MiB) / `13.047 MiB` |
| RSS 前半段均值 vs 后半段均值（5s 周期采样） | 11.834 MiB vs 12.553 MiB（后半−前半 = +0.719 MiB） |
| `rss_samples` 采样点数 | `361` |
| 活跃会话：`max_active_sessions` / `active_sessions_final` / 清理后 `active_sessions_after_cleanup` | `4` / `4` / `0` |
| `note` | `NOT_FORMAL_ST_EVIDENCE` |

### 误差与边界说明

- 本次 soak 出现 `34` 次操作错误（失败率 `0.00560%`），**全部保留计入统计未排除**；`error_details` 记录的前 16 条均为 `navigate` 的 `navigation_failed`，消息为 `line_read_error: 你的主机中的软件中止了一个已建立的连接。 (os error 10053)`（Windows 回环连接在 30min 高频连接周转下被本机中止 `WSAECONNABORTED`）。`operations_completed + errors = 607457 + 34 = 607491 = operations_attempted` 恒等式成立。
- RSS 从首样本 8.250 MiB 到末样本 12.695 MiB（+4.445 MiB），但前 5s 后 RSS 即进入 11.8–13.0 MiB 平台区间；后半段均值仅比前半段高 **0.719 MiB**（11.834 → 12.553 MiB），未呈持续线性爬升，且结束后 4 个常驻会话全部关闭（`active_sessions_after_cleanup = 0`）。这属于 30min 工程校准观察，不替代 2h 或正式泄漏验收。
- 本次 soak 期间宿主机为 Windows 11 桌面环境（非隔离 CI 基准机）；除本 soak 进程外，主会话仅做轻量文本/远端 CI 查询操作，未在本地并行启动 cargo 构建或测试。
- **2h（7200s）独占机器 soak 未执行**，因此 soak 时长口径与独占性均不宣称达成正式 2h 门槛；`P19-04` 维持 `in_progress`、`G-P19-3` 维持 `achieved=false`。

## 5. 治理不变项核验

- `release_gate.py` 与 `probe_release_readiness.py` 仍 `rc=4`；56 项计划群组测试保持 `未执行`，`verified_execution.json` 不存在。
- 官方红绿变异计划 98 项内容不变，`run_all.sh`/`run_all.ps1` 27 校验器不变，`SEC v1.0..v1.11` 不改，`G-P19-1..4` 与母 WBS `AC-00..04` 全部 `achieved=false`。
