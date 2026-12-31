# P17-03 `aiweb-ego`/`aiweb-headed` lib 化去 `#[path]` 与冻结壳定位执行证据

- 工作树：`F:/XINGTIAN_wt/p17-gui-lib`（独立 git worktree，未触碰主工作区 `F:/XINGTIAN`）
- 分支：`wp-p17-gui-lib`；基线 dev 提交：`054a4b9cbd5401f8b07a460dbe1a2c0dbaddb88d`
- 代码与说明文档提交：`1dab8c23d1e09ebca3e6c0043c079b12c8566ffd`（证据文档在变异门禁实测完成后单独追加提交）
- 构建目录：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p17-gui-lib`（基线对比测试在隔离 detached worktree + `.../p17-gui-lib-baseline`，门禁变异在隔离 detached worktree + `.../p17-gui-lib-mutation`，全部 cargo 命令加 `--offline`）
- 记录日期：2026-12-31

## 1. 前置扫描结论（SEC/WBS 校验器与门禁钉点）

- **SEC 校验器**：`validate_sec_catalog_v18.py` 钉死 `apps/aiweb-headed/tests/` 下 2 个测试文件路径与 24 个守卫函数名；`validate_sec_catalog_v19.py`、`v110`、`v111` 分别钉死 `ego_contract_regressions.rs`、`ego_browser_3d_regressions.rs`、`chrome_workspace_regressions.rs` / `toon_chrome_regressions.rs` / `toon_window_dispatch_regressions.rs` 中的守卫函数名（匹配 `fn <name>` 文本）。
  - 扫描 `tests/scripts/validate_*.py` 全文确认：**没有任何 SEC/WBS 校验器正则扫描或断言 `aiweb-ego`/`aiweb-headed` 的 `src/main.rs` 内部文本或模块声明**；`validate_wbs_phase10.py:69` 与 `validate_wbs_phase11.py:69` 仅断言 `src/main.rs` 文件存在。
  - 因此 `main.rs` 保留为薄壳文件（存在性满足 WBS），纯模型/窗口/契约模块声明与 `parse_cli`/`run_cli` 移入 `lib.rs`；测试文件名、测试文件内守卫函数名均不变。
- **测试内 `include_str!("../src/main.rs")` 源码断言**：`ego_contract_regressions.rs` 与 `headed_contract_regressions.rs` 中有若干源码级断言通过 `include_str!` 读取 `run_cli` 的 headless 拒绝分支、`HELP_TEXT` 等实现文本。lib 化后这些断言改为 `include_str!("../src/lib.rs")`（断言条件本身逐字未改）。
- **门禁 `bin: true` 核查**：`run_red_green_gate.py` 全部 98 项中 ego/headed 相关共 **37 项**，其中 **`bin: true` 为 0 项**（`bin` 字段全部缺省，`--bin` 模式 3 项均属于 `aiweb-console/src/ui.rs` 的 #55/#59/#60）。因此不存在 `--bin` 编译薄壳 `main.rs` 而测不到 lib 的问题。

## 2. 改动摘要与冻结壳定位

- `apps/aiweb-ego/src/lib.rs`（新建，lib target `aiweb_ego`）：`pub mod` 9 个模块（`browser_window`、`contract`、`ego`、`render3d`、`scene3d`、`toon_chrome`、`win32`、`window`、`workspace`）、`HELP_TEXT`/`Mode`/`Cli`/`parse_cli`/`run_cli` 及 `unit_main_cli` 单元测试。
- `apps/aiweb-ego/src/main.rs`：薄壳 `fn main() { std::process::exit(aiweb_ego::run_cli(&std::env::args().collect::<Vec<_>>())); }`。
- `apps/aiweb-headed/src/lib.rs`（新建，lib target `aiweb_headed`）：顶部 doc comment 明确 D-6 冻结定位；含 `pub mod contract; model; win32; window;` 与 `parse_cli`/`run_cli` 及单元测试。
- `apps/aiweb-headed/src/main.rs`：薄壳 `fn main()` 调用 `aiweb_headed::run_cli`（保留 WBS P10 钉住的 `src/main.rs` 路径）。
- `docs/design/AIWEB_HEADED_FROZEN_SHELL_NOTE.md`（新增说明文档）：明确 `aiweb-headed` 为**冻结的 P10 fixture 展示薄壳**（保留 crate、二进制壳、lib 薄壳；不投新功能、不删除、不并入 `aiweb-ego`；4 项硬约束原因：5 包供应链硬编码、P10 WBS、SEC v1.8 24 守卫与测试路径、6 项官方门禁），以及 `aiweb-ego` 的 lib+bin 双 target 结构。
- 测试头部迁移：ego 9 处 `#[path = "../src/main.rs"] mod app;` → `use aiweb_ego as app;`，1 处 `#[path = "../src/toon_chrome.rs"] mod toon_chrome;` → `use aiweb_ego::toon_chrome;`；headed 2 处 `main.rs` `#[path]` → `use aiweb_headed as app;`；并清理一处提到 `#[path]` 的过时注释。`Cargo.toml`/`Cargo.lock` 零改动（Cargo 自动发现 `lib.rs`）。

