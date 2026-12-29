# P11 Ego 对标功能 + 美式卡通真 3D 交付与同步证据（2026-12-29）

> 本文件记录真实执行与同步事实；未执行的项目均明确标注为未执行/待补充，不伪造结果。

## 1. 基线、并行 worktree / 分支与提交

- **计划基线**：`41254b4`（dev HEAD，P10 交付后 `tests/results/red_green_matrix.json` 49/49 记录基线）。
- **集成后 dev HEAD**：`817a8d7`（合并 P11-01 / P11-02 / P11-03 后的当前 HEAD，本工作包基准）。
- **工具链**：cargo `1.100.1 (3acc79c0c 2026-11-05)`，rustc `1.100.1 (20ddd0171 2026-11-25)`，Python `3.13.14`；本 worktree 使用隔离 `CARGO_TARGET_DIR=.audit_target`。

| 工作包 | worktree | 分支 | 提交 | 交付内容 |
| --- | --- | --- | --- | --- |
| P11-01 | `F:/XINGTIAN_wt/p11-01` | `wp-p11-01-ego-headed` | `2b067ca`（合并 `ac91474`） | 独立 `apps/aiweb-ego` 纯 std 有头卡通真 3D 桌面窗口二进制、Ego 语义夹具与红测 |
| P11-02 | `F:/XINGTIAN_wt/p11-02` | `wp-p11-02-console-3d` | `10bbd0a`（合并 `a72eccd`） | `apps/aiweb-console/src/ui.rs` 原生 WebGL1 美式卡通 3D Space 舞台与 Ego 面板 |
| P11-03 | `F:/XINGTIAN_wt/p11-03` | `wp-p11-03-wbs-sec` | `f043403`（合并 `817a8d7`） | `docs/WBS_Phase11_v1.0.md`、索引、SEC v1.9 目录、`validate_wbs_phase11.py`、`validate_sec_catalog_v19.py`、`run_all.sh`/`run_all.ps1` 追加行 |
| P11-04 | `F:/XINGTIAN_wt/p11-04` | `wp-p11-04-delivery-sync` | 本工作包提交 | 供应链校验器与 `SBOM.json`、双语 README、主 WBS §11.7、本证据、`MANIFEST.sha256` 同步 |
| P11-05 | `F:/XINGTIAN_wt/p11-05` | `wp-p11-05-redgreen` | 本工作包提交 | 红绿门禁 49→55 已实测 55/55（6 项 P11 变异、`tests/results/red_green_matrix.json` `all_passed=true`） |

## 2. 独立启动命令与本 worktree CLI 实测

独立二进制与无头内核分离启动：`cargo run -p aiweb-ego`、`cargo run -p aiweb-headed`、`cargo run -p aiweb-console`、`cargo run -p aiwebctl` 互不共享进程、会话状态或网络监听。

在 `F:/XINGTIAN_wt/p11-04` 实测（`CARGO_TARGET_DIR=.audit_target`）：

| 命令 | rc | 实测结果 |
| --- | --- | --- |
| `cargo run -p aiweb-ego --quiet -- --probe` | 0 | 输出启动契约 JSON：`fixture_only=true`、`acceptance=fixture_only`、`style=american_cartoon_true_3d`、`contract_version=1.0.0`、`boundary=EGO_SEMANTIC_REFERENCE_FIXTURE_ONLY_NOT_BROWSER_NOT_HEADLESS_KERNEL`、`kernel_isolation.depends_on_headless_kernel=false`、`shares_process=false`、`shares_session_state=false`、`network_listener=false`、`separate_binary=true`；4 个 Space id、语义清单与 4 个错误码 |
| `cargo run -p aiweb-ego --quiet -- --mode headless` | 2 | stderr `headless_mode_refused: headless_mode_refused`，显式拒绝无头模式 |
| `cargo run -p aiweb-ego --quiet -- --help` | 0 | 输出用法与「NOT headless kernel / NOT browser/DOM/JS/sandbox」夹具提示 |
| `cargo run -p aiweb-ego --quiet -- --space bad` | 2 | stderr `unknown_space: bad`，未知 Space 失败关闭 |

本 worktree 未启动 Windows 有头窗口；`aiweb-ego` 与控制台 WebGL1 视图的有头窗口实机冒烟由主会话在主工作区复跑补充，本文件不代为宣称。

## 3. 测试与门禁数字

**已知主工作区 wave1 复跑数字（合并后基线）**：
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：rc=0。
- `cargo test --workspace --all-targets --quiet`：**54 个测试套件 1612 passed / 0 failed / 2 ignored**（2 项 stress fixtures 按设计 ignored，非 ST 证据）。
- SEC v1.9（`docs/design/SEC_Negative_Catalog_v1.9.md`，AIPWE-SEC-CAT-010，3 节 24 场景 / 24 守卫）：24 个守卫磁盘解析通过。
- **23 个离线校验器中 22 个 rc=0**；`validate_supply_chain.py` 待本工作包同步。
- `release_gate.py`：**rc=4（BLOCKED）**，原因 `BLOCKED: no verified_execution.json from actual native Linux sandbox test run`。
- 红绿门禁已由 **49→55** 实测 **55/55 PASS**：`tests/scripts/run_red_green_gate.py` 新增 #50..#55 六项 P11 变异，覆盖 `aiweb-ego` 契约/语义/真 3D 管线与 `aiweb-console` WebGL1 深度测试；在隔离 worktree `F:/XINGTIAN_wt/mutation`（`CARGO_TARGET_DIR=F:/XINGTIAN_wt/p11-05/.mutation_target`）复跑得 `tests/results/red_green_matrix.json` 55 条 `all_passed=true`，全部 red 为 `test_failed` rc=101、green 为 `ok` rc=0。仅为夹具级变异证伪，不代表门槛达成。

