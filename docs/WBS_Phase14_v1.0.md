---
document_id: AIPWE-WBS-P14-001
title: Phase 14 — 全窗口卡通渲染与 Chrome 风格基础浏览交互
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-30
predecessor: AIPWE-WBS-P13-001 v1.0（docs/WBS_Phase13_v1.0.md，6 个工作包 / 4 道门槛未达成）
---

# Phase 14 — 全窗口卡通渲染与 Chrome 风格基础浏览交互

> **用户需求与演进定位**：用户提出“整体都应该卡通渲染风格，网页浏览基础功能要对标谷歌的浏览器”。P14 在 P13 纯 std 原生网页子集与真 3D 辅助的基础上，将 `aiweb-ego` 桌面窗口整体改为**美式漫画全窗口卡通渲染**（纯软件半色调网点、粗黑描边、偏移投影、黄/橙/青/薄荷绿/粉色调色板、自定义卡通标题栏与标签栏），并以 Chrome 的**基础浏览交互**（多标签、Omnibox、书签栏/星标、历史、页内查找、页面缩放预设、链接悬停状态气泡、右键菜单、键盘快捷键）为对标基准。这里的“对标”严格限定为**基础交互习惯与操作路径的对标**，**不是** Chromium/Chrome 引擎兼容、不是完整 HTML5/CSS3 规范符合、不是与 Chrome 或 ego(lite) 的功能对等（parity）。

> **网络与安全边界（不可违背）**：**公网默认关闭 / 公网保持关闭**（默认 `EgressPolicy::LoopbackOnly`），默认加载器仅允许回环 `http://`（`127.0.0.1`、`localhost`、`::1`）、本地 `file://` 与内部 `about:` 页面。**不支持 HTTPS/TLS**：`https://` 在建立 socket 前即返回 `https_tls_unsupported_pure_std` 显式拒绝，**绝不降级为明文 HTTP**。**不执行 JavaScript**、不支持 WebSocket、Cookie/标签/书签/历史不写入磁盘。标签页、书签、历史、会话、Cookie 与快照仅驻留**进程内存**，**进程重启即丢失（lost on restart）**，**NOT durable audit evidence**。本项目不提供 OS 沙箱，SEC v1.11 仅为夹具覆盖映射而非安全验收。

> **状态语义与治理红线（不可违背）**：`fixture_tests_passed` 只表示对应受限夹具/回归测试在本地可复现通过；`delivery_synced` 只表示文档与索引完成同步；`planning_only` 与 `in_progress` 均不表示出关或验收。所有状态 token（`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`）均**非安全验收、非浏览器兼容、非门槛达成声明**。`tests/results/test_registry.json` 中 **56 项群组/对抗计划测试保持 `未执行`**；`tests/results/verified_execution.json` 保持缺失（不创建）；`release_gate.py` 保持 **rc=4（BLOCKED）**；本阶段门槛 `G-P14-1`..`G-P14-4` **全部未达成**（`achieved=false`、`evidence_file=null`）。所有 ADR/DEC 保持 `DRAFT_PENDING_SIGNATURE` 且签名行空白；`LICENSE`（MIT 文本）与 `Cargo.toml`（`MIT OR Apache-2.0`）不一致留待所有者决策。

## 1. 工作包（5 个）

