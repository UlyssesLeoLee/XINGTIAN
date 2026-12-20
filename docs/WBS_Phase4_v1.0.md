---
document_id: AIPWE-WBS-P4-001
title: Phase 4 — R1 安全边界语义夹具与负例门禁计划
version: 1.0.0
status: DELIVERED_FIXTURES_PENDING_GATE_REVIEW
date: 2026-12-19
predecessor: AIPWE-WBS-P3-001 v1.0（docs/WBS_Phase3_v1.0.md，10/10 交付、4 道门槛未达成）
---

# Phase 4 — R1 安全边界语义夹具与负例门禁计划

> **定位**：P1/P2/P3 已累计交付 23 个工作包，但 G-P1-1..4、G-P2-1..4、G-P3-1..4 按校验器规则**全部保持未达成**：`verified_execution.json` 缺失、ADR/DEC 与 LICENSE 决策未签署、无真实 Linux 沙箱。真实 DOM/JS/网络/OS 沙箱实现**仍禁止启动**。本计划把上游 Detailed Design §6.2/§6.3、DEC-04/DEC-10 与 P1-10 平台评估中的**安全边界语义**做成第四批**进程内确定性夹具**，与已有 `security.rs`/`effect_journal.rs` 夹具同一层级。

> **状态语义（不可违背）**：“完成”仅表示交付物存在且可复现执行，**不等于**协议一致性、浏览器兼容、通过安全验收、OS 沙箱可用、ADR/DEC 已签署或可公网部署。`verified_execution.json` 不存在期间，`release_gate.py` 必须保持 rc=4（BLOCKED），本计划全部门槛保持未达成，56 项群组计划测试逐项保持“未执行”。

> **P4 不是 R1 实现**：本计划不创建 namespace、不设置 cgroup、不加载 seccomp、不 drop capability、不开 socket、不解析真实 DNS、不读取凭据、不启动不可信 JS。所有“拒绝/放行/限额”都是进程内纯函数判定，**任何结果都不得作为安全证据**。

## 1. 范围与不做什么

| 编号 | 工作包 | 轨道 | 交付物 | 状态 |
| --- | --- | --- | --- | --- |
| P4-01 | Site Lock / Origin 绑定与响应分区夹具 | SEC_FIXTURE | `src/origin_isolation.rs` + `tests/origin_isolation_regressions.rs` | 已交付（fixture 测试通过） |
| P4-02 | SSRF deny-by-default URL 判定夹具 | SEC_FIXTURE | `src/ssrf_guard.rs` + `tests/ssrf_guard_regressions.rs` | 已交付（fixture 测试通过） |
| P4-03 | 短期绑定凭据代理夹具 | SEC_FIXTURE | `src/credential_broker.rs` + `tests/credential_broker_regressions.rs` | 已交付（fixture 测试通过） |
| P4-04 | 进程树资源硬限额判定夹具 | SEC_FIXTURE | `src/resource_limits.rs` + `tests/resource_limits_regressions.rs` | 已交付（fixture 测试通过） |
| P4-05 | 出站双重权限门与效果意图夹具 | SEC_FIXTURE | `src/network_broker.rs` + `tests/network_broker_regressions.rs` | 已交付（fixture 测试通过） |
| P4-06 | 沙箱准入 fail-closed 判定夹具 | SEC_FIXTURE | `src/sandbox_admission.rs` + `tests/sandbox_admission_regressions.rs` | 已交付（fixture 测试通过） |
| P4-07 | SEC 负例目录 v1.3 与离线校验器 | NEGATIVE_CATALOG | `docs/assessment/SEC_Negative_Catalog_v1.3.md`、`tests/scripts/validate_sec_catalog_v13.py` | 已交付（目录 v1.3 + 校验器，仅 fixture 级；另一并行分支负责） |
| P4-08 | 红绿门禁 15→19 与交付同步 | GOVERNANCE | `run_red_green_gate.py`、`red_green_matrix.json`、WBS/索引/注册表/双语 README/证据 | 已交付（19/19 变异红→绿） |

