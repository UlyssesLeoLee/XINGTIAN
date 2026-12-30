# P14 对抗式审核与调优执行证据（2026-12-30）

## 0. 诚实声明与治理边界（最高优先级）

- 本文档记录 P14 交付后的「对抗式审核并调优」轮次。所有结果均限定为**纯 Rust std 软件夹具与实机窗口交互级证据**，**不宣称 Chromium/Chrome 兼容、功能对等（parity）或安全验收**。
- `SEC_Negative_Catalog_v1.11.md`（`AIPWE-SEC-CAT-012`）保持 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`（24 项守卫映射未改动，4 个锁定守卫测试文件逐字节未改）；SEC v1.0..v1.10 历史目录未改动。
- 56 项计划群组测试在 `test_registry.json` 中全部保持 `status="未执行"`；`tests/results/verified_execution.json` 不存在；`G-P14-1..4` 保持 `achieved=false`、`evidence_file=null`；`release_gate.py` 实测保持 **rc=4（BLOCKED）**。
- ADR/DEC 未代签（`DRAFT_PENDING_SIGNATURE` 与空签署栏未改）；`LICENSE`（MIT）与 `Cargo.toml`（`MIT OR Apache-2.0`）差异未由代理改动。
- 网络诚实边界未放宽：`EgressPolicy::LoopbackOnly` 公网默认关闭；仅回环 `http://`、本地 `file://`、内部 `about:`；`https://` 在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝，绝不降级明文；无 JavaScript、无 WebSocket；标签/书签/历史/Cookie 仅驻留进程内存、重启即丢失（`NOT durable audit evidence`）。

## 1. 协作方式与合并拓扑

按项目长期约定，由两个子代理在独立 `git worktree` + 独立 `CARGO_TARGET_DIR`（均 `F:/XINGTIAN_wt/targets/...`、`--offline`、`-j 2`）并行审核修复，主会话做跨模块审核并在合并后独立复跑全部门禁（不采信子代理自报数字）：

| 分支 | 提交 | 合并回 `dev`（`--no-ff`） | 变更范围 |
| --- | --- | --- | --- |
| `wp-p14-adv-core` | `8f84f92`（rebase 自原 `bb28e8b`） | `86a9a08`（rebase `REBASE_RC=0`） | `http_client.rs`、`browser.rs`、`html.rs`、`workspace.rs` + 2 个新测试 target |
| `wp-p14-adv-ui` | `8aaac05` | `13937eb`（rebase `REBASE_RC=0`） | `toon_chrome.rs`、`browser_window.rs` + 新测试 target `p14_adversarial_ui_regressions` |
| `wp-p14-adv-integration`（主会话） | `1bc2ee1` | `1219b5d`（rebase `REBASE_RC=0`） | `browser_window.rs` + `p14_adversarial_ui_regressions.rs` |

三个正式特性分支均已保留。全部改动未改 `Cargo.toml` / `Cargo.lock`（`Cargo.lock` 仍为 5 个 `[[package]]`、0 个 `source =`）、未新增第三方 crate、未改 `tests/scripts/validate_*.py`、`run_all.sh`/`run_all.ps1` 的校验器集合。

## 2. 对抗发现与修复明细

### A. 内核、HTTP/file 边界与工作区（`wp-p14-adv-core`）

