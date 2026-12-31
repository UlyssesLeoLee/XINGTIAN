---
document_id: AIPWE-DESIGN-P20-ROUTE-001
title: 路线 B/C 多引擎与供应链 ADR 决策预研（P19-ROUTE-DOC）
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
language: zh-CN
baseline_commit: 938f3e2280e5d73442fbf47370fdb1826283435c
baseline_branch: wp-p19-route-doc
---

# 路线 B/C 多引擎与供应链 ADR 决策预研（P20 候选方向）

> **文档效力声明（最高优先级）**：本文状态为 `DRAFT_PENDING_SIGNATURE`，对应开发计划可选项 `P19-ROUTE-DOC`（`docs/plans/Post_P16_Development_Plan_v1.0.md`:253）。本文仅为未来路线 B（精选第三方 crate，如 rustls / JS 引擎）或路线 C（CDP/Chromium sidecar）的**待评审预研材料**，本身**不批准**任何路线切换，不表示任何 crate 将被引入，也不修改 DEC-02、DEC-03、DEC-04、DEC-10 或任何上游 ADR 的“未冻结”状态。所有“若委员会批准”“若进入 ADR 评审”的表述均指尚未发生的人类决策。

---

## 0. 定位、基线与不可逾越红线

### 0.1 与 Post-P16 计划及 P20 方向的关系

1. **主路线仍是路线 A**：依据 `docs/plans/Post_P16_Development_Plan_v1.0.md` §2 D-1（:84-90）、D-2（:92-94）与 §7.2（:255-263），P17–P19 主线是**纯 `std`、零第三方依赖子集深化**。D-2 明确建议把“纯 `std` 自研 TLS 1.3 密码栈或完整 JS 引擎”列为非目标并禁止列入工程计划；无 TLS 时 `https://` 在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝且绝不降级明文 HTTP；无 JS 时 `browser_evaluate` 与 WebDriver `/execute/*` 继续返回 unsupported。
2. **P19-ROUTE-DOC 的边界**：计划 §7.1（:253）只允许产出本文档这一份 ADR 决策预研文档（`DRAFT_PENDING_SIGNATURE`、签署栏空白），要求“纯文档，不写 `src/` 生产代码、不改任何 `Cargo.toml`/`Cargo.lock`”。本包同步不触碰 `apps/`、`crates/`、`LICENSE`、`docs/supply_chain/SBOM.json`、`MANIFEST.sha256`、SEC 目录与任何校验器脚本。
3. **与 P20-A / P20-B 的关系**（计划 §7.2 :257-263）：
   - **P20-A（原生真实引擎出关长路线）**：需人类委员会依据隔离 POC 结果签署冻结决议（可能选路线 B 引入 JS crate，或批准外部引擎适配层），并完成 LICENSE、SBOM、供应链与 ADR 前置审批；最终还须原子“门禁迁移 PR”与 18 项 P0 在原生 Linux 沙箱真实 `passed`，才可能使 `release_gate.py` 出现合规 `rc=0`。本文所述路线 B/C 工程项只服务于该候选方向的预研，不预支其排期与结论。
   - **P20-B（纯 `std` 子集产品化专精）**：不追 JS 与 AC-01，定位“高确定性、零脚本攻击面、可复现的内网/本地语义浏览与抽取引擎 + AI 对接面”。若路线 B/C 在 ADR 评审中被否决或补证不充分，P20-B 是现实的默认延续方向。

### 0.2 当前交付物硬事实（本文写作基线实测复核）

| 事实项 | 当前仓库实测值 | 证据位置（只读核对） |
|---|---|---|
| 分支与基线提交 | `wp-p19-route-doc`，HEAD `938f3e2280e5d73442fbf47370fdb1826283435c`（基于 dev `938f3e2`） | 本 worktree `git rev-parse HEAD` |
| 工作区成员与第三方依赖 | 5 个 workspace 包（`aiweb-core`、`aiwebctl`、`aiweb-console`、`aiweb-headed`、`aiweb-ego`），版本均 `0.1.0`；根 `[workspace]` 无第三方依赖声明 | `Cargo.toml`；`tests/scripts/validate_supply_chain.py`:25-31 |
| Cargo.lock 约束 | 恰好上述 5 个 `[[package]]`，0 个 `source =` 键；`validate_supply_chain.py` 当前 rc=0 | `tests/scripts/validate_supply_chain.py`:165-182 |
| SBOM 约束 | `docs/supply_chain/SBOM.json`（仓库根无 `SBOM.json`）schema `aiweb-sbom/v1`，`third_party_crates = []`，`components` 恰为 5 个工作区包 | `docs/supply_chain/SBOM.json`；`tests/scripts/validate_supply_chain.py`:185-214 |
| LICENSE 口径 | 根 `LICENSE` 含 `MIT License` 文本，根 `Cargo.toml` `[workspace.package].license = "MIT OR Apache-2.0"`；备忘录仍 `DRAFT_PENDING_OWNER_SIGNATURE` | `Cargo.toml`；`LICENSE`；`docs/supply_chain/LICENSE_DECISION_MEMO.md` |
| 能力诚实声明 | `capabilities_document()` 明确 `pure_std_rust=true`、`javascript_supported=false`、`https_tls_supported=false`、`websocket_supported=false`、`chromium_compatible=false` | `apps/aiweb-console/src/headless_pool/caps.rs`:15-28 |
| 发布门禁 | `python tests/scripts/release_gate.py` 实测 **rc=4（BLOCKED）**；`verified_execution.json`（位于 tests/results 下）不存在；56 项测试保持 `status="未执行"` | `tests/scripts/release_gate.py` |
| 离线校验器 | `tests/scripts/validate_*.py` 共 **27 个**，本文提交前逐个实跑全部 **rc=0** | 详见 `evidence/execution_2026-12-31_p19_route_doc.md` |
| 上游 ADR 草案 | `docs/adr/` 下恰有 **16 份** `ADR-*.md`（`ADR-DD-001`..`ADR-DD-010` 与 `ADR-RED-001`..`ADR-RED-006`），全部 `status: DRAFT_PENDING_SIGNATURE` | `docs/adr/` 目录与 frontmatter |

### 0.3 安全与回退红线（逐字引用）

`docs/assessment/platform-sandbox-assessment.md` 给出当前不可绕过的 fail-closed 准则：

- 该文档 :91 **fail-closed 总则原文**：“沙箱策略创建失败、namespace/cgroup/seccomp 任一不可用、Origin 隔离缺失、Policy Gate 不可用、capability 安全含义未知或凭证代理故障时，必须返回 `SANDBOX_FAILURE` 或拒绝任务，或降级到明确显示且已授权的受控能力；**不得**自动切换到更宽松配置或 Chromium backend 后报告成功。安全相关标志不允许由客户请求覆盖；`ALLOW_UNTRUSTED_WEB=false`、`REQUIRE_SANDBOX=true`、`ENFORCE_NETWORK_BROKER=true` 为默认安全基线。”
- 该文档 :44 补充约束原文：“部署入口在策略加载、签名 Capability、存储或审计失败时必须拒绝提供浏览器执行服务；不存在通过客户请求覆盖安全标志的通道。”
- 该文档 :41 明确 Windows x86_64“仅开发/功能验证与 CI”，**不得打开不可信网页**，不得作为可联网运行不可信页面的安全基线；Linux x86_64 是唯一沙箱生产安全验收目标（:40）。

因此：下文路线 C 中外部 Chromium **绝不是**路线 A 发生导航失败、TLS 拒绝、egress 拒绝或沙箱不可用时的“备用兜底引擎”；路线 B 引入 JS/TLS crate 也绝不意味着自动放宽 `LoopbackOnly`、TLS 证书校验或沙箱门槛。

---

## 1. 现有代码结构核查（设计约束的事实来源）

### 1.1 为什么现有 `PagePort` 无法桥接池的导航/点击/表单/截图

`crates/aiweb-core/src/ports.rs`:25-29 中 `PagePort` 的全部定义逐字为：

```rust
pub trait PagePort {
    type Snapshot;
    fn snapshot(&self, page: &PageId, version: &VersionVector) -> EngineResult<Self::Snapshot>;
    fn generation(&self, page: &PageId) -> EngineResult<Generation>;
}
```

结合 `crates/aiweb-core/src/ports.rs`:1-5 文件头自述（“Port contracts only; fixture adapter injectable; not a live OS/network boundary”），它有五个结构性缺口：

1. **方法面过窄**：只有 `snapshot` 与 `generation`，完全没有导航（navigate/back/forward/reload）、标签生命周期、点击/坐标命中、滚动/缩放/视口、表单写入/读取、截图、事件游标、控制权 handoff 等方法。
2. **接收者均为 `&self` 且返回 `EngineResult`**：导航和点击会改变页面、历史栈与代际状态；若复用 `PagePort` 就必须在实现内部引入 `Mutex`/`RefCell` 内部可变性，而现有池模型是调用线程持有 `&mut BrowserSession`（或 `&mut SessionEntry`）串行变更，直接包 `Mutex` 会造成双层锁与可重入死锁风险。
3. **标识与版本模型不一致**：`PagePort` 使用 `PageId`、`VersionVector`、`Generation`（`crates/aiweb-core/src/ports.rs`:7）；池层使用 `session_id`（`String`）、`tab_id`（`u64`）以及 `BrowserSession::generation() -> u64`（`crates/aiweb-core/src/browser.rs`:869）。二者之间没有现成转换适配器。
4. **关联类型 `Snapshot` 抽象不含池快照契约**：池 `snapshot` op 返回的是固定 JSON 字段集合（`generation`、`scope`、`url`、`title`、`control`、`owner`、`epoch`、`tab_id`、`session_id`、`text`、`text_truncated`、`refs`），见 `apps/aiweb-console/src/headless_pool/ops_observe.rs`:56-72。`PagePort::Snapshot` 是泛型占位，无法保证 REST/WebDriver/MCP 消费者依赖的字段形状。
5. **截图根本不在 `PagePort` 或 `BrowserSession` 内**：经核查 `crates/aiweb-core/src/browser.rs` 的公开方法清单，**`BrowserSession` 没有 `screenshot` 方法**。截图是在池层 `op_screenshot` 中先 `paint_to_bgra` 再经 `apps/aiweb-console/src/headless_png.rs` 的 `encode_bgra_png`/`base64_encode`/`sha256_hex_bytes` 合成（`apps/aiweb-console/src/headless_pool/ops_observe.rs`:76-189）。外部引擎接入后，截图必须由 `EngineSession` 适配器内部完成（CDP 用 `Page.captureScreenshot`，纯 std 实现内部继续走软件光栅），池插件只消费统一返回 DTO。

补充：`PagePort` 有 `WebEngineFactory`（`crates/aiweb-core/src/ports.rs`:32-35，仅 `create(&self, context: &ContextId)`）与 `SandboxExecutor`（:50-54，仅泛型 `execute`）等契约，同样不能替代池的 31 个操作面。注意 `ports.rs` 位于 `aiweb-core`，而 `JsonValue` 与 `PoolError` 位于 `aiweb-console`（`apps/aiweb-console/src/headless_json.rs`、`apps/aiweb-console/src/headless_pool/error.rs`）；`aiweb-core` **不能反向依赖 `aiweb-console`**。

### 1.2 `BrowserSession` 公开能力概览（按类别核对精确位置）

`BrowserSession` 结构体定义于 `crates/aiweb-core/src/browser.rs`:72-100，直接持有 `doc: HtmlDocument`、`layout: LayoutResult`、`handoff: HandoffSession`、`refs: Vec<SnapshotRefEntry>`、`generation: u64`、`live_values: HashMap<NodeId, String>` 等私有字段，对外公开方法如下：

| 类别 | `BrowserSession` 公开方法（均在 `crates/aiweb-core/src/browser.rs`，表单方法另注文件） |
|---|---|
| 构造与加载 | `new`（:283）、`with_fetcher`（:290）、`load_generated_html`（:622）、`navigate_generated_html`（:643） |
| 导航与历史 | `navigate`（:384）、`go_back`（:397）→ `Result<bool, String>`、`go_forward`（:409）→ `Result<bool, String>`、`reload`（:421）、`can_go_back`（:448）、`can_go_forward`（:453）、`back_count`（:881）、`forward_count`（:885） |
| 视口/缩放/滚动 | `set_viewport_size`（:426）、`set_viewport_width`（:682）、`zoom`（:458）、`set_zoom`（:467）、`zoom_in`（:476）、`zoom_out`（:487）、`reset_zoom`（:499）、`scroll_to_y`（:564）、`scroll_by`（:686）、`scroll_y`（:692） |
| 命中/点击/查找 | `link_at`（:507）、`activate_at`（:696）→ `Result<bool, String>`、`find_in_page`（:523）→ `Vec<FindMatch>`、`activate_ref`（:787） |
| 快照与引用 | `take_snapshot`（:709）、`resolve_ref`（:773）、`agent_snapshot`（:811） |
| Agent epoch 操作 | `agent_navigate`（:797）、`agent_activate_ref`（:804） |
| Handoff 与控制权 | `hand_off`（:818）、`user_takeover`（:825）、`user_release`（:831）、`epoch`（:837）、`owner_is_user`（:841）、`control_label`（:845） |
| 只读状态/DOM/布局 | `current_url`（:853）、`url`（:857）、`title`（:861）、`status`（:865）、`generation`（:869）、`layout`（:873）、`doc`（:877）、`link_count`（:889）、`interactive_count`（:897）、`status_line`（:901） |
| 表单 live value（`crates/aiweb-core/src/browser/form_value.rs`） | `form_fill`（:232）、`form_type`（:241）、`agent_fill`（:252）、`agent_type`（:265）、`input_value`（:278）、`display_form_value`（:285）、`is_password_input`（:295）；`MAX_FORM_VALUE_BYTES=65536` |

### 1.3 池层耦合点：多引擎改造的真正工作量

1. **`TabEntry` 直接持有具体 `BrowserSession`**：`apps/aiweb-console/src/headless_pool/session.rs`:9-15 中 `TabEntry` 字段为 `tab_id: u64`、`session: BrowserSession`（字段名就叫 `session`，类型是具体 `BrowserSession`）、`viewport_width: f32`、`viewport_height: f32`、`label: String`。此外 `SessionEntry`（`session.rs`:26-36）持有 `tabs: Vec<TabEntry>`、`active_tab: usize`、`events: VecDeque<EventRecord>`、`next_event_seq: u64`、`transport: HttpFetcher`（`session.rs`:35，会话级 Cookie 罐与连接池上下文）。
2. **池辅助函数直接穿透 `BrowserSession` 私有内部模型**：`tab_summary_json`（`session.rs`:61-102）直接读取 `s.doc()`/`s.layout()`/`s.epoch()` 等约 20 个字段；`push_session_event`（`session.rs`:38-59）直接读 `t.session.current_url()`；`op_wait`（`apps/aiweb-console/src/headless_pool/ops_nav.rs`:119）直接调用 `s.doc().text_content(s.doc().body())`；`op_find_elements`/`op_element_info`/`op_extract`/`links_impl`（`apps/aiweb-console/src/headless_pool/ops_observe.rs`:191-317,365-517,567）直接对 `session.doc()` 调 `selector_query`、`tag_name`、`text_content`、`attr`、`links()`、`to_outline_text()`，对 `session.layout()` 调 `paint_to_bgra` 或查 `find_node_rect`。
   - **推论**：仅把 `session: BrowserSession` 改成 `Box<dyn EngineSession>` 远远不够；必须把上述直接 DOM/layout 查询全部收拢进 `EngineSession` 的语义方法（或返回适配器无关的 DTO），否则外部 CDP 引擎没有 `HtmlDocument` 可供池插件调用 `selector_query`。
3. **静态插件注册表机制**：`PoolOperationPlugin`（`apps/aiweb-console/src/headless_pool/pool.rs`:47-50）要求 `Send + Sync`，接口为 `descriptor() -> PoolOpDescriptor` 与 `execute(&self, pool: &HeadlessPool, args: &JsonValue) -> Result<JsonValue, PoolError>`。`PoolInner`（`pool.rs`:58-63）保存 `ops: Vec<Arc<dyn PoolOperationPlugin>>` 与 `op_index: HashMap<&'static str, usize>`。`apps/aiweb-console/src/headless_pool/registry.rs`:15-28 的 `BuiltinPoolOp` 把 `fn` 指针包成 trait 对象，`BUILTIN_PLUGIN_SPECS`（`registry.rs`:133-351）按序登记 31 项，`default_operation_plugins` 断言 `BUILTIN_PLUGIN_SPECS.len() == CANONICAL_OPS.len()`（`registry.rs`:354-358）。不引入任何动态库加载或 ABI。
4. **锁纪律与 panic 遏制**（`apps/aiweb-console/src/headless_pool/pool.rs`:3-16,95-106）：
   - 目录锁只保护 `HashMap<String, Arc<SessionSlot>>` 和单调计数器，绝不跨网络 IO/睡眠/插件调用持有；
   - 会话操作在各自 `SessionSlot`（`session.rs`:157-170，内部为 `Mutex<SessionEntry>`）上串行化，不同会话在调用线程上真并行；**无 worker 线程跳转、无每调用 mpsc 通道**；
   - 任何时刻不持有两个会话锁；`batch` 不持外层会话锁，逐步调用 `HeadlessPool::execute`（`apps/aiweb-console/src/headless_pool/ops_batch.rs`:63-109）；
   - 锁中毒统一 `unwrap_or_else(|e| e.into_inner())` 恢复；顶层 `execute` 用 `catch_unwind` 捕获 panic 并返回 `internal_engine_panic`（HTTP 500，`pool.rs`:95-105）；
   - 未知 op 返回 `unsupported_operation`（HTTP 501，`pool.rs`:121-126）。
5. **现有错误码与 handoff epoch fencing**：
   - `PoolError`（`apps/aiweb-console/src/headless_pool/error.rs`:5-95）含 `code`、`message`、`retryable`、`http_status`、`hint`；`default_http_status`（`error.rs`:106-121）映射 `invalid_argument`/`invalid_selector` 400、`not_implemented`/`unsupported_operation` 501、`https_unsupported` 400、`egress_blocked`/`origin_forbidden` 403、`*_not_found`/`no_such_element` 404、`stale_snapshot`/`stale_element_reference`/`control_owner_conflict` 409、`capacity_exceeded` 429、`worker_unavailable` 503、`timeout` 504。`from_engine_message`（`error.rs`:46-85）把内核字符串错误映射到上述码。
   - `HandoffSession::agent_step`（`crates/aiweb-core/src/handoff.rs`:214-224）按固定顺序检查 `finished`→`InvalidTransition`、`epoch != self.epoch`→`StaleLease`、`owner != Agent`→`Unauthorized`；`handoff_to_user`/`user_takeover`/`user_release` 成功时均将 `epoch` 加 1（`handoff.rs`:234-290）。池写操作先经 `ensure_agent_owner`（`apps/aiweb-console/src/headless_pool/util.rs`:128）检查用户持权，表单操作还接受可选 `epoch` 参数并调用 `agent_fill`/`agent_type`（`apps/aiweb-console/src/headless_pool/ops_form.rs`:195-231）。

---

## 2. 多引擎会话 `EngineSession` 设计（覆盖 31 个 op）

### 2.1 模块归属与类型边界（仅为拟议设计，未创建任何文件）