| 编号 | 名称 | 主要交付物与真实文件 | scope / status | 父工作包引用与决策 | 退出证据（夹具级） |
| --- | --- | --- | --- | --- | --- |
| P14-01 | 内核基础浏览原语 | `crates/aiweb-core/src/browser.rs`（`can_go_back`/`can_go_forward`、17 档 `ZOOM_STEPS` 0.25–5.0 缩放与 `compute_scaled_layout` 的 `layout_document(vw/z)` 后按 `z` 缩放、`link_at` 仅链接且最小面积命中、`find_in_page` 大小写/Unicode 安全非重叠查找上限 500、32 项生成页缓存支持 `about:` 页面前进/后退）、`crates/aiweb-core/tests/chrome_basics_regressions.rs` | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.01`/`WP-4.04`/`WP-4.05`；决策：`DEC-03`/`DD-018`/`DD-034` | 内核回归测试命令与 SEC v1.11 第 2.1 节 6 项映射守卫；最终全量数字由主会话实测回填 |
| P14-02 | 纯软件卡通全窗口渲染器与命中测试 | `apps/aiweb-ego/src/toon_chrome.rs`（纯软件 BGRA 绘制：半色调网点、粗黑轮廓、偏移投影、黄/橙/青/薄荷绿/粉调色板、自定义标题栏与最小/最大/关闭按钮、标签条含关闭 `×`/`+` 与 S1–S4 Space chips、工具栏禁用态、Omnibox 外框含 scheme 徽标/星标/缩放百分比/Go/菜单、书签胶囊、查找栏、主菜单/右键漫画卡片、右侧 Snapshot @N & Log 抽屉、左下悬停链接 URL 气泡、Toast、深色/黄色状态栏与诚实横幅；热区优先级与禁用项不可点）、`apps/aiweb-ego/tests/toon_chrome_regressions.rs` | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-4.05`/`WP-8.01`/`WP-3.02`；决策：`DEC-10`/`DD-014` | 渲染器回归测试命令与 SEC v1.11 第 2.3 节 6 项映射守卫 |
| P14-03 | Chrome 风格工作区模型 | `apps/aiweb-ego/src/workspace.rs`（每 Space 独立标签列表、活跃会话镜像到 `sessions[s]`、非活跃标签会话停放于 `HashMap` 并保留全部旧 `BrowserWorkspace` 公开 API；书签上限 100 去重、历史上限 200 最新优先去重、`about:history`/`about:bookmarks`/`about:remove-bookmark/<i>`/`about:clear-history` 生成页、Omnibox URL/本地路径/`localhost`/`127.0.0.1` 简写/本地搜索分类与建议、查找环绕与纹理矩形映射、缩放代理）、`crates/aiweb-core/src/browser.rs` 生成页缓存配合、`apps/aiweb-ego/tests/chrome_workspace_regressions.rs` | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.05`/`WP-4.05`/`WP-8.01`；决策：`DEC-10`/`DD-014`/`DEC-03` | 工作区回归测试命令与 SEC v1.11 第 2.2 节 6 项映射守卫 |
| P14-04 | 统一卡通 Win32 窗口与快捷键/分发 | `apps/aiweb-ego/src/browser_window.rs`（自绘标题栏、HTCAPTION 拖动与双击最大化、非最大化时 6px 原生缩放边框；无灰色原生 BUTTON/LISTBOX/STATIC 子控件，仅保留地址栏与查找框 2 个无边框奶油色 `EDIT` 子窗口用于原生 IME/文本输入；单帧离屏 `CreateDIBSection` BGRA + GDI `ExtTextOutW` 裁剪文字，`PrintWindow` 可捕获完整界面；Chrome 风格快捷键、菜单禁用守卫、右键分发与剪贴板复制 URL、P13 3D 点击/@N/S1–S4/4 dock 键/Hand off/Take over/Release/F12/F11/Esc 分层关闭保留）、`apps/aiweb-ego/src/win32.rs`（仅新增 FFI 声明）、`apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs` | `fixture_only` / `fixture_tests_passed` | 父 WP：`WP-3.02`/`WP-4.05`/`WP-8.01`；决策：`DEC-10`/`DD-014` | 窗口分发回归测试命令与 SEC v1.11 第 2.4 节 6 项映射守卫 |
| P14-05 | 文档、SEC v1.11、红绿门禁扩展与交付同步 | `docs/WBS_Phase14_v1.0.md`、本索引 `tests/results/wbs_phase14_index.json`、`tests/scripts/validate_wbs_phase14.py`、`docs/design/SEC_Negative_Catalog_v1.11.md`（`AIPWE-SEC-CAT-012`）、`tests/scripts/validate_sec_catalog_v111.py`、`tests/scripts/run_all.sh` 与 `run_all.ps1` 各注册 **27** 个离线校验器、主 WBS §11.10、双语 README、`evidence/execution_2026-12-30_p14_toon_chrome_browser.md`；红绿计划初交付由 72 扩至 82（#73..#82），后续门禁校准与对抗扩充至当前计划 **98** 项（#83..#98） | `planning_only` / `delivery_synced` | 父 WP：`WP-1.01`/`WP-7.01`/`WP-7.06`；决策：`DEC-12`/`DEC-03` | 27/27 离线校验器逐一退出码、SEC `--require-guards`、`release_gate.py` 预期 rc=4；实机截图与主会话复跑摘要见证据文档 |

**允许状态 token（白名单）**：`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`。所有状态均为非声明性阶段进度标签：即使 `fixture_tests_passed` 或合并后的 `delivery_synced` 也不代表安全验收、Chrome/Chromium 兼容、公网开放、HTTPS 支持或门槛达成。

**明确不做**：不开放公网出站；不支持 HTTPS/TLS（`https://` 在建 socket 前拒绝且绝不降级明文）；不执行 JavaScript、不支持 WebSocket；不将 Cookie、标签、书签、历史写入磁盘（重启即丢失，NOT durable audit evidence）；不声称 Chromium/WebKit/Gecko/Chrome 兼容、完整 HTML5/CSS3 符合或与 Chrome / ego(lite) 功能对等；不提供 OS 沙箱；不进行安全验收；不引入第三方 crate（`Cargo.lock` 仍仅 5 个工作区包）；不修改 `LICENSE` 或 `Cargo.toml` license 字段、不代签 ADR/DEC、本分支不改动 `MANIFEST.sha256`（由主会话合并后统一校准）与任何 SEC v1.0..v1.10 历史目录。

