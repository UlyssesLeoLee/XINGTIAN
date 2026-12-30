---
document_id: AIPWE-WBS-P13-001
title: Phase 13 — 原生网页内核子集与卡通真 3D 浏览辅助
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-29
predecessor: AIPWE-WBS-P11-001 v1.0（docs/WBS_Phase11_v1.0.md，6 个工作包 / 4 道门槛未达成）
---

# Phase 13 — 原生网页内核子集与卡通真 3D 浏览辅助

> **演进定位（相对 P11 的变化）**：P12 是一轮评审整改（review-fix）轮次，未单独发布 WBS 阶段文档，因此本文档的 `predecessor_document` 仍记为 `AIPWE-WBS-P11-001 v1.0`。P11 明确“不实现真实 DOM/布局、不加载网页”；**P13 不同**：本阶段在 `crates/aiweb-core` 中新增**纯 Rust std、零第三方 crate 的原生 URL 解析、回环 HTTP/1.1（含 chunked 与重定向策略）与 Cookie Jar、`file://` 加载器、HTML DOM 解析器、CSS 子集层叠、布局/显示列表与 BGRA 软件光栅化**，并提供 `BrowserSession` 将真实页面代际、交接 epoch 与 `@N` 快照引用绑定起来；`apps/aiweb-ego` 通过 path 依赖接入 `aiweb-core`，在美式卡通真 3D 工作区中进行真实浏览辅助。

> **网络与安全边界（不可违背）**：**公网保持关闭**（默认 `EgressPolicy::LoopbackOnly`），默认加载器仅允许回环 `http://`（`127.0.0.1`、`localhost`、`::1`）、本地 `file://` 与内部 `about:` 页面；加载器在测试中**可以发起回环 TCP HTTP GET 请求**，但默认拒绝一切公网出站。**不支持 HTTPS/TLS**：纯 std 无 TLS 实现，遇到 `https://` 必须显式报错拒绝，绝不降级为明文 HTTP。**不执行 JavaScript**、不支持 WebSocket、Cookie 不写入磁盘（仅实例内存驻留，进程重启即丢失）、不具备完整 HTML5/CSS3 规范符合性、不是 Chromium/WebKit/Gecko 兼容浏览器、**不构成与 ego(lite) 的功能对等（非 parity）或界面/协议兼容**、不是 OS 沙箱、**不构成安全验收（非 security acceptance）**。会话、Cookie、快照与页面状态仅驻留进程内存，重启即丢失，**NOT durable audit evidence**。

> **状态语义（不可违背）**：工作包状态中的 `fixture_tests_passed` 仅表示对应原生受限子集的夹具/回归测试命令在本地可复现通过，**不等于**完整浏览器能力、公网可用、HTTPS 可用、JS 引擎存在、安全验收或门槛达成。`tests/results/test_registry.json` 中 **56 项群组/对抗计划测试保持未执行**（`status` 全部为 `未执行`）；`tests/results/verified_execution.json` 保持缺失，`release_gate.py` 保持 **rc=4（BLOCKED）**；本阶段门槛 `G-P13-1`..`G-P13-4` **全部未达成**。所有 ADR/DEC 仍为 `DRAFT_PENDING_SIGNATURE` 且签名行留空；`LICENSE`（MIT 文本）与 `Cargo.toml`（`MIT OR Apache-2.0`）授权表述不一致问题留待所有者决策，代理不修改 `LICENSE` 或 `Cargo.toml` 的 license 字段，也不代签任何文件。

## 1. 工作包