- **放置位置建议**：`EngineSession` trait 放在 `aiweb-console` 的 `headless_pool` 适配层内（拟议新模块名 `engine_session`），而不是塞进 `aiweb-core` 的 `ports.rs`——因为它需要消费 `PoolError` 与控制台侧 DTO；若未来希望 `aiweb-core` 持有 port，则 trait 签名必须只用 `aiweb-core` 自定义 DTO 与 `EngineError`，由 `aiweb-console` 做 JSON↔DTO 映射。下文伪签名统一用 `Result<T, PoolError>` 表达错误语义，用简短 DTO 名表达参数结构，避免在 trait 方法里直接散落 `JsonValue` 键名解析。
- **粒度选择**：`TabEntry.session` 改为 `Box<dyn EngineSession>`（每个浏览器标签持有一个引擎页面实例），trait 方法默认使用 `&mut self`（与当前池持会话锁调用 `BrowserSession` 的可变方法完全一致），从而保持 `Send` 边界（`Box<dyn EngineSession + Send>`；CDP 适配器内部如需跨线程共享连接状态用 `Arc<Mutex<...>>`，不跨线程共享可变 DOM）。
- **引擎选择绑定时机**：`session_create`（以及 `tab_new`）在创建 `TabEntry` 时根据显式会话配置参数 `engine_kind`（缺省恒为 `"owned_std"`）一次性实例化 `OwnedStdEngine` 或 `ExternalCdpEngine` 适配器。引擎类型写入 `SessionEntry` 元数据并在 `session_info`/`capabilities` 如实回报；**运行期不可变、不可热切换**。若 `P19-03`（计划 :250，31→33 可选 op）将来获批，本映射表需按唯一所有者规则同步扩充 `CANONICAL_OPS`，本文以当前 31 个为准。

### 2.2 `EngineSession` trait 伪签名骨架（纯 `std` 表达）

以下仅为接口提案（非可编译代码；DTO 均为拟议结构体）：

```rust
pub trait EngineSession: Send {
    // 元数据与控制（对应 capabilities / session_* / tab_* / handoff / events 适配面）
    fn engine_kind(&self) -> EngineKind; // OwnedStd | ExternalCdp
    fn page_status(&self) -> Result<PageStatusDto, PoolError>; // url,title,status,gen,zoom,scroll,content_h,back/fwd,counts,epoch,owner,vw,vh
    fn open_tab_page(&mut self, spec: TabSpec) -> Result<(), PoolError>; // 池 tab_new 委托，生命周期归属见 §2.5
    fn close_tab_page(&mut self, replacement_url: Option<&str>) -> Result<(), PoolError>;
    fn activate_page(&mut self) -> Result<(), PoolError>;
    fn handoff(&mut self, req: HandoffReq) -> Result<HandoffDto, PoolError>;

    // 导航与历史
    fn navigate(&mut self, url: &str) -> Result<(), PoolError>;
    fn go_back(&mut self) -> Result<bool, PoolError>;
    fn go_forward(&mut self) -> Result<bool, PoolError>;
    fn reload(&mut self) -> Result<(), PoolError>;

    // 观察、快照与截图
    fn snapshot(&mut self, scope: &str, max_chars: usize) -> Result<SnapshotDto, PoolError>;
    fn screenshot(&mut self, req: ScreenshotReq) -> Result<ScreenshotDto, PoolError>;
    fn element_info(&self, locator: &Locator) -> Result<ElementInfoDto, PoolError>;
    fn find_elements(&self, selector: &str, limit: usize) -> Result<ElementsDto, PoolError>;
    fn links(&self, filter: Option<&str>, limit: usize) -> Result<LinksDto, PoolError>;
    fn find_text(&self, query: &str) -> Result<FindDto, PoolError>;
    fn extract(&self, req: ExtractReq) -> Result<ExtractDto, PoolError>;
    fn page_text_snapshot(&self) -> Result<(String, String, String), PoolError>; // (text,url,title) 供 op_wait 条件轮询

    // 交互与表单
    fn click(&mut self, target: ClickTarget) -> Result<ClickDto, PoolError>;
    fn scroll(&mut self, to_y: Option<f64>, delta_y: Option<f64>) -> Result<ScrollDto, PoolError>;
    fn zoom(&mut self, action: &str, value: Option<f64>) -> Result<ZoomDto, PoolError>;
    fn set_or_get_viewport(&mut self, w: Option<f64>, h: Option<f64>) -> Result<ViewportDto, PoolError>;
    fn fill(&mut self, locator: &Locator, value: &str, epoch: Option<u64>) -> Result<FormValueDto, PoolError>;
    fn type_text(&mut self, locator: &Locator, text: &str, epoch: Option<u64>) -> Result<FormValueDto, PoolError>;
    fn input_value(&self, locator: &Locator) -> Result<InputValueDto, PoolError>;

    // 事件拉取（池事件日志为主；外部引擎可把 CDP 生命周期事件汇入同一 EventRecord 环）
    fn drain_engine_events(&mut self, max: usize) -> Result<Vec<EngineEventDto>, PoolError>;
    fn shutdown(&mut self) -> Result<(), PoolError>; // 协议关闭并回收本实例持有的资源
}
```

说明：像 `session_list`、`session_info`、`session_close`、`tab_list`、`batch` 这类**池级编排 op** 不需要访问单个页面的完整语义，但它们仍通过池适配层间接调用 `page_status()`/`open_tab_page()`/`close_tab_page()`/`activate_page()`/`shutdown()`；下表为每一 op 给出明确落点。

### 2.3 31 个 CANONICAL_OPS 全量映射表（31/31）

> 参数与返回列描述的是 `HeadlessPool::execute(op, args)` 的 JSON 契约（已逐文件核对 `ops_*.rs`）；“EngineSession 方法”列给出上表对应的伪签名落点。路线 B 列指“rustls + 可选 JS 引擎 + 自研/替换 HTML-DOM”适配层的能力来源，而非已选定任何 crate。

| # / op 名 | EngineSession trait 伪方法签名 | 参数 / 返回 JSON 摘要 | 纯 std `BrowserSession` 实现方 | 路线 C（CDP）方法或路线 B 能力对应 | 降级 / 不支持语义（fail-closed） |
|---|---|---|---|---|---|
| 1. `capabilities` | 池级函数 `capabilities_document()`（无需页面实例；适配器按引擎重写只读能力位） | 入参 `{}`；返回引擎能力对象（含 `operations` 数组与 `limits`） | 现有 `caps.rs` 常量文档 | 路线 C 须报告 `engine=external_cdp` 且 `chromium_compatible` 不得无依据改 true；路线 B 按实际 JS/TLS 支持如实填 | 不支持动态加载声明之外的 capability；永不伪造沙箱/出关通过 |
| 2. `session_create` | 池工厂 `open_session(req)` → 每 tab `open_tab_page(spec: TabSpec) -> Result<(), PoolError>`，随后 `page_status()` | 入参可选 `session_id`,`label`,`initial_url`/`url`,`viewport_width`/`width`,`viewport_height`/`height`；返回 session summary 对象 | `make_browser_session` → `BrowserSession::with_fetcher` + `set_viewport_size`（`util.rs`；`browser.rs`:290,426） | C：`Target.createTarget`（initialUrl 先 `about:blank` 再受控 `Page.navigate`）+ `Target.attachToTarget(flatten=true)`；B：新 JS Context + DOM arena + rustls fetcher | 初始导航失败不插入目录（现有 `pool.rs`:234-238 语义）；`engine_kind` 未授权返回 `unsupported_operation` 501 |
| 3. `session_list` | 池级聚合：逐 slot 调 `page_status()`（每 tab） | 入参 `{}`；返回 `{count, sessions:[...], in_memory_only:true}` | 各 tab `BrowserSession` getter 组合 `tab_summary_json`（`session.rs`:61-137） | 两者均用适配器维护的本地 session 目录 + 各引擎 `page_status()`；C 可辅以 `Target.getTargets` 校验孤儿 target | 单会话读取失败返回结构化错误，不把缺失会话谎报为 0 |
| 4. `session_info` | `page_status(&self) -> Result<PageStatusDto, PoolError>` | 入参 `session_id`（缺省 default 自动创建）；返回 session summary | `session_summary_json`（`session.rs`:104-138） | 同 `session_list`，按 active tab 提取 `epoch`/`owner` | 会话不存在 `session_not_found` 404；default 自动创建失败透传原错误 |
| 5. `session_close` | 对每个 tab 调 `shutdown(&mut self) -> Result<(), PoolError>`，池负责移除目录项 | 入参 `session_id`；返回 `{closed, closed_session_id, removed_tabs}` | 移除 `SessionSlot` 后 drop `BrowserSession`（`ops_session.rs`:54-73） | C：先 `Target.closeTarget`（自有 target），浏览器为本次专用进程时由 owner 句柄执行 `Browser.close`；B：drop Context 与连接池 | 目录移除与底层回收解耦：已移除后报 `session_not_found` 404；引擎回收超时记录清理失败但不得泄漏孤儿句柄 |
| 6. `tab_list` | `page_status(&self)` 对每个 tab 调用 | 入参 `session_id`；返回 `{session_id, active_tab_id, count, tabs}` | `tab_summary_json`（`ops_session.rs`:75-96） | C/B 适配器维护 tab→引擎 page handle 映射后汇总 `page_status()` | 不依赖 `Target.getTargets` 顺序充当 `tab_id`；`tab_id` 仍由池单调分配 |
| 7. `tab_new` | `open_tab_page(&mut self, spec: TabSpec)` 或池工厂新建 `Box<dyn EngineSession>` 后 `open_tab_page`；返回前 `page_status()` | 入参 `initial_url`/`url`,`label`,`activate`（bool，默认 true）,`viewport_*`；返回新 tab summary | 新建 `BrowserSession` 并 push 到 `entry.tabs`（`ops_session.rs`:98-148） | C：`Target.createTarget(url:"about:blank")`+`Target.attachToTarget`；B：会话内新 DOM+独立 Context（路线 B 若加 JS 则禁止共享原始 `JsValue`） | 达 `MAX_TABS_PER_SESSION=16` 返回 `capacity_exceeded` 429；C 浏览器不支持新 target 时返回 `worker_unavailable` 503 而非静默跳过 |
| 8. `tab_select` | `activate_page(&mut self) -> Result<(), PoolError>` | 入参必填 `tab_id`；返回选中 tab summary | 仅更新 `entry.active_tab`（`ops_session.rs`:150-166） | C：`Target.activateTarget` + `Page.bringToFront`（可选）；B：更新池 active 索引即可 | `tab_id` 缺失 400 `invalid_argument`；不存在 404 `tab_not_found` |
| 9. `tab_close` | `close_tab_page(&mut self, replacement_url: Option<&str>)` + 对替代实例 `open_tab_page` | 入参可选 `tab_id`；返回 `{closed_tab_id, active_tab_id, remaining_tabs, session_id}` | 关闭并从 vec 移除；最后 1 个 tab 时新建 `about:home` 替换（`ops_session.rs`:168-228） | C：`Target.closeTarget`（最后标签先 `Target.createTarget("about:blank")` 防浏览器退出）；B：drop tab DOM/Context | 最后标签替换失败必须保留旧状态或明确报错，不得留下 0 tab 后 panic |
| 10. `navigate` | `navigate(&mut self, url: &str)` 或 `go_back`/`go_forward`/`reload`（取决于可选 `action`） | 入参 `url`（非空）或 `action: back\|forward\|reload`，可选 `tab_id`；返回 tab summary + `changed` | `agent_navigate(epoch,url)` / `go_back` / `go_forward` / `reload`（`ops_nav.rs`:14-83） | C：`Page.navigate`（需等 `Page.loadEventFired` 或生命周期条件，带超时），back/forward 用 `Page.getNavigationHistory`+`Page.navigateToHistoryEntry` 或 `Runtime` 历史（避免 evaluate 则用前者），reload 用 `Page.reload`；B：fetcher（https 若走 rustls）+ 解析 + 重排 | 用户持权返回 409 `control_owner_conflict`；C/B 不得绕过 egress 策略：C 未接沙箱/Broker 时对非公网白名单目标仍须拒绝（见 §3.4）；TLS 失败绝不降级 http |
| 11. `back` | `go_back(&mut self) -> Result<bool, PoolError>` | 入参可选 `tab_id`；返回 tab summary + `changed`（bool） | `go_back()`（`browser.rs`:397；`ops_nav.rs`:57-60） | C：`Page.getNavigationHistory` 取 `currentIndex-1` entry 后 `Page.navigateToHistoryEntry`（或 `Page.getNavigationHistory` 不足时明确报错）；B：历史栈回退重载 | 无历史时 `changed=false`（不得伪造导航成功）；C 不支持无历史检测时先查索引再调用 |
| 12. `forward` | `go_forward(&mut self) -> Result<bool, PoolError>` | 同 `back` | `go_forward()`（`browser.rs`:409；`ops_nav.rs`:61-65） | C：`Page.getNavigationHistory` 取 `currentIndex+1` entry 后 `Page.navigateToHistoryEntry`；B：前进栈重载 | 无前进历史返回 `changed=false`；失败映射 `navigation_failed` 或 `timeout` 504 |
| 13. `reload` | `reload(&mut self) -> Result<(), PoolError>`（返回摘要时 `changed=true`） | 入参可选 `tab_id`；返回 tab summary + `changed:true` | `reload()`（`browser.rs`:421；`ops_nav.rs`:66-70） | C：`Page.reload`（默认 `ignoreCache=false`）并等待加载终态；B：绕过/尊重 HTTP 缓存策略重抓当前 URL | reload 失败不得清空旧 DOM 假装成功；C 加载超时返回 `timeout` 504 |
| 14. `snapshot` | `snapshot(&mut self, scope: &str, max_chars: usize) -> Result<SnapshotDto, PoolError>` | 入参 `scope`（`viewport`\|`full` 默认 viewport）、`max_chars`（默认 12000，上限 100000）；返回 `{generation,scope,url,title,control,owner,epoch,tab_id,session_id,text,text_truncated,refs}` | `take_snapshot(scope)`（`browser.rs`:709-771），`@N` 按可交互项顺序生成 | C：见 §3.3 专节（`DOM.getDocument`/`DOM.querySelectorAll`/`DOM.getOuterHTML`/`getComputedStyle` 或 AXTree 组合，必须自建 ref↔backendNodeId 表与代际校验）；B：自有 DOM arena 复用快照遍历逻辑 | 非法 scope 400；C 若 DOM 规模超预算须截断并如实 `text_truncated=true`，不得崩溃；只读 op 不强制 AGENT 持权（与现状一致） |
| 15. `screenshot` | `screenshot(&mut self, req: ScreenshotReq) -> Result<ScreenshotDto, PoolError>` | 入参 `highlight_refs`（bool）、`full_page`（bool）、`max_width`（默认 1600，clamp 64..4000）；返回 `{mime_type:"image/png",data_base64,width,height,bytes,sha256,scroll_y,full_page,highlight_refs,ref_count}` | 池内 `paint_to_bgra` + `encode_bgra_png` + `base64_encode` + `sha256_hex_bytes`（`ops_observe.rs`:76-189） | C：`Page.getLayoutMetrics` + `Page.captureScreenshot`（`format:"png"`，`captureBeyondViewport` 对应 `full_page`）→ 对返回 base64 解码后复用 `sha256_hex_bytes` 算哈希；若需 `max_width`/`highlight_refs` 精确一致需解码 PNG 或绘制标注层（纯 std PNG 目前只有 stored-block 编码器 `headless_png.rs`，**解码外部压缩 PNG 是额外工作量**）；B：软件光栅或自绘合成 | C 无法等价 `highlight_refs` 覆盖框时不得静默忽略参数：要么明确返回不支持该组合（`unsupported_operation` 501），要么在适配层画框后重编码；字节数过大受 `max_width`/像素预算约束；C 返回非 PNG 时拒绝 |
| 16. `click` | `click(&mut self, target: ClickTarget) -> Result<ClickDto, PoolError>` | 三选一：`ref`（`@N`）、`element_ref`（`e<gen>-<node>`）、或 `x`+`y` 同时给；返回 ref/element 模式的 `{activated,result_kind,target[,href],label,url,navigated}` 或坐标模式 `{clicked,hit,navigated,url}` | `resolve_ref`+`agent_activate_ref`（ref）/ 校验 gen 与节点 + `agent_navigate`（element_ref）/ `activate_at(x,y)`（坐标）（`ops_element.rs`:10-157） | C：ref/selector 解析到 `backendNodeId`→`DOM.getBoxModel`/`DOM.getContentQuads` 取中心点→`Input.dispatchMouseEvent`（`mousePressed`+`mouseReleased`），坐标模式直接 dispatch（`x,y` 为视口坐标）；B：DOM hit-test + 事件/默认动作分发 | `ref` 陈旧→409 `stale_snapshot` 或 404 `no_such_element`（按 `from_engine_message` 映射）；`element_ref` gen 不等→409 `stale_element_reference`；C 点击是否触发脚本导航导致结果不可预期，须等待短暂导航窗口后如实回报 `url`/`navigated`；**无 JS 引擎的旧语义（非链接点击返回 label）不能硬套到有 JS 页面** |
| 17. `find_elements` | `find_elements(&self, selector: &str, limit: usize) -> Result<ElementsDto, PoolError>` | 入参 `selector`（必填）、`limit`（默认 50，上限 500）；返回 `{generation,selector,count,elements:[{element_ref,node_id,tag,text,rect,href}],tab_id}` | `selector_query(session.doc(), ...)`（`ops_observe.rs`:191-234） | C：`DOM.getDocument` + `DOM.querySelectorAll` + `DOM.describeNode`/`DOM.getAttributes`/`DOM.getBoxModel`（或用一次批量属性/文本 CDP 调用减少 N×RTT）；B：DOM arena + `selector_query` 或扩展选择器引擎 | 不支持选择器语法返回 400 `invalid_selector`（`selector_subset` 限制须显式执行或如实放宽文档并签 ADR）；`node_id` 在 CDP 下为适配器分配的本地序号而非 Chromium backendNodeId 原值 |
| 18. `element_info` | `element_info(&self, locator: &Locator) -> Result<ElementInfoDto, PoolError>` | 入参 `element_ref`（必填 `e<gen>-<node>`）、可选 `attr`；返回 `{element_ref,node_id,generation,tag,text,value,rect,viewport_rect,href,attr_value}`（密码 text/value/attr_value 掩码 `********`） | `parse_element_ref` + gen 校验 + `display_form_value` + `doc().attr`（`ops_observe.rs`:236-316） | C：ref↔node 表反查 `backendNodeId` → `DOM.describeNode`/`DOM.getAttributes`/`DOM.getBoxModel`/`DOM.getComputedStyleForNode`；live value 需 `DOM.getPropertyValue`（`value`）或 JS（优先用 `DOM` domain 属性接口避免 evaluate） | gen 不匹配 409 `stale_element_reference`；节点不存在 404 `no_such_element`；密码掩码必须保持（`input_value` 才返回真实值） |
| 19. `links` | `links(&self, filter: Option<&str>, limit: usize) -> Result<LinksDto, PoolError>` | 入参 `filter`（大小写不敏感子串，匹配 text 或 href）、`limit`（默认 200，上限 1000）；返回 `{count,links:[{node_id,text,href}],generation,url}` | `doc().links()` + `url().resolve`（`ops_observe.rs`:557-602） | C：`DOM.querySelectorAll` 查 `a[href]`（及自研 `doc.links()` 实际覆盖的选择器规则），用 `DOM.getAttributes`/`DOM.resolveNode` 或 `DOM.getOuterHTML` 取文本，URL 相对解析可在 Rust 侧用现有 `Url` 做（**保持 Rust 侧 resolve 语义一致，不必 JS evaluate**） | `limit` 截断照旧；href 解析失败回退原始字符串（与 `links_impl` :571-575 一致） |
| 20. `find` | `find_text(&self, query: &str) -> Result<FindDto, PoolError>` | 入参 `query`（非空）；返回 `{query,count,matches:[{text,rect,viewport_rect}],generation}` | `BrowserSession::find_in_page`（`browser.rs`:523，返回 `FindMatch`） | C：DOM `textContent` 拉取后 Rust 侧复用非重叠小写匹配逻辑，再对每个命中节点 `DOM.getBoxModel`（整节点矩形近似）——**文本子串级精确 rect 在 CDP 下需 Range 边界或 `DOM.getRectForText`?（无通用 CDP 方法保证与 `FindMatch` 像素级一致）**，属高差异项；B：DOM 文本节点遍历 + 布局 rect 查询 | 空 query 400；C 若只能给节点级 rect 必须在 `EngineSession` 契约声明或标记该模式降级字段 `rect_precision="node"`（新增可选字段须 ADR/契约审查），不得伪称字符级精度 |
| 21. `scroll` | `scroll(&mut self, to_y: Option<f64>, delta_y: Option<f64>) -> Result<ScrollDto, PoolError>` | 入参 `to_y` 或 `delta_y`（缺省 delta 0）；返回 `{scroll_y, content_height, viewport_height}` | `scroll_to_y` / `scroll_by`（`ops_element.rs`:159-185） | C：`Input.dispatchMouseEvent(type:"mouseWheel")` 或优先 `Page`/`DOM` 层滚动：纯 `DOM.scrollIntoViewIfNeeded` 不适合任意 y；无 `Runtime.evaluate` 时可用 `Input.dispatchMouseEvent` wheel 后读 `Page.getLayoutMetrics` 的 `scrollY`/`contentHeight`（CDP 无直接 `setScrollY` 方法）；B：直接改布局滚动偏移并 clamp | `Runtime.evaluate` 若用于 `window.scrollTo` 即引入宿主 JS 执行，须 `ADR-JS-001` 批准；未批前用 wheel 输入事件模拟并如实报告最终 `scroll_y`（与请求 `to_y` 可有差异） |
| 22. `zoom` | `zoom(&mut self, action: &str, value: Option<f64>) -> Result<ZoomDto, PoolError>` | 入参 `action`（`in`\|`out`\|`reset`\|`set`）与 `value`（`set` 时必填）；返回 `{zoom,action}` | `zoom_in`/`zoom_out`/`reset_zoom`/`set_zoom`（`ops_element.rs`:187-215） | C：`Emulation.setPageScaleFactor`（页面缩放，视觉语义接近）或 `Emulation.setDeviceMetricsOverride` 的 `scale`；B：直接调 `set_zoom` 系列并重算缩放布局 | 未知 action 400；`set` 缺 `value` 400；C 页面级缩放与 CSS zoom 对布局宽高的影响不完全等价，需文档化差异 |
| 23. `viewport` | `set_or_get_viewport(&mut self, w: Option<f64>, h: Option<f64>) -> Result<ViewportDto, PoolError>` | 入参可选 `width`,`height`（缺省只读）；返回 `{width,height,changed}`（clamp 宽 120..4000、高 100..4000） | `set_viewport_size` 并更新 `TabEntry.viewport_width/height`（`ops_element.rs`:217-241） | C：`Emulation.setDeviceMetricsOverride`（`mobile:false,width,height,deviceScaleFactor:1`）；B：改 viewport 并重排 | 无参只读返回 `changed:false`；C 设备指标覆盖对窗口外视口截图的影响需在 POC 验证 |
| 24. `extract` | `extract(&self, req: ExtractReq) -> Result<ExtractDto, PoolError>` | 入参 `mode`：`selector`\|`links`\|`headings`\|`outline`\|`text`（默认 text），配 `selector`/`limit`/`max_chars`；返回各模式对象（均含 `mode,url,title,generation` 及 `items`/`headings`/`text` 等） | `selector_query`、`doc().links()`、`collect_matching_preorder`、`to_outline_text`、`collapse_whitespace(text_content(body))`（`ops_observe.rs`:365-517） | C：DOM domain 查询 + 属性/textContent 读取（`outline` 需按标题/语义标签生成大纲规则，Chromium 无现成同格式 CDP 命令）；B：DOM 树遍历与选择器匹配 | 未知 mode 400；C 的 `outline`/`text` 空白折叠和 `<script>/<style>` 排除规则必须与自研规范化对齐，否则快照 diff 噪声大 |
| 25. `wait` | 池级有界轮询（**不持会话锁睡眠**）反复调用 `page_text_snapshot(&self)`；C 可辅以事件通知 Condvar | 入参 `time_ms`（默认 500，上限 10000）、`text`、`url_contains`；返回 `{satisfied,waited_ms,url,title}` | `ops_nav.rs`:97-155 现有循环（每轮锁内读条件后释放锁 sleep 50/100ms） | C：同一轮询函数或订阅 `Page.lifecycleEvent`/`Network` 事件 + URL 变化通知（Condvar 等待带剩余超时）；B：本地 DOM 轮询 | 超时**不报错**而返回 `satisfied:false`（保持现状 `ops_nav.rs`:136-143）；等待期间会话被关闭返回 `session_not_found` 404；绝不持会话锁阻塞同会话 `session_info` |
| 26. `batch` | 池级编排：逐步走 `HeadlessPool::execute`（最终仍调各 op 对应的 `EngineSession` 方法） | 入参 `steps` 数组（1..=`MAX_BATCH_STEPS=32` 个 `{op,args}`，禁嵌套 `batch`）、`stop_on_error`（默认 true）、外层 `session_id`/`tab_id` 继承；返回 `{completed,total,executed,stopped_on_error,results}` | 现有 `op_batch`（`ops_batch.rs`:8-141） | 与引擎无关，完全留在池层；CDP 不应把多步塞成单个 JS evaluate 执行 | 空 steps / 超 32 步 / 嵌套 batch / 非对象 step 在执行前整批拒绝 400；保持 `batch` 不持外层会话锁与一次只持一把会话锁 |
| 27. `events` | `drain_engine_events(&mut self, max: usize)`（可选增量汇入）+ 池 `EventRecord` 环形日志读取 | 入参 `since_seq`（默认 0）、`limit`（默认 100，上限 500）；返回 `{session_id,count,events:[{seq,kind,detail,url,tab_id,at_ms,in_memory_only}],next_seq,dropped_before_seq,in_memory_only}` | `SessionEntry.events`（容量 `MAX_EVENTS_PER_SESSION=500`）由池在插件完成后 `push_session_event`（`session.rs`:38-59；`ops_observe.rs`:519-554） | C：除池自身操作日志外，可把 `Page.frameNavigated`/`Inspector.targetCrashed` 等翻译为 `EventRecord`，但 `next_seq` 与 `seq` 分配必须仍由池统一单调分配；B：池日志 + DOM 事件钩子（若有） | `next_seq` 当前等于 `entry.next_event_seq`（计划 §3.3 已记录该分页陷阱）；适配多引擎时保留旧字段语义、不擅自改值；事件仅驻内存、非持久审计证据 |
| 28. `handoff` | `handoff(&mut self, req: HandoffReq) -> Result<HandoffDto, PoolError>`（池维护 fencing 状态，适配器执行必要同步） | 入参 `action`：`handoff`\|`takeover`\|`release`，可选 `reason`（默认 `ai_requested_handoff`）、`tab_id`（缺省作用于全部 tab）；返回 `{action,owner,control_label,epoch,changed,tabs:[{tab_id,owner,control_label,epoch,changed}]}` | `BrowserSession::hand_off`/`user_takeover`/`user_release`（`ops_session.rs`:230-303；`handoff.rs`:234-290） | C/B 引擎侧无原生等价物：handoff 状态与 `HandoffSession` epoch 必须留在池适配层（如每 tab `ControlFence`），`ExternalCdpEngine` 持有同型 fencing 状态机；可在 `takeover` 时打开 DevTools 前端供人观察（可选，非默认） | 非法 `action` 400；重复 `handoff`/`takeover`/`release` 幂等返回 `changed:false`；所有写 op 在 USER 持权时 409 `control_owner_conflict`，任何引擎不得绕过 |
| 29. `fill` | `fill(&mut self, locator: &Locator, value: &str, epoch: Option<u64>) -> Result<FormValueDto, PoolError>` | 定位三选一：`ref`/`element_ref`/`selector`（可选 `using` 限定策略），`value`（或 `text`）字符串，可选 `epoch`；返回 `{mode:"fill",value,masked,node_id,generation,tab_id}`（password 的 value 掩码） | `resolve_form_node` + `agent_fill(epoch, node_id, value)`（`ops_form.rs`:195-212；`form_value.rs`:252） | C：优先 `DOM.focus` + `Input.insertText` 前先清空（清空文本在不用 JS 时需 `Input.dispatchKeyEvent` 选区删除或逐键退格，较繁琐）；若 `ADR-JS-001` 批准可用受控 evaluate 设置 `.value` 并派发 `input`/`change`（但这改变当前“fill 不派发 JS input/change”语义）；B：DOM live value 写入 + 可选受控事件派发 | 长度 >65536 字节、`type=file`、checkbox/radio、非法 `<option>` 均 400 `invalid_argument`；stale ref/element_ref 409；owner 冲突/epoch 不符 409；**C 默认若走键盘输入会触发页面 JS 事件，与路线 A 语义不同，必须在能力文档明示** |
| 30. `type` | `type_text(&mut self, locator: &Locator, text: &str, epoch: Option<u64>) -> Result<FormValueDto, PoolError>` | 同 `fill`（值参数 `value` 或 `text`）；返回 `{mode:"type",value,masked,node_id,generation,tab_id}`（追加后的完整显示值，password 掩码） | `agent_type(epoch, node_id, text)`（`ops_form.rs`:215-232；`form_value.rs`:265） | C：`DOM.focus` + `Input.insertText`（`insertText` 走 IME 文本插入路径，不等价逐键 keydown/keypress，但支持中文等文本）；B：DOM live value append | 追加后总字节数 >65536 拒绝 400（C 须在插入前读取当前值长度做预检，否则浏览器已接受文本后才报错属副作用泄漏）；其余同 `fill` |
| 31. `input_value` | `input_value(&self, locator: &Locator) -> Result<InputValueDto, PoolError>` | 同表单定位三选一参数；返回 `{value,masked:false,node_id,generation,tab_id}`（**真实未掩码值**，password 亦不掩码） | `BrowserSession::input_value(node_id)`（`ops_form.rs`:235-249；`form_value.rs`:278） | C：`DOM.getPropertyValue`（若目标 Chromium 版本支持该 DOM domain 方法；否则 `DOM.getAttributes` 只能读 HTML `value` 属性、**读不到用户输入后的 live value**，此时需显式 JS evaluate 读取或标为受限）——这是 CDP 不能等价映射的重点项之一；B：读 DOM live value map | 节点不支持表单值或不存在返回 404/400（与 `map_form_error` 对齐）；`masked` 固定 `false` 与 `element_info` 区分；严禁误读 HTML 属性 `value` 冒充 live value |

