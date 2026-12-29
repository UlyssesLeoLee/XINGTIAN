# P12 代码审查修复与交付同步证据（2026-12-29）

> 本文件记录真实执行与同步事实；未执行的项目均明确标注为 planned / 待主会话校准，不伪造结果。

## 1. 基线、并行 worktree / 分支与提交

- **交付基线**：dev HEAD `7919e8e`（P12 审查修复与文档对齐均已并入 dev；本工作包基于该 HEAD 展开）。
- **工具链**：cargo `1.100.1 (3acc79c0c 2026-11-05)`，rustc `1.100.1`，Python `3.13.14`；本工作包 CLI 实测使用隔离 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p12-05`，仅修改 `F:/XINGTIAN_wt/p12-05` 内文件，绝不触碰 `F:/XINGTIAN` 主工作区。

| 工作包 | worktree | 分支 | 提交 | 交付内容 |
| --- | --- | --- | --- | --- |
| P12-01 | `F:/XINGTIAN_wt/p12-01` | `wp-p12-01-ego-core` | `c885d1c`（dev 镜像 `97e5c4e`） | `apps/aiweb-ego` epoch/generation 单调性、用户接管态写入拒绝、GDI 资源与绘制失败、选中立方体裁切、跨 Space 守卫、边界声明 |
| P12-02 | `F:/XINGTIAN_wt/p12-02` | `wp-p12-02-console-api` | `2c1c17b`（dev 镜像 `7b89228`） | `apps/aiweb-console/src/ui.rs` 控制台 Ego 面板 API 数据派生、Snapshot scope 对齐、闭合 WebGL inverted hull 与深度偏置 |
| P12-03 | `F:/XINGTIAN_wt/p12-03` | `wp-p12-03-docs-alignment` | `1331735`（dev 镜像 `7919e8e`） | SEC v1.9 口径、WBS/索引 P11-04/05 编号、双语 README CLI 清单、`validate_sec_catalog_v19.py` 断言 |
| P12-04 | 并行 worktree | `wp-p12-04-redgreen` | 由并行工作包执行 | 针对 P12 审查修复的 5 项缺陷变异，红绿门禁 55→60 计划扩展；最终实测由主会话在合并后校准 |
| P12-05 | `F:/XINGTIAN_wt/p12-05` | `wp-p12-05-delivery-sync` | 本工作包提交 | 双语 README 测试数字与红绿门禁表述、`docs/WBS_v1.0.md` §11.8、本证据文档、`MANIFEST.sha256` 漂移条目重算 |

## 2. 审查修复对照（规范轴 Spec F1..F9）

| 编号 | 审查发现 | 修复与落点 | 回归守卫 |
| --- | --- | --- | --- |
| F1 | `reset()` 仅递增 epoch，重置 generation 与 `snapshot_scopes` 导致旧 `@N` 由 `StaleSnapshot` 退化为 `InvalidLocator` | `apps/aiweb-ego/src/ego.rs::reset` 先保存各 Space generation 与临时引用名，严格递增 `next_epoch` 与各 Space `generation.saturating_add(1)` 并保留旧引用名；旧 lease 一律 `StaleLease`，旧 `@N` 一律 `StaleSnapshot` | `unit_ego_log_bounded_and_reset`、`red_p12_01_reset_epoch_and_snapshot_fencing` |
| F2 | `handOff`/`takeOver` 未推进 generation，交接期临时引用未失效；`takeOver` 先判控制权导致 reset 后旧 epoch 返回 `Unauthorized` | `ego.rs::hand_off`/`take_over` 均推进 generation 并写入日志；`take_over` 先校验 lease 再校验 `Control::User` | `unit_ego_handoff_and_take_over_invalidate_snapshot_refs`、`red_p12_01_handoff_and_take_over_invalidate_refs` |
| F3 | 用户接管态下 Agent 写入入口未统一拒绝，窗口按钮仍可触发 snapshot/handOff | `ego.rs::{snapshot,mutate,add_context,close_page,record_experience}` 与 `window.rs` `CONTROL_IDS[6]`/`[7]` 在 `Control::User` 下拒绝（`ERR_UNAUTHORIZED`），保证日志与状态不变 | `unit_ego_user_control_blocks_agent_writes`、`red_p12_01_user_control_blocks_agent_writes` |
| F4 | GDI 字体句柄重复回收风险、`StretchDIBits` 失败被忽略且未释放 DIB 资源 | `window.rs` `CONTROL_FONT.swap(0, SeqCst)` 幂等 `DeleteObject`；`StretchDIBits` 返回 `GDI_ERROR`（`drawn < 0`）时经 `release_dib` 还原旧位图并释放内存 DC/位图后放弃本帧，不向 FFI 传播 panic | `apps/aiweb-ego/src/window.rs` 平台实现与 CLI/编译校验 |
| F5 | 选中立方体在默认视口与部分 yaw 下 8 角点/描边被裁切 | `apps/aiweb-ego/src/render3d.rs::render_frame` 选中块 `y: 0.45→2.4`、`half: 0.95→0.85`；新增 4 Space × 32 yaw 的 `HULL_SCALE` 扩张角点全在视口内断言 | `unit_render3d_selected_cube_corners_fully_inside_default_viewport` |
| F6 | 控制台 Ego 面板硬编码控制/状态/颜色、本地 `egoEpoch` 与 `@1` 伪造引用；Snapshot scope 与 Ego 语义不符 | `apps/aiweb-console/src/ui.rs` 移除本地计数器与硬编码字段，新增 `deriveEgoApiState` / `egoSpaceDerived` / `renderEgoDerived` / `refreshEgoApi`，由 `/api/scenarios`、`/api/runs`、`/api/report` 派生，无数据时显示 `no API data yet`；scope 选项改为 `viewport`/`full`/`iframe` | `red_p12_02_api_derived_ego_state`、`red_p12_02_snapshot_scope_matches_ego_semantics` |
| F7 | WebGL inverted hull 按 6 面独立法线挤出导致角部裂缝，描边与 toon 填充 z-fighting | `ui.rs::buildEgoCubeMesh` 改为 8 角共享顶点 + 归一化顶点法线的闭合斜接壳体；着色器新增 `uOutlineDepthBias`，仅描边 pass 施加 `-0.0025 * w` 负 NDC 深度偏置 | `red_p12_02_closed_hull_outline_with_depth_bias` |
| F8 | `docs/WBS_Phase11_v1.0.md` 与 `tests/results/wbs_phase11_index.json` 的 P11-04/P11-05 编号错位，双语 README 缺 Phase10/11 校验器与独立二进制启动清单 | `1331735` 将 P11-04 对齐 `wp-p11-04-delivery-sync`、P11-05 对齐 `wp-p11-05-redgreen`，补齐 `validate_wbs_phase10/11.py`、`validate_sec_catalog_v18/19.py`、`aiweb-headed`/`aiweb-ego` 启动行 | `validate_wbs_phase11.py`、`validate_supply_chain.py` |
| F9 | 跨 Space 临时引用可按名字误解析；`SPACE_IDS` 在 `contract.rs` 与 `ego.rs` 重复定义；启动契约与 banner 缺少明确边界声明 | `ego.rs::resolve_ref` 仅查 `snapshot_scopes[self.active]`（跨 Space 为 `ERR_INVALID_LOCATOR`）；`pub use crate::contract::SPACE_IDS` 消除重复；`contract.rs` 扩展 `BOUNDARY`/`MODE_BANNER` 并新增 `DISCLAIMERS` 数组写入 `--probe` JSON | `unit_ego_resolve_ref_scoped_to_active_space`、`red_p12_01_cross_space_isolation_rejected` |

## 3. 审查修复对照（标准轴 Standards A1..A3 / B4 / B5 与判断性气味）

| 编号 | 要求 | 修复/结论 |
| --- | --- | --- |
| A1 | 边界声明准确、无越界宣称 | `contract.rs` `BOUNDARY`/`MODE_BANNER`/`DISCLAIMERS` 明确 `NOT security acceptance` / `NOT durable audit evidence` / `NOT ego equivalence/compatibility`，`--probe` 输出 `disclaimers`；SEC v1.9、WBS §11.8 与双语 README 保留边界声明不变 |
| A2 | 失败关闭与错误处理 | `StretchDIBits` `GDI_ERROR` 放弃本帧并回收资源；用户接管态写入拒绝；`takeOver` lease 前置校验；`--mode headless` 与未知 Space 返回 rc=2；`release_gate.py` 保持 rc=4（BLOCKED） |
| A3 | 资源生命周期与幂等释放 | `CONTROL_FONT.swap(0)` 使 `release_fixture` 至多释放一次字体句柄；新增 `release_dib` 统一还原旧位图并释放内存 DC/HBITMAP |
| B4 | 面板状态必须来自既有夹具 API，禁止伪造 | `ui.rs` 删除 `var egoEpoch`/硬编码 `EGO_SPACES.control|state|color`/静态 `@1`/`epoch: 2`，全部由 `/api/scenarios`、`/api/runs`、`/api/report` 派生；`reset` 与 `mirrorEgoApi` 同步刷新 |
| B5 | 文本写入与 SEC 目录口径一致 | SEC v1.9 `P11-SEC-03-07` 精确表述「动态文本写入仅经 `textContent`；不构造带不可信内容的 DOM 节点，禁止 `innerHTML`/`eval`/`document.write`」，与静态 `createElement`/`appendChild` 一致；`validate_sec_catalog_v19.py` 增加该锚点断言 |

**判断性气味（已完成与刻意保留）**：

- **已完成**：`SPACE_IDS` 重复定义已消除（`ego.rs` 从 `contract.rs` re-export）；WebGL 闭合壳体与深度偏置已修复；硬编码 epoch / 伪造 Space 状态已移除；GDI 字体与 DIB 句柄泄漏路径已闭合；选中立方体 4×32 yaw 裁切已修复。
- **刻意保留**：`apps/aiweb-ego/src/main.rs` headless 分支重复打印错误码 `eprintln!("{}: {}", contract::HEADLESS_MODE_REFUSED, contract::HEADLESS_MODE_REFUSED)`，因红绿门禁 #50 的 `fixed` 精确片段绑定该写法，改动会破坏既有 55/55 门禁，故保留；`.workbuddy/memory/MEMORY.md` 为项目长期约定文件，本工作包不擅自改动；历史 §11.1–§11.7、P11 阶段 WBS 与 P11 证据中的 `1615` 属当时真实历史口径，不改写，仅同步当前双语 README 与新增 §11.8。

## 4. 本 worktree CLI 实测

在 `F:/XINGTIAN_wt/p12-05`（`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p12-05`）实测：

| 命令 | rc | 实测结果 |
| --- | --- | --- |
| `cargo run -q -p aiweb-ego -- --probe` | 0 | 输出启动契约 JSON，`fixture_only=true`、`acceptance=fixture_only`、`style=american_cartoon_true_3d`、`contract_version=1.0.0`、`boundary=EGO_SEMANTIC_REFERENCE_FIXTURE_ONLY_NOT_BROWSER_NOT_HEADLESS_KERNEL_NOT_SECURITY_ACCEPTANCE_NOT_DURABLE_AUDIT_EVIDENCE_NOT_EGO_EQUIVALENCE_OR_COMPATIBILITY`、`disclaimers=["NOT security acceptance","NOT durable audit evidence","NOT ego equivalence/compatibility"]`、`kernel_isolation` 全 false、`separate_binary=true`、4 个 Space id |
| `cargo run -q -p aiweb-ego -- --mode headless` | 2 | stderr `headless_mode_refused: headless_mode_refused`，显式拒绝无头模式 |
| `cargo run -q -p aiweb-ego -- --space bad-space` | 2 | stderr `unknown_space: bad-space`，未知 Space 失败关闭 |
| `cargo run -q -p aiweb-ego -- --help` | 0 | 输出用法与 `EGO-STYLE CARTOON 3D (fixture) | NOT headless kernel | NOT browser/DOM/JS/sandbox` 夹具横幅 |

本 worktree 未启动 Windows 有头窗口，也未执行新构建的全量 cargo 测试；有头窗口实机冒烟由主会话在主工作区复跑补充，本文件不代为宣称。

## 5. wave1 数字、校验器输出与未执行项

**已知主工作区 wave1 独立复跑数字（HEAD `7919e8e`）**：

- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：rc=0。
- `cargo test --workspace --all-targets --quiet`：**54 个测试套件 1664 passed / 0 failed / 2 ignored**（2 项 stress ignored，非 ST 证据）。
- **23/23 离线校验器 rc=0**，含 `validate_sec_catalog_v19.py --require-guards` 24 个守卫磁盘解析通过。
- 红绿门禁 **55→60 实测 60/60 PASS**（主工作区独立复跑 `python3 tests/scripts/run_red_green_gate.py` rc=0；新增 #56..#60 守卫 P12 审查修复，red 均 `test_failed` rc=101、green 均 `ok` rc=0；`tests/results/red_green_matrix.json` 60 条 `all_passed=true`）。
- `run_all.sh` rc=0；修复后的 Windows 有头窗口实机截图 `evidence/p12_ego_cartoon3d_viewport.png` 确认四个卡通 Space 立方体完整可见（选中态不再底部裁切）；`release_gate.py` 保持 **rc=4（BLOCKED）**。

**本 worktree 交付校验器实测**：

| 命令 | rc | 输出摘要 |
| --- | --- | --- |
| `python3 tests/scripts/validate_supply_chain.py` | 0 | 5 个工作区包、0 第三方 crate；`license_consistency=mismatch_documented_pending_owner_decision` |
| `python3 tests/scripts/validate_wbs_phase11.py` | 0 | `OK: 6 P11 work packages, 4 gates; ids/parents/decisions consistent; no unsourced completion claims` |
| `python3 tests/scripts/validate_sec_catalog_v19.py` | 0 | `OK: SEC negative catalog v1.9 covers 3 P11 guard suites, 24 scenarios, 24 distinct guard tests; v1.0..v1.8 SHA-256 pinned; all 24 disk guard functions resolved`（24 守卫磁盘解析通过） |
| `python3 tests/scripts/release_gate.py` | 4 | `BLOCKED: no verified_execution.json from actual native Linux sandbox test run` |

`MANIFEST.sha256` 保持 42 条路径与顺序不变：以 `git show HEAD:<path>` 逐条规范blob字节核对，仅 `README.md`、`README.zh-CN.md` 两条因本工作包同步而漂移；提交前用 `git hash-object` 计算待提交 README 内容对应 blob SHA 并替换，提交后以 python 脚本复核 42/42 与 HEAD blob 一致。`docs/WBS_v1.0.md`、本证据文件不在 MANIFEST 42 条路径内。

## 6. 边界声明、治理红线与待主会话补充项

- **边界声明**：`aiweb-ego` 与控制台 WebGL 视图仅是 `ego(lite)` 公开语义的确定性夹具参照，**不是**功能对等、协议一致、浏览器兼容、DOM / JS / 布局 / 渲染引擎、OS 沙箱、安全验收或持久化审计证据；不引用任何厂商自报营销数字；进程内 Space/Snapshot/交接/预算/经验与帧缓冲状态仅驻留内存、重启即丢失。
- **治理红线**：本节所称「完成」仅指交付物存在且可复现执行，不改变任何门槛达成状态或放行判定。G-P11-1..4 / G-P12 相关门槛全部未达成，56 项群组计划测试保持未执行，ADR/DEC 与 LICENSE 决策未签署，`verified_execution.json` 仍缺失，公网保持关闭，`release_gate.py` 保持 rc=4（BLOCKED）。
- **合并后主工作区最终复核已完成**：fmt/clippy/test rc=0（54 套件 1664 passed / 0 failed / 2 ignored）、23/23 离线校验器 rc=0、60/60 红绿门禁、`run_all.sh` rc=0、MANIFEST 42/42 HEAD blob 一致、有头窗口实机冒烟通过；`release_gate.py` 仍 rc=4（BLOCKED）。仅剩 ADR/DEC/LICENSE 权利人决策与真实原生 Linux 沙箱 P0 证据需权利人提供，代理不代签、不伪造。
