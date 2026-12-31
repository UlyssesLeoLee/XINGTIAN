# P19-05 官方 98 项红绿门禁分片全量对比实测报告（三轮全量独占窗口）

- 日期：2026-12-31
- 对应工作包：`P19-05`（正式 WBS `docs/WBS_Phase19_v1.0.md`）
- 被测代码 HEAD：`da87b57`（`merge: wp-p18-p19-docs formal WBS 18/19, capabilities and README`）
- 被测脚本：`tests/scripts/run_red_green_gate.py`（`MUTATIONS` 长度 **98**，条目与顺序未改；官方强度 `run_all.sh` / `run_all.ps1` 与 27 校验器不变）
- 测量机器：Windows 11（MSVC debug 链接），24 逻辑处理器
- 原始证据归档：`evidence/p19_gate_shards_bench/`（`summary.json`、`matrix_run{1,2,3}.json`、`run{1,2,3}.log`）

## 1. 正确性结论：三轮全部 98/98 PASS，红分类零污染

三轮由同一 Python 驱动脚本**串行**依次调用官方 `python -u tests/scripts/run_red_green_gate.py`（未改脚本逻辑、未手工编辑 matrix 内容；每轮跑完由官方脚本自身写出 `tests/results/red_green_matrix.json`，驱动仅备份与计时）：

| 轮次 | 参数 | 缓存口径 | 墙钟 (s) | 返回码 | `all_passed` | PASS 数 | 红 `rc` 集合 | 红分类集合 | 基线/恢复绿 `rc` 集合 | 绿分类集合 | `infra_error` 额外重试总次数 | 总 cargo test 调用次数 |
|---|---|---|---:|---:|---|---:|---|---|---|---|---:|---:|
| Run 1 | `--shards 4` | 分片独立 target 冷缓存 | **1840.00** | 0 | `true` | 98/98 | `{101}` | `{test_failed}` | `{0}` | `{ok}` | 17 | 311 |
| Run 2 | `--shards 1` | 默认单 target 热缓存 | **3146.70** | 0 | `true` | 98/98 | `{101}` | `{test_failed}` | `{0}` | `{ok}` | 3 | 297 |
| Run 3 | `--shards 4` | 分片独立 target 热缓存 | **2914.65** | 0 | `true` | 98/98 | `{101}` | `{test_failed}` | `{0}` | `{ok}` | 41 | 335 |

- “`infra_error` 额外重试总次数”按 `(attempts.red - 98) + (attempts.green_baseline - 98) + (attempts.green_restored - 98)` 精确计算（`run_test_classified` 只对 `infra_error` 重试，非 `test_failed` 的构建/链接/基础设施错误从不计为红或绿）。
- 每轮结束后分片临时 worktree（`mutation_s0..s3`）由 runner 自行清理；`git worktree list` 核验仅剩常驻默认隔离目录 `F:/XINGTIAN_wt/mutation`（`--shards 1` 设计保留）与主工作区。
- 当前仓库 `tests/results/red_green_matrix.json` 与 `matrix_run3.json` 逐字节一致（Run 3 官方原始输出），与 HEAD 已提交版本的 diff 仅为 `attempts` 计数值变化，`all_passed` 与全部判定字段完全一致。

## 2. 墙钟与加速比：如实报告未达 ≥2.5x 目标

- 热对热加速比 `T1_warm / T4_warm = 3146.70 / 2914.65 = 1.08x`（精确 1.0796x），**未达到计划期望的 ≥2.5x，也未达到 1.8x 下限**。
- 即使拿 Run 1 冷分片最优值比较：`T1_warm / T4_cold = 3146.70 / 1840.00 = 1.71x`，同样低于 1.8x。
- 注：Run 3 墙钟（2914.65s）反而高于 Run 1 冷分片（1840.00s），说明本地多进程并发链接与宿主机争用造成的波动远大于“热缓存”带来的收益。以上三次完整实测数据全部如实保留，不做删点、不用重跑择优替换。

## 3. 瓶颈归因（基于实测与代码路径）