### 2.4 池接线改造方案（保持插件注册表与 fencing 不变）

1. **只改 `TabEntry` 字段与适配层，不改 31 个插件注册结构**：保留 `PoolOperationPlugin`、`BuiltinPoolOp`、`BUILTIN_PLUGIN_SPECS` 与 `default_operation_plugins()` 的长度断言。`TabEntry.session: BrowserSession` 改为 `TabEntry.engine: Box<dyn EngineSession>`（为减少扩散也可保留字段名 `session` 但类型变为 `Box<dyn EngineSession>`，关键是改字段类型而非新增平行的第二套会话容器）。适配层提供 `OwnedStdEngine { inner: BrowserSession, ... }`，把现有 `BrowserSession` 方法调用原样搬入实现。
2. **会话级共享状态与引擎实例的关系**：
   - 纯 std 路线下，`SessionEntry.transport: HttpFetcher` 必须在同一会话各 tab 间共享（Cookie 罐与 keep-alive 池）；`OwnedStdEngine` 构造时继续接收 `transport.clone()`（`HttpFetcher` 支持克隆共享内部 Arc，见 `http_client.rs` 与 `pool.rs`:237-238 注释）。若 trait 对象由池统一创建，提供适配器工厂 trait（如 `EngineSessionFactory: Send + Sync`，按 `engine_kind` 和会话 `transport` 创建 tab 实例）比在 `EngineSession` 上写 `open_tab_page(&mut self)` 更符合所有权——因此 `tab_new`/`tab_close` 的**新 tab 实例分配放在池适配工厂**，`open_tab_page`/`close_tab_page` 仅负责底层页面打开/关闭协议动作。
   - 外部 CDP 路线下，`HttpFetcher` 与 Chromium 自身网络栈是**两套传输**：不能把 `SessionEntry.transport` 当作 Chromium 已经使用它的证据。Chromium 的 Cookie、缓存、连接池在 Chromium 进程内，池内 `HttpFetcher` 的共享 Cookie 状态对它**不可见**；若 `capabilities` 继续宣传“会话级共享 Cookie”必须限定 `engine_kind` 或另接 CDP `Network`/`Storage` cookie 同步（跨引擎同步 Cookie 还会破坏租户隔离，默认禁止跨引擎搬运 Cookie）。
3. **handoff epoch fencing 双路径等价**：
   - `BrowserSession` 内部已有 `handoff: HandoffSession`（`browser.rs`:77）。改造时不要在 `OwnedStdEngine` 外再叠一套独立 epoch 导致双重计数或漂移：池层 fencing 与适配器 fencing 必须有**唯一权威源**。
   - 推荐把控制权状态提升为池侧 `TabEntry` 持有的 `ControlFence`（内部封装与 `HandoffSession` 完全相同的检查顺序与 epoch 递增规则），`EngineSession` 的写方法接收已经校验过的 `FencedToken`（包含已验证 epoch），纯 std 适配器对内部 `BrowserSession` 调用非 handoff 版或按当前 epoch 透传 `agent_*`（二者 epoch 同步由 `ControlFence` 单点推进）。若短期为降低改动面而保留 `BrowserSession` 内部 handoff 作为纯 std 权威源，则 CDP 适配器必须各自持有 `HandoffSession` 实例并在每次写操作前执行 `agent_step` 同序检查，池测试须对两种引擎跑同一组 epoch/owner 并发契约测试（跨会话无共享 epoch、handoff/takeover/release 后旧 epoch 一律 409/拒绝）。
4. **错误码保持**：外部引擎错误必须显式翻译到现有 `PoolError` code，不把所有错误都退化成 400 `navigation_failed`：
   - CDP 协议超时、命令响应超时 → `timeout`（504，`error.rs`:119）；
   - Chromium 进程退出、管道断开、pump 线程终止 → `worker_unavailable`（503，`error.rs`:118），`retryable=true` 仅表示“新建会话可重试”，**不表示自动切换引擎或自动重放非幂等点击**；
   - 沙箱/egress/策略拒绝 → `egress_blocked`（403）或沙箱 ADR 指定的 `SANDBOX_FAILURE` 对应受控错误码（新增 `PoolError` code 时需同步 `default_http_status` 映射，否则 `default_http_status` 兜底为 400，`error.rs`:120）；
   - CDP 对某 op 无等价实现且未获批准降级 → `unsupported_operation`/`not_implemented`（501），绝不返回空数组或 `changed:false` 冒充成功。
5. **锁纪律与 `wait` 防退化**：当前 `with_session`（`pool.rs`:191-199）在闭包执行期间一直持有 `SessionSlot` 锁。CDP 网络往返可能耗时数百毫秒到数秒，持有会话锁调 CDP 与该会话其他调用串行符合“同会话串行”语义，但 `op_wait` 现有实现**刻意在睡眠时释放会话锁**（`ops_nav.rs`:105-153）。多引擎改造后 `wait` 必须继续放在池层循环中短促加锁读取 `page_text_snapshot` 后立即释放，不能让 `EngineSession::wait` 在持会话锁期间阻塞数秒。同时保留顶层 `execute` 的 `catch_unwind` 防线，并在 `ExternalCdpEngine` 内对每条 `Poison` mutex 使用 `into_inner()` 恢复。

### 2.5 CDP 异步协议到当前同步调用接口的映射（纯 `std` 无线程池 crate）

CDP 本身运行在 WebSocket 全双工通道上：一条连接上可同时存在多个在途请求与异步事件，而当前池插件接口是调用线程同步阻塞等待 `Result<JsonValue, PoolError>`。在不引入 `tokio`/`async-trait` 等 crate 的前提下，采用以下纯 `std` 设计：

1. **连接拓扑**：一个外部 Chromium 实例由**一个专用进程句柄所有者**（建议每个 `session` 或按隔离策略每个安全域一个 Chromium 进程；跨租户绝不可共享浏览器进程，见 `platform-sandbox-assessment.md`:70）持有 1 条 CDP 控制通道，或多个 target 共用一个 browser 级 WebSocket 连接并用 `sessionId` 路由（`Target.attachToTarget` 的 `flatten=true` 模式会在所有扁平会话消息信封上携带 `sessionId`）。**必须同时匹配 `sessionId` 与请求 `id`**，否则不同标签的响应会被错配。
2. **读写分离线程模型**（每 CDP 连接固定 1 个 reader/pump 线程，不建全局线程池）：
   - 写半部：`Arc<Mutex<TcpStream>>`（或命名管道写端）串行发送已编码并 masked 的客户端文本帧；写前注册 pending 表项，写失败立即移除并返回 `worker_unavailable`。
   - 状态表：`PendingMap = Arc<Mutex<HashMap<u64, SyncSender<Result<CdpResponseDto, PoolError>>>>>`，请求序号由 `AtomicU64`（`fetch_add` 起始非 0）单调分配；`std::sync::mpsc::sync_channel(1)` 每个请求创建一个有界一次性槽位。
   - 同步调用线程流程：分配 `id` → 创建 `sync_channel(1)` 并插入 `PendingMap` → 写请求帧（带 `id`、可选 `sessionId`、`method`、`params`）→ `rx.recv_timeout(deadline - now)`。收到 `Ok(Ok(payload))` 解析为 JSON DTO；收到超时 `RecvTimeoutError::Timeout` 时**先从 `PendingMap` 移除该 `id`**再返回 `PoolError`（`code="timeout"`, 504）。因为 `id` 永不复用，迟到响应到达时 pump 查不到 `id` 直接丢弃，**绝不会把上一个超时请求的迟到响应误交给下一个请求**（Aba 式串话防护）。
   - pump 线程职责：循环读取并 reassemble WebSocket 消息 → 解析最小 JSON 信封（需要一个小型 JSON 解析器；项目已有 `crate::headless_json` 解析器可复用，无需引 serde）→ 若含 `"id"` 则按 `(sessionId,id)` 或单连接唯一 `id` 从 `PendingMap` 取出 sender 并 `send`；若只有 `"method"` 则按 `sessionId` 分发到对应 tab 的有界事件队列（`sync_channel` 容量如 256，满时记录 `dropped_engine_events` 计数并合并纯生命周期通知，**绝不用无界 `mpsc::channel()` 防页面脚本刷事件导致宿主 OOM**）。收到 `Close` 帧或 TCP EOF 时，把所有残留 `PendingMap` sender 以 `worker_unavailable`（503）一次性唤醒，避免调用线程空等到超时。