## 2. 接口与交互契约

- **默认出站围栏**：`EgressPolicy::LoopbackOnly` 为默认策略，仅放行回环 `http://`（`127.0.0.1`、`localhost`、`::1`）、本地 `file://` 与内部 `about:`；`https://` 以 `https_tls_unsupported_pure_std` 在 socket 前拒绝，绝不降级到 `http://`；Omnibox 的裸域名/查询输入不会绕过该围栏（本地搜索在进程内生成 `about:search?q=...` 页面并显示诚实的 LoopbackOnly 提示）。
- **窗口与子控件契约**：顶层窗口类为 `AIWEB_P14_TOON_BROWSER_CLASS`（标题与界面内容为卡通浏览窗口）；除 2 个无边框 `EDIT`（Omnibox 与查找框）外不存在灰色原生 BUTTON/LISTBOX/STATIC 子窗口；全部按钮、标签、菜单、气泡、抽屉与状态栏由 `toon_chrome` 软件绘制到同一 BGRA 缓冲并经单张离屏 DIB 呈现，`WM_NCHITTEST` 对命中热区返回 `HTCLIENT`、对标题拖拽空白区返回 `HTCAPTION`、对非最大化四边 6px 区域返回原生缩放命中码。
- **Chrome 基础交互对标（非引擎对标）**：每 Space 多标签（`Ctrl+T`、`Ctrl+W`、`Ctrl+Tab`/`Ctrl+Shift+Tab`、`Ctrl+1..9`、中键关标签、`Alt+1..4` 或 S1–S4 chips 切 Space）；Omnibox（`Ctrl+L` 聚焦并弹出建议，Up/Down/Enter/Esc 操作）；书签（`Ctrl+D` 星标切换、`Ctrl+Shift+B` 或 `Ctrl+B` 切换书签栏、`Ctrl+Shift+O` 打开 `about:bookmarks`）；历史（`Ctrl+H` 新标签打开 `about:history`）；页内查找（`Ctrl+F` 实时高亮、`Enter`/`Shift+Enter`/`F3`/`Shift+F3` 环绕、`i/N` 计数）；缩放（`Ctrl++`/`Ctrl+-`/`Ctrl+0` 与 Ctrl+滚轮走 17 档预设 25%–500%，跨导航保持）；链接悬停左下角 URL 气泡、中键或 Ctrl+点击后台开标签、链接/书签/页面右键漫画菜单与 `≡` 主菜单（含禁用项守卫）。
- **P13 能力保留**：3D 视口链接点击、实时 `@N` 角标、S1–S4 3D Space 卡片、4 个 3D dock 键、主菜单内 Hand off / Take over / Release 人机交接、Snapshot & Log 抽屉（工具栏或 `F12`）、`F11` 全屏与 `Esc` 分层关闭继续可用。

## 3. SEC v1.11 守卫映射与门槛

SEC v1.11（`docs/design/SEC_Negative_Catalog_v1.11.md`，`AIPWE-SEC-CAT-012` v1.11.0）状态固定为 **`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`**，按 4 个测试文件 × 6 场景共登记 24 个守卫函数（`chrome_basics_regressions.rs`、`chrome_workspace_regressions.rs`、`toon_chrome_regressions.rs`、`toon_window_dispatch_regressions.rs` 各 6 个），对 v1.0..v1.10 十一份历史目录做整文件 SHA-256 固定。该目录只是 `fixture-only` 覆盖映射，**不是安全验收、非浏览器兼容、非 Chrome/ego(lite) 对等、非 OS 沙箱证明**。

