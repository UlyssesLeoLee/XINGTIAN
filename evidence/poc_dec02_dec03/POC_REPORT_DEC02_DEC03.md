---
status: DRAFT_PENDING_SIGNATURE
document_type: isolated_component_selection_poc_report
protocol_ref: AIPWE-P1-09-POC-001 (DEC-02-03-poc-protocol.md)
decisions: [DEC-02, DEC-03]
decisions_frozen: false
date: 2026-12-30
---

# DEC-02 / DEC-03 仓库外隔离选型 POC 实验证据草案

> **状态与效力声明**：本文件状态为 `DRAFT_PENDING_SIGNATURE`。所有实验均在交付仓库之外的独立目录 `F:/XINGTIAN_poc/` 完成，所有 Cargo 项目根 `Cargo.toml` 均包含空 `[workspace]` 表，`CARGO_TARGET_DIR` 分别指向仓库外独立目录 `F:/XINGTIAN_poc/targets/boa` 与 `F:/XINGTIAN_poc/targets/html`。交付仓库 `F:/XINGTIAN` 的 `Cargo.toml`、`Cargo.lock`、`docs/supply_chain/SBOM.json`、源码文件均**零写入、零修改**（哈希前后核对一致，`git diff --exit-code` rc=0；见 `logs/delivery_integrity_check.txt` 与 `logs/delivery_hashes_after.txt`）。
>
> 本报告**不是**已签署 ADR，不代表 DEC-02、DEC-03 已冻结，不宣称交付仓库已具备 JavaScript、HTML5、DOM、CSS/Layout 或安全沙箱能力。仓库能力清单中 `html5_parser`、`javascript_execution`、`web_agent_event_loop`、`css_layout_and_geometry` 仍全部为 `UNSUPPORTED`（`F:/XINGTIAN/crates/aiweb-core/src/capabilities.rs:15-18`）。签署栏全部留空，仅供人类委员会参考“冻结 / 退回补证 / 维持未冻结”。

---

## 1. 实验环境与候选登记

| 项 | 实测值 |
|---|---|
| 执行日期 | 2026-12-30（本地 UTC-08:00；UTC 记录到 2026-12-31T07:35Z，见 `logs/environment_info.txt`） |
| 操作系统 | Windows 11 专业版（Caption 中文：Microsoft Windows 11 专业版），Version `10.0.26300`，Build `26300`，x64 |
| CPU / 内存 | 13th Gen Intel(R) Core(TM) i7-13700F，16 物理核 / 24 逻辑处理器；可见物理内存约 31.76 GiB（33,305,324 KB） |
| Rust 工具链 | `rustc 1.100.1 (20ddd0171 2026-11-25)`（commit `20ddd01716a87c0fcf06ae4752d85a4abc15bcdf`，host `x86_64-pc-windows-msvc`，LLVM 23.1.5）；`cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| 交付仓库基线 | HEAD `054a4b9cbd5401f8b07a460dbe1a2c0dbaddb88d`（只读 `git rev-parse`），根 `edition = "2021"`；仓库根无 `SBOM.json`，实际路径为 `F:/XINGTIAN/docs/supply_chain/SBOM.json` |
| DEC-02 候选 | `boa_engine = "=0.22.0"`，**`default-features = false`（启用 feature 集为空 `[]`）**，避免 default 的 `float16`/`xsum`/`temporal` 及 ICU/时区依赖；许可证 `Unlicense OR MIT`，rust-version `1.91.0`；crates.io 发布日期 `2026-08-28`（API 返回，存于 `logs/crates_io_boa_engine.json`） |
| DEC-03 HTML 候选 | `html5ever = "=0.40.1"`（默认 features；许可证 `MIT OR Apache-2.0`，crates.io 发布 `2026-09-14`）+ `markup5ever_rcdom = "=0.40.1"`（实际解析版本 `0.40.1+unofficial`，许可证 `MIT OR Apache-2.0`，发布 `2026-11-05`） |
| DEC-03 Stylo 候选 | `stylo = "=0.26.0"`（`default = ["servo"]`，许可证 **`MPL-2.0`**，crates.io 发布 `2026-12-14`）——**只做只读 metadata/tree/API 评估，未全量编译** |
| 构建口径 | 本报告性能数字均为 **`cargo build`（`dev` profile，debug/unoptimized）**；并行初始构建期间两个 POC 共享 CPU 与 cargo package cache lock，墙钟编译耗时仅作参考。机器上同时存在其他 Agent 后台任务（非本 POC 启动，未干预） |
| 自研对比器加载方式 | 在 `dec03-html/src/main.rs` 用 `#[path = "F:/XINGTIAN/crates/aiweb-core/src/html.rs"] mod self_html;` **只读直接编译源文件**并调用 `HtmlDocument::parse`（未使用 path Cargo 依赖，未在 `F:/XINGTIAN` 内运行任何 cargo 命令，未写对方 Cargo.lock）。为与仓库 edition 2021 一致，该 POC crate 使用 `edition = "2021"`（注：`html.rs:404` 的 `.find(\|(idx, &id)\| ...)` 绑定模式写法在 edition 2024 下会报 E0382 编译错误，若未来主仓升级 edition 2024 需处理） |

**自研解析器基准边界**（`F:/XINGTIAN/crates/aiweb-core/src/html.rs:1-8` 自述）：纯 `std`、受控 fixture 确定性解析器，明确**不是** WHATWG HTML5 树构造规范（无 insertion modes、无 adoption agency、无 foster parenting、无 encoding sniffing），上限 `MAX_DOM_NODES=50_000`、`MAX_DEPTH=512`、`MAX_INPUT_BYTES=4 MiB`。自研对 `<p>` 与 `<li>` 有部分局部自动闭合规则（`html.rs:29-32`、`:251-275`），重复属性首值优先（`:335-337`）。

---

## 2. 执行方式与红绿退出码总表

所有 harness 均可通过同一可执行文件复跑。绿色套件主流程执行完毕并归档 JSON 后返回 `rc=0`；每个具体判据的通过与否以 JSON 字段及下表为准（对于候选自身的边界缺陷，报告中明确标为“候选限制/不通过”，不因 harness 归档完成而掩盖）。

协议要求的**红测必须非零退出、绿测零退出**已实际执行：

| 协议 | 红测项 | 实测命令/模式 | 红 rc | 红日志 | 绿证据与绿 rc |
|---|---|---|---:|---|---|
| DEC-02 §2.5-① | 微任务顺序错位（错误 oracle 负对照） | `dec02-boa-poc.exe --red microtask_order` | **101** | `logs/boa_red_microtask_order.log` | 正确 `PromiseJob` host 适配后 fixture1/2 均匹配，`logs/boa_green.log`，rc=**0**（`logs/boa_green_rc.log`） |
| DEC-02 §2.5-② | host binding 跨 Context 泄漏 | `--red host_leak`（向 B 注入 A 闭包并断言不泄漏） | **101** | `logs/boa_red_host_leak.log`（实测 A_SECRET 泄漏到 B） | 默认独立 Context 不注入原始句柄时全局隔离通过（`B_DEFAULT_GLOBAL_ISOLATION=undefined\|undefined`），同 `boa_green.log` |
| DEC-02 §2.5-③ | panic/异常逃逸（不包 catch_unwind 的 host panic） | `--red panic_escape` | **101** | `logs/boa_red_panic_escape.log` | 宿主边界 `catch_unwind` 后 A、B Context 均健康（`ctx_a_after_panic=42`、`fresh_b_after_panic=64`），同 `boa_green.log` |
| DEC-02 §2.5-④ | 许可证不可追踪负对照 | `--red license_trace` | **101** | `logs/boa_red_license_trace.log` | `boa_license_closure.json` 全量可追踪，第三方无缺失 license 字段，Boa 绿套件 rc=0 |
| DEC-03 §3.4-① | 错误恢复差异负对照 | `dec03-html-poc.exe --red recovery` | **101** | `logs/html_red_recovery.log` | 18/18 畸形用例两者均 0 panic，html5ever 隐式 tbody 断言通过，`logs/html_green.log` rc=**0** |
| DEC-03 §3.4-② | 几何差分超容差 / oracle 缺失不得算过 | `--red geometry` | **101** | `logs/html_red_geometry.log`（`partial_oracle_not_installed` 不被当作通过） | **无绿色几何差分证据**：几何 oracle 未安装，维持 `partial_oracle_not_installed` |
| DEC-03 §3.4-③ | trait 替换破坏编译 | `rustc --edition 2021 trait-red/bad_impl.rs ...`（错误签名 impl） | **rustc rc=1** | `logs/html_red_trait_compile.log` | 合法 `HtmlBackend` 两实现互换编译运行通过：`TRAIT_SWAP_COMPILE=PASS`（`logs/html_green.log`） |
| DEC-03 §3.4-④ | 许可证不可追踪负对照 | `dec03-html-poc.exe --red license` | **101** | `logs/html_red_license.log` | `html_license_closure.json` 全部 35 个第三方包许可证字段齐全 |

退出码汇总原文件：`logs/boa_red_rcs.log`、`logs/html_red_rcs.log`、`logs/boa_green_rc.log`、`logs/html_green_rc.log`。

---

## 3. DEC-02：Boa JS 引擎隔离 POC 结果

版本与 feature 锁定：`boa_engine 0.22.0`、`default-features = false`（`[]`），edition 2024。最小冒烟测试 `1+2` 输出 `eval=3`（`logs/boa_minimal_run.log`；`logs/boa_minimal_build2.log` 记录增量构建 9.97s）。首次依赖全量编译在约 10 分钟内完成（其中前几分钟与 html 构建争用下载/cache lock），后续仅改 POC `main.rs` 的增量构建为约 20–28s（`logs/boa_full_build4.log`、`logs/boa_full_build_final.log`）。独立 target 目录占用约 677 MiB，debug 可执行文件 15,685,632 字节（约 15.0 MiB）。

### 3.1 四类用户指定红绿用例逐项实测

