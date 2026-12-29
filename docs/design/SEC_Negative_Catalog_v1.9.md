---
document_id: AIPWE-SEC-CAT-010
name: "SEC 负例目录 v1.9（P11 Ego 对标语义与美式卡通真 3D 夹具守卫映射）"
version: 1.9.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-29
language: zh-CN
supersedes_note: "v1.0/v1.1/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7/v1.8 保留为历史记录，整文件 SHA-256 固定校验，不修改"
---

# AIPWE — SEC 负例目录 v1.9（P11 Ego 对标语义与美式卡通真 3D 夹具守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-010 |
| version | 1.9.0 |
| date | 2026-12-29 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001）；`docs/design/SEC_Negative_Catalog_v1.1.md`（AIPWE-SEC-CAT-002）；`docs/design/SEC_Negative_Catalog_v1.2.md`（AIPWE-SEC-CAT-003）；`docs/design/SEC_Negative_Catalog_v1.3.md`（AIPWE-SEC-CAT-004）；`docs/design/SEC_Negative_Catalog_v1.4.md`（AIPWE-SEC-CAT-005）；`docs/design/SEC_Negative_Catalog_v1.5.md`（AIPWE-SEC-CAT-006）；`docs/design/SEC_Negative_Catalog_v1.6.md`（AIPWE-SEC-CAT-007）；`docs/design/SEC_Negative_Catalog_v1.7.md`（AIPWE-SEC-CAT-008）；`docs/design/SEC_Negative_Catalog_v1.8.md`（AIPWE-SEC-CAT-009）；以上九者均为历史记录，整文件 SHA-256 固定校验，不修改 |
| 覆盖对象 | P11 Ego 对标功能 + 美式卡通真 3D：独立纯 std 有头二进制 `apps/aiweb-ego`（进程内 Space/Snapshot/handOff/页面归属/上下文预算/经验沉淀语义参照 + 软件 3D 管线）与本地回环控制台 `apps/aiweb-console` 原生 WebGL1 内嵌视图；两者与无头内核分离启动 |

## 0. 定位声明（必读）

