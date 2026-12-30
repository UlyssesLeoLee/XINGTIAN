# P13 原生网页内核子集与美式卡通真 3D 浏览辅助交付证据（2026-12-29）

> 本文件记录 P13 真实交付、代码集成、实机 GUI 冒烟、红绿门禁与交付同步的全部事实。文档子分支先行写入子分支内可独立完成的离线校验结果，随后合并回 `dev`（文档合并提交 `063e29b`），由主会话在主工作区完成全量 `cargo fmt`/`clippy`/`cargo test`、72 项红绿门禁核对、`run_all.sh`、`--require-guards`、`release_gate.py` 与 `MANIFEST.sha256` 最终复跑并写入 §9.2–§9.3 实测结果；不伪造数字、不提前宣称门槛达成或安全验收。

## 1. 概览、用户需求与交付基线

- **用户目标**：在自有内核（`crates/aiweb-core`）上实现原生 Rust 浏览器，并以美式卡通真 3D 界面真正辅助核心网页浏览：URL 导航、阅读页面文字/链接、点击链接、后退/前进/重载/主页、4 个相互隔离的 Space（`space-alpha`/`space-beta`/`space-gamma`/`space-delta`）、Snapshot `@N` 固定引用、Scope 过滤（`full`/`viewport`/`iframe`），以及人机交接 epoch 围栏（`Hand off` / `Take over (User)` / `Release to Agent`）。
- **为什么 P11 的纯夹具 Ego 不够**：P11 交付的 `aiweb-ego`（见 `evidence/execution_2026-12-29_p11_ego_cartoon3d.md`）只是 `ego(lite)` 公开语义的进程内确定性**夹具参照**——Space 隔离、Snapshot 临时引用与交接 epoch 仅作用于内存中的模拟状态，**不实现真实 URL/HTTP 加载、HTML DOM、CSS 层叠、布局、页面像素光栅化或网页链接点击导航**，明确声明不加载网页、不依赖 `aiweb-core`（其 3D 画面是四个卡通立方体而非真实网页）。因此它无法回答“在自有内核上打开一个网页并用 3D 界面辅助浏览”的需求。P13 在保留 P11 夹具模块与 `--probe` 契约不变的前提下，补齐了纯 std 受限原生内核与驱动该内核的 3D 浏览工作区。
- **交付基线与代码合并**：P13 代码最终合并进 `dev` 的 `--no-ff` 合并提交为 **`fb18a05`**（代码树与视觉打磨提交 **`b0311da`** 完全一致）。本交付同步工作在独立 worktree `F:/XINGTIAN_wt/p13-08-docs`（分支 `wp-p13-docs-evidence`，起点提交 `b0311da`）内完成，仅修改文档与 P13 阶段 WBS/索引，不触碰 Rust 源码、`Cargo.toml`/`Cargo.lock`、`LICENSE`、ADR/DEC、`test_registry.json`、红绿矩阵、`MANIFEST.sha256`、门禁脚本或任何 SEC v1.0..v1.9 目录/校验器。
- **工具链与供应链事实**：纯 Rust `std`、零第三方 crate；`Cargo.lock` 恰有 **5 个**工作区包（`aiweb-console`、`aiweb-core`、`aiweb-ego`、`aiweb-headed`、`aiwebctl`）且无任何 `source` 字段；`apps/aiweb-ego/Cargo.toml` 使用标准段声明 `aiweb-core = { path = "../../crates/aiweb-core" }`（此前某代理使用混淆 TOML 写法的尝试已被拒绝并在 `35ed240` 修正为标准写法）。
- **重型命令执行位置说明**：为避免并发干扰，文档子分支内只运行纯 stdlib 离线校验器（§9.1）；全量 72 项红绿门禁在隔离 worktree `F:/XINGTIAN_wt/mutation`（`CARGO_TARGET_DIR` 独立）对 `6b97c99` 完整运行并返回 rc=0（72/72 PASS），#69..#72 另在 `F:/XINGTIAN_wt/p13-rg-recheck`（独立 `CARGO_TARGET_DIR`）对最终代码合并 `fb18a05` 复测 4/4 PASS；全量 `cargo fmt`/`clippy`/`cargo test`、`run_all.sh` 与 `release_gate.py` 由主会话在合并后的主工作区独立复跑（实测结果见 §9.3）。

## 2. 治理红线（全程未违背）

