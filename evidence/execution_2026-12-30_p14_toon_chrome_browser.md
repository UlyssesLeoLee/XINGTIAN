# P14 全窗口美式卡通渲染与 Chrome 风格基础浏览交互交付证据（2026-12-30）

> 本文件记录 P14 的真实目标、架构改造、分支与合并历史、内核/工作区/渲染/窗口契约、红绿门禁 72→82 新增变异明细、SEC v1.11 24 项守卫映射，以及留给主会话合并前后独立实测回填的最终验证块。P14-05 文档治理子分支只运行纯 stdlib 只读 Python 离线校验器，不伪造全量测试、82 项红绿或 GUI 实机冒烟数字；所有未在本分支实测的项目均保留明确占位标记，由主会话用真实测量值替换并确认文件中不再残留任何 `@` 双写占位符。

## 1. 目标、用户需求与交付边界

- **用户原始需求**：“整体都应该卡通渲染风格，网页浏览基础功能要对标谷歌的浏览器”。
- **界面目标的落地解释**：P13 虽然实现了原生网页子集与卡通 3D 辅助，但 Win32 窗口外围仍有 19 个灰色原生 `BUTTON`/`LISTBOX`/`STATIC` 子控件（按钮、空间列表、日志列表与静态标签），与美式卡通风格割裂，且标签页、书签栏、地址栏建议下拉、页内查找栏、悬停链接 URL 气泡等 Chrome 常见浏览部件缺失。P14 将整个窗口内容区（含自绘标题栏、标签栏、工具栏、地址栏外框、书签栏、菜单、抽屉、状态栏）统一改为纯软件美式漫画卡通渲染。
- **功能对标的落地解释**：“对标谷歌的浏览器”严格解释为对标 Chrome 的**基础浏览交互**（multi-tab、omnibox、bookmarks bar/star、history、find-in-page、page zoom presets、link hover status bubble、context menu、keyboard shortcuts），**不是**对标 Blink/V8/Chromium 引擎兼容性，**不是**功能对等（functional parity）Chrome 或 ego(lite)，**不是**完整 HTML5/CSS3 符合性声明。
- **交付位置与基线**：文档与治理包在独立 worktree `F:/XINGTIAN_wt/p14-05-docs`、分支 `wp-p14-05-docs-governance` 完成，起点为 `dev` 提交 `056bc13`（已含 P14 代码两波合并与 82 项红绿门禁扩展）。本分支只提交指定的 10 个文件，不 merge 或 rebase `dev`。
- **供应链与语言边界**：全工作区 5 个 crate 均只依赖 Rust `std`；`Cargo.lock` 中仅有 5 个工作区包（无 `source` 字段的第三方包为零）。`apps/aiweb-ego` 经标准 path 依赖 `aiweb-core`。`win32.rs` 只添加纯 FFI 声明与常量，不引入外部 crate。

## 2. 治理红线（全程未违背）

