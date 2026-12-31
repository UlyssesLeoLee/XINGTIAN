# XINGTIAN / AIWEB `v0.14.0` — 全窗口卡通浏览器与代码审核修复版（Pre-Release 预览版）

> **Release 类型**：GitHub **Pre-Release（预览版）**，面向自研原生引擎与 AI 原生浏览器交互的实验性预览交付。**不是生产浏览器，不是安全验收版本。**

## 1. 本版本定位（诚实边界，请先阅读）

`aiweb-ego` 是一个**纯 Rust `std` 自研原生网页内核**（HTML/CSS 子集解析、块/内联布局与软件 BGRA 光栅化）配合**美式漫画全窗口卡通 UI** 的桌面浏览器原型。`v0.14.0` 是在 P14 对抗式审核之后，进一步执行双轴代码审查（Standards / Spec）并完成确认缺陷修复后的预览发布。

- **引擎边界**：自研 HTML/CSS **子集**（无 CSS Grid/Flexbox 规范布局、无完整 WHATWG HTML5 树构造），**不是 Chromium/WebKit/Gecko 兼容**，不声称与 Chrome / ego(lite) 功能对等（“对标 Chrome”仅指基础浏览交互习惯，如多标签、Omnibox、书签、历史、查找、缩放、右键菜单、快捷键）。
- **网络边界（公网默认关闭）**：默认 `EgressPolicy::LoopbackOnly`，仅允许回环 `http://`（`127.0.0.1` / `localhost` / `::1`）、本地 `file://` 和内部 `about:` 页面。**不支持 HTTPS/TLS**：输入 `https://` 会在创建 socket 前拒绝（`https_tls_unsupported_pure_std`），绝不降级明文，并在 Omnibox 显示**红色 HTTPS 提示徽标**（非绿色安全锁）。**不执行 JavaScript**，不支持 WebSocket。
- **存储与沙箱边界**：标签、Cookie、书签、历史、查找与快照仅驻留**进程内存**，进程重启即丢失（**NOT durable audit evidence**）；不提供 OS 沙箱，SEC 目录仅为夹具覆盖映射而非安全验收，`release_gate.py` 保持 `rc=4 (BLOCKED)`。

## 2. 本版本修复了哪些审核发现的问题

本版本基线包含 P14 全窗口卡通渲染与 Chrome 基础交互，并合入三路审核修复分支（正式分支 `wp-p14-rel-core`、`wp-p14-rel-ui`、`wp-p14-rel-gate-docs` 均保留，合并提交 `5e3150a`、`a80f77f`、`5753335`，门禁实测代码 HEAD `a80f77f`）：

1. **跨平台 lint 硬违反（H-S1）**：修复 `browser_window.rs` 顶层 `use super::scene3d::{self, ...}` 仅在 Windows 使用导致 Linux 交叉 `clippy -D warnings` 失败的问题；本次验证包含 `x86_64-unknown-linux-gnu` 目标全工作区 clippy `rc=0`。
2. **红绿门禁脚本完整性（H-S2）**：修复第 #77/#78 项 `fixed` 片段与当前源码失配；门禁脚本改为启动前对全部 98 项做 `preflight_mutations` 预检（失败返回 `rc=2` 且不覆写矩阵），每次运行将隔离 worktree 同步到当前 HEAD，按原始字节 `try/finally` 恢复源码，`note` 由脚本统一生成，确保写出的矩阵是本批次真实测量。
3. **编辑框键盘与滚轮交互（P-c1 / P-c2）**：
   - 焦点在 Omnibox 或查找框原生 `EDIT` 内时，`←`/`→`/`↑`/`↓` 方向键通过 `call_prev_edit` 交还原生编辑控件移动光标/选区，不再被 3D 相机或页面滚动吞掉（也覆盖菜单打开时的方向导航优先级边界）。
   - 焦点在原生 `EDIT` 内时，`Ctrl + 滚轮` 走统一的页面缩放逻辑，缩放徽标实时更新（真机实测 `100% → 125%`）。
