---
title: P20 路线预研 POC 实跑与 Chromium 参考测试（Oracle）执行证据
status: DRAFT_PENDING_SIGNATURE
document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
branch: dev
baseline_head: f578514f75c694e64fb573e7ffde1f9e8f8c819f
scope: repository-external POC execution evidence and external Chromium oracle only
---

# P20 路线预研 POC 实跑与 Chromium 参考测试（Oracle）执行证据

本报告汇总 2026-12-31 在仓库外工作区完成的 Boa 基线 POC 复跑与 release 基准、路线 B OS 进程 worker 隔离原型、路线 C 纯 `std` RFC 6455 + CDP 原型，以及外部 Chromium Playwright Oracle 实跑结果。所有关键数值与哈希均由 Python 直接读取已归档 JSON 生成。

**效力与红线声明**：本报告 `status: DRAFT_PENDING_SIGNATURE`，`document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`。**不批准路线 B 或路线 C、不冻结任何 ADR 或 DEC、不构成浏览器兼容性验收或安全验收、不修改发布门语义**。路线 B 维持 `退回补证 / 未冻结`，路线 C 维持 `仅仓库外预研 / No-Go 不进主线`。所有签署栏保持空白，供人类法定角色后续决策。

## 0. 执行范围与治理红线核验

- 仓库路径（Python 发现）：`F:\XINGTIAN`；分支 `dev`；本任务起始 HEAD `f578514f75c694e64fb573e7ffde1f9e8f8c819f`。
- 仓库外工作根：`F:\XINGTIAN_wt`（`EXT`）；预研 POC 原始归档目录：`F:\XINGTIAN_poc`（`POC_ARCHIVE`）。构建与运行目标目录、临时目录均在 F: 盘仓库外路径。
- Git 跟踪文件工作区相对 HEAD 的 `git diff` 为空；未跟踪项仅为本次新增证据目录与报告、预存 `.workbuddy/memory/*.md` 与预存 `.miora` 文件，预存未跟踪项未被改动。
- 下表治理校验均为只读复核或仓库自带只读脚本实测；本次执行未运行 `git add`、`git commit` 或 `git push`。

| 治理项 | 核验方法 | 实测结果 | 红线状态 |
| --- | --- | --- | --- |
| `Cargo.toml` 与 `Cargo.lock` | `git diff HEAD` 逐路径比对 | 0 行差异 | 未触碰，纯 `std` 零第三方依赖不变 |
| `LICENSE` 与 `docs/supply_chain/SBOM.json` | `git diff HEAD` 与 SBOM 口径核对 | 0 行差异 | 未引入第三方依赖，SBOM 未改 |
| `tests/results/test_registry.json` | `git diff HEAD` 与 JSON 读取 | 0 行差异，`test_cases` 共 56 项且 56 项状态均为 `未执行` | 不提前标记通过 |
| `tests/scripts/run_all.sh` 与 `tests/scripts/run_all.ps1` | `git diff HEAD` | 0 行差异 | 测试入口未改 |
| `tests/scripts/release_gate.py` | `git diff HEAD` 为空，并实际运行 `python tests/scripts/release_gate.py` | 脚本 0 行差异；实测 **`rc=4`**（`BLOCKED`） | 发布门未放宽、未放行 |
| 发布门阻断理由 | `release_gate.py` 输出 | 缺少来自原生 Linux 沙箱真实测试运行的 `verified_execution.json` | `tests/results/verified_execution.json` 确认不存在 |
| `MANIFEST.sha256` | 文件本身 0 行 diff；42 条哈希与 `git show HEAD:<path>` blob SHA-256 比对 | **42/42** 条目与 HEAD blob 匹配（工作区 CRLF 换行不影响 blob 比对结论） | 未触碰 |
| `docs/adr` 与 `docs/design/P20_Engine_Route_ADR_Preparation.md` | `git diff HEAD` 及头部 `status` 读取 | 0 行差异；16 份 `ADR-*.md` 全部 `DRAFT_PENDING_SIGNATURE`，P20 准备文档同为 `DRAFT_PENDING_SIGNATURE` | 草案未签，未冻结 ADR/DEC |
| 供应链校验器 | `python tests/scripts/validate_supply_chain.py`（归档后实测） | `rc=0`（5 个 workspace 包、0 个第三方 crate；LICENSE 不一致已有未签备忘录记录） | 基线一致 |
| 追溯性校验器 | `python tests/scripts/validate_traceability.py`（归档后实测） | `rc=0`（157 需求、81 控制项、34 继承加 22 红测均未执行、路径可解析） | 追溯未篡改 |
| 预研原始归档完整性 | `baseline_summary.json` 中 `poc_archive_integrity` | 检查 `2137` 个文件，新增 0、删除 0、修改 0 | `F:\XINGTIAN_poc` 未动 |
| 残留 POC 进程 | 运行结束 CIM 查询 `route_b_worker*` 及带 POC profile 参数的 Chrome，并汇总各 JSON | `route_b_worker` JSON `remaining_worker_processes=0`；路线 C `remaining_chrome_with_poc_profile_prefix=0`；本次 CIM 实测 0 个残留 | **0** 残留 POC 进程 |

## 1. Chromium Playwright Oracle 实跑结果

### 1.1 运行环境与历史对照

| 项目 | 2026-12-19 历史 Oracle | 本次 2026-12-31 Oracle |
| --- | --- | --- |
| Node | `v22.23.4` | `v22.23.4` |
| `@playwright/test` | `1.56.1` | `1.56.1` |
| Chromium 产品与构建 | `141.0.7390.37`（playwright build `v1194`） | `158.0.8127.18`（本地缓存目录 `chromium-1254`，Playwright 声明期望修订号 `chromium-1194`） |
| 实际可执行文件 | 历史缓存 `chromium-1194` 对应 Chromium | `C:\Users\leo19\AppData\Local\ms-playwright\chromium-1254\chrome-win64\chrome.exe`（已核验文件存在：true） |
| 用例文件与结果 | `chromium-oracle.spec.ts` 2 passed / 0 failed | 同一未修改 spec，2 passed / 0 failed / 0 skipped |

历史引用来源为 `evidence/chromium_oracle_bootstrap_2026-12-19.md` 原文表格字符串 `141.0.7390.37（playwright build v1194）`。本机当前缓存使用的是 `chromium-1254` 下的 `chrome.exe`，而 Playwright 1.56.1 默认查找的修订号元数据仍记录为 `chromium-1194`，二者差异由外置配置显式桥接。

### 1.2 两次尝试与精确结果