| 用例 | 实验设置 | 实测结果 | 判定 |
|---|---|---|---|
| **红测 1：死循环中断** | `Context` 设置 `set_loop_iteration_limit(10_000)`，执行 `while(true){}`、`for(;;){}`、`try { while(true){} } catch(e){...}`；另在默认 `u64::MAX` 循环限制的子进程中跑 `while(true){}` 测无限制行为 | ① `while(true){}` 在 **4.72 ms** 抛 `RuntimeLimitError: reached the maximum number of iteration loops`；② 该错误为 **Boa 内部 `EngineError`**（`as_native()=false`、`into_opaque` 返回 Err），**JS `try/catch` 捕获不到它**（`__lc` 保持 0，eval 直接 Err），因此恶意 JS 无法用 `try/catch` 吞掉循环上限；③ 中断后同一 Context 继续执行 `40+2` 得到 `42`、`6*7` 得到 `42`，主流程未挂死并继续全部后续用例；④ `for(;;){}` 也在约 1 ms 级中断；⑤ 默认限制（`u64::MAX`）下子进程不自行中断，由父进程外部超时 **2043 ms** 处 kill（`timed_out_killed=true`） | **设置循环迭代上限时通过（fail-closed 且可恢复）；默认配置无循环上限（默认 open，嵌入方必须显式设置）**。限制是按帧循环次数而非墙钟 |
| **红测 2：跨 realm / Context 污染隔离** | Context A 写入 `__poison`、`__secret='A_SECRET'`，Context B 读取；再在隔离子进程中测试由宿主把 A 的原始 `JsObject`（闭包、普通对象、`ArrayBuffer`）通过 `register_global_property` 注入 B | **默认隔离通过**：B 读取结果为 `undefined\|undefined`，无默认全局污染。**但一旦宿主跨 Context 传递原始 JS 句柄，隔离立即被击穿**：① A 的闭包在 B 中调用返回 `A_SECRET`（闭包捕获 A 的全局环境）；② B 对注入对象 `items.push(3)` 共享同一对象图（且 `__foreignObj instanceof B.Object` 为 **false**，原型来自 A 的 realm）；③ B 写 `new Uint8Array(__foreignAB)[0]=65`，A 再读同一 buffer 得到 `65`（**跨 Context 共享底层内存**）。子进程正常 rc=0 未崩溃，说明这种跨 Context 别名是 Boa API 允许的语义而非报错拦截 | **默认 Context 隔离通过；跨 Context 原始 `JsValue` 桥接边界存在真实泄漏与共享内存风险（判红/必须禁止）** |
| **红测 3：超时 / 计算预算** | CPU 循环 `for(let i=0;i<100000000;i++)` 设循环上限 50,000；递归 `f(100000)` 设 recursion limit 256；无显式循环的大字符串 `repeat`；原生 host sleep / hang | ① CPU 1 亿次循环在 **89.59 ms** 被循环上限中断，事后同 Context `1+1=2` 正常；② 递归在 **1.36 ms** 触发 `recursion_limit(256)` 中断（递归上限按调用帧独立计算），事后 `21*2=42` 正常；③ 循环上限计数是**按 `CallFrame` 的循环迭代计数**，源码判据为 `previous_iteration_count > max`（`loop_ops.rs`），存在 **+1 超发**：循环上限 50,000 调 host 实测调用 **50,001** 次；④ 版本 `0.22.0` **没有** `limit_loop_runtime` 墙钟 API，`instructions_remaining` 指令预算仅在 `fuzz` feature 下编译可用；⑤ host 函数内 sleep `6×200ms` 在 loop limit=100 下耗时 **1202.74 ms** 不被中断；⑥ host 函数内 Rust `loop{}` 自旋在 loop limit=1000 下**不被 Boa 中断**，子进程在 **1286.89 ms** 被外部 kill；⑦ 默认 loop 限制放开时单次 `'x'.repeat(16Mi)` 耗时 **954.50 ms** 并产生大内存分配（与峰值 RSS 抬升同阶段） | **纯 JS 循环/递归“次数预算”有效；墙钟超时、内存预算、原生 host 内部挂起均不能靠 `RuntimeLimits` 保障（部分判红/必须外部进程级预算）** |
| **红测 4：DOM host binding 错误路径与 host 循环** | 定义宿主 trait 查询 `mock_dom_query`（`#main` 命中，`#missing` 返回 `Err`），封装为 `NativeFunction` 注册 `__host_query`；另注入 `__host_panic`（Rust panic） | ① `__host_query('#main')` 返回 `"node:1"`；② DOM ref 不存在时返回 `JsNativeError::error().with_message(...)`，JS 侧收到**可捕获异常**：`catch` 得到 `Error\|DOM ref not found: #missing`；③ 不 catch 时 Rust eval 返回 `as_native=true` 的 native 错误，事后同 Context `100+1=101` 正常，进程不崩溃；④ JS 死循环调用 host `while(true){ __host_query('#main'); }` 被 loop limit 正常中断（约 201.81 ms，调用 50,001 次），事后 `2+3=5` 正常，**host 调用本身不绕过 JS 循环预算**；⑤ 但 host 内部死循环见红测 3 不被预算中断；⑥ 宿主 Rust `panic!` **不能被 JS try/catch 捕获**（不加 `catch_unwind` 时以 rc=101 逃逸），加 `catch_unwind` 后成功截获，且 Context A 后续 `7*6=42`、新 Context B `8*8=64` 均正常 | **DOM 错误映射与 JS 循环内 host 调用中断通过；host Rust panic 与 host 内部无限循环必须依赖嵌入方进程/线程边界防护** |

协议额外补充的 Promise/微任务顺序维度（§2.2）实测：

- 默认 `Context::default()` **不含** Web 全局 `queueMicrotask`、`setTimeout`、`document`、`window`，`typeof` 全部为 `undefined`（硬证据 `logs/boa_default_globals.log`）。这些均须由宿主提供。
- Boa 内建 `Promise.then` / rejection reaction 由默认 `SimpleJobExecutor` 排队，`ctx.eval` 返回时未自动 drain（测试在 `run_jobs()` 前观察到 `__order` 仅含 `sync1|sync2`）。
- **正确的 host `queueMicrotask` 适配**：原生函数把回调封装为 `boa_engine::job::PromiseJob::with_realm(...)` 经 `ctx.enqueue_job(Job::from(...))` 投入 Promise 微任务队列，实测：
  - Fixture 1 实得 `sync1|sync2|then1|micro1|then2|then1a|micro1a`，与 ES 微任务 FIFO 预期**完全一致**；
  - Fixture 2（`Promise.reject().catch().then()` 与 `queueMicrotask` 交叉）实得 `sync|catch:e1|q1|after:chain`，与按 ECMAScript 入队时点推导的预期**完全一致**。
- **真实集成陷阱（红证据）**：若宿主误用 `GenericJob`（HostEnqueueGenericJob 语义）实现 `queueMicrotask`，`SimpleJobExecutor` 将 `promise_jobs` 队列排在 `generic_jobs` 队列之前 drain（源码 `boa_engine/src/job.rs` `enqueue_job`/`run_jobs_async` 分桶队列），实测顺序变为 **`s|p1|p2|g1`**（晚入队的 Promise reaction `p2` 插队到先 enqueue 的 generic job `g1` 前）；早期 harness 的 GenericJob 适配也实测得到 `sync1|sync2|then1|then2|micro1|then1a|micro1a` 的错位序列。
- **上游 oracle 状态**：仓库现有 `page.rs:210` `AgentLoop` 只是值对象 `PageEvent` 的 fixture 队列（`:244` `drain` 按 page-id 分组排 microtask 再 macrotask，不跨页面承诺全局顺序），它并未执行真实 JS 回调；`ADR-RED-001` 未冻结，仓库内没有已签署冻结的跨引擎事件顺序 oracle。因此本报告的微任务结论为**草案 oracle 对照通过**，不能解除 `ADR-RED-001` 阻断，也未把 Boa 的 `JobExecutor` 与 `AgentLoop`/`page_generation` 代际 token 接线（需补证）。

### 3.2 基准微测试（固定环境、多轮原始数值）

口径：`dev` debug 构建，`Instant` 计时；Context 冷启动样本 **n=40**（排序后线性索引 `round(p*(n-1))` 取分位），原始 40 点数组完整保存在 `boa_results.json` 的 `raw_context_build_us` / `raw_build_plus_eval_us`。RSS 用 Win32 `GetProcessMemoryInfo`（psapi）读取当前工作集与进程历史峰值工作集。

| 指标 | 实测值 |
|---|---|
| Context 冷启动（`Context::builder().build()` 后 drop） | **p50 = 1248.6 µs（约 1.25 ms）**，**p95 = 1898.6 µs（约 1.90 ms）**，min = 1116.2 µs，max = 2219.7 µs |
| Context 冷启动 + eval `1+1` | **p50 = 6563.5 µs（约 6.56 ms）**，**p95 = 9700.0 µs（约 9.70 ms）**（含脚本 parse/bytecode compile，debug 无优化） |
| JSON 处理吞吐参考 | 固定 1000 个对象 JSON，payload **37,791 B**；每轮执行 10 次 `JSON.stringify(JSON.parse(x))`（包裹 IIFE 避免重复 eval 的 `const` 重复声明），预热后跑 **20** 轮（每轮重新 eval 含脚本编译）；按输入+输出字节计吞吐 **1.0172 MiB/s**（debug 口径，非 release 性能结论） |
| RSS | 套件开始当前/峰值 RSS = **5.684 MiB**；全部用例及 40 轮冷启动结束后当前 RSS = **18.996 MiB**，进程历史峰值 RSS = **415.832 MiB**（16 MiB 字符串 repeat 等大分配阶段抬升，结束后回落；未取得逐用例隔离峰值归因） |

原始与汇总位置：`boa_results.json`、`logs/boa_green.log` 末行 `BENCH ...`。

### 3.3 Boa 许可证闭包与依赖规模

数据来源：`cargo metadata --format-version 1`（`boa_metadata.json`）、`cargo tree`（`logs/boa_tree.txt`）与 Windows 目标 `cargo tree --target x86_64-pc-windows-msvc`（`logs/boa_tree_windows_target.txt`）；审计脚本 `license_audit.py`。

| 口径 | 数量 / 哈希 |
|---|---|
| 全平台解析元数据第三方唯一 `name@version` 数（排除根 POC 包，含非 Windows target 依赖） | **135 个**（唯一 crate 名 133 个；含根包 136 个 package 记录） |
| Windows `x86_64-pc-windows-msvc` 目标 `cargo tree` 第三方唯一包数 | **131 个**（差异为非 Windows 目标专属 `libc`、`num_threads`、`r-efi`、`redox_syscall` 等过滤） |
| `cargo tree` 输出 SHA-256 | `92dad3b519927b5f7e4845e3ef96c99efa455ceb2beb224ed3a7d697321bb18f` |
| `dec02-boa/Cargo.lock` SHA-256 | `bd8c072562023b8842773832968232aa3c35685f3d71bb8c5b11cea807fb86a5` |
| 第三方 license 字段缺失数 | **0** |

