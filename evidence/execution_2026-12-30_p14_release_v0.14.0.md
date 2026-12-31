---
document_id: AIPWE-EVIDENCE-P14-RELEASE-v0.14.0
title: P14 双轴代码审核修复与 v0.14.0 预览版发布验证证据
version: 1.0.0
date: 2026-12-30
status: fixture_evidence_only_not_acceptance
---

# P14 双轴代码审核修复与 v0.14.0 发布验证证据

> **证据性质声明**：本文记录的是本地与 Windows 真机上的测试、静态检查、红绿变异门禁和交互冒烟结果，全部属于夹具级/功能级工程验证，**不是** Chromium/WebKit 兼容验收、**不是**安全验收、**不是** OS 沙箱证明。`release_gate.py` 保持 `rc=4 (BLOCKED)`，`G-P14-1..4` 保持 `achieved=false` / `evidence_file=null`，`test_registry.json` 56 项保持 `未执行`，`verified_execution.json` 保持不存在。

## 1. 审核发现到修复的闭环映射

审核范围：固定基点 `0e623d1` 到对抗审核交付提交 `761a882` 的 P14 全量变更（Standards 与 Spec 两轴独立并行子代理，分栏报告，不跨轴合并）。修复分三路在独立 worktree + 独立 target 完成，显式校验 rebase 退出码后 `--no-ff` 合入 `dev` 并保留正式分支：

| 审核项 | 确认事实与修复落点 | 验证方式 | 正式分支 / 合并提交 |
| --- | --- | --- | --- |
| H-S1（Standards 硬违反） | `apps/aiweb-ego/src/browser_window.rs` 顶层 `scene3d::{self,...}` 的 `self` 仅 Windows 用，Linux `clippy -D warnings` rc=101。已去掉顶层 `self` 并在 `mod platform` 内 `use super::super::scene3d;` | 全工作区 Windows clippy + `--target x86_64-unknown-linux-gnu` clippy 均 `rc=0` | `wp-p14-rel-ui` / 合并 `a80f77f`（分支提交 `9b3b51f` → rebase 后 `b4ccf85`） |
| H-S2（Standards 硬违反） | `tests/scripts/run_red_green_gate.py` #77 `fixed` 写成 `b.url == url`（实际为 `b.url == canonical`）、#78 含已删除的 `self.last_search_query`；原脚本中途 `break` 仍覆写矩阵。已修片段，并新增 `preflight_mutations`（失败返回 2 不写矩阵）、`sync_isolated_worktree`（同步当前 HEAD）、原始字节 `try/finally` 恢复、脚本自生成 `note` | 预检 98/98 `count==1`；本次脚本端到端完整实跑 98 项（见 §3） | `wp-p14-rel-gate-docs` / 合并 `5753335`（`203b917`） |
| P-c1 / P-c2（Spec 错实现） | 原生 `EDIT` 焦点下方向键被相机/滚动吞掉；`EDIT` 焦点下 Ctrl+滚轮未缩放页面。新增纯函数 `arrow_key_returns_to_edit` 交还 `call_prev_edit`，共用 `handle_mousewheel` 并在 `edit_proc` 处理 Ctrl 滚轮 | 新增回归测试 + 真机 `EM_GETSEL` 与视口像素差实测（见 §4） | `wp-p14-rel-ui` / `a80f77f` |
| P-c3（Spec 错实现） | `record_history_visit` 仅去相邻重复导致 `A→B→A` 重复。改为全列表 `position` 移除旧项再 `insert(0)` 并 `truncate(200)`，`about:history` 刷新 | 新增 `p14_release_core_regressions.rs` 测试 + 子代理 2 项变异红绿 + SEC 守卫内断言 | `wp-p14-rel-core` / `5e3150a`（`31cf548` → rebase 后 `d04e683`） |
| P-a1（Spec 错实现） | Omnibox 输入 `https://` 时 scheme 提示仍看旧加载 URL，HTTPS 红徽标不可达。`scheme_hint_for` 支持当前输入 `Https` 映射，`toon_chrome` 显示红色 `HTTPS` 徽标 | `p14_release_ui_regressions.rs` 测试 + 真机截图 `evidence/p14_rel_https_badge.png` | `wp-p14-rel-ui` / `a80f77f` |
| P-a2 / P-c6（文档与口径） | 文档/README 中“当前 82”与已扩到 98 的门禁口径不一致；证据文档个别类名/函数名/机制表述过时。已将当前口径同步为 98，修正证据表述与对抗审核文档中“原 82 项 fixed 未被删改”的不实说法 | `validate_wbs_phase14.py` 与 27 个离线校验器 `rc=0` | `wp-p14-rel-gate-docs` / `5753335` |
| P-c4 / P-c5 / S2–S4 | 书签栏按钮 `BAR ON`/`BAR OFF` 文案随状态；全屏 `WM_NCHITTEST` 传 `UI_STATE.fullscreen` 禁用边缘 resize；SEC 守卫追加菜单 `(label, shortcut)` 顺序、左下气泡断言；`suggestion_kind` 精确 `match`、VK hex/`EN_CHANGE_MSG` 具名常量、`UiState::clear_suggestions()` 收口 | SEC v1.11 守卫函数名/数量校验通过（每函数计数恰 1）；UI 回归测试 + 5 项子代理变异红绿 | `wp-p14-rel-ui` / `a80f77f` |
| P-c7（校验器抗绕过） | `validate_sec_catalog_v111.py` 新增 `strip_rust_comments_and_strings`（处理嵌套块注释、raw 串、转义字符且不误吞 lifetime），只统计非注释 Python 执行行并断言 sh/ps1 各 27 条顺序一致；`validate_wbs_phase14.py` 校验 `exit_evidence` 文件存在与 md `` `<scope>` / `<status>` `` 匹配 | 27 个离线校验器全量 `rc=0` | `wp-p14-rel-gate-docs` / `5753335` |

