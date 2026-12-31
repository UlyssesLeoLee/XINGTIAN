# 人类法律/治理签署对照清单（代理不代签）

日期：2026-12-31  
定位：在 owner 回复“授权你全部推进到完成”后整理的一键对照签署清单。**本清单不构成已签署证明，不代替任何权利人或架构委员会的亲笔/电子签署。**

## 0. 当前全局未签统计

- 合计 **40** 份 `status` 以 `DRAFT` 开头的 Markdown 文件：1 份 LICENSE 权利人备忘录、`docs/adr/` 下 17 份（16 份 ADR + 1 份 DEC 冻结包）、其余计划/WBS/能力矩阵/评估文档 22 份。
- 全部文件签署栏目前保持空白，`LICENSE`、`Cargo.toml`、`Cargo.lock`、`docs/supply_chain/SBOM.json` 未因代理授权而改动。

## 1. 权利人法律决策（1 份，必须先签才能同步元数据）

- 文件：`docs/supply_chain/LICENSE_DECISION_MEMO.md`（当前 `DRAFT_PENDING_OWNER_SIGNATURE`）
  - 签署位置：第 6 节「签署栏」，将 `- 权利人（版权人）签署：____________________` 与日期栏由权利人本人填写/电子签名。
  - 推荐默认决策：**选项 A（纯 MIT）**，把对外授权口径统一为 MIT（与 `LICENSE` 文本一致）。选项 A 对应的事实基线已更新为 5 个成员 crate 与 5 个 SBOM 组件。
  - 建议签署前先由律师复核 F1/F2 授权口径（备忘录原文已注明该建议）。
  - **权利人签署完成后**：才可执行 P17-LICENSE-SYNC 治理提交——同步 5 个成员 crate 的 license 元数据（`license = "MIT"` 或经决策确认的方式）、`docs/supply_chain/SBOM.json` 对应字段、`LICENSE_MATRIX.md`，复跑 `validate_supply_chain.py`、全量测试与 27 校验器，并单独重算 `MANIFEST.sha256` 受影响条目后提交。代理绝不自行预填该同步。

## 2. 架构 ADR / DEC 决策草案（`docs/adr/` 下 17 份）

统一签署栏格式（文件末尾）：`架构委员会：______`、`要件方：______`、`日期：______`。
注意：部分 ADR（如事件循环、隔离、Boa/引擎路线、WPT 非劣基准）上游要求的「POC + 可复现红绿测试」尚未全部齐备。委员会签署时应明确写明是 **批准冻结** 还是 **退回补证/维持不冻结**，不能仅因签名存在就视为技术验收通过；未签或退回前维持 `DRAFT_PENDING_SIGNATURE`。

- `docs/adr/ADR-DD-001-read-footprint.md`
- `docs/adr/ADR-DD-002-effect-permit-fencing.md`
- `docs/adr/ADR-DD-003-fetch-cors-cache-isolation.md`
- `docs/adr/ADR-DD-004-frame-snapshot-consistency.md`
- `docs/adr/ADR-DD-005-accessible-actionability-matrix.md`
- `docs/adr/ADR-DD-006-action-status.md`
- `docs/adr/ADR-DD-007-event-cursor.md`
- `docs/adr/ADR-DD-008-clock-lease.md`
- `docs/adr/ADR-DD-009-composite-fk-ipc-backpressure.md`
- `docs/adr/ADR-DD-010-wpt-benchmark-preregistration.md`
- `docs/adr/ADR-RED-001-event-loop-ownership.md`
- `docs/adr/ADR-RED-002-state-vector-cas-locator.md`
- `docs/adr/ADR-RED-003-page-network-effects.md`
- `docs/adr/ADR-RED-004-isolation.md`
- `docs/adr/ADR-RED-005-playwright-subset.md`
- `docs/adr/ADR-RED-006-benchmark-noninferiority.md`
- `docs/adr/DEC-13-freeze-package.md`

## 3. 计划 / WBS / 能力矩阵 / 评估文档（22 份）

重要工程约束：其中部分文档（例如 `docs/WBS_Phase19_v1.0.md` 的 `status: DRAFT_PENDING_SIGNATURE`）已被对应的 Rust 契约测试作为**字面断言固定**（如 `p19_docs_contract_tests.rs` 断言 markdown 包含该字符串）。因此若 owner/评审人签署并决定将这些文档状态由 `DRAFT_PENDING_SIGNATURE` 改为正式状态，**必须在同一个受控 PR 中同步更新对应契约测试断言并全量复跑 `cargo test --workspace --all-targets`、`run_all.sh` 27 校验器**，不可只改 frontmatter 导致 CI 变红。

- `docs/assessment/ego-lite-capability-alignment.md`
- `docs/assessment/p16-architecture-plugin-cluster-audit.md`
- `docs/design/P15_Competitor_Feature_Matrix_v1.0.md`
- `docs/design/P17_Core_Capabilities_v1.0.md`
- `docs/design/P18_Core_Capabilities_v1.0.md`
- `docs/design/P19_Core_Capabilities_v1.0.md`
- `docs/design/P20_Engine_Route_ADR_Preparation.md`
- `docs/plans/Post_P16_Development_Plan_v1.0.md`
- `docs/WBS_Phase10_v1.0.md`
- `docs/WBS_Phase11_v1.0.md`
- `docs/WBS_Phase13_v1.0.md`
- `docs/WBS_Phase14_v1.0.md`
- `docs/WBS_Phase15_v1.0.md`
- `docs/WBS_Phase16_v1.0.md`
- `docs/WBS_Phase17_v1.0.md`
- `docs/WBS_Phase18_v1.0.md`
- `docs/WBS_Phase19_v1.0.md`
- `docs/WBS_Phase5_v1.0.md`
- `docs/WBS_Phase6_v1.0.md`
- `docs/WBS_Phase7_v1.0.md`
- `docs/WBS_Phase8_v1.0.md`
- `docs/WBS_Phase9_v1.0.md`

## 4. 签署后的验证基线（不可因签署而放宽）

- `test_registry.json` 的 56 项计划群组测试在没有真实执行证据与受控迁移 PR 前仍保持 `未执行`；`tests/results/verified_execution.json` 不手工创建。
- `release_gate.py` 与 `probe_release_readiness.py` 在无真实沙箱/P0 证据时保持 `rc=4 (BLOCKED)`；母 WBS `AC-00..04` 与各阶段 `G-*` 门槛不由代理擅自置 `true`。