许可证分布（135 包）：

| License 表达式 | 包数 | 备注 |
|---|---:|---|
| `MIT OR Apache-2.0` | 64 | 宽松可替代 |
| `Apache-2.0 OR MIT` | 19 | 同义写法 |
| `Unicode-3.0` | 18 | Unicode 许可（ICU/unicode 相关） |
| `MIT` | 16 | 宽松 |
| `Unlicense OR MIT` | 10 | 含 `boa_engine`、`boa_ast`、`boa_gc`、`boa_parser` 等 7 个 Boa 自有 crate + `memchr` 等；可选 MIT 分支 |
| `BSD-3-Clause OR MIT OR Apache-2.0` | 2 | 宽松选择 |
| `Zlib OR Apache-2.0 OR MIT` | 2 | `bytemuck` 系，宽松选择 |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 1 | MIT/Apache + Unicode-3.0 |
| `Zlib` | 1 | `foldhash`，OSI 宽松许可证但不在最窄 allowlist |
| `Apache-2.0 OR BSL-1.0` | 1 | `ryu-js`，Boost 许可证（宽松非 copyleft），可选 Apache-2.0 |
| `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | 1 | `r-efi`（仅非 Windows 目标 `meta` 集合出现；Windows tree 不含）；**OR 三选一**，可选 MIT 或 Apache-2.0，不强制 LGPL |

**特殊/需单独标出项（共 15 包严格不在 `{MIT, Apache-2.0, BSD-*, ISC, Unicode-3.0}` 纯组合 allowlist 内）**：完整机器清单在 `boa_license_closure.json` 的 `non_allowlisted_flagged` 字段，包括 7 个 Boa crate + `memchr` 的 `Unlicense OR MIT`（10 个）、`bytemuck*` `Zlib OR ...`（2 个）、`foldhash` `Zlib`（1 个）、`ryu-js` `BSL-1.0` 可选项（1 个）、`r-efi` `LGPL-2.1-or-later` 可选项（1 个）。
**法务解读草案**：Boa 默认关闭 features 后**没有强制的 MPL/GPL/LGPL-only 依赖**；`r-efi` 的 LGPL 只是 OR 分支且非 Windows 目标不编译，`boa_*` 的 Unlicense 可用 MIT 分支替代。相对风险点是依赖规模达 **135（全目标）/ 131（Windows）** 个第三方包（含 `icu`/`zerofrom`/`yoke` 等核心非 temporal 文本处理依赖），与交付仓“零第三方依赖”红线冲突，引入需正式政策变更与 SBOM 更新。

完整许可证映射文件：`F:/XINGTIAN_poc/boa_license_closure.json`（每包 `name@version` → license / license_file 均在 `packages_detail`）。

### 3.4 DOM host 适配难度评估与建议接口草案

**总体判断：中等偏高（可做出最小原型，但达到安全隔离与事件顺序契约需额外架构约束，不能在控制面进程内裸嵌不可信 JS）。**

1. **正面能力**：
   - Rust 类型 `JsNativeError`/`JsError` 与 JS 异常映射清晰；`JsNativeError::error().with_message` 能被 JS `try/catch` 捕获且不污染后续执行。
   - `RuntimeLimitError` 属于 `EngineError`，JS 无法 `catch` 吞掉，且中断后 Context 可继续使用；递归上限和栈深度上限独立可配。
   - `Context::insert_data<T: Any>` / `get_data<T: Any>` 支持把每 Context 的宿主状态挂到 Context 上（实测源码 `context/mod.rs`）。建议只存**纯 Rust 宿主句柄**（DOM `NodeId`、epoch/generation、宿主桥 trait 的 `Rc<RefCell<...>>`），不要把未额外 root 的 `JsObject` 放进 `insert_data`（`dyn Any` 不受 GC trace 保护）。
2. **主要难点与已证实的坑**：
   - **跨 Context 无类型级隔离保护**：`register_global_property` 接受任意 `Into<JsValue>`，把 A 的闭包/对象/ArrayBuffer 注入 B 会直接共享状态（已实测泄漏 `A_SECRET`、共享数组与底层 buffer）。适配层接口必须**禁止跨 Context 传 `JsValue`/`JsObject`**，跨边界只传字符串/数字/序列化 JSON DTO，并在目标 Context 内用本 Realm intrinsics 构造包装对象（如 `ObjectInitializer`），DOM ref 校验绑定 `PageId + generation + document_epoch`。
   - **host panic 与 host 阻塞绕过 JS 预算**：Rust panic 穿透 JS `try/catch`（红 rc=101），原生 host 内 `loop{}` 穿透 loop limit。所有 host 调用外层必须包 `catch_unwind`（fail-closed 转为固定 JS 错误或销毁 Context），宿主调用必须带 deadline / 非阻塞 IPC；对不可信 JS 执行须放入独立受限 OS 进程（与详细设计 §1.1“不可信脚本在受限 OS 进程中执行、跨 IPC 只传序列化消息”一致），超时直接杀 worker 进程，而不是只 drop 一个同线程 Context（同线程正在跑原生代码时宿主连 drop 的机会都没有）。
   - **无墙钟与内存预算**：需外层进程 CPU time / wall deadline / Job Object 内存上限（Windows）或 rlimit/cgroup（Linux）兜底；`fuzz` feature 的 `instructions_remaining` 不应作为生产沙箱方案。
   - **事件循环所有权**：Boa 自带 `SimpleJobExecutor` 只管内存内 job 队列（且分桶），`setTimeout`/`queueMicrotask`/`fetch`/DOM 事件均无内建全局。适配 `DD-017` 与 `ADR-RED-001` 必须实现自定义 `JobExecutor` 或统一经 `PromiseJob` 入队微任务，并把 macrotask（timer、DOM 事件）交给自有调度层，在 task 检查点先 drain 微任务、校验 `generation` token 防导航后旧任务复活；本次未验证 TimeoutJob 与真实 DOM 事件交错，需补测。
   - **对象生命周期与 GC**：`NativeJob`/`GenericJob` 闭包不在 GC trace 图内（`job.rs` 文档明确说明），长期持有跨任务 DOM wrapper 的闭包需要显式生命周期和失效（stale epoch）清理策略，避免 detached node 泄漏。

**建议 trait 适配草案（仅 POC 设计稿，未写入交付仓）**：

```rust
trait DomHost: Send {
    // 入参只允许不可伪造的绑定上下文 + 标量/序列化参数；返回 JSON/字符串，禁止跨 Context 传 JsValue
    fn query(&self, token: &EpochToken, selector: &str) -> Result<String, HostError>;
}
// NativeFunction 内部：从 ctx.get_data::<HostSlot>() 取本 Context 专属桥；
// catch_unwind(AssertUnwindSafe(...)) 包裹 -> Err 映射 JsNativeError（可被 JS catch）；
// 超时/取消由外层 worker 进程 watchdog 负责，RuntimeLimits 只做次级循环/递归上限。
```

---

## 4. DEC-03：html5ever 对比 POC、许可证与迁移影响

### 4.1 实验与对比方法

- 依赖：`html5ever = "=0.40.1"`、`markup5ever_rcdom = "=0.40.1"`（锁文件实际为 `0.40.1+unofficial`，其内部依赖 `markup5ever 0.40.0`、`xml5ever 0.40.0`）。用 `html5ever::parse_document(RcDom::default(), ParseOpts::default()).one(input)` 解析。
- 自研对比：直接 `#[path]` 编译 `F:/XINGTIAN/crates/aiweb-core/src/html.rs` 并调用 `HtmlDocument::parse`（实测运行而非静态猜测），POC edition 设为与交付仓一致的 2021。双方源码只读，未修改 `F:/XINGTIAN`。
- 规范化序列化：统一为 S-expression 结构 `#doc[...]`、`tag[k="v",...](children)`，属性按名排序、字符串转义，忽略 comment/PI（两者均不把 comment 放进比较视图），文本节点保留精确内容。同时计算两个结构匹配指标：
  1. **整树 exact**：完整规范化树字符串完全相等；
  2. **body 子树 exact（`body_exact`）**：html5ever 取 `<body>` 的子节点序列，自研若有 `<body>` 取其子节点、否则取根子节点，消除 html5ever 固定补齐 `html/head/body` 骨架造成的机械差异；
  3. `tag_f1`（元素标签多重集 F1）与 `edge_f1`（带父标签的有序出现计数 `parent>child` 边多重集 F1）。
- 结果：**18 个用例（≥12 要求）html5ever panic = 0，自研 panic = 0**；整树完全一致 **0/18（0%）**，body 子树完全一致 **5/18（27.78%）**，平均 `tag_f1` = **0.558730**，平均 `edge_f1` = **0.461047**。注意 `tag_f1`/`edge_f1` 是在**整棵含骨架树**上算的，因此被隐式 `html/head/body` 拉低（例如 body 子树完全一致的 H03、H07 也只有 0.571/0.400 tag_f1）；判断实际内容树一致性应优先看 `body_exact` 与逐例差异说明。

原始结构化结果：`html_cases_results.json`（含每个用例完整 `h5_tree`、`self_tree`、耗时、F1 与 panic 标志），人读日志：`logs/html_green.log`。

### 4.2 18 个畸形/边界 HTML 逐例对比表

> 注：表中“body 子树”一致指 `<body>` 直接子树（自研无 body 时用 Document 子树）规范化完全相等；所有用例整树都因 html5ever 补 `html/head/body` 而不完全相等（H04 自研平铺 title/div 等额外差异除外）。