| 门槛 | 名称 | 判据摘要 | 当前判定 |
| --- | --- | --- | --- |
| G-P14-1 | 内核基础浏览原语与全窗口卡通渲染器夹具可复现 | `chrome_basics_regressions` 与 `toon_chrome_regressions` 测试通过，缩放/查找/链接命中与卡通热区优先级断言成立 | 未达成（`achieved=false`、`evidence_file=null`；夹具测试通过不等于门槛达成） |
| G-P14-2 | 分 Space Chrome 风格工作区与统一卡通 Win32 窗口集成及 SEC v1.11 守卫映射核验 | `chrome_workspace_regressions` 与 `toon_window_dispatch_regressions` 通过，SEC v1.11 24 守卫磁盘解析与 `--require-guards` 通过 | 未达成（24 守卫映射为 fixture-only，不构成安全验收） |
| G-P14-3 | 离线校验器（27 项）、红绿门禁（计划 98 项）与交付文档/MANIFEST 同步 | 计划 98 项（初交付计划 82 项，门禁校准与对抗扩充后为 98 项）；`run_all.sh` / `run_all.ps1` 各 27 个离线校验器、98 项红绿门禁由主会话在合并全部发布前修复后完整实测复跑并重新生成矩阵（见第 4 节与证据文档），README/WBS/证据与 `MANIFEST.sha256` 完成同步 | 未达成（夹具测试与 27 项离线校验器已复跑通过；当前 98 项红绿门禁由主会话合并后完整实测复跑，此前 82/82 矩阵属历史阶段结果；因缺真实 OS 沙箱证据与 `verified_execution.json` 仍保持未达成，`achieved=false`、`evidence_file=null`） |
| G-P14-4 | P14 出关评审（Chrome 引擎兼容/安全验收/沙箱/公网/TLS 均不在本轮） | G-P14-1..3 加真实 OS 沙箱/安全验收/HTTPS 与持久化证据（未来另行立项）、ADR/DEC 签署与 `verified_execution.json` | 未达成（`verified_execution.json` 缺失，`release_gate.py` 保持 `rc=4` BLOCKED） |

## 4. 验证与实测口径

本文档与 SEC v1.11 同步分支（worktree `F:/XINGTIAN_wt/p14-05-docs`，分支 `wp-p14-05-docs-governance`，基于 `056bc13`）仅运行纯 stdlib 只读 Python 离线校验器，不运行重型 `cargo test`/`clippy` 或变异实跑（初交付 82 项、当前计划 98 项，均避免与主会话并发的重型门禁争抢机器）。已执行/待执行的验证项：

- `python3 tests/scripts/validate_wbs_phase14.py`（默认检查源文件存在；`--skip-source-check` 供预合并结构检查）；
- `python3 tests/scripts/validate_sec_catalog_v111.py` 与 `python3 tests/scripts/validate_sec_catalog_v111.py --require-guards`（24 守卫在默认与严格模式下均全部在磁盘核验）；
- 既有 `validate_sec_catalog_v19.py --require-guards` 与 `validate_sec_catalog_v110.py --require-guards` 均须 rc=0；
- `run_all.sh` 中列出的全部 **27** 个离线校验器逐一执行必须全部 `rc=0`，且 `run_all.ps1` 含相同顺序的 27 行；
- `python3 tests/scripts/release_gate.py` 预期退出码 **rc=4（BLOCKED）**；确认 `tests/results/verified_execution.json` 不存在、`test_registry.json` 的 56 项测试全部为 `未执行`；
- 全工作区测试套件/passed 数、Windows 实机 GUI 冒烟与截图（`evidence/p14_toon_full_home.png`、`evidence/p14_toon_omnibox_tabs.png`、`evidence/p14_toon_find_bookmark.png`、`evidence/p14_toon_menu_history.png`）已由主会话在合并后独立实测并写入 `evidence/execution_2026-12-30_p14_toon_chrome_browser.md`、主 WBS §11.10 与双语 README（无占位符残留）；红绿门禁初交付阶段曾实测 82/82，后续对抗扩充后**当前计划为 98 项**（其中 #77/#78 定位片段已按发布前源码校准并加入写前全量预检），最终 98 项完整矩阵由主会话在合并全部发布前修复后统一全量实跑重新生成。

## 5. 集成与分支历史（截至本分支起点）

- Wave 1 脚手架与实现：`8ad0b2d`（`toon_chrome` 接口脚手架）、`23c5468`（`BrowserWorkspace` Chrome 契约桩）；分支 `wp-p14-01-kernel-basics`（`f9290ed`，Wave 1 合并 `e766447`）与分支 `wp-p14-02-toon-chrome`（原提交 `297f140` / rebase 后 `5cadb1c`，合并 `9f070d3`）。
- Wave 2 工作区与窗口集成：`23c5468` 之后，分支 `wp-p14-03-workspace-chrome`（`30f6806`，Wave 2 合并 `8656b73`）与分支 `wp-p14-04-window-integration`（原提交 `aec5594` / rebase 后 `b41ac34`，合并 `ba86b08`）并入 `dev`。
- 门禁扩展与文档同步：提交 `056bc13` 规范化源码守卫换行（CRLF→LF 比较）并将红绿门禁计划从 72 扩展至 **82**（新增 #73..#82）。文档与治理交付位于分支 `wp-p14-05-docs-governance`（worktree `F:/XINGTIAN_wt/p14-05-docs`），本分支不合并/rebase `dev`、不修改任何 `*.rs` 源码、`Cargo.lock`、`MANIFEST.sha256`、`red_green_matrix.json` 或 SEC v1.0..v1.10 历史目录，提交哈希与最终合并结果由主会话记录。