1. **公网默认关闭（公网保持关闭）**：默认 `EgressPolicy::LoopbackOnly`，仅放行回环 `http://`（`127.0.0.1`、`localhost`、`::1`）、本地 `file://` 与内部 `about:` 页面。Omnibox 的本地搜索与历史/书签管理页均为内部 `about:` 生成页，不联网。
2. **HTTPS/TLS 边界**：纯 std 无 TLS；`https://` 在建立任何 socket 前以 `https_tls_unsupported_pure_std` 返回错误，绝不降级为明文 `http://`。
3. **无脚本、无 WebSocket、无磁盘状态持久化**：不执行 JavaScript，不支持 WebSocket；Cookie、标签页、停放会话、书签、历史、生成页缓存与 Snapshot `@N` 引用仅驻留进程内存，进程重启即丢失，**NOT durable audit evidence**。
4. **非越界宣称**：不宣称 Chromium/WebKit/Gecko 或 Chrome 兼容、完整 HTML5/CSS3 符合、与 Chrome 或 ego(lite) 功能对等、OS 沙箱、安全验收或持久化审计证据。SEC v1.11 状态严格为 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`。
5. **门禁与测试登记不动**：`tests/results/test_registry.json` 中 56 项计划测试全部保持 `未执行`（文件未改）；`tests/results/verified_execution.json` 不存在（未创建）；`release_gate.py` 未修改，保持 **rc=4（BLOCKED）**；`G-P14-1`..`G-P14-4` 全部 `achieved=false`、`evidence_file=null`。
6. **签名与许可不动**：所有 ADR/DEC 保持 `DRAFT_PENDING_SIGNATURE` 且签名行空白；`LICENSE`（MIT 文本）与 `Cargo.toml`（`MIT OR Apache-2.0`）差异保持原样待所有者决策。
7. **文件保护**：`Cargo.lock`、`MANIFEST.sha256`、`tests/results/red_green_matrix.json`、`docs/WBS_Phase13_v1.0.md`、SEC v1.0..v1.10 十一份历史目录、`docs/design/SEC_Negative_Catalog_v1.0.md`..`v1.10.md` 对应既有校验器以及全部 `*.rs` 源码均未在本分支修改，保持字节一致。

## 3. 架构：P13（前）与 P14（后）对照

| 维度 | P13（改造前） | P14（改造后） |
| --- | --- | --- |
| 顶层窗口框架 | 标准原生窗口非客户区标题栏 | `WM_NCCALCSIZE`/`WM_NCPAINT`/`WM_NCHITTEST` 自绘卡通标题栏；标题空白区返回 `HTCAPTION` 支持拖动与双击最大化/还原，非最大化四边 6px 原生缩放命中 |
| 子窗口 HWND 构成 | 19 个原生灰色子控件（原生 BUTTON / LISTBOX / STATIC 与 URL EDIT） | **无任何灰色原生 BUTTON/LISTBOX/STATIC 子控件**；仅保留 **2 个无边框奶油色 `EDIT` 子窗口**（Omnibox 地址输入与 Find 查找输入）用于系统 IME、光标与文本编辑 |
| 按钮/标签/菜单绘制 | Win32 原生按钮样式，与卡通 3D 场景风格不统一 | `toon_chrome.rs` 纯软件 BGRA 美式漫画绘制：半色调网点、3px 左右粗黑描边、偏移投影、黄/橙/青/薄荷绿/粉高饱和色板、S1–S4 Space chips、书签胶囊、漫画卡片菜单 |
| 文字呈现 | GDI `TextOutW` 与 5x7 软件字体混用 | 离屏 DIB 帧缓冲上叠加 GDI `ExtTextOutW`（`ETO_CLIPPED` 裁剪到对应卡通面板矩形）输出清晰抗锯齿文字，页面像素纹理直接拷贝进视口区域 |
| 帧提交与截图 | 多控件各自重绘，存在子窗口遮挡/拼缝 | 全部自绘元素写入**单张离屏 `CreateDIBSection` BGRA 帧**后一次 `BitBlt` 上屏；原生 EDIT 仅覆盖在对应奶油输入内框上，`PrintWindow` 可捕获完整卡通 chrome |
| 标签/书签/历史模型 | 每 Space 1 个 `BrowserSession`，无多标签列表、书签与历史页 | `BrowserWorkspace` 每 Space 维护标签 ID/标题列表 + 活跃会话 `sessions[s]` + 停放会话 `parked: HashMap<(usize, u64), BrowserSession>`，并提供书签、历史、Omnibox 分类/本地搜索与查找游标 |
| 页面命中与反馈 | 点击后导航，缺少悬停 URL 反馈与查找/缩放 UI | 内核 `link_at` 只读链接命中驱动左下悬停 URL 气泡；`find_in_page` 驱动高亮叠加与 `i/N` 计数；17 档缩放预设驱动整页几何重排 |

## 4. 工作包与分支/合并历史（只读 git 日志核实）

以下哈希均在文档分支中以只读 `git log` / `git show` 核实（Python 校验器本身绝不调用 git）。两波并行分支经 rebase 后以 `--no-ff` 并入 `dev`；特性分支保留。

| 波次 / 环节 | 正式 WP / 归属 | 分支名称 | 原提交 / rebase 后提交 | `dev` 合并提交 | 内容摘要 |
| --- | --- | --- | --- | --- | --- |
| 脚手架（Wave 1 前置） | P14-02 接口契约 | `dev` 主脚手架提交 | `8ad0b2d` | `8ad0b2d`（直接提交） | `toon_chrome.rs` 纯 std 接口契约脚手架并在 `main.rs` 挂载模块 |
| 脚手架（Wave 2 前置） | P14-03 接口契约 | `dev` 主脚手架提交 | `23c5468` | `23c5468`（直接提交） | `workspace.rs` 增加 262 行 Chrome 契约桩，供 Wave 2 并行集成编译对齐 |
| Wave 1 内核原语 | P14-01 | `wp-p14-01-kernel-basics` | `f9290ed` | `e766447` | `browser.rs` 历史可用性、17 档缩放、最小面积 `link_at`、字符安全 `find_in_page`、32 项生成页缓存与 `chrome_basics_regressions.rs` |
| Wave 1 卡通渲染器 | P14-02 | `wp-p14-02-toon-chrome` | 原 `297f140` / rebase 后 `5cadb1c` | `9f070d3` | `toon_chrome.rs` 全窗口卡通 BGRA 渲染、overlay 热区与优先级及 `toon_chrome_regressions.rs` |
| Wave 2 工作区模型 | P14-03 | `wp-p14-03-workspace-chrome` | `30f6806` | `8656b73` | `workspace.rs` 多标签停放会话、书签/历史、Omnibox 分类/本地搜索、查找/缩放代理及 `chrome_workspace_regressions.rs` |
| Wave 2 窗口集成 | P14-04 | `wp-p14-04-window-integration` | 原 `aec5594` / rebase 后 `b41ac34` | `ba86b08` | `browser_window.rs` 统一卡通窗口、自绘标题栏、仅 2 个无边框 EDIT、Chrome 快捷键与菜单/右键分发，`win32.rs` 仅 FFI 增量及 `toon_window_dispatch_regressions.rs` |
| 门禁与 CRLF 修正 | 治理收口（归入 P14-05 基线） | `dev` 直接提交 | `056bc13` | `056bc13` | 源码守卫比较前统一规范 CRLF→LF；`run_red_green_gate.py` 扩展 #73..#82，计划总数 72→82 |
| 文档与治理同步 | P14-05 | `wp-p14-05-docs-governance` | 见本分支最终提交（基点 `056bc13`） | 由主会话在合并时生成 | 本证据、阶段 WBS/索引/校验器、SEC v1.11/校验器、`run_all.sh`/`run_all.ps1` 各 27 校验器、主 WBS §11.10、双语 README |

> 子分支基线说明：P14-05 文档分支从 `056bc13` 切出，按治理要求不自行 merge `dev` 也不 rebase。合并回 `dev` 后由主会话统一执行全量 cargo 测试、82 项红绿复核、Windows 实机 GUI 冒烟与 `MANIFEST.sha256` 重算，并可将索引中 P14-05 的 `status` 从 `in_progress` 改为 `delivery_synced`（`scope` 保持 `planning_only`；两者均为 `validate_wbs_phase14.py` 白名单合法 token）。

## 5. 分层实现与验证细节

### 5.1 内核原语（P14-01，`crates/aiweb-core/src/browser.rs`）

- **历史可用性**：`can_go_back()` 为纯只读检查 `!self.back_stack.is_empty()`；`can_go_forward()` 为 `!self.forward_stack.is_empty()`。工具栏 Back/Forward 卡通按钮与右键菜单 Back/Forward 的 `enabled` 标志直接取自该状态，配合渲染层禁用不可点与窗口分发守卫形成双重保护。
- **17 档缩放预设**：`pub const ZOOM_STEPS: &[f32] = &[0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0]`（对应 25%、33%、50%、67%、75%、80%、90%、100%、110%、125%、150%、175%、200%、250%、300%、400%、500%）。
- **缩放布局算法**：`compute_scaled_layout` 先以 `z = sanitize_zoom(zoom)` 清理非有限值并夹取到 `0.25..=5.0`（非有限回退 `1.0`），然后执行 `scale_layout(layout_document(doc, styles, viewport_width / z), z)`：先以逻辑宽度 `vw / z` 排版，再把盒矩形、文本 run 几何与 `run.font_size` 统一乘以 `z`。因此文本与换行随缩放真实重排，而不是简单位图拉伸。
- **纯重排无副作用**：`set_zoom` 只更新 `self.zoom` 并调用 `relayout()`，不 push 历史、不递增页面代际；随后把 `scroll_y` 夹取到新的最大可滚动区间。`zoom_in`/`zoom_out` 以 `cur ± 0.005` 容差查找相邻预设并在首尾夹取，`reset_zoom` 恢复 `1.0`。缩放存于会话内，跨导航、重载与前进/后退保持。
- **最小面积链接命中 `link_at`**：输入视口坐标 `(x, viewport_y)`，换算 `page_y = viewport_y + self.scroll_y` 后调用 `hit_test(&self.layout, x, page_y)`；若区域 `kind != InteractiveKind::Link`（按钮/非链接控件、纯文本或空白）直接返回 `None`；是链接则用当前 URL `resolve` 相对 `href` 后返回绝对 URL 字符串。底层 `hit_test` 取包含该点的最小面积匹配，避免父容器抢命中。该函数只读、从不触发导航。
- **页内查找 `find_in_page`**：查询先 `trim()`，空串返回空 `Vec`；小写化使用 `chars().flat_map(|c| c.to_lowercase())` 以支持一个字符小写展开为多个字符的 Unicode 情形。`run_matches` 同样按 `chars()` 滑动窗口累积小写字符直到 `cand_chars == q_char_len`，按字符索引而非字节索引推进并前进 `end`（非重叠消费），返回 `(start, end, matched_text)`。结果矩形为页面空间水平子矩形 `x = run.rect.x + run.rect.w * (start / total)`、`w = max(4.0, run.rect.w * (end-start) / total)`。按绘制顺序扫描 `PaintItem::Text`，总数上限 `MAX_FIND_MATCHES = 500`。整个过程只读、不修改 DOM/历史/滚动。`scroll_to_y` 直接夹取到合法滚动范围（非有限值不改状态）。
- **生成 HTML 有界缓存**：`MAX_GENERATED_PAGES = 32` 的实例内存缓存保存调用方生成的 `about:` 页面 HTML。`load_generated_html` 仅接受 `about` scheme（否则返回 `generated_page_requires_about_url`），原地替换当前文档并刷新当前历史项而不压栈；`navigate_generated_html` 同样校验 scheme，先解析/布局成功后再把旧 URL 压入 `back_stack`、清空 `forward_stack` 并提交新代际，失败时原页面与历史完全不变。缓存记录 display URL 与 canonical URL 两种键，超 32 项按最旧淘汰。回退/前进到缓存中的 `about:` URL 时从缓存恢复 HTML 重建文档/样式/布局，使 `about:history`、`about:bookmarks`、`about:newtab`、`about:search?q=...` 的回退/前进/刷新不丢内容。

### 5.2 工作区模型（P14-03，`apps/aiweb-ego/src/workspace.rs`）

- **每 Space 标签与停放会话**：4 个 Space 对应 `contract::SPACE_IDS = ["space-alpha", "space-beta", "space-gamma", "space-delta"]`。`BrowserWorkspace` 保留原有 `sessions: [BrowserSession; 4]` 公开字段语义——`sessions[s]` 始终镜像 Space `s` 当前活跃标签的会话，使全部既有 `BrowserWorkspace` 公开 API 与 43+ 项既有测试继续编译并通过；每个 Space 另有标签元数据列表，非活跃标签的独立 `BrowserSession` 存放在 `parked: HashMap<(space_idx, tab_id), BrowserSession>`。
- **切换与关闭语义**：切换活跃标签时把当前 `sessions[s]` 移入 `parked`（键为旧标签 ID），从 `parked` 取出目标标签会话放入 `sessions[s]`。后台新标签（中键链接、Ctrl+点击、`open_in_new_tab(..., true)`）创建会话并放入 `parked`，保持原活跃标签焦点（红绿变异 #76 专门守卫此行为）。关闭标签支持关闭活跃、非活跃与最后 1 个标签：关闭最后 1 个标签时重置为干净新标签会话而不让 Space 无会话；关闭某 Space 标签时同步清理该 Space 的停放项。
- **书签模型**：`MAX_BOOKMARKS = 100`。`toggle_bookmark_current` 若当前规范化 URL 已在 `bookmarks` 中则 `remove_bookmark(pos)` 并返回 `false`（红绿变异 #77 守卫删除分支未被空操作替换），否则在未达上限时插入。`about:bookmarks` 渲染书签列表与 `about:remove-bookmark/<i>` 删除链接；工作区拦截该内部链接执行 `remove_bookmark(i)` 后原地刷新当前 `about:bookmarks` 视图（保持历史可用），越界索引安全忽略。
- **历史模型**：`MAX_HISTORY_ENTRIES = 200`。每次有效导航把规范化 URL 记录到内存历史前端（最新优先），同 URL 去重后截断到 200 条。`Ctrl+H` 或菜单 History 通过 `open_in_new_tab("about:history", false)` 在新标签打开历史页；`open_target` 专门拦截 `about:clear-history` 清空内存历史并重绘历史页（红绿变异 #79 守卫该命令分支不被跳过）。
- **Omnibox 分类与建议**：`classify_omnibox`/`OmniboxResolution` 把输入分为完整可解析 URL（`http://`/`https://`/`file://`/`about:`）、本地文件路径、裸 `localhost` / `127.0.0.1`（含可选端口/路径）自动补 `http://` 的简写，以及普通文本查询。普通查询走 `OmniboxResolution::LocalSearch(query)`：在内存历史、书签、各 Space 标签标题/URL 与当前页可见链接中做不区分大小写过滤并分组渲染为 `about:search?q=<percent-encoded>` HTML，顶部附诚实提示说明公网 LoopbackOnly 关闭、本结果仅为本地浏览数据搜索（红绿变异 #78 守卫该分支未被改成打开 `about:home`）。建议列表 `omnibox_suggestions` 有界、去重且 Unicode 安全。
- **查找与缩放代理**：`set_find_open`、`set_find_query`（实时输入即调用）、`find_next`/`find_prev` 维护当前查询的匹配列表与游标并在 `1..=N` 环绕（空结果时游标归零），同步把当前匹配滚动进视口并通过内核缩放后坐标映射成纹理高亮矩形供 `toon_chrome` 混合绘制。`zoom_in`/`zoom_out`/`reset_zoom` 委托当前活跃会话并触发查找高亮矩形按新缩放重算。

