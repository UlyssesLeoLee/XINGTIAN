---
document_id: AIPWE-ARCH-P16-001
title: Phase 16 架构审计 — Plugin/App 集群判定、模块协作诊断与高性能核心重构方案
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
audit_base: ca7f5c5 (P15 合入 dev，CI run 52885014722 success) / P16 启动基线 c0c4ec6
---

# Phase 16 架构审计 — Plugin/App 集群判定、模块协作诊断与高性能核心重构方案

> **审计对象问题（用户原话）**：“整体架构是否处于解耦原子化的plugin集群组成的app集群？各个模块之间协作是否正确，从架构重构的角度，把这个项目改良成高性能高品质的rust浏览器和无头浏览器核心”。

> **边界声明**：本文是工程架构审计与重构记录，不是安全验收、沙箱验收或浏览器兼容证明。项目保持纯 Rust `std`、零第三方 crate（`Cargo.lock` 恰 5 个工作区包、0 个 `source =`，版本均 `0.1.0`）、`EgressPolicy::LoopbackOnly`（公网默认关闭）、`https://` socket 前以 `https_tls_unsupported_pure_std` 拒绝（绝不降级明文）、无 JavaScript、无 WebSocket/SSE 推送、会话/Cookie/快照/事件仅存进程内存重启丢失（`NOT durable audit evidence`）、无 OS 沙箱。所有 ADR/DEC 保持 `DRAFT_PENDING_SIGNATURE` 未代签。

## 1. 一句话结论

1. **重构前是不是“解耦原子化 plugin 集群组成的 app 集群”？——不是。**
   它是一个 **Cargo workspace 下 5 个包静态链接、直接模块函数调用的模块化单体（modular monolith）**，外加 6 个各自内嵌引擎或夹具副本的二进制程序。它**没有**统一的插件生命周期/注册契约（绝大多数 trait 端口是仅供夹具测试的“装饰性端口”），**没有**运行时插件发现或原子注册机制，**也没有**多个进程围绕同一浏览器内核协作的 app 集群：不同本地服务进程各自内嵌独立的内存会话池，彼此状态不共享。反而存在巨型上帝模块、生产代码模块循环依赖（`mcp_protocol ↔ mcp_tools`）、69 处集成测试 `#[path]` 源码复制、全局单线程 actor 把所有会话串行化等问题。
2. **模块协作正确吗？——底层核心分层方向基本正确且无环，局部契约（句柄/防陈旧/交接防旧）正确；但顶层编排、并发模型、安全模型接入和传输协作存在实质性缺陷。**
   - 做对的：Cargo 包依赖方向干净（`aiweb-core` 不依赖任何上层包）；`aiweb-core` 45 个顶层模块的静态依赖图 Tarjan SCC 为 0 个 size>1 强连通分量；`BrowserSession` 失败导航保留旧页、快照代际防陈旧（`StaleSnapshot`）、`HandoffSession` epoch fencing 防旧 epoch 指令、池层人机交接时 AI 写操作拒绝 `control_owner_conflict(409)` 而放行只读观察；`McpExecutor` 与 `PoolCaller` trait 让协议路由可注入 Mock 测试；`PoolError` 统一映射到 REST/MCP/WebDriver。
   - 做错的：所有会话挤在一个 worker 线程上（`wait`/慢网络造成全局队头阻塞）、`BrowserSession` 因 `RefCell`/非 `Send` fetcher 不可跨线程、P2/P3 安全治理模块与真实浏览器执行链路完全脱节、`ports.rs` 9 个端口 trait 在生产代码中 0 消费方、`mcp_protocol` 与 `mcp_tools` 双向互依、每标签独立 Cookie 罐而 `space_id` 写死、`#[path]` 把同一模块单测重复编译运行十余次、本地 HTTP 无长连接且缓冲字节丢失破坏管线复用。
3. **P16 的重构定位（务实而非口号）**：在**不新增 crate、不改 `Cargo.toml`、不走动态 DLL ABI**的约束下，把内核改造成 **“进程内静态端口/插件注册 + 按会话并发内核 + 每会话零空闲线程 + 本地 HTTP/1.1 精确长连接 + 多协议薄适配层”** 的高品质无头核心。这是浏览器引擎的正确解耦粒度——而不是把 DOM 解析或布局拆成跨机器微服务。**P16 完成后它仍然是静态链接的进程内插件架构（外加本地协议服务），不会也不应宣称变成了第三方动态二进制插件生态或跨机器微服务集群。**

## 2. 可复现的审计方法与实测证据

所有数字均在 Windows 24 核机器上对真实源码扫描与真实回环程序测得（非估算）：