1. **出站 HTTP 请求行/Host CRLF 注入（高）**：`Url` 字段公开，`Url::parse` 后若调用方直接篡改 `query`/`path` 塞入 `\r\nHost: ...` 会绕过 parse 校验进入 `GET {target}` 与 `Host:` 拼接。修复：`http_client.rs` 在 `check_policy`、DNS 与建 socket 之前调用 `request_target_has_unsafe_chars` 拒绝（错误 `http_request_unsafe_characters`）。测试 `http_request_target_crlf_injection_rejected_before_socket` 用回环监听器验证拒绝发生在建 socket 之前。
2. **HTTP 响应头裸 CR 注入 Cookie/后续请求头（高）**：恶意响应 `Set-Cookie: evil=a\rX-Foo: smuggled\r\n` 中的裸 `\r` 原先进 cookie jar 并在后续请求拼成多行头。修复：header 行拒绝除 HTAB 外的控制字符（`header_line_contains_forbidden_control_characters`）。测试 `http_response_bare_cr_in_header_rejected_not_stored_in_cookies`。
3. **`file://` percent 编码 `//` / 反斜杠绕过 authority 形成 UNC 远程路径（高，Windows SMB 外联面）**：`Url::parse` 先归一化 `/` 而 `%2F` 留在段内，`fetch_file` 后解码，`file:///%2F` / `/%2Fserver/share` 解码出 `//server/share` 绕过 authority 检查；`%5C` 注入 `\`、`%00` 注入 NUL。修复：`fetch_file` 在访问文件系统前拒绝非空且非 `localhost` 的 `url.host`（`file_remote_host_not_allowed`），拒绝解码后 `//` 前缀、`\` 与控制字符（`file_path_unc_or_control_not_allowed`），并将 `std::fs::read` 改为 `File::open().take(max_body_bytes+1)` 有界读取，消除先全量分配再查 cap 的内存膨胀。测试 `file_percent_encoded_double_slash_unc_and_backslash_rejected`、`file_fetcher_direct_url_host_cannot_impersonate_remote_authority`。
4. **LoopbackOnly 下 DNS 解析后复核 `SocketAddr`（加固）**：对 `localhost` 解析出的 `SocketAddr` 再检查 `ip().is_loopback()`，防 hosts/DNS 污染把 `localhost` 指到非回环 IP 后直连。
5. **失败 `new_tab(Some(url))` 遗留旧标签 pins（中）**：新标签打开 `https://example.com` 失败提前 `?` 返回，未 `refresh_pins()`，导致 `ws.resolve_pin` 指向旧标签 pin 而 `active_session().resolve_ref` 报 `StaleSnapshot`。修复：错误分支补 `refresh_pins()` 与 `sync_find_for_tab(true)`。测试 `failed_new_tab_target_keeps_workspace_pins_consistent_with_session`。
6. **`agent_open_url` / `agent_activate_pin` 不刷新页内查找（前者也不记历史）**：修复补 `sync_find_for_tab(true)` 与 `record_history_visit()`。测试 `agent_open_url_recomputes_open_find_matches_and_history`、`agent_activate_pin_recomputes_open_find_matches`。
7. **`about:search` / `about:remove-bookmark` 裸前缀误判与跨 Space 搜索词串台（中）**：`about:searchjunk` 被 `starts_with("about:search")` 当作搜索页；Space 0 搜索词经全局 `last_search_query` 泄漏到 Space 1 无 `q` 的 `about:search`。修复：`is_about_search_target` 仅接受精确 `about:search` 或 `search?`/`search#` 后随内容；`remove-bookmark` 要求 `REMOVE_BOOKMARK_PREFIX`（带 `/`）；移除全局 `last_search_query`，改由当前 URL `q` 派生。测试 `about_search_and_remove_prefix_lookalikes_rejected_cleanly`、`omnibox_search_reserved_chars_roundtrip_and_no_cross_space_leak`（含 `%`/`&`/`+`/空格/UTF-8 编码往返）。
8. **书签 URL 未规范化导致去重/toggle 失效（中）**：`ABOUT:guide` 与 `about:guide`、`HTTP://LOCALHOST:8080/a/../b` 与 `http://localhost:8080/b` 被当不同书签。修复：`canonical_bookmark_url`（`Url::parse` 成功用 `to_url_string()`，失败回退原串）统一用于 add/is_bookmarked/toggle。测试 `bookmark_urls_canonicalized_for_dedup_and_current_toggle`。
9. **`find_in_page` 长近失配查询 O(N×M) 分配与 `to_outline_text` O(N²)（性能 DoS）**：12,000 个 `a` 页面配 6,000 字符末尾不同的查询，子代理环境旧 `run_matches` debug 实测 8.16 秒（每个候选位置分配 String 且每字符分配 `Vec<char>`）。修复：每次 run 预计算一次 lower chars 与原字符边界 offsets，用二分边界加切片比较零内层分配（保留 `İ` 展开严格语义与非重叠规则）；`html.rs` `to_outline_text` 的 `raw.chars().last()` 改 O(1) `next_back()`。测试 `find_in_page_partial_lowercase_expansion_and_long_query_safe`（修复后毫秒级通过 `<2s` 阈值）。
- 如实记录的未改边界：`generated_pages` 32 条为 FIFO 淘汰（更新已有键不刷 LRU，极端淘汰后 `go_back` 到已淘汰生成页会停在原处报 `unknown_about_page`，状态不损坏、不 panic）；`agent_open_url` 对内部 `about:` 动态页走 `session.agent_navigate` 原有分工边界；Cookie per-host（跨端口共享）为既有极简模型。