3. **超时与线程回收细节（纯 `std` 易踩坑点）**：
   - `std::thread::JoinHandle::join()` 本身**没有超时参数**；要让 pump 线程可终止并可靠 join，关闭流程必须先关闭发送端并让 `TcpStream::shutdown(Shutdown::Both)` 使阻塞在 `read` 上的 reader 立即出错返回（命名管道则需对应关闭句柄），随后再 `join()`。同时在每条 `TcpStream` 上设置 `set_read_timeout`/`set_write_timeout` 防止异常半开连接永久挂死。
   - `mpsc` 超时**只能放弃等待结果，不能取消 Chromium 内部已在执行的副作用**（例如已发出的 `Page.navigate` 或鼠标点击可能随后生效）。因此超时后返回的错误必须注明“操作结果状态未知（uncertain），页面代际可能已变化”，调用方若要继续操作须重新拉取状态/`snapshot`，不自动重试非幂等写操作（与 `platform-sandbox-assessment.md`:60 关于 `uncertain` 不自动重发的原则一致）。
   - 浏览器进程退出监控：除了读取 EOF，单独保留 `std::process::Child` 句柄，可用 `Child::try_wait()` 在 `session_info`/看门狗周期点检测退出码（`try_wait` 非阻塞且回收僵尸子进程）。

---

## 3. 路线 C：外部 Chromium / CDP sidecar 工程预研

### 3.1 传输通道选型：WebSocket over loopback TCP vs `--remote-debugging-pipe`

| 维度 | `--remote-debugging-pipe`（fd 3/4 或平台句柄） | `--remote-debugging-port=0` + loopback WebSocket（纯 `std` 推荐预研基线） |
|---|---|---|
| 协议封装 | Chromium pipe 模式不是 RFC 6455 WebSocket，而是**长度前缀帧**（实际 CDP over pipe 采用 4 字节小端长度前缀或特定 NUL/长度分帧，具体帧格式须按目标 Chromium 版本源码/实测锁定，不可想当然套用） | 标准 RFC 6455 握手 + 帧协议；本机回环 `TcpStream` 即可实现 |
| POSIX fd 3/4 在纯 `std` 的落地 | Rust `std::process::Command` 的 `Stdio` 只覆盖 fd 0/1/2（stdin/stdout/stderr）；把管道重定向到子进程 fd 3/4 需要 `std::os::unix::process::CommandExt::pre_exec`（**unsafe** 闭包内 `dup2` FFI，且 pre_exec 在多线程进程中有 async-signal-safe 限制） | 不涉及 fd 3/4；`Command` 正常 spawn，Chromium 把实际端口写入 `--user-data-dir` 下 `DevToolsActivePort` 文件第 1 行（第 2 行为 browser ws 路径） |
| Windows 落地障碍 | Windows 无 POSIX fd 3/4 概念。Chromium 在 Windows 的 pipe 模式依赖继承 `HANDLE` 句柄约定，而 `std::process::Command` 不支持向子进程传递任意第 3 个自定义句柄，也不暴露 `STARTUPINFOEX` 的 `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`；需完整 Win32 `CreateProcessW` FFI 才能安全精确传句柄 | 无需句柄继承魔法，Windows 与 Linux 代码路径统一；命名管道可作为替代传输，但需 `CreateNamedPipeW`/`CreateFileW` 等 Win32 FFI 与访问 ACL 配置 |
| 暴露面与攻击者风险 | 不占 TCP 端口，外部本机进程无法连接扫描 | **仅监听 `127.0.0.1`/`::1` 回环**。但 CDP over loopback **默认无认证**：本机任意低权限进程都可能尝试连接该端口（Chromium 对 Host 头有防 DNS rebinding 校验，但不等于身份认证）。缓解措施：随机独立 `user-data-dir` 严格 ACL（仅当前用户可读）、启动后立即读取并校验 `DevToolsActivePort`、连接时校验目标 IP 为 `ip().is_loopback()`、校验 HTTP 响应与 `Sec-WebSocket-Accept`、绝不从 `DevToolsActivePort` 或 `/json` 返回 JSON 里盲信任非 loopback 的 `webSocketDebuggerUrl` 主机名（必须重写/限制为已验证的 `127.0.0.1` 端口） |
| 启动竞态 | 管道在 spawn 前创建，无端口竞态 | 读取 `DevToolsActivePort` 需有界重试（总 deadline 如 10s，间隔 50ms），读到端口后校验能 connect 且对端地址为 loopback；注意仅凭端口文件无法证明连接的另一端就是刚启动的 `Child`（本机恶意进程理论上可抢答）——预研阶段标为残余风险，生产沙箱须靠隔离 net namespace/专用用户与沙箱验收消除 |
| 纯 `std` 工作量估计 | 若含跨平台句柄/进程创建 FFI：Windows/Linux 各需专门 unsafe 适配层与测试，合计约 **8–15 人日**（不含沙箱） | WebSocket 最小客户端（下节）+ 进程 spawn/文件读取：约 **10–18 人日**（含单测与集成测试，不含 31 op 全语义对齐） |

**诚实选型结论（预研建议）**：若委员会未来仅批准**仓库外**最小可行性 POC，先采用 `--remote-debugging-port=0` + loopback TCP WebSocket 打通协议与 op 映射，理由是不触碰 `STARTUPINFOEX`/fd3-4 unsafe 句柄继承；但生产或不可信页面场景下，本机无认证 CDP 端口暴露面必须经安全评审，优先考虑进程沙箱网络隔离或另行评估命名管道/pipe 传输 FFI，不能把 loopback TCP 宣称为“已具备安全隔离”。

### 3.2 纯 `std` RFC 6455 WebSocket 客户端最小实现拆解

#### A. HTTP Upgrade 握手与纯 `std` 密码/编码组件

1. **随机 nonce 来源（无 `rand` crate 的真实缺口）**：RFC 6455 要求 `Sec-WebSocket-Key` 为 16 字节随机数的 base64 编码（24 字符），且**客户端每个帧的掩码 key（4 字节）也必须是新的不可预测随机值**（RFC 6455 §5.3 明确每次发送新帧须选取新掩码 key，以缓解缓存投毒类攻击）。
   - Rust `std` 稳定 API **没有公开 CSPRNG**。`std::collections::HashMap` 的 `RandomState` 内部虽用随机种子，但对外哈希输出不承诺密码学随机性，**禁止**用它生成掩码 key 或握手 nonce 后宣称符合安全要求。
   - 纯 `std` 可落地方案：Linux 用 `std::fs::File::open("/dev/urandom")` + `read_exact` 读取（纯 safe `std`）；Windows 无 `/dev/urandom` 等价 std 文件路径，需最小系统库 FFI（`advapi32` 的 `SystemFunction036` 即 `RtlGenRandom`，或 Win32 `BCryptGenRandom` 需 `bcrypt` 链接声明），封装为安全函数并以 `#[cfg(windows)]` 隔离。FFI 本身只是 extern 声明系统库符号，不引入 Cargo crate，但属于 unsafe 代码，须专项单元测试与代码审计。
2. **base64**：可直接复用控制台已有的纯 `std` RFC 4648 base64 编码函数（`apps/aiweb-console/src/headless_png.rs`:15 `pub fn base64_encode`）与解码函数（`headless_png.rs`:40 `pub fn base64_decode`）。后者默认“忽略 ASCII 空白”，校验 HTTP 头 `Sec-WebSocket-Accept` 时应精确比较字符串以避免空白差异容忍带来的歧义。
3. **SHA-1（新写，严禁与 SHA-256 混用）**：`Sec-WebSocket-Accept` 期望值为 `base64(SHA1(key_ascii + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"))`（GUID 为固定 ASCII 字符串）。
   - 代码库现状核查：纯 `std` SHA-256 实现位于 `apps/aiweb-console/src/headless_png.rs`，压缩函数 `sha256_compress` 定义于 :109，公开入口 `sha256_hex_bytes` 在 **:161**（FIPS 180-4，输出 32 字节摘要的 64 位十六进制字符串），其工程风格（固定 `u32` 初始状态数组、64 字节分块、`0x80` 填充后补零至长度 ≡56 mod 64、末尾 64 位大端比特长度）可直接借鉴。仓库内**没有**现成 SHA-1 实现（全仓 `.rs` 检索 `0x67452301`/SHA-1 常数无实现命中）。
   - 新写 SHA-1 核心参数（与 SHA-256 不可混用）：初始 5 个 32 位状态字 `0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0`；消息扩展 16→80 字（`w[i] = (w[i-3] ^ w[i-8] ^ w[i-14] ^ w[i-16]).rotate_left(1)`）；80 轮分四阶段使用 `rotate_left(5)` 主循环及各自常数 `0x5A827999`（0..19）、`0x6ED9EBA1`（20..39）、`0x8F1BBCDC`（40..59）、`0xCA62C1D6`（60..79），非线性函数分别为 Ch、Parity XOR、Maj、Parity XOR；输出 5 个状态字大端拼接的 **20 字节**二进制摘要，再交 `base64_encode`（**不要**输出 hex 字符串或误调 SHA-256）。同样采用 `0x80` + 64 字节块 + 64 位大端 bit length 的填充规则（长度位长部分与 SHA-256 形式相同但状态字宽度和轮函数不同）。
   - 必测测试向量（单测硬编码断言，不用自算自证）：FIPS 经典向量空串 SHA-1 = `da39a3ee5e6b4b0d3255bfef95601890afd80709`、`"abc"` = `a9993e364706816aba3e25717850c26c9cd0d89d`；RFC 6455 §1.3 官方握手向量 key `dGhlIHNhbXBsZSBub25jZQ==` 对应 Accept **`s3pPLMBiTxaQ9kYGzzhZRbK+xOo=`**；另测 55、56、63、64 字节边界输入防填充分块 off-by-one。
4. **HTTP 握手请求/响应约束**：向 `127.0.0.1:<port>` 发 `GET <path>` HTTP/1.1，含 `Host: 127.0.0.1:<port>`、`Upgrade: websocket`、`Connection: Upgrade`、`Sec-WebSocket-Key: <key>`、`Sec-WebSocket-Version: 13`；**主动不发送 `Sec-WebSocket-Extensions`**，从而禁止 permessage-deflate 扩展并强制后续 RSV1-3 位必须为 0。响应校验：状态码 101、header `Upgrade`（大小写不敏感）含 `websocket`、`Connection` token 含 `upgrade`、`Sec-WebSocket-Accept` 精确匹配；若响应带 `Sec-WebSocket-Extensions`（我们没请求）直接拒绝并关闭 TCP。HTTP 响应头读取上限（如 16 KiB）与读取超时（如 5s）必须设死，防伪造监听者发送无限 header 拖垮内存。

#### B. 帧编码、解析与分片重组规则

| 规则项 | 最小客户端必须实现的校验与边界 | 红测/负测要点 |
|---|---|---|
| 客户端掩码 | 客户端→服务端帧第 2 字节 `MASK=1`，紧跟 4 字节新鲜随机掩码 key；发送前对 payload 做原地或缓冲 XOR `payload[i] ^= mask[i % 4]`（发送缓冲用完后即弃，不复用掩码 key） | 构造一个回环 echo 服务端断言客户端帧 MASK=1 且同连接连续两帧掩码 key 不恒等（固定 CSPRNG 测试桩可注入确定性序列测 XOR 正确性） |
| 服务端帧掩码 | 服务端→客户端帧按 RFC 6455 应 `MASK=0`；解析器若读到服务端 MASK=1 视为协议错误关闭连接 | 服务端发 masked 帧 → 客户端立即关闭并返回结构化协议错误 |
| 首字节 opcode 与 RSV | RSV1/2/3 必须为 0（未协商扩展）；支持 opcode：`0x0` continuation、`0x1` text、`0x2` binary、`0x8` close、`0x9` ping、`0xA` pong；其余 opcode（保留位 3..7、B..F）一律协议错误关闭 | 非法 opcode、RSV=1 帧必须拒绝而非跳过 |
| payload 长度 7/16/64 位 | `b1 & 0x7F`：`<126` 直接为长度（0..=125）；`=126` 读后 2 字节大端 `u16`（且值须 ≥126 的最小编码）；`=127` 读后 8 字节大端 `u64`，**最高位必须为 0**（RFC 6455 限定 63 位），且值须 ≥65536 的最小编码；解析长度后**先做上限比较再分配 Vec** | 非最小长度编码（如用 126 表示 10）、`127` 且最高位 1、超大声明长度在分配前拒绝（防 `Vec::with_capacity` OOM panic/abort） |
| 控制帧限制 | opcode ≥ 0x8 的控制帧必须 `FIN=1`（**不可分片**）且 payload **≤125 字节**；收到超长或未 FIN 的 ping/pong/close 立即协议错误关闭 | 126 字节 ping、FIN=0 ping 红测；`Ping` 必须尽快回 `Pong` 并带回相同 application data |
| 数据帧分片重组 | `FIN=0` 数据帧开始分片消息后，后续只接受 `opcode=0x0` continuation（直到 `FIN=1`），期间可穿插控制帧但不可穿插新的 text/binary 数据帧；消息类型由首帧 opcode 决定（CDP 预期 `0x1` text，按 UTF-8 `std::str::from_utf8` 严格校验；`0x2` binary 可显式拒绝或按适配策略处理并记录） | 交错 text→continuation 缺首帧、连续两个新数据帧无 FIN、非 UTF-8 text 均测试 |
| 消息大小上限与超时 | CDP 截图 `data` 为 base64 字符串，数 MB 很常见（如 5 MB PNG base64 约 6.7 MB）。设可配置 `max_message_bytes`（建议 POC 默认 **64 MiB**，截图场景另配像素/字节上限），累计 `assembled.len() + frame_payload_len > max` 时**在分配/拷贝前**中止并关闭；单帧读与整条重组消息均受总 deadline 约束（利用 `set_read_timeout(剩余时间)` 防止慢速逐字节发送的 Slowloris 攻击，仅设单次 socket read 超时不够） | 分 100 片凑成超限消息在边界字节处拒绝；慢速分片发送触发消息级 deadline 关闭 |
| Close 握手 | 收到对端 `0x8` close：若 payload ≥1 前 2 字节是状态码（校验合法范围与保留码如 1005/1006/1015 不得上线路），随后 UTF-8 reason；回复镜像 close 帧（若尚未发 close）后关闭 TCP 并终止 pump | close 帧 payload 长度恰为 1 属协议错误（RFC 6455 5.5.1）；验证关闭时不遗留 pending 请求永久阻塞 |
| 写端并发 | 数据帧与 pong 回复共用写锁；pong 若由 pump 线程直接抢写锁，须防应用线程持锁阻塞写大帧导致 pong 饿死——可将发送请求封装为有界出站队列由单一 writer 线程（或 pump 同线程 `poll` 事件循环）统一写，纯 `std` 最小方案用写锁 + 非阻塞小控制帧直接写并监控写超时 | 大截图响应流入同时发 ping/pong 不死锁 |

工作量拆解参考（工程估算非承诺）：SHA-1 + 向量单测约 1–1.5 人日；Upgrade + CSPRNG 适配 + 响应校验约 2 人日；帧 codec、分片状态机、控制帧自动 pong、消息上限与超时、Close 状态机及回环服务端 fuzz/畸形帧测试约 6–9 人日；与 CDP id 匹配/pump 接线联调约 2–3 人日，合计 **约 11–15.5 人日**（与 §3.1 传输估计重叠部分不重复累加）。

### 3.3 最小 CDP 方法集与 31 ops 的关键语义差异

建议的最小 CDP domain 启用与方法集合（在目标页面 `sessionId` 下执行）：

- 目标发现与生命周期：`Target.createTarget`、`Target.attachToTarget`（`flatten:true`）、`Target.closeTarget`、`Target.activateTarget`、`Target.setDiscoverTargets`（可选）、`Browser.close`（关闭本进程持有的整个浏览器）。
- 页面与导航：`Page.enable`、`Page.navigate`（返回 `frameId`/`loaderId`/`errorText`，若 `errorText` 非空视为失败）、`Page.reload`、`Page.getNavigationHistory` + `Page.navigateToHistoryEntry`、`Page.loadEventFired` / `Page.lifecycleEvent`（生命周期事件需 `Page.setLifecycleEventsEnabled`）或 `Page.frameNavigated`、`Page.getLayoutMetrics`、`Page.captureScreenshot`。
- DOM 观察（尽量避免宿主 `Runtime.evaluate` 注入任意 JS）：`DOM.enable`（部分版本可选）、`DOM.getDocument`（`depth:-1` 或大深度需防超深树爆内存，建议分页/增量 `DOM.getFlattenedDocument` 或限深）、`DOM.querySelectorAll`、`DOM.describeNode`、`DOM.getAttributes`、`DOM.getBoxModel`（失败时元素不可见或无布局盒）、`DOM.getOuterHTML`（慎用大页面，单节点 outerHTML 可能巨大，设大小上限）、`DOM.getContentQuads`（替代仅 bounding box）、`DOM.focus`。若目标版本支持 `DOM.getPropertyValue` 可用于 `value` 属性；否则 live value 是难点（见下）。
- 输入与视口：`Input.dispatchMouseEvent`（`mousePressed`/`mouseReleased`/`mouseWheel`）、`Input.insertText`（或逐键 `Input.dispatchKeyEvent`）、`Emulation.setDeviceMetricsOverride`、`Emulation.setPageScaleFactor`、`Emulation.setScriptExecutionDisabled`（**强烈建议默认禁用页面脚本**除非 `ADR-JS-001` 显式放行，见下）。
- 事件与崩溃：`Inspector.enable` / `Inspector.targetCrashed`、`Page.frameNavigated`、`Page.loadEventFired`、`Target.targetCrashed`（按连接模型订阅）。

**无法等价映射或语义差异大的重点项（进入 ADR 必须逐条拍板，不能含糊宣称 31/31 等价）**：

1. **`@N` 快照引用与 `e<generation>-<node_id>` 的跨引擎稳定性**：
   - 现有纯 std 语义：`BrowserSession::take_snapshot`（`browser.rs`:729）把 `@1..@k` 按当前 `layout.interactives` 顺序临时编号并写入 `self.refs`；`resolve_ref`（`browser.rs`:773-785）先检查 `last_snapshot_generation == generation`，不等则报 `StaleSnapshot`。`element_ref` 格式为 `e<generation>-<node_id>`（`caps.rs`:46），`node_id` 是 `HtmlDocument.nodes` 的 `usize` 下标；`generation` 在 DOM/布局变更时递增。
   - CDP 侧事实：Chromium 的 `backendNodeId`（或 `DOM.getDocument` 分配的 `nodeId`）**随节点销毁/文档重载而失效，且在跨文档导航、iframe 或节点重建后与 `e<gen>-<node>` 数字无对应关系**；CDP `nodeId` 甚至只在 `DOM.getDocument`/`DOM.enable` 缓存有效期间有效（执行 `DOM.getDocument` 会刷新或要求 pushNodesByBackendIdsToFrontend 转换）。
   - 必需的适配设计：适配器内部维护每 tab 的 `HashMap<String, RefBinding>`（`RefBinding { backend_node_id: i64, document_loader_id: String, adapter_generation: u64 }`），同时维护 `node_ordinal -> backend_node_id` 以解释外部可见的 `node_id` 字段。所有外部引用数字（`node_id` 与 `element_ref` 后半段）**由适配器在生成快照/查询结果时按自己的稳定序号空间分配**，绝不把 `backendNodeId` 直接塞进 `e<gen>-<node>` 后假称跨调用不变。失效规则：
     - `Page.frameNavigated`（主 frame 或目标 frame 新文档）、`Page.navigatedWithinDocument`（hash/history 变化需单独定策略：纯 std `about`/锚点行为是否递增 generation 需核对并写死）、`DOM.documentUpdated` 或 `Inspector.targetCrashed` → 递增 `adapter_generation`、清空 `@N` 映射表（下一次 `snapshot` 重建）并把所有旧 `element_ref` 判 stale。
     - `DOM` 变更（DOM 节点增删属性变化）在纯 std 静态页面里体现为固定 `generation`；在 Chromium 里页面脚本可随时改 DOM。若脚本运行开着，仅靠 `DOM` 事件检测变异可能漏报或滞后，导致 `@N` 指向错误按钮。**在未启用脚本变更追踪前，`generation` 只能保证“最后一次适配器已知文档代际”，不能像纯 std 那样静态冻结 DOM**。这就是 `Runtime.evaluate` 或持续 DOM mutation 观察引入的风险边界。