- **包级依赖**：读取根 `Cargo.toml`、`crates/*/Cargo.toml`、`apps/*/Cargo.toml` 的 `[dependencies]` 并扫描全部 `src/`、`tests/` 下 `use aiweb_*` / `aiweb_*::` 交叉引用。结果与清单完全一致：
  - `aiweb-core` 不依赖任何工作区包；
  - `aiweb-console`、`aiweb-ego`、`aiwebctl` 依赖 `aiweb-core`；
  - **`aiweb-headed` 的 `[dependencies]` 为空**，代码里 0 处引用 `aiweb-core` —— 它是一套完全独立的 P10 窗口夹具契约实现，不复用浏览器内核。
- **模块依赖与环检测**：剥离注释后扫描 `use crate::<mod>` / `crate::<mod>::` / 非测试块 `super::<mod>`，对顶层 `.rs` 模块做 Tarjan 强连通分量算法：
  - `aiweb-core`（45 个模块）：SCC>1 为 `[]`；fan-out 最高为 `browser`（7 个）、`layout`（2 个），多数 P2/P3 模块仅依赖 `types` 或 crate 根 `EngineError`（扁平“孤岛”结构）；fan-in 最高 `types`（4）、`html`（3）。
  - `aiweb-console/src`（当时 16 个模块，跨 `lib.rs`/`main.rs` 源码集合）：检出 **`mcp_protocol` ↔ `mcp_tools` 双向依赖环**（`SCC = ["mcp_protocol", "mcp_tools"]`）。非测试生产代码证据：
    - `mcp_tools.rs:6`：`use crate::mcp_protocol::McpExecutor;`
    - `mcp_protocol.rs:13-16`：`use crate::mcp_tools::{get_prompt, resource_definitions, ..., tool_definitions, DEFAULT_PROTOCOL_VERSION, ...};`，并在 `McpExecutor::read_resource` 默认实现（`:41`）、`McpSessionContext::default`（`:70`）、`prompts/list`（`:336`）直接硬编码调用 `crate::mcp_tools::...`。
    - 此外 `mcp_protocol.rs:881` 测试模块还引用 `crate::mcp_tools::{format_tool_error_result, PoolMcpExecutor}`（测试依赖，单独说明）。
- **`ports.rs` 装饰性端口核验**：对 `crates/aiweb-core/src/ports.rs` 中全部 9 个 `pub trait`（`TaskStore`、`EffectStore`、`PagePort`、`WebEngineFactory`、`PolicyEvaluator`、`NetworkBroker`、`SandboxExecutor`、`Clock`、`EvidenceWriter`），在排除定义文件后的所有 `crates/*/src` 与 `apps/*/src` 生产源码里按词边界搜索引用次数，结果**全部为 0 个文件**。它们只在 `crates/aiweb-core/tests/types_ports_regressions.rs` 里被夹具假实现使用。对比之下，真正接入运行链路的端口是 `http_client::PageFetcher`、`mcp_protocol::McpExecutor`、`webdriver_compat::PoolCaller`。
- **真实引擎依赖闭包**：从真实网页会话入口 `{browser, http_client}` 沿模块 `use` 边做闭包遍历，只能到达 **9/45** 个模块：`browser, css, handoff, html, http_client, layout, page, types, url`（去重含 `types`）。`ssrf_guard`、`network_broker`、`origin_isolation`、`resource_limits`、`sandbox_admission`、`credential_broker`、`effect_journal`、`clock_lease`、`audit_trail`、`page_ownership` 等安全/治理模块**零引用出现在 `http_client.rs`、`browser.rs`、`headless_pool.rs`**。另有 P1 夹具域模块（`task/state/action/graph/scheduler/locator/snapshot/fixture` 模型，其中 `locator` 面向 `FixtureTree` 而非 `HtmlDocument`）与 P13 真 HTML 树会话并行存在——`BrowserSession` 自己在 `browser.rs` 里定义了 `SnapshotRefEntry`，不复用 `snapshot.rs`/`observation_ref.rs` 的引用模型。
- **源码规模与上帝函数**（基线实测行数）：
  - 最大文件 Top：`browser_window.rs` **3478**、`headless_pool.rs` **2791**（合并前基线）、`toon_chrome.rs` **2519**、`ui.rs` **2279**、`workspace.rs` **1582**、`scenarios.rs` **1398**、`mcp_protocol.rs` **1337**、`mcp_tools.rs` **1248**、`layout.rs` **1213**、`scene3d.rs` **1194**、`browser.rs` **1044**。
  - 最大函数体（花括号配对扫描）：`render_toon_chrome`（`toon_chrome.rs:1078`）**1310 行**、`render_browser_scene`（`scene3d.rs:139`）**434 行**、`tool_definitions`（`mcp_tools.rs:166`）**366 行**、`render_frame`（`browser_window.rs:2676`）**288 行**、`handle_json_rpc_message`（`mcp_protocol.rs:137`）**245 行**、`handle_accel`（`browser_window.rs:1418`）**226 行**、`dispatch`（`browser_window.rs:945`）**210 行**、`execute_chrome_action`（`browser_window.rs:2400`）**204 行**、`read_http_request`（`headless_http.rs:348`）**203 行**。注：`ui.rs` 的 `page_html`（1618 行）主要是内嵌 HTML 模板字符串字面量，不宜把它当成 1618 行控制流逻辑，但其 2279 行单文件仍混合面板、诊断、3D WebGL 视图。