1. **公网保持关闭**：默认 `EgressPolicy::LoopbackOnly`，仅允许主机为 `127.0.0.1`、`localhost`、`::1` 的 `http://` 回环请求、本地 `file://` 与内部 `about:` 页面。
2. **不支持 HTTPS/TLS**：纯 std 无 TLS 实现；`https://` 在建立任何 socket 之前即返回 `https_tls_unsupported_pure_std` 显式拒绝，绝不静默降级为明文 HTTP。
3. **无 JavaScript / WebSocket / 磁盘 Cookie 持久化**：脚本只作为 rawtext 惰性文本存在、绝不执行；Cookie 仅驻留实例内存并按域/路径/过期匹配，进程退出即丢失。
4. **不越界宣称**：不声称 Chromium/WebKit/Gecko 兼容、完整 HTML5/CSS3 规范符合性、ego(lite) 功能对等（parity）或协议兼容、OS 沙箱、安全验收或持久化审计证据（`NOT durable audit evidence`）。SEC v1.10 状态为 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`。
5. **门槛与计划测试不动**：`G-P13-1`..`G-P13-4` 在索引中全部保持 `achieved: false`、`evidence_file: null`；`tests/results/test_registry.json` 中 **56 项**群组/对抗计划测试全部保持 `未执行`（该文件未改动）；`tests/results/verified_execution.json` 保持缺失（未创建）；`release_gate.py` 保持 **rc=4（BLOCKED）**。
6. **签署与授权红线**：所有 ADR/DEC 保持 `DRAFT_PENDING_SIGNATURE` 且签名行留空；`LICENSE`（MIT 文本）与 `Cargo.toml`（`MIT OR Apache-2.0`）授权字段不一致问题保持原样，留待所有者决策，代理不修改、不代签。
7. **MANIFEST 处理边界**：文档子分支内未改动 `MANIFEST.sha256`；合并后由主会话统一重算 5 项漂移条目并验证最终 HEAD 42/42 与 git blob 一致（详见 §9.2）。

## 3. 架构与模块清单

### 3.1 `crates/aiweb-core` 新增原生内核模块

| 模块 | 关键实现与边界 |
| --- | --- |
| `crates/aiweb-core/src/url.rs` | http/https/file/about URL 子集解析；相对路径 `.`/`..` 归一化与 `resolve_url`；拒绝 `javascript:`、`data:`、`vbscript:` scheme 及 `user:pass@` 内嵌凭据（userinfo）。 |
| `crates/aiweb-core/src/http_client.rs` | `HttpFetcher` 实现 `PageFetcher` trait（并为闭包提供 `PageFetcher` 实现）；默认 `EgressPolicy::LoopbackOnly`；实例内存 Cookie Jar；Content-Length / chunked / EOF 正文分帧、响应头/正文上限、超时、100 Continue 处理、仅支持 identity 编码；301/302/303/307/308 重定向逐跳重新校验出站策略并拒绝 HTTPS 降级（有跳数上限）；`https://` 在建 socket 前报 `https_tls_unsupported_pure_std`；`file://` 按扩展名给 MIME 并对路径做百分号解码（`2f2235a`）。 |
| `crates/aiweb-core/src/html.rs` | 迭代显式栈 DOM 解析器（无递归爆栈风险），`MAX_DOM_NODES=50_000`、最大深度 `MAX_DEPTH=512`；实体解码、跳过注释与 DOCTYPE、void 元素不入栈、`script`/`style` rawtext 按纯文本处理；提供 `links()` 链接抽取与 `to_outline_text(max_chars)` 有界可见大纲。 |
| `crates/aiweb-core/src/css.rs` | 标签 / `.class` / `#id` / 复合 / 后代 / `*` 选择器；按特异性元组与源顺序层叠、内联 `style` 覆盖、可继承与不可继承属性区分、UA 标签默认样式、1–4 值 margin/padding/border 简写、颜色/em/长度解析、`@media` 块平衡跳过；`flex`/`grid` 回退为 block，伪类选择器忽略。 |
| `crates/aiweb-core/src/layout.rs` | 块级/内联流与文本折行、`<br>`、`inline-block`、`display:none` 子树跳过、命中测试取最小包含面积元素；`paint_to_bgra` 纯软件光栅化器（含 5x7 点阵字体、下划线链接样式）。 |
| `crates/aiweb-core/src/browser.rs` | `BrowserSession` 集成 `PageRegistry` 页面代际递增与 `HandoffSession` epoch 围栏（Agent 调用先判 `StaleLease` 再判 `Unauthorized`，用户调用不受 Agent 控制态影响）；内置 `about:home`/`about:guide`/`about:styles`/`about:blank`，未知 `about:` 直接报错不联网；`text/plain` 转义后包裹进 `<pre>`；导航拉取失败**失败关闭并完整保留旧 URL/DOM/布局/代际/历史/快照引用**；`@1..@N` 快照引用带 `StaleSnapshot`/`InvalidLocator` 围栏；`engine_error_code` 错误码映射。 |

### 3.2 `apps/aiweb-ego` 新增浏览工作区与界面（及 P11 夹具隔离）

- **`src/workspace.rs`**：`BrowserWorkspace` 持有对应 `contract::SPACE_IDS` 的 **4 个独立 `BrowserSession`**；导航后 pins 自动刷新并通过 `pins_generation` 校验快照代际新鲜度；`open_target` 处理 URL、本地文件路径与 `file://`；`viewport_click` 委托 `activate_at` 做真实布局命中；`activate_pin` 激活真实 `@N` 链接；Agent 方法统一经过 `agent_navigate` 交接 epoch 围栏；有界日志 `MAX_LOG_LINES=64`。
- **`src/scene3d.rs`**：纯软件 3D 渲染，逐像素 z-buffer（`if z < zbuf[idx]`），透视校正 UV 采样实时页面 BGRA 像素纹理；美式卡通黄/橙色挤出立体边框与黑色描边、漫画网点天空/地面、3D Space 传送门卡片（S1–S4）、4 个 3D dock 按钮（Back/Forward/Reload/Home）；右栏实时 `@N` 角标，仅对**当前视口内可见**的链接绘制红框、细引线与右缘 3D 菱形标记（避免视口外链接在底部堆叠——见 §8 冒烟经验）；Newton 逆双线性映射 `map_quad_point`；点击优先级 `scene_click_target` 为 **Pin → Dock → Space → PageUv**。
- **`src/browser_window.rs`**：Win32 窗口类 `AIWEB_NATIVE_BROWSER_3D_CLASS`；URL 编辑框子类化支持 Enter 导航、工具栏按钮；左侧 Space 列表（紧凑 38% 宽度）与大日志列表（带横向滚动）；GDI `CreateDIBSection` + `TextOutW` 输出清晰页面文字并以软件 BGRA 回退；窗口标题显示当前页面标题；`dispatch_scene_click` 供窗口鼠标消息与单元测试共用同一命中入口。非 Windows 平台 `run` 返回 `PLATFORM_UNSUPPORTED`（主程序映射 rc=3）。
- **`src/main.rs`**：CLI 参数解析与启动接线；默认有头原生浏览器启动在 `about:home`。
- **P11 旧夹具模块与 `--probe` 边界**：`src/contract.rs`、`src/ego.rs`、`src/render3d.rs`、`src/window.rs` **原样保留未改**，继续承载 P11 夹具契约与语义参照单测；`--probe` 输出的仍是 `fixture_only: true` 的旧 P11 契约 JSON。因此在文档与验收口径中必须明确：**`--probe` = 旧 P11 夹具契约输出；默认有头模式与 `--url`/`--open` = 新的 P13 原生内核浏览器**。同时，`apps/aiweb-ego/tests/ego_contract_regressions.rs` 中 `red_p11_01_no_aiweb_core_dependency` 为遵守 SEC v1.9 目录固定测试函数名而**保留原函数名**，其断言内容已诚实更新为：验证 P13 标准 path 依赖 `aiweb-core` 存在，同时断言 P11 旧夹具模块未反向依赖内核模块而保持隔离。