**明确不做**：

- 不实现任何真实 OS 沙箱、Supervisor、Network Broker 或 DNS 解析器；
- 不创建 namespace、不加载 seccomp profile、不设置 cgroup、不 drop capability、不读写凭据；
- 不发起任何网络连接、DNS 查询或 HTTP/WS 请求；不打开真实网页；
- 不修改 `LICENSE`、`Cargo.toml` 授权声明，不代签任何 ADR/DEC/需求变更；
- 不把夹具通过写成 AC-01..04 达成、安全验收、协议一致或竞品对等；
- 不把 56 项群组计划测试标记为已执行。

## 2. 上游依据（参照映射，不构成需求覆盖）

| 上游条目 | 出处 | 映射说明 |
| --- | --- | --- |
| DEC-04 平台与沙箱 | Basic Design §13 / Detailed Design §13 | Linux x86_64 为唯一沙箱生产目标；未冻结 |
| DEC-10 公网开放 | Detailed Design §12.1 | `fixtures_only` 默认，`public_web` 关闭 |
| §6.2 OS 沙箱强制控制 | Detailed Design §6.2 | 非 root、user/mount/net namespace、只读 FS、seccomp、capability drop、进程树回收、cgroup `memory.max`/`pids.max`/CPU |
| §6.3 / §6.3.1 Network Broker | Detailed Design §6.3 | 出站双重权限门、DNS rebinding 防护、逐跳重定向校验、效果意图先落盘 |
| §12.1 部署模式 | Detailed Design §12.1 | 策略/签名/存储/审计失败时拒绝服务；`ALLOW_UNTRUSTED_WEB=false`、`REQUIRE_SANDBOX=true`、`ENFORCE_NETWORK_BROKER=true` 默认 |
| FR-031 / FR-055 / NFR-012 | Basic Design §15 | 公开前禁止无沙箱运行不可信脚本；安全门槛不允许例外绕过 |
| ADR-RED-004 | Basic Design §21 | 客户端身份绑定、Site Lock/响应隔离、跨租户资源复用准则；未冻结 |

**上述均为语义参照**：`parent_wps` 与设计 ID 只表示主题对应，不表示新增或已覆盖 FR/NFR；任何正式需求变更需委员会流程。

## 3. 工作包细则

### P4-01 Site Lock / Origin 绑定与响应分区夹具

- 仅用 `std`，纯函数/内存状态；无时钟、无线程、无随机、无网络、无文件系统。
- 由受信任 harness 构造 `SiteBinding`（tenant/site/origin/ generation）；页面自报身份一律不接受。
- 响应按 `(tenant, site, origin)` 分区；跨 origin 读取、跨 tenant 注入、过期 generation 的绑定均返回 `EngineError::Unauthorized` 或 `StaleLease`；空白字段 fail-closed。
- 至少 8 个单测 + 8 个集成红测；模块文档含“controlled in-process fixture；非 browser/sandbox/security/network acceptance”边界声明。

### P4-02 SSRF deny-by-default URL 判定夹具

- **只做字符串/IP 字面量分类判定，不解析 DNS、不连接**。默认拒绝；白名单需显式登记。
- 拒绝：`http`/`https` 之外的 scheme、userinfo、fragment、空白/控制字符、loopback/private/link-local/云元数据地址（IPv4 字面量与 IPv6 字面量）、十进制/八进制/十六进制混淆 IP 形式。
- 重定向链逐跳重新校验：任一跳不在白名单即整链拒绝；跳转次数上限；解析后的目标 IP 列表非空校验（由 harness 提供，不自行解析）。
- 至少 10 个单测 + 8 个集成红测；边界声明同上。

### P4-03 短期绑定凭据代理夹具

