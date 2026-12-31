---
document_id: AIPWE-DESIGN-P17-CAP-001
title: Phase 17 核心能力矩阵与诚实边界
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
date: 2026-12-31
---

# Phase 17 核心能力矩阵与诚实边界

> **文档性质**：本文件只描述 P17 Wave 1 合入后（合并 HEAD `32d5791`）代码与本地回环夹具能力的真实对照，**不是**竞品对标矩阵更新（`docs/design/P15_Competitor_Feature_Matrix_v1.0.md` 保持原样未改），也不是安全验收、出关证明或浏览器兼容声明。P15/P16 历史 WBS 文本与钉值均保持原样。
>
> **不变网络与诚实边界**：`EgressPolicy::LoopbackOnly`（**公网默认关闭 / 公网保持关闭**，仅回环 `http://`、`file://` 本地文件与内建 `about:` 页）；纯 Rust `std` 零第三方依赖（`Cargo.lock` 恰 5 个工作区包且无 `source`）；会话、Cookie、live 表单值与事件均驻留进程内存，重启即失（`NOT durable audit evidence`）。`G-P17-1`..`G-P17-4` 保持 `achieved=false`、`evidence_file=null`；56 项计划群组测试保持 `未执行`；`release_gate.py` 保持 `rc=4`（BLOCKED）。

## 1. 对照 P16 基线的新增与变更点

