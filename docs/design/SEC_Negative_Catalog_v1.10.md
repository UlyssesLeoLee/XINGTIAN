---
document_id: AIPWE-SEC-CAT-011
name: "SEC 负例目录 v1.10（P13 原生网页内核子集与卡通真 3D 浏览辅助守卫映射）"
version: 1.10.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-29
language: zh-CN
supersedes_note: "v1.0/v1.1/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7/v1.8/v1.9 保留为历史记录，整文件 SHA-256 固定校验，不修改"
---

# AIPWE — SEC 负例目录 v1.10（P13 原生网页内核子集与卡通真 3D 浏览辅助守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-011 |
| version | 1.10.0 |
| date | 2026-12-29 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001）至 `docs/design/SEC_Negative_Catalog_v1.9.md`（AIPWE-SEC-CAT-010）共十份历史目录均为历史记录，整文件 SHA-256 固定校验，不修改 |
| 覆盖对象 | P13 原生网页内核受限子集（`crates/aiweb-core` 的 URL/HTTP/`file://` 加载、HTML DOM、CSS 子集、布局/光栅化与 `BrowserSession`）与接入 `aiweb-core` 的 `apps/aiweb-ego` 卡通真 3D 浏览辅助工作区 |

## 0. 定位声明（必读）

1. 本目录是 **P13 原生网页内核子集与卡通真 3D 浏览辅助守卫覆盖映射（FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE）**，全部条目均为 `fixture-only`，**非安全验收 / 非浏览器兼容 / 非 ego(lite) 功能对等或协议一致 / 非持久化审计证据（非持久化审计） / 非渗透测试 / 非 OS 沙箱证明**，也不构成生产防护或真实环境门禁通过依据。`fixture_tests_passed` 状态 token 永不等于安全验收。
2. **与 v1.9 的关键差异（诚实说明网络边界）**：v1.9 的独立二进制夹具不加载网页、不发网络请求；**v1.10 的原生加载器在测试中确实可以发起回环 TCP HTTP GET 请求**（测试夹具在本地回环临时端口监听并提供确定性响应），但默认出站策略为 `EgressPolicy::LoopbackOnly`，**公网保持关闭**，默认仅允许主机为 `127.0.0.1`、`localhost` 或 `::1` 的 `http://` URL、本地 `file://` 文件与内部 `about:` 页面（如 `about:help`）。`https://` 因纯 Rust std 不含 TLS 实现而被显式拒绝并返回错误，**绝不降级为明文 HTTP**。
3. **浏览器能力边界**：本阶段原生内核**不执行 JavaScript**（无 JS 引擎）、不支持 WebSocket、不具备完整 HTML5/CSS3 规范符合性；Cookie Jar 仅驻留于各实例进程内存、不写入磁盘且进程重启即丢失，属于非持久化审计状态；不构建 namespace/cgroup/seccomp 等 OS 沙箱，也不具备 Chromium/WebKit/Gecko 浏览器兼容性或 ego(lite) 功能对等。
4. 本目录登记的守卫文件共四个，各含 6 项守卫函数，合计 24 项：`crates/aiweb-core/tests/url_http_regressions.rs`、`crates/aiweb-core/tests/html_css_regressions.rs`、`crates/aiweb-core/tests/browser_kernel_regressions.rs`（测试包 `aiweb-core`）与 `apps/aiweb-ego/tests/ego_browser_3d_regressions.rs`（测试包 `aiweb-ego`）。所有 Cookie、会话、DOM、快照 `@N` 引用与帧缓冲仅驻留进程内存，进程重启即丢失；`fixture-only` 断言不能升级为持久化审计证据。
5. 对齐 Test_Design §8 红线：**未构建真实 OS 安全隔离、TLS 与完整浏览器环境时，任何夹具/子集守卫通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED，rc=4。`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**；所有 ADR/DEC 保持 `DRAFT_PENDING_SIGNATURE` 且签名行空白；`LICENSE`（MIT 文本）与 `Cargo.toml`（`MIT OR Apache-2.0`）授权表述差异保持待所有者决策，本目录不做修改或代签。
6. 覆盖程度定义：`fixture-only` = 仅有进程内或本地回环临时监听夹具的确定性断言；真实公网、HTTPS/TLS、JS 引擎、OS 沙箱、持久化审计与主流浏览器兼容缺口不因本目录登记而消失。守卫通过只证明对应受限子集的不变量被测试断言覆盖，非安全验收结论。

## 1. 与 v1.0 .. v1.9 的关系

- v1.0、v1.1、v1.2、v1.3、v1.4、v1.5、v1.6、v1.7、v1.8、v1.9 十份历史目录继续保留，不重写、不删改、不重编号；十者均做整文件 SHA-256 固定校验，任何字节改动都会使 v1.10 校验器失败。
- v1.10 新增 **P13 原生网页内核子集与卡通真 3D 浏览辅助守卫映射**（第 2 节，按四个守卫模块独立成节成表，共 24 个场景行与 24 个唯一守卫函数），登记负例输入/触发、期望错误变体或行为不变量与边界说明；历史目录中的 `fixture-only` 判定不因 v1.10 升级为真实环境证据。
- v1.10 不改变发布门禁结论：`tests/results/verified_execution.json` 缺失，`release_gate` 仍为 BLOCKED（rc=4），56 项群组/对抗计划全部保持 `未执行`。

## 2. P13 原生网页内核子集与卡通真 3D 浏览辅助场景映射表

> 列说明：`夹具入口/触发` 指被测公开入口或构造方式（本地回环 HTTP 测试仅在 `127.0.0.1` 临时端口进行）；`期望结果` 为错误变体或行为不变量；`边界说明` 明确该断言只覆盖 `fixture-only` 受限子集，非安全验收。

### 2.1 `native_url_http_file_loader`（P13 URL/HTTP/`file://` 加载子集；守卫文件 `crates/aiweb-core/tests/url_http_regressions.rs`，测试包 `aiweb-core` / target `url_http_regressions`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查 URL 解析与 scheme 围栏、`EgressPolicy::LoopbackOnly` 默认策略下的回环 `http://`（`127.0.0.1`/`localhost`/`::1`）HTTP/1.1 GET、chunked 解码、重定向逐跳围栏、正文上限、仅内存 Cookie Jar 与 `file://` 本地文件读取边界；公网保持关闭，`https://` 显式拒绝且绝不降级明文，不执行 JavaScript，Cookie 不落盘、进程重启即丢失，非浏览器兼容、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P13-SEC-01-01 | 相对路径、`..` 归一化或 `file`/`about`/未知 scheme 解析越出合法基准或产生畸形 URL | 以嵌套相对引用、`../` 越界序列与多 scheme 调用 URL 解析/相对解析入口 | 按 RFC 子集正确归一化相对路径并识别允许 scheme，未知或非法 scheme 显式报错，不静默回退到任意主机 | `red_p13_url_relative_resolution_and_schemes` | fixture-only；URL 字符串解析，不联网、非安全验收 |
| P13-SEC-01-02 | `javascript:` 脚本 URL 或带 `user:pass@` 凭据的 URL 被加载器接受 | 构造脚本 scheme、`data:` 非白名单或内嵌凭据的 URL 触发解析/加载 | 显式拒绝脚本 scheme 与 URL 内嵌凭据，返回可辨识策略/URL 错误，不执行脚本、不发送凭据 | `red_p13_url_rejects_script_and_credentials` | fixture-only；纯策略拒绝，无 JS 引擎、公网保持关闭 |
| P13-SEC-01-03 | 默认网络策略放行公网 IP、公网域名或未授权端口导致公网出站 | 在默认策略下请求非公网回环地址、公网域名或非回环字面量 IP | `EgressPolicy::LoopbackOnly` 默认拒绝一切非公网回环目标并返回出站策略错误，公网保持关闭 | `red_p13_http_default_policy_blocks_public_egress` | fixture-only；策略层拒绝断言，不做公网实连、非渗透测试 |
| P13-SEC-01-04 | 无 TLS 环境下 `https://` 被静默降级为明文 HTTP 或被当作支持 | 请求 `https://127.0.0.1/...` 或 `https://` 公网地址并观察连接与错误路径 | 显式返回不支持 TLS/拒绝 HTTPS 错误，不建立任何明文 TCP 连接、不降级到 `http://` | `red_p13_https_refused_without_plaintext_downgrade` | fixture-only；纯 std 无 TLS 边界断言，非加密传输验收 |
| P13-SEC-01-05 | 回环 GET 的 chunked 分块解析错误或重定向跳往非回环目标绕过每跳策略 | 在 `127.0.0.1` 临时监听 fixture 返回分块响应、跨跳重定向到非公网或超次数重定向 | 正确重组合法 chunked 正文；每次重定向重新执行回环策略校验，公网跳转显式阻断，重定向次数有上限 | `red_p13_http_loopback_get_chunked_and_redirect_fencing` | fixture-only；仅本地回环 TCP GET，公网保持关闭、非真实外网测量 |
| P13-SEC-01-06 | 超大响应体无界读入、Cookie 跨源/过期混用或落盘、`file://` 路径解析异常 | 返回超过上限的响应体、多来源/过期 Set-Cookie 以及畸形或越界 `file://` 路径 | 正文超过上限即截断或报错；Cookie 仅在实例内存按域/路径/过期匹配且不写磁盘（重启即丢失）；`file://` 读取本地文件且拒绝非法目标 | `red_p13_http_body_cap_cookie_jar_and_file_loader` | fixture-only；内存 Cookie 非持久化审计证据，本地文件非 OS 沙箱 |

