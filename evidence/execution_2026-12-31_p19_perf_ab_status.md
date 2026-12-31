# P19-04 性能/稳定性实跑与本地配对 A/B 状态说明（初始未完工记录）

> **收口更新（2026-12-31）**：主会话已在 release 构建下完成两组 AB/BA 交替配对 A/B（实验一 16 vs 64 许可全场景 5 对、实验二 16 vs 4 许可稀缺 `l3_long_short_mix` 10 对）与**真实墙钟 `1800.001s`（30min）工程校准 soak**（`607491` 次尝试、`34` 次回环 `navigation_failed os error 10053` 全部保留未排除）。完整实测与原始数据索引见 **`evidence/execution_2026-12-31_p19_perf_ab_results.md`**（原始文件位于 `evidence/p19_perf_ab/`）。由于**完整 2h（7200s）独占机器 soak 仍未执行**，`P19-04` 继续保持 **`in_progress`**、`G-P19-3` 继续保持 `achieved=false`。以下为初始未完工时点记录，保留作历史追溯。

- 日期：2026-12-31
- 对应正式工作包：`P19-04`（正式 WBS `docs/WBS_Phase19_v1.0.md`，索引 `tests/results/wbs_phase19_index.json`）
- 当前 `scope` / `status`：`fixture_only` / `in_progress`

## 1. 诚实状态声明（不得提前标完成）

1. **完整 2h（7200s）独占机器墙钟工程 soak 尚未执行**。此前阶段只跑过 **120s** 工程校准冒烟（实际 `120.003s`，且同机存在后台 cargo 编译负载），该 120s 校准**绝不冒充** 30min 正式校准或 2h soak，见 `evidence/p18_perf_calibration_report.md`。
2. 独占机器墙钟条件下的正式预注册配对 A/B（计划要求 ≥5 轮、随机化顺序、记录精确测量 commit SHA、报告 95% CI 与 bootstrap 佐证）截至本 WBS 建立时尚未完成正式归档。因此 `P19-04` 初始状态保持白名单合法值 **`in_progress`**，而 `G-P19-3` 保持 `achieved=false, evidence_file=null`。
3. 后续由主会话在收口验证阶段实跑一段**如实标称时长**的工程校准 soak 与 **≥5 轮**本地配对 A/B（包括基于 `--admission-permits` 的准入配置过载 A/B），把原始 JSON、墙钟时长、错误样本（不排除运行期失败）与复算结果补充到本证据或独立实测报告中；若未实际跑满 2h，将**继续明确写明未跑 2h**，绝不修改文字冒充 2h 完成。

## 2. 已具备的测量输入（仅工具链就绪，非实跑完成证明）

- 测量工具：`apps/aiweb-console/src/perf_stats.rs` 与 `apps/aiweb-console/examples/perf_harness/`（场景 `l1_pool_nav_extract`、`l2_http_mixed`、`l3_long_short_mix`、`session_churn`）。
- 预注册配置：`docs/assessment/p18-local-perf-preregistration.json`（`seed=20261231`、`rounds_min=5`、`task_set_sha256=1436b33cf4ea93f6fe0b834fdf4776788ea35dbcfcb236da6c472c0c61c2ea53`、非劣/改善判定公式与运行期失败不排除规则）。
- 过载准入 A/B 参数支持：`perf_harness` 新增 `--admission-permits <N>`（正整数，默认 16），通过 `HeadlessPool::with_admission_config` 设置 `max_in_flight`（其余 `AdmissionConfig` 字段保持默认 256/128/30000ms/30000ms），并在每个场景 JSON 对象中新增 `"admission_permits"` 字段，供对照/实验配置切换复跑。
- 证据边界常量不变：`LOCAL_ENGINEERING_BENCHMARK_ONLY; NOT_FORMAL_ST_EVIDENCE; NOT_AC03_CHROMIUM_COMPARISON`。

## 3. 治理红线

`release_gate.py` 保持 `rc=4`（BLOCKED），`probe_release_readiness.py` 保持 `rc=4`（`BLOCKED`），56 项计划群组测试仍 `未执行`，不创建 `verified_execution.json`，`G-P19-1..4` 全部 `achieved=false, evidence_file=null`。
