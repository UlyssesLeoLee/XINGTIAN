# P19-04 完整 2h（7200s）并发 soak 与最终预注册配对 A/B 实跑报告

**`LOCAL_ENGINEERING_BENCHMARK_ONLY` · `NOT_FORMAL_ST_EVIDENCE` · `NOT_AC03_CHROMIUM_COMPARISON`**

## 1. 测量口径、代码版本与独占机器说明

- 测量代码 commit：`0310bb0dd94be8a2ef6a9038921aa4ca4bc8e31f`（release 构建；本报告及后续 WBS/README 文档收口提交不改动任何 `.rs` 源码或 `Cargo.toml`/`Cargo.lock`，收口提交与测量二进制的 Rust 源码 diff 为空）。
- `perf_harness` 二进制 SHA-256：`cb838fd0571f758765126f64c23be1ffe8fce3972009736358c97c99926a6df0`；工具链：`rustc 1.100.1 (20ddd0171 2026-11-25)`；编译位置：内置 NVMe（`C:`）隔离 target + `rust-lld`。
- 预注册文件：`docs/assessment/p18-local-perf-preregistration.json`（`seed=20261231`，`task_set_sha256=1436b33cf4ea93f6fe0b834fdf4776788ea35dbcfcb236da6c472c0c61c2ea53`，A/B 原始 JSON 逐项断言相等，冻结任务集未改）。
- 宿主机：Windows 11 桌面机，13th Gen Intel Core i7-13700F（**16 物理核 / 24 逻辑线程**），31.8GB RAM。soak 起点采样宿主机外部 `rustc.exe`/`cargo.exe`/`link.exe` 进程为 **0 个**；2h soak 期间主会话**未启动任何本地 cargo 编译、测试或红绿门禁**，仅做轻量远端 GitHub API 查询与文本准备。
- 证据边界常量：`LOCAL_ENGINEERING_BENCHMARK_ONLY; NOT_FORMAL_ST_EVIDENCE; NOT_AC03_CHROMIUM_COMPARISON`；回环夹具 `loopback_only=true`。
- **门槛边界**：本报告完成的是 P19-04 工作包的工程实测内容；`P19-04` 在正式 WBS 中的工作包状态提升为 **`fixture_tests_passed`**（`scope` 仍为 `fixture_only`）。阶段门槛 **`G-P19-3`/`G-P19-4` 与全部 `G-P19-1..4` 继续保持 `achieved=false, evidence_file=null`**（阶段出关与门槛认定属于人类评审，且契约测试锁定未达成口径）；母 WBS `AC-00..04` 不变，`release_gate` 仍 `rc=4`。

## 2. 预注册本地配对 A/B（release，5 内层轮，外层 AB/BA 交替，固定种子 `20261231`）

- 汇总 JSON：`evidence/p19_perf_final/ab_results.json`（SHA-256 `d69ae39cdee5ef37c826e30c31f6a906fcd8b3fde02e4c98fab809311f8359a8`）。
- 30 次原始运行 JSON 全部先校验 SHA-256、断言 `task_set_sha256`/`seed`/`rounds` 一致后无损压缩为 `evidence/p19_perf_final/ab_raw_json.zip`（SHA-256 `7f00f30115e57a8accd0ef086c8cd8038dc0a80b35f6fdc115fd8d6900eea0c1`，含 30 个成员文件，`testzip()` 通过）；压缩包内每个文件 SHA-256 与汇总 `pairs` 中记录的 `sha256` 一致。
- 统计：`d_i = B_i - A_i`；95% CI 用双侧 Student t 区间，bootstrap CI 为 SplitMix64 固定种子配对重采样 N=2000 的 2.5%/97.5% 分位；`errors` 与 `excluded_samples` 全部如实统计不剔除。

### 2.1 实验一：默认许可 `16`（A）vs 宽松许可 `64`（B）非劣对照（5 个外层 AB/BA 对，`--scenario all`）