- **测试源码复制**：全工作区共 **81 处** `#[path = "../src/<mod>.rs"]` 分布在 27 个集成测试文件中：`aiweb-console` **69 处 / 15 个文件**、`aiweb-ego` 10 处 / 10 个文件、`aiweb-headed` 2 处 / 2 个文件。仅 `aiweb-console` 就把同一批 `api.rs/ui.rs/session.rs/...` 源码重复编译进 15 个独立测试 crate，模块内部 `#[cfg(test)]` 单测被重复执行约 14 次，各测试二进制还持有各自的模块静态变量副本。
- **基线测试与 CI 事实**：P15 全部合入 `dev` 后 HEAD `ca7f5c5` 在隔离干净 `CARGO_TARGET_DIR`（`F:/XINGTIAN_wt/targets/p16-main`）冷构建执行 `cargo test --workspace --all-targets --offline --quiet` 实测 **rc=0**，**75 个测试目标结果行（71 个非空套件）、2180 passed / 0 failed / 2 ignored**。GitHub Actions CI run `52885014722`（`ca7f5c5`）`status=completed, conclusion=success`（包含 `run_all.sh` 27 校验器与 98 项官方红绿门禁）。

## 3. 协作与性能的具体病灶（按严重度排序）

### B1（严重，性能与并发正确性）全局单 worker actor + 非 `Send` 会话导致全局串行与跨会话队头阻塞
- 原因链：`HttpFetcher.cookies` 用 `RefCell` 且 `PageFetcher` trait 无 `Send` 约束 → `BrowserSession: !Send` → P15 `HeadlessPool` 只能把 `PoolState` 整体放进一个专属 worker 线程（`mpsc` channel + `worker_loop`），外部 `HeadlessPool: Clone` 只是向这一个线程发消息并阻塞等待回复。每次 `execute` 还要新建一对一次性 channel 并跨线程唤醒。
- 真实后果（不仅是理论推断）：`op_wait` 在 worker 内 `thread::sleep` 循环最长 10 秒，`navigate` 在 worker 内阻塞做同步 TCP/DNS 请求（连接超时上限 3 秒）；这期间**所有其他会话的所有操作（哪怕只是读 `session_list`/`session_info`）以及 `capabilities` 全部排在它后面**。`aiweb-browserd` 虽然按连接起线程（上限 64），但到池里又全部坍缩回单线程。
- **基线实测**（`evidence/p16_bench_before.json`，`examples/p16_bench.rs` 原代码在未改池代码的 `c0c4ec6` 树上运行）：
  - 同一批 32 次回环导航+抽取：单线程顺序耗时 `181.8 ms`，4 会话×4 线程并发墙钟耗时 **`245.5 ms`**（“并发加速比” **`0.7x`** —— 并发反而比串行慢 30%，纯粹是多付排队与跨线程消息成本）。
  - A 会话正在访问服务端人为延迟 600ms 的 `/slow` 页面时，B 会话去访问即时返回的 `/page/fast`：B 的导航耗时 **`526.1 ms`**，B 完成时 **`slow_still_running_when_fast_nav_done = false`**（A 早已完成、B 是在 A 结束的那一刻才被放行，完全队头阻塞）。
  - A 会话执行 `wait(time_ms=1200)` 时，B 会话一次只读的 `session_info` 耗时 **`1140.6 ms`**，B 完成时 `wait` 也已结束（`wait_still_running_when_fast_ops_done = false`）。
  - 轻量 `session_info` 1000 次耗时 **`47065 µs`**（约 **47.1 µs/次**，主要花在无意义的跨线程消息往返上）。

### B2（严重，分层耦合）`mcp_protocol ↔ mcp_tools` 双向模块环
协议状态机模块（本应只依赖协议端口 trait）为了取工具列表 schema、资源列表、提示模板、协议版本默认值，反向硬编码导入具体工具目录模块 `mcp_tools`；而 `mcp_tools` 的 `PoolMcpExecutor` 又实现 `mcp_protocol::McpExecutor` 形成回边。这导致协议核心无法独立测试/复用，新增工具目录与协议演进互相牵扯（散弹式修改）。