| 编号 | 名称 | 交付物 | 状态（允许 token） |
| --- | --- | --- | --- |
| P13-01 | 原生 URL 解析、回环 HTTP/1.1 与 `file://` 加载器 | `crates/aiweb-core/src/url.rs`（URL 解析与相对解析、拒绝 `javascript:` 与凭据）、`crates/aiweb-core/src/http_client.rs`（默认 `EgressPolicy::LoopbackOnly` 回环 HTTP/1.1、chunked、重定向逐跳围栏、正文上限、内存 Cookie Jar、`https://` 拒绝不降级、`file://` 本地加载），`crates/aiweb-core/tests/url_http_regressions.rs` 6 项 `url_http` 守卫 | 夹具测试通过（索引 token：`fixture_tests_passed`） |
| P13-02 | 原生 HTML DOM 解析与 CSS 子集层叠 | `crates/aiweb-core/src/html.rs`（DOM 树、实体、属性、void 元素、rawtext、注释与有界深度嵌套、链接与可见大纲，不执行脚本）、`crates/aiweb-core/src/css.rs`（选择器特异性、后代与源顺序、继承、内联覆盖、`display:none`、简写与 at-rule 跳过），`crates/aiweb-core/tests/html_css_regressions.rs` 6 项 `html_css` 守卫 | 夹具测试通过（索引 token：`fixture_tests_passed`） |
| P13-03 | 布局、显示列表、BGRA 软件光栅化与 `BrowserSession` | `crates/aiweb-core/src/layout.rs`（块级流、文本折行、链接框与命中测试、`display:none` 与溢出）、`crates/aiweb-core/src/browser.rs`（显示列表、BGRA 软件光栅化、`BrowserSession` 绑定 `PageRegistry` 代际、`HandoffSession` epoch 与真实 `@N` 快照引用、导航历史/前进后退/重载、加载失败保留旧页、用户接管阻断 Agent 操作、Space 隔离），`crates/aiweb-core/tests/browser_kernel_regressions.rs` 6 项 `browser_kernel` 守卫 | 夹具测试通过（索引 token：`fixture_tests_passed`） |
| P13-04 | `aiweb-ego` 接入 `aiweb-core` 的真 3D 浏览工作区 | `apps/aiweb-ego/Cargo.toml`（标准 `[dependencies]` path 依赖 `aiweb-core = { path = "../../crates/aiweb-core" }`）、`src/workspace.rs`（`BrowserWorkspace` 持有 4 个独立 `BrowserSession`、pins 自动刷新与代际校验、日志上限）、`src/scene3d.rs`（纯软件逐像素 z-buffer 与透视校正 UV 页面像素纹理、卡通黄橙挤出边框与黑描边、S1–S4 3D Space 卡片、Back/Forward/Reload/Home 4 个 3D dock 键、实时 `@N` 角标与可见链接红框/引线/菱形标记、Newton 逆双线性四边形映射与 Pin→Dock→Space→PageUv 点击优先级）、`src/browser_window.rs`（Win32 窗口 `AIWEB_NATIVE_BROWSER_3D_CLASS`、URL 编辑框 Enter 导航、工具栏按钮、Space 列表与大日志列表、GDI `CreateDIBSection`+`TextOutW` 清晰文字与软件 BGRA 回退、`dispatch_scene_click`）、`src/main.rs`（CLI 接线）与后续 3D 视觉打磨提交 `b0311da`；P11 旧夹具模块 `src/contract.rs`、`src/ego.rs`、`src/render3d.rs`、`src/window.rs` 与 `--probe` 契约输出保持不变、继续仅描述 P11 夹具契约，`apps/aiweb-ego/tests/ego_browser_3d_regressions.rs` 6 项 `ego` 守卫 | 夹具测试通过（索引 token：`fixture_tests_passed`） |
| P13-05 | SEC v1.10、红绿门禁 60→72 与多页演示站点 | `docs/design/SEC_Negative_Catalog_v1.10.md`（AIPWE-SEC-CAT-011，4 节 24 场景 / 24 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）、`tests/scripts/validate_sec_catalog_v110.py`（v1.0..v1.9 SHA-256 固定，默认与 `--require-guards` 严格模式现均已可解析全部 24 个落盘守卫）、红绿门禁总数 60→72（`tests/scripts/run_red_green_gate.py` 共新增 12 项：原生内核 #61..#68 与卡通 3D 界面 #69..#72；其中 60→68 为早期中间步骤，随后补入 #69..#72 达到总计 72）、`docs/WBS_Phase13_v1.0.md` / `tests/results/wbs_phase13_index.json` / `tests/scripts/validate_wbs_phase13.py`、`run_all.sh` / `run_all.ps1` 各调用 25 个离线校验器、原生浏览器四页静态演示站点 `tests/fixtures/browser_site/`（`index.html`、`guide.html`、`space-alpha.html`、`network.html`） | 夹具测试通过（索引 token：`fixture_tests_passed`） |
| P13-06 | README、主 WBS、证据与 MANIFEST 交付同步 | `README.md`、`README.zh-CN.md`、`docs/WBS_v1.0.md`（§11.9）、`evidence/execution_2026-12-29_p13_native_browser.md` 与本 WBS/索引的诚实同步（分支 `wp-p13-docs-evidence`）；`MANIFEST.sha256` 中 README 条目由主会话在合并及最终复跑后统一重算校准（本同步分支不直接改动 `MANIFEST.sha256`）；不修改 `LICENSE` 与 `Cargo.toml` 授权字段，不代签 ADR/DEC | 交付同步完成（索引 token：`delivery_synced`） |

