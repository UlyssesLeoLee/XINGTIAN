# P18-04 S3（`toon_chrome` 深解耦、`chrome_layout_rules` 抽取与门禁映射迁移）执行证据

- 工作树：`F:/XINGTIAN_wt/p18-gui-s3`；分支：`wp-p18-gui-s3`；基线：S2 HEAD `fe56357b693a722a8ee7031defbc4aa3fe4acf25`（分支 `wp-p18-gui-s2`，已含 S2 的 `--lib` 门禁支持与 `main.rs` 精简）。
- 日期：2026-12-31；Rust 离线构建环境：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p18-gui-s3`、`CARGO_BUILD_JOBS=6`，全部 cargo 命令均带 `--offline`。
- **运行安全边界声明**：全程未在 `F:/XINGTIAN` 主工作区执行任何写入或 cargo/git 写操作，未触碰其后台官方 98 门禁占用的 `wp-redgreen-audit` 分支、`F:/XINGTIAN_wt/mutation` worktree 与 `F:/XINGTIAN/.mutation_target`。
- **未调用门禁主入口**：未执行 `run_red_green_gate.py` 主入口，未调用 `main()`、`sync_isolated_worktree()`、`run_test()`、`run_test_classified()`、`run_one_mutation()`，未修改 `rg.WT`/`rg.ENV`/`rg.MATRIX`。仅从模块读取 `MUTATIONS` 并调用纯只读 `preflight_mutations(Path(worktree), MUTATIONS)`（分类逻辑在自有驱动内按官方 `classify` 规则实现）。所有红绿实测与局部变异均由仓库外独立驱动 `F:/XINGTIAN_wt/targets/p18-gui-s3-logs/run_s3_mutations.py` 直接 `subprocess.run(["cargo","test",...,"--offline","--","--exact",test], cwd=本worktree, env={CARGO_TARGET_DIR: 独立target})` 执行，在本 worktree 内备份/写入/恢复源文件原始 bytes 并核对 SHA-256。日志与结果 JSON 保存在仓库外 `F:/XINGTIAN_wt/targets/p18-gui-s3-logs/`。
- `tests/results/red_green_matrix.json` **零 diff**；未运行官方完整 98 项端到端门禁（避免争用主工作区正在运行的官方 98 门禁；按 §8.1 串行链与计划验收③，由主会话在 S2 先合入 dev、再合入 S3 后的干净分支 HEAD 上统一执行官方 98/98 端到端复跑并生成 matrix）。全程未使用 `rm -rf`（临时像素探针用 Python `Path.unlink()` 删除，删除后 `cargo test -p aiweb-ego --all-targets` 与 workspace 全量测试均在无临时探针的最终文件集上运行并通过）。

## 1. 前置钉点扫描与 SEC 校验器核查

### 1.1 `MUTATIONS` 中涉及 `toon_chrome` / toon 测试目标 / `lib.rs` 的全部条目（Python 扫描）

扫描结果：98 条 `MUTATIONS` 中 `file` 指向 `toon_chrome.rs` 的共 **6 项**（#80、#90–#94），`target` 为 `toon_chrome_regressions` 的即 #80（其余 5 项指向 `p14_adversarial_ui_regressions`）；`target` 为 `ego_3d_regressions` 的条目为 **0 条**（不存在该 target 名，aiweb-ego 3D 测试目标名是 `ego_browser_3d_regressions`，其 `file` 均指向 `workspace.rs`/`scene3d.rs`/`browser_window.rs`，不涉及 toon 渲染源码文件）。另 #50 的 `file` 为 `apps/aiweb-ego/src/lib.rs`，S3 新增一行 `pub mod chrome_layout_rules;` 触碰该文件，故一并纳入实测。

| 1 基编号 | 0 基索引 | `file`（基线） | `target` | `test` | fixed 长度 | mutant 长度 | S3 后 `file` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| #50 | 49 | `apps/aiweb-ego/src/lib.rs` | `ego_contract_regressions` | `red_p11_01_headless_mode_refused` | 200 | 239 | `apps/aiweb-ego/src/lib.rs` |
| #80 | 79 | `apps/aiweb-ego/src/toon_chrome.rs` | `toon_chrome_regressions` | `disabled_back_forward_are_not_clickable` | 66 | 57 | `apps/aiweb-ego/src/toon_chrome.rs` |
| #90 | 89 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_rect_i_extreme_coordinates_never_overflow` | 37 | 23 | `apps/aiweb-ego/src/chrome_layout_rules.rs` |
| #91 | 90 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_find_highlight_extreme_floats_never_panic` | 50 | 57 | `apps/aiweb-ego/src/chrome_layout_rules.rs` |
| #92 | 91 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_huge_tab_and_space_counts_use_safe_slot_math` | 94 | 44 | `apps/aiweb-ego/src/chrome_layout_rules.rs` |
| #93 | 92 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_menu_card_surfaces_do_not_leak_underlying_hits` | 76 | 21 | `apps/aiweb-ego/src/toon_chrome.rs` |
| #94 | 93 | `apps/aiweb-ego/src/toon_chrome.rs` | `p14_adversarial_ui_regressions` | `adversarial_menu_card_surfaces_do_not_leak_underlying_hits` | 61 | 17 | `apps/aiweb-ego/src/toon_chrome.rs` |