### B3（高，架构口径不实）声明了端口与安全模型，但运行链路绕开它们
- `ports.rs` 9 个端口 0 生产消费方；P2/P3 建的 `ssrf_guard`/`network_broker`/`origin_isolation`/`resource_limits`/`sandbox_admission`/`effect_journal` 等安全模型没有在真实 `HttpFetcher`/`BrowserSession`/`HeadlessPool` 上接线（文档早已诚实声明它们只是受控进程内模拟，但结构上是两套平行世界）。
- 需要公正指出：**真实网络边界并没有因为没接这些模拟模块而失效**——`HttpFetcher` 自己在 socket 前执行了真实且经过测试的 `EgressPolicy::LoopbackOnly` 回环限制（DNS 解析后 `is_loopback` 复核、公网拒绝）、`https` socket 前拒绝与 `file://` UNC/编码绕过防护。问题是“声明的端口/安全架构”和“真正跑的安全边界”不一致，维护者容易误以为改了 `network_broker` 就能约束真实浏览流量。

### B4（中，会话模型与可组合性）
- `make_browser_session` 每个标签 `BrowserSession` 新建一个 `HttpFetcher`（内含独立 Cookie 罐），且 `space_id` 硬编码 `"aiweb-headless"`：
  - 好的一面：不同会话之间 Cookie 天然隔离，无跨会话串 Cookie 风险（P15 测试亦依赖会话隔离语义）；
  - 不符合 Chrome 语义的一面：**同一个无头会话（`session_id`）内新开 `tab_new` 标签不共享 Cookie/登录态**，每个标签像独立隐身窗口。P16 不顺手改变 Cookie 作用域语义以免破坏既有行为与安全假设，但把它作为已识别的架构债明确记录。
- `HeadlessPool` 内每个进程各有一份内存池：`aiweb-browserd`（REST/WebDriver）、`aiweb-mcp`（stdio 或 `--http`）同时运行时各自维护自己的会话池——**用 MCP 创建的会话不会出现在 REST `aiweb-browserd` 里**。它们是独立的本地服务进程，不是共享状态协同的 app 集群（适合各自独立或选一个作为统一入口的场景）。

### B5（中，本地传输层吞吐瓶颈与分帧缺陷）
- 基线 `aiweb-browserd` 每个 TCP 连接处理完 1 个请求即关闭并销毁线程（且 `HttpResponse::json` 硬编码 `Connection: close`），每请求付出一次 TCP 握手 + 线程创建/退出成本。
- `headless_http::read_http_request` 用 `stream.read` 一次最多读 8192 字节到局部 `Vec` 解析头部，若客户端在同一包里连发两个请求（HTTP pipelining）或 POST 紧跟下一请求，超出 `Content-Length` 的字节已经读进局部缓冲却在函数返回时**直接丢弃**——即使强行加外层 keep-alive 循环也会把下一请求吃掉。`mcp_protocol::read_mcp_http_request` 同病。
- **基线实测**：客户端尝试用 `Connection: keep-alive` 复用连接连续发 100 个 `GET /api/v1/sessions`（按 Content-Length 精确读响应）：实际共消耗 **50 条 TCP 连接**，出现 **50 次失败/重连**（每次连接的第 2 个请求都撞上服务端已关闭），耗时 `40.7 ms`；强制 `Connection: close` 每次新连 100 次耗时 `130.9 ms`。

### B6（中，模块膨胀与测试结构反模式）
- 2791 行 `headless_pool.rs` 单文件塞下错误类型、capabilities 文档、actor 传输、会话/标签状态机、28 个操作处理器、批量编排与约 450 行独立 CSS 选择器引擎——违反原子化单一职责，改任一能力都要触碰这个 11 万字节的大文件。
- 81 处 `#[path]` 让测试编译 15 份 `ui.rs`/`api.rs`，单测计数被重复放大，且测试直接绑死源码相对路径而不是包公开 API。
- 过时文档/注释造成口径漂移：`aiweb-console` 的 `main.rs` 头注释仍写 `This is NOT a browser engine ...`（对 P5 夹具 bin 成立，但该包现在的 library target 已经是真内核无头引擎宿主）；历史 README 段落写 `aiweb-console` 无 lib target（`--lib` rc=101），自 P15 增加 `src/lib.rs` 起已过时（P15 WBS 退出证据里已经写 `cargo test -p aiweb-console --lib ...`）。

### B7（做得正确、P16 明确保留的机制）
- 导航失败不破坏当前页、`generation`/`last_snapshot_generation` 防陈旧 `@N` 快照引用、handoff `epoch` fencing 与“人接管时 AI 写拒绝 409、只读观察放行”；
- `McpExecutor` 与 `PoolCaller` 解耦使协议层可用 Mock 单测；`PoolError` 一处定义错误码/http_status/retryable/hint，三处协议映射共用；
- 工具诚实边界：`browser_evaluate`/`fill`/`type` 不在 28 个工具目录内且被调用时返回带原因与替代建议的 `isError: true`；WebDriver `execute/*`、`value`/`clear`、`xpath` 等明确拒绝而不伪造成功。

## 4. P16 目标架构与重构设计

### 4.1 为什么选“进程内静态 trait 插件 + 按会话并发 + 本地多协议薄适配”，而非动态插件或微服务化

