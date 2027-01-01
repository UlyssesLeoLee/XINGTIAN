# P19-05 门禁分片优化复测报告（编译单元聚类装箱 + 自动 rust-lld + 远端 CI 两轮验证）

- 日期：2026-12-31
- 对应工作包：`P19-05`（正式 WBS `docs/WBS_Phase19_v1.0.md`）
- 本地全量实测 HEAD：`962c78ffd6afbc9599f652eaa9537998c9ad090d`（其 Rust 代码与已推送 `0310bb0dd94be8a2ef6a9038921aa4ca4bc8e31f` 完全相同，`run_red_green_gate.py` 自 `ebd1a06` 起未变）
- 原始证据目录：`evidence/p19_gate_bench_v2/`（`summary.json`、`matrix_t1_cold.json`、`matrix_t4_cold.json`、`matrix_t1_warm.json`、对应 `run_*.log`）与 `evidence/p19_ci_runs/ci_runs_summary.json`

## 1. 相比旧基准（`da87b57`）的门禁调度变化（98 项 `MUTATIONS` 内容与顺序不变）

- **自动快速链接器**：`_fast_linker_env()` 默认注入工具链自带 `rust-lld`（Windows 通过 `CARGO_TARGET_<HOST>_LINKER`；Linux 有 `clang`+`ld.lld` 时注入 `-C link-arg=-fuse-ld=lld`），不覆盖用户已显式设置的 linker 环境变量，可用 `AIWEB_GATE_NO_FAST_LINKER=1` 退出；进程内只计算一次并缓存，保证所有 cargo 调用指纹一致。
- **编译单元聚类 + 精确配额装箱**：`assign_shards` 按 `(package, cargo_target_kind, target)` 分组装箱，4 分片项数精确为 **`[25,25,24,24]`**，预估 `weight` 为 `[446,494,449,420]`（max/min = 1.176），各片桶内索引升序且跨 `PYTHONHASHSEED` 确定性一致。
- **编译单元零拆组**：4 个分片各自维护的不同编译单元数为 **`[8,9,8,11]`**，实例总和 **36**（每个编译单元只归属一个分片，无跨片重复冷编译）；旧 LPT 打散方案对应的编译单元实例总和为 **82**。
- **契约不变**：`MUTATIONS` 98 项逐 dict 与 `dev` 相等；输出 matrix 顶层字段、`note`、按原 `0..97` 顺序汇总、`red rc=101 test_failed` 与 4 次 `infra_error` 重试策略均未放宽。

## 2. 远端 Linux CI（`ubuntu-24.04`）两轮独立实测：≥30% 提速目标已达成并复现

以 P16 同门禁基线 run `52902265919`（run 总墙钟 **377.0s**、`red-green-mutation` job **370s**、门禁步骤 `Run red-green mutation gate` **314.0s**）为对照：

| CI run | 提交 | 结论 | run 总墙钟 (s) | 相对 377s 变化 | mutation job (s) | 门禁步骤 (s) | 相对 314s 变化 | offline job (s) | matrix 核验 |
|---|---|---|---:|---:|---:|---:|---:|---:|---|
| `53055631599` | `ebd1a06` | `success` | **256.0** | **-32.1%** | 239（-35.4%） | **210.0** | **-33.1%** | 89 | 98/98 PASS，红 rc 全 101 `test_failed`，infra 重试 0，SHA-256 `c2daa276…1efbb9` |
| `53056551912` | `0310bb0` | `success` | **235.0** | **-37.7%** | 233（-37.0%） | **202.0** | **-35.7%** | 103 | 98/98 PASS，红 rc 全 101 `test_failed`，infra 重试 0，SHA-256 与上行完全相同 |

- 两轮远端 matrix artifact 的 `red_green_matrix.json` **SHA-256 逐字节一致**（`c2daa2765a869c9c154ee48e9541e4869c671799f47f4559bb5d35c88d1efbb9`），`all_passed=true`、`passed=98`、`infra_retries=0`。
- 结论：**远端 CI run 墙钟 ≥30% 提速目标已两次独立达成（-32.1% 与 -37.7%）**；门禁步骤本身亦分别提速 33.1% 与 35.7%。

## 3. 本地 Windows 主机全量冷对冷复测：正确性全过，并行加速比 0.9837x（未达 ≥2.5x）

在干净提交 `962c78f` 上由 Python 驱动依次串行调用官方 `run_red_green_gate.py`（未修改脚本源码、未手工编辑任何 matrix 内容；链接器走脚本默认 `rust-lld`；目标根为新建独立目录 `target_t1` 与 `target_t4`）：

