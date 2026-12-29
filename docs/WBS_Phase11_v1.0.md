---
document_id: AIPWE-WBS-P11-001
title: Phase 11 — Ego 对标功能 + 美式卡通真 3D
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-29
predecessor: AIPWE-WBS-P10-001 v1.0（docs/WBS_Phase10_v1.0.md，6 个工作包 / 4 道门槛未达成）
---

# Phase 11 — Ego 对标功能 + 美式卡通真 3D

> **定位（对标 ego）**：本阶段以 `docs/assessment/ego-lite-capability-alignment.md`（AIPWE-ASM-EGO-001，未签署研究稿）中的**公开语义条目**为参照，在进程内构建**确定性夹具语义参照**：Space 隔离工作区、Snapshot 临时引用（代际失效）、人机交接 `handOff`/`takeOver`（epoch fencing）、页面归属与用户来源页保护、上下文预算失败关闭、经验沉淀（仅成功运行）。**不是**与 ego(lite) 的功能对等、协议一致或浏览器兼容；**不引用**任何厂商自报营销数字（如完成率、耗时、成本、每页 token 常数、内存节省比例等）作为我方证据或目标。

> **定位（美式卡通 + 真 3D）**：两条独立呈现路径均采用真实 3D 管线，与无头内核**分离启动**：
> 1. 独立有头二进制 `apps/aiweb-ego` / `aiweb-ego`：**纯 Rust std、零第三方 crate、不依赖 `aiweb-core`、不监听网络**，以真实软件 3D 管线渲染（透视投影 + z-buffer 深度测试 + 三角形光栅化 + 卡通分段 toon 光照 + 黑色粗描边）。
> 2. 本地回环控制台 `apps/aiweb-console` 内嵌页面：使用**原生 WebGL1**（顶点/片元着色器 + `DEPTH_TEST` 深度测试 + inverted hull 反向外壳描边 + 分段 toon 光照）呈现同一美式卡通 3D 场景语义，并绑定既有夹具 API。
>
> 上述 3D 呈现是夹具可视化与视觉风格实现，**不等于**真实浏览器/DOM/JS/布局/渲染引擎或 ego(lite) 界面兼容；`apps/aiweb-ego` 与 `apps/aiweb-console` 各自独立进程，不与无头 CLI `aiwebctl` 或无头内核共享进程、会话或轨迹状态。

> **状态语义（不可违背）**：“完成”仅指交付物存在且可复现执行，**不等于**真实浏览器 / DOM / JS / 布局 / 渲染引擎 / OS 沙箱 / 安全验收 / 协议一致 / ADR 或 DEC 签署。`tests/results/verified_execution.json` 缺失期间，`release_gate.py` 保持 **rc=4（BLOCKED）**，本阶段门槛 `G-P11-1`..`G-P11-4` **全部未达成**，`tests/results/test_registry.json` 中 56 项群组计划测试保持**未执行**。**DEC-02 / DEC-03 未冻结前不得实现真实 DOM/JS/布局**；任何需求或授权变更须经委员会流程，本阶段不代签。

> **边界声明**：不引入第三方 crate；不修改 `LICENSE` / `Cargo.toml` 授权声明；不代签任何 ADR/DEC/LICENSE；不落盘审计日志；不加载不可信网页；不做 DNS、网络监听或网络出站；不创建 namespace/cgroup/seccomp；不把夹具通过写成浏览器兼容、ego 兼容、协议一致、安全验收或需求覆盖结论。进程内 Space/Snapshot/交接/预算/经验与帧缓冲状态仅驻留内存，进程重启即丢失，**NOT durable audit evidence**。

## 1. 工作包

