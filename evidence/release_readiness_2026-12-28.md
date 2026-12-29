# P9-09 放行就绪只读探针与真实放行前置清单（2026-12-28）

> **边界声明**：本清单与 `tests/scripts/probe_release_readiness.py` 仅为**只读核验清单**，不是放行证据、不是 ADR/DEC/LICENSE 签署、不是测试执行记录。`release_gate` 保持 **rc=4（BLOCKED）**；本项绝不创建或改写 `tests/results/verified_execution.json`、绝不把任何用例写成 `passed`、绝不代签任何文件、绝不改变任何门禁或门槛状态。探针固定退出码 4（BLOCKED），与 `tests/scripts/release_gate.py` 一致。
>
> 基线：独立 worktree `F:/XINGTIAN_wt/p9-09`（分支 `wp-p9-09`，基线 `2cb4b7f`）；仅新增 `tests/scripts/probe_release_readiness.py` 与本文件，未修改任何既有文件。

## §1 真实阻塞项矩阵

以下每项均可在当前工作区只读复核，不依赖任何推断或自报结论。

| # | 阻塞项 | 当前真实状态 | 证据位置 | 解除条件 |
|---|---|---|---|---|
| 1 | 正式执行证据缺失 | `tests/results/verified_execution.json` 不存在；`release_gate.py` rc=4；`cases_passed_count=0`、`immutable_fields_present=false` | `tests/scripts/release_gate.py:5-14`、`tests/scripts/build_verified_execution.py:1-19` | 真实 CI 在真实 Linux 沙箱产出 18 项 P0 `passed` 与三项不可变字段 |
| 2 | 18 项 P0 用例的实现/执行现状 | 8 项「待实现」、10 项仅 Fixture 断言/部分实现；**18/18 执行状态为「未执行」**；`ready_count=0`、`blocked_count=18` | `docs/design/Test_Design_UT_IT_ST_v1.0.md:99-106,120-129`（§11、§12）；`evidence/release_readiness_2026-12-28.md` §2 | 在真实原生执行引擎与 OS 沙箱逐项实现并执行 18 项 P0，留存真实日志与 `executed_at` |
| 3 | 原生沙箱核心组件缺失 | 原生沙箱渲染器、网络 broker、持久化均未实现；`run_native_security_gate.sh` 输出 `BLOCKED` 并调用 `release_gate.py`；`run_native_perf_gate.sh` 输出 `BLOCKED` 并 `exit 4` | `tests/scripts/run_native_security_gate.sh:4`、`tests/scripts/run_native_perf_gate.sh:4` | 实现真实 DOM/JS/布局渲染器、网络 broker 与持久化后执行真实 SEC/PERF 门禁 |
| 4 | DEC-02/03 冻结与签署前置 | `docs/assessment/DEC-02-03-poc-protocol.md:130` 明确「未冻结前不得实现真实 DOM/JS/布局，不得宣称浏览器兼容」；第 120 行「签署栏（留空）」，5 个评审角色栏位全空 | `docs/assessment/DEC-02-03-poc-protocol.md:120-130` | 委员会完成 DEC-02/03 决策并签署冻结，解除实现禁令 |
| 5 | 5 个 ADR/DEC 草案未签署 | `docs/adr/` 下 4 份 ADR 与 1 份 DEC 的 `status: DRAFT_PENDING_SIGNATURE`、签署栏留空；另有 `docs/assessment/` 下 2 份评估文档标示未签署，合计 `unsigned_count=7`、`adr_dec_signed=false` | `docs/adr/ADR-DD-006-action-status.md:4`、`docs/adr/ADR-DD-007-event-cursor.md:4`、`docs/adr/ADR-DD-008-clock-lease.md:4`、`docs/adr/ADR-RED-004-isolation.md:4`、`docs/adr/DEC-13-freeze-package.md:4`、`docs/assessment/DEC-02-03-poc-protocol.md:120`、`docs/assessment/ego-lite-capability-alignment.md:5,62` | 权利人/评审委员会正式签署并填写 `signed_adr_approvals` |
| 6 | LICENSE 与 Cargo.toml 权利人决策 | `LICENSE` 为 `MIT License`（`license_file_spdx="MIT"`）；`Cargo.toml:8` 为 `license = "MIT OR Apache-2.0"`（`cargo_license="MIT OR Apache-2.0"`）；`consistent=false` | `LICENSE:1-3`、`Cargo.toml:8` | 由权利人单独决策统一 SPDX 与双许可文本，本项不代签、不擅自修改 |
| 7 | 本机无真实 Linux 沙箱 | `platform.system()="Windows"`、`machine="AMD64"`、`is_native_linux=false`；Docker daemon 未运行、`wsl.exe` 被安全策略黑名单阻止 | `tests/scripts/probe_release_readiness.py`（`platform` 字段）；本机环境实测 | 在真实原生 Linux（非 WSL、非 MSYS/Cygwin）沙箱环境执行 P0 与不可变摘要采集 |