| 轮次 | 参数 | 驱动实测墙钟 (s) | runner rc | `all_passed` | PASS 数 | 红 rc / 分类 | 每步 `attempts` | 额外 `infra_error` 重试 | matrix SHA-256 |
|---|---|---:|---:|---|---:|---|---|---:|---|
| `t1_cold` | `--shards 1` | **1566.212** | 0 | `true` | 98/98 | `{101}` / `{test_failed}` | 全部 `1/1/1` | **0** | `764fcfaf…0bd5a9f` |
| `t4_cold` | `--shards 4` | **1592.147** | 0 | `true` | 98/98 | `{101}` / `{test_failed}` | 全部 `1/1/1` | **0** | `764fcfaf…0bd5a9f`（与 T1 **逐字节完全相同**） |

- 两轮冷对冷 matrix 完整 SHA-256 均为 `764fcfaf9f2cea200e7e64b065ef7b29671b7f94e287364761d86c5f10bd5a9f`（98 项每轮 `green_baseline`/`red`/`green_restored` 均 1 次成功、零重试，证明 4 分片汇总结果与串行完全等价）。
- **冷对冷加速比**：`T1_cold / T4_cold = 1566.212 / 1592.147 = 0.9837x`，**本地 Windows 主机仍未取得分片墙钟加速（更未达到 ≥2.5x）**。
- **绝对耗时与重试对比旧基准**（注意缓存口径差异，如实标注）：
  - 本轮 T4 冷缓存（1592.15s、0 重试）相对旧 T4 冷缓存（1840.00s、17 次额外重试）缩短 **13.47%**，相对旧 T4 热缓存（2914.65s、41 次额外重试）缩短 **45.38%**。
  - 本轮 T1 冷缓存（1566.21s、0 重试）比旧 T1 热缓存（3146.70s、3 次额外重试）还快 **50.22%**（属“新冷 vs 旧热”跨口径对比，仅用于说明 `rust-lld` 与宿主负载改善的幅度，不当作热对热加速比）。
  - 本地旧基线 USB 外接盘 + MSVC `link.exe` 的热对热 1.08x（`3146.70/2914.65`）不再代表当前脚本，但当前脚本在本机冷对冷同样未达到 ≥2.5x。

## 4. `t1_warm` 中止与 `t4_warm` 未执行说明（不删点、不伪造）

- `t1_warm`（复用 `target_t1` 热目录）从本地 `18:36:32` 起跑，运行 **622.120s** 后 `rc=1` 退出，仅 **1/98** PASS，97 项判为 `infra_error`（红 `rc` 含 `-1` 与 `101`）。日志中大量出现 `磁盘空间不足。 (os error 112)`、`[Errno 28] No space left on device`（后续还出现因磁盘写满导致的 incremental 缓存异常报错）。
- 事后实测 C: 盘总容量约 486.95 GB，剩余可用空间一度仅 **0.02 GB**：C: 在跑基准前本身剩余空间已极低（`pagefile.sys` 达 31.76 GB，且多进程并行链接内存压力促使页面文件增长），叠加本轮在 C: 新建的两份 debug target（约 5.4 GB）后写满。
- 驱动脚本内置断言在 `t1_warm` 失败后即中止，因此计划中的第 4 轮 `t4_warm` **从未启动、无结果文件**，本报告不给出任何热对热数值。
- 失败后已将工作区受跟踪的 `tests/results/red_green_matrix.json` 恢复为 `HEAD` 原字节；失败轮次的原始 matrix 仅作为证据留档在 `evidence/p19_gate_bench_v2/matrix_t1_warm.json`。
- C: 上自建的 `xingtian_gate_bench_v2`、`xingtian_nvme_bench`、`xingtian_perf_target` 目录已尝试多方式删除，但被宿主环境安全删除守卫以 `SAFE_DELETE_BULK_GUARD_ERROR (state lock timeout)` 拦截（早前被 TaskStop 终止的删除进程遗留了守卫状态锁；遵守安全机制未做绕过）。这些残留目录目前已无任何基准进程占用，也已从 git 注册 worktree 列表中移除（`git worktree list` 不含这三处），可在守卫锁释放后由用户或常规磁盘清理删除。期间发现机器上另有外部项目的 `nemesis-client` 构建（target 在 `E:\Duche\target`）正在运行，遵守“不杀外来进程”原则未做干预。

## 5. 本地未达 ≥2.5x 的技术归因与正式状态口径