### 5.3 全窗口卡通渲染器（P14-02，`apps/aiweb-ego/src/toon_chrome.rs`）

- **纯软件图元**：自研 BGRA 像素缓冲填充、粗线矩形描边、圆角/胶囊近似、偏移 `drop shadow` 矩形、斜向半色调网点背景与五角星/图标像素矢量。调色板包含卡通黄 `(255,212,40)`、橙、青、薄荷绿、粉与奶油底 `EDIT_CREAM = (255,253,244)`，黑色描边贯穿标题栏、标签、按钮、Omnibox 外框与菜单卡片。
- **组成部件**：自绘标题栏（窗口图标/标题 + 最小化/最大化/关闭三键）、标签条（活跃/非活跃漫画标签、`×` 关闭热区、`+` 新建热区与右侧 S1–S4 Space chips）、工具栏（Back/Forward/Reload/Home 含 `enabled` 标志、书签星标、查找、抽屉、`≡` 主菜单）、Omnibox 外框（scheme 提示徽标 ABOUT/HTTP/HTTPS/FILE 等、星标填充态、缩放 `%`、Go 按钮与菜单按钮）、可开关书签栏胶囊、查找栏（计数文本与上下/关闭按钮）、主菜单/右键菜单漫画卡片（禁用项灰化、分隔线不可命中）、右侧 Snapshot @N & Log 抽屉（抽屉打开时压缩视口宽度而不与视口重叠）、左下链接悬停 URL 气泡、Toast 卡片、底部深色/黄色状态栏与诚实横幅。
- **热区与优先级**：`render_toon_chrome(w, h, bgra_page_pixels, &view)` 返回 `(bgra_frame, ChromeOverlay, ...)`，`ChromeOverlay` 包含 `hot_regions`、`caption_drag` 与 `viewport` 等矩形。`hit_test_chrome` 按优先级检查：最上层模态/浮层（右键菜单、主菜单、Omnibox 建议下拉）先于其下方区域；标签上的关闭 `×` 热区先于标签主体 `SelectTab`；禁用热区（`enabled == false`，如空历史时的 Back）不触发对应动作；最后回退到普通工具栏/视口/`caption_drag`。
- **文本布局与宿主分工**：`toon_chrome` 输出文本绘制指令/矩形供窗口层用 GDI `ExtTextOutW` 在 `ETO_CLIPPED` 下写入离屏 DIB，2 个原生 `EDIT` 的位置与样式同步到奶油色内框，聚焦态以黄色粗描边标示。

### 5.4 窗口集成、快捷键与分发（P14-04，`browser_window.rs` + `win32.rs`）