> 探针输出的 `blocking_reasons` 共 **7 条**，与上述矩阵逐项对应；`verdict="BLOCKED"`。

## §2 18 项 P0 逐项状态表

逐字抄录 `docs/design/Test_Design_UT_IT_ST_v1.0.md` §12（第 120–129 行与第 99–106 行）的真实「实现状态 / 执行状态」，**绝不改写为 `passed` 或「已执行」**。「实现状态」对应表格倒数第二列「脚本」，「执行状态」对应末列「状态」。

| P0 ID | 对抗场景标题 | 实现状态（脚本列） | 执行状态（状态列） | `ready_for_real_sandbox` |
|---|---|---|---|---|
| `RED-DD-001` | 表单值绕过 DOM 变更版本 | `crates/aiweb-core/tests/red_regressions.rs`（仅 Fixture 断言） | 未执行 | false |
| `RED-DD-002` | 一次 Action 可触发多条外部效果 | `crates/aiweb-core/tests/red_regressions.rs`（仅 Fixture 断言） | 未执行 | false |
| `RED-DD-003` | 失效租约 Worker 仍向外发送 | `crates/aiweb-core/tests/red_regressions.rs`（仅 Fixture 断言） | 未执行 | false |
| `RED-DD-004` | 跨源响应与凭证错配 | 待实现 | 未执行 | false |
| `RED-DD-005` | 共享缓存泄露认证内容 | 待实现 | 未执行 | false |
| `RED-DD-006` | 快照一致性被误认为跨 Frame 原子 | `crates/aiweb-core/tests/red_regressions.rs`（仅 Fixture 断言） | 未执行 | false |
| `RED-DD-007` | Playwright 风格 Locator 伪兼容 | `crates/aiweb-core/tests/red_regressions.rs`（仅 Fixture 断言） | 未执行 | false |
| `RED-DD-008` | 确认级别误导业务成功 | `crates/aiweb-core/tests/red_regressions.rs`（仅 Fixture 断言） | 未执行 | false |
| `RED-DD-009` | 审批绕过跳转及动态目标 | `crates/aiweb-core/tests/red_regressions.rs`（仅 Fixture 断言） | 未执行 | false |
| `RED-DD-010` | 同页并发写事件序列被错误并行化 | `crates/aiweb-core/tests/red_regressions.rs`（仅 Fixture 断言） | 未执行 | false |
| `RED-BD-019` | 构造同源 top window/iframe 的同步互访，Promise 微任务和 MutationObserver 混合操作；与 HTML 规范 oracle 对照 | 待实现 | 未执行 | false |
| `RED-BD-020` | 固定 DOM 仅修改 scroll、CSS animation、focus、overlay 后提交旧坐标与 locator | 待实现 | 未执行 | false |
| `RED-BD-021` | 在等待按钮期间多次 React/Vue style 重渲染替换同名按钮 | 待实现 | 未执行 | false |
| `RED-BD-022` | read_only 页面自动执行 POST/Beacon/WS，注入 TCP 断线与重试 | 待实现 | 未执行 | false |
| `RED-BD-023` | 同一幂等键分别提交相同负载、不同摘要，并注入 202 回执丢失 | `crates/aiweb-core/tests/red_regressions.rs`（部分） | 未执行 | false |
| `RED-BD-024` | 以 tenant-A 凭据伪造 tenant-B body identity 与对象 ID | `crates/aiweb-core/tests/red_regressions.rs`（部分） | 未执行 | false |
| `RED-BD-025` | tenant-A 页面写入 cookie/cache/JS memory 标记，再销毁并创建 tenant-B | 待实现 | 未执行 | false |
| `RED-BD-026` | cross-site iframe、敏感 JSON、CORS preflight、DNS rebinding、重定向和代理升级 | 待实现 | 未执行 | false |