- 处理流程中的凭据**句柄**（不是真实密钥）：短 TTL、绑定 tenant/agent/origin/action_type/目标摘要；过期、跨 tenant、跨 origin、跨 action、摘要不符一律拒绝。
- 代理故障（由 harness 显式注入）fail-closed；不打印/不记录凭据值；不可跨租户复用。
- 至少 8 个单测 + 8 个集成红测；边界声明同上。

### P4-04 进程树资源硬限额判定夹具

- 纯判定：把进程树 RSS/PSS/`memory.current` 三类口径作为**不可互相当作恒等**的独立信号；任一超过 `memory.max`/`pids.max`/CPU 预算即拒绝 admission。
- 上限为 0 或非法区间拒绝；不同口径出现分歧时必须保守拒绝，不得取最小值当“通过”。
- 只做数值判定，**不 kill 进程、不创建 cgroup**；至少 8 个单测 + 8 个集成红测；边界声明同上。

### P4-05 出站双重权限门与效果意图夹具

- 出站需要“任务权限 + 目标权限”双重许可，缺一拒绝；每跳重定向重新判定。
- 可能产生外部效果的动作先写意图记录；`Uncertain` 永不自动重发；transport observed 不等于业务成功；确认只能来自受信任 reconcile。
- 不发送任何字节；至少 8 个单测 + 8 个集成红测；边界声明同上。

### P4-06 沙箱准入 fail-closed 判定夹具

- 输入是 harness 提供的能力信号快照（`userns`/`mount_ns`/`net_ns`/`cgroup_v2`/`seccomp`/`capability_drop`），**不执行任何探测系统调用**。
- 任一必需能力缺失即返回 `SANDBOX_FAILURE` 语义的 `EngineError::UnsupportedFeature` 拒绝启动；信号 `true` 也只表示“可继续评估”，不等于沙箱已就绪或已验收。
- 非 root、只读 FS、进程树回收作为必需信号；至少 8 个单测 + 8 个集成红测；边界声明同上。

### P4-07 SEC 负例目录 v1.3 与离线校验器

- 新增 `SEC_Negative_Catalog_v1.3.md`：覆盖 P4-01..06 六类语义负例；目录项须指向**真实存在**的守卫测试；不得把夹具通过写成安全验收。
- 新增 `validate_sec_catalog_v13.py`：v1.0/v1.1/v1.2 整文件 SHA-256 校验（未改动）；检查场景数、去重守卫解析、`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` 锚点；接入 `run_all.sh`。
- 不得修改 v1.0/v1.1/v1.2 目录正文。

### P4-08 红绿门禁与交付同步

- 红绿变异门禁 15→19：新增 4 项针对 P4 夹具的变异，每项必须实测红 rc=101（断言失败）→ 绿 rc=0；旧 15 项逐字不变。
- 同步主 WBS、`wbs_index.json`、`wbs_phase4_index.json`、`test_registry.json`、双语 README 数字、执行证据；主工作区独立复跑全部质量门。

## 4. 门槛（全部未达成）

| 门槛 | 名称 | 判据 | 当前判定 |
| --- | --- | --- | --- |
| G-P4-1 | 安全边界夹具可复现 | P4-01..06 测试全绿 + 变异证伪记录 | 未达成（夹具交付不等于门槛达成） |
| G-P4-2 | 负例目录与校验器齐备 | P4-07 校验 rc=0，v1.0..v1.2 指纹不变 | 未达成 |
| G-P4-3 | 红绿门禁齐备 | P4-08 19/19 变异红→绿、矩阵无空守卫 | 未达成 |
| G-P4-4 | P4 出关评审 | G-P4-1..3 + 真实 Linux 沙箱证据 + ADR/DEC 正式签署 | 未达成（`verified_execution.json` 缺失） |

**P4 不等于安全验收或 R1 达成**：`release_gate.py` 在真实 Linux 沙箱证据缺失时保持 rc=4；M1..M4 保持未达成；本计划不解除 `WBS_Phase1_v1.0.md` §8 的实现禁令。

## 5. 验证与证据

