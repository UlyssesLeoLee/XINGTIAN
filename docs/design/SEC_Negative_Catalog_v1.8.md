---
document_id: AIPWE-SEC-CAT-009
name: "SEC 负例目录 v1.8（P10 有头 GUI 模式分离夹具守卫映射）"
version: 1.8.0
status: FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE
date: 2026-12-28
language: zh-CN
supersedes_note: "v1.0/v1.1/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7 保留为历史记录，整文件 SHA-256 固定校验，不修改"
---

# AIPWE — SEC 负例目录 v1.8（P10 有头 GUI 模式分离夹具守卫映射）

| 字段 | 值 |
|---|---|
| document_id | AIPWE-SEC-CAT-009 |
| version | 1.8.0 |
| date | 2026-12-28 |
| status | `FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE` |
| 上游对齐 | `docs/design/SEC_Negative_Catalog_v1.0.md`（AIPWE-SEC-CAT-001）；`docs/design/SEC_Negative_Catalog_v1.1.md`（AIPWE-SEC-CAT-002）；`docs/design/SEC_Negative_Catalog_v1.2.md`（AIPWE-SEC-CAT-003）；`docs/design/SEC_Negative_Catalog_v1.3.md`（AIPWE-SEC-CAT-004）；`docs/design/SEC_Negative_Catalog_v1.4.md`（AIPWE-SEC-CAT-005）；`docs/design/SEC_Negative_Catalog_v1.5.md`（AIPWE-SEC-CAT-006）；`docs/design/SEC_Negative_Catalog_v1.6.md`（AIPWE-SEC-CAT-007）；`docs/design/SEC_Negative_Catalog_v1.7.md`（AIPWE-SEC-CAT-008）；以上八者均为历史记录，整文件 SHA-256 固定校验，不修改 |
| 覆盖对象 | P10 有头 GUI 模式分离（独立纯 std 二进制 `apps/aiweb-headed` / `aiweb-headed`，与无头夹具控制台 `aiweb-console`、无头 CLI `aiwebctl` 分离启动）：`headed_contract_cli` 核心契约与 CLI 分离、`headed_view_model` 夹具视图模型、`headed_window` Win32 桌面窗口外壳 |

## 0. 定位声明（必读）

1. 本目录是 **P10 有头 GUI 模式分离（独立有头夹具）守卫覆盖映射（FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE）**，全部条目均为 `fixture-only`，**非安全验收 / 非浏览器兼容 / 非持久化审计证据 / 非渗透测试**，也不构成生产防护或真实环境门禁通过依据。这里只登记进程内夹具测试对指定非法输入、非法模式、平台回退、依赖/网络/落盘边界不变量是否显式拒绝、失效或保持。
2. 本目录覆盖的守卫测试引用路径以 `apps/aiweb-headed/tests/...` 为基准：`headed_contract_cli` 与 `headed_view_model` 对应 `apps/aiweb-headed/tests/headed_contract_regressions.rs`，`headed_window` 对应 `apps/aiweb-headed/tests/headed_window_regressions.rs`。所有守卫函数名均按 P10 守卫映射逐项登记，全部为 `red_p10_01_*` / `red_p10_02_*` 集成测试；不加载真实网页、不发网络请求、不落盘，不依赖 `aiweb-core`，不与 `aiweb-console`/`aiwebctl` 共享进程或会话状态。
3. 视图模型文本、有界日志与窗口状态仅驻留进程内存，进程重启即丢失；`fixture-only` 断言不能升级为持久化审计证据，启动 banner 与日志边界仅为夹具声明。Fixture 红测通过 **不等于** 群组/对抗计划通过；`tests/results/test_registry.json` 中 **56 项群组/对抗计划全部保持 `未执行`**。
4. 对齐 Test_Design §8 红线：**未构建真实 OS 安全隔离与真实浏览器环境时，任何夹具守卫通过都不允许宣称生产防护完成。** 公网保持关闭；`tests/results/verified_execution.json` 缺失；`release_gate` 仍为 BLOCKED，rc=4。
5. 覆盖程度定义：`fixture-only` = 仅有进程内夹具断言；真实环境（内核/网络/浏览器/DOM 与 JS 引擎/持久化/多进程/OS 沙箱）缺口不因本目录登记而消失。

## 1. 与 v1.0 / v1.1 / v1.2 / v1.3 / v1.4 / v1.5 / v1.6 / v1.7 的关系