1. **Attempt 1（`rc=1`，结果 `failed_to_launch`）**：外置配置仅在顶层 `use.executablePath` 指定路径，Playwright 1.56.1 在 `headless: true` 下默认采用 `chromium-headless-shell` 渠道，忽略顶层 `executablePath` 并寻找缺失的 `chromium_headless_shell-1194`（headless shell 二进制不存在），用例因找不到可执行文件未能启动，`rc=1`。原始日志在仓库外 `F:/XINGTIAN_wt/p20_run/oracle/playwright_run.log`。
2. **Attempt 2（`rc=0`，结果 `passed`）**：外置配置改为 `use.browserName: 'chromium'`、`channel: 'chromium'`、`headless: true`，并在 `launchOptions.executablePath` 指向缓存 `chromium-1254` 的 `chrome.exe`；`outputDir` 指向仓库外 `F:\XINGTIAN_wt\p20_run\oracle\test-results`，仅 JSON reporter 写入归档证据目录。
3. **Attempt 2 统计**：`expected=2`、`unexpected=0`、`skipped=0`、`flaky=0`，即 **2 passed / 0 failed / 0 skipped / 0 flaky**；`stats.duration` 为 `110973.001` ms（`run_metadata` 记为 `110973.0` ms），报告 `startTime` 原样为 `2027-01-01T07:24:15.913Z`（机器时钟 UTC 时间戳原样保留）。
4. **单用例耗时**：`run_metadata.json` 的 `test_durations_s` 为 `2.5` s 与 `0.295` s；`chromium_oracle_report.json` 对应原始毫秒值为 `2509` ms（用例 `oracle: locator re-resolution + fill + submit`）与 `295` ms（用例 `oracle: form value changes without HTML attribute mutation`）。

### 1.3 完整性哈希与边界声明

- spec 路径 `tests/playwright/specs/chromium-oracle.spec.ts`：元数据 `spec_unmodified_from_git=true`，`spec_sha256` 为 `8153be09de959cc5e646cec7693e05acbe10285c341df0094d0472e5a3d2878f`。
- JSON 报告归档哈希：`report_json_sha256` = `fa89ec8530d77b1163da74913b15b6ace728d916d7fb7f4270b0662c96aaeda9`；Python 重新计算归档文件 `chromium_oracle_report.json` 的 SHA-256 与该值逐字符一致。
- **边界**：测试仅在**外部真实 Chromium** 上加载 `tests/fixtures/forms.html`，**不运行 `aiweb-native` 或 `aiweb-core`**。Oracle 通过只说明参考浏览器行为符合该 spec 预期，**不证明本项目自研引擎具备浏览器兼容性**，不改变 56 项群组计划测试的 `未执行` 状态，也不改变 `release_gate.py` 的 `rc=4`（BLOCKED）结论。

## 2. 基线 POC 复跑与 Boa release 基准

### 2.1 Boa debug/release 绿套件与红测复跑

基线复跑在 `F:\XINGTIAN_wt\p20_run\baseline` 离线进行，Rust 工具链为 `rustc 1.100.1 (20ddd0171 2026-11-25)`、Cargo `cargo 1.100.1 (3acc79c0c 2026-11-05)`（`cargo_offline=true`）。

- Boa 版本取自 `boa_results_debug.json` 的 `boa_version=0.22.0`，bench 迭代数 `40`。debug 绿套件进程 `rc=0`、`core_pass=true`（原始核心通过标志 `core_pass_raw="true"`，即**核心绿套件通过**）。`R1_infinite_loop`、`R2_cross_context`、`R3_compute_budget`、`R4_dom_host` 与 `Promise_microtask` 各检查项均为 true。运行 stderr 中的 host panic 文本来自 R4 `catch_unwind` 预期捕获路径，进程最终 `rc=0`。
- Boa release 绿套件 `build_rc=0`、`run_rc=0`、`core_pass=true`，`pass=true`。
- Boa 4 项红测为预期失败的负向断言（`red_all_passed=true`），各自退出码均为 `101`（断言失败属预期红证据，非基础设施错误）：

| 红测键（直接取自 `baseline_summary.json` 的 `boa_red`） | 退出码 `rc` | 十六进制退出码 | `expected_nonzero` | `pass` |
| --- | --- | --- | --- | --- |
| `microtask_order` | 101 | `0x65` | `true` | `true` |
| `host_leak` | 101 | `0x65` | `true` | `true` |
| `panic_escape` | 101 | `0x65` | `true` | `true` |
| `license_trace` | 101 | `0x65` | `true` | `true` |

### 2.2 Boa debug 与 release 性能对比

以下数值直接读自 `baseline_summary.json`、`boa_results_debug.json`、`boa_results_release.json` 与 `boa_release_vs_debug.json`；百分比优先取 JSON 已存字段，构建/运行墙钟与二进制体积变化由 Python 计算。

| 指标 | debug | release | release 相对 debug 变化 |
| --- | --- | --- | --- |
| 构建墙钟时间（s） | 82.925 | 77.871 | -6.095%（Python 计算） |
| 二进制体积（bytes） | 15685632 | 13196288 | -15.870%（Python 计算） |
| 二进制体积（MiB） | 14.959 | 12.585 | 减小约 2.374 MiB |
| 套件运行墙钟（s） | 22.145 | 9.626 | -56.532%（Python 计算） |
| `Context` 构建 p50（µs） | 1219.3 | 239.2 | -80.382%（降幅 80.382%） |
| `Context` 构建 p95（µs） | 1465.3 | 334.0 | -77.206% |
| build + eval p50（µs） | 6517.6 | 777.6 | -88.069% |
| build + eval p95（µs） | 6909.3 | 1144.1 | -83.441% |
| JSON 往返吞吐（MiB/s，payload 37791 B） | 1.0786 | 4.6134 | +327.721% |
| 结束峰值 RSS（MiB，`rss_end_peak_mib`） | 416.328 | 412.805 | -0.846% |

**内存解释**：release 峰值 RSS 约 **412.8 MiB（约 413 MiB）**，与 debug 的 416.328 MiB 仅差 -0.846%。而 release 结束时常驻内存 `rss_end_now_mib=15.539` MiB、初始 RSS `rss_start_now_mib=6.137` MiB；结合第 3 节独立 worker 短任务峰值 RSS 仅约 8.15 MiB，可见基线约 413 MiB 峰值主要由 benchmark 测试负载（如宿主/DOM/内存压力用例）推高，不是空 `Context` 或最小 worker 进程的基础内存底数，release 编译优化也不会消除该负载峰值。

### 2.3 html5ever、trait-red、许可证闭包与 Stylo 元数据

