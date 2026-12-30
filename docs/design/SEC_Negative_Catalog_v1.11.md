---
document_id: AIPWE-SEC-CAT-012
name: "SEC 负例目录 v1.11（P14 全窗口卡通界面与 Chrome 风格基础浏览交互守卫映射）"
version: 1.11.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-30
language: zh-CN
supersedes_note: "v1.0/v1.1/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7/v1.8/v1.9/v1.10 保留为历史记录，整文件 SHA-256 固定校验，不修改"
---

# AIPWE — SEC 负例目录 v1.11（P14 全窗口卡通界面与 Chrome 风格基础浏览交互守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-012 |
| version | 1.11.0 |
| date | 2026-12-30 |
| status | FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE |
| 上游对齐 | v1.0 至 v1.10 共十一份历史 SEC 目录全部原样保留，整文件 SHA-256 固定校验，不修改任何字节 |
| 覆盖对象 | P14 内核基础浏览原语（browser.rs 历史可用性/缩放/链接命中/查找/生成页缓存）、分 Space Chrome 风格工作区模型（workspace.rs）、纯软件全窗口卡通渲染器（toon_chrome.rs）与统一卡通 Win32 窗口/菜单/上下文分发（browser_window.rs） |

## 0. 定位声明与诚实边界（必读）