- **窗口消息与非客户区**：窗口类保持 `AIWEB_NATIVE_BROWSER_3D_CLASS`，初始尺寸 1440×920。`WM_NCHITTEST` 在非最大化时先检测四边/四角 `< 6` 或距右/下 `< 6` 像素返回 `HTLEFT`/`HTRIGHT`/`HTTOP`/`HTBOTTOM`/四角码；其余点查 `LAST_CHROME_OVERLAY`：命中任意热区返回 `HTCLIENT`，落在 `caption_drag` 返回 `HTCAPTION`，其他返回 `HTCLIENT`。`WM_NCLBUTTONDBLCLK` 在 `HTCAPTION` 上切换最大化/还原。`F11` 切换无边框全屏（保存并恢复原窗口矩形）。非 Windows 平台 `run` 返回 `PLATFORM_UNSUPPORTED`（主程序 rc=3）。
- **单帧渲染**：`render_toon_chrome` 生成 BGRA 与 overlay 后，把当前页 BGRA 纹理按缩放/视口与查找高亮合成进视口，再经 GDI `ExtTextOutW` 写入文字，同步两个无边框 `EDIT` 的位置/文本（避免打断 IME 组合输入时强行重置光标），最后一次呈现离屏 DIB。
- **快捷键完整核对**（与 `handle_accel` 源码一致）：`Ctrl+T` 新标签并聚焦全选 Omnibox；`Ctrl+W` 关闭当前标签；`Ctrl+L` 聚焦全选并打开建议；`Ctrl+D` 切换星标并弹 Toast；`Ctrl+F` 打开并聚焦查找框；`Ctrl+R`/`F5` 刷新；`Ctrl+H` 新标签打开 `about:history`；`Ctrl+B` 或 `Ctrl+Shift+B` 切换书签栏（源码中 `0x42` 分支同时覆盖按 Ctrl 的 B 与 Shift+B）；`Ctrl+Shift+O` 新标签打开 `about:bookmarks`；`Ctrl+Tab`/`Ctrl+Shift+Tab` 切换标签；`Ctrl+=`/`Ctrl++`/`Ctrl+小键盘+` 放大，`Ctrl+-`/`Ctrl+小键盘-` 缩小，`Ctrl+0` 复位；`Ctrl+1..9` 选标签；`Alt+Left`/`Alt+Right` 后退/前进；`Alt+1..4` 切 Space（`Alt+F4` 不拦截交系统关闭）；`F3`/`Shift+F3` 下/上一查找匹配；`F11` 全屏；`F12` 切换抽屉；`Esc` 分层关闭（右键菜单 → 主菜单 → 建议下拉 → 查找栏 → 全屏，每次只关最上层一项）。
- **EDIT 子类化细节**：Omnibox `EDIT` 内 `Enter` 提交输入或选中建议，`Up`/`Down` 在有建议时循环移动 `selected_suggestion`，`Esc` 清空建议并把 Omnibox 文本恢复为当前页 URL，`Ctrl+L` 在框内也全选并刷新建议；`WM_KILLFOCUS` 不清空建议（避免点击建议行在 `WM_LBUTTONUP` 前丢失目标）。查找框 `EDIT` 的 `WM_CHAR`/`WM_PASTE`/`Backspace`/`Delete`/`Ctrl+V/X/Z` 后读取最新文本做实时查找且不在过程中 `SetWindowTextW` 以免光标跳动（支持 IME 中文经 `WM_CHAR` 上屏后即时查找）；`Enter`/`Shift+Enter` 跳下一/上一匹配并保持焦点，`Esc` 关闭查找栏。
- **主菜单与右键分发**：主菜单项顺序固定为 New Tab (`Ctrl+T`)、Close Tab (`Ctrl+W`)、分隔线、History (`Ctrl+H`)、Bookmarks (`Ctrl+Shift+O`)、Bookmarks Bar (`Ctrl+Shift+B`)、分隔线、Find in Page (`Ctrl+F`)、Zoom In (`Ctrl++`)、Zoom Out (`Ctrl+-`)、Reset Zoom (`Ctrl+0`)、以及 P13 人机交接/Space/Scope/Local Demo 等条目（具体顺序由 `main_menu_entries` 与分发测试固定）。`dispatch_main_menu_command` 先查 `main_menu_entry(...).enabled`：分隔线、越界或禁用项（例如 100% 缩放时的 Reset Zoom、无历史时的 Back）一律不执行（红绿变异 #81 守卫）。
- **上下文菜单**：按链接目标、书签项或页面背景生成不同 `MenuCommand` 序列，保证命令去重、分隔线无热区；`dispatch_context_menu_command` 对 `None` 安全忽略，对 `CopyLinkUrl` 把链接 URL 写入 `copied_link_out: &mut Option<String>` 供 Win32 宿主写 `CF_UNICODETEXT` 剪贴板并弹 Toast（红绿变异 #82 守卫输出缓冲不被写成 `None`），同时正确分发缩放、查找与 Back/Forward 可用标志。
- **P13 保留能力**：`dispatch_scene_click` 继续支持 `SceneClickTarget::Dock(DockAction::{Back,Forward,Reload,Home})`、`Space(i)`、`Pin(i)` 与 `PageUv(u,v)` 路由（红绿/回归测试实测验证）；3D 视口点击、`@N`、S1–S4 卡片、4 个 3D dock 键、Hand off / Take over / Release（主菜单入口）、Snapshot & Log 抽屉与 F12 均保留。

## 6. 红绿门禁：#1..#72 来源回顾与新增 #73..#82

### 6.1 既有 #1..#72 的分阶段构成

红绿门禁机制是在**隔离 worktree** 中应用单点源码变异（mutant），确认指定回归测试**真实断言失败（红，退出码非零且为测试失败而非编译错误）**，恢复修复后再确认测试**通过（绿，rc=0）**，并把来源与结果写入 `tests/results/red_green_matrix.json`（本分支不修改该文件）。

- **#1..#8（8 项，P1）**：初始对抗评审核心修复（页面/快照/定位与并发动作边界），默认 target `adversarial_regressions`，包默认 `aiweb-core`。
- **#9..#11（3 项，P2）**：时钟租约/effect journal/错误码等 P2 安全夹具修复（总数至 11）。
- **#12..#15（4 项，P3）**：A2A 任务、handoff、上下文预算/观测引用等 P3 夹具修复（总数至 15）。
- **#16..#19（4 项，P4）**：origin/SSRF/credential broker/resource/network/sandbox admission 安全边界夹具修复（总数至 19）。
- **#20..#23（4 项，P6）**：localhost 场景运行台修复；支持可选 `package` 字段（如 `aiweb-console`），总数 19→23。
- **#24..#27（4 项，P7）**：批量场景未知 ID 拒绝、报告 fixture-only 标志、reset 与会话日志追加修复，总数 23→27。
- **#28..#35（8 项，P8）**：#28..#34 覆盖契约/transcript/HTTP 契约路由（总数至 34），#35 为 P8-07 本地回环 HTTP `Content-Length` 循环读取分帧修复（总数至 35）。
- **#36..#43（8 项，P9）**：步骤轨迹/规范快照核心、诊断 UI 与诊断 API 路由修复，总数 35→43。
- **#44..#49（6 项，P10）**：独立有头二进制 `aiweb-headed` 契约、CLI 与模型修复，总数 43→49。
- **#50..#55（6 项，P11）**：`aiweb-ego` 契约/语义/3D 管线修复（含 `"bin": true` 支持 `#[cfg(test)]` 单元测试目标的机制），总数 49→55。
- **#56..#60（5 项，P12）**：评审整改（epoch 单调、handoff/take-over 代际推进、用户控制拒绝 Agent 写入、WebGL 闭壳描边深度偏置与 API 派生状态），总数 55→60。
- **#61..#68（8 项，P13 内核）**：相对 `..` 归一化、HTTPS 明文降级拒绝、HTTP body 上限、HTML void 元素栈、CSS 特异性元组顺序、布局 `display:none` 跳过、快照代际引用失效与 Agent 导航 epoch 围栏（测试包 `aiweb-core`）。
- **#69..#72（4 项，P13 3D UI）**：工作区 pins 代际检查、3D 四边形 UV 映射、3D Back dock 动作与 `agent_open_url` 交接 epoch 围栏（测试包 `aiweb-ego`）。P13 结束时总数为 **72**。

### 6.2 P14 新增变异 #73..#82（计划总数 72→82）