- v1.0、v1.1、v1.2、v1.3、v1.4、v1.5、v1.6、v1.7 八个历史目录继续保留，不重写、不删改、不重编号；八者均做整文件 SHA-256 固定校验，任何字节改动都会使 v1.8 校验器失败。
- v1.8 新增 **P10 有头 GUI 模式分离夹具守卫映射**（第 2 节，按三个守卫模块独立成表，编号 `P10-SEC-01-01` 至 `P10-SEC-03-08`），登记 `red_p10_01_*` / `red_p10_02_*` 集成守卫的负例输入/触发、期望错误变体或行为不变量与边界说明；历史目录中既有的 `fixture-only` 或“无守卫（仅计划）”判定不因 v1.8 而升级为真实环境证据。
- v1.8 不改变历史结论：真实网络、真实浏览器隔离、OS 沙箱、SSRF 实测与持久化审计类负例在本环境仍无法执行；`RED-*`/`SEC-*` 计划保持 `未执行`。

## 2. P10 有头 GUI 模式分离场景映射表

> 列说明：`夹具入口/触发` 指被测夹具的公开入口或构造方式；`期望结果` 为错误变体或行为不变量；`边界说明` 明确该断言只覆盖进程内夹具模型。所有表行均为 `fixture-only`，非安全验收；本目录不加载真实网页，不发网络请求，不落盘。

### 2.1 `headed_contract_cli`（P10-01 核心契约与 CLI 分离夹具；守卫文件 `apps/aiweb-headed/tests/headed_contract_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查独立二进制 `aiweb-headed` 的 CLI 契约、依赖边界、平台失败关闭、网络与输出边界及 banner 声明，不启动真实网页、不监听端口、不发起网络请求、不读写文件系统，视图模型与日志仅驻留进程内存、进程重启即丢失，非浏览器兼容、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P10-SEC-01-01 | 有头二进制接受 `--mode headless` 而越界承担无头内核能力 | 以 `--mode headless` 调用 `aiweb-headed` 参数解析入口 | 显式拒绝并返回可辨识错误变体与非零退出，不进入无头执行路径，不复用 `aiwebctl`/`aiweb-console` 语义 | `red_p10_01_headless_mode_rejected` | fixture-only；纯参数契约校验，非安全验收 |
| P10-SEC-01-02 | 未知 `--mode` 取值被静默当作默认模式放行 | 传入未知 `--mode` 字符串与空模式值 | 显式拒绝并返回非法模式错误变体，不静默回退到 `headed` 或 `headless` | `red_p10_01_unknown_mode_rejected` | fixture-only；进程内枚举校验 |
| P10-SEC-01-03 | 未知场景名被加载或逃逸出固定夹具白名单 | 传入白名单外 `--scenario` 与畸形场景参数 | 显式拒绝并返回未知场景错误变体，不构造视图模型、不执行任何外部输入 | `red_p10_01_unknown_scenario_rejected` | fixture-only；白名单纯内存匹配，不加载网页 |
| P10-SEC-01-04 | 非 Windows 平台降级为无头/模拟实现而非失败关闭 | 在非 Windows 目标或模拟非 Windows 构建条件下启动 | 显式失败关闭并返回平台不支持错误变体，不降级、不启动无头替代路径 | `red_p10_01_non_windows_fails_closed` | fixture-only；平台边界断言，非 OS 沙箱证据 |
| P10-SEC-01-05 | 有头二进制引入 `aiweb-core` 或第三方 crate 依赖 | 检查 `apps/aiweb-headed/Cargo.toml` 依赖清单与源码导入 | 仅依赖 Rust std，不含 `aiweb-core` 与任何第三方 crate，与无头内核/控制台依赖图分离 | `red_p10_01_no_aiweb_core_dependency` | fixture-only；清单与导入静态检查，不修改 `Cargo.toml` |
| P10-SEC-01-06 | 有头入口打开监听 socket 或发起网络出站 | 检查入口与视图/窗口调用链中的网络相关符号与常量 | 不创建监听器、不解析 DNS、不发起 HTTP/WebSocket 或任意 URL 请求 | `red_p10_01_no_network_listener_or_egress` | fixture-only；纯静态/进程内检查，公网保持关闭 |
| P10-SEC-01-07 | 启动 banner 宣称内核、浏览器兼容或安全验收 | 读取启动 banner 与边界说明文本 | 明确声明 `fixture-only`、非 `aiweb-core`、非真实浏览器/DOM/JS、非安全验收、非持久化审计证据 | `red_p10_01_banner_declares_non_kernel_fixture` | fixture-only；文案存在性检查，非安全验收 |
| P10-SEC-01-08 | 输出/日志无界增长或写入审计日志文件 | 连续触发多轮场景输出并检查缓冲上限与文件写入路径 | 输出与日志缓冲有界并按上限截断，不创建/追加任何审计日志文件 | `red_p10_01_bounded_output_no_audit_file` | fixture-only；进程内存有界缓冲，进程重启即丢失 |

