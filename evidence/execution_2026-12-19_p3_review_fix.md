# P3 评审修订执行证据 — 归档与复跑记录

- 文档 ID：`AIPWE-EVIDENCE-2026-12-19-P3-REVIEW-FIX`
- run_id：`20261220T021924Z`（UTC；本地日期 2026-12-19 PST）
- timestamp_utc：`2026-12-20T02:19:24Z`
- source SHA（验证开始时 `dev` HEAD，工作区 clean）：`7840d4ee3d229777162a85aedb2838bc39e0b3a3`
- environment digest SHA-256：`bfd9594afe7c9c1ae3b13205fb4bfa7a8050615c0443090e4458967d6bc8b21c`
- 环境 / 工具链：
  - OS：`Windows-11-10.0.26300-SP0`
  - Python：`3.13.14`
  - rustc：`rustc 1.100.1 (20ddd0171 2026-11-25)`
  - cargo：`cargo 1.100.1 (3acc79c0c 2026-11-05)`
  - git：`git 2.55.0.windows.3`
- 隔离 target：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/main`
- 日志目录：`evidence/logs/2026-12-19_p3_review_fix/`（原始日志自只读来源 `F:/XINGTIAN/evidence/logs/2026-12-19_p3_review_fix/` 逐字节复制，SHA-256 见 §3）
- 时间：本地 2026-12-19（PST） / `2026-12-20T02:19:24Z`（UTC）
- 关联基线：`evidence/execution_2026-12-19_p3_parallel.md`（P3 初版批次记录）

> **性质声明**：本文件记录的是**受控进程内夹具的验证复跑与文档修订**。
> 它**不是**协议一致性证据（未实现 A2A 协议），**不是**浏览器兼容/引擎正确性证据（无真实 DOM/JS/渲染/网络），**不是**安全验收证据（无沙箱、无真实权限隔离），**不是**竞品对等或性能证据，**不是**真实 Linux 沙箱证据。
> 所有 ADR/DEC 与 LICENSE 决策**仍未签署**；56 项群组计划测试逐项保持**未执行**；G-P3-1..4 与 M1..M4 门槛保持**未达成**；`release_gate.py` 返回 **rc=4（BLOCKED）**；`tests/results/verified_execution.json` **不存在**。不得以本文件或任何夹具测试成功替代真实沙箱执行证据。

## 1. 评审反馈解决清单（覆盖整改结果）

### 1.1 Standards 硬项

- **验证数字同步**：`experience.rs` 单测数为 **9**（P3 新增单测合计仍为 **70**，即 70 单测 + 66 集成/红测 = 136 项 P3 新增）；全量验证数字同步为 **376 passed / 0 failed / 2 ignored**（180 单测 + 196 集成/红测；2 项既有 stress fixture 按设计 ignored，不计入 ST）。
- **模块边界文档补全**：7 个 P3 模块（`agent_card`、`a2a_task`、`handoff`、`context_budget`、`observation_ref`、`page_ownership`、`experience`）均补齐边界声明（语义参照 ≠ 协议实现；`page_ownership` 页面分组 ≠ 账号/Cookie/会话隔离；`context_budget` 的 token 为调用方提供的抽象单位；无网络/沙箱/持久化）。
- **证据元数据补记**：完整执行元数据（run_id、source SHA、environment digest、环境/工具链、隔离 target、真实 rc 与日志 SHA-256）补记于本文件；旧 P3 证据 `evidence/execution_2026-12-19_p3_parallel.md` 加修订说明并指向本文件，不补造初版未落盘的日志。
- **SEC v1.2 校验器强化**：`tests/scripts/validate_sec_catalog_v12.py` 对 `SEC_Negative_Catalog_v1.0.md`（`AIPWE-SEC-CAT-001`）与 `v1.1.md`（`AIPWE-SEC-CAT-002`）做**整文件 SHA-256** 校验，并以完整语义短语做**强锚点**校验；已执行**负向自检**（见 §2）。
- **文档同步**：`docs/WBS_v1.0.md` §11.2 同步为 376 / WP-3.01 / WP-8.03；WBS 索引/测试注册表/`README.md` 与 `README.zh-CN.md` 同步 8 个校验器列表与当前工具链版本（cargo 1.100.1 / rustc 1.100.1）；`handoff_reason` 相关命名/描述修正；主 WBS 工作包排序明确为**字典序**而非 SemVer。

### 1.2 代码坏味与质量项

已处理：
- `observation_ref`：record 去重。
- `context_budget`：抽取 pin/unpin helper；`compact()` 改为直接返回 `CompactionReport`。
- `handoff`：`guard` / `next_epoch` 收敛为私有辅助函数。
- `page_ownership`：抽取 helper，并移除冗余的 protected 条件。
- `experience`：移除不可达错误分支。
- 测试辅助命名整理；红测重命名为 `red_p3_07_duplicate_params_and_blank_steps_rejected`。
- `find_by_skill` 补充字典序说明（与主 WBS 排序说明一致）。

经评审核对**保留**的合理判断：
- `AgentCard::new` 9 个参数：为 P3 已文档化的构造函数 API，保留。
- `observation_ref` 的双 `u64` 公共 API：保持不变。
- 各模块不共享内部工具：遵守 WBS 模块依赖约束。
- `A2aTask::is_terminal`：因红绿门禁变异需要精确匹配，保留。
- `provide_input` 前置 `state != InputRequired` 检查：经核对转移表允许 `Submitted → Working` 供 `start` 使用，删除该检查会让 `Submitted` 状态下的 `provide_input` 误成功，故**保留，不可删除**。

### 1.3 Spec 项

- `normalize_domain` 拒绝含查询串 `?` 的域，并在既有单测与红测 `red_p3_07_wildcard_and_malformed_domain_rejected` 中补充断言（见 §2 变异证伪）。
- SEC 负例目录 v1.2 新增 `P3-SEC-05-08` 场景，引用 `red_p3_05_pages_are_isolated`；统计为 **7 个 P3 夹具 / 50 条场景 / 66 个去重守卫测试**。校验器输出：`OK: SEC negative catalog v1.2 covers 7 P3 fixtures, 50 scenarios, 66 distinct guard tests, all resolved`。
- 同步更新 `SEC_Negative_Catalog_v1.2.md`、`docs/WBS_v1.0.md`、P3 索引、测试注册表与 README（双语）。
- 主 WBS 排序说明修正为字典序非 SemVer。

### 1.4 仍保留的红线

- 无真实 A2A 协议（无 HTTP/JSON-RPC/SSE/Webhook/注册中心）；无真实 DOM/JS/布局/渲染/网络；无 OS 沙箱；无持久化存储；无分词器。
- 未实现真实 Chrome 兼容浏览器或原生 Playwright Driver；`security.rs` 仍为进程内模拟授权。
- `LICENSE` 与 `Cargo.toml` 未改动；LICENSE 文本（MIT）与声明（`MIT OR Apache-2.0`）差异仍记录于 `docs/supply_chain/LICENSE_DECISION_MEMO.md`，等待权利人决策。
- ADR/DEC 与 LICENSE 决策全部未签署；56 项群组计划测试保持“未执行”；G-P3-1..4 `achieved=false`。

## 2. 验证矩阵表

所有命令均在 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/main` 下、基于 source SHA `7840d4ee3d229777162a85aedb2838bc39e0b3a3` 执行；真实退出码见 `statuses.txt`。