## 3. `#[path]` 12 → 0 与测试函数名集合零丢失证据

- `#[path]` 计数：基线 `git show 054a4b9:<path>` 对 `apps/aiweb-ego`、`apps/aiweb-headed` 全文件统计，行首 `#[path` 属性恰 **12 处**（ego 10、headed 2）；改后对两个 crate 全目录 `grep -rnF '#[path' apps/aiweb-ego apps/aiweb-headed` 结果为 **0 处**（连注释中的 `#[path` 子串也为 0）。
- 对比脚本：`tmp_p17_03/extract_tests.py`（从 `git show HEAD:<file>` 提取基线 `#[test]` 后跟 `fn <name>` 的函数名集合）与 `tmp_p17_03/compare_tests.py`（改后工作区提取并逐文件比较 `names == b_names`，同时核对 `missing`/`added` 集合）。实测输出 `all_equal=True total_before=149 total_after=149`。

| 测试文件 | 基线 `#[test]` 数 | 改后 `#[test]` 数 | 名称集合相等 | missing / added | 基线 `#[path]` | 改后 `#[path]` |
|---|---:|---:|:---:|---|---:|---:|
| `apps/aiweb-ego/tests/chrome_workspace_regressions.rs` | 16 | 16 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-ego/tests/ego_3d_regressions.rs` | 10 | 10 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-ego/tests/ego_browser_3d_regressions.rs` | 6 | 6 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-ego/tests/ego_contract_regressions.rs` | 20 | 20 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-ego/tests/p14_adversarial_ui_regressions.rs` | 13 | 13 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-ego/tests/p14_adversarial_workspace_regressions.rs` | 8 | 8 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-ego/tests/p14_release_core_regressions.rs` | 2 | 2 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-ego/tests/p14_release_ui_regressions.rs` | 6 | 6 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-ego/tests/toon_chrome_regressions.rs` | 13 | 13 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs` | 12 | 12 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-headed/tests/headed_contract_regressions.rs` | 28 | 28 | true | `[]` / `[]` | 1 | 0 |
| `apps/aiweb-headed/tests/headed_window_regressions.rs` | 15 | 15 | true | `[]` / `[]` | 1 | 0 |
| **合计** | **149** | **149** | **true（12/12 文件）** | **[] / []** | **12** | **0** |

### 包级测试计数对账（`--all-targets`，Windows，0 failed）

- `aiweb-ego`：基线 passed 合计 **535**（bin 单测 43 + 10 个集成 target 共 492）→ 改后 **148**（lib 单测 43 + bin 单测 0 + 10 个集成 target 共 105），rc=0。
  - 精确闭合公式：源码 `#[test]` 单测静态 44 个，Windows 下 1 个 `#[cfg(not(windows))]` 不编译 → 每份模块树运行 **43** 个单测。改前单测执行次数 = bin 1 次 + 9 个 `#[path = "../src/main.rs"]` 集成二进制各 1 次 = **10 × 43 = 430**；集成测试自身编译执行 = 105（静态 106 中 `toon_window_dispatch_regressions` 有 1 个 `#[cfg(not(windows))]` 测试不在 Windows 编译）；430 + 105 = **535**。
  - 改后单测仅在 `--lib` 运行 **1 × 43 = 43** 次，薄壳 `--bin` 为 0 次；集成测试编译执行仍为 **105**；43 + 0 + 105 = **148**。净减少 387 = 9 × 43（消除 9 份 `#[path]` 重复单测执行），集成 `#[test]` 函数名集合零丢失。