1. 本目录是 **P11 Ego 对标语义与美式卡通真 3D 夹具守卫覆盖映射（FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE）**，全部条目均为 `fixture-only`，**非安全验收 / 非浏览器兼容 / 非 ego(lite) 功能对等或协议一致 / 非持久化审计证据 / 非渗透测试**，也不构成生产防护或真实环境门禁通过依据。这里只登记进程内夹具测试对指定非法输入、非法模式、平台回退、依赖/网络/落盘边界、语义参照不变量与渲染确定性是否显式拒绝、失效或保持。
2. 本目录的语义参照来源为 `docs/assessment/ego-lite-capability-alignment.md`（AIPWE-ASM-EGO-001，未签署研究稿）中的公开语义条目，**不引用厂商自报营销数字**（完成率、耗时、成本、每页 token 常数、内存节省比例等），**不主张**与 ego(lite) 功能对等、协议一致或浏览器兼容；真实账号/Cookie/Space 隔离与真实浏览器控制权均不在范围内。
3. 本目录覆盖的守卫测试引用路径以 `apps/aiweb-ego/tests/...` 与 `apps/aiweb-console/src/ui.rs` 为基准：`apps/aiweb-ego/tests/ego_contract_regressions.rs`（16 项 `red_p11_01_*` 契约/语义/3D 守卫）与 `apps/aiweb-console/src/ui.rs`（8 项 `red_p11_02_*` WebGL1 视图守卫），共 24 项。所有场景不加载真实网页、不发网络请求、不落盘；`apps/aiweb-ego` 不含 `aiweb-core` 或第三方 crate、不监听网络，与 `apps/aiweb-console`/`aiwebctl` 无共享进程或会话状态。
4. 夹具状态、帧缓冲与有界输出仅驻留进程内存，进程重启即丢失；`fixture-only` 断言不能升级为持久化审计证据，启动 banner 与日志边界仅为夹具声明。Fixture 红测通过 **不等于** 群组/对抗计划通过；`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**。
5. 对齐 Test_Design §8 红线：**未构建真实 OS 安全隔离与真实浏览器环境时，任何夹具守卫通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED，rc=4。DEC-02/DEC-03 未冻结前不得实现真实 DOM/JS/布局。
6. 覆盖程度定义：`fixture-only` = 仅有进程内夹具断言；真实环境（内核/网络/浏览器/DOM 与 JS 引擎/持久化/多进程/OS 沙箱）缺口不因本目录登记而消失。软件 3D 与 WebGL1 的 toon 分段光照、深度测试与描边仅证明夹具可视化管线存在且确定性可复现，非渲染引擎兼容结论。

## 1. 与 v1.0 .. v1.8 的关系

- v1.0、v1.1、v1.2、v1.3、v1.4、v1.5、v1.6、v1.7、v1.8 九个历史目录继续保留，不重写、不删改、不重编号；九者均做整文件 SHA-256 固定校验，任何字节改动都会使 v1.9 校验器失败。
- v1.9 新增 **P11 Ego 对标语义与美式卡通真 3D 夹具守卫映射**（第 2 节，按三个守卫模块独立成表，编号 `P11-SEC-01-01` 至 `P11-SEC-03-08`），登记 24 项负例输入/触发、期望错误变体或行为不变量与边界说明；历史目录中既有的 `fixture-only` 或“无守卫（仅计划）”判定不因 v1.9 而升级为真实环境证据。
- v1.9 不改变历史结论：真实网络、真实浏览器隔离、OS 沙箱、SSRF 实测与持久化审计类负例在本环境仍无法执行；`RED-*`/`SEC-*` 计划保持 `未执行`。

## 2. P11 Ego 对标语义与美式卡通真 3D 场景映射表

> 列说明：`夹具入口/触发` 指被测夹具的公开入口或构造方式；`期望结果` 为错误变体或行为不变量；`边界说明` 明确该断言只覆盖进程内夹具模型。所有表行均为 `fixture-only`，非安全验收；本目录不加载真实网页，不发网络请求，不落盘。

### 2.1 `ego_fixture_contract`（P11-01 独立 Ego 夹具契约与边界；守卫文件 `apps/aiweb-ego/tests/ego_contract_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查独立二进制 `aiweb-ego` 的 CLI 契约、依赖边界、平台失败关闭、网络与输出边界、非内核 banner、Space 隔离与 Snapshot 临时引用代际语义，不启动真实网页、不监听端口、不发起网络请求、不读写文件系统，进程内状态重启即丢失，非浏览器兼容、非 ego(lite) 功能对等、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P11-SEC-01-01 | 独立有头二进制接受 `--mode headless` 而越界承担无头内核能力 | 以 `--mode headless` 调用 `aiweb-ego` 参数解析入口 | 显式拒绝并返回可辨识错误变体与非零退出，不进入无头执行路径，不复用 `aiwebctl`/`aiweb-console` 语义 | `red_p11_01_headless_mode_refused` | fixture-only；纯参数契约校验，非安全验收 |
| P11-SEC-01-02 | 未知 Space 标识被静默创建或回退到默认工作区 | 传入白名单外 Space ID 与畸形 Space 参数 | 显式拒绝并返回未知 Space 错误变体，不构造工作区、不继承其它 Space 状态 | `red_p11_01_unknown_space_rejected` | fixture-only；进程内白名单匹配，非真实浏览器 Space/账号隔离 |
| P11-SEC-01-03 | 有头二进制引入 `aiweb-core` 或第三方 crate 依赖 | 检查 `apps/aiweb-ego/Cargo.toml` 依赖清单与源码导入 | 仅依赖 Rust std，不含 `aiweb-core` 与任何第三方 crate，与无头内核/控制台依赖图分离 | `red_p11_01_no_aiweb_core_dependency` | fixture-only；清单与导入静态检查，不修改授权声明 |
| P11-SEC-01-04 | 有头入口打开监听 socket 或发起网络出站 | 检查入口与 3D/视图调用链中的网络相关符号与常量 | 不创建监听器、不解析 DNS、不发起 HTTP/WebSocket 或任意 URL 请求 | `red_p11_01_no_network_listener_or_egress` | fixture-only；纯静态/进程内检查，公网保持关闭 |
| P11-SEC-01-05 | 启动 banner 宣称内核、浏览器兼容、ego 兼容或安全验收 | 读取启动 banner 与边界说明文本 | 明确声明 `fixture-only`、非 `aiweb-core`、非真实浏览器/DOM/JS、非 ego 对等、非安全验收、非持久化审计证据 | `red_p11_01_banner_declares_non_kernel_fixture` | fixture-only；文案存在性检查，非安全验收 |
| P11-SEC-01-06 | 输出/日志无界增长或写入审计日志文件 | 连续触发多轮场景输出与帧渲染并检查缓冲上限与文件写入路径 | 输出与日志缓冲有界并按上限截断，不创建/追加任何审计日志文件 | `red_p11_01_bounded_output_no_audit_file` | fixture-only；进程内存有界缓冲，进程重启即丢失 |
| P11-SEC-01-07 | 多 Space 夹具互相泄露页面/Snapshot/交接状态 | 构造多个 Space 并交叉访问其页面与临时引用 | Space 之间进程内状态严格隔离，跨 Space 引用显式拒绝，不共享会话或轨迹；不推断账号/Cookie 隔离 | `red_p11_01_space_isolation_fixture_only` | fixture-only；进程内隔离断言，非真实 Profile/账号隔离 |
| P11-SEC-01-08 | 页面变化后旧 Snapshot 临时引用仍被接受 | 递增页面代际后用旧代际的临时引用查询或解析 | 显式返回 `StaleSnapshot` 类错误变体，旧引用一律失效，未知引用显式拒绝 | `red_p11_01_snapshot_refs_stale_on_generation` | fixture-only；临时引用为抽象代际模型，非真实 DOM 快照 |

