---
document_id: AIPWE-DEC-LIC-001
name: "许可证授权口径决策备忘录（License Decision Memo）"
version: 1.0.0
status: DRAFT_PENDING_OWNER_SIGNATURE
date: 2026-12-19
language: zh-CN
---

# 许可证授权口径决策备忘录（AIPWE-DEC-LIC-001）

## 1. 定位声明

1. 本备忘录是**决策材料**，用于把仓库内已存在的许可证口径差异如实呈报给权利人（版权人），并列示可选处理方案及其代价；**本文件不构成法律意见**。
2. 在权利人签署本备忘录之前，`LICENSE`、`Cargo.toml`、`docs/supply_chain/SBOM.json`、`docs/supply_chain/LICENSE_MATRIX.md` 等文件**一律保持现状**。
3. 研发/代理**不得代签、不得擅自改动授权口径**；本文件中出现的任何“建议值”均为待权利人批准的提案，**未执行**。
4. 本文件状态为 `DRAFT_PENDING_OWNER_SIGNATURE`，**不得被引用为已签署或已生效**。
5. 授权口径的最终选择属于权利人的法律决策；建议在对外发布或对外授权前，由权利人（必要时会同律师）复核本备忘录第 4、5 节。

## 2. 事实基线

以下事实均已在当前分支的仓库文件中直接核对（本备忘录编写时未修改任何既有文件）：

| # | 对象 | 位置（文件 → 行/字段） | 实际值 | 备注 |
|---|---|---|---|---|
| F1 | 根许可文本 `LICENSE` | `LICENSE:1`、`LICENSE:3` | 第 1 行为 `MIT License`；第 3 行为 `Copyright (c) 2026 Ulysses Leo Lee` | 仓库中**仅有** MIT 许可全文，没有 Apache-2.0 许可文本（无 `LICENSE-APACHE` 等文件） |
| F2 | workspace 元数据许可声明 | `Cargo.toml:8`（`[workspace.package]` 段 `license` 字段） | `license = "MIT OR Apache-2.0"` | 与 `LICENSE` 文本不一致 |
| F3 | 成员 crate 许可继承 | `crates/aiweb-core/Cargo.toml`、`apps/aiwebctl/Cargo.toml`、`apps/aiweb-console/Cargo.toml`、`apps/aiweb-headed/Cargo.toml`、`apps/aiweb-ego/Cargo.toml` 共 5 个 `[package]` 段均为 `license.workspace = true` | 5 个成员 crate 均继承 workspace 声明，即 `MIT OR Apache-2.0` | 5 个 workspace 成员 crate 均未写独立许可声明 |
| F4 | 锁文件依赖集合 | `Cargo.lock` 全部 `[[package]]` 块 | 恰含 `aiweb-core`、`aiwebctl`、`aiweb-console`、`aiweb-headed`、`aiweb-ego` 这 5 个 `0.1.0` 工作区包；**无任何 `source =` 字段** | 即零第三方 crate 依赖，无传递许可 |
| F5 | 供应链清单 `SBOM.json` | `docs/supply_chain/SBOM.json` → `schema`、`workspace.workspace_package_license_declaration`、`components[].name`、`components[].license`、`third_party_crates` | `schema` = `aiweb-sbom/v1`；`workspace_package_license_declaration` = `MIT OR Apache-2.0`；`components` 实际已列 `aiweb-core`、`aiwebctl`、`aiweb-console`、`aiweb-headed`、`aiweb-ego` 5 个组件（均 `0.1.0`），各自 `license` 均为 `MIT OR Apache-2.0`；`third_party_crates` = `[]` | 当前 SBOM 实际组件列表已含全部 5 个 workspace 包（原备忘录“2 个组件”为过时事实描述，本次仅修正备忘录事实记录，未改动 SBOM 文件本身）；清单仍如实反映元数据声明，未消除与 `LICENSE` 文本的差异 |
| F6 | 差异的既有记录 | `docs/supply_chain/LICENSE_MATRIX.md` 第 2 节「项目自身 LICENSE」 | 已如实写明“文件层面仅 MIT、清单层面声明 MIT OR Apache-2.0 双许可”的差异，并注明“此项属于待办” | 该矩阵明确不做事后推测性修正，将差异留给权利人决策 |

> **LAWYER 复核建议**：F1 与 F2/F3/F5 的差异属于对外授权口径的法律问题，而非工程缺陷。建议权利人在签署前（尤其是首次对外发布、对外授权或接受外部贡献前）请律师复核本备忘录及所选方案的表述；本备忘录不替代法律意见。

## 3. 风险说明