### 2.2 `headed_view_model`（P10-02 夹具视图模型夹具；守卫文件 `apps/aiweb-headed/tests/headed_contract_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查进程内只读夹具视图模型的确定性、隔离性、有界性与边界文案，不启动窗口进程、不加载真实网页、不发网络请求、不读写文件系统，视图模型状态仅驻留进程内存、进程重启即丢失，非浏览器兼容、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P10-SEC-02-01 | 同一夹具场景重复构造视图模型产生漂移文本或随机状态 | 对同一固定场景重复调用视图模型构造与文本渲染 | 同输入同输出、字段顺序稳定，不引入时间、随机数或进程外状态 | `red_p10_02_view_model_deterministic_and_fixture_only` | fixture-only；进程内确定性断言，非持久化证据 |
| P10-SEC-02-02 | 视图模型接受不可信 URL / HTML 片段作为场景输入 | 向视图模型注入 `http://`、`https://` 与 HTML 标签文本 | 显式拒绝外部 URL 与 HTML 内容，仅接受白名单场景标识，不解析网页 | `red_p10_02_view_model_rejects_untrusted_url_or_html` | fixture-only；纯字符串白名单校验，不联网 |
| P10-SEC-02-03 | 有头视图模型与 `aiweb-console`/`aiwebctl` 共享会话或轨迹状态 | 构造有头视图模型并检查会话/轨迹/快照访问面 | 不引用、不读写 `aiweb-console` 会话/轨迹/快照，无共享进程或共享内存状态 | `red_p10_02_view_model_has_no_shared_console_session_state` | fixture-only；依赖与符号隔离检查 |
| P10-SEC-02-04 | 夹具日志条目无限累积导致无界内存增长 | 连续追加超过上限的日志条目并读取缓冲 | 日志缓冲严格有界并淘汰最旧条目，不丢弃边界声明，不写盘 | `red_p10_02_view_model_log_buffer_bounded` | fixture-only；上限为进程内常量，进程重启即丢失 |
| P10-SEC-02-05 | 视图模型隐含真实 DOM/JS/布局/渲染语义 | 检查视图模型输出与解析器实现 | 仅输出纯文本夹具视图，无 DOM 树、脚本求值、样式计算或布局/渲染实现 | `red_p10_02_view_model_no_dom_js_or_layout_semantics` | fixture-only；无 DOM/JS 引擎执行，非浏览器兼容结论 |
| P10-SEC-02-06 | 视图模型写入文件系统或访问平台配置存储 | 检查视图模型模块的 I/O 调用与路径常量 | 无文件写入、无审计日志落盘、无注册表或配置持久化访问 | `red_p10_02_view_model_no_filesystem_or_registry_access` | fixture-only；纯内存模型，非持久化审计证据 |
| P10-SEC-02-07 | 视图模型弱化或删除非内核 / 非安全验收边界文案 | 读取视图模型暴露的 banner 与边界说明字段 | `fixture-only`、非浏览器、非安全验收、进程内存、重启即丢失、非持久化审计证据等文案齐全 | `red_p10_02_view_model_banner_and_boundary_text_preserved` | fixture-only；文案存在性检查，非安全验收 |
| P10-SEC-02-08 | 视图模型重启后仍可恢复既有会话或日志状态 | 构造新视图模型实例并读取初始状态 | 新实例从空白进程内状态开始，无跨进程恢复、无持久化加载 | `red_p10_02_view_model_restart_clears_state` | fixture-only；进程重启即丢失，非持久化审计证据 |

### 2.3 `headed_window`（P10-03 Win32 桌面窗口外壳夹具；守卫文件 `apps/aiweb-headed/tests/headed_window_regressions.rs`）

本节全部条目均为 `fixture-only`，非安全验收；仅检查 Win32 桌面窗口外壳的平台边界、静态控件、事件/文本有界性与不变量，不加载真实网页、不启动 WebView/浏览器引擎、不发网络请求、不写盘，窗口状态仅驻留进程内存、进程重启即丢失，非浏览器兼容、非持久化审计证据、非渗透测试。