- `aiweb-headed`：基线 passed 合计 **105**（bin 单测 21 + 2 个集成 target 49+35=84）→ 改后 **63**（lib 单测 21 + bin 单测 0 + 集成 28+14=42），rc=0。
  - 精确闭合公式：源码单测 21 个；改前 = 3 × 21（bin + 2 个 `#[path]` 集成二进制）+ 42（28 + 14 集成测试自身；静态 43 中 1 个 `#[cfg(not(windows))]`）= **105**。改后 = 1 × 21 + 0 + 42 = **63**。净减少 42 = 2 × 21，零丢失。

## 4. 质量门结果（全部实测）

- `cargo test -p aiweb-ego --all-targets --offline` → **rc=0**，148 passed / 0 failed / 0 ignored（12 个 target 全部 `ok`）。
- `cargo test -p aiweb-headed --all-targets --offline` → **rc=0**，63 passed / 0 failed / 0 ignored（4 个 target 全部 `ok`）。
- `cargo clippy -p aiweb-ego -p aiweb-headed --all-targets --offline -- -D warnings` → **rc=0**。
- `cargo clippy -p aiweb-console --all-targets --offline -- -D warnings` → **rc=0**（console 不依赖 ego/headed，clippy 编译通过未受影响）。
- `cargo fmt --all -- --check` → **rc=0**（只格式化本 WP 新增/修改的 Rust 文件，其余仓库文件零 fmt 改动）。
- **27 个离线校验器**（按 `tests/scripts/run_all.sh` 第 9–35 行原样提取的 27 条 `validate_*.py` 逐一用当前 Python 解释器执行）→ **27/27 rc=0**。

| # | 校验器 | rc |
|---:|---|---:|
| 1 | `tests/scripts/validate_traceability.py` | 0 |
| 2 | `tests/scripts/validate_wbs.py` | 0 |
| 3 | `tests/scripts/validate_wbs_phase1.py` | 0 |
| 4 | `tests/scripts/validate_wbs_phase2.py` | 0 |
| 5 | `tests/scripts/validate_wbs_phase3.py` | 0 |
| 6 | `tests/scripts/validate_wbs_phase4.py` | 0 |
| 7 | `tests/scripts/validate_wbs_phase5.py` | 0 |
| 8 | `tests/scripts/validate_wbs_phase6.py` | 0 |
| 9 | `tests/scripts/validate_wbs_phase7.py` | 0 |
| 10 | `tests/scripts/validate_wbs_phase8.py` | 0 |
| 11 | `tests/scripts/validate_wbs_phase9.py` | 0 |
| 12 | `tests/scripts/validate_supply_chain.py` | 0 |
| 13 | `tests/scripts/validate_sec_catalog.py` | 0 |
| 14 | `tests/scripts/validate_sec_catalog_v12.py` | 0 |
| 15 | `tests/scripts/validate_sec_catalog_v13.py` | 0 |
| 16 | `tests/scripts/validate_sec_catalog_v14.py` | 0 |
| 17 | `tests/scripts/validate_sec_catalog_v15.py` | 0 |
| 18 | `tests/scripts/validate_sec_catalog_v16.py` | 0 |
| 19 | `tests/scripts/validate_sec_catalog_v17.py` | 0 |
| 20 | `tests/scripts/validate_wbs_phase10.py` | 0 |
| 21 | `tests/scripts/validate_sec_catalog_v18.py` | 0 |
| 22 | `tests/scripts/validate_wbs_phase11.py` | 0 |
| 23 | `tests/scripts/validate_sec_catalog_v19.py` | 0 |
| 24 | `tests/scripts/validate_wbs_phase13.py` | 0 |
| 25 | `tests/scripts/validate_sec_catalog_v110.py` | 0 |
| 26 | `tests/scripts/validate_wbs_phase14.py` | 0 |
| 27 | `tests/scripts/validate_sec_catalog_v111.py` | 0 |

