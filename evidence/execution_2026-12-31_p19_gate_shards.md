# P19-05 红绿门禁跨 worktree 分片并行（`--shards`）执行证据

- 工作包：`P19-05`（Scale S6-C2，`docs/plans/Post_P16_Development_Plan_v1.0.md` §7.1 / §8.1 / §10.2）
- 分支与 worktree：`wp-p19-gate-shards` @ `F:/XINGTIAN_wt/p19-gate-shards`
- 基线 HEAD：`cf7dfad3a037dde292ae6139744ffe26d07ea637`（`dev`）
- 交付范围：`tests/scripts/run_red_green_gate.py`、`.github/workflows/ci.yml`、
  `apps/aiweb-console/tests/p19_gate_runner_contract_tests.rs`（Cargo 自动发现，未改 `Cargo.toml`）与本文件。
  未 push，未改 `MANIFEST.sha256`，本分支 `tests/results/red_green_matrix.json` **零改动**。

## 1. `MUTATIONS` 不变性与 `dev` 对比

- 用 `git show dev:tests/scripts/run_red_green_gate.py` 与当前改后脚本分别经 `importlib` 加载，
  断言 `m_dev.MUTATIONS == m_ours.MUTATIONS` 结果为 **`True`**（长度 `98`，顺序与每个 dict 的
  `file`/`fixed`/`mutant`/`test`/`target`/`lib`/`package` 等全部键值逐项相等）。
- 全量 `preflight_mutations(REPO, MUTATIONS)` 在干净沙箱 repo（HEAD 含本 WP 提交）实测返回 **`[]`（0 错误）**。
- `MUTATIONS` 中名称字段为 `"defect"`（脚本内无 `"name"` 键）；`--dry-run-plan` JSON 的
  `"mutation_order"` 与每 shard 的 `"names"` 均取 `m["defect"]`。

## 2. CLI 参数表

| 参数 | 类型/默认值 | 行为 |
|---|---|---|
| `--shards N` | `int`，默认 `1` | `N < 1`（如 `0`、`-3`）打印错误到 stderr 并返回 `rc=2`，**不写源文件、不写 matrix、不建 worktree**。`N == 1` 顺序执行 `0..97`，默认 worktree 路径 `WT`、默认 target_dir `<ROOT>/.mutation_target`、`note` 与全部顶层字段保持原契约。`N > 1` 用 `ThreadPoolExecutor(max_workers=N)` 并行跑 N 个 shard，shard 内部按升序串行跑分配到的变异。 |
| `--dry-run-plan` | flag，默认关闭 | **纯只读**：打印分片计划 JSON 到 stdout 后立即 `rc=0` 退出；不 sync worktree、不跑 cargo、不写 matrix、不修改任何文件。输出含 `shards`（每项含 `shard`/`indices`/`names`/`worktree`/`target_dir`/`weight`/`count`）、`num_shards`/`shard_count`、`total`/`total_mutations`（98）、`mutation_order`（98 项 `defect` 原顺序列表）。 |
| `--worktree-root <dir>` | 可选路径，默认 `None` | 非默认时 shard worktree 为 `<worktree_root>/<WT.name>_s{k}`（`--shards 1` 显式传入时为 `<worktree_root>/<WT.name>`，其中 `WT.name` 即 `mutation`）。缺省保持原 sibling `mutation` 定位逻辑（仅 shard>1 时同 sibling 下 `mutation_s{k}`）。 |
| `--target-root <dir>` | 可选路径，默认 `None` | 非默认（或 `shards>1`）时 target_dir 为 `<target_root>/s{k}`；`shards>1` 缺省 `<ROOT>/.mutation_target/s{k}`；`shards=1` 缺省严格保持 `<ROOT>/.mutation_target` 原路径字符串。 |

`.github/workflows/ci.yml` 中 `red-green-mutation` job 的运行步骤已改为
`run: python3 tests/scripts/run_red_green_gate.py --shards 4`，其余 job、缓存路径 `.mutation_target`（覆盖 `s0..s3`）与归档步骤未动。

## 3. 参数化重构与核心函数签名

模块级 `WT` / `ENV` / `ROOT` 保留定义供旧外部 import 兼容，内部执行路径一律使用显式不可变上下文 `ShardContext`，
worker 线程绝不写 `rg.WT` 或 `rg.ENV`：