### 2.2 `html_dom_and_css_cascade`（P13 HTML DOM 与 CSS 子集；守卫文件 `crates/aiweb-core/tests/html_css_regressions.rs`，测试包 `aiweb-core` / target `html_css_regressions`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查纯 std HTML 词法/DOM 树构造、实体解码、属性与 void 元素、rawtext/注释与嵌套深度上限、链接/大纲抽取，以及 CSS 选择器特异性、后代组合器、源顺序、继承、内联样式、`display:none`、值简写与未知 at-rule 跳过；不执行 JavaScript、不加载外部样式表或公网资源、不具备完整 HTML5/CSS3 规范符合性，非浏览器兼容、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P13-SEC-02-01 | 字符实体、引号属性或 void 元素未闭合/错误闭合导致 DOM 树结构错乱或脚本属性被执行 | 输入含实体引用、单双引号属性与 `<br>`/`<img>` 等 void 标签的 HTML 片段 | 正确解码受支持实体、保留属性键值、按 void 规则建树且不为其生成子节点；事件属性仅存为惰性字符串不被执行 | `red_p13_html_dom_entities_attributes_and_void` | fixture-only；受限 HTML 子集解析，不执行 JS、非安全验收 |
| P13-SEC-02-02 | rawtext 内容、畸形注释或未闭合标签引发栈溢出、死循环或超深嵌套失控 | 输入 `<script>`/`<style>` rawtext、未闭合注释与超深嵌套标签序列 | rawtext 仅作纯文本节点处理、注释不进入可见 DOM；解析步数与嵌套深度有界，超限安全截断而不崩溃或执行脚本内容 | `red_p13_html_rawtext_comments_and_deep_nesting_bounded` | fixture-only；有界解析器健壮性断言，非形式化验证 |
| P13-SEC-02-03 | 链接抽取漏报/误报或将隐藏元素、脚本链接混入可见大纲与可点击列表 | 构造含嵌套标题、隐藏节点与多类 `href` 的页面并请求链接和大纲投影 | 链接列表与可见标题大纲按真实 DOM 树与可见性生成，顺序稳定且包含正确的文本与目标字符串 | `red_p13_html_links_and_visible_outline` | fixture-only；DOM 投影断言，非 ARIA/WPT 兼容结论 |
| P13-SEC-02-04 | 选择器特异性计算错误、后代组合器误匹配或同特异性未按源顺序后者覆盖前者 | 输入带类型/class/id 组合、嵌套后代选择器与冲突声明的样式表及 HTML 树 | 按特异性与源顺序计算层叠结果，后代选择器只在祖先链匹配时生效，低优先级规则不覆盖高优先级声明 | `red_p13_css_specificity_descendant_and_source_order` | fixture-only；CSS 选择器子集层叠断言，非完整 CSS3 符合性 |
| P13-SEC-02-05 | 可继承属性未继承、`style` 内联样式被普通规则覆盖或 `display:none` 子树仍参与可见结果 | 构造父子继承链、内联 `style="..."` 与普通规则冲突以及 `display:none` 容器 | 可继承属性按父链传递、内联声明优先于普通规则（非 `!important` 子集语义内），`display:none` 子树不进入可见盒树与文本摘要 | `red_p13_css_inheritance_inline_override_and_display_none` | fixture-only；层叠与可见性模型断言，非完整 CSSOM |
| P13-SEC-02-06 | px 尺寸/颜色解析错误、margin/padding/border 简写展开错位或未知 at-rule 污染后续规则 | 输入含非法单位、颜色关键字/十六进制、四值简写与未知 `@media`/`@font-face` 块的样式表 | 仅解析受支持属性与 px 等受限单位、正确展开简写 longhands；非法声明丢弃，未知 at-rule 块被有界完整跳过且不影响后续规则 | `red_p13_css_values_shorthands_and_at_rule_skipping` | fixture-only；受限值解析断言，不支持外部资源加载 |

