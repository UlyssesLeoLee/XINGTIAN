---
document_id: ADR-JS-001
title: uv 风格托管外部 JS 运行时与 Rust 原生 DOM/网络能力补齐（ADR 决策预研草案）
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
document_state: UNSIGNED_DRAFT_PREPARATION_ONLY
evidence_scope: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
date: 2027-01-01
language: zh-CN
baseline_commit: c4c6d8b39bdb4c3ef15a7f32719361286df89d17
baseline_branch: wp-p22-05-wbs-contract
---

# ADR-JS-001：uv 风格托管外部 JS 运行时与 Rust 原生 DOM/网络能力补齐（决策草案）

> **文档效力声明（最高优先级）**：本文 `status` 为 `DRAFT_PENDING_SIGNATURE`，是一份**尚未获得任何人类签署**的 ADR 决策预研草案（`document_state: UNSIGNED_DRAFT_PREPARATION_ONLY`，证据口径 `POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`）。本文不批准任何路线切换或正式立项，不修改 DEC-02、DEC-03、DEC-04、DEC-09、DEC-10 或上游任何 ADR 的未冻结状态，不授权把 Boa 或任何第三方 crate 引入交付 workspace，也不代表 `P22-04` 或 Next.js 兼容目标已经完成或验收。文中所有“推荐默认”“拟采用”均指**建议提交人类委员会评审的方案**，而非已生效决议。本文有意置于 `docs/design/` 而非 `docs/adr/`，避免改变 `probe_release_readiness.py` 扫描的未签署正式 ADR 数量。

---

## 1. 背景、问题与决策目标

### 1.1 交付红线与用户目标

1. **交付 crate 纯 `std` 红线**：交付的 5 个 workspace 包（`aiweb-core`、`aiwebctl`、`aiweb-console`、`aiweb-headed`、`aiweb-ego`）必须保持纯 `std`、零第三方 crate。根 `Cargo.lock` 恰好 5 个 `[[package]]`、0 个 `source =` 键；`docs/supply_chain/SBOM.json` 的 `third_party_crates` 为 `[]`；根 `Cargo.toml`、`LICENSE`、`SBOM.json` 不在本阶段改动。
2. **用户批准的方向**：在 P21 Next.js 兼容性 POC（外部 Boa L1 + Chromium CDP L2 + L0 SSR 基线，提交 `103ff21`，证据 `evidence/p21_nextjs_compat/`）暴露出 L1 假注释 override、DOM 变更/表单 live value 与流式 fetch 缺口之后，Owner 明确后续方向：**缺失能力尽量用 Rust 原生开发；必须执行 JavaScript 的部分，按照 `uv` 支持 Python 的做法（纯 Rust 工具链管理器管理独立的外部运行时发行版）与 Rust 结合**，以跑通 Next.js 客户端 React 19 hydration 与 RSC SPA 的本地夹具链路。
3. **核心矛盾**：React 19 hydration、RSC 客户端路由与 Promise/微任务调度本质上是 JavaScript 执行，不可能靠纯 `std` 手写 DOM 完全替代；但若直接在交付 crate 中链接 Boa，则立即击穿纯 `std` 5 包供应链红线。因此需要把“Rust 原生能力补齐”“JS 引擎运行时托管”与“交付依赖边界”解耦。

### 1.2 与上游决策的关系（均保持未冻结）

- **DEC-02 / DEC-03**：本草案建议的默认路径**不改变**交付 crate 的纯 `std` 与依赖治理；JS 执行只发生在独立构建、独立分发的子进程中。若未来要把 JS 引擎静态链接进交付 crate（方案 R1），则必须先由人类重新签署 DEC-02/DEC-03 与供应链 ADR，本草案不预支该批准。
- **DEC-09 / 网络安全**：`HttpFetcher` 保持 `EgressPolicy::LoopbackOnly`（公网默认关闭）与 `https_tls_unsupported_pure_std`（无 TLS 且绝不降级明文）。托管 JS 运行时不会自动获得访问公网或 `https://` 的权限。
- **沙箱与审计**：`.env_clear()` 白名单环境变量只是减少子进程环境继承面，**不是 OS 安全沙箱**；运行时内存事件与收据文件均**非持久审计证据**。