### B. 卡通渲染、热区与窗口交互（`wp-p14-adv-ui`）

1. **极端坐标/浮点/数量整数溢出 panic（高）**：`RectI::right/bottom/contains` 的 `x + w` 在 `i32::MAX` 附近溢出（改 `saturating_add`）；`find_highlights_vp` 在极大有限浮点转 i32 后相加溢出（改 f64 偏移与裁剪后再构造矩形）；标签/Space 槽位 `zone_w * i` 在超大计数时 `i32` 乘法溢出（改 i64 计算，`total_h` 饱和累加）。测试 `adversarial_rect_i_extreme_coordinates_never_overflow`、`adversarial_find_highlight_extreme_floats_never_panic`、`adversarial_huge_tab_and_space_counts_use_safe_slot_math`，外加 320 组 LCG 小尺寸/畸形浮层全流程测试 `adversarial_lcg_small_and_degenerate_sizes_full_pipeline`。
2. **菜单/建议卡片非条目区点击穿透与中键误关底层标签（高）**：卡片标题条、边框、分隔符、禁用行与行间隙无热区，`hit_test_chrome` 透出底层 `CloseTab`/`SelectTab`；`on_mbutton_down` 无 `menu_open` 守卫，菜单打开时中键点卡片空白会关底下标签；菜单覆盖标题栏时非热区位置 `WM_NCHITTEST` 误返回 `caption_drag`。修复：新增 `ChromeAction::MenuSurface` 拦截热区（排在条目之后），中键与左键按下态加 `menu_open` 守卫，底部被截断的不完整行不生成热区。测试 `adversarial_menu_card_surfaces_do_not_leak_underlying_hits` 等。
3. **Esc 分层随焦点漂移（中）**：焦点在 Omnibox 时按 Esc 先关建议层，即使右键/主菜单仍开着。修复：抽出 `top_esc_layer`/`esc_layer_for_focus` 与统一 `dismiss_top_esc_layer`，主窗口、Omnibox EDIT、Find EDIT 三处共用同一层序。测试 `adversarial_esc_layer_priority_is_identical_across_focus_targets`。
4. **菜单键盘导航缺失与 `Ctrl+D` 索引漂移（中）**：菜单打开时 Up/Down 原会转相机/滚页面；`Ctrl+D` 改变书签列表后右键菜单 `Remove Bookmark` 索引漂移可能误删其他书签。修复：新增 `step_enabled_index`（跳过禁用/分隔符并环绕）与 `handle_menu_keyboard`（Up/Down/Enter）；非 Esc 全局快捷键先关菜单。同测试 `adversarial_menu_enabled_navigation_and_middle_click_guard` 覆盖。
5. **建议键盘选中项越出可见行（中）**：10 条建议只画 7 行，Down 可环绕到不可见的 `Some(9)` 并回车打开。修复：`step_suggestion_selection` 限制在 `min(total, 7)` 内。测试 `adversarial_suggestion_keyboard_selection_stays_on_visible_rows`。
6. **Omnibox/查找焦点与 URL 文本不同步、Alt 蜂鸣、按下态残留（中）**：打开查找栏/菜单未清 `omnibox_active`；焦点停在 Omnibox 时执行 `Ctrl+Tab`/`Ctrl+W`/`Ctrl+1..9` 或切标签，`ui.omnibox_active` 置 false 但 `GetFocus()==om` 使同步逻辑跳过地址栏更新，残留旧 URL；查找框右键剪切/菜单粘贴/撤销不发 `WM_CHAR` 导致查找词与模型脱节；Alt 触发 `WM_SYSCHAR`/`SC_KEYMENU` 蜂鸣或卡菜单态；窗口失活未清按钮按下态。修复：统一清态、移焦父窗口并同步 URL；改由 `WM_COMMAND` `EN_CHANGE`（带 `SYNCING` 守卫）统一驱动查找，并在 `position_and_sync_edits` 对账；吞 `WM_SYSCHAR` 与 `SC_KEYMENU`（`Alt+F4` 仍走 `WM_SYSCOMMAND`）；`WM_ACTIVATE(0)`/`WM_KILLFOCUS` 清按下态。判定测试 `adversarial_menu_enabled_navigation_and_middle_click_guard`。
- **性能调优（消除每帧双重光栅）**：原 `render_frame` 每帧为测 `overlay0.viewport` 调用两遍完整 `render_toon_chrome` 像素光栅。新增纯布局函数 `viewport_rect_for_size`（测试 `viewport_measure_matches_full_render_and_avoids_double_raster` 保证与完整渲染 viewport 一致）。