- **html5ever（18 个用例）**：`green_rc=0`，绿套件断言 `PASS`；整树完全一致 `exact_full_tree_matches=0/18`（0%），body 片段完全一致 `body_fragment_exact_matches=5/18`（**27.78%**，Python 计算 `27.777778%`）；平均 tag multiset F1 = `0.55873`，平均父子 tag 边 F1 = `0.461047`；`html5ever_panics=0`、自研解析器 `self_parser_panics=0`。
- **html 红测**：`recovery`、`geometry`、`license` 三项预期失败 `rc` 均为 `101`（三项各自 `pass=true`，`red_all_passed=true`）。其中 geometry 的 `reason_token` 与 `geometry_oracle_status` 均为 `partial_oracle_not_installed`，说明几何 oracle 仍未安装、红测缺口如实保留而**未放宽判据**。注意这些差异只证明 html5ever 不变量与零 panic，不证明自研 HTML 解析器与 html5ever 等价。
- **trait-red**：`rustc` 编译退出码 `trait_red_rc=1`，首个错误为 `error[E0053]: method `parse` has an incompatible type for trait`，`trait_red_pass=true`，证明错误 `TreeSink` 签名在类型检查阶段即被拒绝。
- **许可证闭包**：Boa 全目标第三方 `name@version` 唯一数 `135`（唯一包名 133），Windows MSVC 过滤后 **131**（唯一包名 129），`cargo metadata` 包含根包共 136 包；HTML 对应为 **35 / 30**（含根包 metadata 计数 36）。两侧 `archived_full_target` 分别为 135 与 35，`matches_archived_closure`、`license_groups_equal_archived`、`packages_detail_equal_archived`、`cargo_lock_sha256_equal_archived` 全为 `true`。
- **闭包差异说明**：非 allowlist 直接标记数为 Boa 15、HTML 1，与归档审计脚本输出完全一致；JSON 记录多数为 `Unlicense OR MIT`、`MIT OR Apache-2.0` 等含宽松 OR 分支的表达式（`r-efi` 亦含 MIT/Apache 选项），但按政策保留未审标记与 `DRAFT_PENDING_SIGNATURE`。`cargo tree` 哈希差异仅因首行嵌入仓库外根 manifest 绝对路径，第 2 行起逐字节一致且 `Cargo.lock` SHA-256 完全一致。
- **Stylo 仅元数据**：`metadata_only=true`、`metadata_rc=0`、`packages_len=143`（cargo metadata 包条目计数，含根包口径）、`stylo_0_26_0_present=true`、`stylo_compiled=false`（原因：`per P20 doc policy: no full Stylo compile spike authorized`），严格遵守不做完整 Stylo 编译 spike 的政策。

## 3. 路线 B：Boa OS 进程 worker 隔离原型（新增实证）

### 3.1 工程位置、依赖与类型边界

- 仓库外源码目录：`F:\XINGTIAN_wt\p20_run\route_b_worker`（`str(route_b_dir)`）。包名 `route_b_worker_poc`，`edition = "2021"`，manifest 含独立 `[workspace]` 避免并入交付 workspace；直接依赖只有 `boa_engine = { version = "=0.22.0", default-features = false }`，其余能力来自 `std`（未直接引入 `serde` 等 crate；`Cargo.lock` 中 serde 系列条目均为 Boa 传递依赖，`Cargo.lock` 共 136 个 `[[package]]`）。
- 离线构建与单测：`cargo build --release --offline` `rc=0`；`cargo test --release --offline` 通过 **9 通过 / 0 失败 / `rc=0`**（cargo test --release --offline）。release 全套控制器 `suite_rc=0`、`all_cases_passed=true`、`suite_total_ms=6060.003`。
- **协议**：基于子进程 stdin/stdout 管道的长度前缀 JSON 帧，请求帧头 `LEN <n>`（响应帧头 `RES <n>`），后接 `n` 个原始 UTF-8 JSON 字节与换行；帧长上限 64 MiB（67,108,864 B），拒绝超大伪造长度头。脚本字段为 `script_hex`（JS UTF-8 源码的小写 hex 编码），在 worker 内先 hex 解码并校验 UTF-8，再交给 Boa `eval`，随后 `run_jobs()` 驱动微任务。
- **类型边界**：`Request` 仅含 `request_id: String`、`script_hex: String`、`flags: u64`；`Response` 仅含 `request_id`、`status`、`result`、`error_kind`（均 `String`）、`worker_elapsed_ms: f64`、`worker_peak_rss_bytes: u64`、`worker_pid: u64`。字段类型集合只有 `String`、`u64`、`f64`，**零 Boa `JsValue` 句柄跨 IPC**，汇总字段 `protocol_type_boundary_verified=true`，单测源码扫描禁止 `JsValue`/`JsObject`/`Context` 等句柄类型进入结构体。

### 3.2 全部用例实测结果（release，逐字段读取 `cases`）