---

## 2. `uv` ↔ 本方案概念映射表

| `uv` 管理 Python 的概念 / 机制 | 本方案对应机制（代码落点） | 边界与差异说明 |
|---|---|---|
| 纯 Rust `uv` 核心，从不把 `libpython` 链入自身 | 纯 `std` 的 `aiweb-core` 模块 `crates/aiweb-core/src/js_runtime/`（`discovery`/`install`/`worker`/`framing`/`pool`/`sha256` + 严格 `json`） | 交付 crate 零第三方依赖；不加载 JS 引擎动态库、不内嵌解释器 |
| `python-build-standalone` 托管 CPython 独立发行版 | 独立二进制 `xt-js-runtime`（`runtimes/js-boa/`），自带非根 `[workspace]`、独立 `Cargo.lock`，钉死 `boa_engine = "=0.22.0"` | 独立进程外构建与分发；其第三方依赖只进入它自己的 lockfile，不进交付 `Cargo.lock` 与交付 SBOM |
| `uv python find` 多源发现顺序（显式 > 环境变量 > 托管目录 > `PATH`） | `resolve_runtime_executable`：显式 `config.executable` > `XT_JS_RUNTIME` > 托管 `<root>/<engine_version>/` > `PATH` | 解析后可结合 `--runtime-info` 探测校验协议与引擎版本元数据 |
| `uv python install` 安装到版本化缓存目录 | `stage_local_runtime` 原子 staging 到 `<runtime_root>/<engine_version>/`（幂等 `AlreadyPresent` 与 `overwrite` 交换） | 先 stage 后切换，避免半拷贝状态被并发发现使用 |
| 安装元数据与解释器自检 | `runtime-receipt.json` 收据 + 流式 SHA-256 + 字节长度核对 + staging 后再次执行 `--runtime-info` 验证 | 本地 SHA-256 收据**不是数字签名**，不能防止同时篡改二进制与收据的攻击者 |
| 干净环境 venv / 子进程启动 | `.env_clear()` + 最小环境变量白名单（仅 `--serve` worker 可附加受控 `extra_env`，`--runtime-info` 探测不含 `extra_env`） | 这是环境继承收敛，**不是 OS 权限沙箱** |
| `sitecustomize.py` 极小注入引导 | `bootstrap_source` / `bootstrap.js`（`xt-js-sitecustomize` v1，恰 22 行、无 DOM 逻辑）+ 运行时内极小流式层 JS 胶合 | 引导层不承担 DOM 树或网络 socket 实现 |
| venv 子进程生命周期管理 | `JsWorkerHandle` 启动 `--serve` 后执行 IPC `hello` 握手（校验 `protocol_version`）；4 字节大端长度前缀 JSON 帧（上限 `MAX_FRAME_BYTES` = 32 MiB）严格匹配请求 ID；超时立即 kill 并 `wait` 回收（防迟到响应串话）；stderr 后台环形 drain 防管道写满阻塞；`Drop` 清理；`JsRuntimePool` 暖池复用 | 超时 kill 保证迟到响应不会错配给后续请求；宿主硬崩溃时仍依赖外部进程回收机制 |

---

## 3. 职责划分：Rust 原生承接什么，JS 保留什么

### 3.1 已由 Rust 原生承接（或在本阶段 Rust 侧实现）的缺失能力