### 2.3 `layout_and_browser_session`（P13 布局/光栅化与 `BrowserSession`；守卫文件 `crates/aiweb-core/tests/browser_kernel_regressions.rs`，测试包 `aiweb-core` / target `browser_kernel_regressions`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查受限盒模型布局、文本折行、链接命中测试、显示列表/BGRA 软件光栅化与 `BrowserSession` 的真实导航历史、`PageRegistry` 代际、`HandoffSession` epoch、`@N` 快照引用失效、加载失败回退保留、用户接管阻断与 Space 进程内隔离；公网保持关闭（仅回环 `http://`/`file://`/`about:`），不执行 JavaScript、无 OS 沙箱，状态重启即丢失，非浏览器兼容、非 ego(lite) 功能对等、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P13-SEC-03-01 | 块级盒模型 margin/padding/border/width 计算错误、文本未折行或链接坐标命中错位 | 给定受限 CSS 样式的嵌套块与链接段落执行布局并查询链接矩形与坐标命中 | 块级流按子集盒模型排布、长文本在容器宽度内折行，命中测试返回正确链接或空白区域 | `red_p13_layout_block_flow_text_links_and_hit_test` | fixture-only；子集布局几何断言，非像素级跨引擎一致 |
| P13-SEC-03-02 | `display:none` 节点仍占布局空间或进入绘制列表，或长串溢出未按规则换行/裁剪 | 构造含 `display:none` 子树与超宽不可断文本的布局场景并生成显示列表/光栅化 | `display:none` 子树不生成可见布局盒与绘制命令；超宽文本按受限折行/边界策略处理，不无限撑破视口或写入缓冲越界 | `red_p13_layout_display_none_and_overflow_wrapping` | fixture-only；布局与显示列表断言，非完整 CSS 溢出规范 |
| P13-SEC-03-03 | 导航历史前进/后退/重载状态错乱，或页面代际前进后旧 `@N` 快照引用仍可解析 | 在 `BrowserSession` 中连续导航、back/forward/reload 后使用旧代际快照引用 | 历史栈与当前索引正确推进，重载保持当前条目并推进文档代际；旧代际 `@N` 引用显式返回过期错误而不误命中新页面元素 | `red_p13_browser_navigate_history_and_generation_ref_invalidation` | fixture-only；进程内代际 fencing，非持久会话恢复 |
| P13-SEC-03-04 | 激活 `@N` 引用未导航到该元素真实 `href`，或跨页面/过期代际引用被错误接受 | 从真实 DOM 快照取得链接 `@N` 引用并激活，再尝试跨页或过期引用激活 | 有效引用读取真实 DOM `href` 并按策略导航；跨 Space/页面或代际不匹配的引用被围栏显式拒绝，不改变当前页 | `red_p13_browser_activate_ref_navigates_real_href_and_stale_fencing` | fixture-only；真实 href 子集导航，公网目标仍被出站策略拒绝 |
| P13-SEC-03-05 | 导航拉取失败清空当前正常页面，或用户接管后旧 epoch 的 Agent 动作仍被执行 | 先加载有效页面再请求不可达/策略拒绝地址；随后触发 `HandoffSession` 用户接管并用旧 epoch 调用 Agent 操作 | 拉取失败保留原页面与 DOM/像素状态并返回错误；用户接管推进 epoch 后旧 epoch Agent 导航/激活请求一律被阻断 | `red_p13_browser_failed_fetch_keeps_page_and_user_control_blocks_agent_epoch` | fixture-only；失败保持与交接 fencing，非真实浏览器控制权证明 |
| P13-SEC-03-06 | 多 Space 间会话/Cookie/历史状态互相泄露，或上下文摘要不来自真实 DOM | 在两个 Space 分别加载不同本地/回环页面与 Cookie，交叉读取上下文投影 | 各 Space 的 `BrowserSession`、历史与实例状态严格隔离；上下文摘要来自当前真实 DOM 可见内容与受支持链接，不伪造标签或引用 | `red_p13_browser_per_space_isolation_and_context_from_real_dom` | fixture-only；进程内隔离断言，非 OS/账号沙箱隔离 |