2. **`click` 的结果分类与副作用**：纯 std `click` 非链接时返回 `result_kind="non_link_label"` 且不执行任何脚本（`ops_element.rs`:115-131）。在 Chromium 上点击按钮/非链接通常会触发 JS、表单提交、弹窗、下载或跨页导航，返回值只应在动作派发与短暂稳定窗口后如实记录 `url`/`navigated`，**无法精确给出当前 `non_link_label` 语义**；CDP 点击还可能命中遮挡浮层或触发命中测试偏移，需 `DOM.getContentQuads` 或 `DOM.getNodeForLocation` 做命中前校验（失败返回明确 `actionability` 类错误而非盲点）。
3. **`input_value` 与 `fill`/`type` 的 live value 和事件差异**：HTML `value` 属性 ≠ 当前 live `.value` 属性。纯 `DOM.getAttributes` 只读 HTML 属性，会漏掉用户输入后的值（正是仓库曾修过的 bug 类别，见 `Post_P16_Development_Plan_v1.0.md`:188 变异①）。若目标 Chromium 不支持 `DOM.getPropertyValue`，就必须用 `Runtime.evaluate`（例如只读表达式 `this.value` 的函数调用形式）或维护输入增量日志（不可靠，页面脚本可改值）。此外 `Input.insertText` 会派发真实浏览器 `input` 事件序列，而当前 `caps.rs`:52 声明 `form_js_events_dispatched=false`；路线 C 若产生 JS 事件必须在能力文档如实改标并获批准。
4. **宿主 `Runtime.evaluate` 的安全边界**：一旦使用 `Runtime.evaluate` 辅助 DOM/值/滚动操作，宿主代码就主动执行 JavaScript——即使表达式由宿主拼装，若把 selector、URL 或文本直接字符串插值进 JS 源码，恶意页面数据可造成 **JS 代码注入**（必须严格参数化 JSON 转义或使用 `Runtime.callFunctionOn` 传独立 arguments 对象，绝不字符串拼接未转义用户输入）。且路线 C 页面自身 JS 若开启，攻击面从“无 JS 纯 DOM”变为“真实脚本执行”，必须过 `ADR-JS-001` 与 OS 沙箱红线。
5. **网络出口策略旁路（最高危架构冲突）**：纯 std `BrowserSession` 的所有网络抓取经过 `HttpFetcher`（`EgressPolicy::LoopbackOnly` 默认只允许回环 http、`file://` 与 `about:`；`egress_blocked` 403；`https://` 以 `https_tls_unsupported_pure_std` 拒绝）。外部 Chromium 使用**自己的网络栈、自己的代理/DNS/Cookie/缓存与 HTTPS 栈**：一旦给它一个公网 URL（或由回环页面里的 `<img>`/`fetch`/重定向跳向公网/内网元数据 IP），它会直接发起请求，完全绕过 `HttpFetcher` 的 `LoopbackOnly`！因此：
   - 在未完成 OS 网络命名空间隔离 + Network Broker/代理强制（覆盖 DNS rebinding、重定向、WebSocket 升级）之前，路线 C **只能连接隔离的无网络命名空间环境**（或严格离线测试环境），不能把宿主回环代理当完整 SSRF 防护（代理本身若支持转发任意目标仍可被绕过，须 `--proxy-server` 强制配合直连禁用 `--no-proxy-server` 之外的所有绕过并阻断非代理出站 socket，这只能在 OS/netns 防火墙层保证）。
   - `--host-resolver-rules` 只是辅助手段，不能单独作为 SSRF 安全边界。
   - `file://` 读取、下载目录、剪贴板、摄像头/麦克风权限也需 Chromium 启动开关与 CDP 权限策略锁定（如禁用非必要权限默认拒绝），并在预研文档中保持默认公网关闭声明诚实。
6. **截图差异**：`Page.captureScreenshot` 返回 PNG/JPEG base64；纯 std 支持 `max_width` 降采样与 `highlight_refs` 彩色框线。纯 `std` 当前 `headless_png.rs` 的编码器使用 **DEFLATE stored（无压缩）块**，而 Chromium 输出的 PNG 通常含动态 Huffman 压缩的 IDAT 流。若不引入 `png`/`miniz_oxide` crate，纯 std 想解码 Chromium PNG 再画框/缩放就必须**新写完整 zlib inflate（fixed + dynamic Huffman）解码器**（约 4–8 人日 + 畸形流安全测试），否则只能不缩放/不画框或把参数组合判为不支持并诚实报错。**预研建议：未引入图像 crate 且未写 inflate 前，`ExternalCdpEngine` 对非默认 `max_width` 或 `highlight_refs=true` 返回明确 `unsupported_operation` 501（或返回原始截图尺寸并显式声明不支持这些参数，具体取舍交 ADR，绝不静默忽略）**。
7. **`find` 矩形精度与 `extract`/`snapshot` 文本规范化**：Chromium 渲染包含亚像素布局、CSS 变换、iframe、shadow DOM；CDP 给的是 CSS 像素 quad/box，跨引擎与自研 `Rect`（f32 x/y/w/h）不会数值相等。快照文本和 `refs` 列表在真实 HTML5+CSS 渲染下与自研子集必然显著不同，属于能力跃迁而非“同一引擎小重构”，所有快照基线测试都需独立引擎专属 fixture 而不是强行复用纯 std 精确字符串断言。

### 3.4 Chromium 二进制供应链（不静默下载、版本固定、来源可验）

1. **绝不静默下载**：运行时（包括池初始化、`session_create` 失败重试或错误恢复路径）**严禁**调用 HTTP 下载器拉取 Chromium 安装包，严禁复用 Playwright 式 `install chromium` 自动下载（`tests/scripts/run_all.sh` 里 `RUN_BROWSER_ORACLE=1` 分支的 `npx playwright install chromium` 仅是 oracle 显式开关下的测试工具行为，绝不能搬进生产引擎代码路径）。
2. **固定版本与人工哈希审批**：允许使用的 Chromium 构建物（官方 Chrome for Testing 固定版本离线压缩包或机构预装包）须在专门 ADR 附件/供应链清单中登记精确版本号、平台三元组、下载来源 URL（仅用于人工离线获取）、压缩包 SHA-256、解压后可执行文件相对路径与可执行文件 SHA-256；清单变更只能走人工评审 PR（如同 `Cargo.lock` 治理）。启动时校验目标可执行文件 SHA-256 与清单一致，不匹配直接拒绝启动。
3. **离线安装包与预装路径白名单**：只允许两类来源：(a) 管理员预先放入固定白名单目录的离线包（启动器按白名单绝对路径查找，不从 `PATH` 环境变量盲解析 `chrome`/`chromium`，防止当前目录或篡改 `PATH` 劫持可执行文件）；(b) 机构标准镜像预装路径（如固定 `/opt/...` 或受 ACL 保护的 Program Files 子目录）。解析后规范化路径（`std::fs::canonicalize`）并确认仍落在白名单目录前缀内。
4. **可执行文件签名校验与哈希边界**：
   - 哈希校验证明“文件字节与已审批版本一致”，但前提是**清单里的哈希本身来自可信获取且首次入库已经人工核验**（TOFU 不可当作供应链信任根）。
   - Windows 上可进一步用 Win32 FFI 调 `WinVerifyTrust`（`wintrust.dll`）验证 Authenticode 签名有效且签名主体在允许的发布者白名单内（如 Google LLC 对应签名主体）——纯 `std` 无内置 Authenticode API，需 unsafe FFI 或离线预检工具，且证书吊销在线检查在离线环境要配置离线吊销策略，预研阶段若不做 FFI 应如实记录“仅 SHA-256 白名单校验，未做实时 Authenticode 验签”。
   - Linux 官方压缩包通常无统一内核级二进制签名格式可在线验，主要靠下载包哈希/离线包 GPG 或 Sigstore 签名在**入库前离线人工核验**，运行时靠可执行文件与动态库目录整体哈希/只读挂载保护；若 Chromium 目录对运行用户可写，哈希校验后仍存在 TOCTOU 替换窗口，生产须只读挂载或由 root 持有目录。
5. **用户数据目录隔离与用后清理**：每次浏览器实例创建全新随机目录（位于受控临时根下，目录权限 0700 / Windows 当前用户独占 ACL），传入 `--user-data-dir=<绝对路径>`、`--no-first-run`、`--no-default-browser-check`、`--disable-background-networking`、`--disable-component-update`、`--disable-sync`、`--metrics-recording-only`（减少自联网行为，但不能替代出站隔离）；严禁复用用户日常 Chrome profile。关闭顺序：协议 `Browser.close` → 等待 `Child` 退出（有界超时如 5s）→ 超时则通过持有的句柄 kill 并 `wait` → **确认子进程已退出后**删除该临时目录（清理目录前再次 `canonicalize` 校验路径位于本实例专属临时根下，不跟随符号链接误删外部文件；清理失败记录告警而非忽略）。会话内存声明“重启丢失/非持久审计”的红线不变，Chromium profile 目录同样不得落盘凭证后跨任务复用（对齐 `platform-sandbox-assessment.md`:69-70 跨租户残留禁令）。

### 3.5 子进程治理与进程树回收（纯 `std` 能力与 FFI 边界）

1. **只管理自己 spawn 并持有的 `Child`**：
   - spawn 时用 `std::process::Command` 直接执行可执行文件（不经 shell，防参数注入）；`stdin` 设为 `Stdio::null()`，`stderr`/`stdout` 若用 `Stdio::piped()` **必须派线程持续 drain**（否则管道缓冲写满后 Chromium 日志阻塞卡死），不需要日志时直接 `Stdio::null()`。
   - 适配器结构体保存 `child: std::process::Child`（内部持有 OS 进程句柄），而非只保存裸 `pid: u32` 后到处 `kill(pid)`。
   - 正常关闭先发 `Browser.close` 并 `try_wait` 轮询至 deadline；超时后调 `child.kill()` + `child.wait()`。在 Windows 上 `Child` 内部保存打开时获得的进程 `HANDLE`，`kill()` 对该句柄操作，**不会**因原进程已退出、PID 被系统复用而误杀另一个新进程。Linux 上 std `Child` 仅在未 `wait` 收割前持有子进程 zombie 身份，`kill` 由 std 针对尚未回收的子进程执行；严禁自写“遍历进程表按名字杀 chrome”或 `taskkill /IM chrome.exe /F`（会杀掉用户/其他租户的浏览器，严重违反纪律）。
   - `Drop` 兜底：为进程句柄包装 RAII guard，`Drop` 中执行 best-effort 协议关闭（极短超时，注意 `Drop` 内不能长时间阻塞调用线程）→ `kill` → `wait`，防止异常 unwind 泄漏 Chromium。但若宿主进程自身被 SIGKILL/硬崩溃杀死，Rust `Drop` **不会运行**，因此单靠 `Drop` 不能保证无孤儿进程树。
2. **子进程崩溃检测**：
   - 周期或在每次派发前 `child.try_wait()` 检查是否已退出；CDP socket EOF/Close 或 `Inspector.targetCrashed` 视为引擎失效。
   - 一旦浏览器进程崩溃，所有指向该进程的 tab 适配器状态标记为失效（断开后即使未来重启 Chromium 也**不得复用旧 tab_id 继续装作同一页面**，须返回 `worker_unavailable` 503 并要求上层显式新建会话；新会话也必须显式选择引擎类型，不是静默 fallback 到纯 std）。
3. **进程树与资源限制的纯 `std` 边界（必须列明 FFI 或平台模块）**：
   - **Windows Job Object**：要把 Chromium 的 renderer/GPU/utility 子进程一网打尽（防只杀 browser 主进程后 renderer 孤儿残留），需 Win32 FFI：`CreateJobObjectW`、`SetInformationJobObject`（设置 `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`：`LimitFlags |= JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`，并按预算设置 `JobMemoryLimit`/`ProcessMemoryLimit`、`ActiveProcessLimit`）、`AssignProcessToJobObject`。纯 `std` 不提供 Job Object API。
     - 已知工程细节：`std::process::Command` 可用 `std::os::windows::process::CommandExt::creation_flags` 传 `CREATE_SUSPENDED`（纯 safe 扩展方法），但 std 返回的 `Child` 不暴露主线程 `HANDLE` 供 `ResumeThread`，因此“挂起创建→入 Job→恢复主线程”若严格要求零窗口期，需要用 `CreateProcessW` FFI 自己拿到 `PROCESS_INFORMATION`（`hProcess`/`hThread`）并 `ResumeThread`，或评估先正常 spawn 立即 `AssignProcessToJobObject`（存在短暂未受控窗口期）并在赋 Job 失败时立即 kill 子进程 fail-closed。嵌套 Job 限制（宿主已在 Job 中时子 Job 兼容性）与 Windows 版本行为须在 Win 11 实测。
   - **Linux 进程组与 cgroup**：`std::os::unix::process::CommandExt::process_group(0)` 是稳定纯 safe `std` API（设置子进程 pgid=pid），但向整个进程组发信号 `kill(-pgid, SIGKILL)` 在 `std` 中**没有公开函数**，需最小 `extern "C" { fn kill(pid: i32, sig: i32) -> i32; }` FFI（链接系统 libc 符号，不引 Cargo crate）。`setrlimit`（`RLIMIT_AS`/`RLIMIT_CPU`/`RLIMIT_NOFILE`/`RLIMIT_NPROC`）同样需 libc FFI。更可靠的是 cgroup v2：若环境已委派子 cgroup，可在 spawn 后由池把子进程 pid 写入 cgroup `cgroup.procs`，并写 `memory.max`、`pids.max`、`cpu.max`，进程退出后删除空 cgroup——但文件写入本身用 `std::fs` 就够，**前置条件是 cgroup 委派与权限就绪**（`platform-sandbox-assessment.md`:84 要求 cgroup 缺失返回 `SANDBOX_FAILURE` 拒绝 admission）。
   - 结合 :40-41 平台矩阵：Windows 上即使做了 Job Object，也只能用于开发/fixture 验证，不可据此宣称生产沙箱或打开不可信网页。

### 3.6 防静默 fallback 状态机（明确禁止运行期跨引擎切换）

引擎选择只允许发生在**会话创建时刻的显式配置解析**阶段。若请求显式指定 `engine_kind="external_cdp"` 而 Chromium 不可用/沙箱失败，则 `session_create` 直接失败并返回结构化错误；绝不自动改建成 `owned_std`。同理 `owned_std` 遇 HTTPS/TLS/JS 限制或 egress 拒绝，绝不自动升级到 CDP/Chromium。

```text
[请求进入 session_create / tab_new]
          │
          ▼
 解析显式 engine_kind（缺省 = "owned_std"；未识别的值 -> 400 invalid_argument）
          │
          ├── engine_kind="owned_std" ──► 创建 OwnedStdEngine（纯 std，零外部进程）
          │                                 ├─ 导航遇 https -> https_unsupported / https_tls_unsupported（400）
          │                                 ├─ 导航遇公网   -> egress_blocked（403）
          │                                 └─ 页面需要 JS    -> browser_evaluate 等 unsupported（不执行、不切引擎）
          │                                   （以上任何失败都留在 OwnedStdEngine 语义内报错，绝不转 CDP）
          │
          └── engine_kind="external_cdp" ──► 前置检查：授权 ADR 已签？沙箱/cgroup 可用？二进制哈希匹配？
                                              ├─ 任一前置失败 -> SANDBOX_FAILURE / 策略拒绝（fail-closed），【不创建】std 引擎顶替
                                              └─ 通过 -> spawn 受控 Child -> 建 CDP 通道
                                                         ├─ 运行正常 -> 在本 ExternalCdpEngine 内完成命令
                                                         ├─ CDP 超时 -> timeout（504，uncertain 提示，不自动重发、不切引擎）
                                                         └─ 进程崩溃/EOF/egress 拒绝/TLS 错误 -> worker_unavailable(503) 或原策略错误码
                                                                                                 │
                                                                                                 ▼
                                                                                     仅向调用方返回结构化错误；
                                                                                     由【人类/上层显式重新发起新会话请求】
                                                                                     决定是否改用其他引擎（新 session_id、新 epoch）。
```

**状态不变量**：一个 `SessionEntry` 在其生命周期内所有 tab 的引擎家族固定（或若允许会话内异构 tab，则每个 `TabEntry` 的引擎家族固定且 `tab_new` 默认继承会话引擎家族、显式跨家族新建请求单独鉴权——建议首版**会话级统一引擎家族**，更简单且避免 Cookie/事件跨引擎误解）。`capabilities` 与 `session_info` 始终如实报告实际引擎类型，绝不在 CDP 故障后悄悄跑纯 std 却继续标 `engine=external_cdp`。

---

## 4. 路线 B：第三方 crate（rustls / Boa 等）落地阻塞与 ADR 全清单

### 4.1 会被 `validate_supply_chain.py` 机器强制拦下的具体规则（精读 :130-321）

以下行号均指当前 `tests/scripts/validate_supply_chain.py`（未修改状态）：