### 1.2 SEC 与源码字符串钉点

- `validate_sec_catalog_v18.py`、`v19`、`v110`：源码检索**无任何** `toon_chrome.rs` 路径或函数/字符串钉点。
- `validate_sec_catalog_v111.py`：仅 `:71` 定义 `F_TOON = "apps/aiweb-ego/tests/toon_chrome_regressions.rs"`，在 `:91–96`、`:109` 钉住该**测试文件**中的 6 个测试函数名与 guard 关联（如 `full_window_layout_resolutions_and_non_overlap`、`cartoon_pixel_evidence_and_halftone_background` 等）；**不读取、不钉住 `src/toon_chrome.rs` 内的函数名或字符串**。S3 未修改 `tests/toon_chrome_regressions.rs`，`v111`（普通及 `--require-guards`）实测 rc=0。
- `validate_wbs_phase14.py:131` 仅检查 `"apps/aiweb-ego/src/toon_chrome.rs"` 路径 `is_file()` 存在；该文件保留且仍含核心渲染器，检查通过。
- 全仓源码搜索 `toon_chrome.rs` 字符串：除门禁脚本与上述 WBS 存在性检查外，无 Rust `include_str!` 或测试源码文本断言钉住 `src/toon_chrome.rs`；`apps/aiweb-ego` 下 **0 个** `#[path]` 属性，所有集成测试均链接 lib target `aiweb_ego`。
- `toon_chrome::RectI` 通过 `pub use crate::chrome_layout_rules::RectI;` 原路径再导出（类型同一性不变），既有 `use aiweb_ego::toon_chrome::*` / `use app::toon_chrome::*` 测试与 `browser_window.rs` 导入零改动。

## 2. `chrome_layout_rules.rs` 抽取与门禁映射变更

- 新文件 `apps/aiweb-ego/src/chrome_layout_rules.rs`（489 行），`lib.rs:12` 新增 `pub mod chrome_layout_rules;`。纯 std、纯数据/几何/槽位/热区逻辑，不依赖 `Canvas` 或 Win32。
- `toon_chrome.rs` 从 2519 行（`render_toon_chrome` 单函数约 1310 行：基线 1078–2387）收敛到 2326 行；`render_toon_chrome` 顶层函数现为 **54 行**编排函数（构造 `ChromeRenderContext`、按原顺序调用 13 个分段函数、调用 `finish()`）。
- 迁移的 `fixed` 片段：#90（`RectI::right` 中 `self.x.saturating_add(self.w)`，8 空格缩进原样）、#91（查找高亮 `let x0 = (vx0 + lx).max(vx0).min(vx1);`，12 空格缩进原样）、#92（安全槽位 `inner_x.saturating_add((i64::from(tabs_zone_w) * i as i64 / n_tabs as i64) as i32)`，12 空格缩进原样）均在新文件中 LF 规范化后 `count==1`。
- 留在 `toon_chrome.rs` 原样不动的 `fixed`：#80 留在 `render_toolbar_and_address`；#93 留在 `render_context_menu`（保留原 `&mut t_context` 字面量）；#94 留在未改动的 `draw_main_menu_card`。三条均 `count==1` 且 `file` 仍为 `apps/aiweb-ego/src/toon_chrome.rs`。
- **门禁脚本 diff 精确范围**：`tests/scripts/run_red_green_gate.py` 相对 HEAD 仅 3 行内容变更（`git diff` 显示 3 行 `-` / 3 行 `+`），即 #90/#91/#92（0 基 idx 89/90/91）三个 dict 的 `"file"` 从 `"apps/aiweb-ego/src/toon_chrome.rs"` 改为 `"apps/aiweb-ego/src/chrome_layout_rules.rs"`。`target`（仍为测试集成 target 名 `p14_adversarial_ui_regressions` / `toon_chrome_regressions`）、`test`、`fixed`、`mutant`、`package` 全部一字未改；其余 95 个 dict 与 HEAD 逐项完全相等；`MUTATIONS` 总数 **98**、顺序不变；S2 的 `cargo_target_kind`/`run_test`/`--lib` 逻辑零改动。