- `--require-guards` 硬门禁复跑（v19、v110、v111 三个 SEC 校验器，另加同样支持该参数的 v18 一并验证）：
  - `tests/scripts/validate_sec_catalog_v19.py --require-guards` → **rc=0**
  - `tests/scripts/validate_sec_catalog_v110.py --require-guards` → **rc=0**
  - `tests/scripts/validate_sec_catalog_v111.py --require-guards` → **rc=0**
  - `tests/scripts/validate_sec_catalog_v18.py --require-guards` → **rc=0**

## 5. 官方 98 项门禁 preflight 与 dict 变更明细

- `MUTATIONS` 总数：**98**（顺序完全不变）；脚本源码无任何 `lib: true` 键、未修改 `run_test`/`run_one_mutation` 签名或逻辑；除 3 条 dict 的 `file` 字段外，与基线 `054a4b9` 的 `MUTATIONS` 逐元素、逐键 diff 为零。
- `preflight_mutations(wt, m.MUTATIONS)` 返回错误数：**0**（`preflight_errors = []`）；手动复核 98 条 `fixed` 片段在对应文件 LF 规范化后 `count == 1`：**true**。
- 变更的 3 条 dict（仅改 `"file"` 字段，`target`/`test`/`package`/`fixed`/`mutant` 均未变，`bin` 保持缺省即 false，未新增 `lib` 键）：

| 1-based 序号 | defect | 原 `file` | 新 `file` | `target`（`--test`） | `test`（`--exact`） |
|---:|---|---|---|---|---|
| 44 | P10-01 headless mode refusal removed | `apps/aiweb-headed/src/main.rs` | `apps/aiweb-headed/src/lib.rs` | `headed_contract_regressions` | `red_p10_01_headless_mode_rejected` |
| 45 | P10-01 unknown --mode silently accepted | `apps/aiweb-headed/src/main.rs` | `apps/aiweb-headed/src/lib.rs` | `headed_contract_regressions` | `red_p10_01_unknown_mode_rejected` |
| 50 | P11-01 headless mode refusal removed | `apps/aiweb-ego/src/main.rs` | `apps/aiweb-ego/src/lib.rs` | `ego_contract_regressions` | `red_p11_01_headless_mode_refused` |

- `tests/results/red_green_matrix.json` 未运行官方 `main()`、未做任何手工或局部改写，`git diff` 对该文件为空（0 行 diff）。

## 6. 门禁变异实测（在 HEAD `1dab8c2` 的隔离 detached worktree 中逐条运行）

说明：隔离变异工作树 `F:/XINGTIAN_wt/mutation-p17-gui-lib`（detached at `1dab8c2`，跑完已 `git worktree remove`），独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p17-gui-lib-mutation`，只复用官方脚本的 `preflight_mutations`/`run_test_classified`/`classify`/`read_normalized_source`（`m.WT` 指向该隔离 worktree，不调用 `main()`，从不写 `red_green_matrix.json`）。每个 mutant 均记录原文件原始字节并在 `finally` 中写回，随后计算 SHA-256 与变异前完全一致，再跑恢复绿。
所有 `--exact` 基线与恢复绿均匹配 `test result: ok. 1 passed; 0 failed`（非 `0 passed` 空转）；红步全部 `rc=101` 且 `classification == "test_failed"`（含 `test result: FAILED` 断言失败摘要，无编译/链接失败冒充红）。Windows 并行负载下偶发 `LNK1104` 瞬时链接器占用由官方 `run_test_classified` 重试吸收（下方列出 `attempts` 实测值）。

### 6.1 改 dict 的 3 条（#44/#45/#50）+ 额外验证去 `#[path]` 直链的 #80 全变异实测