- `@dataclass(frozen=True) class ShardContext: wt: pathlib.Path; target_dir: pathlib.Path; branch: str = ""`
- `cargo_target_kind(unit_bin=False, unit_lib=False)`（未改，精确返回 `--lib`/`--bin`/`--test`）
- `run_test(test, target=TEST, package="aiweb-core", unit_bin=False, unit_lib=False, ctx: ShardContext | None = None)`
  - `ctx` 非空：`cwd=ctx.wt`，`env=dict(os.environ, CARGO_TARGET_DIR=str(ctx.target_dir))`；`ctx is None` 走旧 `WT`/`ENV` 回退。
  - 命令拼装沿用 S2/S3 原逻辑：`cargo test -p <package> <--lib|--bin|--test> [<target>] -- --exact <test>`（`--lib` 不加位置 target）。
- `run_test_classified(test, target=TEST, package="aiweb-core", attempts=4, delay_s=1.5, unit_bin=False, unit_lib=False, ctx: ShardContext | None = None)`：原 4 次 infra 重试与三分类逻辑不变，透传 `ctx`。
- `run_one_mutation(m, ctx: ShardContext | None = None)`：`path = (ctx.wt if ctx else WT) / m["file"]`，完整 `green baseline -> mutant red -> finally byte-exact restore -> restored green`，返回 `(entry, ok, logs)` 结构与原字段完全一致。
- `sync_isolated_worktree(repo_root: pathlib.Path = ROOT, wt: pathlib.Path = WT, branch: str = "", ref: str = "HEAD") -> None`
  - 默认 `branch=""` 使用 **`git worktree add --detach <wt> <ref>`**（`ref` 为调用 repo 的 `git rev-parse HEAD`），不删除、不抢占 `wp-redgreen-audit` 分支，无残留分支名冲突；只有显式传非空 `branch` 才走原 `-b` 分支逻辑。
- `estimate_mutation_weight(m) -> int`、`assign_shards(mutations, n: int) -> list[list[int]]`、`shard_paths(...)`、`build_shard_plan(mutations, shards, worktree_root=None, target_root=None) -> dict`（全部为纯函数、零 I/O）。
- `run_mutations_with_shards(mutations_or_indices=None, shards=1, worktree_root=None, target_root=None, matrix_path=None, *, indices=None, repo_root=ROOT) -> tuple[int, dict | None]`
  - 接受 mutation dict 列表（默认 `MUTATIONS`）或 `MUTATIONS` 原始 int 索引列表；`matrix["mutations"]` 按传入索引顺序（正式 `main()` 传完整 `MUTATIONS` 即 `0..97` 全局顺序）汇总，返回 `(rc, matrix_dict)`。
  - `main(argv=None)` 使用 `argparse` 解析参数并调用上述函数。

## 4. 全量 preflight 前置门禁与 rc=2 行为

1. 任何变异执行前，主线程先把所有 shard worktree 同步到调用 repo 当前 HEAD（detached）。
2. 对**每个** shard worktree 运行完整 `preflight_mutations(ctx.wt, mutations)`（检查目标文件存在、`fixed` 非空且异于 `mutant`、LF 规范化后 `fixed` 恰好出现 1 次）。
3. 汇总错误数 > 0（或任一 worktree 同步失败）时：立即在 stderr 打印全部错误并返回 `rc=2`；**不执行任何 cargo 测试、不改任何源文件、不写 matrix**；`finally` 中只清理本次已同步的分片 worktree（`git worktree remove --force <path>` + `git worktree prune`）。
4. 清理范围纪律：`--shards 1` 且默认 `worktree_root=None` 时保持原行为保留 `mutation` worktree（下次运行开头会先移除再重建，CI 重复运行安全）；`shards > 1` 或显式 `worktree_root` 的分片 worktree 在结束后清理。target_dir（`.mutation_target/s{k}`）位于 `ROOT` 下而非分片 worktree 内部，故清理 worktree 不会删掉 cargo 编译缓存。

## 5. LPT 装箱算法说明

`assign_shards(mutations, n)` 为确定性贪心 LPT（Longest Processing Time first）：