| 校验函数与行号 | 精确代码逻辑与触发条件 | 引入 rustls / Boa / html5ever 后会发生什么 | 为什么“换个加法”也绕不过 |
|---|---|---|---|
| `EXPECTED_PACKAGES` :25-31 | 硬编码 5 个 `(name -> version)` 字典（均 `0.1.0`） | 第三方包或新增成员包不在该字典 | 不修改脚本常量就无法改变基准集合 |
| `parse_cargo_lock` :130-162 | 解析每个 `[[package]]` 块，`block["keys"]` 记录块内出现过的所有键（含 `source`、`checksum` 等）；只有 `name`/`version`/`source` 被提取值，`checksum` 值本身不读 | Cargo.lock 中出现 registry 包必然带 `source = "registry+..."` | 手删 `source` 会让 lock 文件失真且 Cargo 自身拒绝/重写，非可维护方案 |
| `validate_lockfile` :165-182（核心拦截 :174-175、:179-180） | 对每个 package 执行 `if "source" in pkg["keys"] or pkg.get("source") is not None: fail(...)`（:174-175）；随后 `if found != EXPECTED_PACKAGES: fail(...)`（:179-180） | **无论第三方 crate 是根 `[dependencies]` 直接依赖、某成员间接依赖，还是仅作为可选依赖出现在 lock 解析结果里**：只要 Cargo.lock 为其生成 `[[package]]` 且带 `source`，就在 :175 立刻 `fail`（rc=1）；即便伪造无 `source` 的块，`found` 字典也会多出非 5 包条目或版本不同，在 :180 再次 `fail` | **“Cargo.lock 含 registry 包但根 `[dependencies]` 不含会不会仍触发？”——会，且必然触发**。该循环遍历 Cargo.lock **全部 `[[package]]` 块**且不区分 workspace 成员或依赖来源，没有 `if name not in EXPECTED_PACKAGES` 的前置跳过；Cargo 解析图里的任何 crates.io 包都会写入 `source` |
| `checksum` 条目影响（:152-159,174） | `block["keys"]` 会包含 `"checksum"`，但拦截条件只查 `"source" in pkg["keys"]`，**不单独查 `checksum`** | 若某包有 `checksum` 而无 `source`（正常 Cargo registry 包不会出现这种组合），不会因 checksum 本身触发 :175；但真实 registry 包必有 `source`，仍被拦 | checksum 不是放行条件，有 checksum 救不了含 `source` 的包 |
| `validate_sbom` :185-215（:192-206、:207-213） | 要求 `schema == "aiweb-sbom/v1"`（:192）；`third_party_crates != []` 即 `fail`（:195-196）；`components` 非空且 `(name,version)` 集合 `comp_set == lock_set`（:205-206）；`workspace.workspace_package_license_declaration == 根 Cargo.toml [workspace.package].license`（:207-213） | 只改 lockfile 不改 SBOM → `comp_set != lock_set` 或 `third_party_crates` 不符失败；若把第三方包填进 `third_party_crates` → 立刻被 :196 拦下；若只把第三方包加进 `components` 而保持 `third_party_crates=[]` → 一旦 lock_set 含它们能凑齐集合，但 `third_party_crates=[]` 就变成**事实性谎报**（把第三方包伪装成 components 中的工作区包仍违反 SBOM 语义，且当前校验器 `components` 元素只查 `name`/`version` 存在而不查 `type` 字段——这是校验器实现细节，绝不是可利用的合规后门） | 必须同时由获批 ADR 改 SBOM schema/字段语义与 `validate_sbom` 逻辑，机器生成且可复算 |
| `validate_members` :218-236（:223-225、:234-235） | 读根 `Cargo.toml` `[workspace].members` 数组，**逐个**拼 `f"{member}/Cargo.toml"` 加载；成员 `package.license` 字符串或 `license.workspace=true` 的有效 license 必须等于根 license | 若为了引入 crate 把第三方源码目录加进 `workspace.members`：成员数 >5 不影响 `members` 检查本身，但 `Cargo.lock` 出现非 5 包名/路径包无 `source` 也过不了 `found != EXPECTED_PACKAGES`（:180）；且 vendor 第三方 crate 的 `license` 大多不是纯 `MIT`（Boa 系是 `Unlicense OR MIT`），会被 :235 `effective != root_license` 直接判失败 | 第三方 crate **绝不能塞进 `workspace.members`**；它们应保持外部依赖并通过 Cargo 的 source replacement / vendor 机制引入 |

### 4.2 `Cargo.toml` 查找方式核查：vendor/ 目录会不会被脚本扫描？

用户特别要求核实 `validate_supply_chain.py` 查找 `Cargo.toml` 的方式。已对全部 27 个 `validate_*.py` 检索 `Cargo.toml`/`rglob`（见 `evidence/execution_2026-12-31_p19_route_doc.md`），结论：

1. `validate_supply_chain.py` 只调用 `load_toml("Cargo.toml")`（:208，根清单）与 `load_toml(f"{member}/Cargo.toml")`（:223-225，**严格按根清单 `[workspace].members` 列出的 5 个相对目录**）。**它没有 `rglob("Cargo.toml")`、没有 `glob("**/Cargo.toml")`、也不遍历 `vendor/`**。其余 `validate_wbs_phase*.py` 中的 `Cargo.toml` 引用也全部是固定路径存在性断言（`is_file()` 检查固定相对路径，如 `apps/aiweb-headed/Cargo.toml`、`apps/aiweb-ego/Cargo.toml`），没有递归扫描所有清单的逻辑。
2. 因此，**当前 `validate_supply_chain.py` 本身不会直接误扫 `vendor/<crate>/Cargo.toml`**，也不会因 vendor 子目录里出现 `[package].license = "Unlicense OR MIT"` 而触发 `validate_members`。
3. 但是离线 vendor 仍有三个非此脚本直接触发的真实工程风险，必须在 ADR 中写清：
   - **Cargo 工作区自动成员归属**：若用 `vendor/` 目录放在仓库根下，Cargo 对工作区根目录内 path 依赖的默认成员推断规则与 `[source.crates-io] replace-with` 的 directory source 行为不同：通过 registry source replacement 解析的 vendor 包**通常不应当作 workspace path 成员**，但为避免 Cargo 报“package believes it's in a workspace when it's not”或误把 vendor 包纳入 workspace，成熟做法是在根 `Cargo.toml` 的 `[workspace]` 配置 `exclude = ["vendor/*"]`（或在 vendor 包外维持 Cargo vendor 标准布局——`cargo vendor` 生成的 vendor 目录在标准 replace-with 下工作，但仓库引入 vendor 后必须实测 `cargo metadata --offline` 与 `cargo test --offline` 确认 `workspace_members` 恰好仍为 5 个）。注意：一旦在根 `Cargo.toml` 添加 `exclude`，`validate_members`（:223-224）只读 `members` 不读 `exclude`，不受影响；但若误把 `vendor/*` 写进 `members` 会立刻同时撞 Cargo 与校验器。
   - **vendor 体积与许可证全文义务**：vendor 不仅含 Rust 源码，还含每个 crate 的 `LICENSE`/`LICENSE-MIT`/`LICENSE-APACHE`/Unicode license 文本、`.cargo-checksum.json`、部分 crate 的 C/汇编源码与测试数据。以 POC 实测规模估算：Boa 0.22（default-features=false）传递依赖 131（Windows）/135（全目标）个包（`boa_license_closure.json`），vendor 目录源码 + 多版本并存 + Windows/非 Windows 目标包（vendor 默认包含 lock 中全平台包）体积典型为**数百 MiB 级未压缩文本/源文件、上万文件**（具体体积必须在离线 vendor POC 中用 `cargo vendor` 实测记录，不凭估算入库）；html5ever 0.40.1 为 35 个第三方包（Windows 30），体量明显较小；rustls 还需连带 crypto provider（如 ring 或 aws-lc-rs 及其 C/汇编构建源码）的 vendor 与构建链评估，本次 POC 未测 rustls 具体包数，须实测后登记。
   - **源码契约测试对成员 Cargo.toml 的字符串钉住**：仓库存在 `include_str!("../Cargo.toml")` 或 `include_str!("../../../Cargo.lock")` 的测试（如 `apps/aiweb-headed/tests/headed_contract_regressions.rs`、`apps/aiweb-ego/tests/ego_contract_regressions.rs`、`apps/aiweb-ego/tests/ego_browser_3d_regressions.rs`），专门供应链 PR 需先检索并评估是否被根 `Cargo.toml`/`Cargo.lock` 改动影响，绝不可为了过测试删断言而不做替代校验。

### 4.3 许可证分支（:281-307）精读与 `:287` 双许可陷阱对第三方 crate 的真实影响

先给出一个容易被误读的结论：**当前 `validate_supply_chain.py` 没有任何逐个检查第三方 crate SPDX 许可证白名单的代码**。`license_groups`/`non_allowlisted_flagged` 那套窄 allowlist（`["Apache-2.0","BSD-2-Clause","BSD-3-Clause","ISC","MIT","Unicode-3.0"]`）来自 POC 归档脚本 `evidence/poc_dec02_dec03/license_audit.py`，不在交付校验器里。交付校验器 :281-307 只检查**根 `LICENSE` 文件文本与根 workspace 声明的 license** 的一致性：

```text
license_text = read_text("LICENSE")                     # :281
license_is_mit = "MIT License" in license_text           # :282
declared_is_plain_mit = root_license.strip() == "MIT"    # :283
declared_mentions_apache = "Apache" in root_license      # :284
apache_texts = [根目录文件名含 "APACHE" 的文件]            # :285

if license_is_mit and not declared_is_plain_mit:         # :287  <-- 分支顺序陷阱
    -> validate_mismatch_documented()                    # :289
elif not license_is_mit:
    -> fail(...)                                         # :291-292
elif declared_mentions_apache and not apache_texts:      # :293  <-- 当 LICENSE 含 MIT 且声明非纯 MIT 时永远到不了这里
    -> validate_mismatch_documented()                    # :296
else:                                                    # :298
    if declared_is_plain_mit: state = "consistent"       # :299-304
    else: fail(...)                                      # :305-306（逻辑上不可达：能进 else 必然 declared_is_plain_mit 为真）
```

- **`:287` 双许可陷阱机制**：当 `LICENSE` 是 MIT 全文（含 `"MIT License"` 子串）且根声明为 `"MIT OR Apache-2.0"`（当前现状）时，条件 `license_is_mit and not declared_is_plain_mit` 为真，直接进入 `validate_mismatch_documented()`（:289），**根本走不到 :293 检查 `apache_texts` 的分支**。即便补上了 `LICENSE-APACHE` 文件，只要声明仍非纯 `"MIT"` 且 memo 已签署，就会失败——因为 `validate_mismatch_documented()`（:245-272）硬性要求：
  - `docs/supply_chain/LICENSE_DECISION_MEMO.md` frontmatter 保持 `status: DRAFT_PENDING_OWNER_SIGNATURE`（:252）；
  - `签署：___` 与 `日期：___` 下划线行**保持空白**（:254-257，正则要求下划线后只有空白）；
  - 全文不得出现 `SIGNED`/`APPROVED`/`FINAL` 状态字样（:258-259）；
  - `LICENSE_MATRIX.md` 同时包含 `MIT OR Apache-2.0` 与 `差异`（:265-268）。
  所以若权利人选择 D-3 选项 B（保留 `MIT OR Apache-2.0` 双许可并签署备忘录），必须**同步修改 :287 分支顺序/条件**（例如先判双许可且有 Apache 文本则走双许可一致性检查，再判未收敛 mismatch），否则签署完成之日 `validate_supply_chain.py` 反而从 rc=0 变 rc=1。
- **若未来扩展许可证白名单，Unicode/BSL/Zlib/MPL 与非标准写法如何避免被误判**：由于当前脚本没有第三方 license 循环，引入第三方 crate 时若团队顺手在 `validate_sbom` 里加“license 字符串必须等于 `MIT` 或 `Apache-2.0`”这类朴素判断，就会大面积误判合法宽松许可或把可选择的 copyleft 当成强制义务。POC 归档 JSON 已实测给出的真实样例（必须支持 SPDX 表达式 AST 解析而非字符串硬匹配）：
  - `Unlicense OR MIT`（Boa 7 个 Boa 自有 crate + `memchr` 等共 10 包）：`OR` 语义下权利方可选纯 MIT 分支履行，不应因含 `Unlicense` 被判违规；
  - `Apache-2.0 OR BSL-1.0`（`ryu-js`）：可选 Apache-2.0，BSL-1.0 不是强制许可证；而纯 `BSL-1.0`（若未来单独出现）与纯 `Zlib`（`foldhash` 实测纯 `Zlib` 1 包）都是宽松非 copyleft 许可，但**不在** POC 窄 allowlist 的 6 项字符串内——`foldhash` 的纯 `Zlib` 与 Stylo 闭包里的 `Zlib` 会被字符串 allowlist 误标为风险；
  - `Unicode-3.0`（Boa 18 包、Stylo 22 包，ICU/unicode 栈常见）与 `(MIT OR Apache-2.0) AND Unicode-3.0`（`unicode-ident` 等）：`AND` 表示两个许可义务**同时适用**，不能当成 `OR` 二选一消掉 `Unicode-3.0`；若未来遇到写作 `Unicode-DFS-2016` 的旧版许可证字符串，它是 Unicode 旧许可证标识而非 `Unicode-3.0` 字符串本身，需法务确认映射关系，不能靠字符串模糊包含放行；
  - `MIT OR Apache-2.0 OR LGPL-2.1-or-later`（`r-efi`，Boa 非 Windows target 依赖，全目标 metadata 含 1 个、Windows tree 不含）：`OR` 三选一，可选 MIT 或 Apache-2.0，**不强制 LGPL**；但若解析器只看字符串里有没有 `LGPL` 就拒绝，就会误杀非 Windows 条件依赖；
  - Stylo 闭包中还存在 `MIT/Apache-2.0`、`Unlicense/MIT`、`Apache-2.0 / MIT` 等**非标准 SPDX 分隔符写法**（`stylo_license_closure.json` 的 `license_groups` 显示各 1–2 个）以及 14 个 `MPL-2.0` 包：非标准写法必须先规范化映射或要求上游修正（MPL-2.0 是弱 copyleft，涉及修改文件源码提供义务，须法务专项政策决定，不能混进宽松 OR 分支自动放行）。
  - 正确政策方向（供 ADR 评审）：用经审计的 SPDX 解析库（在 vendor/工具链内）或严格受限的 SPDX 语法解析器把表达式解析成 `OR`/`AND`/括号的布尔树，政策允许按 `OR` 分支选择满足 allowlist 的替代许可证并**记录所选分支**（生成明确的选择报告供法务复核），同时对 `AND` 的每个合取项都要求许可接受，对 `MPL-2.0` 等 copyleft 单独走显式白名单与修改披露审查，拒绝未知/无法解析的 license 字符串（fail-closed）。所有这些规则当前均未实现、未签署。

### 4.4 CI `--offline` 与离线 vendor 的真实代码事实（纠正一个容易想当然的细节）

逐文件只读核查结果（与任务直觉有出入之处如实报告）：

1. `.github/workflows/ci.yml` **没有直接写 cargo 命令**：`offline-rust-tests` job 在 :21-22 执行 `bash tests/scripts/run_all.sh`；`red-green-mutation` job 在 :44-45 执行 `python3 tests/scripts/run_red_green_gate.py`。
2. `tests/scripts/run_all.sh`（:5-7）实际执行的是 `cargo fmt --all`、`cargo test --workspace --all-targets -- --nocapture`、`cargo clippy --workspace --all-targets -- -D warnings`——**这三条命令当前都没有 `--offline` 参数**（`run_all.ps1`:5-7 同样无 `--offline`）。`ci.yml` 里 `offline-rust-tests` 只是 job 名字和 `CARGO_TARGET_DIR`/`target/ci-offline` 缓存目录名带 `offline`。同理 `tests/scripts/run_red_green_gate.py`:1476 的 cargo 调用为 `["cargo", "test", "-p", package, kind, target, "--", "--exact", test]`，也无 `--offline`（而开发计划 §9.1 与各 WP 验收条目文本约定了 `--offline`，说明这是“文档纪律”与“脚本实参”之间现存口径差）。
3. **这对路线 B 的直接后果**：如果今天把第三方 crate 加进依赖但不配 vendor，GitHub hosted runner 上的 `run_all.sh` 和 `run_red_green_gate.py` **会联网访问 crates.io 下载并可能成功编译**（GitHub runner 默认有公网），从而制造“CI 绿了说明离线/零下载没问题”的假象；而本地断网机器或未挂 `--offline` 的环境行为不可复现，也会违反零第三方红线精神。反过来，若团队把 `--offline` 加进脚本却不先 vendor 和缓存，所有 Rust 测试与红绿门禁在全新 CI runner 上立刻 100% 失败。
4. **离线 vendor 标准接线方案（仅提案，未执行）**：
   - 在专门供应链 PR 中运行受控 `cargo vendor --locked vendor/`（该命令本身在隔离构建机联网拉取并输出可审计的 `config.toml` 片段），将 `vendor/` 目录整体入库并固定 `.cargo-checksum.json`；
   - 新建仓库级 Cargo 配置（拟议位置 .cargo/config.toml，当前仓库根无 `.cargo/` 目录）：`[source.crates-io] replace-with = "vendored-sources"` 与 `[source.vendored-sources] directory = "vendor"`；若有 git 依赖（建议政策禁止一切 git 依赖，只允许 registry + vendor）需单独禁掉；
   - 同步把 `run_all.sh`/`run_all.ps1`/`run_red_green_gate.py` 的 cargo test/clippy 命令补上 `--offline`，并在 CI 红测中验证“清空 Cargo registry 缓存后断网/加 `--offline` 仍构建测试通过”。**注意**：修改 `run_all.sh`/`run_all.ps1`/`run_red_green_gate.py` 当前受计划 §4.1 27 行/98 项钉值约束（本任务未改、也不允许改这些文件），因此它们只能放进**未来经人类批准、成对更新契约测试与文档的专门供应链 PR**，绝不能混入普通功能 PR 或本 P19 文档包；
   - vendor 包自带 `Cargo.toml` 与 LICENSE 不会被当前 `validate_supply_chain.py` 误扫（§4.2 已证实只查根和 `members`），但需防止 Cargo 自身 workspace 规则或人工误加 `members` 引入干扰，并新增专门针对 `vendor/` 完整性与 SBOM 一致性核对的只读校验逻辑。

### 4.5 rustls 特有风险（区别于 Boa/html5ever）

POC 归档中**没有 rustls 的实测闭包与编译数据**（本次实测只有 Boa、html5ever、Stylo），因此以下仅为工程预研注意点、不给未测包数：
- **crypto provider 的原生代码依赖**：rustls 本身纯 Rust，但其默认/常用加密 provider（`ring` 或 `aws-lc-rs`）包含 C/汇编源码与 build.rs，Windows MSVC 构建可能需要 NASM/汇编工具或预生成汇编路径，Linux 需要 C 编译器——这会打破“纯 Rust 源码、纯 `std` 简单可复现编译”的直觉，并带来 native build 供应链面；必须在仓库外 POC 固定具体 feature/provider 后实测构建链与闭包包数。
- **根证书库来源（`ADR-TLS-001` 核心议题）**：可选 Mozilla roots（`webpki-roots`，证书数据许可条款需按选定版本核对，常涉及 MPL-2.0 的 CA 证书包元数据）或系统根证书（`rustls-native-certs` 读 OS 证书库）——两者信任根不同：用系统根证书意味着企业代理根证书也能签发受信证书，必须与现有 egress/SNI/证书校验策略联合评审。证书校验失败（过期、域名不匹配、未知颁发者、吊销策略未知）必须 fail-closed 返回错误，**绝不回退 HTTP 明文**（延续 D-2 与 `http_client.rs` 现有 `https_tls_unsupported_pure_std` 不降级原则）。

### 4.6 需要新增的 ADR / 治理决策提案清单（仅为编号提案：未起草文件、未签署）

> 以下编号**只是本文建议的编号提案**，`docs/adr/` 下目前**不存在**同名文件；本任务不创建这些 ADR 文件，也不预先撰写其结论。`release_gate.py` 的 `_check_approvals` 对任何不存在的 ADR 文件引用都会 fail-closed 拒绝（rc=4），这也从机制上防止未来有人拿本文提案编号冒充已签 ADR。

