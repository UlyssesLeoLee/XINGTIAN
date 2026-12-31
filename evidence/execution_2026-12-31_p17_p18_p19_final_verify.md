# P17 / P18 / P19 收口全量独立验证与治理边界证据

- 日期：2026-12-31
- 用户授权依据：`全部按推荐默认，开工后续所有内容`（计划 §12 已记录于 `docs/plans/Post_P16_Development_Plan_v1.0.md`）
- 本轮范围：D-1 路线 A（纯 `std`）推进 P17–P19；D-2 禁自研 TLS/JS、交付 workspace 零第三方 crate；D-3 仅修正许可备忘录事实不代签；D-4 仓库外 DEC-02/03 POC 并归档证据；D-5 `CODEOWNERS` 与手动沙箱尖刺 workflow；D-6 `aiweb-headed` 冻结薄壳 lib 化；授权可选项（12 份 ADR 草案、P19-03 会话状态导出、路线 B/C 预研文档、A/B 与工程校准 soak 实跑）。
- 分支纪律：只推 `dev`，不动 `main`（远端 `b087c5e`）与 `v0.14.0` 标签，不新建 tag/Release。

## 1. 代码与文档合并链（全部 `--no-ff` 合回 `dev`，特性分支保留、临时 worktree 已清理）

- P17 收口及官方 98 项门禁与 MANIFEST：已推 `origin/dev` 至 `e3998f7`。
- P18 六个正式工作包（`P18-01`..`P18-06`，其中 `P18-04` 含 GUI S2+S3）合并提交：
  - `c6b3d31`（准入与截图预算，merge `7a72b64`）
  - `2423379`（事件游标与有界长轮询，merge `32ddd00`）
  - `8855ecf`（MCP outputSchema 与注解，merge `476ea59`）
  - `cfc4332`（有预算外链 CSS，merge `c24848b`）
  - `2ccc678`（GUI S2 `--lib` 解耦，merge `6d63b6d`）
  - `3de76f1`（GUI S3 chrome 几何规则与渲染分段，merge `41826b9`）
  - `2a5ff92`（性能工具链 `perf_stats` + `perf_harness`，merge `9daaada`）
- P19 编码与预研包：
  - `9b3b185`（只收紧策略钩子链，merge `67c549d`）
  - `1e3b055`（路线 B/C 预研文档，merge `cf7dfad`）
  - `021e823`（WebDriver 静态补缺与元素截图，merge `bdabe31`）
  - `4776222`（有界会话状态导出/恢复，池 op 33 / MCP 31，merge `22b2489`）
  - `ec0a138` + `84346ee`（门禁 `--shards` 调度层，merge `68ce5a3`）
  - `eac8182`（`perf_harness --admission-permits` 参数）+ `e3dfcdd`（P18/P19 正式 WBS、能力矩阵与 README 更新，merge `da87b57`）
  - `5614ae0`（官方 98 项三轮全量分片对比 matrix 与瓶颈证据）
- 治理交付物：12 份新增 ADR 草案（`docs/adr/ADR-RED-001/002/003/005/006` 与 `ADR-DD-001..005/009/010`）全部 `status: DRAFT_PENDING_SIGNATURE` 且签署栏空白；当前 `docs/adr/` 下 **17** 份 ADR 文件全部未签署。`LICENSE_DECISION_MEMO.md` 修正为 5 个 crate `license.workspace = true`、5 个 0.1.0 包、SBOM 5 组件的事实基线，仍为 `DRAFT_PENDING_OWNER_SIGNATURE`、未代签，`LICENSE`/`Cargo.toml`/`Cargo.lock`/`SBOM.json` 未改。`evidence/poc_dec02_dec03/` 归档 D-4 仓库外 POC 全部报告与日志（POC 报告本身亦未签署）。

## 2. 最终收口树本地全量验证（主会话独立实测，非子代理自报）

