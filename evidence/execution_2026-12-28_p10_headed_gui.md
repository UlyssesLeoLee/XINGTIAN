# P10 有头 GUI 模式交付与同步证据（2026-12-28）

> 本文件记录可复现的本工作区实测与已知主工作区数字，不伪造任何未执行结果。所有「计划中 / 待补充」项均按未执行处理。

## 1. 基线与并行 worktree / 分支 / 提交

- **P10 计划基线**：`8595f90`（P9 交付后主工作区 43/43 红绿矩阵记录）。
- **阶段计划**：`docs/WBS_Phase10_v1.0.md`（AIPWE-WBS-P10-001 v1.0.0，6 个工作包 / 4 道门槛，`status: DRAFT_PENDING_SIGNATURE`）；索引 `tests/results/wbs_phase10_index.json`。
- **并行实现与合并（dev 历史）**：
  - P10-01 独立有头 GUI 二进制：worktree 提交 `2b36410`（分支 `wp-p10-01`），经 `dbc61f8` 合入 `dev`（新增 `apps/aiweb-headed/`、`Cargo.toml` 第 4 个成员、`Cargo.lock` 第 4 个包，纯 std、零第三方 crate）。
  - P10-02/05/06 WBS、索引、SEC v1.8 目录与校验器：worktree 提交 `68d669f`（分支 `wp-p10-02-wbs-sec`，基于 `8595f90`），经 `7cad201` 合入 `dev`（新增 `docs/WBS_Phase10_v1.0.md`、`docs/design/SEC_Negative_Catalog_v1.8.md`、`tests/results/wbs_phase10_index.json`、`tests/scripts/validate_wbs_phase10.py`、`tests/scripts/validate_sec_catalog_v18.py`，并在 `run_all.sh` / `run_all.ps1` 追加校验行）。
- **本工作包（P10-04 交付同步）**：独立 worktree `F:/XINGTIAN_wt/p10-04`，分支 `wp-p10-04-delivery-sync`，基于 `7cad201`（未 rebase / 未 merge）。仅修改本 worktree 内 `tests/scripts/validate_supply_chain.py`、`docs/supply_chain/SBOM.json`、`README.md`、`README.zh-CN.md`、`docs/WBS_v1.0.md`、`MANIFEST.sha256` 与本证据文件；不触碰 `F:/XINGTIAN` 主工作区及受保护文件（`apps/aiweb-headed/`、SEC 目录/校验器、`docs/WBS_Phase10_v1.0.md`、`tests/results/wbs_phase10_index.json`、`run_all.sh`/`run_all.ps1`、`LICENSE`、根 `Cargo.toml`、ADR/DEC、`verified_execution.json`、`red_green_matrix.json`）。

## 2. 独立启动命令与 CLI 实测结果

三条启动命令由 `aiweb-headed --probe` 契约给出，彼此独立编译、独立启动，不共享进程、会话状态或网络监听：

```bash
cargo run -p aiweb-headed      # 有头 GUI 桌面窗口夹具（纯 std，独立于 aiweb-core）
cargo run -p aiweb-console     # 本地回环夹具控制台（127.0.0.1:8787）
cargo run -p aiwebctl          # 无头 CLI
```

本 worktree 实测（工具链 `cargo 1.100.1` / `rustc 1.100.1` / `Python 3.13.14`，`CARGO_TARGET_DIR=F:/XINGTIAN_wt/p10-04/.wt_target`，验证后清理）：

| 命令 | 实测结果 | rc |
| --- | --- | --- |
| `cargo run -q -p aiweb-headed -- --probe` | 单行启动契约 JSON：`fixture_only=true`、`acceptance=fixture_only`、`mode=headed_gui`、`contract_version=1.0.0`、`boundary=HEADED_GUI_FIXTURE_ONLY_NOT_BROWSER_NOT_HEADLESS_KERNEL`、`kernel_isolation={depends_on_headless_kernel:false, shares_process:false, shares_session_state:false, network_listener:false, separate_binary:true}`、8 个白名单场景 `origin-isolation, ssrf-guard, credential-broker, resource-limits, network-broker, sandbox-admission, handoff, page-ownership`、4 个错误码 `headless_mode_refused, unknown_scenario, headed_gui_platform_unsupported, invalid_arguments`；`launch_commands` 含上述三条独立启动命令 | 0 |
| `cargo run -q -p aiweb-headed -- --mode headless` | `headless_mode_refused: headless_mode_refused`（显式拒绝） | 2 |
| `cargo run -q -p aiweb-headed -- --scenario bogus` | `unknown_scenario: bogus`（白名单拒绝） | 2 |
| `cargo run -q -p aiweb-headed -- --help` | 输出有头夹具 banner 与用法，明确 `NOT headless kernel | NOT browser/DOM/JS/sandbox` | 0 |
| `cargo run -q -p aiwebctl -- capabilities` | 输出无头能力清单（含 `html5_parser: unsupported`、`javascript_execution: unsupported`、`os_sandbox: unsupported` 等），与有头二进制分离 | 0 |