### 2.2 `ego_semantics_and_true_3d`（P11-01 Ego 对标语义参照与软件卡通 3D 管线；守卫文件 `apps/aiweb-ego/tests/ego_contract_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查进程内人机交接 epoch fencing、用户来源页保护、上下文预算失败关闭、经验沉淀准入，以及真实软件 3D 管线（透视投影、z-buffer、三角形光栅化、卡通分段 toon 光照、黑色粗描边、确定性帧）的不变量；不实现真实浏览器控制权、真实分词器、自动学习或持久化，非 ego(lite) 功能对等、非协议一致、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P11-SEC-02-01 | 用户接管后旧 epoch 的 Agent 交接或收回指令仍生效 | `takeOver` 递增 epoch 后以旧 epoch 调用交接/收回入口 | 旧 epoch 一律失效并返回 stale/fencing 错误变体，Agent 不得自行收回控制权 | `red_p11_01_handoff_epoch_fencing` | fixture-only；进程内 epoch fencing，非真实浏览器控制权 |
| P11-SEC-02-02 | Agent 关闭或改写用户来源页而越出页面归属边界 | 对未知来源/用户来源页面执行 Agent 关闭或写入请求 | 用户来源页默认受保护，请求显式拒绝并返回 unauthorized 错误变体 | `red_p11_01_user_origin_page_protected` | fixture-only；归属模型断言，非真实浏览器页面管理 |
| P11-SEC-02-03 | 超出上下文预算时静默丢弃 pinned 项或改变夹具状态 | 构造超预算与 pinned 项输入并触发预算准入 | 超预算显式失败关闭、夹具状态不变，pinned 项不静默丢弃；预算单位为抽象量 | `red_p11_01_context_budget_fails_closed` | fixture-only；抽象预算模型，非真实分词器或模型窗口估算 |
| P11-SEC-02-04 | 失败运行或跨域回放被沉淀为新经验条目 | 用失败运行与跨域参数调用经验沉淀入口 | 仅成功运行可沉淀，失败/非法域/跨域回放显式拒绝，不执行脚本、不落盘 | `red_p11_01_experience_only_successful_runs` | fixture-only；进程内经验模型，非自动学习或持久化 |
| P11-SEC-02-05 | 3D 渲染退化为 2D 贴图、无透视或无深度遮挡 | 构造远近重叠三角形并调用帧渲染入口 | 管线使用透视投影与逐像素 z-buffer 深度测试，近处三角形正确遮挡远处三角形 | `red_p11_01_true_3d_uses_z_buffer_and_perspective` | fixture-only；软件 3D 管线断言，非浏览器渲染引擎兼容 |
| P11-SEC-02-06 | 卡通风格缺失分段 toon 光照或黑色粗描边 | 检查光照量化阶梯与描边输出像素/描述 | 采用卡通分段 toon 光照并绘制黑色粗描边，非纯色平涂或写实连续光照 | `red_p11_01_cartoon_toon_shading_and_outline` | fixture-only；美式卡通视觉不变量，非商业美术素材 |
| P11-SEC-02-07 | 同一 3D 场景重复渲染产生帧间漂移或随机颜色 | 对同一固定场景连续调用帧渲染并比较输出 | 同输入逐字节一致、输出有界，不引入时间、随机数或外部资源 | `red_p11_01_render_frame_deterministic` | fixture-only；确定性帧断言，非 GPU 跨设备一致结论 |
| P11-SEC-02-08 | 非 Windows 平台静默降级或伪装成有头 3D 窗口 | 在非 Windows 目标或模拟非 Windows 构建条件下启动 | 显式失败关闭并返回平台不支持错误变体，不降级为无头或模拟实现 | `red_p11_01_non_windows_fails_closed` | fixture-only；平台边界断言，非 OS 沙箱证据 |