**允许状态 token（白名单）**：`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`。状态字段禁止使用 `achieved`、`approved`、`frozen`、`signed`、`production_ready`、`security_approved`、`browser_compatible`、`parity_verified`、`public_internet_enabled`、`headless_browser_implemented`、`chromium_compatible` 等暗示完成、兼容、签署或公网开放的词。

**明确不做**：不开放公网出站；不支持 HTTPS/TLS（`https://` 显式拒绝、绝不明文降级）；不执行 JavaScript、不支持 WebSocket；不把 Cookie 持久化到磁盘；不声称完整 HTML5/CSS3 符合性、Chromium/WebKit/Gecko 兼容或 ego(lite) 功能对等；不提供 OS 沙箱；不进行安全验收；不把进程内状态当作持久化审计证据；不引入第三方 crate；不将 56 项计划测试改为已执行。

## 2. 接口契约

- **默认出站围栏**：`EgressPolicy::LoopbackOnly` 为默认策略，仅放行主机为 `127.0.0.1`、`localhost` 或 `::1` 的 `http://` URL；`file://` 仅读取本地文件；`about:` 仅打开内部页面。`https://` 因纯 std 无 TLS 而显式返回错误，绝不静默降级到 `http://`；`javascript:`、带凭据 URL 与公网地址默认拒绝。
- **HTML/CSS 受限子集**：自研 std-only HTML 词法/DOM 树与 CSS 选择器、层叠、继承、简写解析；支持 `display`、`color`、`background-color`/`background`、`font-size`、`font-weight`、`font-style`、`text-decoration`、`text-align`、`margin`/`padding`（含 longhands）、`border`/`border-width`/`border-color` 与 px 单位 `width` 等属性子集。超出子集的语法做有界跳过，不执行任何脚本。
- **布局/光栅化与 `BrowserSession`**：由 DOM + 计算样式生成布局盒树与显示列表，经 BGRA 软件光栅化输出像素；`BrowserSession` 将导航与点击命中绑定到真实 `PageRegistry` 页面代际、`HandoffSession` 交接 epoch 与 `@N` 快照临时引用，旧代际/旧 epoch 引用显式失效；加载失败保留当前页面；用户接管期间阻断 Agent 操作。
- **aiweb-ego 3D 辅助**：`aiweb-ego` 依赖 `aiweb-core` 驱动每个 Space 的真实 `BrowserSession`，将页面像素纹理贴到 3D 屏幕并绘制卡通 toon/z-buffer 场景、3D `@N` 快照标签与 Space 卡片；窗口射线点击映射回页面坐标命中真实链接。该 3D 辅助是原生受限内核的可视化与操作辅助，**非浏览器兼容、非 ego(lite) 对等**。
- **演示站点与守卫映射事实**：`tests/fixtures/browser_site/` 四页静态 HTML 仅使用内联 `<style>` 与受支持 CSS 属性、无外部网络资源，包含 `guide.html`、`space-alpha.html`、`index.html`、`../browser_site/index.html`、回环 `http://127.0.0.1:8765/index.html`、`about:help` 与相对 `file` 链接。SEC v1.10 登记 24 项 `P13-SEC` 场景对应 4 个测试文件中的 24 个守卫函数（各文件 6 个）：`url_http_regressions.rs`、`html_css_regressions.rs`、`browser_kernel_regressions.rs`（均属 `aiweb-core`）与 `apps/aiweb-ego/tests/ego_browser_3d_regressions.rs`（属 `aiweb-ego`）；`validate_sec_catalog_v110.py` 默认在守卫文件未合并时报告 `PENDING` 并退出 0（现已无 PENDING），`--require-guards` 则严格要求 24 个 `fn` 定义全部存在且无多余同名前缀函数。全部 24 个守卫函数现已落盘并通过 `validate_sec_catalog_v110.py --require-guards` 磁盘解析核验（v1.9 的 24 个既有 P11 守卫同样以 `--require-guards` 通过）；既有 `red_p11_01_no_aiweb_core_dependency` 为保持 SEC v1.9 目录固定函数名不改名，断言内容已诚实更新为 P13 标准 path 依赖存在 + P11 旧夹具模块隔离不变。红绿变异 #69..#72 分别针对 `workspace.rs` pins 代际校验、`scene3d.rs` PageUv 映射、`browser_window.rs` Back dock 动作与 `workspace.rs` `agent_open_url` 交接 epoch 围栏。