| 场景 | A 轮均 wall (ms) | B 轮均 wall (ms) | 配对差均值 (ms) | 95% t-CI (ms) | bootstrap 95% CI (ms) | 严格 wall 非劣规则 | 操作 p95 A→B (ms) |
|---|---:|---:|---:|---|---|---:|---:|
| `l1_pool_nav_extract` | 1.838 | 1.692 | -0.147 | [-0.619, +0.326] | [-0.488, +0.121] | true | 0.0829 → 0.0729 |
| `l2_http_mixed` | 89.709 | 89.324 | -0.385 | [-1.525, +0.756] | [-1.049, +0.393] | true | 22.9578 → 22.8962 |
| `l3_long_short_mix` | 403.846 | 403.468 | -0.378 | [-1.135, +0.379] | [-0.907, +0.028] | true | 0.1263 → 0.1314 |
| `session_churn` | 3.341 | 3.087 | -0.254 | [-1.216, +0.707] | [-0.946, +0.230] | true | 0.1241 → 0.1101 |

严格规则（`B_mean <= 1.05*A_mean` 且 `CI95_low(d_i) > -5.0 ms`）：**4 个场景全部通过（4 / 4）**。上一轮 30min 前基线运行中 `l1_pool_nav_extract` 与 `session_churn` 因基线极小出现的 0.13/0.24ms 正差本轮未复现（本轮差值 CI 均跨 0 且均值为负），说明上一轮的微小正差确属亚毫秒级计时抖动而非准入许可数退化。实验一合计 `errors + setup_errors = 0`，`excluded_samples = 0`。

### 2.2 实验二：许可稀缺过载 A/B（16 许可 A vs 4 许可 B，`l3_long_short_mix`，10 个外层 AB/BA 对）

| 指标 | A（16 许可）均值 | B（4 许可）均值 | 配对差 B−A | 95% t-CI | bootstrap 95% CI |
|---|---:|---:|---:|---|---|
| 轮均 wall (ms) | 403.3626 | 404.2901 | +0.9275 | [+0.6073, +1.2478] | [+0.6521, +1.1743] |
| 短任务 p95 (ms) | 0.1280 | 100.6863 | +100.5583 | [+100.3933, +100.7233] | [+100.4133, +100.6888] |
| 短任务 p99 (ms) | 0.1541 | 100.9422 | +100.7881 | [+100.7043, +100.8720] | [+100.7127, +100.8525] |
| 短操作吞吐 (ops/s) | 80272.4728 | 179.7176 | -80092.7553 | [-88139.4783, -72046.0323] | [-86710.7825, -73355.2395] |

- 错误与排除样本：{"A_total_errors": 0, "B_total_errors": 0, "A_total_excluded_samples": 0, "B_total_excluded_samples": 0}（两侧 errors=0、excluded=0）。
- **两轮独立重复实验结论一致**：许可从 16 收紧到 4 时，请求不被报错丢弃，而是被准入闸真实排队节流；短任务 p95 从约 `0.128ms` 升到 `100.69ms`（上一轮 `0.157ms → 100.80ms`），短吞吐约 `8.03 万 → 180 ops/s`（上一轮 `5.67 万 → 153 ops/s`）。
- **架构解释（不篡改既有 P18 契约）**：项目 P18-01 验收测试（`p18_pool_admission_tests.rs` 的 REST 429 与 MCP `isError:true` 过载测试）明确规定 `wait` 执行期间占用 1 个准入许可、许可满且队列满时其他请求返回 429/错误。因此 100ms 短延迟抬升是**长 `wait(100ms)` 持许可 + 许可配额小于长任务并发数（16 长任务抢 4 许可）**的直接结果，属于计数信号量契约的预期行为而非实现 bug。工程建议是容量配比：当业务含长 `wait` 时，`max_in_flight` 应大于并发长 `wait` 数，或为等待类操作增设专用许可池（未来可选配置项，不在本轮擅改默认语义）。

## 3. 完整 2h（7200s）多档并发工程 soak 实跑