### C. 主会话跨模块补充（`wp-p14-adv-integration`）

- **书签满 100 条添加失败时 Toast 谎报 `"Bookmark removed"`**：`toggle_bookmark_current()` 在「移除成功」和「添加失败（达 `MAX_BOOKMARKS`）」时都返回 `false`，原 `Ctrl+D` 与星标热区把 `false` 直接映射为 `"Bookmark removed"`。修复：新增纯函数 `bookmark_toggle_feedback(&mut BrowserWorkspace) -> &'static str`，按操作前后 `is_bookmarked_current()` 区分 `"Bookmark removed"` / `"Bookmark added"` / `"Bookmark not added (limit reached)"`（不改 `toggle_bookmark_current` 既有返回契约）。回归测试 `adversarial_bookmark_full_limit_never_reports_false_removal`。

## 3. 测试数量口径勘误说明

子代理文字自报中分别提到新 UI 测试「12 个测试函数」、新 workspace 测试「9 个」，系子代理自报笔误。主会话在合并后统一执行 `cargo test --workspace --all-targets --offline` 并按实际测试二进制输出统计，精确计数为：

- `p14_adversarial_core_regressions`：**7 passed**
- `p14_adversarial_workspace_regressions`：**51 passed**
- `p14_adversarial_ui_regressions`：**56 passed**（其中含主会话追加的 `adversarial_bookmark_full_limit_never_reports_false_removal` 1 项）
- 三文件合计 **7 + 51 + 56 = 114** 个新通过用例；全工作区较 P14 初交付（62 目标、1911 passed）净增 **3 个测试目标、+114 passed**，达到 **65 个测试目标、2025 passed / 0 failed / 2 ignored**。本文全部数字以主会话独立实测为准。

## 4. 主会话合并后独立质量门实测