在当前“文件为 MIT、元数据/清单为 MIT OR Apache-2.0”的并存状态下，存在以下风险：

1. **对外授权口径歧义**：下游使用者从 `LICENSE` 读取到的是纯 MIT 授权；从 `Cargo.toml`、`SBOM.json`、crate 元数据读取到的是 `MIT OR Apache-2.0` 双许可。二者在法律含义上并不等价，可能导致下游合规人员无法确定实际可依赖的授权条款。
2. **专利授权条款差异**：Apache-2.0 含有明确的专利授权与专利诉讼终止条款，MIT 不含专利条款。声明 `MIT OR Apache-2.0` 会让部分下游认为可以从 Apache-2.0 路径获得明示专利授权，但仓库中并不存在 Apache-2.0 许可文本，也未随发行物附带其全文，该合理预期**无法兑现**。
3. **对下游使用者的影响**：采用“选择 MIT 即可”的下游通常不受影响；但需要 Apache-2.0 专利条款、或按声明做自动化合规扫描（如比对 crate 元数据与随附许可文件）的下游会报出“声明双许可但缺少 Apache-2.0 文本”的告警，增加其复核成本，甚至被其内部流程阻断。
4. **对 SBOM 的影响**：`SBOM.json` 中组件 `license` 与 workspace 声明一致地写着 `MIT OR Apache-2.0`，但该字段来源于不完整的元数据，而非实际存在的许可文本。对外交付 SBOM 时，清单与随附许可文件不自洽，会削弱 SBOM 的可信度。
5. **对发布产物的影响**：crate 打包/发布于 crates.io 时会带上 `Cargo.toml` 中的 `license = "MIT OR Apache-2.0"` 元数据；若不同时提供 `LICENSE-APACHE`，发布物即处于“声明双许可但只给 MIT 文本”的不完整状态。二进制发行物同理：需要向接收方附上所选许可的全文与版权声明。
6. **漂移扩大风险**：在差异未收敛前，任何新增 crate、README 声明或第三方组件审查，都可能各自引用不同口径，使不一致扩散；第三方组件一旦引入（DEC-03 之后），许可兼容性判断也必须以明确的项目授权口径为前提。

> **LAWYER 复核建议**：若选择双许可（选项 B），应由律师/权利人确认 `LICENSE-APACHE` 全文的版本（Apache License 2.0）与版权行格式，以及是否需要在 `README` 中补充双许可说明。

## 4. 可选方案对照

> 下表“需改文件清单”中的字段值均为**建议值，未执行**；所有改动须待权利人签署本备忘录后，由权利人指定的人员实施。各选项均不改变“零第三方 crate”的事实。