**有意不做或保留项（如实说明）**：1300 行 `render_toon_chrome` 大函数拆分（S1）属于发布前高风险结构重排，本版本有意不做；`esc_layer_for_focus` 因门禁 #95 锁定签名保留；S5 假命令分隔符未大改；子代理变异记录文件 `F:/XINGTIAN_wt/rel_core_mutants.json`、`F:/XINGTIAN_wt/rel_ui_mutants.json` 存于仓库外工作目录（核心 2 项、UI 5 项均为真实断言失败 `rc=101` 后恢复 `rc=0`）。

**合并后代码级核对**：相对 `761a882` 到 `a80f77f` 的合并，`Cargo.lock`、`Cargo.toml`、`LICENSE` 均零改动；合并后 3 个子 worktree（`rel-core`、`rel-ui`、`rel-gate-docs`）均已用 `git worktree remove` 干净移除，`wp-p14-rel-*` 正式分支保留。

## 2. 代码树一致性与独立质量门实测（HEAD `a80f77f389bca6ad0b6027861e0e7f307afd4127`）

所有 Rust 源码与测试修复合入 `dev` 后的代码提交为 **`a80f77f389bca6ad0b6027861e0e7f307afd4127`**。本发布文档、README、证据、门禁结果矩阵与 `MANIFEST.sha256` 的追加提交**不包含任何 `crates/`、`apps/`、`Cargo.toml`、`Cargo.lock` 变更**（发布前用 `git diff a80f77f..HEAD -- crates apps Cargo.toml Cargo.lock` 复核输出为空），因此下述质量门与门禁结果精确对应发布标签的 Rust 代码状态。