在干净独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/adv-final-verify`（不共享全局或子代理 target）于合并后源码实测：

| 验证项 | 实测结果 |
| --- | --- |
| `cargo fmt --all -- --check` | **rc=0** |
| `cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings` | **rc=0**（零告警） |
| `cargo test --workspace --all-targets --offline -j 2` | **rc=0**：65 个测试目标（65 行 `test result`）合计 **2025 passed / 0 failed / 2 ignored**（ignored 为 `stress_fixture` 默认跳过的 2 项；63 个套件含非零 passed，`aiwebctl` main 0 用例） |
| `bash tests/scripts/run_all.sh`（同一隔离 target） | **rc=0**（跑后无格式化脏改） |
| 27 个离线校验器逐一独立运行 | **27/27 rc=0** |
| SEC `v19`/`v110`/`v111` `--require-guards` | **3/3 rc=0** |
| `tests/scripts/release_gate.py` | **rc=4（BLOCKED，符合预期）** |
| release 二进制构建与 CLI 冒烟（`cargo build --release --offline -j 2 -p aiweb-ego`） | **rc=0**；`aiweb-ego.exe --probe` rc=0（1167 字节）、`--help` rc=0（699 字节） |
| 红线核验 | 56 项 `test_cases` 全为 `未执行`；`verified_execution.json` 不存在；`G-P14-1..4` 均 `achieved=false, evidence_file=null`；自 P13 基线 `0e623d1` 以来 `LICENSE`、各 `Cargo.toml`、ADR/DEC、SEC v1.0..v1.10 的 `git diff` 为空；`Cargo.lock` 5 包 0 `source` |

### 性能实测（主会话在合并后 debug target 上亲自运行 `--nocapture` 基准测试）

`p14_adversarial_ui_regressions` 基准测试实测输出：

- `render_toon_chrome`（1440×920）平均单次：`179.59402ms`；
- `viewport_rect_for_size`（1440×920）平均单次：`1.783µs`；
- 每帧 chrome 软件光栅成本：旧（两次完整光栅）`359.18804ms` → 新（一次完整光栅 + 纯布局测量）`179.595803ms`（降低约 **50.0%**，像素契约测试保持全过）。

## 5. 红绿变异门禁扩展至 98/98（全部真实断言失败）

`tests/scripts/run_red_green_gate.py` 的 `MUTATIONS` 从 **82 扩展至 98 项**（新增 #83..#98 共 16 项，前缀 `P14-ADV-01`..`P14-ADV-16`）：

- **方法**：新增 16 项全部在干净隔离 worktree `F:/XINGTIAN_wt/mutation`（分支 `wp-redgreen-audit`，基点为合并提交 `86a9a08`）与独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/mutation-adv` 中，通过直接导入门禁脚本模块并复用其自身的 `run_test_classified` 逐项执行「绿基线 → 写入变异红 → 恢复绿」。
- **结果**：16 项全部 `red_mutant_rc=101` 且 `red_classification="test_failed"`（`attempts=1`，无 `infra_error`、无编译错误冒充红），`green_baseline_rc=0` 与 `green_restored_rc=0`（分类 `ok`）。跑后 `git -C F:/XINGTIAN_wt/mutation status --short` 为空（全部文件已还原）。
- **前 82 项说明（含发布前审核更正）**：前 82 项的守卫测试函数未被删改（合并后全量 `cargo test` 2025/2025 通过、27 个校验器全过）；82→98 时 1..82 条目记录沿用了此前阶段的实测结果并追加本轮新测的 16 条（合计矩阵文件当时记录为 **98/98 `passed=true`（`all_passed=true`）**，属增量实测口径，**并非 98 项在同一次全量门禁运行中的复测**）。发布前审核进一步发现：上述“原 82 项的 `fixed` 片段未被删改/漂移”的判断并不准确——其中 **#77（`toggle_bookmark_current`）与 #78（`open_omnibox` 的 `LocalSearch` 分支）的 `fixed` 定位片段**因前期书签 URL 规范化（`url` → `canonical`）及移除跨 Space 共享的 `last_search_query` 赋值等源码改动，已与当时 HEAD 源码失配（属未对前 82 项全量重跑所遗留的陈旧片段，旧脚本只在运行循环内遇到才报错中断）。v0.14.0 发布前已修正 #77/#78 的 `fixed`/`mutant` 定义，并在门禁脚本中新增**写任何源码与写矩阵前的全量 98 项预检**（要求每个 `fixed` 在 LF 规范化后恰好匹配 1 次，预检失败直接返回 rc=2 且不写矩阵）及字节级 `try/finally` 精确还原。最终 98 项完整矩阵由主会话合并全部代码修复后用修好的门禁脚本在同一当前 HEAD 隔离 worktree 中完整重跑重新生成（此前矩阵的 98/98 记录仅作增量实测历史口径保留）。红绿门禁仅为夹具级证据，非浏览器兼容或安全验收。