| 提案编号（未起草/未签署） | 拟定议题与必须冻结的关键条款 | 关联现有未签 ADR（`docs/adr/` 下真实存在、`ADR-*.md` 共 16 份中相关项） | 关联 DEC / POC |
|---|---|---|---|
| `ADR-SUPPLY-001`（提案） | 第三方 crate 引入与离线 vendor 政策：打破“零第三方”红线的法定条件（D-4 之外另需专门路线 ADR）；仅允许 registry 固定版本（禁 git 依赖）；`cargo vendor` 可复现生成与 `vendor/` 入库审计、体积上限与人工 review；.cargo/config.toml source replacement；CI `--offline` 强制与禁网构建验证；Cargo.lock/SBOM/`validate_supply_chain.py` 成对治理 PR 规则与 CODEOWNERS 审批矩阵 | 无直接同名文件；间接关联 `ADR-RED-004`（跨租户/隔离准则下的依赖供应链边界）与全部未签 ADR 共同遵守的“未冻结不宣称兼容”治理基线 | D-1、D-4；`DEC-13`（`docs/adr/DEC-13-freeze-package.md` 关于冻结证据充分性的自述约束） |
| `ADR-SUPPLY-002`（提案） | SBOM 与许可证闭包政策：`third_party_crates` 非空后的 SBOM schema 演进（是否仍沿用 `aiweb-sbom/v1` 还是升版）与生成工具确定性；按目标三元组与全平台 metadata 双口径列包；SPDX 表达式 `OR`/`AND` 解析与分支选择记录；宽松 allowlist 精确集合（`MIT`、`Apache-2.0`、`BSD-2/3-Clause`、`ISC`、`Zlib`、`Unicode-3.0`、可选 `Unlicense` 分支规则等由法务拍板）与 `MPL-2.0` 弱 copyleft 修改披露审查；LICENSE `:287` 双许可分支修复与 `LICENSE_DECISION_MEMO.md` 收敛顺序（先修事实基线→owner 签→机械同步） | `ADR-DD-001`（parser/DOM 组件选型影响 form read-footprint 的前置政策依赖）、`ADR-DD-010`（基准/评测预注册——组件版本锁定可比性） | D-3（LICENSE 收敛）；DEC-03 许可证闭包证据 |
| `ADR-JS-001`（提案） | JS 执行权限、超时/内存预算与 site isolation 模型：是否允许页面脚本执行、是否允许宿主 `Runtime.evaluate`；每会话/每 realm 独立 OS 进程或受限 worker 边界；CPU 墙钟/指令预算、堆内存上限、dom 节点数与深度上限；跨 realm/Context 禁止传原始 JS 句柄（只传序列化 DTO）；微任务/宏任务顺序冻结 oracle（含 `PromiseJob` vs `GenericJob` 规则）；DOM 变更后 ref/generation 失效规则；无 JS 能力位 `javascript_supported` 与 `browser_evaluate` 暴露矩阵 | `ADR-RED-001`（事件循环/微任务所有权）、`ADR-RED-002`（state vector / CAS locator 在动态 DOM 下的语义）、`ADR-RED-003`（页面网络副作用）、`ADR-RED-004`（Site Lock / Origin 隔离与跨租户进程复用禁令）、`ADR-DD-001`（read-footprint）、`ADR-DD-002`（effect permit fencing）、`ADR-DD-004`（frame snapshot 一致性）、`ADR-DD-005`（actionability 矩阵）、`ADR-DD-006`（action status）、`ADR-DD-007`（event cursor）、`ADR-DD-008`（clock lease） | DEC-02（Boa POC）、DEC-04/DEC-10（沙箱与公网默认关闭） |
| `ADR-TLS-001`（提案） | TLS（rustls 候选）根证书库来源（OS 根 vs webpki-roots vs 显式固定企业 CA）、根证书更新机制、证书/主机名/SNI 校验策略、吊销/CT 立场、证书或握手机制失败一律 fail-closed 绝不回退 HTTP 明文、rustls crypto provider（ring / aws-lc-rs）原生编译与 vendor 审计边界、与 `EgressPolicy` / Network Broker / `EffectPermit` 的一致性校验 | `ADR-RED-003`（页面网络副作用与出口权限）、`ADR-RED-004`（跨源响应隔离与客户端身份绑定）、`ADR-DD-002`（effect permit fencing）、`ADR-DD-003`（fetch / CORS / cache 隔离） | D-1 路线 B；DEC-10 公网开放前置 |

未在提案表中关联的其余现有 `ADR-*.md` 文件：`ADR-DD-009-composite-fk-ipc-backpressure.md`（若 JS/CDP IPC 与事件流接复合外键背压也会相关，可在正式起草 ADR-JS-001 时补链）。全部 16 份现有 `docs/adr/ADR-*.md` 当前均为未签草案，任何一份都不能被本文引用当作已获批依据。

---

## 5. P17 仓库外隔离 POC 实测证据对本决策的约束

> 数据来源严格取自本 worktree 已归档的 `evidence/poc_dec02_dec03/`。路径勘误说明：任务提示中提到的 `stylo_tree.txt` 与 `stylo_license_closure.json` 同级只是简写，仓库内真实路径是 `evidence/poc_dec02_dec03/logs/stylo_tree.txt`（依赖树文本）和 `evidence/poc_dec02_dec03/stylo_license_closure.json`（许可证闭包 JSON）；其余 Boa/HTML 报告与 JSON 均在 `evidence/poc_dec02_dec03/` 根下。POC 原始实验在仓库外 `F:/XINGTIAN_poc/` 完成（报告 §1/:12），交付仓 `Cargo.toml`/`Cargo.lock`/`SBOM.json` 在 POC 前后哈希完全一致（`POC_REPORT_DEC02_DEC03.md` §7 :317-325）。

### 5.1 Boa 0.22（`default-features = false`）实测结论与工程硬约束

数据核对自 `evidence/poc_dec02_dec03/boa_results.json`、`boa_license_closure.json` 与 `POC_REPORT_DEC02_DEC03.md` §3（:58-152）。实验机 Windows 11、Rust 1.100.1，性能口径全部为 **`cargo build` dev profile（debug/unoptimized）且非独占机器**（报告 :30,:357）：

1. **循环预算中断有效但默认关闭、且按次数非墙钟**：
   - 设置 `set_loop_iteration_limit(10_000)` 后 `while(true){}` 在 **4.72 ms**（JSON 精确值 `elapsed_ms=4.7173`）抛 `RuntimeLimitError`；该错误是 Boa 内部 `EngineError`（`engine_error=true`），**JS `try/catch` 吞不掉**（`js_try_catch_result` 返回 Err，`try` 内计数器未执行 catch 块），且中断后同 Context 执行 `40+2` 与后续表达式均正常恢复（`after_eval="42"`、`after_tc_health="42"`）。
   - **默认配置循环上限为 `u64::MAX`（等于无上限）**：不设限制的子进程不自行中断，由父进程外部超时在 **2043.312 ms**（约 2.04s）kill（`default_limit_child_timed_out_killed=true`）。若引入 Boa，宿主必须**显式**配置循环与递归上限。
   - 次数预算存在 +1 边界：循环上限 50,000 调 host 实测调用 **50,001** 次（`host_loop_calls=50001`）；`0.22.0` **没有**生产可用墙钟限制 API（`instructions_remaining` 指令预算仅在 `fuzz` feature 下编译可用，报告 :68 明确不作为生产方案）；`for(let i=0;i<1e8;i++)` 在循环上限 50,000 下于 **89.59 ms**（`cpu_loop_ms=89.5863`）中断，事后 Context 正常。
2. **跨 Context 原始 `JsValue` 桥接泄漏已实证（路线 B 若用 Boa 的头号禁条）**：
   - 默认两个独立 Context 的全局隔离通过（`B_DEFAULT_GLOBAL_ISOLATION=undefined|undefined`），但宿主一旦把 Context A 的原始句柄经 `register_global_property` 注入 B（`raw_handle_bridge_closure_leak=true`、`raw_handle_object_shared=true`、`raw_handle_arraybuffer_shared=true`）：
     - A 闭包在 B 中被调用返回 `A_SECRET`（`FOREIGN_CLOSURE_RETURN_IN_B=A_SECRET`），闭包携带 A 的环境；
     - B 对注入数组 `items.push(3)` 直接改共享对象图，且 `__foreignObj instanceof B.Object` 为 `false`（原型跨 realm 串味）；
     - B 写 `Uint8Array` 第 0 字节为 65，A 读同一 `ArrayBuffer` 立刻读到 65（跨 Context 共享底层内存）。
   - **工程约束**：多会话/多 realm 若引入 Boa，**禁止在 Context 之间传递或共享任何原始 `JsValue`/`JsObject`/`JsArrayBuffer` 句柄**；跨边界只传标量与序列化 JSON 基本数据，在目标 Context 内用该 Realm 自己的 intrinsics（如 `ObjectInitializer`）重建包装对象；每个会话/隔离域使用独立 Context（且不可信脚本按详细设计要求放独立受限 OS 进程），桥接通信层对 DTO 做深拷贝与类型/大小校验，并配置红测断言跨 Context 注入路径在类型层面根本不存在。
3. **原生 Rust host 函数内部死循环/sleep 不受 JS 循环预算约束**：
   - JS 死循环里反复调 host `while(true){ __host_query('#main'); }` 能被 loop limit 在约 **201.81 ms**（`host_loop_ms=201.8058`）中断（因为每次 host 调用返回后 JS 循环计数继续累加，调用 50,001 次）；JS 调 host 单次 sleep `6×200ms` 实测耗时 **1202.74 ms**（`host_sleep_6x200ms_loop_ms=1202.7353`）不被中断；原生 host 函数内部 Rust `loop{}` 自旋在 loop limit=1000 下**完全不被 Boa 中断**，由外部父进程在 **1286.89 ms** 强制 kill。
   - 单次 `'x'.repeat(16Mi)`（默认循环限制放开时）耗时 **954.50 ms** 并伴随大内存分配（报告 :68）；进程历史峰值 RSS 从起始 **5.684 MiB** 抬升至 **415.832 MiB**（`rss_end_peak_mib`），套件结束当前 RSS 回落至 **18.996 MiB**。Boa `RuntimeLimits` **没有内存预算**。
   - **工程约束**：单靠 Boa `RuntimeLimits` 防不住 host hang 或内存 DoS。所有 host 调用必须非阻塞或自带严格短 deadline，不得在持锁 host 调用里做不可取消慢 IO；不可信 JS 必须在独立受限 OS worker 进程中执行，由宿主进程外部墙钟看门狗超时直接 kill worker 进程（同线程卡住时宿主连 `drop` Context 的机会都没有），并以 cgroup/Job Object/rlimit 限制内存。
4. **Rust panic 必须 `catch_unwind` 遏制**：宿主 `panic!` 穿透 JS `try/catch`（不包 `catch_unwind` 时红测子进程以 **rc=101** 逃逸）；包裹 `catch_unwind` 后成功截获，且 Context A 后续 `7*6=42`、新 Context B `8*8=64` 均健康（`ctx_a_after_panic="42"`、`fresh_b_after_panic="64"`）。所有 `NativeFunction`/DOM host 入口必须强制 `catch_unwind(AssertUnwindSafe(...))` 包裹并把 panic 映射为固定 JS 错误或销毁 Context，防跨 FFI/宿主边界崩溃传播（注意生产若编 panic=abort 则 `catch_unwind` 无效，须核对 release profile panic 策略）。
5. **事件循环与微任务真实陷阱**：Boa `Context::default()` 不含 `queueMicrotask`/`setTimeout`/`document`/`window`（报告 :73）；`ctx.eval` 返回时不会自动 drain Promise job（:74）。只有宿主把回调封装为 `PromiseJob::with_realm` 经 `ctx.enqueue_job` 入 Promise 队列，两个 fixture 才与草案 ES FIFO oracle 一致；若误用 `GenericJob` 实现 `queueMicrotask`，`SimpleJobExecutor` 先 drain promise_jobs 再 drain generic_jobs，实测乱序为 `s|p1|p2|g1`（`generic_job_trap_order`）。且 `frozen_upstream_oracle_installed=false`、`ADR-RED-001` 未冻结、`AgentLoop` 未与 Boa 接线（报告 :79）。
6. **冷启动与吞吐口径（debug，禁止当 release 指标引用）**（`boa_results.json`，n=40）：
   - 纯建 Context（`Context::builder().build()` 后 drop）：p50 **1248.6 µs**（约 1.25 ms）、p95 **1898.6 µs**（约 1.90 ms）、min 1116.2 µs、max 2219.7 µs；
   - 建 Context + eval `1+1`：p50 **6563.5 µs**（约 6.56 ms）、p95 **9700.0 µs**（约 9.70 ms）——含脚本 parse/bytecode 编译，debug 无优化导致 p50 约为纯建 Context 的 5.3 倍；
   - JSON 往返（37,791 B 固定 1000 对象 payload，每轮 10 次 stringify(parse(x)) 含 IIFE 重 eval 编译，20 轮）：**1.0172 MiB/s**（debug 口径）。
   - 独立 target 目录约 677 MiB，debug 可执行文件约 15.0 MiB（15,685,632 B）。所有性能与 RSS 结论必须补 release 多轮独占基准后才能进 ADR 门槛。
7. **依赖规模与许可证闭包对 SBOM/校验器的影响**（`boa_license_closure.json` 与报告 :98-123）：
   - 全平台 `cargo metadata` 第三方唯一 `name@version` **135 个**（唯一 crate 名 133，含根包 136 条 package 记录）；Windows `x86_64-pc-windows-msvc` `cargo tree` 第三方 **131 个**（差异为非 Windows target 专属的 `libc`/`num_threads`/`r-efi`/`redox_syscall` 等过滤）；第三方 `license` 字段缺失数 0。
   - 许可证分布（135 包）：`MIT OR Apache-2.0` 64、`Apache-2.0 OR MIT` 19、`Unicode-3.0` 18、`MIT` 16、`Unlicense OR MIT` 10、`BSD-3-Clause OR MIT OR Apache-2.0` 2、`Zlib OR Apache-2.0 OR MIT` 2、`(MIT OR Apache-2.0) AND Unicode-3.0` 1、`Zlib` 1（`foldhash`）、`Apache-2.0 OR BSL-1.0` 1（`ryu-js`）、`MIT OR Apache-2.0 OR LGPL-2.1-or-later` 1（`r-efi`，非 Windows target，OR 三选一可选 MIT/Apache，不强制 LGPL）。
   - POC 脚本窄 allowlist（6 项字符串：`Apache-2.0,BSD-2-Clause,BSD-3-Clause,ISC,MIT,Unicode-3.0`）严格口径下标出 **15 个 `non_allowlisted_flagged` 包**（`non_allowlisted_flagged_count=15`），**没有强制 `MPL/GPL/LGPL-only` 依赖**（Boa 默认 features 关闭后）。这些 135（或 Windows 131）个包全部会写入 `Cargo.lock` 并带 `source`，直接把 `validate_supply_chain.py` 的 5 包/0 source 与 SBOM `third_party_crates=[]` 击穿；`Unlicense OR MIT` 与 `Unicode-3.0` 等若遇上朴素字符串白名单扩展会再踩 §4.3 的误判坑。

### 5.2 html5ever 0.40.1 与 Stylo 0.26.0 实测/只读约束

#### html5ever 0.40.1（数据核对自 `html_cases_results.json`、`html_license_closure.json`、报告 §4）

1. **畸形 HTML 树差异**：18 个用例 html5ever 与自研解析器均 **0 panic**（`html5ever_panics=0`、`self_parser_panics=0`），trait 互换编译检查 `trait_swap_compile="PASS"`；但**整树完全一致率 0%（0/18，`exact_full_tree_match_rate=0.0`）**，**body 子树完全一致率 27.78%（5/18，`body_fragment_exact_match_rate=0.277778`，`body_fragment_exact_matches=5`）**，整树平均 `tag_f1=0.55873`、`edge_f1=0.461047`（报告 :166 指出整树 F1 受隐式 `html/head/body` 骨架拉低）。5 个 body 一致的用例是 H03（`<p>` 自动闭合）、H07（重复属性首值优先）、H13（`<li>` 闭合）、H16（游离 `<`）、H18（未闭合标签截断）；adoption agency（`<b><i>` 交叉闭合）、foster parenting（`<table>` 内 `<div>`/游离文本/`<select>` 被移到 table 前）、隐式 `<tbody>`、嵌套 `<a>` 拆分、嵌套 `<form>` 忽略、`<div/>` 非 void 不自闭合、named entity（`&copy;`→`©`、`&nbsp;`→U+00A0 而非自研 ASCII 空格）均产生结构差异。`geometry_oracle_status` 保持 `"partial_oracle_not_installed"`，**没有几何/布局兼容性证据**。
2. **许可证与包数**：html5ever 0.40.1 自身 `MIT OR Apache-2.0`；第三方全目标 **35** 个、Windows 目标 **30** 个包，无 MPL/GPL/LGPL，仅 `memchr` 的 `Unlicense OR MIT`（1 包）不在窄字符串 allowlist 内（可选 MIT），相比 Boa 闭包小得多、许可证更干净。
3. **`markup5ever_rcdom` 非生产声明与 DOM 模型替换成本**：
   - POC 用的 `markup5ever_rcdom` 实际解析版本是 `0.40.1+unofficial`（比 html5ever 0.40.1 晚近 2 个月发布，且无 `0.40.0` 版本）。其 crate 根文档 `lib.rs:10-21` 明确声明不受 html5ever 项目支持（“not supported, nor published by the html5ever project”）、**不是生产质量 DOM、未针对恶意或复杂输入 fuzz**（“It is not intended to be a production-quality DOM implementation, and has not been fuzzed or tested against arbitrary, malicious, or nontrivial inputs”）并警告“don't build a web browser using it”（报告 :208 引述）。
   - `BrowserSession` 直接持有具体 `doc: HtmlDocument`（`Vec<DomNode>` arena、`NodeId=usize` 索引、`parent`/`children`、`layout.rs` 与 `css.rs` 直接遍历该结构）。若把 `RcDom` 的 `Rc<RefCell<Node>>` + 弱父指针树直接塞进生产，不仅违背上游安全声明，还带来非 `Send`、借用冲突 panic 面以及 `NodeId` 映射重建。
   - **正确路线**：直接实现 `html5ever` 的 `TreeSink` 输出自有 `HtmlDocument` arena（或等价受控 arena）。实测 `markup5ever 0.40.0` 的 `TreeSink` 共 **25 个方法，其中 16 个无默认实现必须实现**（`finish`、`parse_error`、`get_document`、`create_element`、`create_comment`、`create_pi`、`append`、`append_based_on_parent_node`、`append_doctype_to_document`、`get_template_contents`、`same_node`、`set_quirks_mode`、`append_before_sibling`、`add_attrs_if_missing`、`remove_from_parent`、`reparent_children`），必须正确处理 adoption agency 的 reparent/remove 与 `template_contents`/namespace/quirks；并须在 sink 内重建自研现有的资源上限（自研 `html.rs` 有 `MAX_DOM_NODES=50_000`、`MAX_DEPTH=512`、`MAX_INPUT_BYTES=4 MiB`，html5ever sink 不会替你限制节点数）。估算原型 3–5 人日、含 quirks/template/namespace/快照回归对齐 2–4 人周（报告 :209 工程估算，非已测事实）。
   - **ref 与 CSS 连锁反应**：插入隐式 `<tbody>` 使 `table > tr` 子代选择器由匹配变失配；foster parenting 改变祖先链和盒包含块；嵌套 `<a>` 拆分改变 links 数量与顺序，而 `@n` 是按布局后 interactive entries 顺序临时编号（`browser.rs`:729），因此所有旧 fixture 的 `@1/@2` 映射与 CSS 选择器命中都会漂移；还需核对 `css.rs` 默认样式表是否为隐式 `tbody`（`display:table-row-group`）补齐样式，否则布局误排。维护速率上 html5ever 为 0.x，约 14 个月 6 个 minor 系列（0.35→0.40），且有 `0.36.0`、`0.32.0` 被 yanked 的历史，升级需锁 minor。

#### Stylo 0.26.0（只读 metadata/tree，未编译；核对自 `stylo_license_closure.json`、`logs/stylo_tree.txt`、报告 §4.6）