4. **历史记录非相邻去重（P-c3）**：工作区历史记录改为全列表移除旧项后插入队首（`A → B → A` 不再残留重复 `A`），保持最新优先并封顶 200 条，`about:history` 同步刷新。
5. **Omnibox `https://` 红色徽标可达（P-a1）**：地址栏 scheme 提示优先反映当前输入文本，键入 `https://...` 时立即显示红色 `HTTPS` 提示徽标，不依赖已加载的旧 URL。
6. **菜单、书签栏与全屏缩放判定（P-c5 / P-c4）**：书签栏开关按钮文案随状态显示 `BAR ON` / `BAR OFF`；全屏时禁用四边原生 resize 命中；SEC 守卫补强固定 `(label, shortcut)` 顺序断言与左下气泡象限断言。
7. **建议类型匹配与代码清理（S2–S4）**：`suggestion_kind` 改为精确 `match`（避免模糊子串误判），VK 常量具名化，建议选中态清理由 `UiState::clear_suggestions()` 收口。
8. **测试与门禁加固（P-c7）**：SEC v1.11 校验器剥离 Rust 注释/字符串后统计守卫函数名与 `fn` 计数，且只统计 `run_all.sh`/`run_all.ps1` 中非注释的 Python 校验器调用行（保持各恰 27 条且顺序一致）；WBS P14 校验器校验退出证据路径存在与 md/JSON `scope/status` 一致。

## 3. 独立实测与质量门摘要（全部为主会话隔离环境实测）

- **测试与静态检查**（隔离 `CARGO_TARGET_DIR`，代码 HEAD `a80f77f`）：
  - `cargo fmt --all -- --check`：`rc=0`
  - `cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings`：`rc=0`
  - `cargo clippy --workspace --all-targets --target x86_64-unknown-linux-gnu --offline -j 2 -- -D warnings`：`rc=0`
  - `cargo test --workspace --all-targets`：`rc=0`，共 **67 个测试目标输出**（65 个非空测试套件 + 2 个 0 用例二进制），合计 **2119 passed / 0 failed / 2 ignored**（较对抗审核后的 2025 净增 94 项，含本次新增回归测试与 SEC 守卫内追加断言）。
  - `bash tests/scripts/run_all.sh`：`rc=0`（含 27 个离线校验器逐一 `rc=0`，SEC `--require-guards` 3/3 `rc=0`）。
- **官方红绿变异门禁**（脚本端到端一次性实跑，非沿用历史记录）：

- 门禁进程最终退出码：`GATE_RC=0`（脚本 `run_red_green_gate.py` 完整跑完未提前 break）。
- `tests/results/red_green_matrix.json` 条目数：**98 / 98**；`all_passed = true`；矩阵文件字节数 **66690**，SHA-256 `cfa85ae11ba05239d526163dd75d94290d8ea63873387a437427eeb1c5c7857c`。
- 逐条复核结果：98/98 `passed=true`、`red=true`、`green=true`；98/98 变异测试 `red_mutant_rc=101` 且 `red_classification="test_failed"`（真实断言失败，非编译失败/超时）；98/98 基线与恢复后测试 `green_baseline_rc=0`、`green_restored_rc=0`。
- 门禁结束时 `F:/XINGTIAN_wt/mutation` 隔离工作树源码经脚本 `try/finally` 恢复（提交或清理临时 worktree 前已核对无残留变异修改）。

- **Windows 真机 GUI 验收（release 二进制 `aiweb-ego.exe`，本地 Python 回环 HTTP 站点）**：4/4 检查通过（`ALL_PASSED=True`，进程正常退出码 `0`）：
  - 地址栏加载回环页面后按两次 `VK_LEFT`，`EM_GETSEL` 从 `(33,33) → (32,32) → (31,31)`（原生 EDIT 光标移动，未误转相机）；
  - 查找框输入 `支持` 后按 Left：`EM_GETSEL` `(2,2) → (1,1)`，再按 Up 文本仍保持 `'支持'`（随后 `EM_GETSEL` 为 `(0,0)`）；
  - Omnibox 保持焦点（`focus_same=True`）发送两次 `Ctrl+WM_MOUSEWHEEL(+120)`，视口像素变化 `diff_px=52211`，截图缩放徽标 `100% → 125%`；
  - Omnibox 输入 `https://127.0.0.1/` 出现红色 `HTTPS` 徽标，底层页面仍为本地 HTTP；
  - 点击卡通标题栏关闭按钮，进程退出码 `0`。
  - 真机证据：`evidence/p14_rel_arrow_caret.png`、`evidence/p14_rel_https_badge.png`、`evidence/p14_rel_ctrl_wheel_zoom.png`、`evidence/p14_rel_gui_verify.log`，详见 `evidence/execution_2026-12-30_p14_release_v0.14.0.md`。