- **约束**：零第三方 crate、不改 `Cargo.toml`/`Cargo.lock`、纯 `std`。Rust 无稳定跨动态库 trait ABI（`dyn Trait` 跨 `.dll` 边界在 Rust 编译器版本/布局不同下有 UB 风险），自研 C ABI 动态加载既危险又偏离浏览器核心目标。跨机器微服务化更会把 DOM/布局拆成高延迟 RPC。
- **正确粒度**（对标主流引擎 Blink/WebKit 组件化的核心思想）：
  1. **原子能力在 crate 内部以 trait + 注册表插件化**：组件端口用 `crates/aiweb-core/src/plugin.rs` 的 `PluginRegistry<T>` 做确定性注册、重复 ID 原子拒绝、能力索引；池操作以 `PoolOperationPlugin` trait 插件在 `headless_pool/registry.rs` 注册并按 `op` 名称分发（固定顺序覆盖 28 个 `CANONICAL_OPS`，未知 op 仍返回原样 501 `unsupported_operation`）。
  2. **协议核心只依赖端口与叶子目录，不反向依赖实现**：把 MCP 纯静态目录数据（工具 JSON Schema、资源与模板定义、提示定义、协议版本常量）下沉到叶子模块 `mcp_catalog.rs`；依赖方向变为 `mcp_tools → mcp_protocol`、`mcp_tools → mcp_catalog`、`mcp_protocol → mcp_catalog` 的 DAG，并通过 `pub use` 保持 `mcp_tools::tool_definitions` 等既有公开导入路径不变。
  3. **应用进程保持独立可组合**：`aiweb-browserd` 与 `aiweb-mcp` 仍是独立本地进程二进制，通过回环 HTTP/stdio 对外提供服务；进程内共享统一的 `HeadlessPool` 抽象与错误模型，不伪装跨进程共享会话。

### 4.2 并发核心改造（P16-01）

- `HttpFetcher` Cookie 罐 `RefCell` → `std::sync::Mutex`（全部 `.lock().unwrap_or_else(|e| e.into_inner())` 恢复锁中毒），`PageFetcher: Send` 使 `HttpFetcher: Send + Sync`、`BrowserSession: Send`（不改 `browser.rs` 一行代码，避开全部 5 处门禁钉住片段）。
- `HeadlessPool` 从“单 worker + mpsc 串行队列”改为 **`Arc<PoolInner>` 共享句柄 + 短暂持有的目录 `Mutex<Directory>` + 每会话独立的 `Mutex<SessionEntry>`**，操作直接由调用方线程执行：
  - **零常驻 worker 线程**：空闲会话不占线程；并发度天然由调用方（HTTP 连接线程数，上限 64）与 `MAX_SESSIONS=64` 限界，不需要额外维护一批空转后台线程。
  - **无跨线程 channel 往返**：消除每次命令分配 reply channel 与跨线程唤醒，操作开销直接落在必要的会话锁上。
  - **铁律锁纪律**：目录锁只在查/插/删 map 和分配单调计数器时短暂持有，绝不在持目录锁时做网络 IO、睡眠、布局或获取会话锁；任意时刻一个线程最多持有一个会话锁（跨会话 `batch` 按步获取/释放会话锁，绝不嵌套持锁调用 `self.execute` 导致非可重入 `Mutex` 自死锁）。
  - **生命周期与竞态原子性**：显式 `session_id` 重复仍返回 `session_already_exists` 409；`MAX_SESSIONS` 上限检查与插入在目录锁内原子完成（或先预占名额再释放目录锁做初始导航、失败时清理），防止 100 个并发 `session_create` 冲过 64 上限；`session_close` 仅从目录摘除 `Arc<SessionSlot>`，在途持有者安全跑完；全局 `tab_id` 单调唯一、`session_list` 按 `created_order` 稳定排序。
  - **panic 包容与锁中毒恢复**：每次 `execute` 外层 `catch_unwind(AssertUnwindSafe(...))` 兜底为 `internal_engine_panic`(500)，所有锁统一中毒恢复，单命令内部异常不会永久锁死池或某个会话。
  - **拆分 `headless_pool.rs`**：拆成 `headless_pool/` 下职责单一的子模块（错误、常量/capabilities、CSS 选择器引擎、会话状态、导航/观察/元素/批量操作、插件注册表），根文件只做模块声明与 `pub use` 外观，对外导入路径与 `headless_pool::tests::*` 测试路径不变。

### 4.3 本地 HTTP/1.1 长连接与精确分帧（P16-02）