| 用例键 | 实测关键数据（全部来自 JSON） | `passed` |
| --- | --- | --- |
| `T1_normal_eval_and_host_bridge` | `host_sum(19, 23)` 返回 `result="42"`（`status="ok"`），worker 内部 `1.074` ms、父端总计 `31.065` ms、worker 峰值 RSS 8417280 B；Promise 微任务经 `run_jobs()` 后 `__r.join(',')` 得 `result="10"`，worker 内部 `1.384` ms、父端总计 `26.236` ms | `true` |
| `T2_cross_process_global_isolation` | worker A（PID 34404）写入秘密后读取结果为 `SECRET_FROM_A`；独立 worker B（PID 2404）读取为 `UNDEFINED_IN_B`，`distinct_pids=true`；跨进程全局隔离与句柄类型边界均验证（worker 内部 1.132 / 1.117 ms） | `true` |
| `T3_native_host_hang_external_kill_and_recovery` | 原生宿主挂起 `host_sleep_ms(30000)`：外部墙钟截止 `1500` ms 由父 watchdog 杀死（`killed_by_parent_watchdog=true`，`reaped_via_wait=true`），`kill_reap_ms` = **7.657 ms**，父端总耗时 `parent_total_elapsed_ms` = **1517.356 ms**（等待响应耗时 1509.621 ms）；随后全新 worker（PID 3576，不同于被杀 PID 41080）执行 `6*7` 得 `42`，总耗时 **25.568 ms**。附带纯 JS 循环内部预算触发 `error_kind="engine_runtime_limit"`（worker 内部 103.296 ms，未由父端强杀） | `true` |
| `T4_infinite_js_loop_external_deadline` | `while(true){}` 在 10,000,000 次循环迭代上限下由引擎内部终止（`loop_limit_10m_terminated_internally=true`，`error_kind="engine_runtime_limit"`，worker 内部 115.484 ms、父端总计 141.279 ms）；包裹 JS `try/catch` 后仍返回 error，`try_catch_swallowed_loop_limit=false`（`try_catch_swallowed=false`，worker 内部 126.086 ms）；关闭循环上限（flag bit 0）后同一死循环只能由外部 watchdog 在截止 `3000` ms 后杀死并回收，`loop_limit_disabled_parent_total_ms` = **3022.015 ms**（约 3022 ms），事后健康检查得 `2` | `true` |
| `T5_host_panic_containment` | `host_panic` 触发 Rust panic，被 worker 内 `catch_unwind` 捕获（路径 `worker_catch_unwind_exit0`），回传 `status="error"`、`error_kind="host_panic_caught"`、`result="caught Rust panic: host boom from native"`；worker 退出码 `worker_exit_code=0`，未被父 watchdog 杀死，父进程存活 `parent_survived=true`，父端总耗时 26.942 ms；新 worker 计算 `40+2` 得 `42` | `true` |
| `T6_protocol_forgery_negative_red_test` | 5 类伪造输入全部拒绝且不执行脚本（`script_never_executed=true`）：非 hex `script_hex` rc=2、坏帧头 `GARBAGE_LINE` rc=2、超大帧头 `999999999999`（超过 67108864 上限）rc=2、缺 `script_hex` 字段 rc=2、hex 解码后非法 UTF-8 rc=2，均输出 `PROTOCOL_ERROR` 到 stderr；故意红控 `--red-expect-failure` 退出码 `red_expect_failure_rc=101`（断言故意不匹配，负控有效） | `true` |
| `T7_cold_worker_spawn_bench` | 冷启动进程完整往返 **20 次**：父端总耗时 `p50=26.734 ms`、`p95=32.573 ms`（`min=24.333`、`max=34.129` ms），全部返回 `2` 并完成 `wait` 回收（`all_results_2_and_reaped=true`）；worker 内部 eval 自身 `p50` 仅 **1.048 ms**；worker 峰值 RSS 区间 8540160–8556544 B（约 8.145–8.160 MiB） | `true` |
| `BONUS_job_object_256mib_memory_limit` | Windows Job Object 进程内存上限 `limit_bytes=268435456`（256 MiB），分配 64×16 MiB（1 GiB）字符串脚本被 OS 内存上限约束（`constrained=true`，`response=null`），进程以 failfast 退出码 `-1073740791`（`0xC0000409`）终止且 `reaped=true`，未被父 watchdog 强杀；`parent_total_ms` = **145.215 ms**（约 145 ms），`child_peak_rss_bytes` = 8720384 B（约 **8.32 MiB**），stderr 记录大块内存分配失败，父进程不受损 | 已实测受限 |

### 3.3 Boa 运行时预算 API 的核实事实

直接引用汇总 JSON 的 `boa_runtime_limit_note`：`Boa 0.22 instructions_remaining is fuzz-feature-gated (#[cfg(feature = "fuzz")]) and unavailable with default-features=false; POC uses runtime_limits_mut().set_loop_iteration_limit(10_000_000) + set_recursion_limit(256).`。

补充源码核查结论：`instructions_remaining` 位于 `ContextBuilder` 且带 `#[cfg(feature = "fuzz")]` 门控，VM 的 `NoInstructionsRemain` 递减检查同样受 `fuzz` feature 门控。在本原型要求的 `default-features = false`（不启用 `fuzz`）下，该指令数预算 API 不可用，只能使用 `set_loop_iteration_limit(10_000_000)` 与 `set_recursion_limit(256)`。这解释了为何纯 JS 循环能被内部循环上限终止（且 JS `try/catch` 无法吞掉引擎级 `RuntimeLimitError`），但原生宿主函数 `host_sleep_ms(30000)` 内阻塞或关闭循环上限后的死循环不受其约束，**外部进程级墙钟 watchdog 与 `kill` + `wait` 回收是必需的兜底层**。

### 3.4 工程权衡与明确未覆盖边界

1. **进程隔离实证闭合的风险**：IPC 只传 `String`/`u64`/`f64` 使原始 `JsValue` 闭包或 ArrayBuffer 句柄在类型与地址空间双重层面无法跨请求泄漏（对应旧同进程 POC `host_leak` 通道）；原生宿主挂起可被外部 watchdog 在预算内强杀并回收，父进程与其他会话不受牵连（闭合原生挂起穿透预算问题）；宿主 Rust panic 被限制在 worker 内（`catch_unwind` 加独立地址空间，闭合 `panic_escape` 对父进程的威胁）；Job Object 提供了操作系统级 256 MiB 内存硬上限实证。
2. **冷启动开销与池化必要性**：冷启动进程完整往返 p50 = **26.734 ms**，而同机 release 进程内创建 `Context` p50 为 **239.2 µs**（约 0.2392 ms），二者比值由 Python 计算为 **111.76 倍**（约 110 倍量级）；即便单请求 worker 内部 eval 仅 1.048 ms，进程创建与回收开销仍占绝对主导。因此若面向吞吐或并发会话落地路线 B，**必须采用预热 worker 池复用**，而非每请求冷启动新进程。
3. **池化重新引入的风险（本原型未测试）**：本原型绝大多数用例采用“每请求/每隔离场景一个新进程”，天然规避了跨请求残留状态。**worker 池复用未被本原型验证**，一旦复用将重新引入：`globalThis` 遗留全局变量或污染跨请求泄漏、未完成的 Promise 微任务/定时器队列残留、循环或递归预算计数器重置不彻底、异常后 `Context` 内部状态污染、宿主回调闭包跨请求捕获状态等问题。池化方案必须另配“请求前后全局快照与沙箱重置、剩余微任务/定时器清空或销毁重建、污染负样本红测”，不能由本原型直接外推为已解决。

## 4. 路线 C：纯 `std` RFC 6455 + CDP 原型（新增实证）

### 4.1 实现、依赖与运行环境