| 维度 | P16 最终基线（`ea1c413`） | P17 Wave 1 合并后（`32d5791`） | 关联工作包与证据 |
| --- | --- | --- | --- |
| 池操作与 MCP 工具数 | `CANONICAL_OPS` **28**；MCP **28** 个 `browser_*` 工具；`browser_fill`/`browser_type` 不在目录 | `CANONICAL_OPS` **31**（尾部新增 `fill`、`type`、`input_value`）；MCP **31** 个 `browser_*` 工具（新增 `browser_fill`、`browser_type`、`browser_input_value`）；`browser_evaluate` 仍不上架 | P17-02；`caps.rs`、`registry.rs`、`mcp_catalog.rs` |
| DOM 表单值模型 | 只读 DOM（无 live value 写模型；`element_info` 仅读 HTML `value` 属性） | 按节点内存 live value 状态（`live_values: HashMap<NodeId, String>`），与 HTML `value` 属性分离：`element_info.attr_value` 为 `attr` 参数指定属性的值、`element_info.value` 为 live 显示值（密码字段均掩码） | P17-02；`browser.rs`、`browser/form_value.rs` |
| WebDriver 表单端点 | `/element/{id}/value` 与 `/clear` 返回 `unsupported operation` | `POST /session/{sid}/element/{id}/value` **追加**（映射池 `type`）；`POST /session/{sid}/element/{id}/clear` **清空**（映射池 `fill ""`）；`/execute/*` 仍 `unsupported operation` | P17-02；`webdriver_compat.rs` |
| 上游 HTTP Cookie | 每 `HttpFetcher` 实例内独立 Cookie；同 session 新 tab 不共享 Cookie 罐 | 新增 `cookie_jar.rs`（有界 RFC 6265 子集）；`SessionEntry` 持有会话级 `transport: HttpFetcher`，克隆 `HttpFetcher` 经 `Arc` 共享同一 Cookie 罐与连接池——**同 session 跨 tab 共享、跨 session 完全隔离** | P17-01；`cookie_jar.rs`、`session.rs`、`pool.rs` |
| 上游 HTTP 连接复用 | 上游 `HttpFetcher` 短连接 `Connection: close`（仅本地 `aiweb-browserd` 服务端支持 keep-alive） | 上游 `HttpFetcher` 按 origin（`scheme:host:port`）keep-alive 空闲连接池：每 origin 默认空闲上限 8、全局总空闲上限 64、`pool_idle_timeout_ms` 默认 30000ms；20 次同 origin 连续 GET 服务端 TCP accept 实测 **1 次**（门槛 ≤3） | P17-01；`http_client.rs` |
| 上游响应分帧与 deadline | 基础 CL/chunked/EOF 分帧与单次读超时 | 多 `Content-Length`（含逗号拼接多值）与 `Transfer-Encoding`+`Content-Length` 一律拒绝 `invalid_http_response`；`Connection` token 解析；EOF 分帧或 `Connection: close` 不入池；池化陈旧连接仅在**未收到任何响应字节**（含写请求失败但 0 响应字节）时重试最多 **1** 次；`timeout_ms` 为跨 connect+重定向+read 的总 wall-clock deadline | P17-01；`http_client.rs` |
| `tab_new` `activate` 参数 | `op_tab_new` 忽略 `activate` 强制激活新 tab | `op_tab_new` 消费可选布尔 `activate`（默认 `true`）；`activate:false` 保持原 active tab 不变；非布尔返回 `invalid_argument` | P17-01；`ops_session.rs`；REST、WebDriver `new_window`、MCP `browser_tab_new` 均透传/支持 |
| GUI crate 测试编译结构 | `aiweb-ego` 与 `aiweb-headed` 仅 bin target，集成测试 12 处 `#[path]` 重复编译源码 | 两 crate 各新增自动发现的 `src/lib.rs`，`main.rs` 收敛为薄 `run_cli` 壳；`tests/` 的 `#[path]` **12→0**；测试函数名 **149→149** 零丢失；ego 包 passed 535→148（−387=9×43 重复副本消除）、headed 105→63（−42=2×21）；门禁 #44/#45/#50 `file` 指向 `lib.rs`；`aiweb-headed` 正式标注为冻结 P10 fixture 展示薄壳 | P17-03；`AIWEB_HEADED_FROZEN_SHELL_NOTE.md` |
| CI 结构 | 单 job 串行跑离线测试与 98 项红绿变异 | 双并行 `ubuntu-latest` job：`offline-rust-tests`（`timeout-minutes: 45`，`CARGO_TARGET_DIR=target/ci-offline`）与 `red-green-mutation`（`timeout-minutes: 60`，`.mutation_target`），缓存目录/key 前缀隔离，各自归档 artifact | P17-04；`.github/workflows/ci.yml` |
| `release_gate` 与出关探针 | 无 `--root` 临时目录注入；必填 digest/HEAD SHA/ADR 草案核验不全；探针把审计报告误分类且有恒 `BLOCKED` 硬编码 | `release_gate.py` 增 `--root`/`--expected-code-sha`、`evaluate_gate` 纯函数、schema 全必填、`environment_digest`/`linux_sandbox_digest` 64 hex 与占位串黑名单、`code_sha` 核对 HEAD、签署 ADR 不得含 `DRAFT_PENDING`；`probe_release_readiness.py` 拆 ADR/DEC、备忘录、审计/信息文档分类并由真实 `blocking_reasons` 计算 verdict/rc。**真实仓库两者仍 `rc=4` / `BLOCKED`**（加固测试在临时目录合成样本上验证，非出关证据） | P17-04；`p17_release_gate_hardening_tests.rs`（20 测试） |
| ADR 草案、LICENSE 备忘录与上游选型 POC | 仅 4 份 ADR 文件；LICENSE 备忘录含过时 2-crate 描述；上游 JS/HTML/CSS 候选无实测 POC | 新增 12 份 ADR 草案后共 **16** 份 ADR 文件全部 `DRAFT_PENDING_SIGNATURE` 且签署栏空白；`LICENSE_DECISION_MEMO.md` 的 F3/F4/F5 修正为 5 包事实但仍 `DRAFT_PENDING_OWNER_SIGNATURE`、签署空白（故 `Cargo.toml`/`LICENSE`/`SBOM.json` 零改动）；GOV-POC-A（Boa 0.22 / html5ever 0.40.1 / Stylo 0.26 只读）在仓库外完成并归档至 `evidence/poc_dec02_dec03/`，六维建议均为“退回补证 / 维持未冻结” | D-3/D-4 条件轨道；`evidence/poc_dec02_dec03/` |

## 2. 表单与新增接口跨通道支持矩阵