| 编号 | 名称 | 交付物 | 状态（允许 token） |
| --- | --- | --- | --- |
| P11-01 | 独立 Ego 卡通 3D 有头窗口 | 新增独立二进制 crate `apps/aiweb-ego/Cargo.toml`（纯 std、无 `aiweb-core` 与任何第三方 crate、不监听网络）与 `apps/aiweb-ego/src/main.rs`（拒绝 `--mode headless`、非 Windows 失败关闭、非内核 fixture banner、有界输出不落盘、Space 隔离/Snapshot 代际失效/handOff epoch fencing/用户来源页保护/上下文预算失败关闭/仅成功运行经验沉淀）；真实软件 3D 管线模块（透视投影、z-buffer、三角形光栅化、分段 toon 光照、黑色粗描边、确定性帧渲染）；`apps/aiweb-ego/tests/ego_contract_regressions.rs` 16 项 `red_p11_01_*` 契约/语义/3D 红测 | 计划中（索引 token：`planned`） |
| P11-02 | WebGL 控制台视图 | `apps/aiweb-console/src/ui.rs` 内嵌原生 WebGL1 卡通 3D 页面（着色器 + 深度测试 + inverted hull 黑色描边 + toon 光照 + 卡通调色板），绑定既有夹具 API，展示 Space / Snapshot / handOff 面板；仅 `textContent` 渲染，无外部 URL、无 `innerHTML`；新增 8 项 `red_p11_02_*` 守卫函数；与无头内核分离启动 | 计划中（索引 token：`planned`） |
| P11-03 | Phase11 WBS/SEC 与离线校验器 | `docs/WBS_Phase11_v1.0.md`（AIPWE-WBS-P11-001）、`tests/results/wbs_phase11_index.json`、`tests/scripts/validate_wbs_phase11.py`、`docs/design/SEC_Negative_Catalog_v1.9.md`（AIPWE-SEC-CAT-010，3 节 24 场景 / 24 守卫，`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）、`tests/scripts/validate_sec_catalog_v19.py`（v1.0..v1.8 整文件 SHA-256 固定）、`run_all.sh` / `run_all.ps1` 追加行 | 夹具级交付（索引 token：`fixture_tests_passed`） |
| P11-04 | 供应链与交付同步 | 复核零第三方 crate、`Cargo.lock` 无外部依赖增量、授权声明未修改、`SBOM.json`、双语 README、主 WBS §11.7、本证据与 `MANIFEST.sha256` 同步；不触碰 `docs/supply_chain/` 授权结论与 `LICENSE`（对应已合并分支 `wp-p11-04-delivery-sync`） | 计划中（索引 token：`planned`） |
| P11-05 | 红绿门禁 49→55 | 在 `tests/scripts/run_red_green_gate.py` 中扩展 49→55 项（新增 #50..#55 守卫 `aiweb-ego` 独立有头 Ego 对标卡通真 3D 契约/语义/真 3D 管线与 `aiweb-console` WebGL1 深度测试），并在隔离 worktree 实测 **55/55 PASS**（`tests/results/red_green_matrix.json` 55 条 `all_passed=true`，red 均 `test_failed` rc=101、green 均 `ok` rc=0）；工作包状态 token 仍按索引保持 `planned`，不代表任何门槛达成（对应已合并分支 `wp-p11-05-redgreen`） | 计划中（索引 token：`planned`） |
| P11-06 | 主工作区独立复跑 | 在主工作区独立复跑 `cargo fmt` / `cargo clippy` / `cargo test`、23 个离线校验器、已实测 55/55 的红绿门禁、`run_all.sh` / `run_all.ps1` 与 `release_gate.py`（保持 rc=4）；不以子代理自报代替复跑 | 计划中（索引 token：`planned`） |

**允许状态 token（白名单，不含任何完成宣称）**：`planned`、`in_progress`、`dossier_ready_unsigned`、`fixture_tests_passed`、`delivery_synced`。禁止 `achieved`、`approved`、`frozen`、`signed`、`production_ready`、`security_approved`、`browser_compatible`、`parity_verified`、`public_internet_enabled`、`headless_browser_implemented`、`chromium_compatible` 等词作为状态或结论。

**明确不做**：不实现真实 DOM/JS/布局/浏览器渲染引擎（DEC-02/DEC-03 未冻结）；不启动不可信网页、不做网络监听/出站/DNS；不实现 ego(lite) 协议/API/界面兼容或账号 Cookie/Space 真实隔离；不引入第三方 crate；不修改 `LICENSE` / `Cargo.toml` 授权声明；不落盘审计日志；不代签任何 ADR/DEC/LICENSE；不采信或引用厂商自报营销数字。

## 2. 接口契约

- **独立有头二进制**：`apps/aiweb-ego` 产出 `aiweb-ego`，仅依赖 Rust std，不含 `aiweb-core` 或第三方 crate；与 `apps/aiweb-console`（本地回环夹具控制台）、`aiwebctl`（无头 CLI）分别编译、分别启动，无共享进程/会话/轨迹/快照内存。
- **夹具语义参照（进程内确定性，非对等）**：依据 `docs/assessment/ego-lite-capability-alignment.md` 的公开语义条目——Space（隔离工作区，非第二 Profile/非账号隔离）、Snapshot 临时引用（页面代际前进即失效，旧引用 `StaleSnapshot`）、`handOff`/`takeOver`（epoch 单调 fencing，用户接管后旧 epoch 失效且 Agent 不得自行收回）、页面归属（未知来源默认用户页并受保护）、上下文预算（超预算失败关闭、不改状态，token 为抽象单位）、经验沉淀（仅成功运行可沉淀）。以上均为进程内确定性语义参照，非浏览器/协议/账号隔离能力。
- **软件 3D 管线（计划）**：以固定视点/固定场景构造 3D 三角形网格，经过模型-视图-透视投影变换、重心坐标插值、逐像素 z-buffer 深度测试与三角形光栅化；光照采用卡通分段 toon 阈值量化，并以黑色粗描边勾勒轮廓；同输入帧输出逐字节确定，不引入时间/随机数或外部资源。
- **WebGL1 控制台视图（计划）**：本地回环页面使用原生 WebGL1 上下文、`DEPTH_TEST` 深度测试、卡通分段 toon 片元着色器与 inverted hull 描边 pass；仅通过既有夹具 API 获取场景与 Space/Snapshot/handOff 面板数据；DOM 文本写入仅用 `textContent`，不含外部 URL 与 `innerHTML`，不写盘、不联网。
- **守卫映射事实**：SEC v1.9 将 24 项负例映射至 `apps/aiweb-ego/tests/ego_contract_regressions.rs` 的 16 个 `red_p11_01_*` 函数与 `apps/aiweb-console/src/ui.rs` 的 8 个 `red_p11_02_*` 函数；这些守卫由并行的 P11-01/P11-02 实现，P11-03 仅交付目录、校验器与脚本同步，不代写实现也不宣称安全验收或 ego 兼容。

## 3. 门槛

| 门槛 | 名称 | 判据 | 当前判定 |
| --- | --- | --- | --- |
| G-P11-1 | Ego 语义参照与卡通真 3D 夹具可复现 | `aiweb-ego` 独立纯 std 二进制可编译、拒绝 `--mode headless`、非 Windows 失败关闭、零第三方 crate、无 `aiweb-core`、无网络；16 项 `red_p11_01_*` 守卫全绿且变异证伪；软件 3D z-buffer/透视/toon/描边与确定性帧断言成立 | 未达成（P11-01 与门禁待并行合并与评审） |
| G-P11-2 | WebGL1 控制台视图与零外链边界 | `apps/aiweb-console/src/ui.rs` 原生 WebGL1 toon/深度测试/inverted hull 描边与 8 项 `red_p11_02_*` 守卫全绿；无外部 URL、无 `innerHTML`、仅 `textContent`；与无头内核分离启动 | 未达成（P11-02 待并行合并与评审） |
| G-P11-3 | 交付同步与供应链一致 | WBS/索引/23 个离线校验器、49→55 红绿门禁（已实测 55/55）、`run_all.sh` / `run_all.ps1` 齐备且 rc=0；供应链校验器 rc=0、无第三方 crate 增量、授权声明与 `LICENSE` 未修改 | 未达成（P11-03 文档与脚本已同步，门禁与供应链待合并复核） |
| G-P11-4 | P11 出关评审 | G-P11-1..3 + 真实 Linux/Windows 沙箱与浏览器证据 + ADR/DEC 签署 + `verified_execution.json` | 未达成（`verified_execution.json` 缺失，`release_gate.py` 保持 rc=4） |

## 4. 验证

交付前：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets --quiet`、**23 个离线校验器**（21 个既有 + `validate_wbs_phase11.py` + `validate_sec_catalog_v19.py`）、**红绿门禁 49→55（已实测 55/55，`tests/results/red_green_matrix.json` 55 条 `all_passed=true`）**、`run_all.sh` / `run_all.ps1`、`release_gate.py`（预期 **rc=4，BLOCKED**；`verified_execution.json` 缺失期间不得升级）。主工作区独立复跑，不采信子代理自报。