## 3. 门槛

| 门槛 | 名称 | 判据 | 当前判定 |
| --- | --- | --- | --- |
| G-P13-1 | 原生 URL/HTTP/file 与 HTML/CSS/布局/光栅化子集夹具可复现 | `url_http_regressions`、`html_css_regressions`、`browser_kernel_regressions` 三套件共 18 项守卫全绿，回环出站围栏与 `https://` 拒绝断言成立 | 未达成（18 项夹具守卫已合并落盘，但无 `verified_execution.json` 与真实沙箱证据，门槛不宣告达成；最终全量测试数字见证据文档） |
| G-P13-2 | aiweb-ego 真 3D 浏览工作区接入与 24 项 SEC 守卫核验 | `ego_browser_3d_regressions` 6 项守卫全绿，24 项 SEC v1.10 守卫全部落盘并通过 `validate_sec_catalog_v110.py --require-guards` | 未达成（6 项 ego 守卫已落盘、24 项 SEC v1.10 守卫 `--require-guards` 磁盘解析通过，但夹具/子集覆盖不等于安全验收或门槛达成） |
| G-P13-3 | 离线校验器、红绿门禁 60→72 与交付文档/MANIFEST 同步 | 离线校验器（含 `validate_wbs_phase13.py`、`validate_sec_catalog_v110.py`）与红绿门禁 60→72 在合并后实测通过，README、主 WBS、证据与 `MANIFEST.sha256` 完成同步 | 未达成（文档同步与相关离线校验已完成；72 项全量红绿复跑、25/25 校验器与 `MANIFEST.sha256` 42/42 最终校准由主会话统一复核，且门槛达成仍需 `verified_execution.json`） |
| G-P13-4 | P13 出关评审（安全验收/沙箱/公网/TLS 均不在本轮） | G-P13-1..3 + 真实 OS 沙箱/安全验收/HTTPS 与持久化证据（如未来立项）+ ADR/DEC 签署 + `verified_execution.json` | 未达成（`verified_execution.json` 缺失，`release_gate.py` 保持 rc=4） |

## 4. 验证

P13-03 脚手架阶段历史离线预检（纯 stdlib Python，不调用 cargo；其中 PENDING 描述为当时并行守卫未合并时的中间状态，现 24 个守卫均已落盘）：

- `python3 tests/scripts/validate_wbs_phase13.py --skip-source-check`（结构预检）与 `python3 tests/scripts/validate_wbs_phase13.py`（含 `url.rs`、`html.rs`、`layout.rs`、`browser.rs`、`apps/aiweb-ego/Cargo.toml` 存在性检查）；
- `python3 tests/scripts/validate_sec_catalog_v110.py`（静态目录、历史 SHA-256 与 `run_all` 同步核验；守卫测试文件未落地前报告 `PENDING` 并退出 0）及 `python3 tests/scripts/validate_sec_catalog_v110.py --require-guards`（未落地时必须非零退出，证明非空断言）；
- 既有 `validate_traceability.py`、`validate_wbs.py`、`validate_wbs_phase11.py`、`validate_sec_catalog_v19.py` 回归全部 rc=0。