| 项目 | 命令（摘要） | 日志（相对路径） | rc | 结果 / 摘要 |
|---|---|---|---|---|
| 格式检查 | `cargo fmt --all -- --check` | `evidence/logs/2026-12-19_p3_review_fix/fmt.log` | 0 | 通过（日志为空文件） |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | `evidence/logs/2026-12-19_p3_review_fix/clippy.log` | 0 | 通过（`Finished dev profile ... in 0.20s`，无告警） |
| 全量测试 | `cargo test --workspace --all-targets` | `evidence/logs/2026-12-19_p3_review_fix/test.log`、`test_summary.txt` | 0 | `passed=376 failed=0 ignored=2`（180 单测 + 196 集成/红测；2 项 stress fixture 按设计 ignored） |
| 追踪矩阵校验器 | `python3 tests/scripts/validate_traceability.py` | `evidence/logs/2026-12-19_p3_review_fix/validators.log` | 0 | `OK: 157 requirements, 81 controls, 34 inherited + 22 red cases, all unexecuted; paths resolved` |
| 主 WBS 校验器 | `python3 tests/scripts/validate_wbs.py` | 同上 | 0 | `OK: 44 work packages, 5 milestones, ids consistent with WBS md; no unsourced completion claims` |
| P1 WBS 校验器 | `python3 tests/scripts/validate_wbs_phase1.py` | 同上 | 0 | `OK: 13 P1 work packages, 4 gates; ids/parents/decisions consistent; no unsourced completion claims` |
| P2 WBS 校验器 | `python3 tests/scripts/validate_wbs_phase2.py` | 同上 | 0 | `OK: 8 P2 work packages, 4 gates; ids/parents/decisions consistent; no unsourced completion claims` |
| P3 WBS 校验器 | `python3 tests/scripts/validate_wbs_phase3.py` | 同上 | 0 | `OK: 10 P3 work packages, 4 gates; ids/parents/decisions consistent; no unsourced completion claims` |
| 供应链校验器 | `python3 tests/scripts/validate_supply_chain.py` | 同上 | 0 | `OK: supply chain consistent; 2 workspace packages, 0 third-party crates; license_consistency=mismatch_documented_pending_owner_decision` |
| SEC 目录 v1.1 校验器 | `python3 tests/scripts/validate_sec_catalog.py` | 同上 | 0 | `OK: SEC negative catalog v1.1 covers 5 P2 fixtures, 50 scenarios, 50 distinct guard tests, all resolved` |
| SEC 目录 v1.2 校验器 | `python3 tests/scripts/validate_sec_catalog_v12.py` | 同上 | 0 | `OK: SEC negative catalog v1.2 covers 7 P3 fixtures, 50 scenarios, 66 distinct guard tests, all resolved` |
| 变异证伪（查询串守卫） | 临时移除 `experience.rs` 的 `trimmed.contains('?')` 条件后 `cargo test -p aiweb-core --test experience_regressions red_p3_07_wildcard_and_malformed_domain_rejected` | `evidence/logs/2026-12-19_p3_review_fix/mutation_query_string.log` | 101（红）；恢复后 0 | 断言失败：`left: Ok("example.com?x=1")`，`right: Err(InvalidPrecondition)`；恢复后 `test red_p3_07_wildcard_and_malformed_domain_rejected ... ok`，`source_clean_after_restore_rc=0` |
| 校验器负向自检（摘要篡改） | 临时在 `SEC_Negative_Catalog_v1.0.md` 末尾追加换行 → `python3 tests/scripts/validate_sec_catalog_v12.py` | `evidence/logs/2026-12-19_p3_review_fix/validator_negative_digest.log` | 1（篡改）；恢复后 0 | 输出 `FAIL: v1.0 catalog SHA-256 mismatch ... expected 3a8f7a...518f5d, got 2adb02...7d5b2...`（完整：expected `3a8f7a735b18af81ddf744505e9eb81aa505753956df6923d78041dc5c518f5d`，got `2adb02b56ebdd5b42fc2b7f6fb6ef3b932d1abad6385e32092aad8ebbcfd5b97`）；恢复后 rc=0（`OK: SEC negative catalog v1.2 ...`），`v10_clean_after_restore_rc=0` |
| 红绿变异门禁 | `python3 tests/scripts/run_red_green_gate.py` | `evidence/logs/2026-12-19_p3_review_fix/red_green_gate.log` | 0 | **15/15 PASS**；`tests/results/red_green_matrix.json` 15 条、`all_passed=true`、`date=2026-12-19`；red 全 `test_failed`（rc=101）、green baseline/restored 全 `ok`（rc=0）；`attempts` 合计 45（每条 3 步均 1 次尝试，无 infra 重试） |
| 统一入口 | `bash tests/scripts/run_all.sh` | `evidence/logs/2026-12-19_p3_review_fix/run_all.log` | 0 | fmt + 全量测试 + clippy + 8 个校验器全部通过（Chromium oracle skipped：`Set RUN_BROWSER_ORACLE=1 to run separately (NOT native compatibility)`） |
| 发布门禁 | `python3 tests/scripts/release_gate.py` | `evidence/logs/2026-12-19_p3_review_fix/release_gate.log` | 4 | `BLOCKED: no verified_execution.json from actual native Linux sandbox test run`（`tests/results/verified_execution.json` 仍不存在） |