## 3. `render_toon_chrome` 分段拆分清单（13 个私有分段函数）

拆分后顶层编排调用顺序与原代码段落严格一致，各分段通过 `&mut ChromeRenderContext` 共享 `Canvas`、文字列表、`overlay`、`Layout` 及 10 个分层热区向量，最后由 `ChromeRenderContext::finish()` 按原顺序拼接热区（context → menu → sugg → find → bm → drawer → toolbar → tabs → cap → status）并统一强制 alpha=255：

| 私有分段函数 | 当前行区间 | 职责与对应原段落 |
| --- | --- | --- |
| `render_background_and_caption` | 878–972（约 95 行） | 原 0. 全窗半调纸底 + 1. 卡通标题栏/星标/窗口标题/最小化最大化关闭按钮与拖动区 |
| `render_tab_strip` | 973–1173 | 原 2. 标签栏/工具栏底纹、安全标签槽位循环、关闭/选择热区、NewTab 与 Space chips |
| `render_toolbar_and_address` | 1174–1367 | 原 3. 导航按钮组（含 #80 `fixed`）、Omnibox 外框/协议徽标/原生 EDIT 留白、星标/缩放/Go/查找/菜单/抽屉按钮 |
| `render_bookmarks_bar` | 1368–1475 | 原 4. 书签栏及书签胶囊、删除按钮、溢出计数 |
| `render_find_bar` | 1476–1594 | 原 5. 查找栏、`find_edit_inner`、计数与 Prev/Next/Close |
| `render_drawer` | 1595–1709 | 原 6. 右侧抽屉、pin 行与日志行 |
| `render_viewport_and_highlights` | 1710–1800 | 原 7. 3D 视口 3px 黑框/落影/像素拷贝兜底与查找高亮（调用 `find_highlight_rect`） |
| `render_banner_and_status_bar` | 1801–1915 | 原 8. 底部诚实提示 banner 细条 + 状态栏（状态栏职责） |
| `render_suggestions_dropdown` | 1916–2007 | 原 9. Omnibox 建议下拉（聚焦且非空时） |
| `render_toast` | 2008–2040 | 原 10. Toast 漫画卡（非交互无热区） |
| `render_main_menu` | 2041–2073 | 原 11. 主菜单卡片（调用既有 `draw_main_menu_card`，#94 保持原位） |
| `render_context_menu` | 2074–2166 | 原 12. 右键上下文菜单卡片（含 #93 `fixed` 原行） |
| `render_hover_bubble` | 2167–2199 | 原 13. 左下角悬停链接气泡（非交互无热区） |

## 4. 像素输出逐字节不变证明（SHA-256 前后 30/30 一致）

- 基线采集：在改动前 `fe56357b693a722a8ee7031defbc4aa3fe4acf25` 上用一次性集成测试 `p18_s3_pixel_probe`（不入库，跑完已 `unlink` 删除）渲染 **30 个代表性场景**（尺寸覆盖 800×600、1280×720、1360×860、1440×920、320×240、559/560 与 699/700 临界宽、39/40、199/200 窄宽、1×1、0×0、9000 超宽 clamp，以及 0/1/9 标签、Space chips、书签溢出、6 种协议徽标、极端浮点查找高亮、建议下拉、Toast、悬停气泡、主菜单/右键菜单边缘越界、抽屉 pins/logs 与短视口缓冲兜底、非 255 alpha 输入视口像素），将原始顶向下 BGRA 字节与 `ChromeOverlay`/`TextDraw` Debug 序列化写入仓库外 `F:/XINGTIAN_wt/targets/p18-gui-s3-logs/pixels_before/`，Python 计算 SHA-256 写入 `F:/XINGTIAN_wt/p18_s3_pixels_before.json`。
- 重构后复跑：在最终代码（含全部纯函数极端尺寸安全强化与 clippy 修正）上把同一探针（场景定义与输入 seed 完全一致）重跑写入 `pixels_final/`，逐文件计算 SHA-256 并做原始 bytes 比较，结果写入 `F:/XINGTIAN_wt/p18_s3_pixels_final_compare.json`。
- **结果**：30/30 场景像素缓冲长度一致、SHA-256 **100% 相同** 且原始字节逐字节相等（`final_all_pixels_match = True`）；同时 `overlay + texts` 元数据哈希也 **30/30 完全一致**（`final_all_meta_match = True`），证明不仅像素不变，热区、视口/EDIT 矩形、文字内容与裁剪列表也完全未变。

