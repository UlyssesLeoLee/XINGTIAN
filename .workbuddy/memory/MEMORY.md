# XINGTIAN 项目长期约定（受控记忆）

## 协作流程（用户长期指令，持续有效）
- **所有后续任务**：开子代理 + git worktree 并行处理，完后逐个 `git rebase dev` → `git merge --no-ff` 回 `dev`。
- 特性分支保留（不删除），临时 worktree 验证后清理；每个 worktree 必须用本地独立 `CARGO_TARGET_DIR`（共享全局 target 会指纹串扰）。
- rebase 失败不得用 `&&` 链继续 merge，应先判 REBASE_RC；冲突解决后重跑全部验证再合并。
- 合并后主工作区独立复跑验证，不采信子代理自报。

## 治理红线（不可代签/不可放宽）
- ADR / DEC 只能标 `DRAFT_PENDING_SIGNATURE`，签署栏留空，代理不代签。
- 56 项群组计划测试保持“未执行”；不得把 fixture 通过写成兼容/安全验收。
- `release_gate` 无真实沙箱证据保持 rc=4 BLOCKED；P1 完成 ≠ AC-01..04 达成。
- LICENSE(MIT) 与 Cargo.toml(MIT OR Apache-2.0) 不一致属权利人法律决策，代理不擅自改动。

## 质量门
- 交付前：`cargo fmt --check`、`cargo clippy -D warnings`、`cargo test`、WBS 校验器、红绿变异门禁（现 8 项）、`run_all.sh`。
- 基线（2026-12-19 dev `4f9676c`）：156 passed / 0 failed（2 stress ignored），8/8 变异红→绿，Chromium oracle 2/2。
- 新增守卫必须做变异证伪（红 rc=101 → 绿 rc=0）后再固化。

## 文档/证据
- 每轮交付写 `evidence/execution_<date>_*.md`，并更新 WBS 状态列/索引与 README 双语数字。