| 维度 | 选项 A：统一为 MIT | 选项 B：统一为 MIT OR Apache-2.0 | 选项 C：维持现状 + 显式声明差异 |
|---|---|---|---|
| 核心做法 | 以现有 `LICENSE` 文本为准，将元数据与清单收敛为 `MIT` | 以元数据为准，补齐 Apache-2.0 文本并由权利人确认，保留 MIT 文本 | 不改任何许可文件，仅在 `README` / `SBOM` 中显式写明差异与适用口径 |
| 需改文件清单（建议值，未执行） | ① `Cargo.toml:8`：`license = "MIT"`（5 个 workspace 成员 crate 均通过 `license.workspace = true` 自动继承，无需改成员 `Cargo.toml`）；② `docs/supply_chain/SBOM.json`：`workspace.workspace_package_license_declaration` 改为 `MIT`，`components[0]`–`components[4]`（全部 5 个组件）的 `license` 改为 `MIT`，`generated` 字段按实际重新登记；③ `docs/supply_chain/LICENSE_MATRIX.md`：第 1、2 节更新为“文件与元数据一致为 MIT”，移除/关闭差异待办；④ 视需要更新 `README.md` / `README.zh-CN.md` 的许可说明（当前未记载许可）；⑤ `LICENSE` 文本**不动**，也无需新增 `LICENSE-APACHE` | ① 由权利人提供并经律师确认 `LICENSE-APACHE`（Apache License 2.0 全文，含版权行）；② 处置现有根 `LICENSE`：保留 MIT 全文并（建议）明确文件名/内容为 MIT 部分（如重命名为 `LICENSE-MIT` **或**保留 `LICENSE` 并在 `LICENSE` 内加双许可说明——具体方式由权利人决定）；③ `Cargo.toml:8` 保持 `license = "MIT OR Apache-2.0"`（无需改动）；④ `docs/supply_chain/SBOM.json`：`components`、`workspace` 声明保持双许可，补充实际许可文件存在性的说明并重新登记 `generated`；⑤ `docs/supply_chain/LICENSE_MATRIX.md`：第 2 节改为“双许可文件与元数据一致”；⑥ 视需要更新 `README.md` / `README.zh-CN.md` 的许可说明 | ① `README.md` / `README.zh-CN.md`：新增“License”章节，写明“仓库根 `LICENSE` 为 MIT；`Cargo.toml`/`SBOM.json` 元数据声明为 MIT OR Apache-2.0，当前尚无 Apache-2.0 文本，差异待权利人决策”；② `docs/supply_chain/SBOM.json`：在 `notes` 中补充该差异与待决策状态，并重新登记 `generated`；③ `docs/supply_chain/LICENSE_MATRIX.md` 第 2 节补充指向本备忘录 `AIPWE-DEC-LIC-001` 的链接；④ `LICENSE`、`Cargo.toml` 不动 |
| 优点 | 改动最小、与现有 `LICENSE` 文本完全一致；下游无歧义；不引入新的法律文本；SBOM 与打包元数据自洽 | 保留 `MIT OR Apache-2.0` 双许可的生态惯例，提供明确的 Apache-2.0 专利授权路径，对需要专利条款的下游/企业更友好；元数据与 crate 声明无需改动 | 不触碰任何授权实质，决策可延后；差异已被如实记录 |
| 代价 / 风险 | 放弃 Apache-2.0 的明示专利授权条款；需在权利人批准后改 `Cargo.toml` 与清单（属于元数据变更） | 权利人必须提供并确认 Apache-2.0 全文与版权行（**代理不代写全文**）；需处理 `LICENSE` 与 `LICENSE-APACHE` 的命名/共存；发布与打包配置需确保两份文本随产物分发；改动面比 A 大 | **口径歧义持续存在**：对外仍是“文件 MIT vs 元数据双许可”，下游合规扫描仍会告警，专利授权预期仍未兑现；每新增 crate/文档都要重复解释；问题被推迟而非解决 |
| 推荐度 | ★★★★☆（若权利人希望与现有 `LICENSE` 文本一致、最小变更，**推荐**） | ★★★★☆（若权利人希望保留明确专利授权、采用 Rust 生态常见的双许可，**推荐**，前提是权利人提供并确认 Apache-2.0 全文） | ★☆☆☆☆（**不推荐**：仅作为决策前的过渡状态，不应作为长期方案） |

补充说明：

- **选项 A** 与 **选项 B** 都能消除差异，区别只在权利人想给出“纯 MIT”还是“MIT 或 Apache-2.0”的对外口径，属于法律与商业判断。
- **选项 B** 中 `LICENSE-APACHE` 的全文必须由权利人提供/确认后入库，代理只记录需求清单，不代写、不生成许可正文。
- 任何选项实施后，应同步更新 `tests/scripts/validate_supply_chain.py` 的期望状态（当前脚本在差异存在且本备忘录留空待签时判定为 `mismatch_documented_pending_owner_decision`；一旦收敛为 `MIT` 应输出 `consistent`）。

## 5. 建议

以下为**条件式建议**，不代替权利人决策：

1. 若权利人希望**保留明确的专利授权条款**、并与 Rust 生态常见的双许可实践保持一致 → 建议选择 **选项 B**，前提是权利人提供并经律师确认 `LICENSE-APACHE`（Apache-2.0 全文）与版权行，同时保留 MIT 文本。
2. 若权利人希望**最小变更、与当前仓库中已存在的 `LICENSE`（MIT）文本保持一致**、避免新增法律文本与发布配置调整 → 建议选择 **选项 A**，将 `Cargo.toml` 的 `license` 及 `SBOM.json`、`LICENSE_MATRIX.md` 收敛为 `MIT`。
3. **不建议选择选项 C** 作为长期方案：它保留了对外口径歧义与下游合规复核成本，只适合在权利人尚未决定前的过渡期继续如实记录。
4. 无论选择 A 或 B，均建议在首次对外发布/对外授权前完成，并由权利人签署下方签署栏；最终方案由**权利人拍板**。

## 6. 签署栏

本栏在权利人签署前必须保持空白；代理不代签、不预填日期。

- 权利人（版权人）签署：____________________
- 日期：__________

所选方案（由权利人填写，A / B / C）：__________

## 7. 状态声明

本文件当前状态为 `DRAFT_PENDING_OWNER_SIGNATURE`，**不得被引用为已签署或已生效**。在权利人完成第 6 节签署之前，本文件仅作为待决策材料存在，第 4 节中的所有改动建议均未执行，仓库授权口径以现状（`LICENSE` 为 MIT、元数据声明为 `MIT OR Apache-2.0`）为准。