| 能力 | HeadlessPool（op / 插件注册表） | REST（`aiweb-browserd` `/api/v1/*`） | WebDriver（同端口 `/session...`） | MCP（`aiweb-mcp` stdio / `--http`） |
| --- | --- | --- | --- | --- |
| `fill` 替换 live value | 支持：`fill`（`value` 替换，幂等；支持 `ref` `@N` 或 `e<gen>-<id>`、`element_ref` 或 `selector` 三选一定位） | 支持：`POST /api/v1/fill` 或 `POST /api/v1/sessions/{sid}/fill`（`POST_ONLY`） | 间接支持：`/clear` 内部调用 `fill` 并传 `value=""`；WebDriver 不直接暴露独立 replace 端点 | 支持：`browser_fill`（`tools/call`） |
| `type` 追加 live value | 支持：`type`（在当前 live 值后追加，非幂等） | 支持：`POST /api/v1/type` 或 `POST /api/v1/sessions/{sid}/type`（`POST_ONLY`） | 支持：`POST /session/{sid}/element/{id}/value`（**固定追加**语义，接收 `text` 字符串或 `value` 字符串/字符串数组拼接；映射池 `type`） | 支持：`browser_type` |
| `input_value` 读取真实值 | 支持：`input_value` 返回未掩码真实 live 值 | 支持：`GET` 或 `POST /api/v1/input_value`（及 `/api/v1/sessions/{sid}/input_value`，`GET_POST`） | 无专用原生 `input_value` 端点（`/element/{id}/property/value` 若未实现不在本矩阵宣称范围内） | 支持：`browser_input_value`（用于密码等断言场景） |
| `element_info` live/attr 分离 | 支持：`element_info.value` 为 live 显示值（密码掩码 `********`），`element_info.attr_value` 为 `attr` 参数请求的属性值（当 `attr="value"` 时返回 HTML 属性值，密码同样掩码） | 支持：`GET`/`POST .../element_info` | 经既有元素属性/文本适配路径（见 `webdriver_compat.rs`） | 支持：`browser_element_info` |
| `tab_new` `activate:false` | 支持：`tab_new` 带 `activate:false` 不切换 active tab | 支持：`POST .../tab_new` body 传 `activate:false` | 支持：`POST /session/{sid}/window/new` 透传 `activate`（缺省 `true`） | 支持：`browser_tab_new` schema 含 `activate`（默认 `true`） |
| 会话级 Cookie 共享 / 跨 session 隔离 | 自动生效：同一 session 各 tab（含关闭末 tab 后的替代 tab）共享 Cookie 罐与空闲连接池；不同 session 独立 | 自动生效（随 session 生命周期，内存态） | 自动生效（WebDriver session 映射池 session） | 自动生效（MCP 调用带同一 `session_id` 时共享） |
| JS 执行（`browser_evaluate` / `/execute/*`） | 不支持：`execute` 返回 `unsupported operation` | 不支持 | 不支持：`/execute/sync`、`/execute/async` 返回 `unsupported operation` 且不调用池 | 不支持：`browser_evaluate` 不在 31 工具目录；直接调用返回诚实 `isError:true` |

> 补充：由于 `fill`、`type`、`input_value` 注册在静态 `PoolOperationPlugin` 注册表内，池内 `batch`（1..32 步、禁嵌套）也可按通用 op 分发调用它们；但 `batch` 不会绕过 handoff/epoch 或参数校验。

## 3. Cookie 罐、keep-alive 连接池与表单语义规则

### 3.1 Cookie 罐（RFC 6265 有界子集，非完整浏览器 Cookie 政策）

| 规则 | 实现行为 |
| --- | --- |
| host-only | 无 `Domain` 属性的 cookie 只发往精确匹配 origin host（大小写不敏感、尾点规范化） |
| `Domain` 点边界 | `example.com` 匹配 `example.com` 与 `a.example.com`，不匹配 `notexample.com`；设置方 `Domain` 必须 domain-match 当前主机，否则拒绝写入 |
| PSL 未实现 | **不实现 Public Suffix List**。仅保守启发式拒绝少于 2 个 label 的 `Domain`（如 `.com`）及少量静态常见多级公共后缀（如 `co.uk`、`com.cn`）；未列入的小众公共后缀不防 |
| `Path` 边界 | `Path=/foo` 匹配 `/foo`、`/foo/`、`/foo/bar`，不匹配 `/foobar`；缺省 `Path` 取请求路径目录 |
| `Secure` | 存入内存罐，但仅在 `is_secure_transport` 为真时发送；当前 `HttpFetcher` 只走明文 HTTP（HTTPS 在 socket 前拒绝），故 `Secure` cookie 永不发出 |
| `Max-Age` / `Expires` | 合法 `Max-Age` 优先于 `Expires`；`Max-Age<=0` 或过期 `Expires` 立即剔除；支持常见 HTTP-date 及连字符变体；不可解析 `Expires` 视为会话 Cookie |
| 内存有界与并发 | name ≤256B、value ≤4096B；每 domain 50 条、全局 1500 条（超限最旧先淘汰）；`Arc<Mutex<CookieJar>>` 共享，`lock_cookie_jar` 中毒恢复不 panic；仅驻留内存 |

### 3.2 上游 keep-alive 连接池与响应安全