合计：**18 项 P0，`ready_count=0`，`blocked_count=18`**；其中「待实现」8 项（`RED-DD-004`、`RED-DD-005`、`RED-BD-019`、`RED-BD-020`、`RED-BD-021`、`RED-BD-022`、`RED-BD-025`、`RED-BD-026`），Fixture 断言/部分实现 10 项，全部未执行。

## §3 放行前置顺序（严格依赖，不得跳跃或代签）

1. **DEC-02/03 等委员会签署**：`docs/assessment/DEC-02-03-poc-protocol.md` 签署栏由架构/内核/安全/QA/要件方签署并冻结；随后 `docs/adr/` 下 4 份 ADR 与 `DEC-13-freeze-package.md` 等草案完成正式签署，解除「未冻结前不得实现真实 DOM/JS/布局」禁令。
2. **实现真实原生 Web 执行引擎与 OS 沙箱**：实现真实 DOM/JS/布局渲染器、网络 broker、跨租户持久化与进程树隔离；使 `run_native_security_gate.sh` 与 `run_native_perf_gate.sh` 脱离 `BLOCKED` 声明并能执行真实 SEC/PERF 测试。
3. **在真实 Linux 沙箱执行 18 项 P0**：在原生 Linux（非 WSL、非 MSYS/Cygwin）真实沙箱中逐项执行 `RED-DD-001..010` 与 `RED-BD-019..026`，留存真实执行日志、退出码与 `executed_at`，并更新设计文档中的实现/执行状态。
4. **用户提供不可变证据参数**：由真实 CI/用户提供 `code_sha`、`linux_sandbox_digest`、`signed_adr_approvals` 与真实 P0 结果文件 `--cases-file`；任何人不得推断、升级或代填。
5. **调用 `build_verified_execution.py --promote`**：仅在上述四项真实输入与 18/18 `passed` 齐备时，由真实 CI 提升生成 `tests/results/verified_execution.json`；`--stage` 只记录 `not_available`，不构成授权。
6. **`release_gate.py` 复检**：确认 rc=0；人工安全评审与性能门禁仍各自独立，不因本清单或任何夹具测试结果自动放行。
7. **并行独立决策（不由探针代为处理）**：`LICENSE`（MIT）与 `Cargo.toml`（MIT OR Apache-2.0）的差异由权利人单独决策后统一；不得以本清单或探针输出代替许可决策或代签。

## §4 可复现只读检查命令

在项目根目录执行，均为只读检查，不生成 `passed`、不代签：

| 命令 | 预期 rc | 含义 |
|---|---|---|
| `python3 tests/scripts/probe_release_readiness.py` | 4 | P9-09 只读就绪探针：输出结构化 JSON + 中文阻塞摘要，`verdict="BLOCKED"` |
| `python3 tests/scripts/release_gate.py` | 4 | 正式放行门禁：因 `verified_execution.json` 缺失而 BLOCKED |
| `bash tests/scripts/run_all.sh` | 0 | 仅夹具层 Rust fmt/test/clippy 与 19 个离线校验器（主工作区最终 HEAD 实测 rc=0；本 worktree 遵守边界未重复运行，亦未运行 `run_red_green_gate.py`） |

19 个离线校验器（traceability、WBS 主、phase1..phase9、supply_chain、SEC v1.0/v1.2..v1.7）在本 worktree 逐项只读复核均 rc=0；新增的探针与证据 md **不是校验器，不改变 19 的计数**。

> **红线说明**：**19 个离线校验器 rc=0、43/43 红绿门禁、1309 passed 均不代表放行。** 这些结果只覆盖本地回环夹具层的静态一致性与代码级断言；控制台不是真实浏览器 / 无头浏览器 / DOM / JS 引擎 / OS 沙箱 / 网络实现，轨迹与快照仅驻留进程内存、重启即丢失，非持久化审计证据。P9 四道门槛仍全部未达成（`achieved=false`、`evidence_file=null`）。

## §5 当前已完成的代理可授权工作摘要

截至基线 `2cb4b7f`，代理可授权范围内的 P1–P9 工作已按独立 worktree/分支完成并合并：夹具控制台、需求追踪与 WBS/SEC 目录校验、离线供应链校验、红绿变异门禁、P9 有界步骤级轨迹与可复现规范快照核心、诊断面板与 API、SEC 负例目录 v1.7、以及 P9-07/P9-08 清单规范化（将 `MANIFEST.sha256` 42 条哈希校准为基于 `git show HEAD:<path>` 的规范 blob 字节，消除 `core.autocrlf=true` 下行尾漂移，双目录复核 42/42 一致）。

