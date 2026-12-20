# P5 本地夹具控制台交付执行证据（2026-12-20）

- **run_id**: `AIPWE-P5-20261220-001`
- **日期**: 2026-12-20
- **源 SHA（本 worktree 基线）**: `943a0412db6bb8840b885e8483d194595dc86ffc`（`dev`，已含 P5-01/02 合并）
- **隔离 worktree**: `F:/XINGTIAN_wt/p5-03`，分支 `wp-p5-03`（基于 `dev`，未 rebase / 未 merge）
- **独立 CARGO_TARGET_DIR**: `F:/XINGTIAN_wt/targets/p5-03`
- **说明**：本文件只记录真实执行的命令、退出码和源码 SHA，不编造日志；所有验证由本 worktree 独立复跑，不采信子代理自报。
- **状态语义**：“交付/通过”仅表示产物存在且可复现执行，不等于浏览器兼容、无头浏览器实现、安全验收、沙箱可用、需求覆盖或门禁达成。

## 1. 并行 worktree、提交与合并

| 工作包 | 分支 | 实现提交 | 合并提交（dev） |
| --- | --- | --- | --- |
| P5-01 | `wp-p5-01` | `224b5fd` | `4144027` |
| P5-02 | `wp-p5-02` | `9c2ebaf` | `943a041` |
| P5-03 | `wp-p5-03` | 本次文档/证据同步（本书写后提交） | 无（未 rebase / 未 merge） |

两个 worktree 并行实现后逐个 rebase 到 `dev`，按 P5-01 → P5-02 顺序 `--no-ff` merge。合并提交父节点：`4144027` 的父为 `24d0474` 与 `224b5fd`；`943a041` 的父为 `4144027` 与 `9c2ebaf`。

## 2. 源 SHA（基线，交付前）

| 文件 | SHA-256 |
| --- | --- |
| `apps/aiweb-console/src/api.rs` | `9da6243f7271c00258cd210336c7c071559240397b4152e2802949392f68a5db` |
| `apps/aiweb-console/src/ui.rs` | `91da7040fa45d99f4366f2a1fe6fa1726725cef1c641944ca5f738f85941a496` |
| `apps/aiweb-console/src/http.rs` | `a4591b896e4a5c60fd3cedebf86ea736a87259251a6ecf75d3772cd436495fa3` |
| `apps/aiweb-console/src/main.rs` | `fc2a057a54ee900a80684668d6243d88aaf3edf90b6e97e31983aad5d20be6c2` |
| `apps/aiweb-console/tests/console_api_regressions.rs` | `ebc5d120b88aba9dfb459d6e34b1b40d699af714cc702151ce13e5617ed37c13` |

本阶段只改文档/索引/注册表/证据，未改上述源码、测试、`Cargo.toml`/`Cargo.lock`、`run_all.sh`、校验器、SEC 目录、`LICENSE`、ADR/DEC，未代签任何文件。

## 3. 验证命令与退出码（真实执行）

| 命令 | rc |
| --- | --- |
| `export CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p5-03` | — |
| `cargo fmt --all -- --check` | 0 |
| `cargo test --workspace --all-targets --quiet` | 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 |
| `python3 tests/scripts/validate_wbs_phase5.py` | 0 |
| `python3 tests/scripts/validate_supply_chain.py` | 0 |
| `python3 tests/scripts/release_gate.py` | 4（BLOCKED：无 `verified_execution.json`） |

文档同步后复跑：`python3 tests/scripts/validate_wbs_phase5.py` rc=0；`python3 tests/scripts/validate_wbs.py` rc=0。

## 4. 真实测试计数

对 `cargo test --workspace --all-targets --quiet` 输出中所有 `test result: ok. N passed` 求和：**554 passed / 0 failed**；另有 2 项 stress 按设计 ignored（非 ST 证据）。其中 `aiweb-console` 控制台 API 红测 12 项、`aiweb-core` 单测 265 项，其余为既有集成/红测基线。P4 交付基线为 515 passed。