**本 worktree（`wp-p11-04-delivery-sync`）同步后实测**：
- `cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets -- -D warnings` rc=0；`cargo test --workspace --all-targets --quiet` rc=0，**54 suites / 1612 passed / 0 failed / 2 ignored**（与 wave1 一致）。
- 上述 CLI 实测见 §2。
- `python3 tests/scripts/validate_supply_chain.py` rc=0：
  - `OK: Cargo.lock has exactly five workspace packages (aiweb-core, aiwebctl, aiweb-console, aiweb-headed, aiweb-ego 0.1.0); no source entries; 0 third-party crates`
  - `OK: SBOM.json third_party_crates = []; components match Cargo.lock; workspace declaration matches Cargo.toml ('MIT OR Apache-2.0')`
  - `OK: 5 member crates inherit/declare license consistent with workspace ('MIT OR Apache-2.0')`
  - `license_consistency: LICENSE text is MIT but declared license is 'MIT OR Apache-2.0'; mismatch detected` → `OK: license mismatch documented in LICENSE_DECISION_MEMO.md (status DRAFT_PENDING_OWNER_SIGNATURE, signature blank) and LICENSE_MATRIX.md` → `license_consistency: mismatch_documented_pending_owner_decision`
  - `OK: supply chain consistent; 5 workspace packages, 0 third-party crates; license_consistency=mismatch_documented_pending_owner_decision`
- 同步后本 worktree **23/23** 离线校验器 rc=0（含 `validate_wbs_phase11.py`、`validate_sec_catalog_v19.py`、`validate_supply_chain.py`）；`python3 tests/scripts/release_gate.py` rc=4（预期 BLOCKED）。
- `MANIFEST.sha256` 保持 42 条路径与顺序不变，逐条对照 `git show HEAD:<path>` 规范 blob 字节后修复 3 条漂移（`Cargo.toml`、`tests/scripts/run_all.ps1`、`tests/scripts/run_all.sh`），复核 **42/42 与 HEAD (`817a8d7`) blob 一致**。

## 4. 边界声明

- `aiweb-ego` 与 `aiweb-console` WebGL1 视图仅是 `ego(lite)` **公开语义的夹具参照**：Space 隔离工作区、Snapshot `@1..@N` 临时引用、handOff/takeOver epoch fencing、页面归属、上下文预算失败关闭、仅成功运行经验沉淀；美式卡通真 3D 仅为夹具可视化与视觉风格实现。
- **不是**功能对等、协议一致、浏览器兼容、DOM / JS / 布局 / 渲染引擎、OS 沙箱、安全验收或持久化审计证据；不引用任何厂商自报营销数字（完成率、耗时、成本、每页 token 常数、内存节省比例等）作为我方证据或目标。
- 进程内 Space/Snapshot/交接/预算/经验与帧缓冲状态仅驻留内存，进程重启即丢失，**NOT durable audit evidence**；不加载不可信网页、不做 DNS/网络监听/出站、不落盘审计日志。
- DEC-02 / DEC-03 未冻结前不得实现真实 DOM/JS/布局；本工作包不代签任何 ADR/DEC/LICENSE，不修改 `LICENSE` 与根 `Cargo.toml` 授权声明。

## 5. 外部阻塞与红线

- `tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 rc=4（BLOCKED），不得以测试或文档替代真实原生沙箱运行证据。
- `G-P11-1`、`G-P11-2`、`G-P11-3`、`G-P11-4` 全部未达成（索引 `achieved=false`、`evidence_file=null`）；56 项群组计划测试保持“未执行”。
- ADR/DEC 与 LICENSE 决策未签署；`docs/supply_chain/LICENSE_DECISION_MEMO.md` 保持 `DRAFT_PENDING_OWNER_SIGNATURE` 与空白签署栏；供应链差异待权利人决策。
- 公网保持关闭；零第三方 crate；不触碰 `apps/aiweb-ego/`、`apps/aiweb-console/`、`docs/WBS_Phase11_v1.0.md`、SEC 目录/校验器、`run_all.sh`/`run_all.ps1`、`LICENSE`、根 `Cargo.toml`、ADR/DEC、红绿矩阵与验证结果文件；不触碰 `F:/XINGTIAN` 主工作区。

## 6. 待主会话补充项

**红绿门禁 49→55 已在 `F:/XINGTIAN_wt/p11-05`（分支 `wp-p11-05-redgreen`）实测 55/55 PASS**（矩阵 55 条 `all_passed=true`，未改变任何门槛 `achieved` / `release_gate` 判定）；最终主工作区独立复跑（含 `run_all.sh`/`run_all.ps1` 全绿、有头窗口实机冒烟与最终口径校准）仍由主会话在合并后补充；本证据不伪造任何未执行结果。