## 4. 工作包、分支与合并历史

以下代码均经 rebase 后以 `git merge --no-ff` 并入 `dev`；特性分支 `wp-p13-*` 保留未删（临时 worktree 由主会话统一清理）。

| 阶段/行文编号 | 对应正式阶段 WP | 分支 / 提交（rebase 前后均注明） | `dev` 合并提交 | 交付内容 |
| --- | --- | --- | --- | --- |
| Wave 1 URL/HTTP | P13-01 | `wp-p13-01-url-http`，提交 `29165f9` | `7207350` | `url.rs`、回环 HTTP/1.1 + `file://` 加载器、`url_http_regressions.rs` |
| Wave 1 HTML/CSS | P13-02 | `wp-p13-02-html-css`，原提交 `50ae3e8`（rebase 后 `c7b71bd`） | `e638273` | `html.rs`、`css.rs`、`html_css_regressions.rs` |
| 脚手架/治理基线 | P13-05（WBS/SEC 部分） | 脚手架 `311174e`；`wp-p13-03-wbs-sec` 提交 `adeb6b0`（阶段文档中早期引用 `66f9d17`） | `f922f03` | P13 WBS/索引/校验器、SEC v1.10 目录与 `validate_sec_catalog_v110.py`、四页演示站点、`run_all` 追加行 |
| Wave 2a 布局与会话 | P13-03 | `db3ce56`（合并 `03aef27`）；追加 `2f2235a` | `03aef27`（+ 直接提交 `2f2235a`） | `layout.rs`、`browser.rs`（含 `BrowserSession` 与软件光栅化集成）、`browser_kernel_regressions.rs`、`file://` 百分号解码与 lib.rs 范围说明 |
| Wave 2b 3D 浏览工作区 | P13-04 | `wp-p13-05-ego-3d`：`3ce952a` + `35ed240`（修正混淆 TOML 为标准 path 依赖并诚实更新 P11-01 依赖守卫） | `c08a412` | `workspace.rs`、`scene3d.rs`、`browser_window.rs`、`main.rs` 接线、`ego_browser_3d_regressions.rs` |
| 内核红绿扩展 | P13-05（红绿 #61..#68） | `wp-p13-06-redgreen`，原提交 `ceba9a4`（rebase 后 `439aa1c`） | `17e98be` | `run_red_green_gate.py` 新增内核变异 #61..#68 |
| 3D 界面红绿扩展 | P13-05（红绿 #69..#72） | 主会话追加提交 `6b97c99` | `6b97c99`（随后续链进入 `dev`） | 新增 3D 工作区/映射/dock/交接围栏变异 #69..#72，红绿计划总数达 **72** |
| 3D 视觉打磨（行文 P13-07） | 属 P13-04 后续打磨（阶段 WBS 正式编号仍为 6 个工作包 `P13-01`..`P13-06`，不新增 `P13-07` WP ID） | `wp-p13-07-3d-visual-polish`，提交 `b0311da` | `fb18a05`（`dev` 最终代码合并） | 放大 3D 页面（`PAGE_W=7.4`、`PAGE_H=4.8`、`PAGE_CY=0.30`，配合 `FOCAL_SCALE=1.45`、`CAMERA_DIST=11.0` 使 dock 与页面 AABB 间距清晰且 dock 完整入画）、可见链接高亮/引线/菱形与 `@N` 角标防堆叠、两张实机截图与 GUI 冒烟日志 |
| 文档与证据同步 | P13-06 | `wp-p13-docs-evidence`（worktree `F:/XINGTIAN_wt/p13-08-docs`） | `063e29b` | 双语 README、主 WBS §11.9、阶段 WBS/索引（P13-06 `delivery_synced`）、本证据文档 |

> 注：P12 为代码评审整改轮，未单独发布阶段 WBS 文件，故 P13 阶段 WBS 的 `predecessor_document` 仍为 `AIPWE-WBS-P11-001 v1.0`。

## 5. SEC v1.10 映射与离线校验器口径

