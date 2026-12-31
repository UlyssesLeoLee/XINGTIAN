# P18-04 S2（GUI 深解耦 S2 与门禁 `--lib` 模式）执行证据

- 工作树：`F:/XINGTIAN_wt/p18-gui-s2`；分支：`wp-p18-gui-s2`；基线：`dev` `938f3e2280e5d73442fbf47370fdb1826283435c`（已含 P17-03）。
- 日期：2026-12-31；Rust 构建环境：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-gui-s2`、`CARGO_BUILD_JOBS=8`，全部 cargo 命令带 `--offline`。
- **运行边界声明**：全程未修改主工作区 `F:/XINGTIAN`，未触碰其占用的 `wp-redgreen-audit` / `F:/XINGTIAN_wt/mutation` / `.mutation_target`；**未调用** `run_red_green_gate.py` 的 `main()`、`sync_isolated_worktree()`、`run_one_mutation()`，也未运行官方完整 98 项端到端门禁。`tests/results/red_green_matrix.json` 零 diff。所有变异均用仓库外临时驱动 `F:/XINGTIAN_wt/targets/p18-gui-s2-logs/run_s2_mutations.py` 自行以 `subprocess.run(["cargo", "test", ...])` 执行，不读写模块全局 `WT`/`ENV`/`MATRIX`，日志与 JSON 记录保存在该仓库外日志目录（未提交临时文件）。官方 98 项全新端到端复跑留待主会话合并后在干净 HEAD 上统一执行。

## 1. 前置钉点核查与 `run_red_green_gate.py` 改动

### 1.1 源码字符串/契约钉点全仓搜索结果

- 全仓检索（`*.rs`/`*.py`/`*.sh`/`*.ps1` 及非文档全仓 grep）`run_red_green_gate`、`red_green_gate.py`、`MUTATIONS`、`unit_bin`、`cargo_mode`、`run_test(`、`--bin`：除门禁脚本自身外，**没有任何契约测试或其他脚本读取 `run_red_green_gate.py` 源码文本、断言 `kind = ...` 表达式或校验 `MUTATIONS` dict 的 key 白名单**。
- 仅有 `p15_docs_contract_tests.rs` / `p16_docs_contract_tests.rs` / `p17_docs_contract_tests.rs` 断言文档含 `"98 项"` 字面量；本次 `MUTATIONS` 仍为 **98 项**，索引顺序与 dev 完全一致，相关文档未改，三个测试在全量 `cargo test` 中实测通过。
- 因无源码文本钉点或 key 白名单契约，**未修改任何既有契约测试文件**（契约测试改动 = 0 个文件）。
- SEC v1.9 钉点（`validate_sec_catalog_v19.py:79`、`:448-475`）要求 8 个 `red_p11_02_*` 函数出现在 `apps/aiweb-console/src/ui.rs`；`ui.rs` 内 `red_p11_02_no_external_url_or_innerhtml` 用 `include_str!("ui.rs")` 断言源码含 `r####"<!doctype html>`，`red_p11_02_fixture_boundary_declared` 断言 8 个测试函数声明在 `ui.rs` 源码内。实测三者全部满足，8 个函数与整个 `ui.rs` `#[cfg(test)]` 模块尾部与 dev **逐字节一致**。

### 1.2 脚本精确改动

- 顶部 docstring（`:41-55` 附近）：更新 `"lib": true` 模式说明（`--lib` 后不再传位置参数 `target`；保留 `"bin": true` 支持；缺省仍为 `--test`）。
- `MUTATIONS`：仅把 #55（索引 54）、#59（索引 58）、#60（索引 59）三处 `"bin": True` 改为 `"lib": True`，并同步 #55 上方一行注释。三项 `file` 仍为 `apps/aiweb-console/src/ui.rs`、`target` 保留 `"aiweb-console"`（作为元数据标签，在 `--lib` 命令行中不传入）。其余 95 项 dict 与 dev **逐项完全相等**；98 项 `(defect, file, test, fixed, mutant)` 序列与 dev **按索引完全一致**。
- 新增纯模式选择辅助函数 `cargo_target_kind(unit_bin=False, unit_lib=False)`（`:1476`）：返回 `"--lib" if unit_lib else ("--bin" if unit_bin else "--test")`。
- `run_test`（`:1480`）：新增带默认值的可选形参 `unit_lib=False`，`kind = cargo_target_kind(...)`；仅当非 `unit_lib` 时才向命令行追加位置参数 `target`，拼出的列表等价于：
  - `--lib`：`["cargo", "test", "-p", package, "--lib", "--", "--exact", test]`
  - `--bin`：`["cargo", "test", "-p", package, "--bin", target, "--", "--exact", test]`
  - 默认/`--test`：`["cargo", "test", "-p", package, "--test", target, "--", "--exact", test]`（与改前 `unit_bin=False` 列表逐元素相同，100% 字节级等价）。
- `run_test_classified`（`:1502`）与 `run_one_mutation`（`:1548`）：传递 `unit_lib`（取 `m.get("lib", False)`），`cargo_mode` 字段统一由 `cargo_target_kind` 生成；`main()` 异常占位条目的 `cargo_mode` 同样走该函数。既有位置参数调用顺序向后兼容（新参数追加在末尾）。

用 mock 替换 `subprocess.run`（不触碰 `rg.WT`/`rg.ENV`、不执行 cargo）实测 4 组命令构造：
1. `run_test('ui::tests::x','aiweb-console','aiweb-console',unit_lib=True)` → `['cargo', 'test', '-p', 'aiweb-console', '--lib', '--', '--exact', 'ui::tests::x']`
2. `run_test('t','tgt','pkg')` → `['cargo', 'test', '-p', 'pkg', '--test', 'tgt', '--', '--exact', 't']`
3. `run_test('u','binname','pkg2',True)` → `['cargo', 'test', '-p', 'pkg2', '--bin', 'binname', '--', '--exact', 'u']`
4. `unit_bin=True, unit_lib=True` 同时给出时 `--lib` 优先 → `['cargo', 'test', '-p', 'pkg3', '--lib', '--', '--exact', 'both']`

## 2. `--lib` 迁移、`bin: true` 清零与 `main.rs` `mod` 树精简

- `ui` 模块在基线 `src/lib.rs:21` 已声明 `pub mod ui;`，无需把依赖模块补进 lib 树。`--lib` 下 `ui::tests` 共 **29 个测试**，与 `git show dev:apps/aiweb-console/src/ui.rs` 提取的 29 个 `#[test]` 函数全名集合（`ui::tests::<name>`）**逐一相等**。
- `--lib` 条目列表（官方 3 项）：
  - #55（idx 54）`ui::tests::red_p11_02_webgl_depth_test_and_outline_pass`
  - #59（idx 58）`ui::tests::red_p12_02_closed_hull_outline_with_depth_bias`
  - #60（idx 59）`ui::tests::red_p12_02_api_derived_ego_state`
  - 3 个 `target` 字段均保留 `"aiweb-console"`（cargo 命令不传位置 target），实测均为 `rc=0` 且 `1 passed`。
- **全部 8 个 `red_p11_02_*` 单测逐一 `--lib -- --exact` 实测**（均非 `0 passed`）：

| 测试 | rc | passed |
| --- | --- | --- |
| `ui::tests::red_p11_02_webgl_toon_shader_present` | `rc=0` | `1 passed` |
| `ui::tests::red_p11_02_webgl_depth_test_and_outline_pass` | `rc=0` | `1 passed` |
| `ui::tests::red_p11_02_no_external_url_or_innerhtml` | `rc=0` | `1 passed` |
| `ui::tests::red_p11_02_cartoon_palette_and_ink_outlines` | `rc=0` | `1 passed` |
| `ui::tests::red_p11_02_canvas_3d_scene_bound_to_api` | `rc=0` | `1 passed` |
| `ui::tests::red_p11_02_ego_space_snapshot_handoff_panels` | `rc=0` | `1 passed` |
| `ui::tests::red_p11_02_textcontent_only_rendering` | `rc=0` | `1 passed` |
| `ui::tests::red_p11_02_fixture_boundary_declared` | `rc=0` | `1 passed` |

- 98 项 `MUTATIONS` 中 `"bin": true` 数量：基线 **3** → 当前 **0**（`--bin` 保留情况：代码分支保留且 mock 契约测试验证正确，官方计划当前无 `bin:true` 依赖）。`--bin aiweb-console` 测试二进制冒烟编译并运行 `rc=0`，输出 `0 passed`（原 76 个 bin 内重复编译的单测不再重复运行，全部在 `--lib` 下运行 1 次）。

### `main.rs` `mod` 列表前后与 `bin:true` 核对

- 改前 8 个本地 `mod`：`api`、`contract`、`http`、`scenarios`、`session`、`trace`、`transcript`、`ui`。
- 改后本地 `mod` 列表：**空（0 个）**；`main()` 直接 `use aiweb_console::{api, http};` 复用库 crate，服务器监听、请求读取与响应写出逻辑逐行不变。
- `bin:true` 核对：迁移前全脚本仅 #55/#59/#60 三项 `bin:true`（全指向 `ui::tests::*`），迁移后官方 `bin:true` 集合为空集，因此 `main.rs` 不存在任何 `bin:true` 门禁依赖；空集逐条核对无遗漏（无需保留任何仅为门禁服务的 `mod`）。

## 3. 产品代码纯逻辑抽取说明

### 3.1 `apps/aiweb-console/src/ui_sections/`（`lib.rs` 新增 `pub mod ui_sections;`）

- 新目录：`mod.rs`（`compose_html(parts: &[&str]) -> String` 纯拼接函数 + 子模块声明）、`theme.rs`（`theme_css()` 内联卡通主题 CSS）、`panels.rs`（`control_panels_markup()` 场景/批量会话/AI 契约三块非钉住面板 HTML）、`stage.rs`（Ego 舞台与 Space 语义面板纯 builder `stage_markup()` + 快照 scope 纯视图模型规则 `SNAPSHOT_SCOPES`、`DEFAULT_SNAPSHOT_SCOPE`、`is_valid_snapshot_scope`、`normalize_snapshot_scope`、`render_snapshot_scope_options`）。
- `stage.rs` 的 `<option>` 行改由白名单纯函数 `render_snapshot_scope_options(&SNAPSHOT_SCOPES)` 生成；非空且全部在白名单内才生成，且只在白名单通过后才插值，从机制上杜绝非白名单字符串进入 HTML。
- `ui.rs` `page_html()` 改为 `OnceLock<String>` 惰性缓存并调用 `ui_sections::compose_html` 组合：`HTML_PREFIX`（保留 `r####"<!doctype html>` 自断言字面量）+ `theme_css()` + `stage_markup()` + `control_panels_markup()` + `HTML_TAIL`。
- **钉点保留**：官方门禁 #40/#41（diagnostics HTML 片段）与 #55/#59/#60（WebGL/JS 片段）5 个 `fixed` 片段所在的 `HTML_TAIL`、8 个 `red_p11_02_*` 测试函数全部原样留在 `ui.rs`。
- **行为零变化证明**：重构后五段拼接结果与基线 `ui.rs` 原 raw string **逐字节相等**，长度均为 **61,500 字节**，SHA-256 均为 `410960b25f1c3301d7c435609a1b7c700997c494a0ee46476708a7e3baea9650`。

### 3.2 `apps/aiweb-ego/src/window_input_rules.rs`（`lib.rs` 新增 `pub mod window_input_rules;`）

- 从 `browser_window.rs` 抽出未被 gate `fixed` 或 `include_str!` 钉住的纯逻辑与数据类型：`EscLayer`、`EscLayerState`、`FocusKind`、`top_esc_layer`、`step_enabled_index`、`is_find_edit_change`、`arrow_key_returns_to_edit`、`wheel_delta_from_wparam`、`resize_border_hit_code`、`scheme_hint_for`（及私有 `HT*` 常量、公开 `EN_CHANGE_MSG` 常量）。
- 7 个被抽函数体逻辑与 dev 完全一致（仅 `scheme_hint_for` 内 `OmniboxSchemeHint` 经 `use` 导入省略了 `super::toon_chrome::` 前缀）；`browser_window.rs` 通过 `pub use crate::window_input_rules::...` 原路径再导出，既有集成测试导入路径零改动，原文件内 `esc_layer_for_focus` 与 Win32 `platform` 代码直接调用这些抽取后的纯函数。
- 门禁钉在 `browser_window.rs` 的 7 个 `fixed` 片段（#71、#81、#82、#95、#96、#97、#98）及 `toon_window_dispatch_regressions.rs:56-58` 源码字符串断言的 `DockAction::Back` 块**全部原样保留在 `browser_window.rs`**；`browser_window.rs` 与 `ui.rs` 的 `#[cfg(test)]` 尾部均与 dev 逐字节一致。
- 额外触及官方 `file` 项的说明：`aiweb-ego/src/lib.rs` 因新增一行 `pub mod window_input_rules;` 被门禁 **#50**（idx 49，`file` = `apps/aiweb-ego/src/lib.rs`）引用，故将 #50 一并纳入下方官方全量红绿实测。

## 4. 官方受影响门禁逐条红绿实测汇总

覆盖集合取并集：**所有改 `lib` 的条目（3 项）+ 所有 `bin:true` 条目（迁移后 0 项，改前 3 项已包含在前者中）+ `file` 为 `ui.rs`（5 项）或 `browser_window.rs`（7 项）的条目 + 本次改动的 `lib.rs` 所涉官方条目（#50）= 13 项**。

每条均在本 worktree 内由独立脚本完成：`green baseline`（`--exact` 断言 `1 passed`、`rc=0`）→ 写入 mutant bytes（`rc=101`、`test_failed` 且 `failed >= 1`、无编译错误）→ `finally` 恢复原 bytes 并核对 **SHA-256 完全一致** → `restored green`（`1 passed`、`rc=0`）。分类规则与官方 `classify` 一致（含 `test result: FAILED` 且非编译失败为 `test_failed`），infra 重试上限 4 次（下表 `attempts` 为基线/红/恢复各自实际尝试次数）。

| 门禁#（0基idx） | package | cargo mode | target（元数据） | guard test | baseline | mutant red | restored green | SHA-256 一致 | attempts | 结果 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| #40 (idx 39) | aiweb-console | `--test` | ui_diagnostics_regressions | `red_p9_02_diagnostics_endpoints_listed` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/1/2 | PASS |
| #41 (idx 40) | aiweb-console | `--test` | ui_diagnostics_regressions | `red_p9_02_diagnostics_panel_buttons_present` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/1/1 | PASS |
| #50 (idx 49) | aiweb-ego | `--test` | ego_contract_regressions | `red_p11_01_headless_mode_refused` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/1/1 | PASS |
| #55 (idx 54) | aiweb-console | `--lib` | aiweb-console | `ui::tests::red_p11_02_webgl_depth_test_and_outline_pass` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/1/1 | PASS |
| #59 (idx 58) | aiweb-console | `--lib` | aiweb-console | `ui::tests::red_p12_02_closed_hull_outline_with_depth_bias` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/1/1 | PASS |
| #60 (idx 59) | aiweb-console | `--lib` | aiweb-console | `ui::tests::red_p12_02_api_derived_ego_state` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/1/1 | PASS |
| #71 (idx 70) | aiweb-ego | `--test` | ego_browser_3d_regressions | `red_p13_ego_control_actions_nav_back_forward_reload_url_and_policy` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/2/2 | PASS |
| #81 (idx 80) | aiweb-ego | `--test` | toon_window_dispatch_regressions | `red_p14_04_main_menu_zoom_reset_respects_enabled_flag` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/1/1 | PASS |
| #82 (idx 81) | aiweb-ego | `--test` | toon_window_dispatch_regressions | `red_p14_04_context_dispatch_none_guards_and_copy_link_side_effect` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/1/1 | PASS |
| #95 (idx 94) | aiweb-ego | `--test` | p14_adversarial_ui_regressions | `adversarial_esc_layer_priority_is_identical_across_focus_targets` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/2/2 | PASS |
| #96 (idx 95) | aiweb-ego | `--test` | p14_adversarial_ui_regressions | `adversarial_suggestion_keyboard_selection_stays_on_visible_rows` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/2/2 | PASS |
| #97 (idx 96) | aiweb-ego | `--test` | p14_adversarial_ui_regressions | `adversarial_menu_enabled_navigation_and_middle_click_guard` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/2/2 | PASS |
| #98 (idx 97) | aiweb-ego | `--test` | p14_adversarial_ui_regressions | `adversarial_bookmark_full_limit_never_reports_false_removal` | rc=0, 1 passed (ok) | rc=101, 0 passed/1 failed (`test_failed`) | rc=0, 1 passed (ok) | True | 1/1/1 | PASS |

汇总：**13/13 PASS**；基线与恢复全部 `rc=0` 且 `1 passed`；红步全部 `rc=101`、`classification="test_failed"`、`0 passed / 1 failed`，无一条编译错误或 `0 passed` 空转；13/13 恢复后 SHA-256 与变异前字节完全相同。`--lib` 3 项实测 `cargo test -p aiweb-console --lib --offline -- --exact ui::tests::<name>` 全部命中 1 个测试。

## 5. 新纯模块额外局部变异证伪（3 项，其中 `ui_sections` 2 项）

新模块测试目标：`aiweb-console` 集成测试 `p18_ui_sections_tests`（5 个 `#[test]`）与 `aiweb-ego` 集成测试 `p18_window_input_rules_tests`（4 个 `#[test]`），均由 Cargo 自动发现，未改 `Cargo.toml`。局部变异运行整个新集成测试 target（不限制 `--exact`）：

| 局部变异 | 文件与测试目标 | 基线绿 rc (passed) | 变异红 rc / 分类 (passed, failed) | SHA-256 一致 | 恢复绿 rc (passed) | 结果 |
| --- | --- | --- | --- | --- | --- | --- |
| `ui_sections_invalid_scope_whitelist` | `apps/aiweb-console/src/ui_sections/stage.rs` → `--test p18_ui_sections_tests` | 0 (5 passed) | 101 `test_failed` (3 passed, 2 failed) | True | 0 (5 passed) | PASS |
| `ui_sections_empty_scope_options_guard_removed` | `apps/aiweb-console/src/ui_sections/stage.rs` → `--test p18_ui_sections_tests` | 0 (5 passed) | 101 `test_failed` (4 passed, 1 failed) | True | 0 (5 passed) | PASS |
| `window_input_rules_ctrl_guard_removed` | `apps/aiweb-ego/src/window_input_rules.rs` → `--test p18_window_input_rules_tests` | 0 (4 passed) | 101 `test_failed` (3 passed, 1 failed) | True | 0 (4 passed) | PASS |

具体改动片段（均保持 LF 规范化后 `count==1`）：
1. `stage.rs`：`SNAPSHOT_SCOPES.contains(&scope)` → `true`（白名单失效），`p18_ui_sections_tests` 两个测试同时变红。
2. `stage.rs`：`if scopes.is_empty() || !scopes.iter().all(|s| is_valid_snapshot_scope(s)) {` → 删除 `scopes.is_empty() ||` 分支（空列表守卫被移除），空列表边界测试变红。
3. `window_input_rules.rs`（附加第 3 项）：`if !focus_is_edit || ctrl || alt || menu_open {` → 删除 `ctrl ||` 修饰键守卫，Ctrl+Left 错误交还 EDIT 测试变红（红步首次 infra 尝试后第 2 次尝试得到真实断言失败，分类严格为 `test_failed`）。

## 6. 测试函数集合对账与包 passed 数闭合

脚本对比 `git show dev:<path>` 与当前工作区所有 `src/**/*.rs`、`tests/*.rs` 中 `#\[test\]\s*fn\s+(\w+)` 集合，并核对运行时 `--list` 与实际执行计数：

- `aiweb-console`：
  - `src/` 源内 `#[test]` 函数集合：基线 **102**（8 个旧模块 76 + 其余 lib 模块 26），当前 **102**，按文件逐项差集缺失 = **`{}`**（0 个测试函数被删除或移出源码；`ui.rs` 29 个全在 `--lib` 下执行，`--lib -- --list` 的 `ui::tests::` 名集合与 dev 完全一致）。
  - `tests/` 集成测试 `#[test]` 函数集合：基线 **237**（28 个文件），当前 **242**（29 个文件，新增 `p18_ui_sections_tests.rs` +5），所有基线文件的 `#[test]` 名集合零缺失，`#[path]` 引用数保持 **0**。
  - 执行 passed 数闭合：基线 **415** = lib `102` + `main` bin `76` + 其他 bin `0` + 集成 `237`（32 个执行套件）；改后 **344** = lib `102` + `main` bin `0` + 其他 bin `0` + 集成 `242`（33 个执行套件）。差值 `-71 = -76 + 5`：`-76` 是消除 `main.rs` 本地 `mod` 树导致的同一批 lib 单测重复执行（函数本体仍在 lib 跑 1 次），`+5` 是新增测试，**零测试函数丢失**。
- `aiweb-ego`：
  - `src/` 源内 `#[test]` 函数数：基线 **44** → 当前 **44**，按文件集合缺失 = **`{}`**（抽出的 7 个纯函数本身不含任何 `#[test]`，`browser_window.rs` 测试尾部逐字节未动；运行时 lib 编译执行 **43** 个，与基线运行时 `43` 完全一致）。
  - `tests/` 集成 `#[test]` 函数数：基线 **106**（10 个含可运行测试的目标共 105 个平台适用测试；另有 1 个按平台 `cfg` 编译条件过滤，基线与改后一致）→ 当前新增 4 个（源文件 `#[test]` 总定义数 **110**，实际执行集成 **109**），既有文件集合零缺失。
  - 执行 passed 数闭合：基线 **148** = lib `43` + `main` bin `0` + 集成 `105`；改后 **152** = lib `43` + `main` bin `0` + 集成 `109`。差值 `+4` 全部来自新增 `p18_window_input_rules_tests.rs` 的 4 个测试。
- workspace 其余 crate 的 Rust 源码/测试文件零改动，因此 `cargo test --workspace --all-targets --offline` 实测 **1176 passed / 0 failed / 2 ignored**（90 条 `test result` 行，rc=0）对应的相对基线净变化恰为 `-71 + 4 = -67`。

## 7. 统一质量门与离线校验结果

| 检查项 | 结果 | 实测说明 |
| --- | --- | --- |
| `preflight_mutations(Path(worktree), MUTATIONS)` | **0 错误** | 恢复全部变异后再次实测返回 `[]`；独立脚本核验 98/98 `fixed` LF 规范化后 `count==1` |
| `MUTATIONS` 数量与索引顺序 | **98 / 与 dev 完全一致** | 仅 #55/#59/#60 `bin`→`lib`（另改 1 行 #55 注释），其余 95 dict 与 dev 全等 |
| `cargo fmt --all -- --check` | **rc=0** | 无 diff 输出（先 `cargo fmt --all` 后确认 `git status` 只含本 WP 改动文件） |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | **rc=0** | `-D warnings` 全 workspace/all-targets 0 告警；新测试无 `assert_eq!(x, true)` |
| `cargo test --workspace --all-targets --offline` | **rc=0** | **1176 passed / 0 failed / 2 ignored**（90 条 `test result` 行） |
| 受影响包单独 `--all-targets` 复跑 | **rc=0** | `aiweb-console` **344 passed / 0 failed**；`aiweb-ego` **152 passed / 0 failed**（与第 6 节闭合公式精确一致） |
| 27 个 `tests/scripts/validate_*.py` | **27/27 rc=0** | 最终状态复跑 27 个全过（`run_all.sh` 与 `run_all.ps1` 仍各含 27 行且零 diff） |
| SEC `--require-guards` | **3/3 rc=0** | `validate_sec_catalog_v19.py`、`v110`、`v111` 加 `--require-guards` 均 rc=0 |
| `tests/scripts/release_gate.py` | **rc=4** | 与治理红线预期一致（BLOCKED） |
| `tests/results/red_green_matrix.json` 与治理文件 | **零 diff** | `Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json`/`test_registry.json`/SEC/`run_all.*`/`MANIFEST.sha256`/`README*`/`mcp_*`/`headless_pool/`/`ops_*` 均未改 |

27 个离线校验器名单（全部 `rc=0`）：`validate_sec_catalog.py`, `validate_sec_catalog_v110.py`, `validate_sec_catalog_v111.py`, `validate_sec_catalog_v12.py`, `validate_sec_catalog_v13.py`, `validate_sec_catalog_v14.py`, `validate_sec_catalog_v15.py`, `validate_sec_catalog_v16.py`, `validate_sec_catalog_v17.py`, `validate_sec_catalog_v18.py`, `validate_sec_catalog_v19.py`, `validate_supply_chain.py`, `validate_traceability.py`, `validate_wbs.py`, `validate_wbs_phase1.py`, `validate_wbs_phase10.py`, `validate_wbs_phase11.py`, `validate_wbs_phase13.py`, `validate_wbs_phase14.py`, `validate_wbs_phase2.py`, `validate_wbs_phase3.py`, `validate_wbs_phase4.py`, `validate_wbs_phase5.py`, `validate_wbs_phase6.py`, `validate_wbs_phase7.py`, `validate_wbs_phase8.py`, `validate_wbs_phase9.py`。

## 8. 变更文件清单与官方 98 项端到端边界

本 WP 代码/脚本改动文件（另加本证据文件）：
- `tests/scripts/run_red_green_gate.py`
- `apps/aiweb-console/src/lib.rs`
- `apps/aiweb-console/src/main.rs`
- `apps/aiweb-console/src/ui.rs`
- `apps/aiweb-console/src/ui_sections/mod.rs`（新增）
- `apps/aiweb-console/src/ui_sections/theme.rs`（新增）
- `apps/aiweb-console/src/ui_sections/stage.rs`（新增）
- `apps/aiweb-console/src/ui_sections/panels.rs`（新增）
- `apps/aiweb-console/tests/p18_ui_sections_tests.rs`（新增）
- `apps/aiweb-ego/src/lib.rs`
- `apps/aiweb-ego/src/browser_window.rs`
- `apps/aiweb-ego/src/window_input_rules.rs`（新增）
- `apps/aiweb-ego/tests/p18_window_input_rules_tests.rs`（新增）
- `evidence/execution_2026-12-31_p18_gui_s2.md`（新增）

按任务明确约束，本分支**不运行官方完整 98 项端到端门禁**（避免与主工作区正在运行的官方 98 门禁争用 `F:/XINGTIAN_wt/mutation` 和分支 `wp-redgreen-audit`），也不手工或局部改写 `red_green_matrix.json`；13 项受影响官方条目 + 3 项新模块局部变异的端到端红绿、preflight 98 项 0 错与测试集合对账均已在本分支独立完成。官方 98/98 全新端到端复跑由主会话合并后在干净 HEAD 上统一执行。