| 能力域 | Rust 侧落点与状态（截至本草案基线如实记录） | 解决的问题 |
|---|---|---|
| HTML 注释与文档片段节点 | `NodeKind::Comment`、`NodeKind::DocumentFragment`（`nodeType` 8/11）、`create_comment`、`create_document_fragment`（`P22-01`，已合并 `dev` merge `37af33c` / `0cf3d75`，夹具测试通过） | 消除 P21 L1 在 JS 层伪造注释节点的 override 映射，使 React 19 hydration 对注释分隔标记的识别落在真实 DOM 节点类型上 |
| 原生 DOM 树变更、属性与序列化 | Rust DOM 原生 insert/remove/replace/attribute/序列化接口（`P22-01` 范围，`crates/aiweb-core/src/dom_tree.rs`、`html.rs`） | 宿主 DOM 操作直接作用于真实 Rust DOM 树，避免 JS 对象模型与 Rust DOM 双份状态漂移 |
| live 表单值 | Rust 原生 live form value API（与既有 `form_value` 语义衔接，`P22-01`） | 区分 HTML `value` 属性与用户/脚本修改后的当前值，密码掩码与真值读取边界保持清晰 |
| HTTP 自定义请求与渐进式流 | `FetchRequest`（自定义 method/headers/body）、`HttpFetcher::fetch_with`、`open_stream` → `HttpBodyStream::read_chunk` 增量网络读取，完整排空后才归还连接池（`P22-02`，已合并 `dev` merge `de590f7` / `e783ae7`） | 支撑 RSC/客户端 `fetch` 自定义头（如 RSC 路由头）与流式响应分块消费，不再要求一次性读完整响应体 |

### 3.2 外部运行时内部的 Rust 宿主绑定（`P22-04` 目标范围，当前 `in_progress`）

`P22-04` 的外部二进制 `xt-js-runtime` 计划提供 `--runtime-info`、`--serve` 与 `--self-test` 三种运行模式，并在 worker 进程内提供 **Rust 原生宿主绑定**：

- **原生 DOM 绑定**：直接调用进程内 `HtmlDocument` 完成查询、属性读写、节点增删、注释/片段创建与序列化，而不是在 JS 中另建一套 DOM 树。
- **原生事件与定时器宿主**：由 Rust 维护定时器调度队列与 DOM 事件分发入口，向 JS 抛出受控回调；宿主调用统一做 panic/异常隔离与预算控制。
- **`location` 与导航上下文**：由 Rust 侧页面 URL/导航状态提供只读或受控写入口；任何抓取仍走 `HttpFetcher` 的 egress/HTTPS 策略。
- **原生 `fetch` 流泵**：Rust 侧用 `open_stream`/`read_chunk` 从 `HttpFetcher` 增量拉取字节并泵入 JS 流消费者，不在 JS 中模拟 socket。

> **诚实进度说明**：截至本草案提交时，`P22-04` 在独立分支 `wp-p22-04-boa-runtime` 并行开发、状态为 `in_progress`，尚未合并入 `dev`。因此本节描述的是**目标设计与边界**，不预先宣称上述绑定全部通过测试。最终实测项数、Next.js 客户端 React 19 hydration / RSC SPA 夹具通过情况与性能开销，由主会话在合并和 E2E 核验后归档到 `evidence/execution_2027-01-01_*.md` 及交付证据同步中，结论标签为 `POC_EVIDENCE_ONLY_NOT_ACCEPTANCE` 而非验收结论。

### 3.3 必须由 JS 承担的部分及判断准则

只有满足以下准则的部分才允许留在 JS 侧（运行时内极小流式胶合层，目标为几十行量级而非完整 polyfill 库）：

1. **ECMAScript 引擎原生语义**：`Promise` 微任务队列与 `async`/`await` 续体衔接必须复用 Boa 自身的 `PromiseJob`/job queue 排空机制，不能用 Rust 线程模拟 ECMAScript 微任务检查点。
2. **规格层面的消费者侧对象**：如 Web Streams 的消费者侧 `ReadableStream` 队列/reader 契约对象，其内部块拉取（pull）由 Rust `read_chunk` 供字节，但 JS 侧对象形状与 async 迭代协议需极小 JS 胶合以匹配页面代码期望。
3. **极小回调异常隔离胶合**：host 回调进入 JS 或 JS 回调返回 host 时的薄适配层（把 JS 抛错转成结构化宿主错误，不把 Rust panic 逃逸到引擎内部）。
4. **明确禁止放入 JS 的职责**：HTML tokenization/DOM 树存储、节点身份表、属性真实存储、TCP/socket/HTTP 协议解析、重定向与 egress/TLS 安全策略。这些全部留在 Rust。

---

## 4. 备选方案对比

### R1：在交付 workspace 直接新增依赖内嵌 Boa（或 rustls 等第三方栈）