- 仓库外源码目录：`F:\XINGTIAN_wt\p20_run\route_c_cdp`（由 Python 在 `EXT/p20_run` 下按含 `route_c` 且非 `_out` 解析）。包名 `route_c_cdp_poc`，含独立 `[workspace]`，`[dependencies]` 为空；`Cargo.lock` 的 `[[package]]` 计数 `cargo_lock_package_count=1`（唯一包即 `route_c_cdp_poc`），**零第三方依赖**。
- 离线构建与测试：`cargo build --release --offline` `rc=0`；`cargo test --offline` 实测 **15/15 通过（`passed=true`，`rc=0`）**；Python 独立复核 `all_verifications_passed=true`。
- **手写协议栈**：`src/sha.rs` 手写 SHA-1（标准测试向量通过），手写 Base64 与 WebSocket 握手（RFC 6455 §4.2.2 Accept 向量 `s3pPLMBiTxaQ9kYGzzhZRbK+xOo=` 通过，错误 `Sec-WebSocket-Accept` 在真实 loopback socket 上被拒绝）。客户端帧始终 mask（`masked_client=true`），服务端帧必须不 mask；支持 7/16/64 位长度、continuation 分片重组、控制帧交错与 Ping/Pong 自动应答；**在分配 payload 前校验 64 MiB（67,108,864 B）上限**；RSV 位必须全 0（不协商 `permessage-deflate`）。`src/json.rs` 手写 JSON 解析/序列化（含 Unicode 码位转义 与代理对处理）。读帧中途超时不伪报干净帧边界（仅在零字节消费的帧边界返回超时）。
- **目标浏览器与目录**：`Browser.getVersion` 返回 `product=Chrome/158.0.8127.18`（完整串 `Chrome/158.0.8127.18 (revision @6449d9f9a6a906edff724b7b220199b3fde4615c)`），`chrome_revision` = `@6449d9f9a6a906edff724b7b220199b3fde4615c`，`jsVersion=15.8.62.9`。启动参数使用 `--headless=new` 一次成功（启动耗时 424 ms），`--remote-debugging-port=0` 仅监听 127.0.0.1 随机端口。Chromium 可执行文件与路线 B 同为 `C:\Users\leo19\AppData\Local\ms-playwright\chromium-1254\chrome-win64\chrome.exe`；子进程 `TMP`/`TEMP` 显式设为 `F:/XINGTIAN_wt/p20_run/tmp/route_c`，全新 `--user-data-dir` 也位于 F: 盘仓库外临时根。
- **出口过滤层级声明**：所有测试 URL 均为回环地址（本地 HTTP `127.0.0.1:60013` 原样只读提供 `F:\XINGTIAN\tests\fixtures\forms.html`，另设 `/second` 供历史导航；`file:///F:/XINGTIAN/tests/fixtures/forms.html` 导航检查亦通过），并传 `--host-resolver-rules='MAP * ~NOTFOUND, EXCLUDE 127.0.0.1'` 与 `--disable-background-networking` 等参数。这**只是 Chromium 解析器/应用层过滤与测试 URL 选择，不是 OS netns 内核级出站隔离**；Chromium 自带网络栈绕过了原生 `HttpFetcher` 的 `EgressPolicy` 与 TLS 拒绝逻辑。

### 4.2 8 个语义 op 实测表（全部 `pass=true`，汇总 `all_ops_pass=true`）

`cdp_methods_used` 与布尔列直接取自 `route_c_cdp_summary.json` 的 `ops` 数组，顺序与 JSON 一致。

| `op_name` | `cdp_methods_used` | `elapsed_ms` | `uses_runtime_evaluate` | `uses_runtime_call_function_on` | 关键发现与原生语义差异 |
| --- | --- | --- | --- | --- | --- |
| `navigate` | Page.enable<br>DOM.enable<br>Page.navigate<br>DOM.getDocument | 176 | `false` | `false` | 获得 loaderId，事件队列等待 loadEventFired=true，未用 JS 轮询 |
| `snapshot` | DOM.getDocument<br>DOM.querySelectorAll<br>DOM.describeNode<br>DOM.getOuterHTML | 2 | `false` | `false` | DOM 节点数 17，#name nodeId=13，outerHTML 共 502 B；另测旧 nodeId 失效码 -32000 |
| `click` | DOM.getDocument<br>DOM.querySelector<br>DOM.getBoxModel<br>Input.dispatchMouseEvent<br>DOM.getOuterHTML | 120 | `false` | `false` | 坐标 (258.5, 22.0) 鼠标点击，#result 由 <p id="result"></p> 变为 <p id="result">old</p> |
| `fill` | DOM.getDocument<br>DOM.querySelector<br>DOM.focus<br>Input.dispatchKeyEvent<br>Input.insertText | 62 | `false` | `false` | DOM.focus 加 Ctrl+A 键事件再 Input.insertText 写入 updated，触发真实 input 事件序列，未改 HTML value 属性 |
| `input_value` | DOM.getDocument<br>DOM.querySelector<br>DOM.getAttributes<br>DOM.resolveNode<br>Runtime.callFunctionOn<br>DOM.getPropertyValue<br>DOM.getBoxModel<br>Input.dispatchMouseEvent<br>DOM.getOuterHTML | 125 | `false` | `true` | HTML 属性仍为 old，live .value 为 updated；DOM.getPropertyValue 报 -32601，改用 callFunctionOn |
| `screenshot` | Page.captureScreenshot | 16 | `false` | `false` | 解码 PNG 3782 B，PNG 魔数与 IHDR 1008x560 校验通过 |
| `back` | Page.navigate<br>DOM.getDocument<br>DOM.getOuterHTML<br>Page.getNavigationHistory<br>Page.navigateToHistoryEntry | 100 | `false` | `false` | 导航 /second 后旧 nodeId 被拒（-32000 Could not find node with given id），历史回退 currentIndex 2 至 1 |
| `events` | Runtime.enable<br>Log.enable<br>Runtime.evaluate | 612 | `true` | `false` | 仅以 Runtime.evaluate 发测试 console.log，捕获 1 条 Runtime.consoleAPICalled，队列上限 500、丢弃 0 |

**跨 op 语义要点补充**：