- 原始 JSON：`evidence/p19_perf_final/soak_7200s.json`（大小 313445 字节，SHA-256 `2425cef188c39b8438238d1e076674d5efeabd3dd6f73f5b00124a5bbf612ed7`）。
- 进程起止：本地时间（PST）`2026-12-31 15:39:49` 至 `2026-12-31 17:39:49`（UTC 跨日 `2026-12-31T23:39:49Z` 至 `2027-01-01T01:39:49Z`），外层任务退出码 `SOAK_RC=0`，stderr 文件 **0 字节**。
- 长任务原语说明：经 20s 预冒烟验证，循环内混入回环 HTTP `/slow` 导航在 Windows 上会偶发 `Connection: close` 夹具 TCP `10053/10054` 连接中止噪声；正式 soak 稳态循环的长任务采用 `wait(time_ms=50)`（与预注册 `l3_long_short_mix` 长任务同原语），短任务为 `navigate about:*`/`extract`/`snapshot`/`session_info`/`tab_list` 等真实浏览器池操作，另有独立会话+标签销毁循环。所有 `wait` 与短操作延迟逐操作实测（`Instant` 墙钟毫秒）。

| 指标 | 实测值 |
|---|---|
| `duration_secs_requested` / `duration_secs_actual` | `7200` / **`7200.051470s`**（真实墙钟满 2h） |
| `cycles_completed`（工作单元总数） | `15236109` |
| `operations_attempted` / `operations_completed` | **`37627325` / `37627325`**（恒等成立：attempted == completed + errors） |
| `errors`（失败率） | **`0`**（`0.000000%`；`error_details` 长度 `0`，stderr 0 字节） |
| `concurrency_tiers_planned` / `concurrency_tiers_covered` | `[8, 16, 32]` / **`[8, 16, 32]`** |
| TierGate 最大同时在闸 worker 数 / 池准入 `peak_in_flight` | `32` / `16`（许可上限 16 严格守住） |
| `session_tab_cycles_completed`（完整 4 步会话+标签销毁循环） | **`1522565`**（计划要求 ≥1000，超出三个数量级） |
| 活跃会话：`active_sessions_final` / `max_active_sessions` / `active_sessions_after_cleanup` | `32` / `38` / **`0`**（清理后零残留会话） |
| RSS start / end / peak | 15605760 (14.883 MiB) / 28024832 (26.727 MiB) / 29212672 (27.859 MiB) |
| `rss_growth_bytes`（end − start）与 `rss_slope_bytes_per_hour` | `12419072`（**+11.844 MiB**）/ 斜率 `2286139.95` B/h ≈ **2.180 MiB/h** |
| 句柄采样 `handle_supported` / start / end / peak / growth | `True` / **`82` → `81`** / `145` / **`-1`**（`handle_slope_per_hour=3.350`） |
| `rss_samples` 采样点数（每 5s）与 `window_summaries` 窗口数（每 120s） | `1441` / `60` |

### 3.1 延迟 p95/p99 漂移：必须控制并发档位（原始首末窗字段的同档位复核）

原始 JSON 中的 `short_p95_drift_ms = 9.9551ms`、`short_p95_drift_ratio = 65.46`（以及 `short_p99_drift_ratio = 91.24`）**直接用窗口 0 与窗口 59 相减**：窗口 0（0–120s）的并发档位是 **tier 8**，而窗口 59（7080–7200s）的并发档位是 **tier 32**。在 tier 32 下 32 个 worker 竞争 16 个池许可，短任务需排约 10ms 的许可队列；tier 8 下无许可排队（p95 约 0.15ms）。若把首末窗差直接解释为“运行 2 小时导致退化 65 倍”属于**混淆了并发负载档位的错误归因**。

按 **同档位第 1 轮（0–1h）vs 第 2 轮（1h 后，3600s 后）** 各 10 个 120s 窗口均值做控制变量对照（60 个窗口标签分布实测为 tier 8/16/32 各 20 个窗口，与 6 个 1200s 档位块精确对齐）：

| 并发档位 | 指标 | 第 1 轮块均值 (ms) | 第 2 轮块均值 (ms) | 差值 cycle2−cycle1 (ms) | 比值 cycle2/cycle1 |
|---:|---|---:|---:|---:|---:|
| 8 | 短任务 p95 | 0.1755 | 0.1399 | -0.0356 | 0.7972 |
| 8 | 短任务 p99 | 0.2182 | 0.1776 | -0.0405 | 0.8143 |
| 8 | 长任务 p95 | 51.6433 | 51.4721 | -0.1711 | 0.9967 |
| 16 | 短任务 p95 | 0.1716 | 0.0804 | -0.0913 | 0.4683 |
| 16 | 短任务 p99 | 0.2160 | 0.1066 | -0.1094 | 0.4933 |
| 16 | 长任务 p95 | 51.8831 | 50.5331 | -1.3500 | 0.9740 |
| 32 | 短任务 p95 | 9.9890 | 10.0836 | +0.0946 | 1.0095 |
| 32 | 短任务 p99 | 17.5584 | 17.2126 | -0.3458 | 0.9803 |
| 32 | 长任务 p95 | 72.7452 | 62.9680 | -9.7773 | 0.8656 |