1. 本目录是 **P14 全窗口卡通界面与 Chrome 风格基础浏览交互守卫覆盖映射**，状态固定为 **FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE**。全部条目均为 fixture-only，**非安全验收 / 非浏览器兼容 / 非 Chrome 功能对等 / 非 ego(lite) 功能对等 / 非持久化审计（非持久化审计证据） / 非渗透测试 / 非 OS 沙箱证明**。fixture_tests_passed 状态 token 永不等于安全验收，也不等于 Chrome/Chromium 引擎兼容或完整 HTML5/CSS3 符合。
2. **对标口径（仅限基础交互）**：P14 对标的只是 Chrome 的基础浏览交互（多标签、Omnibox、书签栏/星标、历史、页内查找、页面缩放预设、链接悬停状态气泡、右键菜单、键盘快捷键）。这不意味着自研内核兼容 Blink/V8、Chromium 网络栈、WebKit 或 Gecko，也不构成与 Chrome 或 ego(lite) 的功能对等。
3. **网络与协议边界**：默认出站策略为 EgressPolicy::LoopbackOnly，**公网保持关闭**（公网默认关闭），仅允许回环 http://（127.0.0.1、localhost、::1）、本地 file:// 与内部 about: 页面。https:// 因纯 Rust std 无 TLS 实现，在建立任何 socket 前以 https_tls_unsupported_pure_std 显式拒绝，**绝不降级**为明文 HTTP。内核不执行 JavaScript、不支持 WebSocket，也不把 Cookie 持久化到磁盘。
4. **内存与持久化边界**：标签列表、停放会话、书签（上限 100）、历史（上限 200）、Cookie Jar、DOM/布局、生成页缓存（32 项）、Snapshot @N 引用与查找状态仅驻留在进程内存中，**进程重启即丢失**（lost on restart），属于非持久化审计状态，**NOT durable audit evidence**，不得用作持久化审计证据。
5. **治理与发布门禁红线**：`tests/results/verified_execution.json` 缺失，`release_gate` 仍为 BLOCKED（rc=4）。`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**；G-P14-1 至 G-P14-4 四道阶段门槛全部保持 achieved=false、evidence_file=null。所有 ADR/DEC 保持 DRAFT_PENDING_SIGNATURE 且签名行留空；LICENSE（MIT 文本）与 Cargo.toml（MIT OR Apache-2.0）差异保持待所有者决策，本目录不修改也不代签。
6. **界面与原生控件边界**：P14 移除了 P13 的灰色原生 BUTTON/LISTBOX/STATIC 子控件，只保留地址栏与查找框 2 个无边框奶油色 EDIT 子窗口用于原生 IME/文本输入；其余标题栏、按钮、标签、菜单、气泡、抽屉与状态栏均由 toon_chrome 以纯软件 BGRA 绘制并经单张离屏 DIB 呈现。软件绘制与单帧截图能力只证明自绘界面一致性与可捕获性，不构成浏览器渲染引擎兼容或 OS 安全隔离证据。

## 1. 与 v1.0 .. v1.10 的关系

- v1.0、v1.1、v1.2、v1.3、v1.4、v1.5、v1.6、v1.7、v1.8、v1.9、v1.10 十一份历史目录继续保留，不重写、不删改、不重编号；十一份文件均做整文件 SHA-256 固定校验（SHA-256 由 Python hashlib 对 read_bytes() 原始字节计算并写入只读校验器），任何字节改动都会使 v1.11 校验器失败。历史 SEC 校验器（含 v1.9、v1.10 的 --require-guards 严格模式）继续独立通过。
- v1.11 新增 **P14 全窗口卡通界面与 Chrome 风格基础浏览交互守卫映射**（第 2 节，4 个模块各成一节一表，每节 6 行、共 24 个场景与 24 个唯一守卫函数）。每行引用且仅引用一个反引号包裹的真实测试函数名；正文散文不反引号引用任何测试函数名。
- v1.11 的 24 个映射守卫来自 4 个新测试文件（各 6 个）：内核原语测试文件 crates/aiweb-core/tests/chrome_basics_regressions.rs（包 aiweb-core / target chrome_basics_regressions），以及工作区模型测试文件 apps/aiweb-ego/tests/chrome_workspace_regressions.rs、卡通渲染测试文件 apps/aiweb-ego/tests/toon_chrome_regressions.rs、窗口分发测试文件 apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs（三包目标均属 aiweb-ego）。校验器在默认模式与 --require-guards 模式下都逐一核对磁盘上对应文件中 fn 定义存在且无重复，不存在 PENDING 放行窗口。
- v1.11 不改变发布门禁结论：tests/results/verified_execution.json 缺失，release_gate 仍为 BLOCKED（rc=4），56 项群组/对抗计划全部保持未执行，公网保持关闭。

## 2. P14 全窗口卡通界面与 Chrome 风格基础浏览交互场景映射表

> 列说明：第 3 列为夹具入口/触发方式（仅进程内或本地夹具数据，公网保持关闭）；第 4 列为期望结果或行为不变量；第 5 列为唯一引用的真实守卫测试函数名；第 6 列明确 fixture-only 边界。本节表格下方无其他三级标题，场景表仅分布于 2.1–2.4 四节。

### 2.1 kernel_basics_zoom_find_link（P14 内核缩放/查找/链接命中与历史原语；守卫文件 crates/aiweb-core/tests/chrome_basics_regressions.rs，测试包 aiweb-core / target chrome_basics_regressions）

本节全部条目均为 fixture-only，非安全验收；仅检查 BrowserSession 的历史可用标志、17 档缩放几何与字号缩放、仅链接最小面积命中、大小写与 Unicode 展开安全的非重叠页内查找等纯进程内不变量；公网保持关闭，https:// 拒绝且不降级明文，不执行 JavaScript，状态重启即丢失，非浏览器兼容、非 Chrome/ego(lite) 功能对等、非持久化审计证据、非渗透测试、非 OS 沙箱证明。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P14-SEC-01-01 | 导航/后退/前进/重载后历史栈指针错乱导致工具栏 Back/Forward 误可用或漏可用 | 在夹具会话中连续导航、后退、前进与重载并读取历史可用布尔标志 | 历史栈非空判断与真实可导航条目一致，重载不产生伪新历史项，前进栈在新导航后按契约清空 | `history_flags_track_navigate_back_forward_and_reload` | fixture-only；进程内历史栈断言，非 Chromium 会话恢复兼容，非安全验收 |
| P14-SEC-01-02 | 缩放只改视口宽度不改字号/文本几何，或对非法/非有限缩放值未做清理与夹取 | 调用缩放设置接口传入多档缩放、越界极值、NaN/无穷值并读取布局文本与几何 | 非有限缩放回退默认比例并夹取到合法区间；文本字号与布局矩形按缩放因子重算且滚动位置夹取合法 | `set_zoom_scales_layout_geometry_and_fonts_and_sanitizes_inputs` | fixture-only；受限盒模型几何断言，非 Chrome 渲染像素一致，非安全验收 |
| P14-SEC-01-03 | 缩放逐档步进跳过预设档位或在 25%/500% 端点外继续放大缩小 | 从默认比例连续向上/向下步进缩放直至边界并核对预设序列 | 严格按 17 个离散预设档位（0.25 至 5.0，对应 25%–500%）步进并在最小/最大档位夹取不越界 | `zoom_steps_walk_presets_and_clamp_at_min_and_max` | fixture-only；离散缩放档位表断言，非 Chrome 内部缩放实现复刻 |
| P14-SEC-01-04 | 悬停/点击非链接控件、纯文本或重叠区域被误判为链接从而显示错误 URL 气泡或触发导航 | 在含链接、按钮/控件、纯文本与重叠盒的页面上查询多个视口坐标的链接目标 | 非链接控件、文本与空白区域返回 None；真实链接解析为基于当前 URL 的绝对 URL 且嵌套重叠时取最小包含面积链接 | `link_at_resolves_links_and_skips_controls_text_and_empty_area` | fixture-only；只读命中查询无副作用，公网链接目标仍受出站策略约束 |
| P14-SEC-01-05 | 页内查找大小写敏感漏配、跨匹配重叠或查找过程修改页面/代际/滚动状态 | 对含混合大小写重复词的页面执行查找并检查匹配文本、顺序、矩形与查找前后会话状态 | 匹配不区分大小写、按绘制顺序排列、同一文本行内非重叠且不改变页面文档、代际或历史状态 | `find_in_page_is_case_insensitive_ordered_and_read_only` | fixture-only；只读 DOM/绘制文本查找，非浏览器全文搜索引擎兼容 |
| P14-SEC-01-06 | 含中文 CJK 或多字符小写展开（如特定 Unicode 大写字符展开为多字符）时按字节切片 panic 或坐标错位 | 构造混合中英文与 Unicode 小写展开字符的文本运行并执行页内查找 | 按字符边界而非字节偏移匹配与计算矩形宽度，小写展开不错位、不 panic、结果数量有界 | `find_in_page_handles_cjk_and_expanding_lowercase_characters_safely` | fixture-only；Unicode 字符级安全断言，非完整 ICU/浏览器分词能力 |

### 2.2 workspace_tabs_bookmarks_omnibox（P14 分 Space 标签/书签/历史/Omnibox/查找工作区；守卫文件 apps/aiweb-ego/tests/chrome_workspace_regressions.rs，测试包 aiweb-ego / target chrome_workspace_regressions）

本节全部条目均为 fixture-only，非安全验收；仅检查 BrowserWorkspace 的分 Space 标签会话隔离、非活跃会话停放与恢复、书签去重与容量上限、历史最新优先去重与页面清除命令、Omnibox 本地搜索页及页内查找环绕与纹理坐标映射；公网保持关闭，Omnibox 本地搜索不绕过 LoopbackOnly 发起公网请求，https:// 拒绝不降级，不执行 JavaScript，全部状态仅存进程内存、进程重启即丢失，非浏览器兼容、非 Chrome 或 ego(lite) 功能对等、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P14-SEC-02-01 | 同 Space 多标签切换后互相覆盖会话历史，或不同 Space 间共享标签/会话状态 | 在 space-alpha 内打开多个标签并分别导航/后退，再切换至 space-beta 与切回 | 每个 Space 维护独立标签列表，活跃会话正确镜像，非活跃标签会话按标签 ID 停放并在切回时恢复原 URL 与后退栈 | `per_space_tabs_keep_independent_sessions_and_back_history` | fixture-only；进程内 HashMap 会话停放模型，非多进程站点隔离或 OS 沙箱 |
| P14-SEC-02-02 | 关闭活跃/非活跃标签、中键模拟关闭或关闭最后 1 个标签导致索引越界、错选邻签或空间无会话 | 对多标签空间分别关闭活跃标签、非活跃中间标签与最后一个标签 | 非活跃关闭不改变当前标签；活跃关闭选中正确邻签并恢复其会话；最后 1 个标签关闭时按契约重置为新标签页而不留空悬指针 | `close_tab_handles_active_inactive_middle_and_last_tab` | fixture-only；标签索引与生命周期断言，非 Chrome 标签回收进程模型 |
| P14-SEC-02-03 | 重复收藏同一 URL 产生重复条目、取消收藏删错项或书签无界增长超过 100 条上限 | 对同一 URL 反复切换收藏、删除越界索引、连续添加超过 100 个不同 URL | 书签按 URL 去重，重复切换移除既有项；越界删除安全忽略；总数严格不超过 100 条容量上限 | `bookmarks_api_enforces_dedup_bounds_and_cap` | fixture-only；内存书签列表策略，不写磁盘、重启即丢失 |
| P14-SEC-02-04 | 历史重复堆积、旧条目排在新条目前、超 200 条未截断或页面清除历史命令未生效 | 多次访问相同与不同本地/about 目标超过上限，再触发清除历史命令 | 历史按最新优先排列并按 URL 去重，最多保留 200 条；清除历史命令清空列表并同步刷新历史页面 | `history_is_newest_first_deduped_capped_and_clearable_from_page` | fixture-only；内存历史记录断言，非磁盘浏览历史数据库 |
| P14-SEC-02-05 | Omnibox 普通搜索词未走本地分组搜索而直接报错或跳转外部搜索，或本地搜索页无法前进后退 | 输入非 URL 搜索词经 Omnibox 打开，再执行后退/前进并点击结果链接 | 查询词编码进入内部 about:search 页面，按历史/书签/标签/当前页链接分组渲染且显示 LoopbackOnly 诚实提示，前进/后退与结果点击正常 | `omnibox_local_search_renders_grouped_links_and_supports_back_forward` | fixture-only；本地内存索引搜索页，不请求公网搜索引擎、非 Chrome 同步服务 |
| P14-SEC-02-06 | 页内查找下一个/上一个到末尾不环绕，或查找矩形未换算到缩放后的页面纹理坐标导致高亮偏移 | 打开查找栏输入多匹配查询词并反复触发下一个/上一个（含环绕边界）后改变缩放 | 匹配索引在 1..N 间循环环绕并同步滚动到当前匹配，返回矩形正确反映缩放比例以便叠加绘制高亮 | `find_in_page_wraps_scrolls_and_reports_texture_rects` | fixture-only；内存匹配游标与矩形映射断言，非完整文本排版一致 |

### 2.3 toon_chrome_rendering_hit_priority（P14 纯软件卡通渲染、非重叠与热区优先级；守卫文件 apps/aiweb-ego/tests/toon_chrome_regressions.rs，测试包 aiweb-ego / target toon_chrome_regressions）

本节全部条目均为 fixture-only，非安全验收；仅检查 toon_chrome 纯软件 BGRA 渲染输出的确定性像素证据（半色调网点、粗黑描边、黄/橙/青/薄荷绿/粉漫画配色）、布局区域非重叠、禁用态工具栏按钮不可点击、浮层/菜单/标签关闭优先级、Omnibox scheme 徽标与按钮几何以及悬停链接气泡/Toast/诚实横幅文本；不依赖灰色原生按钮子控件，公网保持关闭、不执行 JavaScript，像素缓冲仅驻留进程内存，非浏览器渲染兼容、非 Chrome/ego(lite) 对等、非持久化审计证据。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P14-SEC-03-01 | 多分辨率下标签条、Omnibox、书签栏、视口、抽屉、状态栏与标题控件矩形互相重叠或越出窗口边界 | 在常见桌面分辨率与紧凑宽度下构建完整 ChromeViewState 并渲染后检查 overlay 几何矩形 | 各主区域在窗口边界内且按布局契约互不重叠；热区均落在对应可见控件范围内，不出现越界负宽矩形 | `full_window_layout_resolutions_and_non_overlap` | fixture-only；纯几何矩形断言，非 Windows DPI 多显示器全面兼容认证 |
| P14-SEC-03-02 | 界面退化为素色灰窗，缺少卡通网点、粗黑描边、漫画高饱和配色或确定性像素输出 | 以固定输入渲染两帧并统计黑色描边像素、黄色/橙色/青色等调色板像素与网点对比像素 | 输出缓冲含显著粗黑轮廓像素与黄/橙/青等美式卡通配色像素，网点背景与纯色块可区分，同输入两帧字节一致 | `cartoon_pixel_evidence_and_halftone_background` | fixture-only；软件像素启发式断言，非美术主观评审或 GPU 合成器一致性 |
| P14-SEC-03-03 | 历史栈为空（无后退/无前进）时 Back/Forward 卡通按钮仍被标为 enabled 或点击命中产生导航 | 构造 can_back=false / can_forward=false 的视图状态并渲染后在 Back/Forward 热区中心执行命中测试 | 对应热区存在但 enabled 为 false（或不可点击命中分发被禁用守卫拦截），点击不会触发后退/前进动作 | `disabled_back_forward_are_not_clickable` | fixture-only；绘制态与热区 enabled 标志一致性断言，非浏览器全交互形式化验证 |
| P14-SEC-03-04 | 标签关闭叉号被标签选择覆盖、右键菜单/主菜单/建议下拉背后的控件抢占点击导致误操作 | 构造同时含标签条、建议下拉、右键菜单与主菜单区域的叠加视图并在重叠点执行命中优先级测试 | 关闭叉号优先于标签主体选择；最上层浮层（右键菜单/主菜单/建议列表等）热区优先于底层工具栏与视口 | `priority_tab_close_context_menu_main_menu_and_suggestions` | fixture-only；overlay 热区优先级顺序断言，非原生 HWND Z-order 安全边界 |
| P14-SEC-03-05 | Omnibox 缺少 scheme 类型徽标、星标、缩放百分比、Go 或菜单按钮导致用户误判连接安全性 | 分别以 https/http/file/about 视图提示渲染 Omnibox 区域并检查徽标文本与右侧动作热区 | 绘制对应 scheme 提示徽标（不暗示 https 已加密可用）以及星标、缩放百分比、Go 与主菜单入口，位置与 Omnibox 外框一致 | `omnibox_layout_scheme_badges_and_buttons` | fixture-only；界面几何与提示存在性断言，徽标不构成 TLS/证书安全保证 |
| P14-SEC-03-06 | 链接悬停气泡、Toast 或底部诚实横幅缺失/被遮挡，使用户误把受限原型当作 Chrome 或公网浏览器 | 提供非空悬停链接 URL、Toast 消息与默认诚实横幅状态并检查渲染文本与对应区域像素/绘制列表 | 左下角出现链接 URL 气泡，Toast 卡片与底部深色/黄色状态栏及诚实边界横幅均被绘制且不被抽屉/视口覆盖 | `hover_link_bubble_and_toast_texts_and_banner` | fixture-only；绘制调用/像素区域断言，非全字符字体排版逐像素比对 |

### 2.4 window_dispatch_menu_honesty（P14 窗口菜单/右键/场景点击分发与诚实横幅；守卫文件 apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs，测试包 aiweb-ego / target toon_window_dispatch_regressions）

本节全部条目均为 fixture-only，非安全验收；仅检查 browser_window.rs 跨平台纯数据菜单构建与命令分发（禁用项守卫、分隔线不执行、复制链接 URL 输出缓冲副作用、DockAction/Space/Pin/PageUv 场景点击路由、卡通热区 Chrome 基础动作覆盖）与窗口标题/演示地址/诚实横幅边界；剪贴板写入由 Win32 宿主在确认命令后执行，测试仅验证输出缓冲与状态转换；公网保持关闭，不执行 JavaScript，状态重启即丢失，非浏览器兼容、非 Chrome 或 ego(lite) 对等、非 OS 沙箱、非安全验收、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P14-SEC-04-01 | 窗口标题、本地演示 URL 或诚实横幅遗漏纯 std/LoopbackOnly/无 JS/非 Chrome 兼容提示 | 调用窗口标题/横幅/边界摘要构造函数并检查生成的字符串内容 | 标题与横幅明确标注卡通原生受限内核、回环/本地文件范围与非 Chrome 等价边界，演示 URL 指向允许的本地/回环目标 | `red_p14_04_banner_title_and_demo_url_keep_honest_boundary` | fixture-only；文案存在性断言，文案提示不能替代系统级隔离 |
| P14-SEC-04-02 | 主菜单项数量/顺序漂移、分隔线或越界索引被执行成有效命令导致未定义动作 | 枚举构建的主菜单项、在分隔线位置与越界索引触发主菜单分发函数 | 主菜单顺序与快捷键标注固定；分隔线、未知索引与越界命令一律安全忽略且不改变工作区状态 | `red_p14_04_main_menu_order_bounds_and_separators_never_execute` | fixture-only；纯函数菜单索引路由断言，非 Windows HMENU 消息兼容测试 |
| P14-SEC-04-03 | 缩放已为 100% 时主菜单 Reset Zoom 显示为禁用却仍被执行（或绕过 enabled 守卫） | 在当前缩放为默认 100% 与非 100% 两种状态下分发对应主菜单命令索引 | 100% 时菜单项 enabled=false 且分发被守卫拒绝、不改变工作区；非 100% 时允许执行并恢复 100% | `red_p14_04_main_menu_zoom_reset_respects_enabled_flag` | fixture-only；菜单 enabled 守卫断言，非系统级权限控制证明 |
| P14-SEC-04-04 | 无目标上下文菜单分发误执行导航/关闭，或 Copy Link URL 命令未把链接写入复制输出缓冲 | 对 None 上下文与含链接上下文分别调用上下文分发并传入复制 URL 输出参数 | None 上下文安全忽略；Copy Link URL 在确认命令后把目标 URL 写入调用方提供的可选字符串缓冲供 Win32 宿主写入剪贴板并提示 Toast | `red_p14_04_context_dispatch_none_guards_and_copy_link_side_effect` | fixture-only；输出参数与状态副作用断言，测试本身不读写 OS 剪贴板或公网 |
| P14-SEC-04-05 | 3D 场景点击分发中 Dock Back/Forward/Reload/Home 被错路由，或 Space 卡片与 UV/Pin 命中越界失效 | 在本地演示页加载后构造场景 overlay 并依次分发 Dock 动作、Space 索引、越界 Pin 与 PageUv 点击 | 4 个 DockAction 分别驱动真实后退/前进/重载/主页；Space 切换更新活跃 Space；非法 Pin 安全忽略且不崩溃 | `red_p14_04_scene_click_dispatch_dock_space_and_uv` | fixture-only；P13 3D 点击分发回归断言，非 3D 硬件渲染或 OS 输入独占证明 |
| P14-SEC-04-06 | 卡通窗口 overlay 缺少 Chrome 基础动作热区（标签关闭/新建、缩放相关菜单入口、书签星标、查找、抽屉、窗口三键）导致快捷键以外无法操作 | 构造含多标签的 ChromeViewState 调用 render_toon_chrome 并枚举 overlay.hot_regions 中的 ChromeAction 类型 | Back/Forward/Reload/Home/NewTab/ToggleBookmark/OpenMainMenu/ToggleFindBar/ToggleDrawer/最小化/最大化/关闭/标签选择/标签关闭等热区均存在、enabled 且视口尺寸有效 | `red_p14_04_chrome_overlay_geometry_supports_chrome_like_hits` | fixture-only；热区存在性断言，证明交互映射接口存在而非 Chrome 功能对等 |

## 3. 覆盖统计（fixture-only）

| 模块 | 守卫文件 | 测试包 / target | 场景行数 | 去重守卫数 | 覆盖程度 |
|---|---|---|---|---|---|
| kernel_basics_zoom_find_link | crates/aiweb-core/tests/chrome_basics_regressions.rs | aiweb-core / chrome_basics_regressions | 6 | 6 | fixture-only |
| workspace_tabs_bookmarks_omnibox | apps/aiweb-ego/tests/chrome_workspace_regressions.rs | aiweb-ego / chrome_workspace_regressions | 6 | 6 | fixture-only |
| toon_chrome_rendering_hit_priority | apps/aiweb-ego/tests/toon_chrome_regressions.rs | aiweb-ego / toon_chrome_regressions | 6 | 6 | fixture-only |
| window_dispatch_menu_honesty | apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs | aiweb-ego / toon_window_dispatch_regressions | 6 | 6 | fixture-only |
| 合计 | — | — | 24 | 24 | 全部为 fixture-only，FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE |

## 4. 未变更声明、校验规则与下一步

1. 本次未修改 v1.0 至 v1.10 共十一份历史目录的正文与任何字节；v1.11 校验器对十一份文件逐一做整文件 SHA-256 固定校验，任何改动都会失败（退出码 1）。v1.10 的校验器保持原样且继续通过。
2. 本次未改动任何 Rust 源码、tests/results/test_registry.json、主 wbs_index.json、LICENSE、Cargo.toml 授权字段、ADR/DEC 签署状态、MANIFEST.sha256、red_green_matrix.json 或 docs/WBS_Phase13_v1.0.md。tests/scripts/run_all.sh 与 tests/scripts/run_all.ps1 仅在 validate_sec_catalog_v110.py 之后各追加 validate_wbs_phase14.py 与 validate_sec_catalog_v111.py 两行，两个脚本均按相同顺序注册 **27** 个离线校验器。
3. 校验器只读、仅用 Python 标准库、绝不调用 git：解析 YAML frontmatter 精确字段；检查诚实锚点与禁用验收措辞；核对四个三级模块标题、24 个唯一场景 ID、每行唯一反引号守卫名与固定 24 元组映射完全一致；对 4 个守卫源文件用正则匹配对应 fn 定义且确认每个定义唯一（默认模式即严格失败，--require-guards 标志同样接受并保持严格）；额外断言除 24 行表格外没有任何反引号包裹的守卫源文件函数名；断言 tests/results/verified_execution.json 不存在且 56 项计划测试全部未执行。
4. 全部条目维持 fixture-only，fixture_tests_passed 永不等于安全验收。56 项群组/对抗计划全部保持未执行，公网保持关闭（EgressPolicy::LoopbackOnly），https:// 无 TLS 拒绝且不降级，不执行 JavaScript 与 WebSocket，进程内标签/书签/历史/Cookie 重启即丢失且 NOT durable audit evidence。tests/results/verified_execution.json 缺失，release_gate 仍为 BLOCKED（rc=4），G-P14-1 至 G-P14-4 全部未达成。最终全量 cargo 测试数字、82 项红绿实测、GUI 冒烟截图与 MANIFEST 校准由主会话在合并前后独立复跑并如实回填到证据文档。