交付前必须：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`、9 个离线校验器（traceability/WBS 主/P1/P2/P3/P4/supply-chain/SEC v1.1/v1.2/v1.3 中实际注册者）、红绿门禁 19 项、`run_all.sh`、`release_gate.py`（预期 rc=4）。证据写入 `evidence/execution_2026-12-19_p4_parallel.md` 及原始日志目录。

记录纪律：所有测试计数以主工作区独立复跑为准，不采信子代理自报；任何 `rc!=0` 必须先区分断言失败与构建/链接基础设施错误（`LNK1104` 等）。

## 6. 集成记录（2026-12-19，run_id AIPWE-P4-20261219-001）

**源 SHA**：`08cb6ad7801f3c985b9358710f61e30130031432`（本 worktree 基线，已含 P4-01..06 六个夹具合并）。

**并行 worktree 与合并顺序**：

- 第一波 6 个 worktree 并行：分支 `wp-p4-01`..`wp-p4-06`，提交 `60148c7`/`20e54e3`/`909c20f`/`f94432f`/`6260c76`/`0aa2ecc`；逐个 rebase 到 `dev` 后按 P4-01→02→03→04→05→06 顺序 `--no-ff` merge，合并提交 `172ab05`/`d2a5705`/`f6eaf0e`/`5e3b002`/`b6cf722`/`08cb6ad`。
- 第二波 2 个 worktree 并行：`wp-p4-07`（提交 `f3d6a21`，SEC 负例目录 v1.3 + `validate_sec_catalog_v13.py`，合并提交 `9fcfca6`）与 `wp-p4-08`（提交 `e46ba94`，红绿门禁 15→19 与交付同步，合并提交 `fd3495a`）；两个分支均 rebase 到 `dev` 后 `--no-ff` 合并。

**测试计数（独立 `CARGO_TARGET_DIR` 复跑）**：`cargo test --workspace --all-targets --quiet` → **515 passed / 0 failed / 2 ignored**（265 单测 + 250 集成/红测；P4 新增 139 项 = 85 单测 + 54 集成红测；2 项 stress 按设计 ignored）。`cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets -- -D warnings` 全绿。

**红绿门禁**：`run_red_green_gate.py` 由 15 项扩至 19 项（新增 P4-01/03/04/06 四项针对夹具守卫红测的变异）。19/19 全部 `red=test_failed`（rc=101，断言失败）→ `green=ok`（rc=0），无 infra 错误计入红/绿；脚本 rc=0；`tests/results/red_green_matrix.json` 更新为 19 条且 `all_passed=true`。

**校验器**：合并后主工作区独立复跑 10 个已注册离线校验器（traceability / WBS 主 / P1 / P2 / P3 / P4 / supply-chain / SEC v1.1 / SEC v1.2 / SEC v1.3）全部 rc=0；v1.3 输出为 6 个 P4 夹具、48 场景、48 去重守卫，v1.0/v1.1/v1.2 整文件 SHA-256 指纹不变。`run_all.sh` rc=0；`release_gate.py` 保持 rc=4（BLOCKED）。完整原始输出见 `evidence/logs/2026-12-19_p4_main_verify.log` 与 `evidence/logs/2026-12-19_p4_test_full.log`。

**红线保持**：G-P4-1..4 四道门槛全部保持 `achieved: false`；`verified_execution.json` 仍缺失；ADR/DEC 与 LICENSE 决策全部未签署；56 项群组计划测试保持未执行；未修改 `crates/` 源码与测试、未改 `LICENSE`/`Cargo.toml`、未代签 ADR/DEC、未改 SEC v1.0..v1.3 目录或 `validate_sec_catalog_v13.py`、未改 `run_all.sh`。所有夹具仅进程内确定性判定，不是浏览器 / 沙箱 / 网络 / 安全验收证据，也不解除 `WBS_Phase1_v1.0.md` §8 的实现禁令。证据见 `evidence/execution_2026-12-19_p4_parallel.md`。