| idx | 场景 | 尺寸 | BGRA 字节数 | BGRA SHA-256（前后相同） | 一致 |
| --- | --- | --- | --- | --- | --- |
| 0 | `plain_800x600` | 800×600 | 1920000 | `c02b72719305c4f53725cda96dcfaf6ae53176029b7b9a4478d4126bf3dd9790` | True |
| 1 | `plain_1280x720` | 1280×720 | 3686400 | `721801696c3b4d4da581d00b1fcef9bd5439249c5a8eb845525a82ae1a2b457a` | True |
| 2 | `plain_1360x860` | 1360×860 | 4678400 | `e8f5637e47f84a3e23a36cae5b19b23b6abfb59de48be740eac00fd36d0f3563` | True |
| 3 | `plain_1440x920` | 1440×920 | 5299200 | `7a3f8d61c7427d349ebac9f48591e0412534dd708c87bce79ef328879fad6495` | True |
| 4 | `plain_320x240` | 320×240 | 307200 | `f42b2f3e0be7e20a81020e328b8d5c5b118c7537a495c8e5c8f4fd7fc893bd72` | True |
| 5 | `plain_559x459` | 559×459 | 1026324 | `dbb362c7d86317d02edd7140481d587efd1d4247e6124c5f474a097375ba6429` | True |
| 6 | `plain_560x460` | 560×460 | 1030400 | `5d1c446c3549ae8b08a2fb94a70792386fc0ef3a5d74daf4b98b381da41e35ce` | True |
| 7 | `plain_699x460` | 699×460 | 1286160 | `e18fa0d0c5c0de4ca01906e46786d316c3613c6c187b8f012c64d82887dcc777` | True |
| 8 | `plain_700x460` | 700×460 | 1288000 | `8f81d6f6f10bfedcf06a7dd040604b28a655fe05bfe5369379154011b48f94e4` | True |
| 9 | `plain_199x150` | 199×150 | 119400 | `1c7ce908908ad42487edd38c40c0e619a98e7200f3822813051dc096604c29f9` | True |
| 10 | `plain_39x25` | 39×25 | 3900 | `3fa0e591b91349f0543e30ba56b1a8a3c0f2b33a576c451ea31b81ffbe0dcde5` | True |
| 11 | `plain_10x8` | 10×8 | 320 | `d7854b32f9b3449e0d9ae6a98a23c34639791f335f15d2efd2cd7555b7a793c6` | True |
| 12 | `plain_1x1` | 1×1 | 4 | `c99fb9cc047b6f9fd7d1140e63cb7c353f8aaea934d9257e29cbb4e35a46124a` | True |
| 13 | `plain_0x0` | 0×0 | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` | True |
| 14 | `plain_9000x64` | 9000×64 | 2097152 | `cae5402e4ba24aa737e61900686f1cfd74a3203a020b6e90ab8f160240d0dd7e` | True |
| 15 | `rich_tabs_spaces_bookmarks` | 1280×800 | 4096000 | `93024eff811cb9fcb61675371ab205471cf335b2e05426a119a2645a5c1b33f1` | True |
| 16 | `zero_tabs_unfocused_bar` | 800×600 | 1920000 | `1a05fb46952ada059d91acb58bbd6507df32649972cc904f069d4020187a3ee2` | True |
| 17 | `scheme_0` | 960×640 | 2457600 | `0690b6c5f71387e1f26bab5c9b7203f4e555370057aefb6ffea6bde6d1b40341` | True |
| 18 | `scheme_1` | 960×640 | 2457600 | `8beae1ca716b5e5c32efb75d209bfd807078ca2b594f8aaff87354ed0321830c` | True |
| 19 | `scheme_2` | 960×640 | 2457600 | `7a4824a9dcdf30c610863fc4cfa7e298355911069b85b26b52265d58fc1b1f84` | True |
| 20 | `scheme_3` | 960×640 | 2457600 | `779a660879a38af446b1af8c3a44372153860f124135e4b5bc56937c643dcf60` | True |
| 21 | `scheme_4` | 960×640 | 2457600 | `eb27167c8072d2c68d1f4157fd5dd7565f4b1aa0cc3eb2fcef4be8d2708f12ea` | True |
| 22 | `scheme_5` | 960×640 | 2457600 | `0de3ddf4cc4380add170bb46629378a9d3e15085a684a20808c605b1160862ed` | True |
| 23 | `find_highlights_extreme` | 1280×720 | 3686400 | `6b912a900200e8670cacb47943da028ba26b7971f4d3a64c00b3fd86809ca949` | True |
| 24 | `suggestions_toast_hover` | 1280×720 | 3686400 | `fd019fbf243cdbb6cc10f158892a830558b6c4e42d489b3e3c89c07ea0deb39d` | True |
| 25 | `suggestions_unfocused_hidden` | 1000×700 | 2800000 | `db3b44e17a9bc709545bf351f288b6bb889611d8ef6fcec12414c2e13cbfc8b4` | True |
| 26 | `main_menu` | 900×640 | 2304000 | `0615822470758835f33cc9fb95ee25216256ba91b1aee1faa837df708db29b71` | True |
| 27 | `context_menu_edge` | 800×600 | 1920000 | `c7f086b57288f1ee84d111da3740f8e140446ceacdc28a002dacce7fd42a52d3` | True |
| 28 | `drawer_pins_logs` | 1280×720 | 3686400 | `d7d5d6f6507f479ed6000cf232a63c5b779dc581d7456dca43a5cd2e654063be` | True |
| 29 | `drawer_narrow_short_vp` | 500×300 | 600000 | `b43952ab3b1e7d209e2c6be59217f312c69d10fa5a04f16a15abcd462b7a8ae2` | True |

## 5. 官方受影响门禁逐条红绿实测（自有驱动，不触碰主工作区）

实测并集：所有 `file` dict 被改动的条目（#90/#91/#92）∪ 所有 `file` 为 `toon_chrome.rs` 或 `chrome_layout_rules.rs` 的条目（#80/#90–#94）∪ 源文件被触碰的 `lib.rs` 所涉条目（#50，同 S2 口径）= **7 项**。
每条执行：`green baseline`（`--offline -- --exact <test>`，要求 rc=0 且 `1 passed`）→ 写入 mutant LF 规范化替换文本（要求 rc=101、`test_failed`、`0 passed; 1 failed`、含 panic/assertion、无 `error[E` 编译错误与链接错误）→ `finally` 恢复原 raw bytes 并核对 **SHA-256 完全一致** → `restored green`（rc=0 且 `1 passed`）。分类与官方 `classify` 一致，偶发链接/AV 占用 `infra_error` 最多重试 4 次（仅 `infra_error` 重试，绝不把编译失败算作红）。

| 门禁#（0基idx） | `file` 变更 | target / guard test | 基线绿 | mutant 红 | 恢复绿 | SHA-256 一致（前16位） | attempts（基/红/恢） | 结果 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| #50 (idx 49) | 否 | `ego_contract_regressions` / `red_p11_01_headless_mode_refused` | rc=0, 1 passed | rc=101, 0 passed/1 failed (`test_failed`, panic, 无 `error[E`) | rc=0, 1 passed | True（`0922e35f859fffd6…`） | 1/1/1 | PASS |
| #80 (idx 79) | 否 | `toon_chrome_regressions` / `disabled_back_forward_are_not_clickable` | rc=0, 1 passed | rc=101, 0 passed/1 failed (`test_failed`, panic, 无 `error[E`) | rc=0, 1 passed | True（`c00d8d48e60e2207…`） | 1/1/1 | PASS |
| #90 (idx 89) | 是（→`chrome_layout_rules.rs`） | `p14_adversarial_ui_regressions` / `adversarial_rect_i_extreme_coordinates_never_overflow` | rc=0, 1 passed | rc=101, 0 passed/1 failed (`test_failed`, panic, 无 `error[E`) | rc=0, 1 passed | True（`fd1e9407fe5a5bd4…`） | 1/1/1 | PASS |
| #91 (idx 90) | 是（→`chrome_layout_rules.rs`） | `p14_adversarial_ui_regressions` / `adversarial_find_highlight_extreme_floats_never_panic` | rc=0, 1 passed | rc=101, 0 passed/1 failed (`test_failed`, panic, 无 `error[E`) | rc=0, 1 passed | True（`fd1e9407fe5a5bd4…`） | 1/1/1 | PASS |
| #92 (idx 91) | 是（→`chrome_layout_rules.rs`） | `p14_adversarial_ui_regressions` / `adversarial_huge_tab_and_space_counts_use_safe_slot_math` | rc=0, 1 passed | rc=101, 0 passed/1 failed (`test_failed`, panic, 无 `error[E`) | rc=0, 1 passed | True（`fd1e9407fe5a5bd4…`） | 1/1/1 | PASS |
| #93 (idx 92) | 否 | `p14_adversarial_ui_regressions` / `adversarial_menu_card_surfaces_do_not_leak_underlying_hits` | rc=0, 1 passed | rc=101, 0 passed/1 failed (`test_failed`, panic, 无 `error[E`) | rc=0, 1 passed | True（`c00d8d48e60e2207…`） | 1/2/2 | PASS |
| #94 (idx 93) | 否 | `p14_adversarial_ui_regressions` / `adversarial_menu_card_surfaces_do_not_leak_underlying_hits` | rc=0, 1 passed | rc=101, 0 passed/1 failed (`test_failed`, panic, 无 `error[E`) | rc=0, 1 passed | True（`c00d8d48e60e2207…`） | 1/2/2 | PASS |

汇总：官方受影响条目 **7/7 PASS**。全部 7 条基线与恢复均为 `rc=0` 且 `--exact` 精确输出 `1 passed`；全部红步均为 `rc=101`、`test_failed`、`0 passed; 1 failed`、panic/assertion 失败且无 `error[E` 编译错误；7/7 恢复后 SHA-256 与变异前字节完全相同。#93/#94 首次红步各遇到 1 次链接期 infra_error（无 `test result: FAILED`，官方分类为 infra），重试后得到真实断言失败；所有记录的红步 `red.attempts` 与 `red_internal_attempt` 均为最终生效的 test_failed 尝试（表中 `red.attempts` 为内层 cargo 调用重试计数，外层重试后仍只保留最终 test_failed 结果；下表同时列出文件 SHA-256 全值备查）。

恢复核对 SHA-256 全值清单：
- #50 `apps/aiweb-ego/src/lib.rs`：`0922e35f859fffd603140bf9311162f0327ec3529f22a1ff963a29cfe6dd75d8`（恢复后 `0922e35f859fffd603140bf9311162f0327ec3529f22a1ff963a29cfe6dd75d8`，相等=True）
- #80 `apps/aiweb-ego/src/toon_chrome.rs`：`c00d8d48e60e2207f10dc412053c415dad87377b92bd770c12a8a6ea36a0abcf`（恢复后 `c00d8d48e60e2207f10dc412053c415dad87377b92bd770c12a8a6ea36a0abcf`，相等=True）
- #90 `apps/aiweb-ego/src/chrome_layout_rules.rs`：`fd1e9407fe5a5bd40e95937f769bc607b0c71bb00185efdf42d107550066933f`（恢复后 `fd1e9407fe5a5bd40e95937f769bc607b0c71bb00185efdf42d107550066933f`，相等=True）
- #91 `apps/aiweb-ego/src/chrome_layout_rules.rs`：`fd1e9407fe5a5bd40e95937f769bc607b0c71bb00185efdf42d107550066933f`（恢复后 `fd1e9407fe5a5bd40e95937f769bc607b0c71bb00185efdf42d107550066933f`，相等=True）
- #92 `apps/aiweb-ego/src/chrome_layout_rules.rs`：`fd1e9407fe5a5bd40e95937f769bc607b0c71bb00185efdf42d107550066933f`（恢复后 `fd1e9407fe5a5bd40e95937f769bc607b0c71bb00185efdf42d107550066933f`，相等=True）
- #93 `apps/aiweb-ego/src/toon_chrome.rs`：`c00d8d48e60e2207f10dc412053c415dad87377b92bd770c12a8a6ea36a0abcf`（恢复后 `c00d8d48e60e2207f10dc412053c415dad87377b92bd770c12a8a6ea36a0abcf`，相等=True）
- #94 `apps/aiweb-ego/src/toon_chrome.rs`：`c00d8d48e60e2207f10dc412053c415dad87377b92bd770c12a8a6ea36a0abcf`（恢复后 `c00d8d48e60e2207f10dc412053c415dad87377b92bd770c12a8a6ea36a0abcf`，相等=True）

## 6. 新模块 `p18_chrome_layout_rules_tests` 集成测试与局部变异证伪

- 新增 `apps/aiweb-ego/tests/p18_chrome_layout_rules_tests.rs`（Cargo 自动发现，未改 `Cargo.toml`），直接调用 `aiweb_ego::chrome_layout_rules`，共 **11 个 `#[test]`**（要求 ≥8）：
  - `recti_contains_boundaries_and_saturating_right_bottom`（左右上含/右下不含边界点）
  - `recti_type_shared_with_toon_chrome_and_saturation`（`toon_chrome::RectI` 同一性与 i32 饱和右/下边界）
  - `intersect_and_inside_window_clamp_to_bounds`（相交/窗口夹紧）
  - `build_layout_height_scale_and_narrow_toolbar_boundaries`（标题/标签/工具栏高度比例与窄窗口阈值 200/559/560 等边界）
  - `full_layout_optional_bars_drawer_and_extreme_sizes_never_panic`（书签栏/查找栏/抽屉组合与 `i32::MIN`/`i32::MAX` 极端输入不 panic 不溢出）
  - `tab_strip_zones_thresholds_and_space_cap`（Space 预留区上限与宽度阈值）
  - `tab_slot_safe_math_exact_boundaries_and_huge_counts`（安全槽位精确坐标、`i32::MAX` 宽度与 `usize::MAX` 计数不溢出、单调性）
  - `push_hot_region_clips_and_rejects_non_positive`（热区裁剪与非正宽高原点拒绝）
  - `first_enabled_hit_priority_and_right_bottom_exclusivity`（热区重叠优先级、禁用跳过、右/下边界点排除）
  - `find_highlight_rect_clips_extreme_floats_and_rejects_invalid`（NaN/Inf 拒绝、极大浮点高亮 f64 裁剪安全）
  - `narrow_window_sweep_all_toolbar_and_caption_rects_stay_bounded`（宽 0..599 逐像素宽度扫描边界与槽位有序）
- 直接测试 `p18_chrome_layout_rules_tests`：**11 passed / 0 failed**（rc=0）。测试无 `assert_eq!(x, true)`，workspace `clippy -D warnings` 通过。

| 局部变异名 | 修改片段（`chrome_layout_rules.rs`，临时替换后恢复） | 基线绿 | 变异红 | 失败测试（共 11 个） | 恢复绿 | SHA-256 一致 | 结果 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `recti_right_boundary_lt_to_le` | `&& px < self.right()` → `&& px <= self.right()` | rc=0（11 passed; 0 failed; 0 ignored） | rc=101 `test_failed`（9 passed; 2 failed; 0 ignored，0 `error[E`） | `first_enabled_hit_priority_and_right_bottom_exclusivity`、`recti_contains_boundaries_and_saturating_right_bottom` | rc=0（11 passed; 0 failed; 0 ignored） | True | PASS |
| `tab_slot_end_clamp_to_sub` | `inner_x.saturating_add(tabs_zone_w)` → `inner_x.saturating_sub(tabs_zone_w)` | rc=0（11 passed; 0 failed; 0 ignored） | rc=101 `test_failed`（9 passed; 2 failed; 0 ignored，0 `error[E`） | `narrow_window_sweep_all_toolbar_and_caption_rects_stay_bounded`、`tab_slot_safe_math_exact_boundaries_and_huge_counts` | rc=0（11 passed; 0 failed; 0 ignored） | True | PASS |
| `hot_region_nonpositive_guard_le` | `if r.w > 0 && r.h > 0 {` → `if r.w >= 0 && r.h >= 0 {` | rc=0（11 passed; 0 failed; 0 ignored） | rc=101 `test_failed`（10 passed; 1 failed; 0 ignored，0 `error[E`） | `push_hot_region_clips_and_rejects_non_positive` | rc=0（11 passed; 0 failed; 0 ignored） | True | PASS |

局部变异 **3/3 PASS**（要求 ≥2）：覆盖 `RectI::contains` 右边界 `<`→`<=`、安全槽位末端夹紧方向反转、热区非正宽度/高度守卫 `>`→`>=`。每次均跑整个 `p18_chrome_layout_rules_tests` 目标（非只挑单个测试），红步均为真实断言失败 `test_failed`（rc=101）且无编译错误。

## 7. 统一质量门与 27 个校验器实测

| 检查项 | 结果 | 实测说明 |
| --- | --- | --- |
| `preflight_mutations(Path(worktree), MUTATIONS)` | **0 错误**（`[]`） | 最终恢复全部源文件后复测返回 `[]`；独立脚本确认 **98/98** 条 `fixed` LF 规范化后在对应 `file` 中 `count==1` |
| `MUTATIONS` 数量与顺序 | **98 项，顺序与 HEAD 一致** | 仅 #90/#91/#92 三个 dict 的 `file` 字段变更；其余 95 个 dict 全等；`fixed`/`mutant`/`test`/`target` 全未改 |
| `cargo fmt --all -- --check` | **rc=0** | 仅格式化 `aiweb-ego` 本次改动文件；fmt 后复核全部 `fixed` 未变、preflight 0 错 |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | **rc=0** | 0 告警（新代码无 `assert_eq!(x, true)`） |
| `cargo test -p aiweb-ego --all-targets --offline` | **rc=0，163 passed / 0 failed / 0 ignored** | 14 条 `test result` 行；S2 基线 152 + 新增 11 = **163**，精确闭合（lib 43 + bin 0 + 集成 120） |
| `cargo test --workspace --all-targets --offline` | **rc=0，1187 passed / 0 failed / 2 ignored** | 91 条 `test result` 行；S2 基线 1176 + 新增 11 = **1187**，精确闭合 |
| `tests/scripts/validate_*.py` 共 27 个 | **27/27 rc=0** | 最终代码状态全部通过（名单同 S2，`run_all.sh`/`run_all.ps1` 零 diff） |
| `validate_sec_catalog_{v18,v19,v110,v111}.py --require-guards` | **4/4 rc=0** | 四个校验器加 `--require-guards` 全部实测 rc=0 |
| `tests/scripts/release_gate.py` | **rc=4** | 符合治理红线预期（BLOCKED，不宣称 AC/SEC 验收） |
| 治理/禁改文件零 diff | **全部满足** | `Cargo.toml`（含各 crate）/`Cargo.lock`/`LICENSE`/`SBOM.json`/`test_registry.json`/SEC 文件/`run_all.sh`/`run_all.ps1`/`MANIFEST.sha256`/`README*`/`aiweb-console` 全部文件/`tests/results/red_green_matrix.json` 均未改 |

## 8. 变更与新增文件清单

- `apps/aiweb-ego/src/chrome_layout_rules.rs`（新增）
- `apps/aiweb-ego/tests/p18_chrome_layout_rules_tests.rs`（新增）
- `apps/aiweb-ego/src/toon_chrome.rs`（拆分 13 个分段函数、复用纯规则模块、保留 #80/#93/#94 `fixed` 原样）
- `apps/aiweb-ego/src/lib.rs`（新增 1 行 `pub mod chrome_layout_rules;`）
- `tests/scripts/run_red_green_gate.py`（仅 #90/#91/#92 三个 dict 的 `file` 改为新纯模块路径）
- `evidence/execution_2026-12-31_p18_gui_s3.md`（本证据文件）

## 9. 与主会话交接事项

- 本分支基于 S2 HEAD `fe56357` 独立提交，未 push。请主会话严格按 §8.1 **S2 先合入 `dev` → 再合入 S3** 的顺序合并；本分支相对基线 `fe56357` 在 `run_red_green_gate.py` 上只有 3 行 `file` 变更。
- 合并后按计划在干净合并 HEAD 上运行官方 98 项端到端红绿门禁（脚本 `main()` 隔离 worktree），确认官方 **98/98 PASS** 并由官方脚本生成 `tests/results/red_green_matrix.json`（本 WP 按约束未运行主入口、未改 matrix）。