`statuses.txt` 逐项真实 rc：`fmt_rc=0; clippy_rc=0; test_rc=0; validator_validate_traceability.py_rc=0; validator_validate_wbs.py_rc=0; validator_validate_wbs_phase1.py_rc=0; validator_validate_wbs_phase2.py_rc=0; validator_validate_wbs_phase3.py_rc=0; validator_validate_supply_chain.py_rc=0; validator_validate_sec_catalog.py_rc=0; validator_validate_sec_catalog_v12.py_rc=0; mutation_red_rc=101; mutation_green_rc=0; source_clean_after_restore_rc=0; validator_digest_tamper_rc=1; validator_digest_restored_rc=0; v10_clean_after_restore_rc=0; red_green_gate_rc=0; run_all_rc=0; release_gate_rc=4`。

## 3. 日志清单与 SHA-256

目录：`evidence/logs/2026-12-19_p3_review_fix/`（12 个文件，均自只读源逐字节复制，提交前已用 `sha256sum` 核对一致）。

| 文件 | 字节数 | SHA-256 |
|---|---|---|
| `clippy.log` | 72 | `732186322402325172940531d8d6d7cfac85dc902585b2bef6715ad6839dacfd` |
| `environment.txt` | 409 | `a77f1e1415a3b9c84c7cb239a3863997c9e0db3caed5773fddb5d5d9ba303f0d` |
| `fmt.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `mutation_query_string.log` | 1658 | `d609fa0bc7493a22c70fa13db36e28ae48c4db1234eaa3da159e82e79b913025` |
| `red_green_gate.log` | 2463 | `9c9169893647a2d9f9bc85b2dd4801270fad35f5c2bc0c662dcb9bf90a934c6e` |
| `release_gate.log` | 79 | `920e23dbf069182291c31a0502e81dbe6f72316e8dbf088d39bab05f606d9bcc` |
| `run_all.log` | 33450 | `88a2905a5f49eb8b19a828740eff1bad298ad1d0cd5b925d2628a3939774d35a` |
| `statuses.txt` | 550 | `71e3445b2243a9093f76f4bbe5d3b940919726381d420f1b24cb6183587d9769` |
| `test.log` | 31472 | `4a2efbef6de7e1b763cb730a5e287814da41a58cf7f223d929c9b5bd3b17819d` |
| `test_summary.txt` | 31 | `d808c59a59a374537b9c14d6a8be093dea203fb409100f6e24560f5574c6efb8` |
| `validator_negative_digest.log` | 510 | `05d0e69b53abe42bda3c663bb82c309e3da1c512f6428e8b4c436b14e29bfcb2` |
| `validators.log` | 1859 | `a1df42f4f473083f06e2d128ef68322df01b5083432126dbe889637f61e02c40` |

核对命令：`cd evidence/logs/2026-12-19_p3_review_fix && sha256sum *`，与上表及源目录逐项一致。

## 4. 复现步骤

在 source SHA `7840d4ee3d229777162a85aedb2838bc39e0b3a3` 的干净工作区、设置隔离 target 后执行（本归档提交本身不重跑 cargo）：

```bash
export CARGO_TARGET_DIR=F:/XINGTIAN_wt/_targets/main