- **优点**：单进程内调用，无 IPC 与外部二进制分发问题；部署形态最简单。
- **缺点（否决作为当前默认方案的原因）**：直接击穿纯 `std` 5 包红线，根 `Cargo.lock` 从 5 包膨胀至数十/上百个第三方包；需同步重构 SBOM、离线 vendor、许可证闭包（含 MPL/BSL/Unicode 等多许可证审查）与 CI `--offline` 治理；还触及 DEC-02/DEC-03 人类治理与法务前置审批。未经上述全部签署前，本方案一律否决为默认路径。

### R2：纯 `std` 主控通过帧协议 IPC 驱动独立进程内持有 Rust DOM 的外部 Boa 运行时（本草案推荐默认）

- **拓扑澄清（关键，避免两种拓扑混淆）**：
  - **进程拓扑 A（跨进程控制面）**：纯 `std` 的 `aiweb-core`/`aiweb-console` **不链接 Boa**，只通过 `JsWorkerHandle`（stdin/stdout 4 字节大端长度前缀 JSON 帧）向独立子进程 `xt-js-runtime` 下发任务并收取结果；子进程由 `js_runtime` 管理器负责发现、staging、SHA-256 收据核验、净环境 spawn、`hello` 握手、超时 kill 与暖池复用。
  - **进程拓扑 B（worker 进程内部数据面）**：`xt-js-runtime` 在自己的独立 Cargo 包中以库依赖方式链接 `aiweb-core`，在 worker 进程**内存内部直接持有并操作 Rust `HtmlDocument`**。因此一次页面脚本执行期间的数十次 DOM `querySelector`/`getAttribute`/`appendChild` 都是 worker 内部的普通 Rust 函数调用，**不是**每次属性读写都跨进程往返一次 JSON IPC。跨进程 JSON 帧只承载粗粒度任务入口、结果/错误与必要的宿主事件通知。
- **优点**：完整保留交付 5 包纯 `std` 与空第三方 SBOM；Boa 崩溃/死循环只影响子进程，主控超时即可 kill 并回收（故障隔离优于进程内解释器）；DOM 操作在 worker 内走内存函数调用，规避了“逐属性 DOM IPC 往返”的性能灾难；`aiweb-core` 的 DOM/HTTP 投资在 worker 内直接复用，无双份 DOM 模型。
- **缺点**：需要独立构建、分发与版本钉死运行时二进制；进程启动与粗粒度 IPC 仍有毫秒级开销；子进程仍是宿主用户权限（非安全沙箱）；SHA-256 本地收据非签名。

### R3：外部 Chromium + CDP sidecar（P21 L2 路线）

- **优点**：真实 Blink/V8/网络栈与渲染布局，对 Next.js/React 兼容度上限最高（P21 L2 已证明页面可打开并截图）。
- **缺点（不作为本阶段默认内核）**：不是纯 Rust 内核；Chromium 使用自己的网络栈与 TLS/代理/DNS，会绕过 `HttpFetcher` 的 `LoopbackOnly` 与 `https_tls_unsupported_pure_std` 策略，形成网络出口旁路；供应链二进制庞大、本机 CDP 无认证端口暴露面与 OS 沙箱要求远高于当前纯夹具阶段可接受范围。仅保留为隔离参考 oracle / L2 对照基线，绝不作为安全失败时的自动回退引擎。

**对比结论（草案建议）**：在人类委员会未签署交付依赖扩张 ADR 之前，采用 **R2 作为默认工程路线**；R1 留作未来经完整供应链/法务/DEC 治理签署后才可能重启的候选；R3 仅作离线参考对照，不作自动 fallback。

---

## 5. 后果、风险与残余威胁