- 把请求解析重构为基于 `BufRead::fill_buf`/`consume` 的精确消费（共享同一个解析与防走私函数体，杜绝两份规则漂移）：只消费头部字节与 `Content-Length` 字节，管線中下一请求的字节完整留在 `BufReader` 内。保留单/多 `Content-Length` 检查、`TE+CL` 拒绝、非 `identity` `TE` 拒绝、64 KiB 头部上限、8 KiB 请求行上限、8 MiB body 上限、CRLF/裸 CR 防护等全部既有守卫。
- `aiweb-browserd`：
  - HTTP/1.1 默认 keep-alive（请求头 `Connection` 含 `close` token 则关闭）；HTTP/1.0 仅在显式 `Connection: keep-alive` 时复用；
  - 有界空闲读取超时与单连接最大请求数上限（防无限长占连接）；帧解析错误（含 `TE+CL` 等走私嫌疑）响应后**必须关闭连接**，绝不在错位字节流上继续解析下一请求；
  - 复用 `HttpResponse` 连接头更新方法（大小写不敏感地就地替换 `Connection` 值而非追加重复头），`HttpResponse::json` 纯函数默认值保持原样以兼容既有单元断言。
- `aiweb-mcp --http`：采用**客户端显式 `Connection: keep-alive` 才启用长连接**的策略（未显式请求时默认返回 `Connection: close` 并在响应后关闭），原因是 P15 既有客户端 `raw_http_exchange` 不发 `Connection` 头且靠 `read_to_string` 等 EOF 读取响应；显式选择加入既保护旧客户端零回归，又允许现代 MCP 客户端单连接连续握手、发通知（202 空 body 带 `Content-Length: 0`）、调工具并正确复用会话上下文。

### 4.4 Library 统一与测试去重（P16-03）及保留项说明

- `apps/aiweb-console/src/lib.rs` 导出 `api/contract/http/scenarios/session/trace/transcript/ui` 8 个模块；15 个集成测试文件中的 69 处 `#[path]` 全部替换为 `use aiweb_console::...`（每文件测试函数名集合前后逐一相等，不丢一条测试）。
- **有意保留 `main.rs` 的 `mod` 树**：官方红绿门禁 #55/#59/#60 钉死 `cargo test -p aiweb-console --bin aiweb-console -- --exact ui::tests::red_...`（模块路径必须是 bin 根下的 `ui::tests`）。因此 `ui` 等模块的 `#[cfg(test)]` 单测在 `--lib` 和 `--bin` 各跑一次（从基线的 `--lib` 无 + `--bin` 1 次 + 15 个集成目标中若干次，收敛为恰好 2 次），在证据与 README 中如实说明剩余 2 份副本的来源与消除条件（未来门禁迁移到集成测试路径后删除 bin 内 `mod` 树）。同理本轮**不全量重写** `aiweb-ego` 的 `browser_window.rs`/`toon_chrome.rs`/`main.rs` 巨型函数——它们被官方 98 项门禁的多个 `fixed` 片段精确钉住（此前 v0.14.0 发布说明也已记录 `render_toon_chrome` 千行大拆属发布前高风险有意不做），强行移动会破坏门禁锚点与审核可回溯性。

## 5. 重构后实测结果（主会话独立复跑回填）

- **代码 HEAD 与隔离环境**：最终测试代码 HEAD `ea1c4133c470daa4c9fa07fa23106d248e77d76d`；主会话在最终 HEAD 上使用独立 `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-final-verify` 实测（不采信子代理自报数字）。
- **格式与静态检查**：`cargo fmt --all -- --check` rc=0；`cargo clippy --workspace --all-targets --offline -- -D warnings` rc=0（0 告警）；`preflight_mutations` 98 项预检错误数 = **0**（42 个门禁目标文件的 `fixed` 片段全部保持 `count == 1`）。
- **全工作区测试与去重口径**：
  - 基线（P15 合并后 `ca7f5c5`，冷隔离 target）：`75` 个测试目标结果行（`71` 个非空套件）、**`2180 passed / 0 failed / 2 ignored`**。
  - P16 最终（同一命令 `cargo test --workspace --all-targets`）：**`80` 个测试目标结果行（`76` 个非空套件）、`1566 passed / 0 failed / 2 ignored`**，cargo 退出码 `rc=0`。
  - 差值精确对账（按包拆分实测闭合）：`-614` = `aiweb-core` **+10**（`plugin.rs` 5 个新单测 + `p16_plugin_tests.rs` 5 个集成测试，core 由 564 → 574）+ `aiweb-console` **−624**（976 → 352；公式 = `−647`（P16-03 去除 69 处 `#[path]` 消除 723 次重复模块单测副本并净增 76 次 lib 单测）`+ 1`（新增 `poisoned_session_and_directory_mutexes_recover` 池单测）`+ 7`（`p16_http_keepalive_tests.rs`）`+ 11`（`p16_parallel_pool_tests.rs`）`+ 4`（`p16_docs_contract_tests.rs`））+ 完全未改动的 `aiweb-ego`/`aiweb-headed`/`aiwebctl` **0**（合计 640 不变，564+976+640=2180 精确闭合）。主会话核对基线 69 个集成测试文件的顶层 `#[test]` 函数名集合前后**逐一相等、0 丢失**（另新增 4 个 P16 集成测试文件共 27 个测试函数），`src/` 内单测函数名集合同样 **0 丢失**；保留的 `main.rs` `mod` 树仅为门禁 #55/#59/#60 的 `--bin` 精确路径而保留（相关单测只在 `--lib` 与 `--bin` 各跑一次，不再在十余个集成目标里重复跑十余次）。
  - `bash tests/scripts/run_all.sh` 完整复跑（内部含 fmt/test/clippy 与 27 个离线校验器）实测 `rc=0`；27 个离线校验器 `27/27 rc=0`，`validate_sec_catalog_v19/v110/v111.py --require-guards` `3/3 rc=0`（仍为夹具覆盖映射，非安全验收）。
