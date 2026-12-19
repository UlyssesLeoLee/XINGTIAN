# AIPWE P1 并行集成证据 — 2026-12-19

## 目标
按用户要求，把 P1 WBS 中当前环境可真实推进的 6 个工作包用独立 worktree + 子代理并行实现，逐个 rebase 到 `dev` 并 `--no-ff` merge，最后统一全量回归。严格保持 fail-closed 治理。

## 基线与环境
- 基线提交：`aac8ea3`（dev，工作区干净）；6 个 worktree 从该提交创建。
- 工具链：cargo 1.99.1；独立 `CARGO_TARGET_DIR=F:/XINGTIAN/.audit_target` 排除共享缓存指纹串扰。
- 全局 `CARGO_TARGET_DIR=E:\DevCache\cargo\target` 被多 worktree 共享，代理各自改用 worktree 本地 target 并在提交前清理，未改共享配置。

## 6 个工作包（全部 rebase + merge 到 dev，无冲突）

| WP | 分支 | 提交（rebase 后） | 交付物 | 验证 |
|---|---|---|---|---|
| P1-01 | `wp-p1-01-adr` | `8e6c72f` | `docs/adr/` 下 4 份 ADR 草案（DD-006/007/008、RED-004），均 `DRAFT_PENDING_SIGNATURE`、证据链接经核实、签署栏留空 | 校验器 rc=0；未改源码；DD-008 如实标注"无变异红绿矩阵行、跨宿主迁移待 P2" |
| P1-03 | `wp-p1-03-evidence` | `6663643` | `schemas/verified_execution.schema.json`、`tests/scripts/build_verified_execution.py`（`--stage`/fail-closed `--promote`） | py_compile rc=0；stage 18 个 P0 全 `not_available`；promote 缺证据 rc=2 且拒写；`release_gate.py` 未被改动 |
| P1-04 | `wp-p1-04-supply` | `d9474c2` | `docs/supply_chain/SBOM.json`、`LICENSE_MATRIX.md` | `cargo build --locked` 通过；`Cargo.lock` 未改；如实记录 LICENSE=MIT 与 Cargo.toml=MIT/Apache-2.0 的差异为权利人待办 |
| P1-05 | `wp-p1-05-types` | `3ecca71` | `types.rs`（ID 非空校验、Generation 单调、VersionVector 严格偏序/并发不可比/merge、BootStamp 跨 boot 拒绝）、`ports.rs`（9 个 port trait，无 adapter 反向依赖）、6 项红测 | 106 passed 中新增 6 项全过；clippy/fmt rc=0 |
| P1-09 | `wp-p1-09-poc` | `64c099f` | `docs/assessment/DEC-02-03-poc-protocol.md`（候选/维度/步骤/判据/红测/退出，对齐上游 §13 与 ADR-DD-001..010） | 未引入依赖；校验器 rc=0；纯计划 |
| P1-10 | `wp-p1-10-sandbox` | `256c82d` | `docs/assessment/platform-sandbox-assessment.md`、`tests/scripts/probe_platform.py`（只读探针） | 探针 rc=0，Windows 主机如实报 `sandbox_available: false`；未创建 namespace、未改系统、未联网 |

合并顺序：P1-10 → P1-01 → P1-09 → P1-03 → P1-04 → P1-05。5 次 rebase 均无冲突；唯一改 `lib.rs` 的 P1-05 仅追加两行模块声明，fmt 按字母序归位，合并后 18 个 `pub mod` 完整。临时 worktree 已清理，特性分支保留供追踪。`dev` 最终含 12 个合并提交（6 个源提交 + 6 个 merge 提交）。

## 统一验证（全部真实执行）
- `cargo fmt --all -- --check`：rc=0。
- `cargo test --workspace --all-targets`：**106 passed / 0 failed**（51 单测 + 8 对抗回归 + 5+6+5+6+14+5 既有集成/红测 + 6 新 types/ports 回归），2 项 stress fixture 按设计 ignored，不计入 ST。
- `cargo clippy --workspace --all-targets -- -D warnings`：零告警。
- `validate_traceability.py`、`validate_wbs.py`、`validate_wbs_phase1.py`：全 rc=0。
- `probe_platform.py`：rc=0，报告 `sandbox_available: false`（Windows，非 Linux）。
- `build_verified_execution.py --stage`：rc=0，18 个 P0 状态全为 `not_available`，`linux_sandbox_digest=null`、`signed_adr_approvals=null`，无一个 passed；`--promote` 在缺证据时 rc=2 且拒绝写正式文件。
- `release_gate.py`：rc=4（**正确失败关闭**，正式 `verified_execution.json` 不存在）。

## 待权利人决策（非代码缺陷，未擅自修改）
- `LICENSE` 文件为 MIT，`Cargo.toml [workspace.package]` 声明 `MIT OR Apache-2.0`。改为 `MIT` 会缩小授权、补 Apache-2.0 文件会扩大授权，均属权利人决定；已如实记录在 `docs/supply_chain/LICENSE_MATRIX.md` 第 2 节，供用户决策。

## 边界声明
6 个工作包均为受控 Fixture、证据包或计划评估：ADR 全部未签署；未实现 DOM/JS/布局/网络/OS 沙箱；公网保持关闭；56 项群组计划测试仍"未执行"；`verified_execution.json` 不存在。本次不构成浏览器兼容、安全认证或生产放行依据。