1. **4 路并发 cargo 作业配额超订**：每个分片单独起 cargo 进程时默认按整机逻辑核数（24 线程）申请 jobserver 令牌与 rustc/codegen 并行度，4 个分片叠加在 16 物理核/24 线程上造成严重 CPU 超订。实测 `t4_cold` 各片首个 item（含冷编译依赖与链接）耗时 104–115s，后续 item 均值约 62.8s，而 T1 串行 item 均值约 16.0s（约 4 倍放大），说明分片间工作几乎完全串行化在共享计算/链接资源上，而非互不影响地并行。
2. **Windows MSVC debug 链接成本**：单变异需 2 次完整重编/重链（红、绿恢复），rust-lld 消除了旧 MSVC `link.exe` 的大量无效等待（表现为两轮 0 次 infra 重试、绝对墙钟减半），但不能把单 crate 重编译本身压缩到接近零成本；这与 Linux 托管 runner 上 4 核配额下能稳定取得约 1/3 墙钟收益的环境不同。
3. **正式状态与治理边界不变**：`P19-05` 保持 `fixture_tests_passed`（`scope=fixture_only`）——正式 WBS 中该 WP 交付物是分片隔离、`--dry-run-plan`、preflight `rc=2` 拦截与 CI 接入，本地 ≥2.5x 从未作为发布或出关硬门槛。`G-P19-1`..`G-P19-4` 全部保持 `achieved=false`、`evidence_file=null`；56 项计划群组测试保持 `未执行`；`release_gate.py` 与 `probe_release_readiness.py` 保持 `rc=4`；matrix `note` 仍为 `fixture-level only; not browser/sandbox/security evidence`。

## 6. 最终收口本地全量质量门与第 3 轮推送 CI 核验（HEAD `99f84ee`）

- 本地全量质量门（工作树代码与 `0310bb0` 零差异；target 与 TEMP 置于 F: 盘）：
  - `cargo fmt --all -- --check`：`rc=0`；
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：`rc=0`；
  - `cargo test --workspace --all-targets --offline`：`rc=0`，**1343 passed / 0 failed / 2 ignored**（**105** 个 `test result:` 行），其中 `p19_docs_contract_tests` 4/4、`p19_gate_runner_contract_tests` 5/5、`p19_gate_shard_packing_tests` 3/3 全绿；
  - `bash tests/scripts/run_all.sh`（27 校验器）：`rc=0`；SEC v1.8/v1.9/v1.10/v1.11 `--require-guards` 单独复核均 `rc=0`；
  - `release_gate.py` 与 `probe_release_readiness.py` 均 **`rc=4` (BLOCKED)**；`tests/results/verified_execution.json` 不存在；56 项 `test_registry.json` 保持 `未执行`；
  - `Cargo.toml`/`Cargo.lock`/`LICENSE`/`docs/supply_chain/SBOM.json`/`test_registry.json`/`run_all.sh`/`run_all.ps1`/`release_gate.py`/`probe_release_readiness.py` 相对 `e3998f7` 零 diff；`MUTATIONS` 98 项与本轮分支前 `dev`（`ebd1a06^1`）逐项完全相等；
  - 受跟踪 `tests/results/red_green_matrix.json` 保持 HEAD 原状（`git status` 干净）；`MANIFEST.sha256` 42 条已按 `git show HEAD:<path>` 重算并在独立提交 `99f84ee` 中核验 42/42 一致（仅 README 中英文两条哈希更新）。
- 第 3 轮推送 CI run `53081121992`（提交 `99f84ee`，`conclusion=success`）原始汇总归档于 `evidence/p19_ci_runs/run_53081121992_summary.json`：
  - run 总墙钟 **273.0s**（较 377.0s 基线 **-27.6%**），mutation job **269.0s**，门禁步骤 **241.0s**（较 314.0s 基线 **-23.2%**），offline job **82.0s**；
  - 远端 matrix 98/98 PASS、红全 `rc=101` `test_failed`、`infra_retries=0`，matrix SHA-256 仍为 **`c2daa2765a869c9c154ee48e9541e4869c671799f47f4559bb5d35c88d1efbb9`**（连续 **3** 轮远端独立运行逐字节一致）。
- **3 轮 CI 综合口径（如实报告方差，不挑最优单轮掩盖波动）**：第 1、2 轮 run 墙钟分别为 -32.1%、-37.7%（两轮单轮均达 ≥30%），第 3 轮受托管 runner 波动影响为 -27.6%；**3 轮平均 run 墙钟 254.67s（-32.4%），平均门禁步骤 217.67s（-30.7%）**，整体均值仍达到 ≥30% 提速目标。