| 序号 | `file` | `--test` target | guard `--exact` test | 基线绿（rc / passed） | mutant 红（rc / classification / 摘要） | 恢复字节 SHA-256 一致 | 恢复绿（rc / passed） | attempts (gb/red/gr) |
|---:|---|---|---|---|---|:---:|---|---|
| #44 | `apps/aiweb-headed/src/lib.rs` | `headed_contract_regressions` | `red_p10_01_headless_mode_rejected` | rc=0 / 1 passed | rc=101 / `test_failed` / `test result: FAILED. 0 passed; 1 failed` | true (`277ce751d704bfdf…`) | rc=0 / 1 passed | 1/2/2 |
| #45 | `apps/aiweb-headed/src/lib.rs` | `headed_contract_regressions` | `red_p10_01_unknown_mode_rejected` | rc=0 / 1 passed | rc=101 / `test_failed` / `test result: FAILED. 0 passed; 1 failed` | true (`277ce751d704bfdf…`) | rc=0 / 1 passed | 1/2/2 |
| #50 | `apps/aiweb-ego/src/lib.rs` | `ego_contract_regressions` | `red_p11_01_headless_mode_refused` | rc=0 / 1 passed | rc=101 / `test_failed` / `test result: FAILED. 0 passed; 1 failed` | true (`71f2a3b3484ea429…`) | rc=0 / 1 passed | 1/1/2 |
| #80 | `apps/aiweb-ego/src/toon_chrome.rs` | `toon_chrome_regressions` | `disabled_back_forward_are_not_clickable` | rc=0 / 1 passed | rc=101 / `test_failed` / `test result: FAILED. 0 passed; 1 failed` | true (`50c8fdc5ccdda93e…`) | rc=0 / 1 passed | 1/2/2 |

4 条全变异实测 `passed` 全部为 true：`all_mutations_passed = true`。

### 6.2 其余 33 条未改 dict 的 ego/headed 官方门禁 `--exact` 基线逐条抽验

全部 33 条未改 `file` 但源码或链接方式受 lib 化影响的 ego/headed 门禁条目（即 37 条 ego/headed 门禁减去上述 4 条）逐条执行官方 `run_test`（`--test <target> -- --exact <test>`）基线：