未启动 `aiweb-console` 回环监听，避免占用本地 8787 端口；其独立启动命令由 `--probe` 契约确认。

## 3. 测试与校验器实测数字

- **主工作区独立复跑（合并 P10-01 后，已知基线）**：**51 个测试套件 1390 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored，非 ST 证据），`cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets -- -D warnings` 均 rc=0。
- **本 worktree 独立复跑（基于 `7cad201`）**：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` rc=0，**51 个测试套件 1390 passed / 0 failed / 2 ignored**，与主工作区已知数字一致。
- **离线校验器（21 个）**：`run_all.sh` 所列 21 个校验器中 **20 个 rc=0**（19 个既有校验器 + `validate_wbs_phase10.py`），其中 `validate_supply_chain.py` 输出 `OK: Cargo.lock has exactly four workspace packages (aiweb-core, aiwebctl, aiweb-console, aiweb-headed 0.1.0); no source entries; 0 third-party crates` 与 `OK: supply chain consistent; 4 workspace packages, 0 third-party crates; license_consistency=mismatch_documented_pending_owner_decision`，rc=0。
- **`validate_sec_catalog_v18.py`**：rc=1（预期未通过），失败原因为 `headed_contract_regressions.rs` 缺少 8 个 `red_p10_01_*` 守卫函数定义，待 P10-03/04 守卫红测补齐；本工作包不修改 SEC 目录/校验器，不伪报通过。因此 `bash tests/scripts/run_all.sh` 在该行停止（rc=1）。
- **`release_gate.py`**：rc=4（`BLOCKED: no verified_execution.json from actual native Linux sandbox test run`），符合预期。
- **MANIFEST**：`MANIFEST.sha256` 保持 42 条路径与顺序不变，仅将 `Cargo.toml`、`tests/scripts/run_all.ps1`、`tests/scripts/run_all.sh` 三条按 `git show HEAD:<path>` 规范 blob 字节重算替换；以 `7cad201` HEAD blob 逐条核对 **42/42 一致**。本工作包修改的 `README.md` / `README.zh-CN.md` 亦在 42 条路径内，合并后最终 HEAD 清单口径由主会话同步。

## 4. 边界声明

`aiweb-headed` 仅为独立桌面窗口夹具展示层，**不是**真实浏览器 / 无头浏览器 / DOM / JS / 布局 / 渲染 / OS 沙箱 / 网络实现，不构成浏览器兼容证据、安全验收、持久化审计或需求覆盖结论；窗口与视图模型状态仅驻留进程内存、进程重启即丢失。不引入第三方 crate，不依赖 `aiweb-core`，不与 `aiweb-console` / `aiwebctl` 共享进程或会话状态。供应链许可证差异（LICENSE 文本为 MIT 而声明为 `MIT OR Apache-2.0`）仍按 `DRAFT_PENDING_OWNER_SIGNATURE` 待权利人决策，未修改 `LICENSE` 或根 `Cargo.toml` 授权判断。

## 5. 外部阻塞、红线与待补充项

- **G-P10-1..4 全部未达成**（索引 `achieved=false`、`evidence_file=null`）；`tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4（BLOCKED）。
- **56 项群组计划测试保持未执行**；ADR/DEC 与 LICENSE 决策未签署；公网保持关闭。
- **红绿门禁 43→49（已实测 49/49）**：独立 worktree `F:/XINGTIAN_wt/p10-05`（分支 `wp-p10-05-redgreen`，基于 `ad58bb1`，未 rebase / 未 merge，未触碰 `F:/XINGTIAN` 主工作区）将 `tests/scripts/run_red_green_gate.py` 从 43 扩展至 49 项，新增 #44..#49 守卫 `aiweb-headed` 独立有头 GUI 二进制契约/CLI/模型，使用 `"package": "aiweb-headed"` 与 `"target": "headed_contract_regressions"`。实测 `python3 tests/scripts/run_red_green_gate.py` rc=0，**49/49 PASS**：每条 red=`test_failed` rc=101、green=`ok` rc=0（含基线/恢复双绿），`tests/results/red_green_matrix.json` 49 条 `all_passed=true`。该结果仅为夹具级变异证伪，不改变 G-P10-1..4 未达成、`verified_execution.json` 缺失、`release_gate.py` rc=4 与 56 项计划测试未执行的判定。**最终主工作区复跑仍待主会话在合并后补充**（含 21 个离线校验器全绿与最终 `MANIFEST.sha256` HEAD 口径同步）。