1. **性能与延迟代价**：外部进程启动需通过 `--runtime-info` 与 IPC `hello` 两阶段握手（由 `JsRuntimePool` 暖池摊薄）；跨进程帧序列化与管道往返相对纯内存调用有额外开销。实测启动延迟、单页 hydration 墙钟与暖池命中率须以 `P22-04` 合并后的真实测量归档为准，本文不预填数字。
2. **崩溃与超时语义**：请求超时立即 `kill` + `wait` 回收子进程，保证迟到响应不会串话到后续请求 ID；但被杀死的 worker 内未落盘状态全部丢失，池化句柄必须丢弃重建，不能把超时请求的结果谎报为成功。`Drop` 只做 best-effort 清理；若宿主被强制杀死，OS 层进程树回收仍依赖外部机制（如 cgroup / Job Object，当前未作为纯 `std` 跨平台沙箱实现）。
3. **安全边界（再次强调非沙箱）**：`.env_clear()` 只清理环境变量；子进程仍以当前 OS 用户身份运行，拥有该用户可访问的文件与网络权限。Boa 引擎本身的内存安全漏洞或宿主绑定 bug 都可能造成子进程被控制。因此当前范围仅限**可信本地 fixture**，不得打开不可信网页；生产化必须另行走 OS 沙箱 ADR（namespace/seccomp/cgroup 或 Windows 受限 Job/令牌方案）与原生 Linux 沙箱验收。
4. **供应链与收据信任边界**：Boa 0.22 及其传递依赖只存在于 `runtimes/js-boa/Cargo.lock`，不进入交付 SBOM——这意味着交付 SBOM 保持干净的同时，**运行时的第三方许可证与漏洞治理被转移到了外部运行时构建环节**，仍需独立记录 `xt-js-runtime` 的第三方组件清单与许可证（不得因此宣称“整个系统无第三方开源组件”）。`runtime-receipt.json` 的本地 SHA-256/大小校验只能防意外损坏或相对本地收据的不一致，**不能抵御能同时改写二进制与收据的本机攻击者**；正式分发需人工离线审批固定哈希清单或代码签名。
5. **网络与协议缺口**：纯 `std` `HttpFetcher` 不支持 TLS，`https://` 一律在建 socket 前以 `https_tls_unsupported_pure_std` 拒绝；`EgressPolicy::LoopbackOnly` 默认拒绝公网，公网默认关闭。因此真实公网 Next.js 站点或强制 HTTPS 的 RSC 资源不在当前可运行范围内，只能跑本地回环 fixture。不宣称完整浏览器兼容或任何生产就绪状态。
6. **微任务与宿主调用死锁/预算风险**：若 Rust 宿主函数同步阻塞等待 JS 或 JS 长循环不归还，可能耗尽看门狗预算。须依赖墙钟超时 kill 与宿主预算检查；所有跨语言回调边界需防 panic 逃逸与无界帧分配（帧上限 32 MiB）。

---

## 6. 治理、门槛与红线声明

1. **阶段门槛保持未达成**：`G-P22-1`、`G-P22-2`、`G-P22-3`、`G-P22-4` 在 `tests/results/wbs_phase22_index.json` 中全部保持 `achieved=false` 与 `evidence_file=null`；母 WBS `AC-00`..`AC-04` 保持 `achieved=false`、`WP-7.06` 保持 `release_gate_blocked`。
2. **出关门禁不迁移**：`tests/results/verified_execution.json` 保持不存在；`python tests/scripts/release_gate.py` 与 `probe_release_readiness.py` 保持 **rc=4（BLOCKED）**；`tests/results/test_registry.json` 的 **56 项**保持 **`未执行`**；`SEC v1.0..v1.11` 不改（`FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE`）。
3. **既有门禁脚本零改动**：`run_all.sh` 与 `run_all.ps1` 保持 **27 个离线校验器**且不加入任何 `phase22` Python 脚本；官方红绿 `MUTATIONS` 保持 **98 项**；`MANIFEST.sha256` 的本轮同步由主会话在合并后按既有流程处理，本包不触碰。
4. **不代签**：本 ADR 与上游 DEC、LICENSE 备忘录、SEC 文档均保持未签署状态；只有人类法定角色在签署栏填入姓名/日期并将 frontmatter `status` 改为正式生效值后，相关路线建议才可作为已批准决策引用。

---

## 7. 签署栏（留空，绝不代签）

本文件为 `DRAFT_PENDING_SIGNATURE` 决策预研草案。以下签署栏全部留空；在真人签署完成前，本文不构成对 R1/R2/R3 任一路线的正式批准，也不解除任何上游 ADR/DEC 阻断项。

架构委员会：________

要件方：________

安全评审负责人：________

日期：________