- **SEC v1.10 目录**：`docs/design/SEC_Negative_Catalog_v1.10.md`（`AIPWE-SEC-CAT-011` v1.10.0），4 节 × 6 场景 = **24 个 `P13-SEC` 场景 / 24 个 `red_p13_*` 守卫函数**（4 个测试文件各 6 个），状态 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`。`tests/scripts/validate_sec_catalog_v110.py` 对 SEC v1.0..v1.9 共 10 份历史目录文件做整文件 SHA-256 固定；现 24 个守卫已全部落盘，`python3 tests/scripts/validate_sec_catalog_v110.py --require-guards` 实测 **rc=0**（24/24 守卫函数解析通过），`python3 tests/scripts/validate_sec_catalog_v19.py --require-guards` 亦实测 **rc=0**（既有 24 个 P11 守卫 24/24 解析通过）。
- **25 个离线校验器（`run_all.sh` 与 `run_all.ps1` 均全部调用；已核对 `run_all.sh` 中调用 `tests/scripts/validate_*.py` 的行恰为 25 行，按脚本内出现顺序逐一列明如下）**：

| # | 脚本路径 | 校验对象 |
| --- | --- | --- |
| 1 | `tests/scripts/validate_traceability.py` | 追踪矩阵/需求与测试追踪一致性 |
| 2 | `tests/scripts/validate_wbs.py` | 主 WBS（44 工作包） |
| 3 | `tests/scripts/validate_wbs_phase1.py` | Phase 1 WBS |
| 4 | `tests/scripts/validate_wbs_phase2.py` | Phase 2 WBS |
| 5 | `tests/scripts/validate_wbs_phase3.py` | Phase 3 WBS |
| 6 | `tests/scripts/validate_wbs_phase4.py` | Phase 4 WBS |
| 7 | `tests/scripts/validate_wbs_phase5.py` | Phase 5 WBS |
| 8 | `tests/scripts/validate_wbs_phase6.py` | Phase 6 WBS |
| 9 | `tests/scripts/validate_wbs_phase7.py` | Phase 7 WBS |
| 10 | `tests/scripts/validate_wbs_phase8.py` | Phase 8 WBS |
| 11 | `tests/scripts/validate_wbs_phase9.py` | Phase 9 WBS |
| 12 | `tests/scripts/validate_supply_chain.py` | 供应链与零第三方 crate |
| 13 | `tests/scripts/validate_sec_catalog.py` | SEC 负例目录 **v1.1**（`AIPWE-SEC-CAT-002`；同时核查 v1.0 `AIPWE-SEC-CAT-001` 文件存在且未改写，无后缀文件名不代表 v1.0） |
| 14 | `tests/scripts/validate_sec_catalog_v12.py` | SEC 负例目录 v1.2 |
| 15 | `tests/scripts/validate_sec_catalog_v13.py` | SEC 负例目录 v1.3 |
| 16 | `tests/scripts/validate_sec_catalog_v14.py` | SEC 负例目录 v1.4 |
| 17 | `tests/scripts/validate_sec_catalog_v15.py` | SEC 负例目录 v1.5 |
| 18 | `tests/scripts/validate_sec_catalog_v16.py` | SEC 负例目录 v1.6 |
| 19 | `tests/scripts/validate_sec_catalog_v17.py` | SEC 负例目录 v1.7 |
| 20 | `tests/scripts/validate_wbs_phase10.py` | Phase 10 WBS |
| 21 | `tests/scripts/validate_sec_catalog_v18.py` | SEC 负例目录 v1.8 |
| 22 | `tests/scripts/validate_wbs_phase11.py` | Phase 11 WBS |
| 23 | `tests/scripts/validate_sec_catalog_v19.py` | SEC 负例目录 v1.9 |
| 24 | `tests/scripts/validate_wbs_phase13.py` | Phase 13 WBS |
| 25 | `tests/scripts/validate_sec_catalog_v110.py` | SEC 负例目录 v1.10 |

按类别汇总：traceability 1 个 + WBS 校验器 13 个（主 WBS `validate_wbs.py` + `phase1`..`phase11` 11 个 + `phase13`，无 Phase 12 独立 WBS）+ supply_chain 1 个 + SEC 目录校验器 10 个（`validate_sec_catalog.py` 对应 v1.1，另有 `v12`..`v19` 共 8 个与 `v110` 1 个）= **25** 个。

以下为 24 个 SEC v1.10 守卫函数按所属测试文件分组的完整映射（函数名逐字读取自磁盘 Rust 测试与 v1.10 目录）：

**第 1 节 · URL 与网络出站围栏 → `crates/aiweb-core/tests/url_http_regressions.rs`（`aiweb-core`，URL / HTTP / 出站策略）**

| 场景 ID | 守卫函数名 |
| --- | --- |
| `P13-SEC-01-01` | `red_p13_url_relative_resolution_and_schemes` |
| `P13-SEC-01-02` | `red_p13_url_rejects_script_and_credentials` |
| `P13-SEC-01-03` | `red_p13_http_default_policy_blocks_public_egress` |
| `P13-SEC-01-04` | `red_p13_https_refused_without_plaintext_downgrade` |
| `P13-SEC-01-05` | `red_p13_http_loopback_get_chunked_and_redirect_fencing` |
| `P13-SEC-01-06` | `red_p13_http_body_cap_cookie_jar_and_file_loader` |

**第 2 节 · HTML DOM 与 CSS 子集 → `crates/aiweb-core/tests/html_css_regressions.rs`（`aiweb-core`，HTML DOM 与 CSS 子集层叠）**

| 场景 ID | 守卫函数名 |
| --- | --- |
| `P13-SEC-02-01` | `red_p13_html_dom_entities_attributes_and_void` |
| `P13-SEC-02-02` | `red_p13_html_rawtext_comments_and_deep_nesting_bounded` |
| `P13-SEC-02-03` | `red_p13_html_links_and_visible_outline` |
| `P13-SEC-02-04` | `red_p13_css_specificity_descendant_and_source_order` |
| `P13-SEC-02-05` | `red_p13_css_inheritance_inline_override_and_display_none` |
| `P13-SEC-02-06` | `red_p13_css_values_shorthands_and_at_rule_skipping` |

**第 3 节 · 布局、`BrowserSession` 与代际/交接围栏 → `crates/aiweb-core/tests/browser_kernel_regressions.rs`（`aiweb-core`，布局、光栅化与 `BrowserSession`）**

| 场景 ID | 守卫函数名 |
| --- | --- |
| `P13-SEC-03-01` | `red_p13_layout_block_flow_text_links_and_hit_test` |
| `P13-SEC-03-02` | `red_p13_layout_display_none_and_overflow_wrapping` |
| `P13-SEC-03-03` | `red_p13_browser_navigate_history_and_generation_ref_invalidation` |
| `P13-SEC-03-04` | `red_p13_browser_activate_ref_navigates_real_href_and_stale_fencing` |
| `P13-SEC-03-05` | `red_p13_browser_failed_fetch_keeps_page_and_user_control_blocks_agent_epoch` |
| `P13-SEC-03-06` | `red_p13_browser_per_space_isolation_and_context_from_real_dom` |

**第 4 节 · `aiweb-ego` 3D 浏览工作区 → `apps/aiweb-ego/tests/ego_browser_3d_regressions.rs`（`aiweb-ego`，3D 工作区、射线点击、快照标签与交接阻断）**

| 场景 ID | 守卫函数名 |
| --- | --- |
| `P13-SEC-04-01` | `red_p13_ego_workspace_drives_real_browser_sessions_per_space` |
| `P13-SEC-04-02` | `red_p13_ego_3d_viewport_maps_click_to_page_hit_test_and_navigation` |
| `P13-SEC-04-03` | `red_p13_ego_3d_snapshot_pins_come_from_live_dom_and_activate_links` |
| `P13-SEC-04-04` | `red_p13_ego_3d_scene_renders_page_texture_and_zbuffer_toon_frame` |
| `P13-SEC-04-05` | `red_p13_ego_control_actions_nav_back_forward_reload_url_and_policy` |
| `P13-SEC-04-06` | `red_p13_ego_user_control_state_blocks_agent_actions_in_3d_console` |

## 6. 红绿变异门禁 #61..#72 与红绿判定标准

`tests/scripts/run_red_green_gate.py` 的 `MUTATIONS` 列表现共定义 **72 项**变异（既有 #1..#60 保持不变）。新增 12 项为：原生内核 #61..#68（`aiweb-core` 的 url/http/html/css/layout/browser 模块）与 3D 浏览界面 #69..#72（`aiweb-ego` 的 workspace/scene/window）。P13-05 早期的 `60→68` 仅是中间扩展步骤，补入 #69..#72 后总数口径统一为 **60→72**。逐项精确字段（直接解析自脚本 AST）如下：

| 编号 | 包 / 测试目标 | `defect`（精确原文） | `file` | `test`（守卫函数） |
| --- | --- | --- | --- | --- |
| #61 | `aiweb-core` / `url_http_regressions` | `P13-01 relative dot-dot path normalization removed` | `crates/aiweb-core/src/url.rs` | `red_p13_url_relative_resolution_and_schemes` |
| #62 | `aiweb-core` / `url_http_regressions` | `P13-01 https refusal bypassed` | `crates/aiweb-core/src/http_client.rs` | `red_p13_https_refused_without_plaintext_downgrade` |
| #63 | `aiweb-core` / `url_http_regressions` | `P13-01 http content-length body cap bypassed` | `crates/aiweb-core/src/http_client.rs` | `red_p13_http_body_cap_cookie_jar_and_file_loader` |
| #64 | `aiweb-core` / `html_css_regressions` | `P13-02 html void element pushed onto open stack` | `crates/aiweb-core/src/html.rs` | `red_p13_html_dom_entities_attributes_and_void` |
| #65 | `aiweb-core` / `html_css_regressions` | `P13-03 css specificity tuple order reversed` | `crates/aiweb-core/src/css.rs` | `red_p13_css_specificity_descendant_and_source_order` |
| #66 | `aiweb-core` / `browser_kernel_regressions` | `P13-04 layout display none subtree not skipped` | `crates/aiweb-core/src/layout.rs` | `red_p13_layout_display_none_and_overflow_wrapping` |
| #67 | `aiweb-core` / `browser_kernel_regressions` | `P13-04 browser snapshot generation staleness check removed` | `crates/aiweb-core/src/browser.rs` | `red_p13_browser_navigate_history_and_generation_ref_invalidation` |
| #68 | `aiweb-core` / `browser_kernel_regressions` | `P13-04 browser agent_navigate epoch fencing bypassed` | `crates/aiweb-core/src/browser.rs` | `red_p13_browser_failed_fetch_keeps_page_and_user_control_blocks_agent_epoch` |
| #69 | `aiweb-ego` / `ego_browser_3d_regressions` | `P13-05 workspace pin generation staleness check removed` | `apps/aiweb-ego/src/workspace.rs` | `red_p13_ego_3d_snapshot_pins_come_from_live_dom_and_activate_links` |
| #70 | `aiweb-ego` / `ego_browser_3d_regressions` | `P13-05 3D page quad click UV mapping removed` | `apps/aiweb-ego/src/scene3d.rs` | `red_p13_ego_3d_viewport_maps_click_to_page_hit_test_and_navigation` |
| #71 | `aiweb-ego` / `ego_browser_3d_regressions` | `P13-05 3D Back dock action replaced with Home navigation` | `apps/aiweb-ego/src/browser_window.rs` | `red_p13_ego_control_actions_nav_back_forward_reload_url_and_policy` |
| #72 | `aiweb-ego` / `ego_browser_3d_regressions` | `P13-05 workspace agent_open_url bypasses handoff epoch fencing` | `apps/aiweb-ego/src/workspace.rs` | `red_p13_ego_user_control_state_blocks_agent_actions_in_3d_console` |

**红绿判定标准（真实断言失败，非编译错误）**：

- **Red（红）**：变异应用后，守卫测试必须出现真实断言失败，即 cargo 输出包含 `test result: FAILED` 且退出码非零（cargo 通常为 **rc=101**，分类为 `test_failed`）。编译失败、链接失败（如 `LNK1104`）、无 `test result:` 摘要或空输出一律归类为 `infra_error`，**绝不算红**，脚本会按间隔重试（最多 4 次，间隔 1.5s），持续 infra 错误则判该变异失败。
- **Green（绿）**：恢复修复代码后，基线与恢复运行均须 **rc=0** 且输出含 `test result: ok.`（分类 `ok`）。
- **矩阵文件来源与核对**：`tests/results/red_green_matrix.json` 已由完整 72 项红绿门禁运行更新为 **72 条**且 `all_passed=true`（全部门禁在 `6b97c99` 隔离 worktree 实测通过；其中 #69..#72 因后续视觉打磨改动涉及 `scene3d.rs`/`browser_window.rs`，已在最终代码合并 `fb18a05` 上以独立 worktree/target 重新做 green→red→restored 三步实测，用该次实测结果覆写第 #69..#72 条并写入 `note` 来源说明；脚本已断言 #1..#68 所变异的源文件在 `6b97c99` 与 `fb18a05` 之间逐字节未变）。72 条记录全部 `red_classification="test_failed"`（`red_mutant_rc=101`）、`green_baseline_classification="ok"` 与 `green_restored_classification="ok"`（`rc=0`）。

## 7. CLI 与用户操作指南

### 7.1 命令行与退出码

| 命令 / 参数 | 行为与退出码 |
| --- | --- |
| `cargo run -p aiweb-ego` | 默认有头模式启动原生内核美式卡通真 3D 浏览器，初始页 `about:home`（Windows） |
| `cargo run -p aiweb-ego -- --url <target>` 或 `--open <target>` | 指定初始 URL 或本地文件路径（支持 `about:`、`file://`、回环 `http://` 或磁盘路径；两参数等价，同时给出时**最后一个生效**） |
| `cargo run -p aiweb-ego -- --space space-alpha`（或 `space-beta`/`space-gamma`/`space-delta`） | 指定初始激活 Space；传入未知 Space 返回 **rc=2**（`unknown_space`） |
| `cargo run -p aiweb-ego -- --mode headless` | 显式拒绝无头模式，stderr 输出 `headless_mode_refused: headless_mode_refused`，返回 **rc=2** |
| `cargo run -p aiweb-ego -- --probe` | 输出旧 **P11 夹具契约 JSON**（`fixture_only: true`）并 **rc=0** 退出——不代表 P13 实时浏览器会话 |
| `cargo run -p aiweb-ego -- --help` | 打印用法与夹具/有头说明并 **rc=0** 退出 |
| 非 Windows 平台运行有头模式 | 失败关闭返回 `PLATFORM_UNSUPPORTED`，进程退出码 **rc=3** |