最终合并后由主工作区统一复跑 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`、红绿门禁总计 72 项（原生内核 #61..#68 + 卡通 3D 界面 #69..#72；60→68 为中间步骤）、`run_all.sh` / `run_all.ps1`（各 25 个离线校验器）与 `release_gate.py`（预期 **rc=4，BLOCKED**），不以子代理自报替代主工作区复跑；本同步分支未运行全量 cargo test/clippy、红绿门禁或 `release_gate.py`，其精确实测字符串由主会话在 `evidence/execution_2026-12-29_p13_native_browser.md` 的最终验证块统一填入。`tests/results/test_registry.json` 中 `56` 项群组/对抗计划测试保持**未执行**（`未执行`），`verified_execution.json` 保持缺失，公网保持关闭，四道门槛 `G-P13-1`、`G-P13-2`、`G-P13-3`、`G-P13-4` 均不达成（`achieved=false`、`evidence_file=null`）。

## 5. 集成记录

- **基线与分支**：基于 `dev` 脚手架提交 `311174e`（分支 `wp-p13-03-wbs-sec`，独立 worktree `F:/XINGTIAN_wt/p13-03-wbs-sec`）。P12 为评审整改轮，无独立 WBS 文件。原生内核（URL/HTTP/file、HTML/CSS、布局/光栅化/`BrowserSession`）、`aiweb-ego` 接入与红绿门禁扩展由并行工作包实现；本分支不修改 `crates/`、`apps/` 下任何 Rust 源码、不修改 `test_registry.json`、主 `wbs_index.json`、`README*.md`、`docs/WBS_v1.0.md`、`LICENSE`、`Cargo.toml` 或 `MANIFEST.sha256`。
- **历史目录保护**：`docs/design/SEC_Negative_Catalog_v1.0.md` 至 `v1.9.md` 保持原字节不动，v1.10 校验器对十份历史文件做整文件 SHA-256 固定校验。
- **红线复核**：`G-P13-1`..`G-P13-4` 全部 `achieved=false`、`evidence_file=null`；56 项计划测试保持 `未执行`；`verified_execution.json` 缺失，`release_gate.py` 保持 `rc=4`；公网保持关闭；无 HTTPS/TLS、无 JS、无 WebSocket、无 OS 沙箱；非浏览器兼容、非 ego(lite) 功能对等、非安全验收；进程内数据重启即丢失，NOT durable audit evidence；ADR/DEC 未签署，`LICENSE` 与 `Cargo.toml` 授权差异保持待所有者决策。

- **P13 交付集成记录（2026-12-29 追加）**：脚手架 `311174e` 之后，URL/HTTP（`29165f9`，rebase 前分支 `wp-p13-01-url-http`，合并 `7207350`）、HTML/CSS（原 `50ae3e8` / rebase 后 `c7b71bd`，分支 `wp-p13-02-html-css`，合并 `e638273`）、WBS/SEC v1.10/演示站点（分支 `wp-p13-03-wbs-sec`，提交 `adeb6b0`，合并 `f922f03`）、布局+`BrowserSession`（`db3ce56`，合并 `03aef27`）与 `file://` 百分号解码（`2f2235a`）、`aiweb-ego` 3D 工作区（分支 `wp-p13-05-ego-3d`，`3ce952a` + 修正标准 TOML 依赖与守卫断言的 `35ed240`，合并 `c08a412`）、内核红绿 #61..#68（分支 `wp-p13-06-redgreen`，rebase 后 `439aa1c`，合并 `17e98be`）、3D 界面红绿 #69..#72（`6b97c99`）以及 3D 视觉打磨与 Windows 实机冒烟证据（分支 `wp-p13-07-3d-visual-polish`，`b0311da`）均已并入 `dev`（`--no-ff` 合并提交 `fb18a05`）。功能分支保留。交付同步在 worktree `F:/XINGTIAN_wt/p13-08-docs`（分支 `wp-p13-docs-evidence`）执行，仅改文档/索引；索引中 P13-06 `status` 为 `delivery_synced`（`scope` 仍为 `planning_only`），G-P13-1..4 全部保持 `achieved=false`、`evidence_file=null`。