### 2.3 `console_webgl_cartoon_view`（P11-02 WebGL1 美式卡通 3D 控制台内嵌视图；守卫文件 `apps/aiweb-console/src/ui.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查本地回环控制台原生 WebGL1 着色器、深度测试、inverted hull 描边、卡通调色板、API 绑定与 Space/Snapshot/handOff 面板，以及无外部 URL、无 `innerHTML`、仅 `textContent` 与边界声明；不加载真实网页、不执行 DOM/JS 求值、不发网络请求、不落盘，进程内存状态重启即丢失，非浏览器兼容、非 ego(lite) 功能对等、非安全验收、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P11-SEC-03-01 | 视图缺失原生 WebGL1 toon 着色器或以纯 CSS 假 3D 代替 | 检查内嵌页面着色器源码与 WebGL1 上下文初始化 | 存在原生 WebGL1 顶点/片元着色器并实现卡通分段 toon 光照 | `red_p11_02_webgl_toon_shader_present` | fixture-only；源码/字符串断言，非 GPU 厂商兼容结论 |
| P11-SEC-03-02 | WebGL 视图关闭深度测试或省略描边 pass | 检查 WebGL 状态配置与绘制 pass 顺序 | 启用 `DEPTH_TEST` 深度测试，并以 inverted hull 反向外壳 pass 绘制黑色描边 | `red_p11_02_webgl_depth_test_and_outline_pass` | fixture-only；管线配置断言，非真实渲染引擎 |
| P11-SEC-03-03 | 内嵌页面引用外部 URL、CDN 资源或注入 `innerHTML` | 扫描视图 HTML/JS 字面量中的外链与动态 HTML 写入 | 不含外部 URL、外链资源或 `innerHTML`，公网保持关闭、无网络出站 | `red_p11_02_no_external_url_or_innerhtml` | fixture-only；静态字面量检查，非 CSP/沙箱验收 |
| P11-SEC-03-04 | 视图退化为写实灰模或缺失美式卡通调色板与墨线 | 检查调色板常量与墨线/描边绘制定义 | 具备明确美式卡通调色板与黑色墨线描边常量，且与 toon pass 一致 | `red_p11_02_cartoon_palette_and_ink_outlines` | fixture-only；视觉风格常量断言，非美术素材合规 |
| P11-SEC-03-05 | 3D 画布与夹具 API 脱钩，展示硬编码或外部场景数据 | 检查画布场景数据获取路径与既有夹具 API 调用 | 3D 场景数据绑定本地回环夹具 API，不接受外部 URL 或任意输入 | `red_p11_02_canvas_3d_scene_bound_to_api` | fixture-only；本地 API 绑定断言，非协议一致 |
| P11-SEC-03-06 | Space / Snapshot / handOff 面板缺失或伪造控制权状态 | 检查面板 DOM 结构与夹具状态字段映射 | 面板映射 Space 隔离、Snapshot 临时引用与 handOff/takeOver 夹具字段，不伪造真实浏览器控制权 | `red_p11_02_ego_space_snapshot_handoff_panels` | fixture-only；语义参照面板，非 ego(lite) 界面兼容 |
| P11-SEC-03-07 | 面板以 `innerHTML` 或脚本拼接写入不可信文本 | 检查面板文本写入方式 | 动态文本写入仅经 `textContent`；不构造带不可信内容的 DOM 节点，禁止 `innerHTML`/`eval`/`document.write` | `red_p11_02_textcontent_only_rendering` | fixture-only；文本写入断言，DEC-02/03 未冻结前不实现真实 DOM/JS |
| P11-SEC-03-08 | 页面文案暗示 ego 兼容、内核能力、安全验收或持久化审计 | 读取页面 banner 与边界声明常量 | 明确声明 fixture-only、非真实浏览器、非 ego 对等/协议一致、非安全验收、非持久化审计证据、进程重启即丢失 | `red_p11_02_fixture_boundary_declared` | fixture-only；文案存在性检查，非安全验收 |

