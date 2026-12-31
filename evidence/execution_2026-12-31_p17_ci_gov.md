# P17-04 CI 并行提速与治理加固执行证据（2026-12-31）

- Worktree：`F:/XINGTIAN_wt/p17-ci-gov`（严禁触碰主工作区 `F:/XINGTIAN`）
- 分支：`wp-p17-ci-gov-hardening`，基线 dev `054a4b9cbd5401f8b07a460dbe1a2c0dbaddb88d`
- 独立 Cargo target：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p17-ci-gov`，cargo 均 `--offline`
- 提交拆分：Commit 1（P17-04a，仅 `.github/workflows/ci.yml`）=`40785275ed6d626d3a17fdf52938f3b64b2090bf`；Commit 2（P17-04b + LICENSE 备忘录事实基线）在本分支随后单独提交（SHA 见 git log）。不 push。

## 1. P17-04a CI 双 job 并行与缓存隔离

保留 `name: AIWEB controlled-POC CI` 与 `on: [push, pull_request, workflow_dispatch]`，`dtolnay/rust-toolchain@stable`（components `rustfmt, clippy`）与 `permissions: { contents: read }`：

- `offline-rust-tests`（`ubuntu-latest`，`timeout-minutes: 45`）：仅运行 `bash tests/scripts/run_all.sh`（`run_all.sh` 内部逻辑原样未动）；job 级 `env.CARGO_TARGET_DIR=target/ci-offline`（位于已被 `/target/` 忽略的目录下且不与默认开发 `target` 混用），`actions/cache@v4` path=`target/ci-offline`，key=`offline-rust-tests-${{ runner.os }}-${{ hashFiles('Cargo.lock') }}`；保留原 `aiweb-test-plan`（`test_registry.json`，`if: always()`）归档。
- `red-green-mutation`（`ubuntu-latest`，`timeout-minutes: 60`）：运行 `python3 tests/scripts/run_red_green_gate.py`；`run_red_green_gate.py` 内部将 `CARGO_TARGET_DIR` 固定为 `<root>/.mutation_target`（已被 `.gitignore` 忽略），故 `actions/cache@v4` path=`.mutation_target`，key=`red-green-mutation-${{ runner.os }}-${{ hashFiles('Cargo.lock') }}`；成功后以 `actions/upload-artifact@v4` 上传 `tests/results/red_green_matrix.json` 至独立 artifact `red-green-matrix-${{ github.run_id }}`（`if-no-files-found: error`），只归档、不回写仓库。
- 两个 job 的缓存目录与 key 前缀完全隔离，key 均含 job 标识、`runner.os` 与 `Cargo.lock` hash。无 PyYAML 环境，采用 Python 结构检查（无 tab、缩进为 2 的倍数、job 顶层键恰为上述两项）通过，人工核对 YAML 缩进。

## 2. P17-04b 门禁与探针加固

### `release_gate.py`

- 新增 `evaluate_gate(root, expected_sha=None) -> (rc, report)` 纯函数与 `main()` 分离；CLI 保持无参默认脚本仓库根（兼容 `run_native_security_gate.sh` 等无参调用），新增可选 `--root`、`--expected-code-sha`。全仓 grep 确认原有调用方均不传位置参数。
- 强制对照 `schemas/verified_execution.schema.json` `required` 全字段、`additionalProperties: false` 与每 case 必填 `state/evidence/executed_at`；`code_sha` 须为 40 位 hex 且等于期望 HEAD（缺省 `git -C <root> rev-parse HEAD`，非 git root 且未传 `--expected-code-sha` 时 `rc=4`）；`environment_digest`/`linux_sandbox_digest` 须为 64 位 hex 且非退化重复 nibble、拒绝占位黑名单（`ok`/`pending`/`todo`/`test` 等）。
- `signed_adr_approvals` 拒绝占位串并要求可核验 ADR/批准文件引用：路径防目录穿越（resolve 后必须位于 `--root` 内）、文件存在、不含 `DRAFT_PENDING` 且签署/日期行无下划线空白；ADR ID 引用解析到 `docs/adr`/`docs/assessment` 下实际文件。18 个 P0 用例全部 `passed`，`evidence` 非占位且对应 root 内文件真实存在，`executed_at` 为非占位 UTC 时间戳。
- 输出 JSON 含 `verdict`、`rc`、`reasons` 及明确声明（合成 fixture 测试通过只证明脚本逻辑，非出关证据）；任何失败返回 `rc=4`。当前真实仓库无参运行实测 `rc=4`，未创建 `tests/results/verified_execution.json`。

### `probe_release_readiness.py` 前后对比

- 修正前基线：在真实仓库 `rc=4`、`verdict="BLOCKED"`（末尾硬编码 `"verdict": "BLOCKED"` 与恒 `return 4`）；`:266` 只匹配 `"未冻结前不得实现真实 DOM/JS/布局"` 原句；扫描把无签署栏的审计报告 `p16-architecture-plugin-cluster-audit.md` 误判为未签 ADR，同时漏扫 `DEC-05-memo.md` 与 `LICENSE_DECISION_MEMO.md` 的自身签署栏；输出 `8 unsigned ADR/DEC drafts or assessment docs (5 in docs/adr, 3 in docs/assessment)`。
- 修正后分类扫描：
  - `formal_adr_dec`：`docs/adr/*.md` 与 `DEC-*-poc-protocol.md`（含 `DEC-02-03-poc-protocol.md`），检查 status 非草案/未冻结、无 `DRAFT_PENDING`、签署表/签署行非空且无下划线占位。当前真实仓库 6 份正式 ADR/DEC 未签（其中 `docs/adr` 5 份，`adr_unsigned_count=5`）。
  - `decision_memo`：`docs/assessment/DEC-*-memo.md` 与 `LICENSE_DECISION_MEMO.md`，单列识别自身签署栏；当前真实仓库 2 份未签（`memo_unsigned_count=2`）。
  - `informational`：其余 `docs/assessment/*.md`（架构审计、竞品评估、平台评估报告）单列 `informational_files`（当前 3 份），不计入未签阻塞项、不触发 `unsigned_count`。
  - DEC-02/03 改由结构化 `_document_signature_state` 的 `frozen_and_signed` 判定，不再因 POC 禁止原句在人工签署后误报。
- 拆出纯只读 `compute_readiness(scan_root, platform_info=None)` 与 `main()`，`verdict`（`READY`/`BLOCKED`）与 `rc`（`0`/`4`）均由实际 `blocking_reasons` 计算。真实仓库实测仍输出 `"verdict": "BLOCKED"`、`rc=4`（7 类真实阻塞原因）。
- 正向分支证据（全部在 OS 临时目录构造合成 fixture，结束自动清理）：临时 git 仓库 HEAD、18 项 passed 且证据文件落盘、`release_gate` 通过、正式 ADR/DEC 已签（DEC 文件故意保留 POC 原句陷阱文本）、审计报告为 informational、P0 测试表 18/18 就绪、native gate 脚本不声明 BLOCKED、LICENSE 与 Cargo.toml 均为 MIT，并注入 `platform_info={"is_native_linux": True, ...}`（仅测试注入宿主平台参数）：`compute_readiness` 返回 `verdict="READY"`, `rc=0`, `blocking_reasons=[]`。证明修掉了恒 BLOCKED 硬编码；该结果仅证明函数逻辑，非出关证据。

## 3. 母 WBS 追踪口径与 `wbs_index.json`

- `docs/WBS_v1.0.md` 仅文末追加 `## 11.15 追踪口径对齐说明`（diff `10 insertions / 0 deletions`，历史段落零改动）；未出现任何新 `WP-x.y`（引用 `WP-3.03`、`WP-7.06` 均在现有索引集合内），未含 `production_ready` / `chromium_compatible` 子串。说明母 WBS `WP-x.y` 与阶段 `Pxx-yy` 双轨差异（`WP-3.03` 完整 WHATWG DOM + DEC-03 未冻结 vs P13 自研子集）、`next_phase_plan` 更新与 M0 备注 Chromium Oracle 2/2 已安装仅作参考非 Native 兼容。
- `tests/results/wbs_index.json` 仅改 `next_phase_plan = "docs/WBS_Phase17_v1.0.md"` 并在字符串 `notes` 末尾追加双轨说明（diff `2 insertions / 2 deletions`）；`WP-7.06` 保持 `release_gate_blocked`，M0 与 AC-01..04 `achieved` 未动。
- 已核查 `validate_wbs.py` 不检查 `next_phase_plan` 指向文件是否存在；`docs/WBS_Phase17_v1.0.md` 由并行分支 `wp-p17-wbs-init` 创建，本地未合入前 27 校验器已全部通过，合并顺序（先 `wp-p17-wbs-init` 后本分支）由主会话保证，合并后可复验指针文件落盘。

## 4. LICENSE 备忘录事实基线修正（未代签、未改 SBOM）

- F3：核对 `crates/aiweb-core`、`apps/aiwebctl`、`apps/aiweb-console`、`apps/aiweb-headed`、`apps/aiweb-ego` 共 5 个 `Cargo.toml` 的 `[package]` 段均写 `license.workspace = true`，修正原“2 个 crate”过时描述。
- F4：核对 `Cargo.lock` 恰含上述 5 个 `0.1.0` 包，`source =` 出现 0 次。
- F5：核对实际 `docs/supply_chain/SBOM.json` `components` **已有 5 个组件**（非备忘录旧写的 2 个），已如实写明实际 5 组件名与各自 `license = MIT OR Apache-2.0` 并注明旧“2 个组件”描述过时；**未改动 SBOM 文件本身**。
- 第 4 节选项 A “两个 crate”改为“5 个 workspace 成员 crate（均 `license.workspace = true` 继承）”，并将 `components[0]`、`components[1]` 更新为全部 5 个组件 `components[0]`–`components[4]`。
- `status: DRAFT_PENDING_OWNER_SIGNATURE` 与文末签署栏/日期空白原样未动。
- `python tests/scripts/validate_supply_chain.py` 实测 `rc=0`，输出：`OK: supply chain consistent; 5 workspace packages, 0 third-party crates; license_consistency=mismatch_documented_pending_owner_decision`。

## 5. 测试、clippy、预检与 27 校验器结果

- `rustfmt --edition 2021 apps/aiweb-console/tests/p17_release_gate_hardening_tests.rs`：已执行（无 diff）。
- `cargo test -p aiweb-console --test p17_release_gate_hardening_tests --offline`：**20 passed / 0 failed / rc=0**（16 个 `release_gate` CLI 测试全部断言伪造/缺失/占位/非 git 等样本 `rc=4` 含默认仓库 rc=4；4 个探针测试覆盖纯函数正/负分支与真实仓库 CLI rc=4+BLOCKED）。临时目录均为 `std::env::temp_dir()` 下 `p17_gate_test_<pid>_<nonce>` 专属子目录，测试内显式 `remove_dir_all` 并加 `Drop` 守卫清理，不触碰仓库 `tests/results/`。
- `cargo clippy -p aiweb-console --all-targets --offline -- -D warnings`：`rc=0`（零告警，无 `assert_eq!(x, true)`）。
- `preflight_mutations(worktree, MUTATIONS)`：0 错误。
- `run_all.sh` 固定 27 行 `validate_*.py` 逐一实跑：**27/27 rc=0**；另 `validate_sec_catalog_v19/v110/v111 --require-guards` 3/3 `rc=0`。
- `release_gate.py` 无参默认仓库：`rc=4`；`probe_release_readiness.py` 真实仓库：`rc=4` 且 `verdict="BLOCKED"`。

## 6. 局部变异证伪记录（bytes + SHA-256 备份 → 变异 → 红 rc=101 test_failed → 字节恢复 → 绿 rc=0）

所有变异均以 `cargo test ... --offline -- --exact <target_test>` 定向执行；每次变异前保存原始 bytes 与 SHA-256，`finally` 写回原始 bytes，核对恢复后 SHA-256 与原始完全一致。红阶段输出均含 `test ... FAILED`、断言 `panicked at` 与 `test result: FAILED. 0 passed; 1 failed`，且无 `error: could not compile`（确认是断言失败而非编译错误冒充红）。

| # | 变异点（文件） | 定向测试 | 原文件 SHA-256 | 变异红结果 | 恢复后 SHA-256 核对 | 恢复后绿结果 |
|---|---|---|---|---|---|---|
| ① | `release_gate.py` `code_sha` 比对改为非空即过（`code_sha_value.lower() != resolved_expected.lower()` → `not code_sha_value`） | `code_sha_not_equal_expected_head_returns_4` | `b6dd48204207baeec65dbec9799598f57d376feeb9381971962a601bcb030b5c` | `rc=101`，`test_failed`（断言 `rc=4` 处 panic，测试失败 1） | 一致（同左 SHA-256） | `rc=0`，`1 passed; 0 failed` |
| ② | 去掉 `environment_digest` 必填缺失检查（`missing_fields` 排除该字段） | `missing_environment_digest_returns_4` | `b6dd48204207baeec65dbec9799598f57d376feeb9381971962a601bcb030b5c` | `rc=101`，`test_failed`（断言 `rc=4` 处 panic） | 一致 | `rc=0`，`1 passed; 0 failed` |
| ③ | 删除占位黑名单 `"ok"` 项（`PLACEHOLDER_STRINGS` 中 `"ok",` 行删除） | `environment_digest_ok_placeholder_returns_4` | `b6dd48204207baeec65dbec9799598f57d376feeb9381971962a601bcb030b5c` | `rc=101`，`test_failed`（占位原因断言处 panic） | 一致 | `rc=0`，`1 passed; 0 failed` |
| ④ | 探针 `compute_readiness` 恒返回 `"BLOCKED"`（`"BLOCKED" if reasons else "READY"` → `"BLOCKED"`） | `probe_compute_readiness_positive_branch_not_blocked` | `2ab4257dfcc1c0a65aab64d0fa87ee074b03701ca5529b18722803d09cfb79a3` | `rc=101`，`test_failed`（正向分支 `verdict != "BLOCKED"` 断言失败） | 一致（同左 SHA-256） | `rc=0`，`1 passed; 0 failed` |
| ④-补充 | 对称反向验证：探针 `verdict` 映射反相（负向期望 BLOCKED 的分支应检出） | `probe_compute_readiness_unsigned_adr_negative_branch_blocked` | `2ab4257dfcc1c0a65aab64d0fa87ee074b03701ca5529b18722803d09cfb79a3` | `rc=101`，`test_failed` | 一致（同左 SHA-256） | 全量测试目标复跑 `20 passed; 0 failed; rc=0` |

说明：恒 `BLOCKED` 变异在数学上只会使“期望非 BLOCKED”的正向分支断言变红，负向分支因本身期望 BLOCKED 仍成立；故补充对称反向变异证明负向分支测试同样能捕获语义翻转。④ 与 ④-补充均只调用 `compute_readiness` 纯函数返回值，不触碰仓库真实门禁或仓库 `tests/results/`。

## 7. 红线核对

未改 `MANIFEST.sha256`（主会话合并后统一按 HEAD blob 重算）；未改 `Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json`/`test_registry.json`/SEC 文件/`run_all.sh`/`run_all.ps1`/`run_red_green_gate.py`；未在仓库创建 `tests/results/verified_execution.json`；未使用 `rm -rf`；未 push；全程未修改 `F:/XINGTIAN` 主工作区文件。