1. **并发 MSVC debug 链接风暴与 `infra_error` 重试放大**：
   - 98 项变异集中修改少数核心源文件（`aiweb_core` 的 `lib.rs`/`http_client.rs`/`browser.rs`、`aiweb_ego` 的 `main.rs`/`browser_window.rs` 等）。每次翻转源文件都会使对应 rlib 失效；4 个分片各自在独立 target 目录并行触发 `cargo test -p ... --test <target>`，同时重编译 rlib 并并行链接大型集成测试可执行文件。
   - 实测 `infra_error` 额外重试次数：T1_warm 为 **3** 次，T4_warm 激增至 **41** 次（红 21 次、绿恢复 20 次，总调用 335 次 vs 297 次，**+12.8% 额外测试进程调用**），直接拉长墙钟。这印证了 Windows 下多进程并发链接器/目标目录与杀软扫描争用是主要损耗源，而非测试逻辑本身失败。
2. **宿主机外部负载争用（不杀外来进程）**：
   - Run 3 期间（约 05:22–05:33 采样确认）机器上存在与 XINGTIAN 无关的外部 Rust 工作负载（`pithos-storage --release` 测试构建、`bridge_lifecycle.rs` 编译等），持续占用 CPU、磁盘 I/O 与链接器。遵守“不杀外来进程”纪律未干预，但客观稀释了并行分片的墙钟收益。
3. **静态 LPT 权重只是粗粒度代理，且整分片阻塞收集掩盖尾延迟**：
   - `estimate_mutation_weight` 仅按包权重 + `lib`/`bin` 标记 + target 名长度模 5 生成静态分，4 个分片预估负载为 `447 / 458 / 458 / 446`，看似均衡，但并不等于实测编译+链接耗时。
   - `run_mutations_with_shards` 用 `for fut in futures: fut.result()` 按提交顺序阻塞等待整个分片完成后才批量打印该分片全部日志：实测 Run 3 启动 21 分钟时 `run3.log` 仍只有 4 行分片头（412 字节，0 条 `[PASS]` 落盘），导致外部观察进度失真（不影响 matrix 与退出码正确性），且总墙钟由最慢分片的实际关键路径决定。
4. **单 target 串行天然享受增量复用，而分片按 target 打散削弱了局部性**：
   - `cargo test --test <target>` 每次只要求构建被测的那一个测试二进制，单 target 目录下未请求的其他测试二进制不会重链。
   - LPT 权重中的 `len(target) % 5` 微小扰动把同一包的不同测试目标尽量打散到 4 个分片，每个分片都要各自维护一套 rlib + 测试二进制链接缓存；在链接受限的 Windows 平台上，4 份缓存并不能抵消 4 倍并发链接争用。

## 4. 后续改进方向（本轮不改官方门禁强度与条目）

- CI 已切到 `ubuntu-24.04` `--shards 4`（独立 Linux 托管 runner、独立文件系统与杀软环境），其实际墙钟加速效果将在本次推送后的远端 CI 单独实测记录，**不把本机 Windows 1.08x 外推为 Linux CI 结果，也不预先宣称 CI 达标**。
- 后续若继续优化本地/CI 分片调度（作为独立小改动，不改 98 项变异强度）：
  - 在 matrix 中记录每项变异的实际墙钟耗时，用实测历史均值替代 `estimate_mutation_weight` 静态估计；
  - 改用 `concurrent.futures.as_completed` 或逐条回调实时输出进度（保持最终 matrix 按原 `MUTATIONS` 索引顺序组装，顺序契约不变）；
  - 按 `(package, test_target)` 亲和性分组分配分片，减少每个分片需要重链的测试二进制集合，降低 MSVC 并发链接峰值。

## 5. 治理边界

`release_gate.py` 与 `probe_release_readiness.py` 仍 `rc=4`；56 项计划群组测试保持 `未执行`；`red_green_matrix.json` 顶部 note 仍为 `fixture-level only; not browser/sandbox/security evidence`。本轮对比只验证“`--shards` 调度正确性与全量门禁一致性”，不提升任何 AC/G 门槛。