## 3. 覆盖统计（fixture-only）

| 模块 | 守卫文件 | 场景行数 | 去重守卫数 | 覆盖程度 |
|---|---|---|---|---|
| `ego_fixture_contract` | `apps/aiweb-ego/tests/ego_contract_regressions.rs` | 8 | 8 | fixture-only |
| `ego_semantics_and_true_3d` | `apps/aiweb-ego/tests/ego_contract_regressions.rs` | 8 | 8 | fixture-only |
| `console_webgl_cartoon_view` | `apps/aiweb-console/src/ui.rs` | 8 | 8 | fixture-only |
| 合计 | — | 24 | 24 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

1. 本次**未修改** v1.0、v1.1、v1.2、v1.3、v1.4、v1.5、v1.6、v1.7、v1.8 九个历史目录的正文字节；v1.9 校验器对九者做整文件 SHA-256 固定校验，任何改动都会失败。
2. 本次**未改动**任何 Rust 源码、其它测试、WBS 主索引、README、LICENSE、ADR、DEC 或红绿门禁矩阵；`tests/scripts/run_all.sh` 与 `tests/scripts/run_all.ps1` 仅追加 P11/WBS 与 v19 校验行。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，56 项群组/对抗计划全部保持 `未执行`，公网保持关闭，`tests/results/verified_execution.json` 缺失，`release_gate` 仍为 BLOCKED（rc=4）；Space/Snapshot/交接/预算/经验与 3D 帧状态仅为进程内夹具展示，而非持久化审计证据。
4. 守卫函数名登记为 P11-01/P11-02 的实现契约；在 `apps/aiweb-ego/tests/ego_contract_regressions.rs` 与 `apps/aiweb-console/src/ui.rs` 合并落地后，`validate_sec_catalog_v19.py` 将逐一核验磁盘上 24 个 `fn <name>(` 定义。在具备真实浏览器、真实 OS 沙箱、可控网络出口与持久化审计的受控环境中，仍需补齐 P11 的真实环境负例证据；在此之前不得以本目录宣称生产防护、浏览器兼容、ego 兼容或持久化审计完成。