- **`input_value` 证伪“CDP 零 JS 即可读 live 值”的朴素假设**：填充后 HTML `value` 属性保持 `old` 而 live DOM `.value` 变为 `updated`（这一区分与原生 `live_values` 一致）。但 `DOM.getPropertyValue` 在该 Chromium 158 构建返回 CDP 错误 **-32601**（原文：(returned non-string or error: CDP protocol error -32601 on DOM.getPropertyValue: 'DOM.getPropertyValue' wasn't found)），因此读 live `.value` 不得不借助 `DOM.resolveNode` + `Runtime.callFunctionOn`（`function(){ return this.value; }`，参数化零字符串插值）。此外 `Input.insertText` 会派发真实 trusted `beforeinput`/`input` 事件，而原生纯 `std` fill 明确不派发 JS 事件（`form_js_events_dispatched=false`）。
- **`back` / `snapshot` 的跨文档句柄失效**：导航到 `/second` 前记录的 `nodeId=125` 在导航后被拒绝，CDP 错误码 `-32000`、消息 `Could not find node with given id`（`snapshot` 记录同样观测到 -32000）。这直接证明桥接原生 `@N` ref 必须维护文档 epoch / `loaderId` / `adapter_generation` 失效映射（如 `RefBinding`），绝不能把裸 `nodeId` 或 `backendNodeId` 当作跨导航永久标识。且 Chromium `bfcache` 历史恢复可能带回旧 JS 堆状态，与原生确定性重解析历史不同，适配层仍须自行按 epoch 使 `@N` 失效。
- **`click` 的真实事件副作用**：`Input.dispatchMouseEvent` 在真实坐标执行浏览器命中测试并触发了页面内联 submit 监听器（`event.preventDefault()` 后改写 `#result`），全程未调用 `Runtime.evaluate`。这证明外部引擎交互真实性，也与原生纯 `std` click 不执行任何 JS、不触发提交监听器的安全语义存在根本差异。
- **`screenshot` 的哈希与后处理限制**：解码 PNG 为 3782 字节，魔数签名校验 `png_signature_verified=true`，完整 SHA-256 为 `46b7e8ee92f358afd7a1fe16138f4bc8e15b4454cb14b60ba1e6262c930f4c23`（已用 Python 对落盘 `screenshot.png` 重算一致）。但纯 `std` 无 zlib inflate 解压器，无法对 Chromium 压缩 PNG 做本地 `max_width` 缩放或 `highlight_refs` 重绘；生产适配按 P20 约束应对这些参数显式返回 `501 unsupported_operation` 而非静默忽略。

### 4.3 四项可靠性/负向红测与无回退证据

1. **注入红测（`injection_red_test_passed=true`）**：恶意参数 `'); globalThis.__PWNED__ = 1; //` 通过 `Runtime.callFunctionOn` 的 `arguments[0].value` 独立传参（`function(s){ return s; }` 零字符串拼接进 JS 源码），返回值与输入逐字符一致（`echoed_argument` 相同），随后检查 `typeof globalThis.__PWNED__` 为 `undefined`，证明注入字符串未被当作代码执行。
2. **超时与迟到响应不串 ID（`late_response_does_not_mix_ids=true`）**：慢 Promise（约 1500 ms）在客户端 `300` ms 处超时（错误：`CDP timeout after 300ms for Runtime.evaluate (id=62)`）；紧接着快命令 `1+1` 立即返回 `2`（耗时 0 ms）；迟到的响应携带值 111 到达后被按 `id` 识别并丢弃（`late_response_discarded_by_id=true`，`late_timed_out_responses_discarded_count=1`）；随后 `40+2` 正确返回 **42**，全程耗时 2822 ms，未把迟到 `111` 错配给后续请求。
3. **Chromium 崩溃无静默回退（`pass=true`）**：强杀自有 Chrome 子进程后，在途 CDP 调用在 **111 ms**（111059 µs）内被唤醒并返回 `error_kind="worker_unavailable"`（详情 `engine_failed / worker_unavailable: tcp read error: 远程主机强迫关闭了一个现有的连接。 (os error 10054)`），客户端状态机置为 `engine_failed`（`state_machine_status_after_crash="engine_failed"`），后续调用继续失败而非自动重启顶替。`fallback_to_native_std_attempted=false`，且结构性不可能回退：本 POC `Cargo.lock` 仅 1 个包，未依赖或链接 `aiweb-core` 原生引擎 crate。进程回收只对自有 `Child` 句柄执行 `kill`+`wait` 并关闭带 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 的专属 Job Object（绝不按镜像名 `taskkill` 误杀外部 Chrome），崩溃清理后 profile 残留进程数为 0。
4. **启动失败无回退（`pass=true`）**：指向不存在的 `chrome.exe` 路径立即返回 `error_code="engine_unavailable"`，`fallback_to_pure_std_attempted=false`。

### 4.4 进程清理与原型局限清单

进程清理由浏览器级 WebSocket `Browser.close`（读取 `DevToolsActivePort` 第 2 行）、有界 `try_wait`、自有 `Child` 回收与专属 Job Object 共同完成；清理后 `remaining_chrome_with_poc_profile_prefix=0`、`browser_processes_cleaned_up=true`、Python 独立复核 `remaining_live_chrome_with_poc_user_data_dir=0`（`live_chrome_pids_remaining=[]`）。

`route_c_cdp_summary.json` 的 `limitations` 要点归纳如下（逐条保留实质含义）：

- Windows developer non-sandbox environment; no Linux netns or cgroup sandbox isolation
- Lateral/native socket egress is NOT blocked at OS level; only app-level URL policy and loopback test URLs used
- WebSocket mask uses non-CSPRNG PRNG seed (SystemTime + PID + atomic counter through hand-written SHA-1); CSPRNG review required before ADR
- Pure std RFC 6455/CDP adapter for external Chromium; it is Chromium-driven not native aiweb engine, cannot be compared as pure-Rust renderer
- Page scripts are enabled in this POC (required to prove real DOM event listeners); production Route C per P20 §3.3 recommends Emulation.setScriptExecutionDisabled by default unless ADR-JS-001 explicitly approves JS, and ADR-JS-001 changes capability security posture
- Chromium network stack bypasses native HttpFetcher LoopbackOnly / TLS refusal policies (DNS, redirects, subresources, WebSockets, HTTPS roots, proxies); OS-level network namespace + broker proxy enforcement is required before untrusted URLs
- WebSocket implementation is loopback ws:// only (no TLS/HTTPS wss:// handshake because zero crypto crates); fragmentation supports RFC 6455 continuation frames and control interleaving, permessage-deflate extension is NOT negotiated (RSV bits must be 0)
- Screenshot post-processing (max_width downsample, highlight_refs) not implemented: decoding Chromium's compressed DEFLATE PNG would require writing full zlib inflate (fixed+dynamic Huffman) or external crates (P20 §3.3.6); adapter must return 501 unsupported_operation rather than silently ignoring
- Job Object assignment via AssignProcessToJobObject occurs immediately after std Command::spawn (tiny pre-assignment window); zero-window assignment would require CreateProcessW CREATE_SUSPENDED + ResumeThread FFI
- bfcache and history traversal can restore DOM/JS state non-deterministically compared to pure-std history semantics; Chromium CDP behavior is Chromium-specific and cannot be treated as silent fallback for native pure-std failures

除上述 JSON 原生限制外，P20 映射层面还有三项未实现项须在路线结论中显式保留：其一，`nodeId`/`backendNodeId` 到交付池原生 `@N`（及 `e<gen>-<node>`）的 epoch/代际映射尚未在交付池适配层实现；其二，读取 live DOM 值依赖 `Runtime.callFunctionOn` 这一宿主 JS 执行面；其三，非 CSPRNG 的 WebSocket mask 随机源尚未替换为经审计的操作系统 CSPRNG。原生 DOM 池契约测试（含 password 掩码、>64 KiB 与 `type=file` 拒绝、写权限冲突拒绝等）也尚未在此 CDP 适配器上完整跑通。

## 5. 对 P20 Go/No-Go 的影响（治理状态不变）

### 5.1 主线结论不变

**路线 A / P20-B 仍是唯一活跃的交付主线**：即纯 `std`、零第三方 crate 的 5 包 workspace（`validate_supply_chain.py` 实测确认 5 个业务包、0 个第三方依赖）。无 JS 引擎与 TLS 栈保持显式非目标与 fail-closed（`https_tls_unsupported_pure_std`），不会把 Chromium CDP 或 Boa worker 当作导航、TLS、egress 或沙箱失败时的静默兜底引擎。本次全部原型均位于仓库外 `EXT` 目录与归档证据 JSON，未进入交付依赖图。

### 5.2 路线 B 仍为 `退回补证 / 未冻结`（维持合并 No-Go）

- **本原型实证推进的子项**：在仓库外证明了“Boa `default-features=false` + 独立 OS 进程 worker + 纯标量 IPC”能够实证缓解先前基线的三大同进程风险（跨 Context 原始 `JsValue` 句柄泄漏、原生宿主死循环穿透预算、宿主 panic 逃逸），并实证了外部墙钟 watchdog kill/reap、Promise 微任务顺序执行、引擎循环上限不可被 JS `try/catch` 吞掉、协议伪造拒绝以及 Windows Job Object 256 MiB 内存硬上限。这为 P20 文档 Go/No-Go 表第 6 项部分子项提供了新的实证材料。
- **新产生或仍需补做的工作**（全部未完成前不得进入交付依赖图）：
  1. **worker 池复用与状态重置红测**：针对池化后跨请求 `globalThis` 残留、微任务/定时器队列未清空、异常后 Context 污染、预算计数器重置、宿主回调状态串扰编写红绿测试（本原型仅验证冷进程隔离，未验证池化重置）。
  2. **非 fuzz 依赖的可审计预算机制**：要么在不启用 `fuzz` 的前提下确立经评审的 CPU/墙钟预算层（外部 watchdog + 指令/循环限制的边界文档化），要么对 `fuzz` feature 的安全性与稳定性做专门 ADR 评审，不能默认获得指令级计费。
  3. **Linux 原生等价内存与进程限制**：Windows Job Object 不能直接搬到 Linux；需在原生 Linux 沙箱中实现并实测 cgroup v2 `memory.max`/`pids.max`、命名空间/seccomp/capability drop 与外部进程组墙钟 kill/reap，且与发布门要求的 Linux 环境对齐。
  4. **离线供应链与 SBOM 闭环**：受控 `cargo vendor --locked` 入库与 source replacement、CI 强制 `--offline` 且禁网构建实证、`docs/supply_chain/SBOM.json` 机器可复现生成并改造校验器校验真实第三方闭包、SPDX `OR` 分支许可证人工收敛与 LICENSE 权利人签署（Boa 全目标 135 个 `name@version` 闭包本身已证明引入体量不小）。
  5. **人类 ADR/DEC 与 LICENSE 签署**：至少 `ADR-SUPPLY-001`、`ADR-SUPPLY-002`、`ADR-JS-001`（若开 JS）以及未签的上游 `ADR-RED-001`、`ADR-RED-004`、`ADR-DD-001` 等阻断项；当前仓库 16 份 `ADR-*.md` 与 P20 准备文档仍为 `DRAFT_PENDING_SIGNATURE`，签署栏空白。P20 准备文档 §6 的 10 行人类 Go/No-Go 核对表中凡需人类签署或正式门禁迁移的事项，**人类签署项仍全部未履行**，本报告不替代任何一行的人工裁决。

### 5.3 路线 C 仍为 `仅仓库外预研 / No-Go 不进主线`

- **技术可行性已证实**：纯 `std`（零第三方 crate）手写 RFC 6455 WebSocket 与 JSON 客户端足以驱动外部 Chromium CDP，完成 8 个高价值 op 中的传输与语义验证，并证明参数化 `callFunctionOn` 抗注入、超时按 `id` 隔离迟到响应、进程崩溃/启动失败显式返回 `worker_unavailable`/`engine_unavailable` 且结构上无法静默回退纯 `std`。但它是外部 Chromium 驱动器，不是纯 Rust 自研渲染引擎能力证明。
- **完整 Linux OS 沙箱仍缺位**：当前只在 Windows 非沙箱开发机上运行，无 Linux netns/cgroup/seccomp 隔离。托管 `sandbox-spike` 既有探测（分支 `sandbox-spike/run-20261231`）归档于 `evidence/sandbox_spike/sandbox_spike.json`：`user_namespace_available=false`（`unshare -Urn true` `rc=1`，即 userns 不可用）、`cgroup_delegated_writable=false`（cgroup v2 存在但委派目录不可写 mkdir）、`seccomp_available=true`，综合可行性字段为 `partial_primitives_seccomp_only_userns_or_delegation_restricted`。其 workflow `conclusion=success` 只代表探测脚本跑完，明确不是沙箱验收（`note: spike probe only, NOT sandbox acceptance`）。在该托管环境上运行 Chromium 仍需先解决 userns 或 cgroup 委派约束与 Chromium 自身沙箱配置。
- **进入 ADR 评审前仍必须完成**：OS 级网络命名空间 + Network Broker/强制代理出站控制（覆盖 DNS rebinding、重定向、子资源与 WebSocket 出站，不能只靠 `--host-resolver-rules`）；替换非 CSPRNG mask 随机源为 OS CSPRNG；明确 `Runtime.callFunctionOn` 宿主 JS 面与 `ADR-JS-001` 默认禁用页面脚本策略的关系；在交付适配层实现 `nodeId`/`backendNodeId` 与原生 `@N`/`e<gen>-<node>` 的 document loader/epoch 映射及 stale 红测；明确 Chromium 二进制版本固定、下载哈希与许可证/供应链分发策略；处理 `bfcache` 非确定性与截图后处理（或诚实 501）契约；以及人类 ADR 签署与 LICENSE 治理闭环。

## 6. 证据归档索引与仓库外运行根路径

下表所有相对路径均在写入本报告后由 Python 以 `(REPO / rel).is_file()` 逐一断言真实存在。

| 序号 | 仓库内相对路径（归档证据文件） | 内容说明 |
| --- | --- | --- |
| 1 | `evidence/p20_oracle/run_metadata.json` | 本轮 Chromium Oracle 两次尝试元数据、配置与摘要哈希 |
| 2 | `evidence/p20_oracle/chromium_oracle_report.json` | Playwright JSON 测试报告原样归档 |
| 3 | `evidence/p20_preresearch/baseline_summary.json` | 基线 Boa/html5ever/许可证/Stylo 复跑总表 |
| 4 | `evidence/p20_preresearch/boa_results_debug.json` | Boa debug 基准原始指标 |
| 5 | `evidence/p20_preresearch/boa_results_release.json` | Boa release 基准原始指标 |
| 6 | `evidence/p20_preresearch/boa_release_vs_debug.json` | Boa release 对 debug 对比与百分比变化 |
| 7 | `evidence/p20_preresearch/route_b_worker_summary.json` | 路线 B OS 进程 worker 隔离原型全部用例汇总 |
| 8 | `evidence/p20_preresearch/route_c_cdp_summary.json` | 路线 C 纯 std CDP 原型 8 项 op 与红测汇总 |
| 9 | `evidence/p20_preresearch/src_archive/route_b_worker/Cargo.toml` | 路线 B worker 外置 Cargo.toml 归档 |
| 10 | `evidence/p20_preresearch/src_archive/route_b_worker/Cargo.lock` | 路线 B worker 外置 Cargo.lock 归档 |
| 11 | `evidence/p20_preresearch/src_archive/route_b_worker/src/main.rs` | 路线 B worker 协议与控制器源码归档 |
| 12 | `evidence/p20_preresearch/src_archive/route_c_cdp/Cargo.toml` | 路线 C 外置 Cargo.toml 归档 |
| 13 | `evidence/p20_preresearch/src_archive/route_c_cdp/Cargo.lock` | 路线 C 外置 Cargo.lock 归档（仅 1 个包） |
| 14 | `evidence/p20_preresearch/src_archive/route_c_cdp/src/cdp.rs` | 路线 C CDP 客户端源码归档 |
| 15 | `evidence/p20_preresearch/src_archive/route_c_cdp/src/chrome.rs` | 路线 C Chrome 进程生命周期源码归档 |
| 16 | `evidence/p20_preresearch/src_archive/route_c_cdp/src/http_server.rs` | 路线 C 本地回环 HTTP fixture 服务源码归档 |
| 17 | `evidence/p20_preresearch/src_archive/route_c_cdp/src/json.rs` | 路线 C 手写 JSON 解析与序列化源码归档 |
| 18 | `evidence/p20_preresearch/src_archive/route_c_cdp/src/main.rs` | 路线 C 测试入口与红测编排源码归档 |
| 19 | `evidence/p20_preresearch/src_archive/route_c_cdp/src/sha.rs` | 路线 C 手写 SHA-1 源码归档 |
| 20 | `evidence/p20_preresearch/src_archive/route_c_cdp/src/ws.rs` | 路线 C RFC 6455 帧与握手源码归档 |
| 21 | `evidence/chromium_oracle_bootstrap_2026-12-19.md` | 2026-12-19 历史 Chromium Oracle 引导证据 |
| 22 | `evidence/sandbox_spike/sandbox_spike.json` | Linux 沙箱原语托管环境探测 JSON |
| 23 | `evidence/sandbox_spike/sandbox_spike.log` | Linux 沙箱探测原始 stdout 日志 |
| 24 | `evidence/sandbox_spike/run_metadata.json` | Linux 沙箱探测 GitHub Actions 运行元数据 |
| 25 | `evidence/execution_2026-12-31_p20_preresearch_and_oracle.md` | 本执行证据报告（覆盖写后复核） |

**关键哈希交叉核对**：

- `chromium_oracle_report.json` 的 SHA-256（`run_metadata.json` 字段 `report_json_sha256`）：`fa89ec8530d77b1163da74913b15b6ace728d916d7fb7f4270b0662c96aaeda9`。
- 路线 C `screenshot` PNG 的 SHA-256（`route_c_cdp_summary.json` 字段 `png_sha256`，与 `result_summary` 中 64 位十六进制一致）：`46b7e8ee92f358afd7a1fe16138f4bc8e15b4454cb14b60ba1e6262c930f4c23`。
- Chromium Oracle spec 的 SHA-256（`spec_sha256`）：`8153be09de959cc5e646cec7693e05acbe10285c341df0094d0472e5a3d2878f`。

**仓库外原始运行根路径**（位于 `F:\XINGTIAN_wt` 之下，供原始日志与可执行产物追溯，不属于 git 跟踪交付物）：

- 工作根 `EXT` = `F:\XINGTIAN_wt`；总运行根 `p20_run` = `F:\XINGTIAN_wt\p20_run`。
- 路线 B 源码根 `route_b_dir` = `F:\XINGTIAN_wt\p20_run\route_b_worker`；原始输出目录 `route_b_worker_out` = `F:\XINGTIAN_wt\p20_run\route_b_worker_out`（内含 `summary.json`、`run.log`、`cargo_test.log`、`cargo_build.log`、`REPORT.md`）。
- 路线 C 源码根 `route_c_dir` = `F:\XINGTIAN_wt\p20_run\route_c_cdp`；原始输出目录 `route_c_out` = `F:\XINGTIAN_wt\p20_run\route_c_out`（内含 `summary.json`、`run.log`、`screenshot.png`、`verify_summary.py`、`verify_report.json`、`REPORT.md`）。
- 基线复跑根 = `F:\XINGTIAN_wt\p20_run\baseline`（含 `logs/`、`out/` 子目录）；Oracle 运行输出目录 = `F:\XINGTIAN_wt\p20_run\oracle`（Attempt 1 日志 `playwright_run.log`、Attempt 2 日志 `playwright_run2.log` 及 `test-results/`）。
- 共享离线构建目标根 = `F:\XINGTIAN_wt\p20_run\target`；仓库外统一临时根 = `F:\XINGTIAN_wt\p20_run\tmp`；原始预研归档只读目录 `POC_ARCHIVE` = `F:\XINGTIAN_poc`。

## 7. 人类评审签署栏

本证据报告仅为仓库外 POC 与外部参考浏览器实跑记录，签署栏留空；任何签署仅表示签署人对所签范围的评审意见，不自动改变 `release_gate.py` 的独立判定，也不等于 ADR 冻结。

| 评审角色 | 评审范围 | 评审意见状态 | 签名 | 日期 |
| --- | --- | --- | --- | --- |
| 路线决策委员会负责人 | 路线 A/B/C 取舍与 P20 立项边界 | 待签署 | ____________________ | ____________________ |
| 浏览器引擎技术评审 | Boa worker 隔离与 CDP 语义差异证据 | 待签署 | ____________________ | ____________________ |
| 安全与沙箱评审 | 进程隔离、预算、内存上限与 Linux OS 沙箱缺口 | 待签署 | ____________________ | ____________________ |
| 供应链与 LICENSE 权利人 | 第三方闭包、vendor/SBOM 与许可证分支处置 | 待签署 | ____________________ | ____________________ |
| 发布门禁与治理负责人 | 56 项未执行、`release_gate.py` rc=4 与 ADR 未签状态保持 | 待签署 | ____________________ | ____________________ |
