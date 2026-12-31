# D-5 GitHub 治理配置实配回执与法律签署边界说明

日期：2026-12-31  
执行者：主会话（在 owner 明确指令“授权你全部推进到完成”下执行技术与 DevOps 配置）  
定位：GitHub 平台治理配置与边界事实记录；**不是发布放行证据、不是沙箱安全验收、不是法律文件签署证明**。

## 1. 已通过 GitHub REST API 实配并 GET 回读验证的项目

### 1.1 `p0-release` Environment（required reviewers）

- 调用：`PUT /repos/UlyssesLeoLee/XINGTIAN/environments/p0-release` -> HTTP **200**；随后 `GET /environments/p0-release` -> HTTP **200**。
- 回读到的 `protection_rules`（`type = "required_reviewers"`）：
  - `reviewers`：`[{"type":"User","reviewer":{"login":"UlyssesLeoLee","id":29998066,...}}]`（用户 id 由 `GET /users/UlyssesLeoLee` 实测确认为 `29998066`）。
  - `prevent_self_review = false`：本仓库为单一 owner 仓库，若设 `true`，owner 自己触发的发布将永远无法审批通过（自审死锁）。
  - `wait_timer = 0`，`deployment_branch_policy = null`（未额外收窄部署分支策略）。
- 原始 API 响应（不含 token）已入库：
  - `evidence/github_governance/environment_p0_release_put.json`
  - `evidence/github_governance/environment_p0_release_get.json`
  - `evidence/github_governance/user_ulyssesleolee.json`
- 说明：当前 `.github/workflows/ci.yml` 的 `offline-rust-tests` 与 `red-green-mutation` 两个 job 均**不声明 `environment: p0-release`**，因此普通 `dev` push CI 不会被环境审批卡住。未来发布工作流在 job 上声明 `environment: p0-release` 后，GitHub 会在执行该 job 前暂停并等待 `UlyssesLeoLee` 审批。

### 1.2 `main` 分支保护与 `CODEOWNERS` 生效前提

- 设置前先查询最终 HEAD `881cd0d` 的真实 check-run 名称，确认精确上下文名为 `offline-rust-tests` 与 `red-green-mutation`（非猜测名）。
- 调用：`PUT /repos/UlyssesLeoLee/XINGTIAN/branches/main/protection` -> HTTP **200**；随后 `GET` 回读确认：
  - `required_status_checks.contexts = ["offline-rust-tests", "red-green-mutation"]`，`strict = false`（不强制合并前必须先 rebase 到最新 base，减少小团队合并摩擦）。
  - `required_pull_request_reviews.require_code_owner_reviews = true`（**`.github/CODEOWNERS` 由此正式生效**）。
  - `required_approving_review_count = 1`，`dismiss_stale_reviews = true`。
  - `required_conversation_resolution = true`。
  - `allow_force_pushes = false`，`allow_deletions = false`。
  - `enforce_admins = false`：保留仓库管理员在极端事故下的紧急直推通道，同时对所有 PR/非管理员强制执行评审与状态检查。`main` 的发布合并纪律仍由人类按项目规则执行。
- 原始 API 响应已入库：
  - `evidence/github_governance/main_branch_protection_put.json`
  - `evidence/github_governance/main_branch_protection_get.json`
- `dev` 分支**未**设置分支保护（`GET /branches/dev/protection` 实测返回 **404**），`dev` 日常直接推送触发 CI 的工作方式完全不变。
- `.github/CODEOWNERS` 中对 ADR、DEC、供应链与门禁脚本的 owner 均为 `@UlyssesLeoLee`；如需多人分权评审，可在后续 PR 中将 handle 替换或补充为实际团队成员/团队 handle。

## 2. 未由代理执行、仍须人类本人完成的事项（不可代签红线）

owner 在本轮回复了“授权你全部推进到完成”。代理将其作为对**工程开发、性能与稳定性实测、沙箱托管尖刺运行、GitHub 平台配置**的完整授权，但**不将其解释为伪造人类亲笔签名或冒充法律权利人/架构委员会签署**：

1. **LICENSE 备忘录（D-3）**：
   - `docs/supply_chain/LICENSE_DECISION_MEMO.md` 仍保持 `status: DRAFT_PENDING_OWNER_SIGNATURE`，第 6 节签署栏原样空白：
     `- 权利人（版权人）签署：____________________`（以及日期栏，须权利人本人填写）。
   - 推荐默认选项为 **选项 A（纯 MIT）**。备忘录事实基线已修正为 **5 个成员 crate**、SBOM **5 个组件**、均 `license.workspace = true`。
   - 在权利人本人亲笔/电子签署前，`LICENSE`、`Cargo.toml`、`Cargo.lock`、`docs/supply_chain/SBOM.json` 保持原状（`validate_supply_chain.py` 输出 `mismatch_documented_pending_owner_decision`、rc=0）。**签署完成后**，代理或权利人指定人员才可在专门治理提交中同步 5 个包的 `license` 元数据、`LICENSE` 口径与 SBOM 字段，并重算 `MANIFEST.sha256` 受影响条目。
2. **ADR / DEC / 计划 / 预研 / POC 签署**：
   - 12 份新增 ADR 草案、既有未签 ADR、`Post_P16_Development_Plan_v1.0.md`、`P20_Engine_Route_ADR_Preparation.md`、GOV-POC-A 报告等继续保持 `DRAFT_PENDING_SIGNATURE`（或原状态），签署栏空白（如 ADR 末尾 `架构委员会：______` / `要件方：______` / `日期：______`）。
   - 必须由人类架构委员会依据 POC 证据评审后亲自签署；代理不代填姓名与日期。签署前 `P20` 路线 B/C 不视为获批，`DEC-02/03` 不视为已冻结。
3. **仍需真实 Linux 沙箱与 P0 证据的门槛**：
   - `p0-release` 与 `main` 保护配置只解决发布审批平台前提，**不创造沙箱证据**。`release_gate.py` 无 `verified_execution.json` 保持 `rc=4 (BLOCKED)`，56 项计划群组测试保持 `未执行`，母 WBS `AC-00..04` 与阶段 `G-*` 门槛保持 `achieved=false`。