# 0. 确认基线
git rev-parse HEAD && git status --porcelain

# 1. 格式 / 静态检查 / 全量测试
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets      # 期望 passed=376 failed=0 ignored=2

# 2. 8 个离线校验器（均应 rc=0）
python3 tests/scripts/validate_traceability.py
python3 tests/scripts/validate_wbs.py
python3 tests/scripts/validate_wbs_phase1.py
python3 tests/scripts/validate_wbs_phase2.py
python3 tests/scripts/validate_wbs_phase3.py
python3 tests/scripts/validate_supply_chain.py
python3 tests/scripts/validate_sec_catalog.py
python3 tests/scripts/validate_sec_catalog_v12.py

# 3. 统一入口（fmt + 测试 + clippy + 8 校验器）
bash tests/scripts/run_all.sh

# 4. 红绿变异门禁（15/15，rc=0；会写 tests/results/red_green_matrix.json）
python3 tests/scripts/run_red_green_gate.py

# 5. 发布门禁（预期 rc=4：verified_execution.json 不存在）
python3 tests/scripts/release_gate.py
```

- 变异证伪复现：临时移除 `crates/aiweb-core/src/experience.rs` 中 `normalize_domain` 的 `trimmed.contains('?')` 拒绝条件，执行 `cargo test -p aiweb-core --test experience_regressions red_p3_07_wildcard_and_malformed_domain_rejected` 应 rc=101（断言失败 `left: Ok("example.com?x=1")` / `right: Err(InvalidPrecondition)`）；恢复后 rc=0 且 `git status` 干净（`source_clean_after_restore_rc=0`）。
- 校验器负向自检复现：临时在 `docs/design/SEC_Negative_Catalog_v1.0.md` 末尾追加一个换行，`python3 tests/scripts/validate_sec_catalog_v12.py` 应 rc=1 并报 v1.0 SHA-256 mismatch；恢复后 rc=0 且文件字节还原（`v10_clean_after_restore_rc=0`）。
- **重要**：`tests/results/verified_execution.json` 仍缺失，因此 `release_gate.py` 保持 rc=4（BLOCKED）是**预期且正确**的结果；不得通过伪造该文件或放宽门禁来“变绿”。

## 5. 后续与边界声明

- 本次修订仅涉及代码坏味整理、文档一致性与校验器加固；**没有**新增真实浏览器引擎、A2A 协议栈、DOM/JS 执行、出站网络、OS 沙箱、持久化或性能能力。
- 现有全部“通过”仅属于受控进程内夹具级别；不构成需求覆盖、协议一致性、浏览器兼容、安全验收或竞品对等结论。
- 进入下一阶段的前置条件不变：真实 Linux 沙箱环境、ADR/DEC 与需求变更正式签署、真实沙箱运行生成 `verified_execution.json`；在此之前发布门禁保持 BLOCKED（rc=4），56 项群组计划测试保持“未执行”，LICENSE 决策仍待权利人签署。