下表逐项摘自当前 `tests/scripts/run_red_green_gate.py` 的 `MUTATIONS` 列表（索引 73–82）。#73–#75 守卫内核 `browser.rs`，#76–#79 守卫工作区 `workspace.rs`，#80 守卫卡通渲染 `toon_chrome.rs`，#81–#82 守卫窗口分发 `browser_window.rs`。注意 #73–#80 的守卫测试函数名**不以 `red_p14_` 开头**（普通描述性测试名），只有 #81、#82 的测试名带 `red_p14_04_` 前缀。

| 编号 | 缺陷（defect） | 被变异文件 | package | target（`--test`） | 守卫测试函数 | fixed 摘要（修复态） | mutant 摘要（变异态） |
| --- | --- | --- | --- | --- | --- | --- | --- |
| #73 | `link_at` 忽略链接类型，对非链接控件也返回 URL | `crates/aiweb-core/src/browser.rs` | `aiweb-core` | `chrome_basics_regressions` | `link_at_resolves_links_and_skips_controls_text_and_empty_area` | 判断 `if region.kind != InteractiveKind::Link` 时返回 `None` | 条件改为 `if false`，使非链接控件也继续解析 `href` 返回 URL |
| #74 | `find_in_page` 查询串未小写化导致大小写敏感回归 | `crates/aiweb-core/src/browser.rs` | `aiweb-core` | `chrome_basics_regressions` | `find_in_page_is_case_insensitive_ordered_and_read_only` | `trimmed.chars().flat_map(\|c\| c.to_lowercase()).collect()` | 去掉 `flat_map(to_lowercase)`，仅 `chars().collect()` 保持原大小写 |
| #75 | 缩放重排不缩放字号，文本字体大小恒定 | `crates/aiweb-core/src/browser.rs` | `aiweb-core` | `chrome_basics_regressions` | `set_zoom_scales_layout_geometry_and_fonts_and_sanitizes_inputs` | `run.font_size *= factor;` | 改为 `run.font_size *= 1.0;`（字号不随缩放变化） |
| #76 | 后台 `open_in_new_tab` 抢占前台标签焦点 | `apps/aiweb-ego/src/workspace.rs` | `aiweb-ego` | `chrome_workspace_regressions` | `next_prev_tab_wrap_around_and_open_in_new_tab_modes` | `if background && orig < self.tab_count(self.active)` 保持原前台标签选中 | 改为 `if false && background ...` 使后台打开也改变前台活跃索引 |
| #77 | `toggle_bookmark_current` 对已收藏 URL 未移除既有书签 | `apps/aiweb-ego/src/workspace.rs` | `aiweb-ego` | `chrome_workspace_regressions` | `bookmarks_api_enforces_dedup_bounds_and_cap` | 找到 `pos` 后执行 `self.remove_bookmark(pos); false` | 改为 `let _ = pos; false`（返回未新增却不删除旧书签） |
| #78 | `open_omnibox` 把本地搜索查询错误路由到 `about:home` | `apps/aiweb-ego/src/workspace.rs` | `aiweb-ego` | `chrome_workspace_regressions` | `omnibox_local_search_renders_grouped_links_and_supports_back_forward` | `OmniboxResolution::LocalSearch(query)` 记录查询、生成 `about:search` URL 与分组 HTML 并 `open_generated_page` | 改为 `OmniboxResolution::LocalSearch(_) => self.open_target("about:home")` |
| #79 | `open_target` 停止拦截 `about:clear-history` 命令 | `apps/aiweb-ego/src/workspace.rs` | `aiweb-ego` | `chrome_workspace_regressions` | `history_is_newest_first_deduped_capped_and_clearable_from_page` | `if lower == "about:clear-history"` 分支执行清空历史 | 改为 `if false && lower == "about:clear-history"` 跳过清空命令 |
| #80 | 历史为空时卡通工具栏 Back 按钮仍保持可点击 | `apps/aiweb-ego/src/toon_chrome.rs` | `aiweb-ego` | `toon_chrome_regressions` | `disabled_back_forward_are_not_clickable` | Back 热区元组 enabled 字段使用 `view.can_back` | enabled 硬编码为 `true`（空历史也可点击） |
| #81 | 主菜单禁用项绕过 `enabled` 守卫直接执行 | `apps/aiweb-ego/src/browser_window.rs` | `aiweb-ego` | `toon_window_dispatch_regressions` | `red_p14_04_main_menu_zoom_reset_respects_enabled_flag` | `if !main_menu_entry(cmd, ws, *bookmarks_bar_visible).enabled` 时拒绝执行 | 条件改为 `if false`（禁用菜单项也会被分发执行） |
| #82 | `CopyLinkUrl` 上下文命令未填充剪贴板输出缓冲 | `apps/aiweb-ego/src/browser_window.rs` | `aiweb-ego` | `toon_window_dispatch_regressions` | `red_p14_04_context_dispatch_none_guards_and_copy_link_side_effect` | 执行 `*copied_link_out = Some(url.clone());` | 改为 `*copied_link_out = None;`（宿主拿不到要复制的 URL） |

红绿门禁实测结果（由主会话独立运行后回填）：见第 9 节红绿汇总条目。

## 7. SEC v1.11 守卫覆盖映射摘要

- **文件与 ID**：`docs/design/SEC_Negative_Catalog_v1.11.md`（`AIPWE-SEC-CAT-012`，版本 `1.11.0`，日期 `2026-12-30`）。
- **状态**：`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`。它是 24 个夹具测试与 P14 负例场景的**覆盖映射**，**不是安全验收、不是浏览器/Chrome 兼容证明、不是与 Chrome 或 ego(lite) 的功能对等、不是 OS 沙箱证明、也不是持久化审计证据**。
- **结构约束**：YAML frontmatter 精确固定；正文恰好四个 `### ` 模块标题（`kernel_basics_zoom_find_link`、`workspace_tabs_bookmarks_omnibox`、`toon_chrome_rendering_hit_priority`、`window_dispatch_menu_honesty`），每节 6 行场景共 **24 行**，场景 ID 为 `P14-SEC-01-01` 至 `P14-SEC-04-06` 的 24 个唯一编号；每行只在“守卫测试名”列放一个反引号测试函数名，正文其他位置不反引号任何守卫函数名。
- **守卫解析规则**：`validate_sec_catalog_v111.py` 内嵌显式 24 元组映射 `GUARDS`（模块、节号、场景 ID、文件相对路径、测试函数名），在**默认模式与 `--require-guards` 模式下同样严格**：要求对应磁盘文件的精确路径存在、正则 `\bfn\s+<name>\s*\(` 恰好匹配 1 次（无重复声明），任何缺失立即 `rc=1`，无 `PENDING` 放行。另检查 4 个守卫文件内声明的其他函数名不得以反引号形式出现在 24 行表格之外。
- **历史保护**：校验器对 SEC `v1.0` 至 `v1.10` 共 **11 份**历史目录以 `hashlib.sha256(path.read_bytes()).hexdigest()` 做整文件固定哈希校验（含 v1.10 的 `baa0bfcd5b8205884782ced532b6e58918aab8dbedb8b4762a883ac073292524`）；`validate_sec_catalog_v110.py` 原样未改且继续通过。

下表为 SEC v1.11 固定的 24 组 `(场景 ID, 测试文件, 测试函数)` 映射明细（与目录第 2 节逐行一一对应）：