- 版本 `0.26.0`（2026-12-14 发布），自身许可证 **`MPL-2.0`**；只做了 `cargo search`/`cargo metadata`/`cargo tree` 和 crates.io API 查询，**未执行 `cargo build`**。
- **未全量编译的原因**（报告 :236-237）：依赖体量大、Servo 耦合深，编写 `stylo_dom`/`TElement` 适配器属重量级 spike，且实验时共享机器上并行 Agent 任务与先前 Boa/html5ever 两个依赖树同时编译已因争用 CPU 和 cargo cache lock 阻塞数分钟，超出限时 POC 合理预算。故 Stylo **没有任何运行期 CSS/布局性能、RSS 或红绿测试证据**。
- 只读规模数字（`stylo_license_closure.json`）：`packages_in_metadata_including_root=143`，第三方唯一 `name@version` **142**（唯一 crate 名 140）；`stylo` 直接依赖 **58 个条目 = 52 个 normal 直接依赖 + 6 个 build 依赖**（报告 :244）；带 `custom-build` 的包约 22 个；`links = "servo_style_crate"`。
- MPL-2.0 闭包：`MPL-2.0` 共 **14 个**包（`app_units`、`cssparser`、`cssparser-macros`、`dtoa-short`、`selectors`、`stylo`、`stylo_atoms`、`stylo_derive`、`stylo_dom`、`stylo_static_prefs`、`stylo_traits`、`to_shmem`、`to_shmem_derive`、`uluru`）；许可证分布还含 `MIT OR Apache-2.0` 65、`Unicode-3.0` 22、`MIT` 21、`Apache-2.0 OR MIT` 10，以及 `MIT/Apache-2.0` 2、`Unlicense OR MIT` 2、`Unlicense/MIT` 2、`Zlib` 1 等；`non_allowlisted_flagged_count=19`（非窄 allowlist 项，主要由 MPL-2.0 与斜杠非标准写法等贡献）。default `servo` feature 解析图中未出现 `bindgen`/`clang`，但 `gecko` feature 会拉入 `bindgen`/`mozbuild`/Gecko 绑定风险，报告明确不夸大为默认必然需要 libclang。
- 维护速率与能力边界错配：`0.20.0`（2026-08-04）到 `0.26.0`（2026-12-14）约 **4.4 个月内 6 个新 minor**（0.20→0.26 共 6 次递增，平均约 3 周一次破坏性 minor bump）。**Stylo 只是 CSS style system，不是 HTML 解析器，也不含完整 layout/box tree/几何引擎**；接入仍需另配 HTML parser 和 layout 引擎，并要把 DOM 适配成 `selectors`/`stylo_dom`/`servo_arc`/`to_shmem`/`rayon` 并行样式模型，与当前纯 `std` 非线程安全 `Vec<DomNode>` 模型冲突显著。

### 5.3 六维评估汇总与代理建议（对应 POC 报告 §5 六维模板）

下表严格使用 `docs/assessment/DEC-02-03-poc-protocol.md` §5（:109-118）规定的六个维度名称；结论栏均沿用 POC 报告的**代理草案建议**，非委员会结论：

| 候选 | 兼容性 | 安全性 | 资源效率 | Playwright Bridge | 测试覆盖 | Agent 信任边界 | 综合代理建议 |
|---|---|---|---|---|---|---|---|
| **Boa 0.22.0**（default-features=false） | 草案差分明显、未达冻结兼容（退回补证/维持未冻结）：无内建 `document`/`window`/`queueMicrotask`/`setTimeout`；GenericJob 误用导致微任务乱序；`RuntimeLimitError` 不是普通可 catch JS 异常；`ADR-RED-001` 未冻结 | 同进程不可信沙箱不满足（退回补证）：原始 `JsValue` 跨 Context 泄漏闭包秘密与 ArrayBuffer、host hang 穿透预算、无墙钟/内存预算、峰值 RSS 415.832 MiB；须 OS 进程隔离 | debug 下偏高且缺 release 数据（补 release 基准）：冷启动 p50 1248.6 µs、build+eval p50 6563.5 µs、JSON 1.0172 MiB/s、131/135 包 | 支持矩阵维持 `UNSUPPORTED`：脚本改 DOM 后 `@N` ref 必须绑定 `document_epoch`/`generation` fail-closed，未跑 Locator fixture | POC 内 4 红（rc=101）+ 绿（rc=0）可复现但未入交付 `test_registry`，缺 Timer/macrotask 交错与冻结 oracle | 未放宽权限、未改 manifest（维持未冻结）：JS 执行不自动授予 DOM/网络/文件权限 | **退回补证（当前不可冻结，维持 DEC-02 未冻结）** |
| **html5ever 0.40.1**（仅 parser，生产须自写 `TreeSink`） | 规范 HTML5 错误恢复优于自研子集但与现有 fixture 差分大（退回补证/维持未冻结）：整树 0%、body 27.78%（5/18）；未跑 html5lib-tests/WPT 官方语料 | 解析器 18 例 0 panic、35/30 包无 MPL/GPL；但 `markup5ever_rcdom` 不可作生产 DOM，且 sink 需重建节点数/深度/编码嗅探上限（退回补证） | 依赖与 exe 体量较小（35/30 包，debug exe 约 1.71 MiB），但未测大文档峰值 RSS/深嵌套栈安全与 release 吞吐 | 影响显著：隐式 `tbody` 破坏 `table > tr`、foster parenting 改变祖先链、`@n` 顺序漂移（支持矩阵维持 `UNSUPPORTED`） | 结构差分与 trait 编译红测可复现，但 geometry oracle 仍 `partial_oracle_not_installed`，缺官方大规模语料与入库 | 未改 `CapabilityManifest`、未放开网络/脚本能力（维持未冻结） | **退回补证（值得进入 ADR 预备研究，但当前不得冻结；不采用 rcdom 作生产 DOM）** |
| **Stylo 0.26.0**（仅只读，未编译） | 未做编译或 CSS 属性差分，且 Stylo 本身不含 HTML parser 与完整 layout/geometry（维持未冻结） | 未做运行时攻击面测试；142 第三方包、22 custom-build、`rayon`/`to_shmem` 增加审计面；14 个 MPL-2.0 包需法务审查（维持未冻结） | 静态成本明确偏高（142 包、52 normal+6 build、4.4 个月 6 minor）；运行时性能/RSS 未测（本周期不做全量编译 spike） | 无直接桥接证据；无 layout/geometry 配合时单独 computed style 易造成可见性失真（维持 `UNSUPPORTED`） | 未运行任何 Stylo 代码红绿测试，不满足协议五维证据通过判据（维持未冻结） | 未进交付依赖图、未生成任何能力声明（维持未冻结） | **维持未冻结（本周期不建议集成/不做全量编译 spike）** |

**对路线 B/C 决策的综合含义**：
1. 隔离 POC 证据**不支持**现在把路线 B 或路线 C 提升为 P17–P19 主线或冻结任何 DEC。路线 A（纯 `std`）仍是当前交付唯一现实主线；P20 若委员会不准备投入上述治理与沙箱长程成本，P20-B 是更稳健的延续方向。
2. **若人类委员会未来仍要推进路线 B 的最小可行下一步**（全部限定在**交付 workspace 之外的独立目录/仓库外 worktree POC**，交付仓零依赖红线保持不动）：
   - 先由人类完成 LICENSE 收敛（D-3）并在法务层面预审 `ADR-SUPPLY-001`/`002` 的 SPDX 与 vendor 政策草案（仅签署政策方向，不改交付 Cargo）；
   - 在仓库外独立 Cargo 项目做 **Boa OS worker 进程隔离原型**：跨进程只传序列化 JSON DTO（类型系统层面删除一切跨 Context `JsValue` 传递 API）、worker 外置墙钟 deadline + kill、Windows Job Object / Linux cgroup+process group 内存与 CPU 硬限额、全部 host 调用 `catch_unwind` + 非阻塞预算、`PromiseJob` 统一微任务队列 + 自建冻结事件顺序 oracle；跑通原 POC 4 红测的“进程外版”并新增 host hang 进程级恢复测试；
   - 在仓库外独立项目做 **html5ever 自有 `TreeSink` 原型**（禁止把 `markup5ever_rcdom` 放进生产候选路径）：直接输出与现有 `HtmlDocument` 兼容或明确版本化的 arena，保留节点数/深度/字节上限，跑 html5lib-tests 子集并冻结迁移目标 oracle，量化 `css.rs`/`layout.rs`/`@n` ref 迁移影响；geometry oracle 未安装前继续标 `partial_oracle_not_installed`；
   - 若目标含 HTTPS，另起仓库外 rustls 固定 feature/provider 闭包与离线 `cargo vendor` POC，实测包数、许可证闭包、native build 依赖（NASM/C 编译器）和 vendor 目录字节体积，并出 release profile 独占多轮 Boa 性能/RSS 基线。以上全部产出后，才可把正式 ADR 草案连同 `ADR-RED-001`/`ADR-DD-001` 补证包提交人类委员会表决。
3. **若人类委员会未来仍要推进路线 C 的最小可行下一步**（同样先限定仓库外 POC，不进交付 workspace）：
   - 先在 Linux 隔离 VM（符合 `platform-sandbox-assessment.md` Linux 唯一沙箱目标定位）搭建最小沙箱 Chromium 启动器：固定 Chromium 版本与离线包/可执行文件 SHA-256 白名单、全新隔离 `user-data-dir`、net namespace + 强制 Network Broker/egress（验证公网/内网元数据/重定向/DNS rebinding 出站全部被拦）、进程树回收（cgroup v2 `memory.max`/`pids.max` + process group 清理，Windows Job Object 仅在非不可信 fixture 开发环境验证）；
   - 在仓库外最小 Rust harness 里实现纯 `std` RFC 6455 WebSocket 客户端（含新写 SHA-1 + RFC 官方向量测试、masked 帧、分片重组 64 MiB 上限与消息级 deadline、CSPRNG 来源审查）与 CDP id/`sessionId` pump 同步桥（测超时后迟到响应不串话、进程崩溃全部 pending 立即唤醒 503）；
   - 用 5–8 个高价值 op（`navigate`/`snapshot`/`click`/`fill`/`input_value`/`screenshot`/`back`/`events`）做**如实差异报告**（特别是 `ref↔backendNodeId` 代际表、`input_value` 不用 evaluate 是否可读 live value、`scroll` 无 evaluate 的 wheel 模拟精度、`screenshot` 无 inflate 时的参数子集），并红测证明“沙箱启动失败 / egress 拒绝 / Chromium 崩溃时绝不自动切回纯 std 引擎”。完成这些且安全负责人书面确认后，才值得起草正式路线 C ADR 进入人类签署流程。

---

## 6. 人类委员会一页式 Go/No-Go 决策核对表

> 使用规则：任何路线 B 或路线 C 的正式立项（进入交付依赖图或交付生产二进制）都必须把下表每一行从当前 **No-Go** 状态推进为可核验的 **Go**。本表当前整体结论：**路线 B = No-Go（维持 POC 退回补证/未冻结）；路线 C = No-Go（不在 P17–P19 实现，仅预研）；默认继续路线 A（或 P20 的 P20-B）**。表中 `release_gate.py` 独立保持其自身语义，核对表通过不等于 `release_gate` 放行。

| # | 核对项 | 必须出示的可核验证据（缺一不可） | 当前状态与阻断原因 | 适用路线 |
|---|---|---|---|---|
| 1 | **供应链与路线 ADR 人类签署** | 路线 ADR（含 `ADR-SUPPLY-001`/`ADR-SUPPLY-002` 或路线 C 专项 ADR）由法定角色真人签署，状态移除 `DRAFT_PENDING_SIGNATURE`、签署栏非空；`docs/adr/` 相关上游未签 ADR（至少 `ADR-RED-001`、`ADR-RED-004`、`ADR-DD-001` 等直接阻断项）已明确签署或书面解除阻断路径；本文所有“提案”编号已替换为真实已签文件 | **No-Go**：本文未签，16 份现有 `ADR-*.md` 全部 `DRAFT_PENDING_SIGNATURE`，`ADR-SUPPLY-*`/`ADR-JS-001`/`ADR-TLS-001` 仅为编号提案未起草 | B / C |
| 2 | **LICENSE 收敛与 `:287` 分支陷阱闭环** | `LICENSE_DECISION_MEMO.md` 事实基线修正（5 包口径）后由权利人签署；若选纯 MIT，根 `Cargo.toml`/`SBOM.json`/`LICENSE_MATRIX.md` 同步后 `validate_supply_chain.py` 达 `license_consistency=consistent`；若选双许可，已补 Apache 许可全文且 `validate_supply_chain.py` :287 分支顺序已修复并实测签署后 rc=0 | **No-Go**：根 `LICENSE` 为 MIT 而 `Cargo.toml` 为 `MIT OR Apache-2.0`，备忘录仍 `DRAFT_PENDING_OWNER_SIGNATURE` | B（C 若改工作区许可相关文件同样适用） |
| 3 | **离线 vendor 与 CI `--offline` 实证**（路线 B） | 受控 `cargo vendor --locked` 入库并通过校验；.cargo/config.toml source replacement 生效；`cargo metadata --offline` 的 `workspace_members` 仍为 5 个业务包（vendor 不混入 workspace members）；`run_all.sh`/`run_all.ps1`/`run_red_green_gate.py` 补 `--offline` 且相关契约测试与 `run_all` 行规则经专门治理 PR 同步；在清空 Cargo registry 缓存 + 断网/网络拦截环境下全新 CI 跑 Rust 测试与红绿门禁全绿 | **No-Go**：无 `vendor/`、无 .cargo/config.toml，`run_all.sh`/`run_red_green_gate.py` 当前命令未带 `--offline` | B |
| 4 | **SBOM 生成与许可证闭包工具入库** | 机器可复现生成 `docs/supply_chain/SBOM.json`（含全部第三方包精确 `name@version`/source 哈希/所选 license 分支），`validate_supply_chain.py` 改为校验真实第三方闭包而非硬编码空数组，并配负样本测试（篡改版本、漏包、未知 license、MPL 未审项均 rc≠0）；SPDX `OR`/`AND` 解析正确处理 `Unlicense OR MIT`、`Unicode-3.0`、`Zlib`、`BSL-1.0` 可选分支与 `r-efi` 的 `OR` LGPL 分支；法务书面确认 `MPL-2.0`（若含 Stylo）政策 | **No-Go**：`third_party_crates=[]`、lock 5 包，无第三方 SPDX 解析/闭包校验器 | B |
| 5 | **沙箱、egress 与“无静默回退”红绿测试** | Linux x86_64 原生沙箱（namespace/seccomp/cgroup v2/capability drop）实跑证据；未授权公网 URL、DNS rebinding、redirect 跳私网/loopback、子资源/WebSocket 出站 100% 拒绝且由 Broker/egress 强制；红测故意注入：沙箱创建失败、策略加载失败、cgroup 不可用、Chromium spawn 失败/中途崩溃、Boa worker 超时——断言返回 `SANDBOX_FAILURE`/结构化拒绝或原错误码，且**替代引擎实例创建数为 0**（引用 `platform-sandbox-assessment.md`:91） | **No-Go**：当前 `sandbox_available: false`（Windows 实测主机非 Linux，`platform-sandbox-assessment.md` §6），无沙箱与跨引擎防回退实现 | B / C |
| 6 | **跨 realm/Context 与宿主边界隔离红测**（路线 B 含 JS 或路线 C 开 JS） | 跨 Context 原始 `JsValue` 传递 API 在类型层禁用、跨 realm 污染红测转绿；所有 host 函数 `catch_unwind` 包裹（panic 逃逸红测 rc 非零→修复后绿）；host 内部死循环被外部进程 watchdog 在预算内杀死且不影响其他会话；堆/RSS 超预算由 OS 限制拦截而非宿主 OOM | **No-Go**：Boa POC 已实测原始句柄泄漏、host hang 与 panic 逃逸三类红证据，OS 进程隔离层未实现 | B（JS）/ C（开 JS） |
| 7 | **引擎崩溃恢复与 CDP 传输韧性测试**（路线 C） | Chromium 进程被外部强杀后：在途请求立即收到 `worker_unavailable`（不空等满 30s），后续调用明确失败不自动重启顶替；迟到 CDP 响应在超时后到达不串话；分片大消息超 64 MiB/非 UTF-8/服务端 masked/非法控制帧/伪造 Accept 均拒绝；进程树（含 renderer/gpu 子进程）关闭后无孤儿（Job Object 或 cgroup/pgid 验证）；只 kill 自己持有的 `Child`，外来同名 Chromium 进程存活验证通过 | **No-Go**：当前无 CDP 客户端、无子进程治理代码 | C |
| 8 | **DOM/ref/handoff/表单语义契约对齐** | 同一套池契约测试在目标引擎适配器上跑通或差异项经 ADR 显式豁免并更新 `capabilities` 诚实字段：`@N` 与 `e<gen>-<node>` stale 规则、handoff 后旧 epoch `StaleLease`/`control_owner_conflict`、password 掩码与 `input_value` 真值区分、`type` 追加/`fill` 替换、>64 KiB/`type=file` 拒绝、用户持权时写操作全拒 | **No-Go**：仅 `OwnedStdEngine` 现状存在，跨引擎 trait 与 CDP/Boa 适配器未实现；Boa/html5ever 已证明 DOM/ref 映射会漂移 | B / C |
| 9 | **SEC/红绿门禁与既有治理红线无退化** | 27 个 `validate_*.py` 全部 rc=0；官方 98 项变异门禁 98/98（或经批准扩项后全绿）且 `red_mutant_rc=101`/`test_failed` 分类正确；56 项 `test_registry.json` 在正式门禁迁移 PR 前保持 `未执行` 且不提前创建 `verified_execution.json`；无 SEC 历史 md 字节篡改 | **No-Go（就“出关/引入新引擎能力”而言）**：当前基线 27 校验器虽全 rc=0、98 项为夹具级基线，但不代表新引擎已获实现或验收 | B / C |
| 10 | **`release_gate.py` 独立校验不被绕过** | `release_gate.py` 始终由 CI 真实产物独立调用，不从文档或本文核对表推断通过；门禁迁移 PR 只在 18 项 P0 于原生 Linux 沙箱真实 `passed` 后执行，且同步更新 `validate_traceability.py`、`validate_sec_catalog_v111.py`、契约测试与 schema 核验（含 `code_sha==HEAD`、真实签名 ADR 文件非草案、不可变 digest 与证据文件存在性）；用错 SHA/假签名/缺文件负样本证明仍 `rc=4` | **No-Go（预期状态）**：当前 `release_gate.py` 实测 **rc=4（BLOCKED）**，无 `verified_execution.json`——在路线 B/C 讨论阶段这是正确且必须保持的状态 | B / C |

**给委员会的决策建议摘要**：
- 现在应做的决定只有两项可选：继续默认路线 A / P20-B（零第三方、纯 `std`），或仅授权**仓库外**针对上述第 3–8 项缺口的下一阶段 POC 与正式 ADR 起草预算（路线 B 优先补 Boa OS worker 隔离 + 自有 html5ever `TreeSink` + 供应链 SPDX/vendor 工具原型；路线 C 优先补 Linux 沙箱 Chromium + 纯 `std` RFC 6455 客户端 + 高价值 op 语义差异 POC）。
- 无论选哪项，都不在 P19 或未经签署的阶段改动 `Cargo.toml`/`Cargo.lock`/`LICENSE`/`SBOM.json`/`validate_supply_chain.py`/CI 脚本，不代签任何 ADR，不把外部 Chromium 当作安全失败时的自动退路。

---

## 7. 签署栏（留空，绝不代签）

本文档为 `DRAFT_PENDING_SIGNATURE` 决策预研材料。以下签署栏全部留空，签署前不构成任何 ADR、DEC、供应链政策或路线选择的批准。

架构委员会：________

要件方：________

安全评审负责人：________

日期：________