### 7.2 窗口控件、3D 交互与键盘

- **顶部工具栏按钮**：`Back`、`Forward`、`Reload`、`Home`、URL 输入框（聚焦后按 **Enter** 即导航）+ `Go`、`< Space` / `Space >`（切换 Space）、`Snapshot @N`、`Scope`（在 `full`/`viewport`/`iframe` 间切换显示）、`Hand off`、`Take over (User)`、`Release to Agent`、`Local Demo`（通过 `file://` 直接打开 `tests/fixtures/browser_site/index.html`）。窗口标题栏同步显示当前页面标题。
- **3D 场景点击**：直接点击红框高亮的页面链接触发真实 `activate_at` 链接导航；点击底部 4 个 3D dock 键（`<`/`>`/`R`/`H` 对应后退/前进/重载/主页）驱动历史与重载；点击 S1–S4 3D Space 传送门卡片切换独立会话；点击右栏 `@N` 角标激活对应实时 DOM 快照链接。射线与屏幕四边形求交后由 `map_quad_point` 换算页面 UV，再命中真实页面布局，统一走 `dispatch_scene_click`，优先级 Pin → Dock → Space → PageUv。
- **键盘**：`Left`/`Right` 左右旋转 3D 偏航角（yaw），`Up`/`Down` 上下滚动页面，`F5` 重载当前页。
- **内置页面**：`about:home`（首页导航）、`about:guide`（操作指南）、`about:styles`（CSS 子集样式演示）、`about:blank`（空白页）；未知 `about:` 直接报错且不发起网络请求。`text/plain` 响应会被 HTML 转义后放入 `<pre>` 展示。
- **演示站点与确定性回环 HTTP**：`tests/fixtures/browser_site/` 含 `index.html`、`guide.html`、`space-alpha.html`、`network.html`（中文内联样式页面，仅用受支持 CSS 属性）。注意：夹具页面内有一个指向 `http://127.0.0.1:8765/index.html` 的字面量链接，**只有当 8765 端口恰好有本地服务器监听时才会成功加载**。为获得确定性的回环 HTTP 演示（避免 8765 被其他服务占用），可在任意空闲回环端口托管该目录：
  ```bash
  python3 -m http.server <port> --bind 127.0.0.1 --directory tests/fixtures/browser_site
  # 然后在浏览器 URL 栏或 --url 参数打开 http://127.0.0.1:<port>/index.html
  ```

