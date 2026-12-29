---
document_id: AIPWE-WBS-P10-001
title: Phase 10 — 有头 GUI 模式（与无头内核分离）
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-28
predecessor: AIPWE-WBS-P9-001 v1.0（docs/WBS_Phase9_v1.0.md，6 个工作包 / 4 道门槛未达成）
---

# Phase 10 — 有头 GUI 模式（与无头内核分离）

> **定位**：P1..P9 交付了无头夹具内核与本地回环控制台/CLI，但缺少与无头内核进程级分离的桌面有头入口。本阶段新增**独立二进制** `apps/aiweb-headed` / `aiweb-headed`：纯 Rust std 实现，不依赖 `aiweb-core`，不监听网络，不共享进程与会话状态；与无头夹具控制台 `aiweb-console`、无头 CLI `aiwebctl` **分离启动**，便于桌面演示/窗口夹具场景与无头批量场景各自独立使用。`aiweb-headed` 仅展示进程内夹具视图模型与 Win32 桌面窗口外壳，同时交付 SEC 负例目录 v1.8（3 节 24 场景 / 24 守卫）与红绿门禁 43→49 的编排与实测基线（本工作包已实测 49/49，`all_passed=true`）。

> **状态语义（不可违背）**：“完成”仅表示交付物存在且可复现执行，**不等于**浏览器兼容、无头浏览器实现、DOM/JS/布局/渲染、OS 沙箱可用、安全验收、协议一致、持久化审计或 ADR/DEC 签署。`tests/results/verified_execution.json` 不存在期间，`release_gate.py` 保持 rc=4（BLOCKED），本阶段门槛 G-P10-1..4 全部未达成，56 项群组计划测试逐项保持“未执行”。

> **边界声明**：本阶段不实现真实 DOM/JS/布局/渲染；不启动不可信网页；不做网络出站或监听；不落盘审计日志；不引入第三方 crate；不修改 `LICENSE` / `Cargo.toml` 授权声明；不代签任何 ADR/DEC/LICENSE。窗口与视图模型状态仅驻留进程内存，进程重启即丢失，**不是**持久化审计证据。本阶段不新增 FR/NFR 覆盖声明，仅作 `reference tooling only`。

## 1. 工作包

| 编号 | 名称 | 交付物 | 状态 |
| --- | --- | --- | --- |
| P10-01 | 核心契约与 CLI 分离 | 新增独立二进制 crate `apps/aiweb-headed/Cargo.toml`（纯 std，无 `aiweb-core` 依赖）与 `apps/aiweb-headed/src/main.rs`（`--mode headed` 默认、拒绝 `--mode headless` 与未知模式、白名单场景校验、非 Windows 失败关闭、有界输出与非内核 banner、与 `aiweb-console`/`aiwebctl` 分离启动），`apps/aiweb-headed/tests/headed_contract_regressions.rs`（`red_p10_01_*` 契约/CLI/边界红测） | 计划中（索引 token：`planned`） |
| P10-02 | 夹具视图模型 | `apps/aiweb-headed/src/view_model.rs`（进程内只读夹具场景/视图模型、确定性渲染文本、有界日志缓冲、不共享 `aiweb-console` 会话与轨迹状态、非持久化声明）、`apps/aiweb-headed/tests/headed_contract_regressions.rs`（`red_p10_02_*` 视图模型红测） | 计划中（索引 token：`planned`） |
| P10-03 | Win32 桌面窗口 | `apps/aiweb-headed/src/window.rs`（仅 Windows 下 `CreateWindowExW` 消息循环外壳、静态文本/按钮控件、`WM_CLOSE` 退出、非 Windows 编译/运行失败关闭；不加载网页、不发起网络、不执行 DOM/JS、不写盘）、`apps/aiweb-headed/tests/headed_window_regressions.rs`（`red_p10_02_*` 窗口边界红测） | 计划中（索引 token：`planned`） |
| P10-04 | 契约 / 窗口红测 | `apps/aiweb-headed/tests/headed_contract_regressions.rs`、`apps/aiweb-headed/tests/headed_window_regressions.rs` 全量红测补齐，覆盖 `--mode headless` 拒绝、未知场景拒绝、非 Windows 失败关闭、无 `aiweb-core` 依赖、无网络监听/出站、日志有界、banner 声明非内核，24 项守卫函数名与 SEC v1.8 一一对应 | 计划中（索引 token：`planned`） |
| P10-05 | SEC v1.8 目录与校验器 | `docs/design/SEC_Negative_Catalog_v1.8.md`（AIPWE-SEC-CAT-009，v1.8.0，3 节 24 场景 / 24 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）、`tests/scripts/validate_sec_catalog_v18.py`（v1.0..v1.7 整文件 SHA-256 固定，校验 3 节 24 场景 24 守卫与磁盘守卫文件）、`tests/scripts/run_all.sh` 与 `tests/scripts/run_all.ps1` 追加 v18 校验行 | 已交付（索引 token：`fixture_tests_passed`） |
| P10-06 | 红绿门禁 43→49 与交付同步 | `docs/WBS_Phase10_v1.0.md`、`tests/results/wbs_phase10_index.json`、`tests/scripts/validate_wbs_phase10.py`、`tests/scripts/run_all.sh`（追加 phase10 校验行）、`tests/scripts/run_all.ps1`（追加 phase10 校验行）；红绿门禁 43→49 与 `tests/results/red_green_matrix.json` 49 条矩阵由并行门禁工作包补齐并实测 49/49（`all_passed=true`，每条 red=`test_failed` rc=101、green=`ok` rc=0） | 交付同步（索引 token：`delivery_synced`） |