- **入池条件**：响应 body 按 `Content-Length` 或 chunked 完整读取、`BufReader` 无残留未消费字节、无 `Connection: close` token（逗号分隔、大小写不敏感）、HTTP/1.1（或明确 keep-alive）且未超总 deadline。**EOF 分帧、`Connection: close`、body 未读完的连接一律不入池。**
- **池上限与过期**：每 origin 空闲上限默认 8，全局总空闲上限 64，空闲超时默认 30000ms（`pool_idle_timeout_ms`）。
- **陈旧连接重试**：仅对取自池中的连接，在**未收到任何响应字节**（写请求失败或读响应首字节前失败）时，在新 TCP 连接上最多重试 **1** 次；收到任何响应字节后出错或新建连接失败均不重试（防非幂等副作用放大）。
- **防走私分帧**：多个 `Content-Length` 头或单个含逗号的 `Content-Length` 值拒绝（`invalid_http_response`）；`Transfer-Encoding` 与 `Content-Length` 并存一律拒绝（不做 TE/CL 优先级妥协）。
- **策略不变**：`https://` 在建 socket 前返回 `https_tls_unsupported_pure_std`（绝不降级明文 HTTP）；公网主机返回含 `egress_blocked` 的拒绝串（默认 `egress_blocked_public_internet_disabled`）；重定向超限保留 `too_many_redirects` 错误串且逐跳复核出站策略。

### 3.3 表单值模型、掩码与错误码

| 项 | 语义 |
| --- | --- |
| 初值来源 | `input` 取 HTML `value` 属性（缺省 `""`）；`textarea` 取文本内容；`select` 取首个 `selected` option，否则首个非 `disabled` option，否则首个 option，否则 `""`（option 值为 `value` 属性或 trim 后文本） |
| `fill` | 替换 live value（幂等）；不改 HTML `value` 属性 |
| `type` | 在 live value 尾部追加（非幂等）；不模拟键盘按键事件（`browser_press_key` 仍不上架） |
| `input_value` | 返回真实未掩码 live 值（含 `type=password` 的真实值） |
| 密码掩码 | 固定字符串 `********`：layout 显示、snapshot ref label 与 `text_summary`、`element_info` 的 `text`/`value`/`attr_value`（密码属性亦掩码）、写操作返回的 `value` 均掩码；**只有 `input_value`** 返回真实值；事件日志不记录表单值内容 |
| 允许目标与拒绝项 | 允许文本类 `<input>`（text/search/tel/url/email/password 及非特殊类型）、`<textarea>`、含已存在 `<option>` 的 `<select>`。拒绝 `type=file`、checkbox/radio、按钮类 input、不存在的 select option、非法 UTF-8 边界或长度 **>65536 字节**（恰 **65536** 字节通过）；失败原子无状态变更 |
| 导航生命周期 | 成功导航用新 DOM 重建 live 值；失败导航保留旧页 URL/DOM 与旧 live 值 |
| 事件与提交 | 不派发 JS `input`/`change` 事件；不执行 form action POST 提交（上游网络请求仍只发 GET 抓取文档）；非链接控件 `activate_ref` 只返回控件 label，不合成表单提交 |
| handoff fencing | 写操作经过 `ensure_agent_owner` 与 handoff epoch fencing；human 持权或 epoch 失配拒绝 |

**表单写操作错误码汇总**：

| 条件 | HTTP 状态 / code | MCP 表现 |
| --- | --- | --- |
| 参数结构错误、非法定位组合、不支持 `using`（如 `xpath`）、非布尔 `epoch`/`activate`、目标类型不支持（`type=file`/checkbox/radio/按钮类）、非法 option、值 >65536B | **400 `invalid_argument`** | `isError: true`（含 code/message/hint） |
| `element_ref` generation 与当前页不符，或 `@N` 快照引用过期/未知 | **409 `stale_element_reference`** | `isError: true` |
| human 持有控制权或 handoff epoch 不匹配 | **409 `control_owner_conflict`** | `isError: true` |
| `selector` 无匹配元素 | **404 `no_such_element`** | `isError: true` |
| 调用 `browser_evaluate` 或 WebDriver `/execute/*` | WebDriver `/execute/*` 返回 **HTTP 404**，W3C error 文本为 `"unsupported operation"`，绝不调用池；池 `execute` 对未知 op 返回不支持 | `browser_evaluate` 不在 31 工具目录；直接调用返回 `isError: true`，错误码 `unsupported_operation` |

## 4. 工程、CI 与治理改进摘要