### 2.4 `ego_3d_browsing_assist`（P13 `aiweb-ego` 3D 浏览辅助工作区；守卫文件 `apps/aiweb-ego/tests/ego_browser_3d_regressions.rs`，测试包 `aiweb-ego` / target `ego_browser_3d_regressions`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查 `apps/aiweb-ego`（通过 path 依赖 `aiweb-core`）的 3D 辅助浏览工作区对真实 `BrowserSession` 的驱动、3D 视口射线到页面坐标的命中与链接导航、来自实时 DOM 的 3D `@N` 快照标签与链接激活、页面像素纹理屏幕 + z-buffer + 卡通 toon 渲染帧、控制栏按钮动作与策略传递，以及 3D 控制台用户接管状态阻断 Agent 操作；公网保持关闭、`https://` 拒绝、不执行 JavaScript，帧缓冲与会话仅驻留进程内存、进程重启即丢失，非浏览器兼容、非 ego(lite) 功能对等、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P13-SEC-04-01 | 3D 工作区使用硬编码假页面或未按 Space 隔离驱动真实 `BrowserSession` | 创建多个 Space 的工作区并分别导航到不同本地/回环测试页 | 每个 Space 绑定独立的 `aiweb-core` `BrowserSession`，读取到各自真实 DOM/标题/链接且互不串扰 | `red_p13_ego_workspace_drives_real_browser_sessions_per_space` | fixture-only；内核绑定断言，非多进程隔离 |
| P13-SEC-04-02 | 3D 视口射线点击未映射到页面命中测试或绕过 URL/出站策略直接导航 | 在带倾斜/透视的 3D 页面屏幕上投射点击射线命中链接像素或空白区域 | 射线命中屏幕四边形后换算页面坐标并调用真实页面命中测试；仅有效链接按策略触发导航，公网 href 被默认策略拒绝 | `red_p13_ego_3d_viewport_maps_click_to_page_hit_test_and_navigation` | fixture-only；数学映射与策略断言，非 GPU 窗口事件兼容 |
| P13-SEC-04-03 | 3D `@N` 快照标签来自过期或伪造列表，或点击标签未激活真实 DOM 链接 | 页面变更前后生成 3D 快照标签并触发标签激活/链接激活 | 标签文本与 `@N` 引用来自当前实时 DOM 投影；激活标签定位对应真实元素并导航其真实 `href`，旧代际引用失效 | `red_p13_ego_3d_snapshot_pins_come_from_live_dom_and_activate_links` | fixture-only；实时 DOM 引用断言，非持久快照存档 |
| P13-SEC-04-04 | 3D 场景未使用页面像素纹理、缺失 z-buffer 遮挡或卡通 toon 分段光照/描边 | 渲染含近处遮挡物与带页面纹理屏幕的场景并检查帧缓冲像素与确定性 | 屏幕三角形采样真实页面像素纹理，z-buffer 深度遮挡成立，卡通 toon 光照与黑色描边输出稳定且同输入帧确定 | `red_p13_ego_3d_scene_renders_page_texture_and_zbuffer_toon_frame` | fixture-only；软件 3D 帧断言，非硬件 GPU/浏览器合成器一致 |
| P13-SEC-04-05 | 3D 控制动作（Back/Forward/Reload/URL/Home/scope/policy 按钮）状态错乱或绕过网络策略 | 通过工作区控制接口或射线命中工具栏按钮触发导航、历史与策略动作 | 各控制按钮驱动真实 `BrowserSession` 对应方法并同步 3D 屏幕纹理与地址栏状态；网络动作始终经 `EgressPolicy::LoopbackOnly` 校验 | `red_p13_ego_control_actions_nav_back_forward_reload_url_and_policy` | fixture-only；控制路由断言，公网保持关闭 |
| P13-SEC-04-06 | 3D 控制台处于用户接管状态时 Agent 仍能触发点击/导航/激活 | 在 3D 控制台模拟用户 handOff/takeOver 进入用户控制态后发起 Agent 操作 | 用户控制态下所有 Agent 来源的导航、射线点击与快照激活均被显式拒绝，页面与 3D 会话状态不被改变，直到用户显式交还且 epoch 匹配 | `red_p13_ego_user_control_state_blocks_agent_actions_in_3d_console` | fixture-only；进程内交接阻断，非 OS 输入设备级独占 |