**明确不做**：不实现真实 DOM/JS/布局/渲染；不启动不可信网页；不创建 namespace/cgroup/seccomp；不做 DNS、监听或网络出站；不落盘审计日志或引入数据库；不引入任何第三方 crate；不依赖 `aiweb-core`，不与 `aiweb-console`/`aiwebctl` 共享进程或会话状态；不修改 `LICENSE` / `Cargo.toml` 授权声明；不代签任何 ADR/DEC/LICENSE；不把夹具通过写成浏览器兼容、安全验收、协议一致或需求覆盖结论。

## 2. 接口契约

- **独立二进制**：`apps/aiweb-headed` 为独立二进制 crate，产出 `aiweb-headed`；Cargo 依赖表不含 `aiweb-core` 与任何第三方 crate（仅 std），不修改根 `Cargo.toml` 授权声明以外的任何授权文本，不触及 `LICENSE`。与 `aiweb-console`（本地回环夹具控制台）、`aiwebctl`（无头 CLI）分别编译、分别启动，无共享进程、无共享会话/轨迹/快照内存。
- **CLI 契约（计划）**：
  - `--mode headed`（默认）：进入 Win32 桌面窗口外壳；非 Windows 平台显式失败关闭（非零退出 + 边界提示），不降级为无头实现。
  - `--mode headless`：**显式拒绝**（非零退出，输出可辨识错误变体），有头二进制不提供无头内核能力。
  - 未知 `--mode` 取值、未知 `--scenario` 名称、畸形参数均显式拒绝；场景名限于固定夹具白名单。
  - 启动 banner 明确声明：`fixture-only`、`aiweb-headed` 非 `aiweb-core`、非真实浏览器/DOM/JS、非无头内核、非安全验收、非持久化审计证据。
- **夹具视图模型（计划）**：进程内只读场景描述与确定性文本渲染；日志/输出缓冲有上限并按 FIFO 有界截断；进程重启即丢失，不写文件系统；不加载 URL、不创建 socket/监听器、不执行脚本。
- **Win32 窗口外壳（计划）**：仅 Windows 目标下使用 `CreateWindowExW` 及静态文本/按钮控件显示视图模型文本，处理 `WM_CLOSE` 正常退出；不接受外部网页输入，不做布局/排版引擎或 JS 求值，不发起网络请求。
- **守卫映射事实**：SEC v1.8 将 24 项负例映射至 `apps/aiweb-headed/tests/headed_contract_regressions.rs` 与 `apps/aiweb-headed/tests/headed_window_regressions.rs` 中的 `red_p10_01_*` / `red_p10_02_*` 函数；这些红测由 P10-01/P10-04 并行实现，P10-05 仅交付目录、校验器与脚本同步，不代写实现也不宣称安全验收。

## 3. 门槛

| 门槛 | 名称 | 判据 | 当前判定 |
| --- | --- | --- | --- |
| G-P10-1 | 有头/无头分离与契约红测可复现 | `aiweb-headed` 独立纯 std 二进制可编译、不依赖 `aiweb-core`、拒绝 `--mode headless` 与未知场景、非 Windows 失败关闭，24 项 `red_p10_*` 守卫全绿且变异证伪（43→49） | 未达成（实现与 49 项门禁待并行合并与评审） |
| G-P10-2 | 零依赖与供应链一致 | 供应链校验器 rc=0、未引入第三方 crate、`Cargo.lock` 无外部依赖增量且授权声明未修改 | 未达成（供应链待新包合并后复核，门槛未评审） |
| G-P10-3 | 交付同步 | WBS/索引/21 个离线校验器/红绿门禁 49/`run_all.sh`/`run_all.ps1` 齐备且 rc=0 | 未达成（P10-05/P10-06 文档与脚本已同步，门槛未评审） |
| G-P10-4 | P10 出关评审 | G-P10-1..3 + 真实 Linux/Windows 沙箱证据 + ADR/DEC 签署 + `verified_execution.json` | 未达成（`verified_execution.json` 缺失，`release_gate.py` 保持 rc=4） |

## 4. 验证