- **GUI lib 化**：`aiweb-ego` 与 `aiweb-headed` 的 `src/lib.rs` 由 Cargo 自动发现，未改任何 `Cargo.toml`/`Cargo.lock`；测试文件路径与顶层守卫函数名保持不动，满足 SEC v1.8–v1.11 与 98 项官方门禁的精确钉点。`aiweb-headed` 按 D-6 作为冻结 P10 fixture 展示薄壳保留，不投新功能。
- **测试对账**：合并 HEAD `32d5791` 首轮全工作区实测 **1243 passed / 0 failed / 2 ignored**（88 个结果行）。较 P16 的 1566 减少 323，闭合公式为 **−429（GUI `#[path]` 重复单测副本消除）+ 106（净增用例）**；无测试函数删除，仅 8 个 `unit_main_*` 移至 `lib.rs` 及 2 个函数按新行为更名（`catalog_has_exact_31_tools_and_valid_schemas_annotations`、`parallel_four_sessions_and_session_cookie_sharing`）。
- **CI 双 job**：`.github/workflows/ci.yml` 拆为 `offline-rust-tests` 与 `red-green-mutation` 并行执行，分别缓存 `target/ci-offline` 与 `.mutation_target`，归档测试计划与 `red_green_matrix.json` artifact（不回写仓库跟踪文件）。CI 墙钟加速目标（较 P16 基线 6m10s 降 ≥30%）须由 GitHub Actions 实际 run 数据验证，本文件不预支未实测的远端 CI 墙钟结论。
- **治理防自欺**：`release_gate.py` 与 `probe_release_readiness.py` 的临时目录正向/负向合成样本测试证明脚本逻辑可区分伪造证据，但真实仓库仍 `release_gate rc=4`、`probe_release_readiness rc=4 (BLOCKED)`；56 项 `test_registry.json` 保持 `未执行`，不创建 `verified_execution.json`。
- **D-5 支持文件**：仓库内新增 `.github/CODEOWNERS`（指定 `@UlyssesLeoLee`，仅在 GitHub 分支保护启用 “Require review from Code Owners” 后生效）与仅 `workflow_dispatch` 手动触发的 `.github/workflows/sandbox-spike.yml`（`ubuntu-24.04`，运行非破坏性 `tests/scripts/linux_sandbox_spike.sh` 探测 namespace/cgroup v2/seccomp 环境并上传 JSON artifact）。脚本输出 `note: spike probe only, NOT sandbox acceptance`，**不构成 OS 沙箱验收**；GitHub 网页 Environment 评审保护仍需人类管理员配置。

## 5. 明确仍不支持项（未交付清单）

1. **JavaScript 执行**：无 JS 引擎；`browser_evaluate` 不上架 MCP 工具目录且调用返回不支持，`/execute/*` 固定 `unsupported operation`。上游 Boa POC 仅为未签证据包，未进入交付依赖图。
2. **HTTPS/TLS**：纯 `std` 无 TLS；`https://` 在建立 socket 前以 `https_tls_unsupported_pure_std` 拒绝，**绝不降级为明文 HTTP**，禁止自研 TLS 密码栈。
3. **上游 form action POST 提交**：表单值修改只更新内存 live value；表单提交（含点击 submit 控件）不触发上游 form action POST，上游文档抓取仍只发 GET。重定向跳转的 GET 属于导航 fetch，不等于表单 POST 提交。
4. **文件上传**：`<input type=file>` 写入被 `invalid_argument` 明确拒绝，无 multipart 上传实现。
5. **JS `input`/`change` 事件派发与合成键盘事件**：表单写值不派发 DOM/JS `input` 或 `change` 事件；`browser_press_key` 不上架，不模拟键盘事件流。
6. **图片渲染**：`<img>` 不发网络加载请求、不做图片解码与像素绘制（`image_rendering_supported=false`）；CSS 背景图同样**不发起网络请求、不渲染**。
7. **外链 CSS `<link rel=stylesheet>` 尚未抓取**：当前 `BrowserSession`/`Stylesheet` 只消费内联 `<style>` 与元素 `style` 属性，`css.rs` 仅把 `link` 标签列为非内容/隐藏标签处理，`browser.rs` 与 `css.rs` 均无 `<link rel="stylesheet">` 的 `href` 收集或经 `HttpFetcher` 抓取逻辑。有预算外链 CSS 抓取属于后续规划，本轮未交付；也不抓 `@import`。
8. **OS 沙箱与 WAL 持久化未接入交付二进制**：user namespace/cgroup/seccomp/job-object 隔离与写前日志（WAL）落盘恢复均未接入交付二进制真实执行路径（既有 `network_broker`、`sandbox_admission`、`effect_journal` 等仅为进程内语义模拟夹具，不在导航/表单执行链路上）。因此无沙箱逃逸防护验收，`release_gate.py` 保持 `rc=4`，56 项群组/对抗计划测试保持 `未执行`。
9. **其他既有边界**：WebSocket/SSE 推送、`Content-Encoding` 压缩（仅 `identity`）、HTTP/2、CSS Grid/Flexbox 规范布局、完整 WHATWG HTML5 树构造、CDP/BiDi 完整协议兼容、跨重启 Cookie/会话持久化均未支持。无真实 OS 沙箱，不构成安全验收或渗透测试签署。