## 5. crate 布局事实（如实记录）

`aiweb-console` crate 只有 `main.rs` 二进制入口，**没有 lib target**。`cargo test -p aiweb-console --lib` 会因无 lib target 返回 rc=101，属 N/A，不是失败。控制台测试覆盖路径为 `--bin aiweb-console` 或 `--workspace --all-targets`（本轮采用后者）。索引中 P5-02 的 `exit_evidence` 已据此更正。

## 6. API 路由清单

启动：`cargo run -p aiweb-console`；默认端口 **8787**，可用 `AIWEB_CONSOLE_PORT` 环境变量改端口（非零 `u16`）；仅绑定 `127.0.0.1`。

| 方法 | 路径 | 用途 |
| --- | --- | --- |
| `GET` | `/` | 内嵌 HTML 控制面板（无外部脚本/字体/样式依赖） |
| `GET` | `/api/health` | `{"status":"ok","engine":"fixture-console","acceptance":"fixture_only"}` |
| `GET` | `/api/capabilities` | 从 `aiweb_core::capability_manifest::CapabilityManifest` 生成的 JSON 能力清单 |
| `POST` | `/api/invoke` | 请求体 `{"command":"capabilities\|demo\|task-demo\|status-demo"}`；未知命令 400 `{"ok":false,"error":"unknown_command"}` |

响应统一含 `Content-Type`、`Content-Length`、`Connection: close`、`Cache-Control: no-store`、`X-Content-Type-Options: nosniff`；HTTP 解析拒绝畸形请求行与超长请求。

## 7. 未达成项与红线声明

- **四道门槛全部未达成**：G-P5-1（控制台可复现）、G-P5-2（零依赖与供应链一致）、G-P5-3（交付同步）、G-P5-4（P5 出关评审）均 `achieved: false`；`verified_execution.json` 缺失，`release_gate.py` 保持 rc=4。
- 56 项群组计划测试逐项保持“未执行”；ADR/DEC 与 LICENSE 决策保持未签署；本阶段不代签任何文件。
- **红线**：本控制台是绑定 `127.0.0.1` 的本地回环夹具控制面，**不是**真实无头浏览器/DOM/JS/布局/渲染实现，**不构成**浏览器兼容或安全验收证据，不证明沙箱可用、公网可达或需求覆盖。文档同步与校验器通过不得替代真实 Linux 沙箱执行证据；不得把夹具通过写成任何门槛达成。

## 8. 合并后主工作区独立复跑与实机调用

- 基线：`dev` HEAD `acd0a1d`（P5-03 合并提交）；独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target`。
- `cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0。
- `cargo test --workspace --all-targets --quiet` rc=0：**554 passed / 0 failed / 2 ignored**（34 个测试套件；较 P4 基线 515 增加 39，来自控制台两个测试目标 14 + 25，含 API 红测、HTTP 解析单测与内嵌 UI 单测）。原始输出 `evidence/logs/2026-12-20_p5_test_full.log`。
- 11 个离线校验器全部 rc=0；红绿门禁 19/19 rc=0（未新增变异）；`run_all.sh` rc=0；`release_gate.py` rc=4（BLOCKED，符合预期）。完整日志 `evidence/logs/2026-12-20_p5_main_verify.log`。
- 实机启动 `cargo run -p aiweb-console`（默认端口 8787）：`GET /api/health` 返回 200 与 `{"status":"ok","engine":"fixture-console","acceptance":"fixture_only"}`；`POST /api/invoke` 以 `{"command":"demo"}` 返回 `native_fixture_demo={first:accepted,second:Err(StaleSnapshot),dispatch_count:1}`；`GET /` 返回内嵌 HTML 页面。响应头含 `Content-Type`/`Content-Length`/`Connection: close`/`Cache-Control: no-store`/`X-Content-Type-Options: nosniff`。
- 结论：控制台可复现、可由 AI 通过 JSON API 调用并在页面展示；不宣称浏览器兼容、安全验收或任何门槛达成。