| ID | 输入（截短） | html5ever vs 自研 body 子树 | tag F1 / edge F1 | 结构差异结论 |
|---|---|---|---|---|
| H01_adoption_b_i | `<b><i>x</b>y</i>` | 不一致 | 0.500 / 0.444 | html5ever 走 adoption agency 生成 `<b><i>x</i></b>` 与兄弟 `<i>y</i>`；自研无 adoption agency，`y` 文本留在 `<b>` 内（自研根子树为 `b(i("x"), text("y"))`） |
| H02_table_foster_div | `<table><div>x</div><tr><td>1</td></tr></table>` | 不一致 | 0.667 / 0.429 | html5ever 将 `<div>` foster parent 到 `<table>` 前并插入隐式 `<tbody>`；自研把 `<div>` 留在 table 内、直接挂 `<tr>` |
| H03_p_autoclose | `<p>a<p>b` | **一致** | 0.571 / 0.500 | 两者都把 `<p>a<p>b` 闭合为两个兄弟 `<p>`（自研 `P_CLOSING_TAGS`/`close_open_p` 规则覆盖本案）；整树差异仅 html5ever 骨架 |
| H04_implicit_head_body | `<title>T</title><div>X</div>` | 不一致 | 0.571 / 0.500 | html5ever 把 `<title>` 放 `<head>`、`<div>` 放 `<body>`；自研把 `<title>` 与 `<div>` 平铺在 Document 根下（`doc.title` 字段仍能提取） |
| H05_nested_a | `<a href='1'>a<a href='2'>b</a>c</a>` | 不一致 | 0.571 / 0.364 | html5ever 忽略嵌套 `<a>` 起始并闭合前者，得到两个兄弟 `<a>` 加文本 `c`；自研保留 `<a href="2">` 嵌套在外层 `<a>` 内 |
| H06_nested_form | `<form id=a><form id=b><input name=x></form></form>` | 不一致 | 0.500 / 0.333 | html5ever 忽略嵌套 `<form id=b>`（只 1 个 form，input 归外层）；自研生成嵌套双 form（input 在内层 form 下） |
| H07_dup_attrs | `<div id=a id=b class='x' CLASS='y'>z</div>` | **一致** | 0.400 / 0.400 | 两者重复属性均“首值优先”且属性名小写化（`id=a`、`class=x`）；整树差异仅骨架 |
| H08_weird_attr_malformed_end | `<div =bad / foo=bar>z</ div>` | 不一致 | 0.400 / 0.400 | HTML5 tokenizer 产出属性名 `=bad`（自研 `is_attr_name_byte` 排除 `=`，跳过 `=` 生成 `bad`）；`</ div>` 在 html5ever 中被忽略并闭合 `<div>`（原始树 `#text("z")` 后多出的逗号只是比较脚本将 comment 节点序列化为空字符串再 join 产生的分隔符占位，DOM 中不存在额外空文本节点），自研把字面 `</ div>` 文本并入 div 文本 `z</ div>` |
| H09_utf8_entities | `<p>中文😀&nbsp;&#x0;&#x1F600;&copy;&bogus;</p>` | 不一致 | 0.400 / 0.400 | html5ever 解完整 HTML5 named entities（`&nbsp;` 保留为 U+00A0 非断行空格，`&copy;`→`©`），`&#x0;`→U+FFFD；自研把 `&nbsp;` 特意转成 ASCII 空格（`html.rs:9-12` 设计策略），`&copy;` 原样保留为字面文本；UTF-8 中文与 emoji 两边均无损 |
| H10_implicit_tbody | `<table><tr><td>1</td><td>2</td></tr></table>` | 不一致 | 0.667 / 0.571 | html5ever 插入 `<tbody>`（`table > tbody > tr`）；自研为 `table > tr` |
| H11_foster_text | `<table>abc<tr><td>ok</td></tr></table>` | 不一致 | 0.600 / 0.333 | html5ever 把游离文本 `abc` foster parent 到 table 之前并加 `<tbody>`；自研把 `abc` 作为 table 的第一个文本子节点 |
| H12_nonvoid_selfclose | `<div/>after<span>s</span>` | 不一致 | 0.571 / 0.286 | HTML5 忽略非 void `<div/>` 的 `/` 自关闭标志，`after` 与 `<span>` 都在 `<div>` 内；自研尊重 `self_closing` 立即闭合 div，`div` 为空，文本 `after` 与 `span` 在根级 |
| H13_li_autoclose | `<ul><li>1<li>2</ul>` | **一致** | 0.667 / 0.727 | 两者都闭合前一个 `<li>` 生成两个兄弟 `<li>`（自研 `close_open_li` 覆盖）；整树差异仅骨架 |
| H14_table_form | `<table><form><tr><td>x</td></tr></form></table>` | 不一致 | 0.667 / 0.500 | html5ever 在 table 下直接挂空 `<form>` 元素、tr 进隐式 `<tbody>`（form 不包住 tr）；自研生成 `table > form > tr > td` 且 tbody 缺失 |
| H15_rawtext_script | `<script>if(a<b){x='</script>'}after()</script>` | 不一致 | 0.400 / 0.333 | 两者都在首个 `</script>` 结束 script（文本均为 `if(a<b){x='`）；html5ever 把 script 放 `<head>`、后续 `'}after()` 文本放 `<body>`，自研把 script 元素与 `'}after()` 文本平铺在根 |
| H16_malformed_lt | `<div>a < b <!doctype html><p>c</p>` | **一致** | 0.571 / 0.667 | 游离 `<` 文本与 div 内 `<p>` 在 body 层一致（错位 doctype：自研跳过 `!` 声明，html5ever 忽略 in-body doctype，且本比较排除非 element 节点故等价）；整树差异仅骨架 |
| H17_select_in_table | `<table><select><option>o</select></table>` | 不一致 | 0.667 / 0.444 | html5ever foster parenting 将 `<select><option>` 移到 table 之前，table 为空；自研把 `<select>` 保留在 table 内 |
| H18_deep_unclosed | `<section><h3>head<div>body</section>tail` | **一致** | 0.667 / 0.667 | `</section>` 截断开放栈闭合 h3/div、`tail` 落到外层节点，body 子树一致；整树仅骨架差异 |

### 4.3 对 `BrowserSession` / locator / selector / snapshot ref 的影响评估（只读代码分析，未改对方代码）

交付代码引用点（只读核对）：

- `HtmlDocument::parse` 在 `browser.rs:324`（导航）、`browser.rs` 中 `apply_loaded` / `navigate_about` 等路径及 `layout.rs` 测试直接调用；`BrowserSession` 结构体字段直接持有 `doc: HtmlDocument`（`browser.rs` 顶部 `use crate::html::{collapse_whitespace, HtmlDocument, NodeId}`）。
- `BrowserSession` 的 snapshot ref 在 `browser.rs:696` 生成：`let reference = format!("@{}", entries.len() + 1)`，即 **`@1`, `@2`… 是按当次布局产出的 interactive entries 顺序临时编号**，再写入 `self.refs`；解析器切换或插入隐式节点后，只要可交互元素的遍历顺序、祖先可见性/角色判定或文本标签变化，`@n` 与具体元素的映射就会变（`activate_ref`/`resolve_ref` 依赖当前 `self.refs`）。`locator.rs` 另有独立的 `FixtureNode` 字符串 `node_id` CAS fixture（与真实 DOM 无 live handle），若引入真实 DOM 需统一 NodeId/ref 稳定身份，不能假设 `@n` 跨重渲染或跨后端稳定。
- `css.rs` 的 `Stylesheet::from_html_styles` 与选择器匹配依赖 `doc.tag_name`、`doc.attr`、`doc.parent` 祖先链（css.rs `tag/id/class` 匹配沿 `doc.parent` 向上）。隐式插入 `tbody` 后：
  - 后代选择器 `table tr` 不受影响，但**子代选择器 `table > tr` 将从匹配变为不匹配**；显式写了 `table > tbody > tr` 的规则会反过来从失配变匹配。
  - foster parenting 把 `<div>`/`<select>` 移到 `<table>` 外后，原选择器 `#wrapper table > div` 或父子位置命中失效；`<div/>` 不再自闭合会使后续节点从兄弟变子节点，改变祖先选择器、CSS 继承、盒模型包含块和点击 hit-test。
  - 嵌套 `<a>` 被拆成兄弟 `<a>` 会改变可点击链接数量与顺序，直接改变 `@1/@2` 列表顺序和 actionability 命中目标；嵌套 `<form>` 忽略与 `input` 的 form owner 归属改变表单读写目标（上游 `ADR-DD-001` 的 form read-footprint / CAS 语义受影响）。
- `layout.rs:754` `layout_document` 与 `Stylesheet` 直接遍历 `HtmlDocument` 的 `nodes: Vec<DomNode>`、`parent`、`children`、`NodeKind::{Element,Text}` 和 `NodeId=usize` 索引，同时 `doc.body()`（`html.rs:539`）与 `to_outline_text`（`browser.rs:727`）依赖 body/tag 结构。替换为 html5ever 有两条路径：
  1. **低风险适配路径（推荐 POC 后续验证）**：自写 `TreeSink`（或先用 RcDom 再转换原型）输出**保持现有 `HtmlDocument` arena 结构（`Vec<DomNode>` + `NodeId` 索引 + `parent`/`children`）**的实现，并把 quirks mode、`template_contents`（HTML template 子文档片段，不是普通 children）、namespace（SVG/MathML `QualName`）、隐式 html/head/body 是否纳入 snapshot 可见性规则显式处理；这样 layout/css 编译面改动最小。
  2. **直接替换 DOM 类型**：用 `RcDom`/`Handle` 替换 `HtmlDocument` 则侵入很大——`RcDom` 用 `Rc<RefCell<Node>>` 树、弱父指针、`NodeId` 需另建映射，且非 `Send`（跨 worker 传递需序列化）。
- **许可证与生产定位重大警示**：虽然 `markup5ever_rcdom` 的许可证是 `MIT OR Apache-2.0`，但其 crate 根文档（`lib.rs:10-21`）明确声明：**“This crate is not supported, nor published by the html5ever project”**（版本后缀 `+unofficial` 也印证）、**“It is not intended to be a production-quality DOM implementation, and has not been fuzzed or tested against arbitrary, malicious, or nontrivial inputs”**、**“don't build a web browser using it”**。因此本 POC 仅把 RcDom 用作测试解析载体；**生产方案应直接对 `html5ever` 的 `TreeSink` trait 实现自有 DOM arena sink，而不是把 `markup5ever_rcdom` 当生产 DOM 引入**。
- **自研 `TreeSink` 适配工作量实证**：本地 `markup5ever-0.40.0/interface/tree_builder.rs` 的 `TreeSink` 共 **25 个方法，其中 16 个无默认实现必须实现**（`finish`、`parse_error`、`get_document`、`create_element`、`create_comment`、`create_pi`、`append`、`append_based_on_parent_node`、`append_doctype_to_document`、`get_template_contents`、`same_node`、`set_quirks_mode`、`append_before_sibling`、`add_attrs_if_missing`、`remove_from_parent`、`reparent_children`），另有 `Handle` 关联类型与 `NodeOrText` 等接口约束。必须正确实现 adoption agency 依赖的 `reparent_children`/`remove_from_parent`/`append_before_sibling`/`same_node`，不是只写 `append` 就合规。估算原型 3–5 人日、含 quirks/template/namespace/snapshot 回归对齐约 2–4 人周（工程估算，非已测事实）。