- 静态权重：`base(package)`（`aiweb-core`=12，`aiweb-console`=18，`aiweb-ego`=20，`aiweb-headed`=14，缺省 12）+ unit kind 附加（`lib` +8，`bin` +4，普通 `--test` +0）+ `len(target) % 5` 确定性小权重使不同回归测试二进制均匀交错。
- 排序键 `(-weight, original_index)`（同权重按原始索引升序，无哈希随机性）。
- 依次把条目分配给当前累计权重最小的 shard（负载并列选 shard 索引最小者）。
- 装箱完成后每个 shard 的 `indices` 重新按升序排列；shard 内部按升序串行执行，主线程最终按全局原始位置 `0..N-1` 汇总写入 `matrix["mutations"]`。
- 实测计划分布：`shards=1` 为 `[0..97]`（`count=98`）；`shards=4` 各 shard `count` 为 `[24, 25, 25, 24]`、权重和为 `[447, 458, 458, 446]`（高度均衡，且不同 package/crate 分散到各片而非前段全是一个重 crate）；`shards=8` 各 shard `count` 为 `[12, 13, 13, 12, 12, 12, 12, 12]`。

## 6. 沙箱隔离实测（小规模真实分片并行冒烟）

隔离方法：
- `git clone --no-hardlinks --local F:/XINGTIAN_wt/p19-gate-shards F:/XINGTIAN_wt/p19_shard_sandbox/repo`，
  fetch 本分支提交并 checkout `test-br`，HEAD = `963f2a52718bee708523458fd71b3277e98d8f93`，工作区干净。
- 沙箱内模块 `ROOT = F:\XINGTIAN_wt\p19_shard_sandbox\repo`，默认 `WT = F:\XINGTIAN_wt\p19_shard_sandbox\XINGTIAN_wt\mutation`，
  默认 `ENV["CARGO_TARGET_DIR"] = F:\XINGTIAN_wt\p19_shard_sandbox\repo\.mutation_target` —— 全部落在沙箱内。
- 冒烟驱动位于仓库外 `F:/XINGTIAN_wt/p19_shard_driver.py`（设 `CARGO_NET_OFFLINE=true`、`CARGO_BUILD_JOBS=4`），
  显式传沙箱下的 `worktree_root`/`target_root` 与独立临时 `matrix_path`；原始结果落盘 `F:/XINGTIAN_wt/p19_shard_smoke_result.json`，日志 `F:/XINGTIAN_wt/p19_shard_smoke.log`。
- 未在 `F:/XINGTIAN` 或本开发 worktree 直接跑真实分片主流程；主工作区 `F:/XINGTIAN_wt/mutation`（分支 `wp-redgreen-audit` @ `938f3e2`）与 `.mutation_target` 全程未触碰。

实测结果：
- 沙箱 CLI `--shards 4 --dry-run-plan`：`rc=0`、4 片 `count=[24,25,25,24]`、matrix SHA-256 前后不变。
- 负样本 preflight（把 `fixed` 改成不存在的片段，2 shards 调用 `run_mutations_with_shards`）：返回 **`rc=2`**、`matrix` 返回为 `None`、matrix 文件未生成、分片 worktree 全部清理（`git worktree list` 仅剩沙箱主 repo 1 行）。

8 项代表性子集（原始索引 `[0, 20, 50, 54, 58, 61, 84, 90]`，覆盖 `aiweb-core`/`aiweb-console`/`aiweb-ego`，含 `--lib` 的 idx 54 与 58，以及 6 个普通 `--test` target）：