## 8. 真实 Windows GUI 冒烟验证、截图说明与经验教训

以下冒烟在最终打磨代码（worktree release 二进制）上真实执行，结果已提交至 `evidence/p13_ego_browser_3d_home.png`、`evidence/p13_ego_browser_3d_http.png`（均为 **1360×860** PNG）与 `evidence/p13_gui_smoke.log`。

### 8.1 两张实机截图说明

1. **`evidence/p13_ego_browser_3d_home.png`**：`about:home` 首页。URL 输入框显示 `about:home`（经放大局部裁切核实，`about` 后的冒号确实存在，仅在全窗口缩放显示时视觉上较细淡）；黄色 toon 3D 顶栏卡片，3D 页面为真实内核 DOM 渲染结果，链接带红色高亮框、右缘黑色小菱形与引线，右栏显示实时 `@1..@6` 快照角标；左下/场景内 S1–S4 四个 Space 3D 传送门卡片，底部 `<`、`>`、`R`、`H` 四个 3D dock 键，间距干净、底部无视口外链接菱形杂乱堆叠。
2. **`evidence/p13_ego_browser_3d_http.png`**：真实回环 HTTP 页面。页面由 Python `ThreadingHTTPServer(('127.0.0.1', 0), ...)` 托管 `tests/fixtures/browser_site`（操作系统动态分配的空闲端口，本次实测为 **65185**）提供；URL 编辑框显示 `http://127.0.0.1:65185/index.html`，3D 页面渲染出中文主标题 **`XINGTIAN 原生网页内核演示首页`**；状态栏显示：`HTTP 200 | XINGTIAN Native Browser Home | http://127.0.0.1:65185/index.html | AGENT epoch 1 | gen 3 | links 6 | interactive 8 | err=- | ...`。

