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
- 交付前：`cargo fmt --check`、`cargo clippy -D warnings`、`cargo test`、15 个离线校验器（traceability/WBS 主/P1..P7/supply-chain/SEC v1.1..v1.5）、红绿变异门禁（现 27 项，脚本支持 `package` 字段）、`run_all.sh`。
- 基线（2026-12-25 dev `351b6df`，P7 交付后）：823 passed / 0 failed（40 套件，2 stress ignored），27/27 变异红→绿，Chromium oracle 2/2（仅参考，非兼容结论），15 校验器 rc=0，SEC v1.2 50 场景/66 守卫、v1.3 6 夹具/48 场景/48 守卫、v1.4 3 套件/28 场景/28 守卫、v1.5 3 套件/24 场景/24 守卫，`release_gate` rc=4。
- 新增守卫必须做变异证伪（红 rc=101 → 绿 rc=0）后再固化；P3/P4 只做语义参照夹具；P5/P6/P7 只做本地回环夹具控制台、场景编排展示与批量/会话记录（std-only HTTP + 内嵌 HTML + JSON API，8 个场景，进程内存有界记录非持久化审计），不宣称浏览器兼容、无头浏览器实现或安全验收。`apps/aiweb-console` 无 lib target，`--lib` 不适用，单测走 `--bin` / `--all-targets`。

## 文档/证据
- 每轮交付写 `evidence/execution_<date>_*.md`，并更新 WBS 状态列/索引与 README 双语数字。