| 原始 idx | 包 / cargo_mode | 分片并行 `shards=4`（rc 红/绿, 分类, attempts G/R/G'） | 串行 `shards=1`（rc 红/绿, 分类, attempts G/R/G'） | 两边 `passed` |
|---|---|---|---|---|
| 0 | aiweb-core / `--test` | 101 / 0,0 `test_failed` (1/1/1) | 101 / 0,0 `test_failed` (1/2/1) | True / True |
| 20 | aiweb-console / `--test` | 101 / 0,0 `test_failed` (1/1/1) | 101 / 0,0 `test_failed` (1/1/1) | True / True |
| 50 | aiweb-ego / `--test` | 101 / 0,0 `test_failed` (1/2/2) | 101 / 0,0 `test_failed` (1/1/2) | True / True |
| 54 | aiweb-console / `--lib` | 101 / 0,0 `test_failed` (1/1/1) | 101 / 0,0 `test_failed` (1/2/2) | True / True |
| 58 | aiweb-console / `--lib` | 101 / 0,0 `test_failed` (1/1/1) | 101 / 0,0 `test_failed` (1/2/1) | True / True |
| 61 | aiweb-core / `--test` | 101 / 0,0 `test_failed` (1/1/2) | 101 / 0,0 `test_failed` (1/2/2) | True / True |
| 84 | aiweb-core / `--test` | 101 / 0,0 `test_failed` (1/2/1) | 101 / 0,0 `test_failed` (1/1/1) | True / True |
| 90 | aiweb-ego / `--test` | 101 / 0,0 `test_failed` (1/1/2) | 101 / 0,0 `test_failed` (1/2/2) | True / True |

注：表中 G/R/G' 为 green_baseline / red / green_restored 的尝试次数；少数 `attempts=2` 是冷编译/链接阶段的瞬时 `infra_error` 被原 4 次重试机制自动吸收，**所有最终红均为 `rc=101` 且 `red_classification="test_failed"`，绿 baseline/restored 均 `rc=0` 且 `ok`**。

- 冷 target 目录墙钟对照：`shards=4` **284.04s** vs `shards=1` **669.11s**（8 项小子集含大量一次性冷编译开销，墙钟比约 2.35x；完整 98 项的 `--shards 1`/`--shards 4` 墙钟加速比与正式 matrix 由主会话合并收口在独占机器墙钟统一实测，本分支不虚报 98 项全量加速比）。
- 一致性断言全部成立：
  - 两组 `all_passed=True`、`rc=0`，`matrix["mutations"]` 顺序与输入子集索引 `[0, 20, 50, 54, 58, 61, 84, 90]` 完全一致（`defect` 顺序一致）。
  - 两组每条的 `defect`/`package`/`cargo_mode`/`target`/`passed`/`red_mutant_rc`/`red_classification`/`green_baseline_rc`/`green_restored_rc` **逐项相等**（`core_fields_identical=True`）。
  - 两组 matrix 原有顶层 key 集合完全相同（`all_passed`/`classification`/`date`/`document_id`/`method`/`mutations`/`note`），`note` 格式与原契约逐字一致。
  - 8 项涉及的全部源文件 SHA-256 运行前后完全一致（`byte-exact` 恢复）；模块全局 `rg.WT` 与 `rg.ENV` 未被改动；结束后沙箱 `git status --porcelain` 为空、无残留分片 worktree 注册；沙箱 `tests/results/red_green_matrix.json` SHA-256 未变。

## 7. 本 worktree 自测结果

- `python3 -m py_compile tests/scripts/run_red_green_gate.py`：通过（rc=0；随后已清理产生的 `__pycache__`）。
- 契约测试（只调用 `--dry-run-plan` 或非法 `--shards`，绝不调用真实变异）：
  `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p19-gate-shards CARGO_BUILD_JOBS=6 cargo test -p aiweb-console --test p19_gate_runner_contract_tests --offline`：
  **5 passed; 0 failed**（默认与 `--shards 1` 覆盖 `0..=97` 且无重复遗漏、matrix SHA-256/字节/mtime 不变；`--shards 4` 两两不交并集完整且每片 24–25 项；`--shards 8` 两次 stdout 完全一致且覆盖完整；`--shards 0` 与 `-3` 返回 `rc=2` 且 matrix SHA-256 不变；`mutation_order` 与固化的 `dev` 98 项 `defect` 顺序数组逐一相等且与各 shard `indices`/`names` 交叉一致）。
- `cargo clippy -p aiweb-console --all-targets --offline -- -D warnings`：rc=0。
- `cargo fmt --all -- --check`：rc=0（仅格式化新增 rs 测试文件，`git status` 确认未触碰其他 rs 文件）。
- `cargo test -p aiweb-console --all-targets --offline`：全部测试套件 `test result: ok`、`0 failed`。
- 27 个 `tests/scripts/validate_*.py`：逐一运行，**27/27 rc=0**（脚本数仍为 27）。
- `python3 tests/scripts/release_gate.py`：**rc=4**（符合加固后 BLOCKED 预期，未放行）。