### 8.2 GUI 冒烟日志实测步骤（`evidence/p13_gui_smoke.log` 原文摘要）

窗口客户区 `(1344,821)`，3D 视口原点 `(294,116)`、尺寸 `(1040,663)`；初始 URL `about:home`：

1. **直接点击红框高亮的 3D 页面链接**（窗口坐标约 `(592,529)`）：URL 从 `about:home` 导航为 `about:guide`，状态栏 `HTTP 200`、标题 `Browser Guide & 3D Controls`（`gen 4`，`links 3 | interactive 3`）。
2. **点击 3D Back dock 键**：URL 退回 `about:home`（`HTTP 200`，标题 `XINGTIAN 3D Browser — Native Core Home`，`gen 5`）。
3. **点击 3D `@1` 快照角标**：URL 导航到 `about:guide`（`HTTP 200`，`gen 6`），证明 pins 来自实时 DOM 且激活真实 `href`。
4. **点击 3D `S2` Space 传送门卡片**：左侧 Space 列表选中索引切到 `1`（Space 2），其拥有独立会话历史与页面代际（`about:home`，`gen 2`，与 Space 1 的 `gen 6` 互不串扰）。
5. **URL 输入框 `WM_CHAR` 逐字符输入 + 点击 `Go` 按钮**：加载 `http://127.0.0.1:65185/index.html` 成功，`HTTP 200`，`links 6 | interactive 8`。
- 另行验证：向聚焦的 URL 编辑框发送真实键盘事件 `keybd_event`（VK_RETURN）同样成功加载该回环 HTTP 页面并返回 `HTTP 200`。

### 8.3 三条诚实的测试经验与根因说明（非隐藏缺陷、不粉饰）

1. **固定端口 8765 的 404 根因（不是解析器 bug）**：早期一次截图误点了演示页里写死的 `http://127.0.0.1:8765/index.html` 链接，而当时本机 **8765 端口已被一个与项目无关的既有服务占用**，该服务返回了 **`HTTP 404` 且响应体为空**。浏览器如实渲染了真实的“空正文 404 响应”并保留当前 URL，行为完全符合 HTTP 语义，**不是 HTML 解析器或布局 bug**。教训：回环 HTTP 验证一律使用系统动态分配的空闲端口（如上述 `ThreadingHTTPServer(('127.0.0.1', 0), ...)` 或自选空闲端口启动 `http.server`），不要假定固定 8765 空闲。
2. **物理鼠标点击被前景 Chrome 窗口遮挡（环境遮挡，非 3D 拾取失效）**：曾尝试用操作系统级 `SetCursorPos` + `mouse_event` 对屏幕坐标做物理鼠标点击 `@N` 角标，但点击未到达浏览器窗口。经 `WindowFromPoint` 检查确认，目标屏幕点被一个**重叠在前台的无关联 `Chrome_RenderWidgetHostHWND` 窗口**遮挡拦截。改用直接向本浏览器窗口 `HWND` 投递鼠标消息（走同一 `dispatch_scene_click` 与 3D 命中测试代码路径）后，精确命中 `@1` 角标、链接、dock 键与 Space 卡片并完成上述全部导航验证。该结论同时有对应单测（射线/四边形映射测试）佐证。
3. **`about:home` URL 冒号疑似的视觉误判**：全窗口截图缩小查看时，URL 栏 `about:home` 的冒号一度看似缺失；对 URL 输入框区域做像素级放大裁切检查确认**冒号字符完整存在**，只是小字号下笔画细。因此未为“修冒号”去改动 GDI 字体或字符串拼接逻辑，避免无的放矢引入回归。

## 9. 质量门禁结果

### 9.1 本交付同步分支已实测的离线校验器（真实执行，非占位）

在 `F:/XINGTIAN_wt/p13-08-docs` 内以 Python 3 直接执行（纯 stdlib、不调用 cargo），结果如下（提交前最终复核退出码均为 **0**）：