**控制档位后的结论**：相隔 1 小时的同档位重复测量中，tier 8 与 tier 16 的短任务 p95/p99 不升反降（缓存/JIT 预热充分），tier 32 的短任务 p95 比值仅 **1.0095**（差 +0.095ms，1% 以内），长任务 p95 比值均 ≤ 1.0。**在相同并发档位下未观察到随时间增长的延迟劣化趋势**。另按窗口中点小时对所有 60 窗做 OLS 得到的 `short_p95_drift_slope_ms_per_hour = 3.2875` 同样受 8/16/32 档位周期锯齿形状影响，不宜脱离档位单独解读，故上表同档位对照为准。

### 3.2 RSS 曲线分段（诚实报告冷启动预热后的缓慢上升）

| 档位块（20min/块） | 并发档位 | RSS 均值 (MiB) | 块首样本 (MiB) | 块末样本 (MiB) | 块内最大值 (MiB) |
|---|---:|---:|---:|---:|---:|
| 0（0–20 min） | 8 | 23.743 | 14.883 | 24.387 | 24.699 |
| 1（20–40 min） | 16 | 25.070 | 24.504 | 25.418 | 25.676 |
| 2（40–60 min） | 32 | 25.546 | 25.316 | 26.141 | 26.242 |
| 3（60–80 min） | 8 | 26.322 | 26.074 | 26.844 | 26.844 |
| 4（80–100 min） | 16 | 27.037 | 26.816 | 27.367 | 27.367 |
| 5（100–120 min） | 32 | 27.454 | 27.367 | 26.727 | 27.859 |

**内存与句柄的诚实结论**：
- **会话与句柄无泄漏迹象**：150 万次以上会话+标签完整销毁循环后，清理后活跃会话严格为 `0`；Windows 进程句柄数从启动 `82` 到结束 `81`（净变化 `-1`，瞬时峰值 `145` 为并发打开 socket/事件句柄的正常波动）。
- **RSS 无失控暴涨，但存在小幅持续爬升**：启动冷进程（约 14.88 MiB）在前 ~2 分钟内完成 32 线程/32 会话堆与分配器预热升至约 24.5 MiB；此后各 20 分钟块 RSS 均值从约 `23.74 MiB` 缓慢升至 `27.46 MiB`（约每 20 分钟 +0.7 MiB），全样本 OLS 斜率约 `2.18 MiB/h`，2h 总净增（end−start）`+11.84 MiB`。这一量级在 2h 内不构成失控内存爆炸，但也**不能宣称‘RSS 零增长/已证明零内存泄漏’**：小幅线性爬升可能来自分配器 arena 保留/碎片或未达稳态的内部缓存，建议作为后续内存画像（分档位 heap profile）的跟进线索。
- 本次 soak 期间宿主机为 Windows 11 桌面机（非隔离 CI 实验室机器），2h 期间主会话无本地编译/测试并发，外部用户进程状态以 soak 起点进程快照与持续 RSS/CPU 采样为准。

## 4. 治理与质量门不变项

- 本次测量代码基线 `0310bb0` 上独立复跑：`cargo fmt --all -- --check` rc=0、`cargo clippy --workspace --all-targets --offline -- -D warnings` rc=0、`cargo test --workspace --all-targets --offline` **1343 passed / 0 failed / 2 ignored**（105 个结果行）、`run_all.sh` 27 校验器 rc=0、SEC v1.8/v1.9/v1.10/v1.11 `--require-guards` 全 rc=0、`release_gate.py` 与 `probe_release_readiness.py` 均 rc=4。
- `Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json`、SEC v1.0..v1.11、`run_all.sh`/`run_all.ps1` 27 行、`test_registry.json` 56 项 `未执行`、官方 `MUTATIONS` 98 项内容均零改动；`G-P19-1..4` 与母 `AC-00..04` 保持 `achieved=false`。