| 序号 | `file`（未改） | `--test` target | `--exact` guard test | 实测 rc | classification | 1 passed 确认 |
|---:|---|---|---|---:|---|:---:|
| #46 | `apps/aiweb-headed/src/model.rs` | `headed_contract_regressions` | `red_p10_01_unknown_scenario_rejected` | 0 | `ok` | true |
| #47 | `apps/aiweb-headed/src/model.rs` | `headed_contract_regressions` | `red_p10_02_view_model_log_buffer_bounded` | 0 | `ok` | true |
| #48 | `apps/aiweb-headed/src/contract.rs` | `headed_contract_regressions` | `fixture_red_p10_01_kernel_isolation_fields` | 0 | `ok` | true |
| #49 | `apps/aiweb-headed/src/contract.rs` | `headed_contract_regressions` | `red_p10_01_banner_declares_non_kernel_fixture` | 0 | `ok` | true |
| #51 | `apps/aiweb-ego/src/ego.rs` | `ego_contract_regressions` | `red_p11_01_unknown_space_rejected` | 0 | `ok` | true |
| #52 | `apps/aiweb-ego/src/ego.rs` | `ego_contract_regressions` | `red_p11_01_handoff_epoch_fencing` | 0 | `ok` | true |
| #53 | `apps/aiweb-ego/src/render3d.rs` | `ego_contract_regressions` | `red_p11_01_true_3d_uses_z_buffer_and_perspective` | 0 | `ok` | true |
| #54 | `apps/aiweb-ego/src/render3d.rs` | `ego_contract_regressions` | `red_p11_01_cartoon_toon_shading_and_outline` | 0 | `ok` | true |
| #56 | `apps/aiweb-ego/src/ego.rs` | `ego_contract_regressions` | `red_p12_01_reset_epoch_and_snapshot_fencing` | 0 | `ok` | true |
| #57 | `apps/aiweb-ego/src/ego.rs` | `ego_contract_regressions` | `red_p12_01_handoff_and_take_over_invalidate_refs` | 0 | `ok` | true |
| #58 | `apps/aiweb-ego/src/ego.rs` | `ego_contract_regressions` | `red_p12_01_user_control_blocks_agent_writes` | 0 | `ok` | true |
| #69 | `apps/aiweb-ego/src/workspace.rs` | `ego_browser_3d_regressions` | `red_p13_ego_3d_snapshot_pins_come_from_live_dom_and_activate_links` | 0 | `ok` | true |
| #70 | `apps/aiweb-ego/src/scene3d.rs` | `ego_browser_3d_regressions` | `red_p13_ego_3d_viewport_maps_click_to_page_hit_test_and_navigation` | 0 | `ok` | true |
| #71 | `apps/aiweb-ego/src/browser_window.rs` | `ego_browser_3d_regressions` | `red_p13_ego_control_actions_nav_back_forward_reload_url_and_policy` | 0 | `ok` | true |
| #72 | `apps/aiweb-ego/src/workspace.rs` | `ego_browser_3d_regressions` | `red_p13_ego_user_control_state_blocks_agent_actions_in_3d_console` | 0 | `ok` | true |
| #76 | `apps/aiweb-ego/src/workspace.rs` | `chrome_workspace_regressions` | `next_prev_tab_wrap_around_and_open_in_new_tab_modes` | 0 | `ok` | true |
| #77 | `apps/aiweb-ego/src/workspace.rs` | `chrome_workspace_regressions` | `bookmarks_api_enforces_dedup_bounds_and_cap` | 0 | `ok` | true |
| #78 | `apps/aiweb-ego/src/workspace.rs` | `chrome_workspace_regressions` | `omnibox_local_search_renders_grouped_links_and_supports_back_forward` | 0 | `ok` | true |
| #79 | `apps/aiweb-ego/src/workspace.rs` | `chrome_workspace_regressions` | `history_is_newest_first_deduped_capped_and_clearable_from_page` | 0 | `ok` | true |
| #81 | `apps/aiweb-ego/src/browser_window.rs` | `toon_window_dispatch_regressions` | `red_p14_04_main_menu_zoom_reset_respects_enabled_flag` | 0 | `ok` | true |
| #82 | `apps/aiweb-ego/src/browser_window.rs` | `toon_window_dispatch_regressions` | `red_p14_04_context_dispatch_none_guards_and_copy_link_side_effect` | 0 | `ok` | true |
| #87 | `apps/aiweb-ego/src/workspace.rs` | `p14_adversarial_workspace_regressions` | `failed_new_tab_target_keeps_workspace_pins_consistent_with_session` | 0 | `ok` | true |
| #88 | `apps/aiweb-ego/src/workspace.rs` | `p14_adversarial_workspace_regressions` | `about_search_and_remove_prefix_lookalikes_rejected_cleanly` | 0 | `ok` | true |
| #89 | `apps/aiweb-ego/src/workspace.rs` | `p14_adversarial_workspace_regressions` | `bookmark_urls_canonicalized_for_dedup_and_current_toggle` | 0 | `ok` | true |
| #90 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_rect_i_extreme_coordinates_never_overflow` | 0 | `ok` | true |
| #91 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_find_highlight_extreme_floats_never_panic` | 0 | `ok` | true |
| #92 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_huge_tab_and_space_counts_use_safe_slot_math` | 0 | `ok` | true |
| #93 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_menu_card_surfaces_do_not_leak_underlying_hits` | 0 | `ok` | true |
| #94 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_menu_card_surfaces_do_not_leak_underlying_hits` | 0 | `ok` | true |
| #95 | `apps/aiweb-ego/src/browser_window.rs` | `p14_adversarial_ui_regressions` | `adversarial_esc_layer_priority_is_identical_across_focus_targets` | 0 | `ok` | true |
| #96 | `apps/aiweb-ego/src/browser_window.rs` | `p14_adversarial_ui_regressions` | `adversarial_suggestion_keyboard_selection_stays_on_visible_rows` | 0 | `ok` | true |
| #97 | `apps/aiweb-ego/src/browser_window.rs` | `p14_adversarial_ui_regressions` | `adversarial_menu_enabled_navigation_and_middle_click_guard` | 0 | `ok` | true |
| #98 | `apps/aiweb-ego/src/browser_window.rs` | `p14_adversarial_ui_regressions` | `adversarial_bookmark_full_limit_never_reports_false_removal` | 0 | `ok` | true |