| 场景 ID | 负例场景 | 夹具入口/触发 | 期望结果（错误变体或行为不变量） | 守卫测试名 | 边界说明 |
|---|---|---|---|---|---|
| P10-SEC-03-01 | 窗口外壳在非 Windows 目标下静默降级或伪装成功 | 在非 Windows 条件下调用窗口构建入口 | 显式返回平台不支持错误变体并失败关闭，不创建任何跨平台替代窗口后端 | `red_p10_02_win32_window_only_on_windows` | fixture-only；平台边界断言，非 OS 沙箱证据 |
| P10-SEC-03-02 | Win32 窗口嵌入 WebView/浏览器控件或加载外部网页 | 检查窗口类、控件创建与窗口文本来源 | 仅使用 Win32 静态文本/按钮控件显示夹具视图文本，不含 WebView/浏览器控件与 URL 导航 | `red_p10_02_win32_window_static_controls_no_webview` | fixture-only；控件常量检查，不加载真实网页 |
| P10-SEC-03-03 | 窗口外壳创建监听 socket 或触发网络出站 | 检查窗口初始化、消息处理与资源清理路径 | 无 socket、无 DNS、无 HTTP/WebSocket 调用，公网保持关闭 | `red_p10_02_win32_window_no_network_sockets` | fixture-only；静态/进程内检查，不联网 |
| P10-SEC-03-04 | 窗口消息处理执行 HTML/JS 或动态代码 | 检查消息循环处理器与文本渲染调用 | 仅以纯文本设置控件内容，无 `eval`、脚本宿主、DOM 或布局求值 | `red_p10_02_win32_window_no_script_or_html_execution` | fixture-only；无 DOM/JS 引擎执行，非浏览器兼容结论 |
| P10-SEC-03-05 | `WM_CLOSE` 未清理窗口资源或进程悬挂 | 向窗口消息循环投递关闭消息 | 正常释放窗口资源并退出消息循环，不残留后台线程或监听 | `red_p10_02_win32_window_wm_close_exits_cleanly` | fixture-only；进程内消息断言 |
| P10-SEC-03-06 | 窗口生命周期写入磁盘审计日志或转储用户数据 | 检查打开、消息处理与关闭路径的文件 I/O | 不创建、不追加任何审计日志或状态文件，不落盘 | `red_p10_02_win32_window_no_disk_audit_write` | fixture-only；进程内存状态，进程重启即丢失 |
| P10-SEC-03-07 | 窗口事件队列或控件文本无界增长 | 连续投递事件与长文本并检查缓冲约束 | 事件与控件文本缓冲有界并截断，不因超额输入突破上限 | `red_p10_02_win32_window_bounded_event_and_text_buffers` | fixture-only；进程内有界缓冲，非安全验收 |
| P10-SEC-03-08 | 窗口标题/静态文案暗示内核或安全验收结论 | 检查窗口标题、静态文本与 banner 常量 | 明确声明独立有头夹具、非 `aiweb-core`、非浏览器兼容、非安全验收、非持久化审计证据 | `red_p10_02_win32_window_non_kernel_boundary_banner` | fixture-only；文案存在性检查，非安全验收 |

## 3. 覆盖统计（fixture-only）

| 模块 | 守卫文件 | 场景行数 | 去重守卫数 | 覆盖程度 |
|---|---|---|---|---|
| `headed_contract_cli` | `apps/aiweb-headed/tests/headed_contract_regressions.rs` | 8 | 8 | fixture-only |
| `headed_view_model` | `apps/aiweb-headed/tests/headed_contract_regressions.rs` | 8 | 8 | fixture-only |
| `headed_window` | `apps/aiweb-headed/tests/headed_window_regressions.rs` | 8 | 8 | fixture-only |
| 合计 | — | 24 | 24 | 全部为 fixture-only，非安全验收 |

## 4. 未变更声明与下一步

1. 本次**未修改** v1.0、v1.1、v1.2、v1.3、v1.4、v1.5、v1.6、v1.7 八个历史目录的正文字节；v1.8 校验器对八者做整文件 SHA-256 固定校验，任何改动都会失败。
2. 本次**未改动**任何 Rust 源码、其它测试、WBS 主索引、README、LICENSE、ADR、DEC 或红绿门禁矩阵；`tests/scripts/run_all.sh` 与 `tests/scripts/run_all.ps1` 仅追加 P10/WBS 与 v18 校验行。
3. 本次**未把任何场景标记为安全验收结论**；所有条目维持 `fixture-only`，56 项群组/对抗计划全部保持 `未执行`，公网保持关闭，`tests/results/verified_execution.json` 缺失，`release_gate` 仍为 BLOCKED（rc=4）；有头视图模型与窗口状态仅为进程内夹具展示，而非持久化审计证据。
4. 守卫函数名登记为 P10-01..P10-04 的实现契约；在 `apps/aiweb-headed/tests/headed_contract_regressions.rs` 与 `apps/aiweb-headed/tests/headed_window_regressions.rs` 合并落地后，`validate_sec_catalog_v18.py` 将逐一核验磁盘上 24 个 `fn <name>(` 定义。在具备真实浏览器、真实 OS 沙箱、可控网络出口与持久化审计的受控环境中，仍需补齐 P10 有头模式的真实环境负例证据；在此之前不得以本目录宣称生产防护、浏览器兼容或持久化审计完成。
