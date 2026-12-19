# P1 第二波并行集成执行证据（2026-12-19）

- 文档性质：真实执行记录，非安全验收、非生产放行依据。
- 基线：`dev` @ `6a28a6e`（第一波 6 工作包集成后）。
- 范围：P1 WBS 剩余 7 个工作包（P1-02/06/07/08/11/12/13），完成后 P1 全部 13 个工作包交付。

## 执行方式

两波独立 git worktree + 子代理并行；每个分支完成后由主会话逐个 `git rebase dev` → `git merge --no-ff` 回 `dev`。

| WP | 分支 | commit（rebase 前） | 交付 | rebase |
|---|---|---|---|---|
| P1-02 | `wp-p1-02-dec13` | `485dfdd` | DEC-13 冻结包草案 + DEC-05 备忘录（签署栏留空） | 无冲突 |
| P1-12 | `wp-p1-12-oracle` | `bb3fe5c` | Chromium Oracle 真实引导 + 输出归档 + package-lock | 无冲突 |
| P1-08 | `wp-p1-08-locator` | `3f03f70` | `locator.rs` + 8 集成红测 + 9 单测 | 无冲突 |
| P1-07 | `wp-p1-07-snapshot` | `aae579d` | `snapshot.rs` + 8 集成红测 + 5 单测 | 无冲突 |
| P1-06 | `wp-p1-06-page` | `c585898` | `page.rs` + 7 集成红测 + 10 单测 | **lib.rs 冲突，按字母序解决（保留 locator + page）** |
| P1-13 | `wp-p1-13-trace` | `4847628` | 追踪刷新 + SEC 负例目录（15 类场景） | 无冲突 |
| P1-11 | `wp-p1-11-redgreen` | `f62851b` | 红绿门禁 5→8 项变异 + 3 项新对抗守卫 | 无冲突 |

防串扰：所有 Rust 验证使用 worktree 本地 `CARGO_TARGET_DIR`；主会话集成验证使用独立 `.audit_target`。

## 关键真实结果

### Chromium Oracle（P1-12，environment_dependent → 真实成功）
- `npm install`：rc=0（4 packages）；`npx playwright install chromium`：rc=0（Chromium 141.0.7390.37，148.9 MiB + Headless Shell 91 MiB）。
- `npx playwright test`：rc=0，**2 passed / 0 failed**。
- **主会话在主工作区独立复跑确认**：`npm install` 7s + oracle 2 passed（3.4s），ORACLE_RC=0。
- 边界：oracle 运行真实 Chromium 参考行为，不运行 aiweb-native，不证明引擎兼容。详见 `evidence/chromium_oracle_bootstrap_2026-12-19.md`。

### 红绿门禁扩展（P1-11）
8 项变异在主工作区独立复跑，全部 red rc=101 / green rc=0/0：
A-1 跨租户 drop、A-2 空身份、A-3 Unauthorized→401、B-1 uncertain retry_safe、A-4 越过 barrier、C-1 跨页事件序伪造、C-2 并发快照 diff 静默排序、C-3 过期 locator 复用。
矩阵：`tests/results/red_green_matrix.json`（脚本真实运行生成，GATE_RC=0）。

### 追踪与治理红线（P1-13）
- 56 项群组计划测试逐项对比零差异，status 分布保持 `{'未执行': 56}`。
- `validate_traceability.py` rc=0（157 需求 / 81 控制 / 34+22 case 全未执行）。
- SEC 负例目录为 Fixture 覆盖映射，非安全验收；SSRF/沙箱逃逸/真实网络负例本环境无法执行，如实标注。

## 统一验证（合并后，独立 target）

- `cargo test --workspace --all-targets`：**156 passed / 0 failed**（75 单测 + 11 对抗回归 + 70 集成/红测），2 项 stress fixture 按设计 ignored。
- `cargo clippy --workspace --all-targets -- -D warnings`：rc=0；`cargo fmt --all -- --check`：rc=0。
- `bash tests/scripts/run_all.sh`：**RUN_ALL_RC=0**（fmt、测试、clippy、追踪矩阵、v1.0 WBS、P1 WBS 三套校验器全绿）。
- `release_gate.py`：仍 rc=4（**正确失败关闭**，`verified_execution.json` 不存在）。
- P1 四道门槛按校验器规则保持未达成（无 verified_execution 不得标 achieved）。

## 边界与遗留

- ADR/DEC 全部未签署（草案 `DRAFT_PENDING_SIGNATURE` / `PLANNING_ONLY_*`）；DEC-13 的攻击矩阵与超时 POST 实验、DEC-05 的负载实测仍无真实证据。
- 无真实 DOM/JS/布局/渲染、网络出口、OS 沙箱；公网保持关闭。
- 许可证不一致（LICENSE=MIT vs Cargo.toml=MIT OR Apache-2.0）仍待权利人决策，见 `docs/supply_chain/LICENSE_MATRIX.md`。
- v1.0 WBS 中需要真实浏览器内核/Linux 沙箱/委员会签署的工作包保持阻断，未伪造完成。
- P1 完成不等于 AC-01..AC-04 达成；P2 需真实 Linux 沙箱环境与签署才能解锁 ST/SEC/WPT/PERF。