合计 33/33 条基线 `rc=0`、`classification="ok"`、`1 passed=true`（`all_baselines_one_passed = true`）；加上 6.1 中 4 条基线，37/37 ego/headed 官方门禁条目 `--exact` 基线全部确认 `1 passed`（0 条 `0 passed` 空转）。

### 6.3 补充：非门禁覆盖测试的 lib 链接局部变异自证

- 目的：额外验证一个**不在官方 98 项门禁列表内**的集成测试（防止去 `#[path]` 后某些非门禁测试假绿）确实链接 lib 并捕获 lib 函数行为变化。
- 变异点：`apps/aiweb-headed/src/lib.rs` 的 `parse_cli` 中 `            cli.probe = true;` → `            cli.probe = false;`（LF 规范化后 `count == 1`）。
- 测试命令：`cargo test -p aiweb-headed --test headed_contract_regressions --offline -- --exact fixture_red_p10_01_cli_headed_and_probe_parse`（测试 `fixture_red_p10_01_cli_headed_and_probe_parse`，非官方门禁 guard）。
- 结果：基线绿 rc=0（`test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 27 filtered out; finished in 0.00s`）→ mutant 红 **rc=101**、`classification="test_failed"`（`test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 27 filtered out; finished in 0.00s`，断言失败位置 `thread 'fixture_red_p10_01_cli_headed_and_probe_parse' (37528) panicked at apps\aiweb-headed\tests\headed_contract_regressions.rs:126:5:`）→ 恢复字节 SHA-256 `277ce751d704bfdfac726f1e9bcab53d57e724b456f287320d5e0014e07112a2` 与变异前 `277ce751d704bfdfac726f1e9bcab53d57e724b456f287320d5e0014e07112a2` 完全一致（`sha256_match=true`）→ 恢复绿 rc=0（1 passed）。跑后 `git status --short` 对该文件为空（无残留 diff）。
- 注：首次自证脚本未加 `infra_error` 重试时曾遇到 1 次瞬时 `LNK1104` 链接器文件占用（rc=101 但无 `test result: FAILED` 摘要，已按 infra 排除），加入与官方一致的 `run_test_classified` 式重试后取得上述真实断言失败 `test_failed`。

## 7. 零越界自检与临时清理

- `git diff --name-only 054a4b9..HEAD`（含证据文档提交前的代码/文档提交）仅包含：
  - `apps/aiweb-ego/src/{lib.rs,main.rs}` 与 `apps/aiweb-ego/tests/*.rs`（10 个文件）
  - `apps/aiweb-headed/src/{lib.rs,main.rs}` 与 `apps/aiweb-headed/tests/*.rs`（2 个文件）
  - `tests/scripts/run_red_green_gate.py`（仅 #44/#45/#50 三条 `file` 字段，共 3 行替换）
  - `docs/design/AIWEB_HEADED_FROZEN_SHELL_NOTE.md`（新增说明文档）
  - 以及本证据文件 `evidence/execution_2026-12-31_p17_gui_lib.md`。
- 以下文件/目录 diff 行数均为 **0**：所有 `Cargo.toml`、`Cargo.lock`、`MANIFEST.sha256`、`LICENSE`、`SBOM.json`、SEC 目录 md、`test_registry.json`、`tests/results/red_green_matrix.json`、`apps/aiweb-console/**`、`README.md`、`README.zh-CN.md`、P10 历史 WBS 文档、`tests/scripts/run_all.sh` / `run_all.ps1`、SEC/WBS 校验器脚本。
- 未使用 `rm -rf`；未杀任何非本代理启动的进程（仅停止过本代理自己启动的后台任务）；未 push；临时基线/变异 detached worktree 均用 `git worktree remove` 清理，临时脚本与中间 JSON 存放在 worktree 外 `F:/XINGTIAN_wt/tmp_p17_03/`，未进入 git 跟踪。