| # | 场景 ID | 守卫测试文件 | 测试函数名 | 覆盖点摘要 |
| --- | --- | --- | --- | --- |
| 1 | P14-SEC-01-01 | `crates/aiweb-core/tests/chrome_basics_regressions.rs` | `history_flags_track_navigate_back_forward_and_reload` | 历史可用布尔与导航/后退/前进/重载同步 |
| 2 | P14-SEC-01-02 | `crates/aiweb-core/tests/chrome_basics_regressions.rs` | `set_zoom_scales_layout_geometry_and_fonts_and_sanitizes_inputs` | 缩放同步缩放字号与几何并清理非法输入 |
| 3 | P14-SEC-01-03 | `crates/aiweb-core/tests/chrome_basics_regressions.rs` | `zoom_steps_walk_presets_and_clamp_at_min_and_max` | 17 档缩放预设步进与 0.25/5.0 端点夹取 |
| 4 | P14-SEC-01-04 | `crates/aiweb-core/tests/chrome_basics_regressions.rs` | `link_at_resolves_links_and_skips_controls_text_and_empty_area` | 仅链接最小面积命中、控件/文本/空白返回 None |
| 5 | P14-SEC-01-05 | `crates/aiweb-core/tests/chrome_basics_regressions.rs` | `find_in_page_is_case_insensitive_ordered_and_read_only` | 大小写无关、按绘制顺序、只读不改会话状态 |
| 6 | P14-SEC-01-06 | `crates/aiweb-core/tests/chrome_basics_regressions.rs` | `find_in_page_handles_cjk_and_expanding_lowercase_characters_safely` | CJK 与多字符小写展开安全不错位不 panic |
| 7 | P14-SEC-02-01 | `apps/aiweb-ego/tests/chrome_workspace_regressions.rs` | `per_space_tabs_keep_independent_sessions_and_back_history` | 分 Space 标签列表与停放会话隔离及历史独立 |
| 8 | P14-SEC-02-02 | `apps/aiweb-ego/tests/chrome_workspace_regressions.rs` | `close_tab_handles_active_inactive_middle_and_last_tab` | 活跃/非活跃/最后 1 个标签关闭安全处理 |
| 9 | P14-SEC-02-03 | `apps/aiweb-ego/tests/chrome_workspace_regressions.rs` | `bookmarks_api_enforces_dedup_bounds_and_cap` | 书签去重、取消删除、越界忽略与 100 上限 |
| 10 | P14-SEC-02-04 | `apps/aiweb-ego/tests/chrome_workspace_regressions.rs` | `history_is_newest_first_deduped_capped_and_clearable_from_page` | 历史最新优先去重 200 上限与清空命令 |
| 11 | P14-SEC-02-05 | `apps/aiweb-ego/tests/chrome_workspace_regressions.rs` | `omnibox_local_search_renders_grouped_links_and_supports_back_forward` | 本地搜索分组渲染、历史前进后退与 LoopbackOnly 提示 |
| 12 | P14-SEC-02-06 | `apps/aiweb-ego/tests/chrome_workspace_regressions.rs` | `find_in_page_wraps_scrolls_and_reports_texture_rects` | 查找环绕滚动与缩放纹理矩形映射 |
| 13 | P14-SEC-03-01 | `apps/aiweb-ego/tests/toon_chrome_regressions.rs` | `full_window_layout_resolutions_and_non_overlap` | 多分辨率布局区域非重叠且不越界 |
| 14 | P14-SEC-03-02 | `apps/aiweb-ego/tests/toon_chrome_regressions.rs` | `cartoon_pixel_evidence_and_halftone_background` | 网点、黑描边、卡通配色像素证据与帧确定性 |
| 15 | P14-SEC-03-03 | `apps/aiweb-ego/tests/toon_chrome_regressions.rs` | `disabled_back_forward_are_not_clickable` | 空历史 Back/Forward 禁用态不可点击 |
| 16 | P14-SEC-03-04 | `apps/aiweb-ego/tests/toon_chrome_regressions.rs` | `priority_tab_close_context_menu_main_menu_and_suggestions` | 关闭叉号与菜单/建议浮层命中优先级 |
| 17 | P14-SEC-03-05 | `apps/aiweb-ego/tests/toon_chrome_regressions.rs` | `omnibox_layout_scheme_badges_and_buttons` | Omnibox scheme 徽标与星标/Go/菜单几何 |
| 18 | P14-SEC-03-06 | `apps/aiweb-ego/tests/toon_chrome_regressions.rs` | `hover_link_bubble_and_toast_texts_and_banner` | 悬停链接气泡、Toast 与诚实横幅绘制 |
| 19 | P14-SEC-04-01 | `apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs` | `red_p14_04_banner_title_and_demo_url_keep_honest_boundary` | 标题、演示 URL 与诚实边界横幅一致 |
| 20 | P14-SEC-04-02 | `apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs` | `red_p14_04_main_menu_order_bounds_and_separators_never_execute` | 主菜单固定顺序、分隔线与越界索引不执行 |
| 21 | P14-SEC-04-03 | `apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs` | `red_p14_04_main_menu_zoom_reset_respects_enabled_flag` | Reset Zoom 禁用守卫按 enabled 拒绝执行 |
| 22 | P14-SEC-04-04 | `apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs` | `red_p14_04_context_dispatch_none_guards_and_copy_link_side_effect` | None 右键上下文安全忽略与复制链接 URL 写入输出缓冲 |
| 23 | P14-SEC-04-05 | `apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs` | `red_p14_04_scene_click_dispatch_dock_space_and_uv` | 4 个 DockAction、Space、Pin/PageUv 点击分发 |
| 24 | P14-SEC-04-06 | `apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs` | `red_p14_04_chrome_overlay_geometry_supports_chrome_like_hits` | 卡通 overlay 具备 Chrome 基础动作 enabled 热区 |

## 8. GUI 实机截图与端到端冒烟计划（由主会话实跑后回填）

> 本节在 P14-05 文档分支提交时尚未写入实机测量值。文档子分支按机器资源协调要求不启动重型 GUI/cargo 任务；主会话在合并前后于真实 Windows 桌面运行 `aiweb-ego`，完成下列冒烟步骤并截屏，然后把实测窗口行为、进程退出码与生成图片清单写入本节唯一的汇总占位行。四张计划文件名固定如下，PNG 文件本身由主会话生成并提交（本分支不伪造图片）：

| 计划截图路径 | 计划展示内容 | 对应冒烟核验点 |
| --- | --- | --- |
| `evidence/p14_toon_full_home.png` | 默认 `about:home` 全窗口（自绘卡通标题栏、最小/最大/关闭、S1–S4 chips、标签 `×`/`+`、卡通工具栏、Omnibox 外框与 scheme 徽标/星标/缩放 %/Go/菜单、书签栏、左下或底部状态栏与诚实横幅） | 全窗无灰色原生按钮/列表框/静态文本控件；画面只有美式漫画风 chrome 与奶油色地址输入框；`PrintWindow` 截获完整标题栏与自绘部件 |
| `evidence/p14_toon_omnibox_tabs.png` | `Ctrl+T` 新建第二个标签并在 Omnibox 输入触发建议下拉（Up/Down 高亮某项），同时展示多标签切换与中键/Ctrl+点击后台开标签结果 | 建议下拉为漫画卡片浮层、不被标签栏遮挡；Enter 打开选中项；后台开标签不抢当前焦点；`Alt+2` 切到 space-beta 后标签列表独立 |
| `evidence/p14_toon_find_bookmark.png` | 本地演示页（`--open tests/fixtures/browser_site/index.html` 或回环 HTTP）中 `Ctrl+D` 加书签后 `Ctrl+Shift+B` 显示书签胶囊、`Ctrl+F` 输入查询词实时高亮并显示 `i/N` | 查找高亮混合绘制在页面文字纹理上；`Enter`/`Shift+Enter` 环绕跳转；缩放 `Ctrl++` 到非 100% 后地址栏缩放百分比与页面几何同步变化且书签/查找仍可用 |
| `evidence/p14_toon_menu_history.png` | `≡` 主菜单漫画卡片（含禁用项灰化，如 100% 缩放时 Reset Zoom 或空历史 Back 禁用态）或链接右键菜单，以及 `Ctrl+H` 打开的 `about:history` 最新优先去重列表 | 主菜单/右键菜单为黄/橙漫画风卡片且圆角外有黑描边与投影；点击禁用项不改变状态；历史页链接可点击且后退回到原页；悬停链接时左下出现 URL 气泡 |