- **官方 98 项红绿门禁（全新端到端实跑，非沿用旧矩阵）**：`python3 tests/scripts/run_red_green_gate.py` 在隔离 worktree 全新运行，结果 **`98/98` `passed=true`（`all_passed=true`）**，每条红阶段均为真实断言失败 `rc=101` / `red_classification="test_failed"`，绿基线与恢复绿 `rc=0`（`ok`），脚本运行退出码 `rc=0`，结果写入 `tests/results/red_green_matrix.json`。P15/P16 新增守卫另在各子分支做过局部变异证伪（红 `rc=101 test_failed` → 恢复绿 `rc=0`），明细见 `evidence/execution_2026-12-31_p16_parallel_core.md`、`evidence/execution_2026-12-31_p16_http_keepalive.md` 及各工作包证据文档。
- **治理红线实测复核**：`python3 tests/scripts/release_gate.py` 实测 **`rc=4 (BLOCKED)`**；`tests/results/test_registry.json` 56 项仍 `未执行`；`tests/results/verified_execution.json` 仍不存在；SEC v1.0..v1.10 历史文件字节未改，SEC v1.11 与 `run_all.sh`/`run_all.ps1` 的 27 条校验器执行行未改；所有 ADR/DEC 仍为 `DRAFT_PENDING_SIGNATURE` 空白签名；`LICENSE` 与 `Cargo.toml` 未改，`Cargo.lock` 仍 5 包 0 `source`。G-P15-1..4 与 G-P16-1..4 全部 `achieved=false, evidence_file=null`。

### 5.1 同一基准程序前后对比（`examples/p16_bench.rs` 代码不变）

| 指标 | 重构前（`p16_bench_before.json`） | 重构后（`p16_bench_after.json`） | 变化与含义 |
| --- | ---: | ---: | --- |
| 32 次回环导航+抽取：单线程顺序耗时 (ms) | 181.8 | 133.5 | 校准项：同机单次顺序工作量 |
| 32 次：4 会话×4 线程并发墙钟耗时 (ms) | 245.5 | 40.3 | 全局单 actor 消除跨会话排队 |
| 相对顺序执行的并行加速比 | 0.70x | 3.30x | 重构前并发比串行更慢（0.7x） |
| 慢会话 600ms 抓取期间，快会话导航耗时 (ms) | 526.1 | 3.9 | 跨会话慢网络不再阻塞快会话 |
| 慢请求尚未完成时快会话已完成导航 | false | true | 真正并行调度证据 |
| 1200ms `wait` 期间，另一会话只读 `session_info` 延迟 (ms) | 1140.6 | 0.1 | 消除 `wait` 全局队头阻塞 |
| 1200ms `wait` 期间，另一会话 `snapshot` 延迟 (ms) | 2.4 | 1.2 | 重构前排在 `wait` 结束之后才执行 |
| `wait` 未完成时上述快操作已完成 | false | true | 会话级锁隔离的直接证明 |
| 1000 次轻量 `session_info` 总耗时 (µs) | 47065 | 7306 | 去掉每次命令 mpsc 通道分配与跨线程唤醒 |
| HTTP `Connection: close` 100 请求耗时 (ms) / 失败数 | 130.9 / 0 | 41.4 / 0 | 显式短连接路径仍可用 |
| HTTP keep-alive 100 请求墙钟耗时 (ms) | 40.7 | 4.9 | 含客户端重连成本 vs 持久复用 |
| HTTP keep-alive 100 请求实际使用的 TCP 连接数 / 失败次数 | 50 / 50 | 1 / 0 | 重构前每次复用第 2 个请求必失败重连；重构后单连接复用成功 |

> 基准只证明本机回环、纯 std 子集负载下的本地调度与传输改善，不构成与 Chromium/Chrome 的对比结论，也不代表公网网页性能。

### 5.2 模块解环与结构指标