## 3. 覆盖统计（fixture-only）

| 模块 | 守卫文件 | 测试包 / target | 场景行数 | 去重守卫数 | 覆盖程度 |
|---|---|---|---|---|---|
| `native_url_http_file_loader` | `crates/aiweb-core/tests/url_http_regressions.rs` | `aiweb-core` / `url_http_regressions` | 6 | 6 | fixture-only |
| `html_dom_and_css_cascade` | `crates/aiweb-core/tests/html_css_regressions.rs` | `aiweb-core` / `html_css_regressions` | 6 | 6 | fixture-only |
| `layout_and_browser_session` | `crates/aiweb-core/tests/browser_kernel_regressions.rs` | `aiweb-core` / `browser_kernel_regressions` | 6 | 6 | fixture-only |
| `ego_3d_browsing_assist` | `apps/aiweb-ego/tests/ego_browser_3d_regressions.rs` | `aiweb-ego` / `ego_browser_3d_regressions` | 6 | 6 | fixture-only |
| 合计 | — | — | 24 | 24 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

1. 本次**未修改** v1.0 至 v1.9 十份历史目录的正文与任何字节；v1.10 校验器对十者做整文件 SHA-256 固定校验，任何改动都会失败。
2. 本次**未改动**任何 Rust 源码、`tests/results/test_registry.json`、主 `wbs_index.json`、README、`LICENSE`、`Cargo.toml` 授权字段、ADR/DEC 签署状态或 `MANIFEST.sha256`；`tests/scripts/run_all.sh` 与 `tests/scripts/run_all.ps1` 仅追加 WBS P13 与 SEC v1.10 两个离线校验器调用行。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，`fixture_tests_passed` 永不等于安全验收。56 项群组/对抗计划全部保持 `未执行`，公网保持关闭，`tests/results/verified_execution.json` 缺失，`release_gate` 仍为 BLOCKED（rc=4）。Cookie 与会话仅在实例进程内存，进程重启即丢失，属于非持久化审计状态。
4. 24 个守卫函数名是并行 P13 原生内核与 `aiweb-ego` 工作包的实现契约：在四个守卫测试文件全部合并落盘前，`tests/scripts/validate_sec_catalog_v110.py` 默认模式在完成全部静态目录、历史哈希与脚本同步检查（以及已存在文件的无多余守卫检查）后打印 `PENDING` 并退出 0；传入 `--require-guards` 时，任一守卫文件缺失或守卫函数缺失都会立即失败（退出码非零）。全部落地后校验器逐一核验磁盘上 24 个 `fn` 定义存在、每个文件无映射外额外守卫函数。在此之前及之后均不得以本目录宣称 OS 沙箱、TLS、JS 支持、浏览器兼容、ego(lite) 对等或安全验收完成。