### 4.4 html5ever 许可证闭包与依赖规模

- `html5ever = 0.40.1` 自身许可证：**`MIT OR Apache-2.0`**。
- 全平台 `cargo metadata` 第三方唯一 `name@version` 包数：**35 个**（含根包 36 个；唯一 crate 名也是 35）；Windows 目标 `cargo tree` 第三方唯一包数：**30 个**（口径差异来自平台条件依赖与多版本解析过滤）。
- 第三方包 `license` 字段缺失数：**0**；**没有任何 MPL-2.0、GPL、LGPL 包**。
- 许可证分布：
  - `MIT OR Apache-2.0`：25 个（含 `html5ever`、`markup5ever_rcdom`、`markup5ever`、`xml5ever`、`tendril`、`string_cache` 等）；
  - `MIT`：7 个；
  - `Apache-2.0 OR MIT`：1 个；
  - `(MIT OR Apache-2.0) AND Unicode-3.0`：1 个；
  - `Unlicense OR MIT`：1 个（`memchr 2.8.4`，可选 MIT 分支；唯一严格不在最窄 allowlist 的包，无强制 copyleft）。
- 哈希：`cargo tree` 输出 SHA-256 = `4b9ad3891f56aec84eaf2b364f8e1e68c898b389d3ceda3743124040c1375adb`；`dec03-html/Cargo.lock` SHA-256 = `b672ecc853d926691127e5794c34a065582cbe72f0401403685d9a7053f6bf70`。
- 完整逐包映射：`F:/XINGTIAN_poc/html_license_closure.json`；汇总日志：`logs/license_summary.txt`。debug target 目录 89 MiB，POC 可执行文件 1,798,144 字节（约 1.71 MiB）。相对 Boa，html5ever 依赖树小得多、许可证更干净。

### 4.5 API 稳定性与维护成本（基于 crates.io API 实证）

`logs/crates_io_html5ever.json`、`logs/crates_io_markup5ever_rcdom.json` 实测发布历史：

- `html5ever` 为 0.x 版本（按 SemVer 0.x 规则，每次 **0.minor 递增都可能包含破坏性 API 变更**）。近一年多连续发生多次 minor bump：
  - `0.35.0`（2025-07-02）→ `0.36.0`（2025-11-11，**已被 yanked**，次日发 `0.36.1`）→ `0.36.1`（2025-11-12）→ `0.37.0`（2026-01-09）/`0.37.1` → `0.38.0`（2026-01-22）→ `0.39.0`（2026-03-13）→ `0.40.0`（2026-09-11）→ `0.40.1`（2026-09-14）。
  - 从 0.35 到 0.40 约 14 个月经历 **6 个新 minor 系列**；历史版本中 `0.32.0` 也曾被 yanked。
- `markup5ever_rcdom` 版本后缀带 `+unofficial`，版本号与 html5ever 非简单一一对应：`html5ever` 已到 `0.40.1`（2026-09-14），而 crates.io 上 `markup5ever_rcdom` 没有 `0.40.0` 条目，直接从 `0.39.0+unofficial`（2026-05-05）跳到 `0.40.1+unofficial`（2026-11-05，比 html5ever 0.40.1 晚近 2 个月）。说明**测试用 rcdom 的版本发布节奏滞后于解析器且不受支持**，自研 `TreeSink` 直接依赖 `html5ever` reexport 的 `markup5ever` 类型可以避免 `markup5ever` 双版本 trait 不匹配风险（本次 Cargo.lock 中 `html5ever 0.40.1` 与 `rcdom 0.40.1+unofficial` 恰好共同解析到 `markup5ever 0.40.0`，但升级 minor 时必须同步核对）。

### 4.6 Stylo 只读成本评估（明确未做全量编译 spike）

**明确声明：本次未对 Stylo 执行 `cargo build` 或任何编译，只执行了 `cargo search`、`cargo metadata --format-version 1`、`cargo tree` 与 crates.io HTTP API 查询。**
**未全量编译的原因**：Stylo 解析依赖体量大、Servo 耦合深，全量编译和编写 `stylo_dom`/`TElement` 适配器属于重量级 spike，会在已有其他并行 Agent 任务运行的共享机器上长时间占用 CPU（前序 Boa/html5ever 两个依赖树同时编译时仅下载与增量构建就互相阻塞数分钟），超出本次限时 POC 的合理预算。按任务要求仅做只读评估。

只读实测证据（`logs/stylo_metadata.json` 与 `logs/stylo_tree.txt`（早期直接 curl crates.io 依赖端点因环境代理返回空响应，已改用 cargo metadata 成功获得完整解析依赖，空响应文件不用于结论）；Stylo 版本历史存 `logs/crates_io_stylo.json`；汇总 `stylo_license_closure.json`）：

| 维度 | 实测/只读证据 |
|---|---|
| 版本与许可证 | `stylo 0.26.0`，crates.io 发布于 `2026-12-14`；自身许可证 **`MPL-2.0`**（弱 copyleft，修改文件有源码提供义务，需要法务审查而非宽松 MIT/Apache 直接通过） |
| 依赖规模 | `cargo metadata` 解析得 **143 个 package 节点（含 probe 根包）/ 142 个第三方唯一 `name@version` 包**（唯一 crate 名 140）；`stylo` 直接 dependency 条目 **58 个 = 52 个 normal 依赖（`kind=null` 且 target 非特定）+ 6 个 build 依赖** |
| 构建脚本与原生绑定 | 解析图中带 `custom-build` target 的包约 **22 个**；`stylo` 本身在 metadata 中 `links = "servo_style_crate"`。default feature 为 `servo`，default 解析图中**未出现 `bindgen`/`clang` 包**；但 `Cargo.toml` 有 `bindgen` feature（optional `dep:bindgen`），若走 `gecko` feature 会启用 `bindgen`、`mozbuild`、`nsstring`、`style_traits/gecko` 等，带来 **libclang/bindgen 工具链与 Gecko C++ 绑定风险**；Servo feature 路径也包含 `mozbuild`（normal 直接依赖）、`malloc_size_of_derive`、`to_shmem`/`to_shmem_derive`（跨进程共享内存序列化） |
| MPL-2.0 闭包 | 全目标解析中 **`MPL-2.0` 包共 14 个**：`app_units`、`cssparser`、`cssparser-macros`、`dtoa-short`、`selectors`、`stylo`、`stylo_atoms`、`stylo_derive`、`stylo_dom`、`stylo_static_prefs`、`stylo_traits`、`to_shmem`、`to_shmem_derive`、`uluru`。其余含 `Unicode-3.0` 22 个、`Unlicense/MIT` 与斜杠写法等非标准 SPDX 字符串若干（`stylo_license_closure.json` 标出 19 个非窄 allowlist 项） |
| Servo 架构耦合 | 52 个 normal 直接依赖包含 Servo 自有生态栈：`app_units`、`euclid`（几何类型，但不是浏览器 layout 框树）、`servo_arc`、`stylo_dom`、`stylo_atoms`、`web_atoms`、`string_cache`、`precomputed-hash`、`to_shmem`、`selectors`、`malloc_size_of_derive`、`rayon`（并行样式计算）。Stylo 上游按 Servo DOM（`servo_dom`/`script` 组件）和 Gecko 双目标设计；嵌入外部自研 DOM 需要实现 `selectors`/`stylo_dom` 的 DOM 节点与元素 trait（属性 atom 化、namespace、shadow DOM/slot、样式失效标记、父/子/兄弟遍历与 mutation 失效钩子等），并将 DOM 表示成可被 `servo_arc`/`AtomicRefCell`/Send-Sync 并行样式系统安全访问的形态——与 XINGTIAN 当前纯 `std`、非线程安全 `Vec<DomNode>`、`HtmlDocument` 可变 arena 模型冲突显著 |
| 能力边界错配 | **Stylo 是 CSS 样式解析/计算引擎（style system），不是 HTML 解析器，也不提供完整 layout/box tree/几何计算引擎**。即便接入 Stylo，仍必须另接 HTML parser（如 html5ever）和 layout/geometry 引擎，并满足 `DD-018`（style→layout→geometry 依赖计算、不得伪造几何）与 `ADR-DD-001` 快照 read-footprint 规则 |
| API 变动速率 | `logs/crates_io_stylo.json` 实测：`0.20.0`（2026-08-04）、`0.21.0`（09-08）、`0.22.0`（09-30）、`0.23.0`（11-02）、`0.24.0`（11-11）、`0.25.0`（11-30）、`0.26.0`（12-14）——**约 4.4 个月内 6 个 minor 版本（平均 3 周左右一次破坏性 minor bump）**，且历史有 `0.16.1-servo-0.2` 这种紧贴 Servo 发布标签的版本命名。跟踪升级的持续维护成本极高 |

**结论草案**：Stylo 当前属于**“集成代价高、限时 spike 成本不可控”**的候选——不仅因为编译/依赖规模（142 第三方包、22 构建脚本、14 个 MPL-2.0 包、Servo 专用 DOM trait 桥接），更因为它**不提供 HTML parser 与完整 layout/geometry**，还需要每 2–4 周跟随一次破坏性 minor 升级。在本项目“默认零第三方 crate、DOM 仍为 std-only fixture、CSS/Layout 未实现、geometry oracle 未安装”的阶段，不建议在本周期投入全量 Stylo 编译 spike；若未来进入完整 CSS/Layout 架构阶段，应在**独立进程/分支、预编译缓存、专门预算（建议 ≥2–4 周专门 spike 而非限时小时级 POC）**下再做带冻结 DOM trait 原型的实测。

### 4.7 DEC-03 迁移成本与风险汇总