| 命令 | rc | 实测输出摘要 |
| --- | --- | --- |
| `python3 tests/scripts/validate_wbs.py` | 0 | `OK: 44 work packages, 5 milestones, ids consistent with WBS md; no unsourced completion claims` |
| `python3 tests/scripts/validate_wbs_phase13.py` | 0 | `OK: 6 P13 work packages, 4 unachieved gates; ids/parents/decisions consistent; no unsourced completion claims` |
| `python3 tests/scripts/validate_sec_catalog_v19.py --require-guards` | 0 | `OK: SEC negative catalog v1.9 covers 3 P11 guard suites, 24 scenarios, 24 distinct guard tests; v1.0..v1.8 SHA-256 pinned; all 24 disk guard functions resolved` |
| `python3 tests/scripts/validate_sec_catalog_v110.py --require-guards` | 0 | `OK: SEC negative catalog v1.10 covers 4 P13 guard suites (aiweb-core --test url_http_regressions, aiweb-core --test html_css_regressions, aiweb-core --test browser_kernel_regressions, aiweb-ego --test ego_browser_3d_regressions), 24 scenarios, 24 distinct guard tests; v1.0..v1.9 SHA-256 pinned; all 24 disk guard functions resolved` |
| `python3 tests/scripts/validate_traceability.py` | 0 | `OK: 157 requirements, 81 controls, 34 inherited + 22 red cases, all unexecuted; paths resolved` |
| `python3 tests/scripts/validate_supply_chain.py` | 0 | 5 个工作区包、0 第三方 crate；`license_consistency=mismatch_documented_pending_owner_decision`，rc=0 |

### 9.2 `MANIFEST.sha256` 重算与核对

- `MANIFEST.sha256` 共 42 条记录，存的是各路径 **git blob（LF 规范化）字节**的 SHA-256（仓库 `core.autocrlf=true`，因此核对按 `git show HEAD:<path>` 的 blob 字节计算，而非工作区 CRLF 字节）。
- 合并文档分支后，相对旧 `MANIFEST.sha256` 发生变化的恰为 5 条：`crates/aiweb-core/src/lib.rs`（`2f2235a`）、`tests/scripts/run_all.sh` 与 `tests/scripts/run_all.ps1`（P13-03 增加 v1.10 校验器行）、`README.md` 与 `README.zh-CN.md`（P13 同步）；其余 37 条未变。
- 已将上述 5 条更新为对应 HEAD git blob 的 SHA-256 并提交（`MANIFEST.sha256` 自身不在 42 条内，无自引用），随后对最终 HEAD 全部 42 条逐一重算核对：**42/42 完全一致**。

### 9.3 最终全量验证块（主工作区合并后独立复跑实测）

> 测量环境：Windows x64、纯 `std` 工具链、独立干净 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/main-final`；文档与矩阵合并提交 `063e29b` 之后实测（Rust 代码树与 `fb18a05` 完全相同）。

- **全量 cargo fmt / clippy / test 摘要**：cargo fmt --all -- --check 与 clippy -D warnings 均 rc=0，cargo test --workspace --all-targets rc=0（**58 个测试套件 / 1749 passed / 0 failed / 2 ignored**，2 项 ignored 为 stress 夹具、非 ST 证据；干净独立 CARGO_TARGET_DIR 直跑与 run_all.sh 内复跑数字一致）
- **72 项红绿门禁摘要**：**72/72 PASS**（60→72：新增 #61..#68 原生内核 + #69..#72 3D 界面 12 项；全量 72 项在隔离 worktree 对 `6b97c99` 实测 rc=0、`all_passed=true`，且 #69..#72 在最终代码合并 `fb18a05` 上以独立 worktree 与独立 target 另测 4/4 红 `rc=101 test_failed`、绿 `rc=0 ok`，`red_green_matrix.json` 如实记录来源；所有红均为真实断言失败而非编译错误）
- **25/25 离线校验器（含 `run_all.sh` / `run_all.ps1` 与 `--require-guards`）摘要**：**25/25 离线校验器 rc=0**（`bash tests/scripts/run_all.sh` 实测 rc=0，内部 `cargo fmt`/`clippy -D warnings`/全工作区测试全部通过；`run_all.ps1` 同步同一组 25 个命令；Chromium oracle 按默认跳过并如实提示，仅参考非兼容结论），另单独实测 `validate_sec_catalog_v19.py --require-guards`（24/24）与 `validate_sec_catalog_v110.py --require-guards`（24/24）均 rc=0；`release_gate.py` 实测保持 rc=4（BLOCKED），`verified_execution.json` 不存在
- **`MANIFEST.sha256` 42/42 核对摘要**：重算上述 5 项变化条目并提交后，按最终 HEAD `git show HEAD:<path>` blob 字节 SHA-256 逐条核对，**42/42 一致**（另以脚本实测确认）。

## 10. 治理边界声明（复述，不因交付而放宽）

- P13 交付的是**纯 Rust std、零第三方 crate 的有界原生网页内核子集**与驱动它的美式卡通真 3D 辅助界面：仅默认放行回环 `http://`、本地 `file://` 与内部 `about:`（`EgressPolicy::LoopbackOnly`，公网保持关闭），不支持 HTTPS/TLS（显式拒绝、绝不明文降级），不执行 JavaScript，不支持 WebSocket，Cookie 不写磁盘。
- **不是** Chromium/WebKit/Gecko 兼容浏览器、完整 HTML5/CSS3 实现、ego(lite) 功能对等或协议兼容；**不是** OS 沙箱；**不构成**安全验收（SEC v1.10 仅为 `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）；会话/Cookie/快照/页面状态仅存于进程内存、重启即丢失，**NOT durable audit evidence**。
- 本证据中的“交付完成/同步完成”仅指交付物存在、代码已集成且相应夹具测试与离线校验可复现执行，**不解除任何治理门禁**：`G-P13-1`..`G-P13-4` 全部未达成（`achieved=false`、`evidence_file=null`）；56 项计划测试保持 `未执行`；`verified_execution.json` 缺失，`release_gate.py` 保持 **rc=4（BLOCKED）**；所有 ADR/DEC 保持 `DRAFT_PENDING_SIGNATURE`；`LICENSE`（MIT）与 `Cargo.toml`（`MIT OR Apache-2.0`）差异保持待所有者决策。