## 6. 真机 Windows GUI 对抗回归实测与截图

在合并后构建的 `aiweb-ego.exe` 上用 Python ctypes（`SetProcessDpiAwarenessContext(-4)`、`AttachThreadInput`、同步 `SendMessageW`、`EM_SETSEL`、实时 `GetClientRect`）驱动真实窗口完成以下检查（完整记录见 `evidence/p14_adv_gui_smoke.log`）：

1. 初始窗口 `about:home`；通过 Omnibox 输入本机 `127.0.0.1:<port>/index.html` 打开自建回环 HTTP 200 页面（标准 `Server`/`Date`/`Content-Type`/`Content-Length` 头）——确认新增请求/响应头控制字符检查**不误伤标准回环 HTTP**，状态栏显示 `HTTP 200`，页面正常渲染中文 `支持 native browsing 支持`，主窗口标题含 `AdvLocalPage`。
2. 查找栏输入 `支持`：计数 `1/2`，页面两处 `支持` 出现琥珀色高亮框。
3. **Esc 分层实机验证（修复 #3）**：打开 `≡` 主菜单（截图 `p14_adv_gui_menu_open.png`，可见 `Reset Zoom` 与 `Release to Agent` 灰化禁用态），再把键盘焦点切到 Omnibox 后按一次 Esc：菜单卡片干净关闭、页面回到 `about:home` 无残留菜单遮挡（对比截图 `p14_adv_gui_menu_closed_after_esc.png`）。
4. `Ctrl+D` 收藏当前页：书签栏出现 `★ AdvLocalPage` 胶囊（含独立 `×` 删除钮）、工具栏星标点亮、右上角弹出 `Bookmark added`（截图 `p14_adv_gui_bookmark_toast.png`）。
5. 最后点击卡通标题栏关闭按钮（实时客户区 `w-21, 17`），进程 10 秒内优雅退出，**退出码 `0`**，无残留 `aiweb-ego.exe` 进程。

### 实机截图 SHA-256

| 文件 | 字节数 | SHA-256 |
| --- | --- | --- |
| `evidence/p14_adv_gui_loopback.png` | 33246 | `674709804df599fd17d91feacad87cd8c37e0401db9af4a0afc3851d9db998ff` |
| `evidence/p14_adv_gui_menu_open.png` | 48123 | `f97f7adc0b35f9e2d72eff9da7290ac657d4efa6a92d4bd344cb5943d70e3c9e` |
| `evidence/p14_adv_gui_menu_closed_after_esc.png` | 44510 | `cb6a6c44d520b3e961dcc9a456b598fff381829a421137395f016bad2c1c42c7` |
| `evidence/p14_adv_gui_bookmark_toast.png` | 34083 | `9b5a45d6f44a5554a8e441fe5c7f0c816ad1bdbe52d649f17625cb10093179c9` |

四张截图均已用视觉检查逐张确认正立、清晰且无灰色原生控件。

## 7. 诚实边界重申

本轮加固的是 HTTP 报文注入拒绝、本地文件路径解析边界、状态同步与卡通 UI 交互鲁棒性与性能；它**不等于** OS 级浏览器沙箱、Chromium 兼容或安全验收。公网仍默认关闭、无 HTTPS/JS/WebSocket、内存态数据重启即失；56 项群组计划测试仍未执行，`release_gate` 仍为 `rc=4`。