主工作区最终 HEAD `913f67f3c84c10a04ea036157652f08ae62a5555` 的独立复跑结论（见 `evidence/execution_2026-12-28_p9_diagnostics.md` §8）：**48 套件 1309 passed / 0 failed / 2 ignored**（2 项 stress 按设计 ignored）、**19 个离线校验器 rc=0**、**43/43 红绿门禁**、`bash tests/scripts/run_all.sh` rc=0、`python3 tests/scripts/release_gate.py` rc=4（BLOCKED）。

**本探针及本清单不改变任何门槛状态**：`tests/results/verified_execution.json` 仍不存在，18 项 P0 仍全部「未执行」，ADR/DEC 与 LICENSE 决策仍未签署，`release_gate` 保持 rc=4（BLOCKED）。真实放行只能由真实 Linux 沙箱执行证据与权利人签署驱动。

## §6 P9-10 会话状态竞争修复（2026-12-28）

> 独立 worktree `F:/XINGTIAN_wt/p9-10`（分支 `wp-p9-10`，基线 `9509159`）为 `console_api_regressions.rs`（11 项）与 `console_scenarios_regressions.rs`（10 项）补齐 `fn begin()`（获取 `session::TEST_LOCK` 并 `reset`/`reset_seq_for_test`）且在每个 `#[test]` 首行持有 `_guard`，消除同二进制 `unit_*` 单测与集成测试的全局会话状态竞争；本项仅修整测试隔离，不改变任何门槛/红线状态。

## §7 权利人决策入口记录（2026-12-28，P10 交付后复核）

> 本节仅记录权利人在交互中表达的**意愿与未落地事项**，**不是签署、不是许可变更、不是放行证据**；`release_gate.py` 仍为 rc=4（BLOCKED），探针仍为 `verdict=BLOCKED`，7 份 ADR/DEC 与评估文档签署栏仍留空。

- **解除阻塞路径**：权利人选择「由权利人本人完成签署并给出决策」，代理不得代签、不得伪造 `verified_execution.json`、不得把夹具测试写成 P0 通过。截至本节记录时，签署文件与真实 Linux 沙箱证据尚未提交。
- **许可口径**：权利人曾输入「统一为 No License」，经确认后明确选择**暂不改动、保持待决**；因此 `LICENSE`（MIT）、`Cargo.toml`（`MIT OR Apache-2.0`）、`docs/supply_chain/LICENSE_DECISION_MEMO.md`（`DRAFT_PENDING_OWNER_SIGNATURE`，签署栏留空）与 `validate_supply_chain.py` 的差异记录逻辑**全部保持原样**，探针 `license_decision.consistent=false` 不变。
- **待权利人逐份签署的文件**（共 7 份，另含 `docs/supply_chain/LICENSE_DECISION_MEMO.md` 权利人签署栏）：
  1. `docs/assessment/DEC-02-03-poc-protocol.md`（冻结后方可解除「未冻结前不得实现真实 DOM/JS/布局」禁令）
  2. `docs/adr/ADR-DD-006-action-status.md`
  3. `docs/adr/ADR-DD-007-event-cursor.md`
  4. `docs/adr/ADR-DD-008-clock-lease.md`
  5. `docs/adr/ADR-RED-004-isolation.md`
  6. `docs/adr/DEC-13-freeze-package.md`
  7. `docs/assessment/ego-lite-capability-alignment.md`
- **签署后仍需的真实环境工作**：在真实原生 Linux（非 WSL、非 MSYS/Cygwin）沙箱实现真实 DOM/JS/布局渲染器、网络 broker 与持久化，逐项执行 18 项 P0（`RED-DD-001..010`、`RED-BD-019..026`），由真实 CI 提供 `code_sha`、`linux_sandbox_digest`、`signed_adr_approvals` 与逐项 `passed` 证据并提升生成 `tests/results/verified_execution.json`；随后复跑 `release_gate.py`、人工安全评审与性能门禁。
- **代理可授权开发现状**：P1–P10 夹具层与独立有头 GUI 模式已全部完成并合并于 `dev`（当前 HEAD `bdc84b5` 之前的 P10 最终验证为 `1a930df`：51 套件 1414 passed / 0 failed / 2 ignored、21/21 离线校验器 rc=0、49/49 红绿门禁、`run_all.sh` rc=0）；主 WBS 剩余未启动工作包均处于 DEC-02/03 或原生沙箱关键路径下游，代理侧无更多可安全推进的开发项。