建议主会话执行的冒烟与回归核对步骤：

1. 确认 `aiweb-ego` 默认 `about:home` 启动且窗口标题/横幅包含受限内核与公网关闭提示；使用 PowerShell `PrintWindow`（或等价只读捕获方式）截取完整窗口而非仅客户区 3D 纹理。
2. 验证 `WM_NCHITTEST` 行为：鼠标按住自绘标题栏空白处拖动窗口移动，双击标题栏最大化/还原；非最大化拖四边 6px 边缘缩放窗口；点最小化/最大化/关闭三个卡通按钮分别生效（关闭按钮正常退出进程）。
3. 核对窗口 HWND 树：除主窗口外仅有 2 个可见/可用的 `EDIT` 类子窗口（Omnibox 与查找框），没有 `Button`、`ListBox`、`Static` 子窗口（隐藏/重建过程亦不遗留灰色控件）。
4. 在本地回环端口启动演示站（例如 `python3 -m http.server 18080 --bind 127.0.0.1 --directory tests/fixtures/browser_site`）并测试 `http://127.0.0.1:18080/index.html` 链接点击、`Alt+Left`/`Alt+Right`、中键与 Ctrl+点击后台开标签、链接悬停 URL 气泡。
5. 测试负例网络边界：在 Omnibox 输入公网 `http://example.com/` 确认 LoopbackOnly 策略拒绝；输入 `https://127.0.0.1/` 确认返回 `https_tls_unsupported_pure_std` 且未建立任何 TCP 连接；输入普通关键词确认打开 `about:search?q=...` 本地搜索页并显示诚实边界提示。
6. 测试历史/书签生成页与缓存：连续访问不同本地页后 `Ctrl+H` 打开 `about:history`，点击清空链接确认历史清空；`Ctrl+D` 收藏与 `Ctrl+Shift+O` 书签页删除链接 `about:remove-bookmark/<i>` 生效；从 `about:history` 或 `about:bookmarks` 按 Back/Forward 能从 32 项生成缓存正确恢复页面内容。
7. 测试 P13 兼容控制：主菜单中的 Hand off / Take over / Release 切换交接状态并在用户接管时阻断 Agent 动作；3D 视口链接点击、`@N` 标签、S1–S4 卡片与 4 个 3D dock 键仍可点击；`F12` 开关右侧 Snapshot @N & Log 抽屉且抽屉不与视口重叠；`F11` 全屏与 `Esc` 分层关闭按序生效。
8. 确认重启后标签、书签、历史、Cookie 全部回到初始内存状态（不持久化到磁盘，NOT durable audit evidence）。

GUI 实机端到端冒烟实测结果（主会话回填，含实测行为与上述 PNG 文件哈希/存在性确认）：@@GUI_SMOKE_SUMMARY@@

## 9. 最终独立验证汇总（主会话实测后统一替换本节的五个占位 token）

> 替换规则说明：以下 5 个占位 token 在本文件中**各恰好出现一次**（其中 GUI 冒烟占位行位于第 8 节末尾，其余 4 个位于本节），且本文件不使用任何其他占位 token。主会话在获得真实测量结果后，对每个 token 做一次性字符串替换（替换内容内不得再包含 `@` 双写占位符），并同步替换 `docs/WBS_v1.0.md` §11.10、`README.md` 与 `README.zh-CN.md` 中各自的测试与红绿占位 token，随后全局搜索确认零残留。

- **全工作区测试与静态检查摘要**：@@TEST_SUMMARY@@
- **82 项红绿门禁实测结果**：@@REDGREEN_SUMMARY@@
- **离线校验器与严格守卫模式核验摘要**：@@VALIDATOR_SUMMARY@@
- **Windows GUI 冒烟与四张截图核验摘要**：填写在第 8 节末尾的 GUI 冒烟汇总占位行（该占位 token 全文仅此一处，与本节 5 项汇总共同替换）。
- **MANIFEST.sha256 与发布门禁/未执行测试核对摘要**：@@MANIFEST_SUMMARY@@

## 10. P14-05 文档分支已独立执行的验证事实（本分支真实运行记录）

以下结果由 P14-05 子代理在 worktree `F:/XINGTIAN_wt/p14-05-docs` 中以 `python3` 实际执行只读脚本取得（全部为 Python 标准库、无网络访问、无 git 调用、无 cargo 编译），运行日期 2026-12-30。

- **脚本同步事实**：`tests/scripts/run_all.sh` 中 `python3 tests/scripts/validate_*.py` 行数恰为 **27** 行，且与 `run_all.ps1` 中 27 条 `python tests/scripts/validate_*.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }` 行一一对应、路径顺序经脚本断言 `sh == ps1` 为 `True`。两条新调用紧跟在 `validate_sec_catalog_v110.py` 之后，位于 `run_all.sh` 的 `if [[ "${RUN_BROWSER_ORACLE:-0}" == "1" ]]` 条件块之前。
- **27 项离线校验器逐一单独运行结果**：全部 **rc=0**，逐项列表如下（与 `run_all.sh` 顺序一致）：