最终 HEAD 已落地 24 个守卫（`apps/aiweb-ego/tests/ego_contract_regressions.rs` 16 项 `red_p11_01_*` 与 `apps/aiweb-console/src/ui.rs` 8 项 `red_p11_02_*`）：`validate_sec_catalog_v19.py --require-guards` 与 `validate_wbs_phase11.py` 均严格核验磁盘源码并 rc=0；`validate_wbs_phase11.py` 的 `--skip-source-check` 仅保留为结构预检选项。49→55 门禁描述由已合并分支 `wp-p11-05-redgreen`（P11-05）按实测 55/55 同步，供应链与交付同步由已合并分支 `wp-p11-04-delivery-sync`（P11-04）同步；主工作区最终 HEAD 独立复跑已由主会话完成：fmt/clippy/test rc=0（54 套件 1615 passed / 0 failed / 2 ignored）、23/23 离线校验器 rc=0、55/55 红绿门禁、`run_all.sh` rc=0、`release_gate.py` rc=4（BLOCKED），详见 `evidence/execution_2026-12-29_p11_ego_cartoon3d.md` §6。

## 5. 集成记录

- **计划基线**：`41254b4`（dev HEAD，P10 交付后 49/49 红绿矩阵记录）。P11-01（Ego 语义与软件 3D 有头二进制）、P11-02（WebGL 控制台视图）与 49→55 门禁工作包并行推进；本 P11-03 在独立 worktree `F:/XINGTIAN_wt/p11-03`（分支 `wp-p11-03-wbs-sec`，未 rebase / 未 merge）完成 WBS、索引、离线校验器、SEC v1.9 目录与校验器、`run_all.sh` / `run_all.ps1` 同步。红绿门禁 49→55 已在 `F:/XINGTIAN_wt/p11-05`（分支 `wp-p11-05-redgreen`，基于 dev HEAD `817a8d7`，未 rebase / 未 merge）隔离 worktree 实测 **55/55 PASS**，矩阵 `tests/results/red_green_matrix.json` 55 条 `all_passed=true`（#50..#55 red 均 `test_failed` rc=101、green 均 `ok` rc=0）；该实测仅为夹具级变异证伪，不改变任何门槛 `achieved` 或 `release_gate` 判定。
- **交付边界**：不触碰 `F:/XINGTIAN` 主工作区；不修改 `apps/aiweb-ego/`、`apps/aiweb-console/`、`Cargo.toml`、`Cargo.lock`、`docs/supply_chain/`、`README*.md`、`tests/scripts/run_red_green_gate.py`、`MANIFEST.sha256`、`tests/results/red_green_matrix.json`；历史 SEC 目录 v1.0..v1.8 整文件 SHA-256 固定不修改。
- **未达成项与红线**：`G-P11-1`、`G-P11-2`、`G-P11-3`、`G-P11-4` 全部未达成（索引中 `achieved=false`、`evidence_file=null`）；`tests/results/verified_execution.json` 缺失，`release_gate.py` 保持 **rc=4**；56 项群组计划逐项保持“未执行”；ADR/DEC 与 LICENSE 决策未签署，本轮不代签任何 ADR/DEC/LICENSE；DEC-02/03 未冻结前不得实现真实 DOM/JS/布局。`aiweb-ego` 与 WebGL 视图即使实现完成也只是进程内夹具与独立可视化，**不是**真实浏览器、ego(lite) 兼容、协议一致、安全验收或持久化审计证据；测试通过、23 个校验器 rc=0 与 55 项门禁均不代表任何门槛达成。