1. **解析层**：把 `HtmlDocument::parse` 替换为 html5ever 后端需自写 `TreeSink`（16 必需方法）或做 RcDom→arena 转换（原型可用，生产避免 rcdom）；`html.rs` 自研 `decode_entities` 的 `&nbsp;`→ASCII 空格策略与 WHATWG `U+00A0` 不一致（`html.rs:9-12` 属有意 fixture 策略），`collapse_whitespace` 虽能合并普通空白，但 `&nbsp;` 在 HTML5 规范中不应被普通空白折叠吃掉，切换 parser 会改变 label/accessible name 文本。
2. **DOM/ID/快照**：隐式 `html/head/body` 与 `tbody` 改变 `NodeId` 编号顺序和父子关系。若 `NodeId` 直接暴露为外部 ref 或用于 diff key，所有现有 fixture 的 NodeId 会漂移；`browser.rs:696` 的 `@n` 按布局后 entries 顺序编号，foster parenting / 嵌套 `<a>` 修正会改变 links/inputs 顺序，引发快照 diff 噪声和 read-footprint/CAS 误判（涉及未冻结 `ADR-DD-001`）。
3. **CSS/Layout**：`table > tr` 等子代选择器、`<div/>` 后兄弟层级、`<form>` 归属、`<select>` 位置都会改变 selector 匹配与布局盒树。现有 `layout.rs` 是自研子集盒模型，html5ever 引入的 `html/head/body`/`tbody` 默认样式（如 `display:table-row-group`）在 `css.rs` 当前默认样式表中是否存在需核对补齐，否则隐式节点可能被当普通 block/inline 误排版。**几何差分因 oracle 未安装未执行，不能宣称 Layout 兼容。**
4. **仓库依赖政策**：主仓当前 `Cargo.lock` 零第三方依赖、`SBOM.json` 在 `docs/supply_chain/SBOM.json`。引入 html5ever 将新增约 30–35 个第三方包（约 5–7 个传递宏/字符串原子 crate），需 SBOM 生成流程、license policy、供应链审计与离线 vendor 策略同步更新；本次 POC 未触碰这些文件。

---

## 5. 按协议 §5 填写的六维影响评估草案

> 严格使用 `DEC-02-03-poc-protocol.md` 第 5 节规定的六个维度名称（**兼容性、安全性、资源效率、Playwright Bridge、测试覆盖、Agent 信任边界**）及原表列结构。协议模板原注“结论栏保持‘待填’直至证据齐全”；按本次任务要求给出代理评估草案，**所有结论均非人类签署结论**，正式“结论”仍待委员会签署后生效。评估对象 manifest 能力维持 `UNSUPPORTED`。

### 5.1 候选一：Boa 0.22.0（`default-features = false`）—— DEC-02

| 维度 | 评估问题 | 证据要求 | 结论 |
|---|---|---|---|
| 兼容性 | 与已支持规范子集/fixture 的差分如何？是否引入未声明能力？ | 差分报告、oracle 版本、UNSUPPORTED 清单 | **草案：差分明显、未达冻结兼容（代理建议：退回补证 / 维持未冻结）**。纯 ECMAScript 执行与 Promise job 基础可用；正确用 `PromiseJob` 桥接 `queueMicrotask` 后 2 个微任务 fixture 与草案 ES oracle 一致，但默认不内建 `queueMicrotask`/`setTimeout`/`document`/`window`（`logs/boa_default_globals.log`）；误用 `GenericJob` 会导致微任务乱序（`GENERIC_JOB_TRAP_ORDER=s\|p1\|p2\|g1`）；`RuntimeLimitError` 不能被 JS `catch`（安全上有利，但与 Web 普通异常不同）；上游冻结事件 oracle 未安装、`ADR-RED-001` 未冻结；manifest 的 `javascript_execution`/`web_agent_event_loop` 仍为 `UNSUPPORTED`（`capabilities.rs:16-17`）。证据：`boa_results.json`、`logs/boa_green.log` |
| 安全性 | 是否扩大攻击面、跨 Context 泄漏或绕过 fail-closed？ | 故障注入与隔离红测日志 | **草案：存在已实证隔离与沙箱缺口，不满足同进程不可信沙箱条件（代理建议：退回补证，仅允许隔离 OS 进程内嵌方案继续研究）**。默认 Context 全局隔离通过；但宿主跨 Context 传原始 `JsValue` 会真实泄漏闭包秘密 `A_SECRET`、共享对象与 ArrayBuffer 内存（`--red host_leak` rc=101）；host Rust panic 穿透 JS try/catch（无外层 `catch_unwind` 时红 rc=101）；host 原生 `loop{}` 与 sleep 不受 `RuntimeLimits` 循环次数约束（外部 kill 实测 ~1.29s）；无墙钟与内存预算，单次 16Mi repeat 阶段进程峰值 RSS 达 415.83 MiB。正面点：显式循环/递归预算可硬中断且 `EngineError` 不被 JS `catch` 吞掉、中断后 Context 健康，host `JsNativeError` 可被 JS 捕获且不崩溃。证据：`logs/boa_child_*.log`、`logs/boa_red_*.log` |
| 资源效率 | 启动/RSS/维护开销如何？统计口径是否明确？ | 多轮原始数值与环境说明 | **草案：启动/内存开销在 debug 下偏高、依赖体量中等偏大（代理建议：补 release 多轮基准后再评）**。debug 口径 n=40 冷启动 p50=1248.6 µs、p95=1898.6 µs；建 Context+eval `1+1` p50=6563.5 µs、p95=9700.0 µs；JSON 往返吞吐 1.0172 MiB/s（含重复 eval 编译）；进程峰值 RSS 415.83 MiB、套件结束当前 RSS 19.00 MiB。第三方依赖 131（Windows 目标）/ 135（全目标 metadata）个包，与零第三方依赖基线冲突。原始数值见 `boa_results.json`，口径明确但未测 release、未做隔离逐用例 RSS 归因 |
| Playwright Bridge | 是否影响 Locator/Actionability 与 API 支持矩阵？ | 支持矩阵草案、fixture 记录 | **草案：若引入会显著改变支持矩阵与桥接层职责（代理建议：维持矩阵 `UNSUPPORTED`，先补桥接契约 fixture）**。引入 JS 后页面行为将从“静态 HTML 快照 + 值 fixture Action”变为“脚本可变 DOM + 异步任务后 DOM”，Locator 解析与 Actionability（visible/enabled/stable）必须等待并绑定 `document_epoch`/`page_generation`，旧 ref（`browser.rs:696` 的 `@n`）在脚本改 DOM 后必须 fail-closed；Promise 微任务与 DOM 更新检查点若未对齐 `AgentLoop`（`page.rs:210`）会产生 Actionability 竞态。当前桥接层尚未接 Boa，本 POC 未跑 Locator fixture，支持矩阵不得宣称 JS 相关项已支持 |
| 测试覆盖 | 红测是否可复现、是否纳入 test_registry 计划？ | 红绿日志、测试 ID 映射 | **草案：POC 内红绿可复现，但未纳入交付 test_registry（代理建议：退回补证）**。已实测 4 项协议红测均非零退出（均 rc=101：`logs/boa_red_rcs.log`），绿色套件 `logs/boa_green.log` rc=0 且核心断言 `BOA_GREEN_SUITE_CORE_PASS=true`；跨 Context 原始句柄泄漏与原生 host hang 作为已证实的边界缺陷如实记录而非掩盖。缺口：红测尚未以 `cargo test` / test_registry 形式进入交付仓库（且交付仓零第三方红线禁止直接放入），事件顺序 oracle 未冻结、缺 macrotask/Timer 交错与 release 基准。建议 test ID 计划映射：`DEC02-BOA-MT-ORDER-001`、`DEC02-BOA-HOST-LEAK-002`、`DEC02-BOA-PANIC-003`、`DEC02-BOA-LICENSE-004`（仅登记在 POC 草案，不代 test_registry 入库） |
| Agent 信任边界 | 是否误把候选结果当作已授权能力或放宽 Agent 权限？ | trust-boundary 说明、审批记录 | **草案：未放宽 Agent 权限、未改写能力清单（代理建议：维持未冻结，审批栏留空）**。本 POC 全部在 `F:/XINGTIAN_poc` 外部隔离目录运行，POC 中出现的 `__host_query` 只是进程内 mock DOM 数据，不是真实 DOM 能力；`javascript_execution` 等仍 `UNSUPPORTED`。上游详细设计要求不可信脚本在受限 OS 进程执行、跨进程仅传序列化消息；因此即便未来采用 Boa，Agent 也只能通过既有 `CapabilityManifest`/`NetworkBroker`/epoch-token 权限边界发起操作，JS 执行不自动授予 DOM/网络/文件/控制面权限。本报告非授权凭证、非 ADR，人类审批记录为空 |

**Boa 代理综合建议**：**退回补证（当前不可冻结）**。候选具备可嵌入性、原生 Rust API 与基本可配置的循环/递归 fail-closed 上限，许可证闭包（135/131 包）可追踪且宽松选择分支可用；但进入 ADR 前必须补齐：①受限 OS 进程隔离与外部墙钟/内存 watchdog；②禁止跨 Context 传原始 `JsValue` 的桥接契约及红测；③`PromiseJob` 统一微任务桥与上游冻结事件顺序 oracle（含 `AgentLoop`/epoch token）；④`catch_unwind` 包裹全部 host 调用的强制封装；⑤release 多轮性能/RSS 基线与 test_registry 计划；⑥零第三方红线与 SBOM 政策变更审批。

### 5.2 候选二：html5ever 0.40.1（parser）—— DEC-03 HTML Parser 部分