生产模块 Tarjan SCC 复检通过：① `aiweb-console` lib 顶层模块图与精确到子模块的细粒度 `use`/`crate::` 生产依赖图（33 个节点、89 条边，脚本剥离 `#[cfg(test)]` 模块与注释后计算）**SCC>1 均为 0**；`mcp_catalog` → `headless_json`/`headless_pool`，`mcp_protocol` → `headless_http`/`headless_json`/`headless_pool`/`mcp_catalog`（不再引用 `mcp_tools`），`mcp_tools` → `mcp_catalog`/`mcp_protocol` 等下层模块（DAG 方向清晰）。② `headless_pool` 内部子模块同样无环：`session -> value_util`、`util -> session`、`value_util -> error/headless_json`；`registry -> pool` 单向，`pool` 不再 import `registry`；`ops_*` 只依赖 `pool`/`session`/`util`/`value_util`/`error`/`caps`/`selector` 等下层模块。③ `aiweb-core` 模块由 45 增至 **46**（新增纯 `std` 叶子 `plugin.rs`，无反向依赖），模块 `use` 图仍无 SCC 环；其既有审计遗留项（`ports.rs` 9 trait 生产 0 消费方、`{browser, http_client}` 入口沿 `use` 边只达 9/45 原模块等）本轮未接线，如实保留在 §6 未竟事项中。

- `headless_pool.rs` 由基线 **2791** 行收敛为 **52** 行外观/根模块（拆分到 `apps/aiweb-console/src/headless_pool/` 下 13 个生产子模块文件加 1 个仅 `cfg(test)` 引入的 `tests.rs`；含根模块生产代码合计 3221 行、连同测试子模块共 3348 行）。子模块内部亦做解环：纯 JSON/字符串/时钟函数下沉叶子 `value_util.rs`（`session -> value_util`、`util -> session`），`PoolOpDescriptor`/`PoolOperationPlugin` 与 `HeadlessPool` 同置 `pool.rs`（`registry.rs` 做 `pub use` 保留公开路径并作为组合根构造默认插件，`pool` 不依赖 `registry`）。
- MCP 层拆出静态目录模块 `apps/aiweb-console/src/mcp_catalog.rs`（738 行），`mcp_tools.rs` 收敛至 528 行，`mcp_protocol.rs` 不再在非测试代码引用 `mcp_tools`（公开路径由 `pub use` 保留）。
- `aiweb-console` 集成测试中的 `#[path = "../src/..."]` 由基线 **69 处 / 15 个文件**降为 **0 处**；`main.rs` 保留 `mod` 树仅供门禁 #55/#59/#60 的 `--bin` 测试目标使用。

## 6. 重构后仍需如实承认的未竟事项（不做过度承诺）

- **仍非第三方动态插件平台**：`plugin.rs` 与池 `PoolOperationPlugin` 是编译期静态链接的 Rust trait 注册表；外部第三方不能以 `.dll` 形式热插拔扩展浏览器内核。
- **仍非微服务 app 集群**：`aiweb-browserd` 与 `aiweb-mcp` 各自内嵌独立进程内会话池；跨进程共享同一个会话需要指定同一服务端入口（或通过外部客户端路由），P16 不引入外部状态存储（那会违反内存态/无第三方依赖边界并涉及持久审计治理）。
- **上游抓取仍是短连接 `Connection: close`**：`HttpFetcher` 保持简单可靠的纯 std 一次性 HTTP/1.1 读取（chunked/Content-Length/EOF 三模式已在门禁中钉死），P16 的 keep-alive 收益在本地服务端（客户端↔`aiweb-browserd` / `aiweb-mcp`）而不在上游抓取。对单页多子资源并发抓取引擎目前也是单文档顺序模型（P13 子集定位本就非完整浏览器子资源加载器）。
- **GUI 巨型模块未大拆**：`browser_window.rs`（3478 行）、`toon_chrome.rs`（2519 行，`render_toon_chrome` 1310 行）、`ui.rs`（2279 行）保持原结构（门禁钉住 + 发布稳定性考虑）；P16 只规整了无头与服务侧的模块结构与测试复用。GUI 侧后续若做大拆，必须先迁移门禁测试锚点（例如把对应单元测试移入独立集成测试 target 再改门禁 `"target"`），不能绕过门禁预检硬拆。
- **Cookie 作用域仍为每标签独立**：会话内多标签不共享 Cookie 的既有行为本轮保留并明示；若未来要改为每会话共享 `Arc<Mutex<...>>` Cookie 存储，需要同步更新 Cookie 隔离测试与威胁模型说明。
- **治理红线零放宽**：`LoopbackOnly`、无 HTTPS/TLS、无 JS、无 WebSocket、内存态重启丢失 `NOT durable audit evidence`、无 OS 沙箱、SEC 仅为夹具覆盖映射非安全验收、56 项 `未执行`、`release_gate` `rc=4`、ADR/DEC 不代签、`LICENSE` 与 `Cargo.toml` 许可差异留待所有者决策。