| 序号 | 校验器脚本路径 | 校验内容摘要 | 本分支实测退出码 |
| --- | --- | --- | --- |
| 1 | `tests/scripts/validate_traceability.py` | 157 需求 / 81 控制 / 56 计划测试追踪与脚本存在性 | **rc=0** |
| 2 | `tests/scripts/validate_wbs.py` | 母 WBS 44 工作包 ID、门槛与发布门禁阻塞状态 | **rc=0** |
| 3 | `tests/scripts/validate_wbs_phase1.py` | P1 阶段 13 个工作包与 4 道门槛 | **rc=0** |
| 4 | `tests/scripts/validate_wbs_phase2.py` | P2 阶段 8 个工作包与 4 道门槛 | **rc=0** |
| 5 | `tests/scripts/validate_wbs_phase3.py` | P3 阶段 10 个工作包与 4 道门槛 | **rc=0** |
| 6 | `tests/scripts/validate_wbs_phase4.py` | P4 阶段 8 个工作包与 4 道门槛 | **rc=0** |
| 7 | `tests/scripts/validate_wbs_phase5.py` | P5 阶段 5 个工作包与 4 道门槛 | **rc=0** |
| 8 | `tests/scripts/validate_wbs_phase6.py` | P6 阶段 5 个工作包与 4 道门槛 | **rc=0** |
| 9 | `tests/scripts/validate_wbs_phase7.py` | P7 阶段 5 个工作包与 4 道门槛 | **rc=0** |
| 10 | `tests/scripts/validate_wbs_phase8.py` | P8 阶段 7 个工作包与 4 道门槛 | **rc=0** |
| 11 | `tests/scripts/validate_wbs_phase9.py` | P9 阶段 6 个工作包与 4 道门槛 | **rc=0** |
| 12 | `tests/scripts/validate_supply_chain.py` | 供应链与 5 个工作区包零第三方 crate 核验 | **rc=0** |
| 13 | `tests/scripts/validate_sec_catalog.py` | SEC v1.1 历史目录与守卫函数核验 | **rc=0** |
| 14 | `tests/scripts/validate_sec_catalog_v12.py` | SEC v1.2 历史目录与守卫函数核验 | **rc=0** |
| 15 | `tests/scripts/validate_sec_catalog_v13.py` | SEC v1.3 历史目录与守卫函数核验 | **rc=0** |
| 16 | `tests/scripts/validate_sec_catalog_v14.py` | SEC v1.4 历史目录与守卫函数核验 | **rc=0** |
| 17 | `tests/scripts/validate_sec_catalog_v15.py` | SEC v1.5 历史目录与守卫函数核验 | **rc=0** |
| 18 | `tests/scripts/validate_sec_catalog_v16.py` | SEC v1.6 历史目录与守卫函数核验 | **rc=0** |
| 19 | `tests/scripts/validate_sec_catalog_v17.py` | SEC v1.7 历史目录与守卫函数核验 | **rc=0** |
| 20 | `tests/scripts/validate_wbs_phase10.py` | P10 阶段 6 个工作包与 4 道门槛 | **rc=0** |
| 21 | `tests/scripts/validate_sec_catalog_v18.py` | SEC v1.8 历史目录、SHA-256 与守卫核验 | **rc=0** |
| 22 | `tests/scripts/validate_wbs_phase11.py` | P11 阶段 6 个工作包与 4 道门槛 | **rc=0** |
| 23 | `tests/scripts/validate_sec_catalog_v19.py` | SEC v1.9 历史目录、SHA-256 与守卫核验 | **rc=0** |
| 24 | `tests/scripts/validate_wbs_phase13.py` | P13 阶段 6 个工作包与 4 道门槛 | **rc=0** |
| 25 | `tests/scripts/validate_sec_catalog_v110.py` | SEC v1.10 历史目录、SHA-256 与 24 守卫核验 | **rc=0** |
| 26 | `tests/scripts/validate_wbs_phase14.py` | P14 阶段 5 个工作包、4 道未达成门槛与源文件存在性 | **rc=0** |
| 27 | `tests/scripts/validate_sec_catalog_v111.py` | SEC v1.11 24 守卫精确映射、v1.0..v1.10 SHA-256 与治理红线 | **rc=0** |

- **严格守卫模式（`--require-guards`）单独复跑**：`python3 tests/scripts/validate_sec_catalog_v19.py --require-guards` **rc=0**（24/24 守卫解析）；`python3 tests/scripts/validate_sec_catalog_v110.py --require-guards` **rc=0**（24/24 守卫解析）；`python3 tests/scripts/validate_sec_catalog_v111.py --require-guards` **rc=0**（24/24 守卫解析）。
- **发布门禁预期阻塞核验**：`python3 tests/scripts/release_gate.py` 实测退出码 **rc=4**（预期 BLOCKED 治理行为；`release_gate.py` 未做任何修改）。
- **计划测试与 verified_execution 红线核验**：`tests/results/verified_execution.json` 经 `os.path.exists` 确认不存在；`tests/results/test_registry.json` 的 `test_cases` 长度恰为 56，`status` 取值集合仅为 `{"未执行"}`。`wbs_phase14_index.json` 中 `G-P14-1`、`G-P14-2`、`G-P14-3`、`G-P14-4` 全部为 `achieved: false`、`evidence_file: null`。
- **未运行项诚实声明**：本分支未运行 `cargo build`、`cargo test`、`cargo clippy`、`cargo fmt`、`run_red_green_gate.py` 或 82 项隔离 worktree 变异实跑（遵守任务避免与主会话并发重型测试争抢机器资源的约束）；未运行 Windows GUI 冒烟；未重算或修改 `MANIFEST.sha256`。这些项目全部由主会话在合并前后独立实测并在第 9 节回填真实数字。

## 11. 改动范围与历史字节保护核对清单

任务允许的清单共 10 个编号条目，其中第 9 条为“同时修改 `README.md` 和 `README.zh-CN.md`”两个物理文件，其余每条各 1 个物理文件，因此工作区共有 **11 个物理文件变更**（10 个编号条目全覆盖、0 个清单外文件）：

| 编号条目 | 物理文件路径 | 变更类型 | 说明 |
| --- | --- | --- | --- |
| 1 | `docs/WBS_Phase14_v1.0.md` | 新增 | P14 阶段 WBS，5 个工作包 / 4 道未达成门槛，`DRAFT_PENDING_SIGNATURE` |
| 2 | `tests/results/wbs_phase14_index.json` | 新增 | P14 机器可读索引，`AIPWE-WBS-P14-001` |
| 3 | `tests/scripts/validate_wbs_phase14.py` | 新增 | P14 WBS 只读离线校验器 |
| 4 | `docs/design/SEC_Negative_Catalog_v1.11.md` | 新增 | SEC v1.11 目录，`AIPWE-SEC-CAT-012` |
| 5 | `tests/scripts/validate_sec_catalog_v111.py` | 新增 | SEC v1.11 只读离线校验器 |
| 6 | `tests/scripts/run_all.sh` | 修改 | 在 v110 行后追加 2 个校验器行（总计 27） |
| 7 | `tests/scripts/run_all.ps1` | 修改 | 对应位置追加 2 行校验器调用（总计 27，顺序与 sh 一致） |
| 8 | `docs/WBS_v1.0.md` | 修改 | 在 §12 前插入 §11.10；新增段落不含任何 `WP-x.xx` token |
| 9a | `README.md` | 修改 | 英文 P14 顶部进展块、独立使用/快捷键章节、27 与 82 口径同步 |
| 9b | `README.zh-CN.md` | 修改 | 中文 P14 顶部进展块、独立使用/快捷键章节、27 与 82 口径同步 |
| 10 | `evidence/execution_2026-12-30_p14_toon_chrome_browser.md` | 新增 | 本证据文件 |

- **明确未触碰的文件类别**（均保持 git HEAD 字节一致，`git diff --name-only` 不包含它们）：
  - 所有 Rust 源码文件（`crates/**/*.rs`、`apps/**/*.rs`）、所有 `Cargo.toml` 与 `Cargo.lock`；
  - `LICENSE`、`MANIFEST.sha256`、`tests/results/red_green_matrix.json`；
  - `tests/results/test_registry.json`、`tests/results/wbs_index.json`、任何 `release_gate` 结果文件与 `tests/scripts/release_gate.py`；
  - `docs/WBS_Phase13_v1.0.md` 及更早阶段 WBS 文档（除母 `docs/WBS_v1.0.md` 追加 §11.10 外）；
  - `docs/design/SEC_Negative_Catalog_v1.0.md` 至 `docs/design/SEC_Negative_Catalog_v1.10.md` 十一份历史目录（由 v111 校验器整文件 SHA-256 实测通过，v110 校验器亦通过）；
  - 所有 ADR/DEC 签署文档与 `docs/supply_chain/LICENSE_DECISION_MEMO.md`；
  - `tests/results/verified_execution.json` 不存在；P14 计划截图 PNG 不在本分支创建（由主会话实机生成后单独提交）。