| 维度 | 评估问题 | 证据要求 | 结论 |
|---|---|---|---|
| 兼容性 | 与已支持规范子集/fixture 的差分如何？是否引入未声明能力？ | 差分报告、oracle 版本、UNSUPPORTED 清单 | **草案：对 HTML5 树构造规范明显优于自研 fixture，但与现有自研子集 fixture 差分大（代理建议：退回补证 / 维持未冻结）**。18 个畸形用例 html5ever 全部无 panic 且按 WHATWG 规则生成隐式 `html/head/body`、`tbody`、adoption agency、foster parenting；与自研 `HtmlDocument::parse` 整树完全匹配率 **0%（0/18）**、body 子树完全一致率 **27.78%（5/18）**（`html_cases_results.json`）。这意味着迁移到成熟 HTML5 parser 会改变现有依赖自研局部规则的 fixture 预期，必须显式冻结迁移后的规范目标与 oracle（如 html5lib-tests / Chromium 子集，本次未跑 WPT/html5lib 官方语料）。`html5_parser` 在 manifest 仍为 `UNSUPPORTED`（`capabilities.rs:15`），未引入已声明能力 |
| 安全性 | 是否扩大攻击面、跨 Context 泄漏或绕过 fail-closed？ | 故障注入与隔离红测日志 | **草案：解析器本身错误恢复良好，但测试用 RcDom 不可直接用于对抗输入生产 DOM（代理建议：退回补证）**。本语料 18 例 html5ever 0 panic、无静默丢弃整文档；传递依赖 35 个第三方包许可证全可追踪、无 MPL/GPL。安全缺口与注意点：① 官方测试库 `markup5ever_rcdom` 文档明确声明未针对恶意/复杂输入 fuzz、不支持生产使用（`lib.rs:10-21`），若误把它当生产 DOM 会引入 `Rc<RefCell>` 借用 panic 面与未审计内存增长面；② html5ever 是 tokenizer/tree builder，不做 encoding sniffing 自动网络字节解码的全链路安全策略（本 POC 用 Rust `&str` UTF-8 输入，未测非 UTF-8 编码嗅探、BOM、跨编码脚本逃逸），也未限制 DOM 节点数上限（自研有 50,000 节点/512 深度/4 MiB 上限，替换后需在 sink 或调用方重建资源上限）；③ 跨 Context/Realm 隔离属于 JS/DOM 宿主层，不由 html5ever 提供 |
| 资源效率 | 启动/RSS/维护开销如何？统计口径是否明确？ | 多轮原始数值与环境说明 | **草案：依赖树与二进制体量较小，DOM 内存开销未做压力基准（代理建议：补自研 TreeSink 内存/深度上限基准）**。Windows 目标第三方包 30 个（全目标 metadata 35 个），debug POC 可执行文件约 1.71 MiB，debug target 89 MiB（对比 Boa 约 15 MiB exe / 677 MiB target）。18 个短用例解析单次亚毫秒级（各例 `h5_ms` 在 `html_cases_results.json`，样本太短不作稳定吞吐结论）；未采集 4 MiB/大深度 HTML 的峰值 RSS 和深嵌套栈安全测试，未做 release 吞吐基准。版本维护成本中等：html5ever 0.x 约 14 个月 6 个 minor bump 且有 yanked 版本，需锁定 minor 并定期升级 |
| Playwright Bridge | 是否影响 Locator/Actionability 与 API 支持矩阵？ | 支持矩阵草案、fixture 记录 | **草案：影响直接且显著（代理建议：仅作为 parser 候选进入 ADR 补证，不宣称 Locator 兼容）**。切换解析器后：① `table` 内多一层 `<tbody>`，使 `table > tr` 子代 selector 失配；② foster parenting 改变 `<div>`/`<select>` 祖先链与兄弟顺序，改变 CSS 选择器、`label_for`/`text_content` 与 hit-test；③ 嵌套 `<a>` 被拆成两个链接、`<div/>` 不闭合包裹后续节点，改变 interactive entries 数量与遍历顺序，从而改变 `browser.rs:696` 的 `@1/@2` ref 分配；④ `locator.rs` 目前是字符串 `FixtureNode` 的 fixture，并无 HTML5 selector 引擎。因此必须重跑 Locator/Actionability fixture 差分、定义 ref 稳定性规则并保持 `html5_parser`/`css_layout_and_geometry` 支持矩阵诚实标注 `UNSUPPORTED`（在签署前） |
| 测试覆盖 | 红测是否可复现、是否纳入 test_registry 计划？ | 红绿日志、测试 ID 映射 | **草案：本 POC 畸形语料红绿与 trait 编译红测可复现，但协议要求的真实几何 oracle 与 WPT 差分缺失，未入 test_registry（代理建议：退回补证）**。红测 rc 全部实测非零：`html_red_recovery` rc=101、`html_red_geometry` rc=101（维持 `partial_oracle_not_installed`）、`html_red_license` rc=101、`rustc` 错误 trait impl rc=1（`logs/html_red_rcs.log`）；绿色 `logs/html_green.log` rc=0 且 `TRAIT_SWAP_COMPILE=PASS`、`GREEN_ASSERTIONS=PASS`。缺口：① 协议 §3.4 要求真实 `style→layout→geometry` 差分与容差/oracle 版本，本次仅做 DOM 结构差分，geometry 维持 `partial_oracle_not_installed`（诚实不伪造）；② 尚未接入官方 html5lib-tests 大规模语料和 encoding 测试；③ 未纳入交付 `test_registry`。建议映射 ID：`DEC03-H5EVER-RECOVERY-001`、`DEC03-H5EVER-GEOMETRY-MISSING-002`、`DEC03-H5EVER-TRAIT-003`、`DEC03-H5EVER-LICENSE-004` |
| Agent 信任边界 | 是否误把候选结果当作已授权能力或放宽 Agent 权限？ | trust-boundary 说明、审批记录 | **草案：未放宽权限、未误标能力（代理建议：维持未冻结）**。实验结果只保存在仓库外 POC 目录；没有修改 `CapabilityManifest`、任何能力清单文件或 `UNSUPPORTED_FEATURE` 行为或 README/WBS。即使未来采用 html5ever，HTML 解析不等于获得脚本执行、网络访问、外部 CSS 加载或真实几何可见性，Agent 可见的 DOM/文本仍须受 epoch/CAS/权限边界约束。本报告签署栏留空、非审批记录 |

**html5ever 代理综合建议**：**退回补证（parser 方向值得进入 ADR 预备研究，但不得在当前阶段冻结，且明确不建议采用 `markup5ever_rcdom` 作为生产 DOM）**。理由：parser 本身表现符合 HTML5 树构造预期、依赖小、许可证干净（MIT/Apache 为主、无 MPL）；但需补：① 自有 `TreeSink`（16 必需方法）直接写入受控 DOM arena 并保留节点/深度/字节上限；② 用 html5lib-tests/WPT 子集与冻结 oracle 验证；③ 评估隐式 `html/head/body`/`tbody`/foster parenting 对 `css.rs`/`layout.rs`/`browser.rs` `@n` ref 和 `ADR-DD-001` read-footprint 的迁移影响；④ geometry/layout 仍走可替换 trait 与独立差分 POC（`partial_oracle_not_installed` 不得消除）；⑤ SBOM、供应链政策与 test_registry 计划。

### 5.3 候选三：Stylo 0.26.0（CSS/style 引擎类别，未编译）—— DEC-03 Stylo 部分

| 维度 | 评估问题 | 证据要求 | 结论 |
|---|---|---|---|
| 兼容性 | 与已支持规范子集/fixture 的差分如何？是否引入未声明能力？ | 差分报告、oracle 版本、UNSUPPORTED 清单 | **草案：未做编译或 API spike，无 CSS 属性支持/解析差分证据；且 Stylo 不含 HTML parser 与完整 layout 引擎（代理建议：维持未冻结）**。仅完成 metadata/tree/crates.io 只读核查；未产出任何 style→layout→geometry 运行结果，不能用 Stylo 的成熟度替代本项目 Layout 兼容证据。`css_layout_and_geometry` 仍为 `UNSUPPORTED`（`capabilities.rs:18`）。按协议 §3.1 规定，未验证 API 稳定性、许可证与构建成本前不得假定可用——本次只读结果已表明构建成本、DOM 耦合与版本变动速率风险很高 |
| 安全性 | 是否扩大攻击面、跨 Context 泄漏或绕过 fail-closed？ | 故障注入与隔离红测日志 | **草案：未做运行时攻击面测试，静态依赖面与许可证审查已显示高复杂度（代理建议：维持未冻结）**。142 个第三方包、22 个 custom-build 包、`rayon` 并行计算与 `to_shmem` 共享内存序列化扩大了供应链与并发安全审计面；`gecko` feature 会引入 `bindgen`/Gecko 绑定（default `servo` feature 下未解析到 bindgen，故不夸大为默认必然需要 libclang）。许可侧有 **14 个 `MPL-2.0` 包**（含 `stylo` 本体、`cssparser`、`selectors` 等），弱 copyleft 义务需法务审查修改源码披露与分发方式；非窄 allowlist 许可证共 19 项。未经编译和 fault-injection 测试，无法给出 fail-closed 结论 |
| 资源效率 | 启动/RSS/维护开销如何？统计口径是否明确？ | 多轮原始数值与环境说明 | **草案：静态依赖与维护开销明确偏高，运行时性能/RSS 未测（代理建议：本周期不做全量编译 spike）**。直接依赖 52 normal + 6 build（58 条目），全解析 142 个第三方包；维护成本实证：`0.20.0`（2026-08-04）到 `0.26.0`（2026-12-14）约 4.4 个月发布 **6 个新 minor**（约每 3 周一次，0.x minor 语义下可含破坏性变更），另有 Servo 绑定版本命名（如 `0.16.1-servo-0.2`）。Stylo 围绕 `rayon` 并行样式遍历优化，面向单节点/小 fixture 的 Agent 控制流未证明低延迟；未实测 RSS/启动，故不作性能数字宣称 |
| Playwright Bridge | 是否影响 Locator/Actionability 与 API 支持矩阵？ | 支持矩阵草案、fixture 记录 | **草案：尚无直接桥接证据，理论上 CSS 能力扩展会改变可见性/布局判定但必须先有真实几何（代理建议：维持支持矩阵 `UNSUPPORTED`）**。Playwright Locator 的 visible/actionable 判定依赖 computed style、box 尺寸与命中测试（`DD-018` 要求不得伪造可见性或几何位置）。Stylo 只负责样式计算，若无与之匹配的 DOM 样式失效传播（computed style dirty flag、祖先/兄弟选择器失效）、布局与几何后端，单独引入 Stylo 反而容易造成“computed style 看似有效但 geometry/visibility 失真”的半实现风险。本次未改支持矩阵 |
| 测试覆盖 | 红测是否可复现、是否纳入 test_registry 计划？ | 红绿日志、测试 ID 映射 | **草案：未运行 Stylo 代码红绿测试（未编译），仅登记只读成本证据，不满足协议通过判据（代理建议：维持未冻结，或未来单独立项限时受控 spike）**。已复现归档的是 `cargo metadata` / `cargo tree` 只读输出与解析脚本（`logs/stylo_metadata.json`、`logs/stylo_tree.txt`、`stylo_license_closure.json`），可以复现依赖数、许可证闭包与版本历史核查；但没有 Stylo CSS 解析/计算红绿测试、无 geometry 差分、无 trait 替换编译实验、未纳入 test_registry。协议 §3.4 要求五个维度均有证据方可通过——本候选明确未达到 |
| Agent 信任边界 | 是否误把候选结果当作已授权能力或放宽 Agent 权限？ | trust-boundary 说明、审批记录 | **草案：未误标能力、未扩大权限（代理建议：维持未冻结）**。Stylo 未进入交付依赖图、未生成任何真实 CSS/Layout 能力声明，manifest 保持 `UNSUPPORTED`。报告明确写明“未做全量编译 spike”及理由，避免将上游库的声誉或仅依赖解析成功误读为已验证可用；人类审批记录为空 |