隔离构建目录：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/rel-v0140-verify`（日志存于仓库外 `F:/XINGTIAN_wt/rel_v0140_verify/`）。

| 检查项 | 实测结果 |
| --- | --- |
| `cargo fmt --all -- --check` | `rc=0` |
| `cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings` | `rc=0` |
| `cargo test --workspace --all-targets` | `rc=0`；67 个 `test result:` 行（65 个非空套件 + 2 个 0 用例二进制），**2119 passed / 0 failed / 2 ignored** |
| `cargo clippy --workspace --all-targets --target x86_64-unknown-linux-gnu --offline -j 2 -- -D warnings` | `rc=0`（证明 H-S1 跨平台问题已消除） |
| `bash tests/scripts/run_all.sh` | `rc=0`（27/27 离线校验器 `rc=0`，SEC `--require-guards` 3/3 `rc=0`） |
| `cargo build --release -p aiweb-ego` / `--probe` / `--help` | `rc=0`（probe 1167 字节、help 699 字节） |
| `python tests/scripts/release_gate.py` | **`rc=4`（BLOCKED，符合治理预期）** |

测试数演进：P14 初交付 → 对抗审核后 `2025` → 本次发布修复后 **`2119`（净增 94）**。

## 3. 官方 98 项红绿变异门禁端到端全新实测

本次门禁直接在合并了全部修复后的 `dev` 代码（`a80f77f`）上由主会话运行官方脚本 `tests/scripts/run_red_green_gate.py`，启动参数注入 `CARGO_BUILD_JOBS=2 CARGO_NET_OFFLINE=true`（脚本内部 `CARGO_TARGET_DIR` 为 `F:/XINGTIAN/.mutation_target`，隔离 worktree 为 `F:/XINGTIAN_wt/mutation`）。新版脚本在开始前完成 98/98 `fixed` 片段唯一性预检，因此本次 `tests/results/red_green_matrix.json` **全部为本次运行新写入的记录**，不沿用此前 82/98 混合历史记录。

- 门禁进程最终退出码：`GATE_RC=0`（脚本 `run_red_green_gate.py` 完整跑完未提前 break）。
- `tests/results/red_green_matrix.json` 条目数：**98 / 98**；`all_passed = true`；矩阵文件字节数 **66690**，SHA-256 `cfa85ae11ba05239d526163dd75d94290d8ea63873387a437427eeb1c5c7857c`。
- 逐条复核结果：98/98 `passed=true`、`red=true`、`green=true`；98/98 变异测试 `red_mutant_rc=101` 且 `red_classification="test_failed"`（真实断言失败，非编译失败/超时）；98/98 基线与恢复后测试 `green_baseline_rc=0`、`green_restored_rc=0`。
- 门禁结束时 `F:/XINGTIAN_wt/mutation` 隔离工作树源码经脚本 `try/finally` 恢复（提交或清理临时 worktree 前已核对无残留变异修改）。

## 4. Windows 真机 GUI 验收（release 二进制，4/4 通过）

- 被测程序：`F:/XINGTIAN_wt/targets/rel-v0140-verify/release/aiweb-ego.exe`（release profile 构建自 `a80f77f`）。
- 本地站点：Python `http.server` 绑定 `127.0.0.1` 随机端口（本次 `54695`）服务 `tests/fixtures/browser_site`（测试结束后服务进程正常终止，未遗留监听）。
- 首轮脚本因漏 `import sys` 报 `NameError`（记为脚本自身错误 `GUI_RC=1`），修正脚本后直接对已构建 release 二进制重跑，得到 `GUI_RERUN_RC=0`、`ALL_PASSED=True`。
- 脚本 `F:/XINGTIAN_wt/release_gui_verify.py`（仓库外），输出 JSON `F:/XINGTIAN_wt/rel_v0140_verify/release_gui_result.json`，归档日志 `evidence/p14_rel_gui_verify.log`。

关键实测读数（来自 `p14_rel_gui_verify.log` 原文）：
- `initial_client=1440x920`，关窗前 `final_client=1440x920`。
- Omnibox 加载 `http://127.0.0.1:54695/index.html` 后 `EM_SETSEL` 再两次 `VK_LEFT`：`omnibox_left_caret: before=(33, 33) after1=(32, 32) after2=(31, 31) len=33`。
- 查找框（`Ctrl+F` 后焦点确认在查找 EDIT）：`find_caret: text='支持' before=(2, 2) after_left=(1, 1) after_up_sel=(0, 0)`（Up 后文本仍为 `'支持'`，光标/选区位置按原生 EDIT 行为变为 `(0,0)`）。
- Omnibox 输入 `https://127.0.0.1/`：显示红色 `HTTPS` 徽标（非绿锁），底层已加载 URL 保持本地 HTTP。
- Omnibox 内 Ctrl+滚轮：`ctrl_wheel_in_omnibox: focus_same=True diff_px=52211`（键盘焦点保持在 Omnibox，视口内容缩放变化，徽标由 100% 变 125%）。
- 标题栏关闭：`close_exit_rc=0`，无残留 `aiweb-ego` 进程。