交付前：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet`、21 个离线校验器（19 个既有 + `validate_wbs_phase10.py` + `validate_sec_catalog_v18.py`）、红绿门禁 49 项、`run_all.sh` / `run_all.ps1`、`release_gate.py`（预期 rc=4，BLOCKED；`verified_execution.json` 缺失期间不得升级）。主工作区独立复跑，不采信子代理自报。

本 worktree `F:/XINGTIAN_wt/p10-02`（分支 `wp-p10-02-wbs-sec`，基于 `8595f90`）仅交付 WBS/索引/两个离线校验器/SEC v1.8/run_all 追加行：已运行既有离线校验器与 `validate_sec_catalog_v18.py`（rc=0）；`validate_wbs_phase10.py` 默认严格断言 `apps/aiweb-headed/Cargo.toml` 与 `apps/aiweb-headed/src/main.rs` 存在，在 P10-01 合并前预期失败，提供 `--skip-source-check` 仅供合并前结构预检；`validate_sec_catalog_v18.py` 在磁盘守卫文件齐备时严格核验 24 个 `fn <name>(` 定义，齐备前输出 PENDING 提示而不伪报通过。49 项红绿门禁已在独立 worktree `F:/XINGTIAN_wt/p10-05`（分支 `wp-p10-05-redgreen`，基于 `ad58bb1`）实测 **49/49 PASS**（`tests/results/red_green_matrix.json` `all_passed=true`，每条 red=`test_failed` rc=101、green=`ok` rc=0；新增 #44..#49 守卫 `aiweb-headed` 的 `headed_contract_regressions`）；fmt/clippy/test、21 个离线校验器与 `run_all` 仍需在 P10-01/P10-04 与门禁工作包合并后的主工作区独立复跑。

## 5. 集成记录

- **计划基线**：`8595f90`（dev HEAD，P9 交付后 43/43 红绿矩阵记录）。P10-01（有头核心与 CLI）、P10-04（红测）与 43→49 门禁工作包并行推进；本 P10-02 在独立 worktree `F:/XINGTIAN_wt/p10-02`（分支 `wp-p10-02-wbs-sec`，未 rebase / 未 merge）完成 WBS、索引、离线校验器、SEC v1.8 目录与校验器、`run_all.sh` / `run_all.ps1` 同步。
- **P10-05 红绿门禁基线**：独立 worktree `F:/XINGTIAN_wt/p10-05`（分支 `wp-p10-05-redgreen`，基于 `ad58bb1`，未 rebase / 未 merge）将 `tests/scripts/run_red_green_gate.py` 从 43 扩展到 49 项并实测 **49/49 PASS**（`tests/results/red_green_matrix.json` `all_passed=true`；#44..#49 使用 `"package": "aiweb-headed"`、`"target": "headed_contract_regressions"`；每条 red=`test_failed` rc=101、green=`ok` rc=0）。该实测仅证明夹具级守卫可证伪对应变异，不代表任何门槛达成。
- **交付边界**：不触碰 `F:/XINGTIAN` 主工作区；不修改 `apps/aiweb-headed/`、`Cargo.toml`、`Cargo.lock`、`docs/supply_chain/`、`README*.md`、`tests/scripts/run_red_green_gate.py`、`MANIFEST.sha256`；历史 SEC 目录 v1.0..v1.7 整文件 SHA-256 固定不修改。
- **未达成项与红线**：G-P10-1、G-P10-2、G-P10-3、G-P10-4 全部未达成（索引中 `achieved=false`、`evidence_file=null`）；`tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4；56 项群组计划逐项保持“未执行”；红绿矩阵已由 P10-05 实测 49/49（`all_passed=true`），但 49/49 门禁通过不代表任何门槛达成；ADR/DEC 与 LICENSE 决策未签署，本轮不代签任何 ADR/DEC/LICENSE。`aiweb-headed` 即使实现完成也仅是独立桌面窗口夹具，**不是**真实浏览器 / 无头浏览器 / DOM / JS 引擎 / OS 沙箱 / 网络实现，**不构成**浏览器兼容证据、安全验收、持久化审计或需求覆盖结论；测试通过、21 个校验器 rc=0 与 49/49 门禁均不代表任何门槛达成。

## 6. 主工作区最终合并复跑补充

- P10-01..P10-05 全部按 `git rebase dev` → `git merge --no-ff` 合入 `dev`；主工作区独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target` 复跑：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet` 均 rc=0，**51 个测试套件 1414 passed / 0 failed / 2 ignored**；**21 个离线校验器全部 rc=0**；`python3 tests/scripts/run_red_green_gate.py` **49/49 PASS**；`bash tests/scripts/run_all.sh` rc=0；`release_gate.py` 与只读就绪探针均 rc=4（BLOCKED）。
- 实机分离启动验证：`aiweb-headed --probe` rc=0，`--mode headless` / `--mode headless --probe` / `--scenario bad-id` 均 rc=2；Windows 桌面窗口实测启动并响应（标题含 `NOT headless kernel`、`MODE=headed_gui`、`kernel=detached`），验证后已关闭。
- 上述复跑仅校准夹具交付事实，不改变任何门槛未达成、56 项计划未执行与治理红线状态；详见 `evidence/execution_2026-12-28_p10_headed_gui.md` §6。