## 4. 发布资产说明（Assets）

- `XINGTIAN-v0.14.0-windows-x86_64-portable.zip`：Windows x86_64 便携运行包，包含：
  - `aiweb-ego.exe`（主桌面卡通浏览器，无需安装，双击或在终端运行）
  - `aiweb-console.exe`（本地回环夹具控制台，用于 AI 调用展示夹具）与 `aiwebctl.exe`（命令行工具）
  - 双语 `README`、本发布说明
  - `browser_site/` 本地演示静态站点（HTML/CSS/图片，无需外网）
- `aiweb-ego.exe`：单独提供的 Windows x86_64 主卡通浏览器可执行程序（与便携包内 `aiweb-ego.exe` 相同；单独下载时建议连同演示站点一起使用便携包）。
- `XINGTIAN-v0.14.0-source.zip`：标签 `v0.14.0` 对应的完整 git 源码归档（`git archive` 生成）。
- `SHA256SUMS.txt`：上述发布资产的 SHA-256 校验清单。

### 如何运行（Windows）

1. **直接体验卡通 GUI**：解压便携包后运行 `aiweb-ego.exe`。启动默认进入内置 `about:home`。
2. **浏览本地演示页面**（推荐，因为公网与 HTTPS 默认关闭）：
   - 方式 A：在地址栏输入 `file:///` 加演示页完整路径（例如 `file:///C:/path/to/browser_site/index.html`）。
   - 方式 B：在解压目录的 `browser_site` 目录起一个本地 HTTP 服务，再在地址栏访问 `http://127.0.0.1:8080/index.html`：
     ```bash
     cd browser_site
     python -m http.server 8080 --bind 127.0.0.1
     ```
   - 提示：界面 `Local Demo` 菜单默认路径是按编译机器的 `CARGO_MANIFEST_DIR` 拼接的，跨机器解压后请用上面的 `file://` 或 `127.0.0.1` 本地服务方式打开附带演示页。
3. **常用快捷键**：`Ctrl+L` 地址栏、`Ctrl+T` 新标签、`Ctrl+W` 关标签、`Ctrl+Tab` 切标签、`Ctrl+D` 收藏、`Ctrl+H` 历史、`Ctrl+F` 页内查找、`Ctrl++`/`Ctrl+-`/`Ctrl+0` 缩放（或焦点在页面/地址栏时 `Ctrl+滚轮`）、`F12` 快照与日志抽屉、`F11` 全屏、`Esc` 分层关闭菜单/面板、`Alt+1..4` 切换 3D Space。

## 5. 治理与合规状态（未放宽）

- 全部 ADR/DEC 仍为 `DRAFT_PENDING_SIGNATURE`（签署栏空白，代理不代签）。
- `LICENSE`（MIT）与 `Cargo.toml`（`MIT OR Apache-2.0`）许可差异保留待权利人法律决策，本版本未改动。
- `tests/results/test_registry.json` 56 项计划测试保持 `未执行`；`verified_execution.json` 不存在；`G-P14-1..4` 等门槛保持 `achieved=false`、`evidence_file=null`；`release_gate.py` 保持 `rc=4 (BLOCKED)`。
- crate 包版本保持 `0.1.0`（与供应链校验器 `EXPECTED_PACKAGES` 及 `SBOM.json` 一致）；`Cargo.lock` 仍仅 5 个工作区包、零第三方 crate。
- 根标签为 `v0.14.0`（指向 `dev` 上的发布提交），`main` 分支按仓库既有约定不移动。