真机截图与日志 SHA-256：

| 文件 | 字节数 | SHA-256 |
| --- | --- | --- |
| `evidence/p14_rel_arrow_caret.png` | 43431 | `bad966065bd3e4000762652ac86e150b3efd3606acda8e54ed00d1605eb82810` |
| `evidence/p14_rel_https_badge.png` | 44119 | `b3030cf1289e4191c5bb2b44646b47f21fc07be52663f3df9427fdb46930fa32` |
| `evidence/p14_rel_ctrl_wheel_zoom.png` | 43385 | `39d4a9436f8f4ea9362234edbf14ca422f2b92994de639847e490e48b3e39fa9` |
| `evidence/p14_rel_gui_verify.log` | 1912 | `b8f621cc7daa4361e0b90b1a99972c6e13d18c3290f96141c2817b945377dad3` |

三张截图均经图像查看器目检确认画面内容符合断言描述（方向键测试时查找栏显示 `支持` 且页面未误转视角；HTTPS 红色徽标清晰；缩放徽标为 `125%`）。

## 5. 发布文档落地后的复跑与 MANIFEST 校准

发布文档、README、主 WBS §11.12 与全新 98 项矩阵写入后，主会话在待提交工作树再次独立复跑：

- `run_all.sh` 注册的 27 个离线校验器逐一以 `python3 tests/scripts/validate_*.py` 执行：**27/27 返回 `rc=0`**（列表与顺序核对仍为各 27 条，未因本发布或 P15 新增校验器而变动）。
- 显式加 `--require-guards` 严格模式复跑 4 个支持该参数的 SEC 校验器（v1.8、v1.9、v1.10、v1.11）：**4/4 返回 `rc=0`**。
- `python3 tests/scripts/release_gate.py` 实测 **`rc=4`**（预期 `rc=4` BLOCKED，失败关闭保持有效）。
- 机器可读复跑记录存于仓库外 `F:/XINGTIAN_wt/rel_v0140_verify/postdoc_checks.json`。

- `MANIFEST.sha256` 保持原有 42 条路径与顺序不变，按项目既定口径基于 `git show HEAD:<path>` 规范 git blob 字节计算 SHA-256（避免 `core.autocrlf=true` 下行尾漂移；顺带修正此前遗留的 2 条 README 清单漂移），最终 HEAD 逐条核对 **42/42 一致**。
- 提交策略：先提交全部交付文档、证据、GUI 截图（3 张 PNG 常规 `git add`，`.log` 使用 `git add -f`）与全新 `red_green_matrix.json`；再单独提交按上一提交 blob 重算的 `MANIFEST.sha256`；随后打 annotated tag `v0.14.0` 并推送 `origin dev` 与 `refs/tags/v0.14.0`，用 `gh release create v0.14.0 --prerelease` 发布。`main` 分支不移动。