- 独立 target：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/final-p19-verify`。
- `cargo fmt --all -- --check`：`rc=0`。
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：`rc=0`。
- `cargo test --workspace --all-targets --offline`：`rc=0`，`statuses={'ok'}`，**1331 passed / 0 failed / 2 ignored**，共 **104** 个 `test result:` 结果行。
  - 测试数对账：P17 收口为 1243 passed / 88 结果行；P18/P19 净增 88 个 passed（工具链/准入/长轮询/MCP/CSS/外链/状态导出/策略钩子/WebDriver/门禁契约/文档契约测试，扣除计数调整）与 16 个结果行，合计 1331 / 104（中途 `68ce5a3` 基线曾为 1323/102，随后补入契约测试后为 1331/104）。
- `bash tests/scripts/run_all.sh`：**`RUN_ALL_RC=0`**（27 个离线校验器全部通过，脚本 27 行校验器清单与 `run_all.ps1` 均未改）。
- SEC `--require-guards` 严格守卫磁盘解析：`validate_sec_catalog_v18.py`、`validate_sec_catalog_v19.py`、`validate_sec_catalog_v110.py`、`validate_sec_catalog_v111.py` **全部 `rc=0`**；`SEC v1.0..v1.11` 文件本身未改。
- 出关负断言：
  - `python tests/scripts/release_gate.py` → **`rc=4`**（输出明确合成 fixture 非出关证据）；
  - `python tests/scripts/probe_release_readiness.py` → **`rc=4`**（`BLOCKED`）；
  - `tests/results/verified_execution.json` **不存在**；`tests/results/test_registry.json` **56 项**全部保持 **`未执行`**；
  - `G-P17-*`、`G-P18-1..4`、`G-P19-1..4` 与母 WBS `AC-00..AC-04` 全部 `achieved=false`。
- 受保护文件核验：`git diff e3998f7 HEAD -- Cargo.toml Cargo.lock LICENSE SBOM.json */*/Cargo.toml apps/*/Cargo.toml tests/results/test_registry.json tests/scripts/run_all.sh tests/scripts/run_all.ps1` 为空（5 包 workspace 依赖零第三方 crate 保持）；`Cargo.lock` 规范化 git blob 与基线一致（`868604b5...`）。

## 3. 官方 98 项红绿门禁全量分片对比（P19-05）

- 三轮同 HEAD（`da87b57`）官方脚本全量运行均 `rc=0`、`all_passed=true`、**98/98 PASS**、红 `rc={101}` 且分类 `{test_failed}`、基线/恢复绿全 `rc=0`：
  - Run 1 `--shards 4` 分片冷 target：**1840.00s**（infra 额外重试 17 次）；
  - Run 2 `--shards 1` 默认热 target：**3146.70s**（infra 额外重试 3 次）；
  - Run 3 `--shards 4` 分片热 target：**2914.65s**（infra 额外重试 41 次）。
- 热对热加速比 **1.08x**（冷分片对热串行 1.71x），**未达到 ≥2.5x 目标**；完整瓶颈归因（Windows MSVC 并发链接争用、`infra_error` 重试放大、外部 `pithos` 构建负载、静态 LPT 权重与整分片 `fut.result()` 阻塞收集、测试目标打散）见 `evidence/execution_2026-12-31_p19_gate_shards_bench.md` 与 `evidence/p19_gate_shards_bench/`。
- `MUTATIONS` 仍为 98 项且内容顺序与基线逐项相等；`bin:true` 为 0、`--lib` 条目为 #55/#59/#60；提交仓库的 `tests/results/red_green_matrix.json` 为 Run 3 官方原始输出。

## 4. P19-04 配对 A/B 与 30min soak 实跑结论（未冒充 2h）

- release 二进制（SHA-256 与源码 commit `5614ae0...` 记录于 `ab_results.json`），固定种子 `20261231`、`task_set_sha256=1436b33c...` 与预注册一致，AB/BA 交替顺序，`excluded_samples=0`：
  - 实验一（16 vs 64 许可，全场景 5 对）：`l2_http_mixed`、`l3_long_short_mix` 轮 wall 满足预注册非劣；`l1_pool_nav_extract`（+0.131ms）与 `session_churn`（+0.243ms）绝对差极小且 CI 跨 0，但严格 1.05 相对比率略超，如实判 `false` 并分析原因。全部 40 场景次运行错误为 0。
  - 实验二（16 vs 4 许可稀缺，`l3_long_short_mix` 10 对）：短任务 p95 `0.15689ms → 100.803ms`（配对差 95% CI `[100.50, 100.79]`），吞吐 `56744 → 153 ops/s`，`errors=0`——证明背压节流不报错，同时暴露纯 `wait(100ms)` 持许可挤占短任务延迟的架构改进点。
- soak：真实墙钟 **`1800.001s`**（请求 1800s），`cycles_completed=347819`，尝试 `607491`、完成 `607457`、`errors=34`（全部为 `navigation_failed` `os error 10053` 回环连接中止，失败率 `0.00560%`，全部保留未剔除）；RSS 8.250→12.695 MiB（峰值 13.012 MiB，后半段均值仅比前半段高 0.719 MiB），清理后活跃会话 `0`。
- 原始证据：`evidence/execution_2026-12-31_p19_perf_ab_results.md` 与 `evidence/p19_perf_ab/`（`ab_results.json`、`soak_1800s.json`、`raw_json.zip` 30 个原始 JSON 无损压缩且 SHA-256 预先核验）。
- **完整 2h（7200s）独占机器 soak 尚未执行**，因此 `P19-04` 维持 `in_progress`、`G-P19-3` 维持 `achieved=false`。

## 5. CI 实测（远端 GitHub `ubuntu-latest`，两 job 并行）

- P17 基线 CI（run `52946619373`，SHA `e3998f7`，首次拆双 job）：`offline-rust-tests` **58.0s**，`red-green-mutation` **330.0s**，run 总墙钟 **335.0s**（vs P16 基线 `377.0s` 降幅 **11.1%**，首次拆 job 未达 30%）。
- P18/P19 首轮 `--shards 4` CI（run `52976398754`，SHA `5614ae0`，两 job 均 `conclusion=success`）：
  - `offline-rust-tests`：**91.0s**（2026-12-31T13:51:18Z → 13:52:49Z，`run_all.sh` 步骤本身 65s）。
  - `red-green-mutation`：**339.0s**（13:51:14Z → 13:56:53Z），其中 `Run red-green mutation gate`（`--shards 4`）步骤 **321.0s**（13:51:30Z → 13:56:51Z）。
  - run 总墙钟：13:51:12Z → 13:56:54Z = **342.0s**（较 P16 `377.0s` 降幅 **9.3%**，较 P17 `335.0s` 略增 7s；**≥30% 目标在本轮未达成，如实报告**）。
  - 缓存根因核查：通过 `/actions/caches` API 确认 `red-green-mutation-Linux-cb62ae...` 键创建于 P17 时期（10:23:06Z，223MB），本次 run 在 `13:51:27Z` 恢复该旧缓存，`Post Cache` 仅 0s（键已存在不覆盖），因此缓存中只有旧的单 target `.mutation_target` 而没有 `s0..s3` 子目录，导致每次 CI 分片 target 都冷编译。
  - 修复：本提交将 `ci.yml` 的 mutation 缓存键升级为独立命名空间 `red-green-mutation-shards4-v1-${{ runner.os }}-${{ hashFiles('Cargo.lock') }}`（restore-keys 同步），使 `.mutation_target/s0..s3` 可被保存与恢复。
- 后续最终 HEAD 的 CI run（含 `shards4-v1` 冷/热缓存两跑）结果在最终推送完成后追加记录于本文件第 6 节，远端 matrix artifact 同步核对 98/98 PASS。

## 6. 最终推送后 CI 复核（`shards4-v1` 新缓存命名空间两轮全量实测）

两轮均使用修复后的缓存键 `red-green-mutation-shards4-v1-Linux-cb62ae4...`，两 job 全部 `conclusion=success`，远端上传的 `red-green-matrix-<run_id>` artifact 经独立下载解压核验：`all_passed=True`、`total=98`、`passed=98`、红 `rc=101` 且分类 `test_failed`。

| Run ID | HEAD SHA | 分片 target 缓存口径 | `offline-rust-tests` job 墙钟 | `red-green-mutation` job 墙钟 | 其中 `--shards 4` 门禁步骤 | `Post Cache` 步骤 | run 总墙钟 | 相对 P16 基线 377.0s |
|---|---|---|---:|---:|---:|---:|---:|---:|
| `52983160514`（Run B） | `3a32ce709e3a2e2f84ed727958372c550666d606` | 新键首轮冷分片 target（无 restore 命中，`Cache` 步骤 0s；跑完 `Post Cache` 9s 写入 597,148,092 字节新缓存） | 101.0s | **258.0s** | **229.0s** | 9.0s | **269.0s**（14:37:27Z→14:41:56Z） | **−28.7%**（最接近但未严格达 30%） |
| `52984047840`（Run C，MANIFEST 提交） | `54a974859396350521937e17e5b99958224b7b28` | 命中 `shards4-v1` 热分片缓存（`Cache` 恢复 8s；`Post Cache` 1s 确认键已存在跳过） | 102.0s | **355.0s** | **330.0s** | 1.0s | **363.0s**（14:43:33Z→14:49:36Z） | **−3.7%**（未达标） |

**诚实结论与波动分析**：
- 三轮 `--shards 4` CI（Run A 旧缓存 342.0s、Run B 冷分片缓存 269.0s、Run C 热分片缓存 363.0s）**全部通过全部门禁与 98/98 变异红绿测试**，但 CI 墙钟在 **269s–363s** 区间大幅波动：热缓存 Run C 的门禁步骤（330s）反而比冷分片 Run B（229s）慢 101s，说明 **GitHub `ubuntu-latest` 托管机（4 vCPU、共享云实例邻居噪声）上 4 个分片同时编译/测试的 CPU 争用与宿主邻居调度噪声**对墙钟起主导作用，缓存热/冷不是唯一决定因素（Run C 恢复缓存还需额外 8s 下载解压 597MB）。
- `offline-rust-tests` 在 P18/P19 为 **91–102s**（`run_all.sh` 步骤 65–75s），高于 P17 首次拆 job 时的 **58s**（run_all 步骤同阶段），与本阶段测试规模从 1243 增至 1331、源码/校验数据增加有关。
- 因此 P17-04a 设定的“CI 墙钟降幅 ≥30%”目标：**最低一轮 269.0s 对应 28.7%（接近但未达），最终 MANIFEST HEAD 一轮 363.0s 对应 3.7%，整体判定未稳定达成 30%**。我们不挑选最好的一次冒充稳定达标，三轮原始数据完整呈现。并行双 job 架构与 45/60min 超时余量均工作正常，每次推送的所有门禁均全绿。
- 本文件第 6 节补充与文档同步提交推送后触发的后续 CI run 结果，由主会话在最终交付回复中另行报告确认 `conclusion=success`（不再回改本文件，避免无限追加提交）。

## 7. 仍需人类本人完成的边界事项

1. **许可决策签署（D-3）**：需 owner 本人在 `docs/supply_chain/LICENSE_DECISION_MEMO.md`（选推荐 A 纯 MIT）签署后，代理才能按签署结果同步 `Cargo.toml`/`Cargo.lock`/`SBOM.json`/`LICENSE`；在此之前许可差异保持 documented pending，代理不代签、不擅改。
2. **ADR/DEC 委员会签署**：`docs/adr/` 下 17 份 ADR、`Post_P16_Development_Plan_v1.0.md`、`P20_Engine_Route_ADR_Preparation.md`、P17–P19 WBS 文档与 POC 报告均保持 `DRAFT_PENDING_SIGNATURE` 或 `DRAFT_PENDING_OWNER_SIGNATURE`，签署栏空白。
3. **GitHub 网页治理配置**：`p0-release` Environment 与 required reviewers、分支保护（使 `.github/CODEOWNERS` 生效）需管理员在 GitHub 网页配置（本轮 API 曾核实 environments 为空，代理未代设）。
4. **手动 Linux 沙箱尖刺触发限制**：`.github/workflows/sandbox-spike.yml` 仅监听 `workflow_dispatch`，脚本 `tests/scripts/linux_sandbox_spike.sh` 已通过本地 `bash -n` 语法检查与非 Linux `skipped_non_linux` JSON 自测，但未冒充跑过 Linux 托管结果。GitHub 通常要求 `workflow_dispatch` workflow 文件存在于默认分支（本仓库默认分支为 `main`，本轮明确不改 `main`），因此该文件仅存在于 `dev` 时在 UI/API 上可能不可 dispatch；如需触发需人类决定是否合入默认分支或在 GitHub 允许的条件下操作。
5. **未达出关条件**：`release_gate` 保持 `rc=4`，56 项保持 `未执行`，无 JS/WebSocket/HTTPS-TLS/OS 沙箱/WAL 持久审计，2h soak 未执行，P19-05 本地热对热加速比 1.08x 未达 2.5x。