**Stylo 代理综合建议**：**维持未冻结（本周期不建议集成，暂不做全量编译 spike）**。只有当项目正式进入完整 CSS/Layout 阶段、且有独立多周预算与预编译缓存时，才值得在隔离分支做针对 `TreeSink`/DOM `selectors` trait 适配的原型 spike；本周期若需推进 CSS，优先保持 DD-005 可替换 CSS trait 边界并单独评估轻量纯 Rust CSS parser，而非直接引入 Servo/Stylo 全栈。

---

## 6. 人类委员会决策参考汇总（非签署结论）

| 候选 | 代理建议（三选一参考） | 核心理由摘要 |
|---|---|---|
| Boa 0.22.0（default-features=false） | **退回补证**（维持 DEC-02 未冻结） | 循环/递归 fail-closed 与 host 错误映射可行；但原始 `JsValue` 跨 Context 泄漏、原生 host 挂起不受限、无墙钟/内存预算、微任务队列需按 `PromiseJob` 正确桥接且上游事件 oracle/`ADR-RED-001` 未冻结；需 OS 进程隔离方案与 release 基准 |
| html5ever 0.40.1（仅 parser；生产自写 `TreeSink`） | **退回补证**（维持 DEC-03 未冻结；不选 RcDom 作生产 DOM） | HTML5 错误恢复与许可证闭包良好（MIT/Apache 为主、35/30 包、无 MPL）；但与自研 fixture body 子树一致率仅 27.78%，影响 CSS selector、`@n` ref、form 归属与快照 read-footprint；缺 html5lib/WPT 冻结 oracle 与 geometry oracle（`partial_oracle_not_installed`） |
| Stylo 0.26.0（仅只读评估） | **维持未冻结**（本周期不建议集成/不做全量编译 spike） | 142 第三方包、52 normal direct deps、14 个 MPL-2.0 包、Servo `stylo_dom`/`servo_arc`/`to_shmem` 耦合、4.4 个月 6 次 minor bump，且只提供 style 而非 HTML parser 与完整 layout geometry |

---

## 7. 交付仓库零改动核验证据

| 核验项 | 实验前（`logs/delivery_hashes_before.txt`） | 实验后（`logs/delivery_hashes_after.txt`、`logs/delivery_integrity_check.txt`） | 结果 |
|---|---|---|---|
| `F:/XINGTIAN/Cargo.toml` SHA-256 | `cfe3cb6d9f101670649b862bf9b647647148bd14bcee85b5448ed5dc32358ae5` | `cfe3cb6d9f101670649b862bf9b647647148bd14bcee85b5448ed5dc32358ae5` | 完全一致 |
| `F:/XINGTIAN/Cargo.lock` SHA-256 | `8b739b4029a0a417569f29f7bd1a95717c3742b405abb5dd822d3d84b2e527b5` | `8b739b4029a0a417569f29f7bd1a95717c3742b405abb5dd822d3d84b2e527b5` | 完全一致 |
| `F:/XINGTIAN/docs/supply_chain/SBOM.json`（仓库根无 `SBOM.json`） | 未在初始命令列根不存在文件之外写任何文件；从未以任何方式写 SBOM | SHA-256 `c54e950aac8a4c0108b13c266e5f2d27fff894d2d2cdcfdad485e01de9dbb3bc`；`git diff --exit-code` 保护文件检查 **rc=0** | 未改动（tracked 文件 `git diff --name-only` 输出为空） |
| `F:/XINGTIAN/crates/aiweb-core/src/html.rs` | 只读 `Read` 与 `#[path]` 编译引用 | SHA-256 `288f36da22237576abeafe4f073495b487a61e1ac961d7a60de7c797d1cdd373`；`git diff` rc=0 | 未改动 |
| `F:/XINGTIAN_wt/` worktrees | 从未写入，也未在其中运行 git/cargo | 仅初始环境目录列表外无交互 | 零写入 |

注：只读 `git status --porcelain` 显示仓库有若干 untracked 条目（`.workbuddy/memory/...`、`继续推进开发.miora` 等），均非本 POC 创建，本 POC 对 `F:/XINGTIAN` 没有任何写操作。所有 POC 写入严格位于 `F:/XINGTIAN_poc/` 下。实验中只终止过本 POC 自己 spawn 的子进程（`--child-default-loop` 与 `--child-host-hang` 超时 kill，以及 `--red` 测试子进程自身 panic 退出），未终止任何其他进程；未使用 `rm -rf`/`shutil.rmtree`。

---

## 8. 原始证据文件与日志索引（均相对于 `F:/XINGTIAN_poc/`）

### 8.1 汇总 JSON 与报告
- `POC_REPORT_DEC02_DEC03.md`：本报告（`DRAFT_PENDING_SIGNATURE`）
- `poc_summary.json`：环境、版本与交付仓哈希汇总
- `boa_results.json`：Boa 四类红绿用例、微任务、冷启动 40 点原始数组、JSON 吞吐、RSS 完整结果
- `boa_license_closure.json`：Boa 全量第三方许可证映射、分布、非窄 allowlist 标出项、tree/lock SHA-256
- `html_cases_results.json`：18 个 HTML 用例完整 html5ever / 自研规范化树、body_exact、F1、耗时、panic 标志
- `html_license_closure.json`：html5ever 依赖闭包许可证逐包映射与哈希
- `stylo_license_closure.json`：Stylo metadata 解析依赖许可证闭包（未编译）
- `boa_metadata.json`、`html_metadata.json`：cargo metadata 原始 JSON
- `dec02-boa/`（含 `Cargo.toml`/`Cargo.lock`/`src/main.rs`/`examples/probe_default_globals.rs`）、`dec03-html/`、`stylo-probe/`、`trait-red/`、`license_audit.py`：可复现 POC 源码与脚本

### 8.2 `logs/` 目录关键日志
- 环境/完整性：`logs/environment_info.txt`、`logs/delivery_hashes_before.txt`、`logs/delivery_hashes_after.txt`、`logs/delivery_integrity_check.txt`
- Boa 构建与运行：`logs/boa_build.log`（初次依赖编译日志，末端记录了 `main` 初稿误将 `JsString` 传 `Source` 的类型错误，随后修正并跑通）、`logs/boa_minimal_build2.log`、`logs/boa_minimal_run.log`、`logs/boa_full_build_final.log`、`logs/boa_green.log`（最终完整绿色套件 stdout/stderr，含宿主注入 panic 被 `catch_unwind` 截获时 Rust panic hook 输出的 backtrace 提示——属预期注入记录）、`logs/boa_green_rc.log`、`logs/boa_default_globals.log`
- Boa 子进程隔离原始输出：`logs/boa_child_default_loop.log`（默认无循环限制，空输出由父进程 2s 强杀）、`logs/boa_child_cross_transfer.log`、`logs/boa_child_host_hang.log`
- Boa 红测与 rc：`logs/boa_red_microtask_order.log`、`logs/boa_red_host_leak.log`、`logs/boa_red_panic_escape.log`、`logs/boa_red_license_trace.log`、`logs/boa_red_rcs.log`
- 依赖树与许可证：`logs/boa_tree.txt`、`logs/boa_tree_windows_target.txt`、`logs/html_tree.txt`、`logs/html_tree_windows_target.txt`、`logs/stylo_tree.txt`、`logs/license_summary.txt`、`logs/license_audit_stdout.log`
- HTML 运行与红测：`logs/html_full_build.log`、`logs/html_green.log`、`logs/html_green_rc.log`、`logs/html_red_recovery.log`、`logs/html_red_geometry.log`、`logs/html_red_license.log`、`logs/html_red_trait_compile.log`、`logs/html_red_rcs.log`
- Stylo 与 crates.io API 只读元数据：`logs/stylo_metadata.json`（大文件亦复制/引用根级？主文件为 `logs/stylo_metadata.json`）、`logs/stylo_metadata.stderr.log`、`logs/stylo_tree.txt`、`logs/crates_io_stylo.json`、`logs/crates_io_html5ever.json`、`logs/crates_io_markup5ever_rcdom.json`、`logs/crates_io_boa_engine.json`

### 8.3 已知的实验限制与失败如实记录
1. **Stylo 未编译**：只读 metadata/tree/API 评估，无 Stylo 运行期性能、内存或 CSS 兼容数据。
2. **Geometry oracle 未安装**：维持 `partial_oracle_not_installed`，仅完成 DOM 结构差分；没有 HTML5 Layout/geometry 兼容性结论。
3. **事件顺序 oracle 未上游冻结**：微任务对照使用明确列出的 ES 微任务 FIFO 草案 oracle；`AgentLoop` fixture 未与 Boa 实际 `JobExecutor` 联动测试；macrotask（Timer/DOM 事件）与 Promise 微任务交错未做完整测试。
4. **性能口径为 debug 且非无负载独占机器**：冷启动与 JSON 吞吐均为 `dev` debug profile 且构建/测试期间机器有其他并行任务；数据仅供候选相对比较参考，不作硬性能门槛。
5. **harness 中间迭代错误记录**：初版 harness 曾因误用 `Source`/`js_string!` 类型、`Context::default()` 不存在 `queueMicrotask`、初版手动推导的 fixture2 oracle 把 `q1` 排在先注册的 `Promise.catch` reaction 前（经推导修正为 `sync|catch:e1|q1|after:chain`，修正后的 ES 入队逻辑见 §3.1）、以及循环内重复 eval 顶层 `const` 触发 lexical redeclaration SyntaxError 而中断；这些问题均在 POC 内修正后重新完整跑出最终 `rc=0` 结果。中间编译失败日志保留在 `logs/boa_minimal_build*.log`、`logs/boa_full_build*.log`、`logs/html_full_build.log` 中供审计追溯（早期失败 stdout 被最终同名日志覆盖，未保留早期 stdout 副本，特此如实说明）。

---

## 9. 签署栏（留空）

| 角色 | 姓名 | 日期 | 结论 |
|---|---|---|---|
| 架构评审 |  |  |  |
| 内核评审 |  |  |  |
| 安全评审 |  |  |  |
| QA/工具链 |  |  |  |
| 要件方签署 |  |  |  |

> 本报告为 `DRAFT_PENDING_SIGNATURE` 实验证据草案。签署栏全部空白，不构成 DEC-02 或 DEC-03 冻结、ADR 批准或任何组件进入交付依赖图的授权。