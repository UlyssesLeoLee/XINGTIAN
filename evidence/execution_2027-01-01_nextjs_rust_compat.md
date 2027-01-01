# Rust 浏览器兼容 Next.js 技术栈实测证据（纯 `std` 交付内核 / Boa 0.22 DOM 桥 POC / Chromium CDP 对照）

```yaml
status: DRAFT_PENDING_SIGNATURE
document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
date: 2027-01-01
scope: 让 XINGTIAN 浏览器运行 Next.js 站点（用户已确认目标与“双轨”路线）
delivery_scope: POC_EVIDENCE_ONLY — 本报告不是兼容性认证、安全验收或发布出关证据
```

## 1. 执行结论摘要

用户选定目标为“**让 XINGTIAN 浏览器能跑 Next.js 站点**”，路线为“**双轨：交付纯 `std` 零第三方 crate 红线不动，仓库外独立 POC 引入 Boa 0.22**”。本轮用真实生产构建的 **Next.js 16.5.3 + React 19.3.1（react-dom 19.3.1）** App Router 测试站点（Turbopack 与 webpack 两种打包器生产产物）完成了三层实测，结论明确分层：

1. **现状交付内核（纯 `std`，无任何 JS 引擎）只能消费 Next.js 的 SSR 静态层与整页链接回退，不能运行其客户端 React 逻辑。**
   - 实测通过：HTTP 200 首屏解析、`title`、`<h1>`、`#ssr-text`（`SSR ready`）、表单 `value` 属性提取；AI 快照生成 **3** 个交互 ref（`@1 [button] inc`、`@2 [input] init`、`@3 [link] Go About`）；点击 `<Link>` 触发真实 HTTP 整页导航到 `/about`（耗时 **4.426 ms**，`#about-title` = `About Page`）并成功 `go_back()` 返回 `/`。
   - 实测不生效：点击 `inc` 按钮（`activate_ref` 与坐标 `activate_at` 两种方式）后 `#count` 始终为 `"0"`，`#effect-mark` 停留在 `"ssr-only"`（`useEffect` 未执行），按钮点击改变状态布尔值 = `false`。
   - 协议层实证：带 `RSC: 1` 裸请求 `/about` 收到 **HTTP 307** 重定向至 `/about?_rsc=...`，跟随 `_rsc` 查询后返回 **`Content-Type: text/x-component`**（实测 body 3,686 B）而非 HTML——客户端路由传输的是 React Flight/RSC 序列化流，无 JS/Flight 解码器与流运行时无法消费。

2. **Boa 0.22 + 交付 DOM 桥接 POC（仓库外，L1）在两种打包器生产产物上完整打通了 Next.js 核心客户端闭环——“React 19 hydration 在 Boa 上跑不通”的先验假设被实测推翻。**
   - 语法解析（Boa `parse-scan`）：Turbopack `.next/static` 全部 **12/12** 文件（588,282 B）`parse_script` 与 `parse_module` **100% 通过**；webpack 静态目录 **22/22** 文件（935,758 B）同样 **100% 通过**。
   - 脚本执行与 hydration（Boa `run-page`）：Turbopack 页面 **14/14** 个脚本（8 外部 + 6 内联 `__next_f`，共 584,319 B）eval 成功；webpack **12/12** 个脚本（共 578,078 B）eval 成功。
   - 核心交互与路由全部实测为真（Turbopack 与 webpack 一致）：
     - `useEffect` hydration 完成：`window.__HYDRATED__ >= 1` 且 `#effect-mark` = `"effect-ran"`；
     - React 状态计数：DOM click 事件派发后 `#count` 从 `"0"` → `"1"` → `"2"`；
     - 受控 input `onChange`：输入后 `#echo` = `"echo:boa-typed"`；
     - **RSC 客户端路由（SPA）双向往返**：点击 `<Link>` → 带 `RSC: 1` 请求头拉取 `text/x-component` → Flight 解码 + 动态 chunk 加载（Turbopack 动态 chunk 2/2、webpack 1/1，失败均为 0）→ DOM 切换为 `#about-title` = `"About Page"` → `history.pushState` 到 `/about`（`navigation_log` 仅有 `replaceState`/`pushState`，**无 `location.assign` 硬导航回退**）；再点“Back Home”客户端返回 `/`，`#ssr-text` 恢复 `"SSR ready"`、`#inc-btn` 重新挂载，`window.__SPA_MARKER__` 在 JS 全局对象上保持 `"alive"`。
     - 全程 `console` error/warn = 0、未捕获异常 = 0、未处理 Promise rejection = 0。

3. **关键判断：JS 语法与执行引擎不是 Next.js 兼容的主要瓶颈，真正的工程壁垒是“宿主 Web 平台层 + 完整 HTML DOM 语义”。**
   - 压缩后的 React 19 生产 bundle 与 Turbopack/webpack runtime 在 Boa 0.22 中**无需改写业务代码**即可解析并执行。
   - 但为了跑通上述闭环，POC 手写了 **3,286 行 / 163,287 字节**的桥接层（Rust native DOM 绑定 1,699 行 + JS DOM/BOM/Streams/EventTarget/timers/fetch polyfill 1,587 行 / 81,803 B），并绕过 `aiweb-core` 解析器**丢弃 HTML 注释节点**这一缺陷（React 19 依赖注释锚点，缺失直接报 React #418）。
   - 因此，“纯 `std` 5 包零第三方 crate 的交付内核直接兼容 Next.js 完整客户端”**在不改变治理红线的前提下不成立**。若未来要把该能力产品化，必须在以下路线间做人类治理决策（见第 7 节），代理本轮未改动任何交付依赖、未代签任何 ADR/文件。

## 2. 测试环境、版本与产物

| 项 | 实测值 |
|---|---|
| 操作系统 / 平台 | Windows x64（所有构建缓存、`target`、npm cache、TEMP、浏览器 profile 均在 F 盘，避开 C 盘空间不足） |
| Node.js / npm | v22.23.4 / 10.9.9 |
| Next.js | 16.5.3（App Router，默认生产构建 Turbopack；对照构建 `next build --webpack`） |
| React / react-dom | 19.3.1 / 19.3.1 |
| Boa（仅仓库外 POC） | 0.22.0 (default-features=false)（`boa_parser 0.22.0`，license 为 `Unlicense OR MIT`；无 serde 等额外 crate；Rust native HTTP 桥仅纯 `std`） |
| Chromium（L2 对照） | Chrome/158.0.8127.18（Playwright 缓存 `chromium-1254`，由纯 `std` RFC 6455 CDP 客户端驱动） |

**测试 Fixture 站点**（完整源码与 `package-lock.json` 已归档至 `evidence/p21_nextjs_compat/fixture_site/`）：
- `app/page.jsx`（服务端组件）：`<h1>XT Next Fixture</h1>`、`#ssr-text = "SSR ready"`、`<Counter />`、`<Field />`、`<Link id="to-about" href="/about">`。
- `app/counter.jsx`（`'use client'`）：`useState(0)`，`#inc-btn` 点击 `count+1`，`#count` 显示计数，`useEffect` 置 `window.__HYDRATED__` 并把 `#effect-mark` 改为 `effect-ran`（严格区分“SSR 文本碰巧匹配”与“真实 hydration 完成”）。
- `app/field.jsx`（`'use client'`）：受控 `<input id="name-input">`，`onChange` 更新 `#echo`（初值 `echo:init`）。
- `app/about/page.jsx`（服务端组件）：`#about-title = "About Page"`、`#about-body` 与返回首页的 `<Link id="to-home" href="/">`。

| 构建产物指标 | Turbopack | webpack |
|---|---|---|
| 构建结果 | rc=0，编译 1.429 s（`next_build_turbo.log`） | rc=0，编译 2.9 s（`next_build_webpack.log`） |
| 首页 SSR HTML 大小 | 5,691 B | 5,691 B（同 fixture） |
| 首页 `<script src>` 引用数 / 总字节 | 8 个 / 580,016 B（未压缩） | 首页 `<script src>` 7 个（L1 外部 7 + 内联 5） |
| `.next/static` 下 JS 文件数 / 总字节 | 12 / 588,282 B | 22 / 935,758 B |
| Boa `parse_script` 通过 | 12/12 | 22/22 |
| Boa `parse_module` 通过 | 12/12 | 22/22 |

## 3. 三层能力对照矩阵

| 能力 | L0：交付纯 `std` `BrowserSession` | L1：Boa 0.22 + 交付 DOM 桥（仓库外 POC） | L2：Chromium 158 CDP 对照 |
|---|---|---|---|
| SSR 首屏文本与 title 读取 | ✅ `SSR ready` / `XT Next Fixture` | ✅ 初始 SSR 与 hydration 后一致 | ✅ 一致 |
| AI 快照 / 可交互元素发现 | ✅ 3 个 ref（button/input/link） | ✅ DOM 查询完整（`HtmlDocument` 直接映射） | ✅ 完整 DOM |
| 客户端 JS 脚本执行 | ❌ 无 JS 引擎（设计如此） | ✅ Turbo 14/14；WP 12/12 | ✅ 原生 V8 执行 |
| `useEffect` 与 React hydration | ❌ `effect-mark = ssr-only` | ✅ 两种打包器均 `effect-ran` | ✅ 两种均 `effect-ran` |
| 按钮点击状态更新 | ❌ 点击后 `#count` 仍为 `"0"` | ✅ 点击后 `"0"→"1"→"2"` | ✅ 真实鼠标事件 `"0"→"1"→"2"` |
| 受控 input `onChange` | ❌ 不触发 React 状态 | ✅ `#echo` = `echo:boa-typed` | ✅ live value = `rust-next`，`#echo` = `echo:rust-next` |
| `<Link>` 客户端 SPA 路由（RSC） | ❌ 无 RSC/JS 能力 | ✅ 去 `/about` 与回 `/` 均 `pushState` 完成 | ✅ `__SPA_MARKER__` 保留进入 `/about` |
| `<Link>` 无 JS 整页 SSR 回退导航 | ✅ HTTP 导航 + 后退均成功 | —（L1 主要验证 SPA 路径） | —（浏览器天然具备） |
| 自定义请求头（`RSC: 1`）支持 | ❌ 交付 `HttpFetcher`/`PageFetcher` 为 GET-only 且不带自定义头 | ✅ POC 桥用纯 `std` TcpStream 补齐（仍限 loopback） | ✅ Chromium 原生 fetch 支持 |

## 4. L1（Boa 0.22 + 交付 DOM 桥）详细实测数据

### 4.1 执行与路由指标

| 指标 | Turbopack（`127.0.0.1:3123`） | webpack（`127.0.0.1:3124`） |
|---|---|---|
| 脚本 eval 尝试 / 成功 / 失败 | 14 / 14 / 0 | 12 / 12 / 0 |
| 参与执行脚本字节总量 | 584,319 B | 578,078 B |
| `probe_initial.hydrated_flag` / `effect_mark` | 1 / `effect-ran` | 1 / `effect-ran` |
| 计数器初始 → 点 1 次 → 点 2 次 | `"0"` → `"1"` → `"2"` | `"0"` → `"1"` → `"2"` |
| 受控 input 测试后 `#echo` | `echo:boa-typed` | `echo:boa-typed` |
| SPA 进入 `/about` 成功 / 页面标题 | true / `About Page` | true / `About Page` |
| SPA 去程耗时（目标 DOM 出现即停） | 126 ms | 127 ms |
| SPA 动态 chunk 加载成功 / 失败 | 2 / 0 | 1 / 0 |
| SPA 回首页 `back_home_ok` / 耗时 | true / 128 ms | true / 127 ms |
| 往返后 JS 全局 `__SPA_MARKER__` 仍为 `alive` | true | true |
| `navigation_log` | `replaceState(/)` → `pushState(/about)` → `pushState(/)` | `replaceState(/)` → `pushState(/about)` → `pushState(/)` |
| RSC 网络请求头与响应 Content-Type | 请求带 `RSC: 1`；两次响应均 `text/x-component`（3,686 B 去程、3,339 B 回程） | 请求带 `RSC: 1`；两次响应均 `text/x-component`（3,453 B 去程、3,124 B 回程） |
| console error/warn、未捕获异常、rejection | 0 / 0 / 0 | 0 / 0 / 0 |

*注（必须理解的探针边界）：L1 桥里的 `location`/`history` 是 JS shim（`pushState` 不会触发浏览器自身的页面重载），因此 `__SPA_MARKER__` 不被清空部分由“shim 不重载”的设计决定；但与“修桥前 `location.assign('/about')` 硬导航回退且 DOM 停在首页”相比，修复后的关键实证是：**Next 客户端确实发起了带 `RSC: 1` 的 fetch、接受了 `text/x-component`、完成了 Flight 解码与模块/chunk 加载、并在 `HtmlDocument` 中真实创建与替换了 DOM 子树**（`/about` 时首页 `#ssr-text` 消失、变为 `#about-title = About Page`；回 `/` 后 `#ssr-text` 与 `#inc-btn` 重新挂载）。另外：JSON 顶层 `hydrated` 字段是在 Link 探测**之后**采样的，当探测已跳转/回跳导致首页 effect 标记节点被卸载重建时，该顶层字段会受探测顺序影响；本报告统一以 Link 探测前的 `probe_initial`（`hydrated_flag=1, effect_mark=effect-ran`）与 pump 内 `hydrated_at_ms` 作为初始 hydration 判据。*

### 4.2 计时口径（严禁跨口径直接对比快慢）

| 口径 | Turbopack | webpack | 说明 |
|---|---|---|---|
| L1 pump 内 hydration 等待段 | 31 ms | 27 ms | **仅**初始脚本全部 eval 完成后在 pump 中检测到 `effect-ran` 的时间，**不含**脚本下载与 eval |
| L1 首屏分段累加近似合计（HTML 抓取 + 脚本下载 + 脚本 eval + hydration 段） | 3 + 6 + 264 + 31 ≈ **304 ms** | 2 + 5 + 248 + 27 ≈ **282 ms** | 分段相加的近似值（脚本在 loopback 下逐个下载并 eval，另有 5 ms 轮询 sleep 粒度），非单一连续计时器跨度 |
| L2 Chromium 从 `Page.navigate` 起算的端到端 hydration | **154 ms** | **153 ms** | 单一墙钟跨度（含浏览器导航、网络、HTML/CSS 解析、V8 执行与 hydration） |
| L2 页面 `domContentLoadedEventEnd` / `loadEventEnd` | 18.4 ms / 85.5 ms | 11.7 ms / 80.4 ms | `performance.getEntriesByType('navigation')` |

测试页面规模很小（SSR HTML 5.7 KB、约 49 个初始 DOM 节点），以上数字**不可外推到大型 Next.js 应用**。Boa 0.22 是纯解释执行（无 JIT），React 19 + Next runtime 全部初始脚本 eval 在 release 构建下合计约 264–248 ms，在小型页面上是可用的起点；但大型 vendor 包、动态加载密集应用的峰值表现仍需更大基准测试验证。

### 4.3 L1 桥接层排障演进（8 个真实阻断点及修复）

以下每一步都来自真实报错日志；其中第 7、8 步补齐后把 SPA 从“硬导航回退/静默不提交”推进到了“完整 RSC 客户端路由往返成功”：

| # | 现象 / 真实错误字符串（截断） | 根因 | 桥接层修复 |
|---|---|---|---|
| 1 | `RuntimeLimitError: reached the maximum number of recursive calls on this execution` | 缺 `PromiseRejectionEvent` 导致 core-js 判定环境异常并强上 Promise polyfill，覆盖原生 Promise 后自递归 | 补 `PromiseRejectionEvent` 构造器，保留 Boa 原生 Promise |
| 2 | Turbopack chunk key 变成 `/_next/http://127.0.0.1:3123/...`，`registerChunk` 永久 pending | 初版 `document.currentScript` 被设为 URL 字符串，而 Turbopack 读取 `.src` 得到 `undefined` 再拼接 | `document.currentScript` 返回真实的 `<script>` Element wrapper |
| 3 | 异步 chunk 注册静默 rejection：`ReadableStream is not defined`（仅通过 `HostHooks::promise_rejection_tracker` 观测到） | Boa 无内置 Web Streams，Promise 拒绝被异步边界吞掉 | prelude 实现最小 `ReadableStream`/`ReadableStreamDefaultReader` 并接入 `response.body` |
| 4 | `right-hand side of 'instanceof' should be an object, got undefined`；`c.rel.toLowerCase()` 报 `cannot convert 'null' or 'undefined' to object`；`removeAttributeNode` 处 `not a callable function` | React DOM 探测 `HTMLIFrameElement`、link 元素 `rel` 属性反射、以及 live `attributes`（NamedNodeMap）缺失 | 补齐 HTML 元素子类构造器、常用反射属性与 `attributes` 集合接口 |
| 5 | `Minified React error #418 ... args[]=HTML`（hydration 不匹配） | 交付 `aiweb-core::html` 解析器**丢弃 HTML 注释节点**，而 React 19 用 `<!--$-->`/`<!--/$-->` 注释作为 segment 边界锚点 | POC 在解析前把 HTML 注释替换为占位标签、解析后恢复为 `nodeType=8` 节点（**交付落地需原生保留注释节点**） |
| 6 | 受控 input 输入后 `#echo` 不变 | React `onChange` 依赖 `'oninput' in el` 探测与原型 `value` descriptor 追踪值变化 | 补齐 `'oninput' in el` 与原型 `value` getter/setter 语义 |
| 7 | Link 点击后 `navigation_log` 出现 `location.assign:/about`（硬导航回退），`about_title = null`（对照证据 `*_before_rsc_headers.json`） | 初版 `fetch` 用交付 `HttpFetcher`（GET-only、无法带 `RSC: 1` 自定义头）→ 服务端回 `text/html` 而非 RSC；且 prelude 里 `resp.body` 写死为 `null`（`makeByteStream` 未接上），Flight `createFromFetch` 无法 `getReader()` | 改为纯 `std` TcpStream HTTP/1.1 客户端（支持自定义 `RSC: 1` 头、`Accept-Encoding: identity`、chunked 解码、307 跟随，严格限制 `127.0.0.1`/`localhost`），并把 `makeByteStream` 接到 `resp.body` → 服务端返回 `text/x-component` |
| 8 | 补齐头之后 Turbopack SPA 仍停在首页，动态脚本报错：`Error: chunk path empty but not in a worker`（来自 `2-ue40fbvxqhl.js`） | Turbopack chunk 自注册时通过 `document.currentScript.src` 推断 chunk 路径；L1 只对初始静态脚本设置了 `currentScript`，动态插入脚本 eval 时忘了设置，导致 chunk 未注册、模块 Promise 悬挂 | 在 `engine.rs` 动态脚本 eval 前后设置 `document.currentScript` 为该 `<script>` wrapper 并复位为 `null` → 动态 chunk 成功注册，SPA 往返立即打通 |

**演进链关键启示**：第 7 步修复后 webpack 版 SPA 即先行打通，Turbopack 版暴露了更深一层的 runtime 差异（对 `currentScript` 的动态脚本场景依赖），修复第 8 步后两者均通过。这说明兼容障碍**不是 React 19 本身不可运行**，而是大量细碎但强约束的宿主行为契约；任何一处偏差都会表现为“静默 pending”或框架硬回退。

## 5. 静态 Web API 依赖面扫描（产物实证）

对 Turbopack 与 webpack 的全部客户端 `.next/static` JS 做了 62 类宿主 API 标识符出现统计（`evidence/p21_nextjs_compat/web_api_surface.json`）：

- **API 覆盖广度**：Turbopack 命中 **37/62** 类；webpack 命中 **40/62** 类。出现频率最高的族为：`fetch`/`Request`/`Response`/`Headers`/`ReadableStream`/`TransformStream`（Fetch + Streams 族）、`URL`/`URLSearchParams`、`location`/`history`、`FormData`/`Blob`/`File`/`FileReader`、`MutationObserver`/`IntersectionObserver`、`TextEncoder`/`TextDecoder`、`MessageChannel`/`queueMicrotask`、`AbortController`、`performance`、`crypto`/`subtle`。
- **动态字符串编译特性为零**：Turbopack 产物中 `eval(` 命中 **0**、`new Function` 命中 **0**；webpack 产物同样均为 **0**（webpack 另检出 `import(` 3 处，生产运行走其 runtime 包装）。这意味着宿主**不需要实现运行时任意字符串编译（CSP `unsafe-eval`）**即可支撑这两个 React 生产包。
- **RSC 客户端硬依赖 Streams**：在 Turbopack RSC chunk（`1ib9wa53olj9k.js` 与 `1w998bag4a2ul.js`）中实测存在多处 `getReader()`、`await reader.read()`（解构 `{done, value}`）、`new ReadableStream({ async pull(c) ... })` 调用，以及 `createFromFetch`（两文件合计 3 处）与 `createFromReadableStream`（合计 4 处）入口。因此宿主若只给字符串 `text()` 而不实现 `response.body` 的流式读取接口，客户端路由会在协议层直接断裂。

## 6. L2 Chromium CDP 对照基线与 L0 补充事实

### 6.1 L2 Chromium 158（纯 `std` RFC 6455 CDP 客户端驱动，零第三方 Rust crate）

| 指标 | Turbopack | webpack |
|---|---|---|
| hydration 完成（`__HYDRATED__>=1` 且 `effect-ran`） | true（154 ms） | true（153 ms） |
| 真实鼠标点击 `inc` 计数 | `"0"` → `"1"` → `"2"`（`counter_worked=true`） | `counter_worked=true` |
| 受控输入结果 | live `.value` = `rust-next`，HTML `value` 属性也被 React 19 同步为 `rust-next`，`#echo` = `echo:rust-next` | `input_worked=true` |
| SPA 客户端路由进入 `/about` 且 `__SPA_MARKER__` 不变 | true | true |
| 客户端路由返回 `/` 后的 `#count` | `"0"`（返回预渲染路由时组件计数恢复初始态） | 另测 L1 回跳后 `#inc-btn` 存在且 SSR 文本恢复 |
| 客户端脚本资源 decoded 字节合计 / 脚本资源数 | 469,932 B / 7 个（含动态 chunk） | 458,543 B |
| 浏览器关闭与进程残留 | `Browser.close` 优雅退出，残留本 profile Chrome 进程 = **0** | 残留 = **0** |

截图证据：`evidence/p21_nextjs_compat/l2_home_turbopack.png`（SHA-256 前 16 位 `7b53d80a07107517`，完整哈希见 `summary.json`）与 `evidence/p21_nextjs_compat/l2_home_webpack.png`。截图由 L2 子代理生成时目视检查过页面正常渲染（子代理自报，不作为兼容验收依据）。

### 6.2 L0 交付 `BrowserSession` 的其他实测细节

- 首次 `navigate("http://127.0.0.1:3123/")` 耗时 411.2 ms（含首次连接与资源/布局初始化）；`activate_ref` 点击 `<Link>` 跳转 `/about` 仅 **4.426 ms**（到达 `http://127.0.0.1:3123/about`）；随后 `can_go_back=true`、`go_back()` 返回布尔 `true`，返回后 URL 为 `http://127.0.0.1:3123/`。
- `input` 的 SSR DOM 属性为 `id=name-input value=init`（初始 SSR HTML 状态）；AI 快照文本大纲完整包含 `# XT Next Fixture / SSR ready / inc 0 ssr-only / echo:init / Go About (/about)`。
- 对纯 std 交付内核而言，Next.js 的“服务端渲染多页站点”阅读体验与链接可达性已经可用，短板集中在“交互逻辑全部依赖客户端 JS”这一现代 React 框架本质属性上。

## 7. 产品化落地差距与路线决策建议（需人类治理决策，本轮未执行）

若目标是把“浏览器能跑 Next.js 站点”从仓库外 POC 推进到正式产品，有三条现实路线及其硬约束：

| 路线 | 做法 | 优势 | 硬约束 / 需突破的红线 |
|---|---|---|---|
| **R1：主进程内嵌 Boa（改交付依赖红线）** | 把 `boa_engine` 与 DOM 桥直接加进交付 workspace | 进程内直接改 `HtmlDocument`，无 IPC 延迟（本轮 L1 证明同进程路径可行） | **直接击穿纯 `std`、5 包、零第三方 crate 红线**：Boa 0.22 依赖闭包在 P20 已审计约 135 个包，需重做 SBOM、许可证审计、供应链审查与全部 ADR/DEC 签署；且单线程同步桥在 fetch/死循环时会卡死 UI，需要 worker 线程 + 看门狗隔离 |
| **R2：交付纯 `std` 外壳 + 独立进程外 Boa JS Worker（推荐预研方向，最贴合现有红线）** | 交付仓仍 5 包纯 `std`；Boa 宿主做成独立可执行程序（仓库外构建发行），通过 IPC 与 XINGTIAN 交换 DOM 变更与事件 | 交付 crate 依赖图保持纯 `std`；天然进程隔离（承接 P20 路线 B 已验证的 Job Object 256 MiB 内存限额 + 外部墙钟看门狗 kill/reap，worker 冷启动 p50 26.7ms） | **DOM IPC 往返次数爆炸**：React hydration/单次 render 会触发大量 DOM 属性/子节点读写（本轮 L1 快是因为同进程直接改 `HtmlDocument`）；要可用必须设计“批量 DOM mutation 命令流 + 本地读缓存/影子镜像”协议，工程复杂度高于同进程桥 |
| **R3：继续纯 `std` CDP 接外部 Chromium（路线 C 延伸）** | 用已验证的纯 `std` CDP 桥驱动外部 Chromium 完整跑 Next.js，XINGTIAN 做 AI 工具面与编排 | **立即可用**，完整覆盖所有 Next.js 能力（本轮 L2 已证），零 JS 引擎维护负担 | 不是纯 Rust 内核（依赖外部 Chromium/Chrome），非本征自研渲染与 JS 引擎；且 HTTPS/TLS 与网络边界由 Chromium 自身网络栈执行，绕过交付 `HttpFetcher`/`EgressPolicy` 边界 |

**无论选哪条自研路线，DOM/HTML 与网络层都必须补的公共基础**：
1. `aiweb-core::html` 解析器支持**保留 HTML 注释节点**（`NodeKind::Comment`）——React 19 hydration 的硬性前提（当前丢弃注释直接触发 React #418）。该改动本身纯 `std` 即可实现、不引第三方 crate，但涉及交付代码与快照/解析测试，需单独立项走完整门禁。
2. 真正的 HTMLScriptElement 生命周期与 `document.currentScript` 语义：脚本执行期间正确指向当前脚本元素、支持动态插入 `<script>` 的加载/执行回调与错误事件分发。
3. 完整 `Node`/`Element` 反射与集合契约：`NamedNodeMap`（live `attributes`）、`nodeName`/`nodeValue`、`cloneNode`、正确的 `instanceof` 原型链与 `HTML*Element` 构造器族。
4. WHATWG Streams + Fetch 解耦：宿主 `HttpFetcher`/`PageFetcher` 当前仅支持无自定义头 GET，无法发出 Next 必需的 `RSC: 1`、`Next-Router-State-Tree` 等请求头；需扩展自定义 header、取消（AbortSignal）与非阻塞/流式响应读取（避免 L1 POC 的同步阻塞 fetch 卡住事件循环）。
5. 事件循环与宏/微任务调度器：将 Promise jobs（`context.run_jobs()`）、timers（带 HTML5 4ms 嵌套 clamp）、`queueMicrotask`、`MessageChannel`、`requestAnimationFrame` 与渲染帧统一调度，并配进程级墙钟看门狗防止死循环拖死宿主。

## 8. 已声明的 POC 边界与不可外推事项

1. L1 的 DOM/BOM/Streams/EventTarget/timers/fetch 是 POC 手写的 polyfill + native 绑定层（3,286 行），**不在交付 crate 内**，也不代表交付 `aiweb-core` 原生具备这些 API。
2. L1 的 `fetch` 是同步阻塞 TcpStream 一次性收全量响应后封装成单个 chunk 推入 `ReadableStream`——**不是渐进式网络流**；大型流式 SSR/Suspense 场景与慢网络下的表现未验证。
3. L1 中 `location`/`history` 是内存 shim；SPA 后 DOM 变化是真实 React 渲染结果，但 `history.back()`/`go()` 的 popstate 恢复、页面滚动位置恢复、页面后退缓存（BFCache）等完整浏览器历史行为本轮未测。
4. 布局与 CSSOM 被简化：`getBoundingClientRect` 返回固定矩形、`getComputedStyle` 为简化 stub；不涉及 Next.js 对响应式 CSS 的依赖测试。
5. 未实现/未验证：`type="module"` 原生 ES module 图执行（本页脚本均按 classic script eval）、Web Workers、WebAssembly、IndexedDB、Service Worker、`next/image` 图像优化、Server Actions POST 变更（本轮只测 GET RSC 导航）、大型第三方组件库的复杂 DOM 操作。
6. L2 Chromium 使用自身网络/TLS/JS 栈并绕过 XINGTIAN `HttpFetcher`/`EgressPolicy`；测试仅用 loopback URL 与 `--host-resolver-rules` 应用层约束，不是 OS 级网络命名空间隔离。
7. 所有结果均为合成 fixture 的本地回环 POC 测量，**不构成浏览器兼容性认证、安全沙箱验收或发布出关证据**；`G-*`、`AC-*` 与 `release_gate` 门槛保持原状。

## 9. 交付红线与治理核验结果

| 核验项 | 实测结果 |
|---|---|
| 交付 `Cargo.lock` 包数量 | 5（5 包纯 `std` 零第三方 crate 不变） |
| `Cargo.toml` / `Cargo.lock` / `LICENSE` / `SBOM.json` / `test_registry.json` / `run_all.*` / `release_gate.py` 等 tracked 文件改动 | 0（`git status` / `git diff HEAD` 无任何 tracked 文件被修改） |
| `MANIFEST.sha256` 对照 HEAD blob 哈希匹配 | 42/42 |
| `cargo fmt --all -- --check` | rc=0 |
| `python tests/scripts/release_gate.py` | rc=4（仍为 BLOCKED） |
| `python tests/scripts/probe_release_readiness.py` | rc=4（仍为 BLOCKED） |
| `tests/results/verified_execution.json` | 未创建 |
| 56 项群组测试与 `G-*`/`AC-*` 状态 | 未触碰（`test_registry.json` 与治理索引零改动，保持 `未执行` 与 `false`） |
| ADR / DEC / LICENSE 代签 | 无（全部 ADR 保持 `DRAFT_PENDING_SIGNATURE` 原状） |
| 测试服务与浏览器清理 | 两个 Next.js `next start`（端口 3123、3124）在取证后均已停止，`netstat` 确认无监听；L2 关闭后残留 Chrome 进程均为 0 |
| 仓库外 POC 位置 | `F:/XINGTIAN_next_poc/`（保留源码、构建缓存与原始运行产物，便于复跑；node_modules/target 未提交进交付仓） |

## 10. 复现步骤

前置：Node.js v22（实测 v22.23.4）、Rust toolchain（离线已有 Boa 0.22 缓存于 `CARGO_HOME=E:\DevCache\cargo`）、Playwright Chromium 158（L2 用，路径 `C:/Users/leo19/AppData/Local/ms-playwright/chromium-1254/chrome-win64/chrome.exe`）。所有临时目录/target/npm cache 请放在剩余空间充足的磁盘（本轮用 F 盘）。

```bash
# 1. Fixture 站点（源码在 evidence/p21_nextjs_compat/fixture_site/）
# 复制到仓库外工作目录（例如 F:/XINGTIAN_next_poc/site）后：
npm ci
npm run build                                  # Turbopack
./node_modules/.bin/next start -H 127.0.0.1 -p 3123 &
# webpack 变体（在另一份源码目录用 junction 共享 node_modules 或独立 npm ci）：
node node_modules/next/dist/bin/next build --webpack
node node_modules/next/dist/bin/next start -H 127.0.0.1 -p 3124 &

# 2. L0 纯 std 交付内核探针（仓库外 crate，依赖 path = F:/XINGTIAN/crates/aiweb-core）
cd src_archive/cargo_l0 && cargo build --release --offline
./target/release/l0_ssr_poc.exe http://127.0.0.1:3123/ F:/out/l0_ssr.json

# 3. L1 Boa DOM 桥 POC（依赖 boa_engine 0.22 + boa_parser 0.22 + aiweb-core path）
cd src_archive/cargo_l1 && cargo build --release --offline
./target/release/cargo_l1.exe self-test F:/out/l1_selftest.json
./target/release/cargo_l1.exe parse-scan <site>/.next/static F:/out/l1_parse.json
./target/release/cargo_l1.exe run-page http://127.0.0.1:3123/ F:/out/l1_exec.json 8000
./target/release/cargo_l1.exe run-page http://127.0.0.1:3124/ F:/out/l1_exec_wp.json 8000

# 4. L2 纯 std CDP 对照（零第三方 crate）
cd src_archive/cdp_l2 && cargo build --release --offline
./target/release/cdp_l2.exe http://127.0.0.1:3123/ F:/out/l2_cdp.json F:/out/l2.png

# 5. 清理：停止上述两个 next start 进程；L2 自身已通过 Browser.close 回收 Chromium。
```

## 11. 证据文件索引（全部位于本仓库）

本报告正文数值均由脚本直接读取落盘 JSON 生成，关键布尔断言通过脚本核验（非人工誊抄）：

| 路径 | 内容 |
|---|---|
| `evidence/p21_nextjs_compat/summary.json` | 三层实测汇总矩阵、版本、计时口径说明、POC 边界与治理核验结果 |
| `evidence/p21_nextjs_compat/l0_ssr.json` | L0 交付 `BrowserSession` 实测原始 JSON |
| `evidence/p21_nextjs_compat/l1_bridge_selftest.json` | L1 DOM 桥自身正确性自测（click/microtask/setTimeout/引用相等/`instanceof`） |
| `evidence/p21_nextjs_compat/l1_parse_turbo_static_all.json` | Boa 对 Turbopack 全部 `.next/static` JS 的 script/module 解析结果 |
| `evidence/p21_nextjs_compat/l1_parse_turbo_chunks_subdir.json` | Boa 对 Turbopack chunks 子目录的解析结果（初轮口径） |
| `evidence/p21_nextjs_compat/l1_parse_webpack.json` | Boa 对 webpack 全部 `.next/static` JS 的解析结果 |
| `evidence/p21_nextjs_compat/l1_exec_turbo.json` | L1 最终版：Turbopack 脚本执行、hydration、计数、输入、SPA 往返结果 |
| `evidence/p21_nextjs_compat/l1_exec_webpack.json` | L1 最终版：webpack 脚本执行、hydration、计数、输入、SPA 往返结果 |
| `evidence/p21_nextjs_compat/l1_clean_matrix.json` | L1 两种打包器干净汇总指标 |
| `evidence/p21_nextjs_compat/l1_exec_turbo_before_rsc_headers.json` | 对照证据：补自定义 RSC 请求头/响应流之前的 Turbopack 结果（触发 `location.assign` 硬回退） |
| `evidence/p21_nextjs_compat/l1_exec_webpack_before_rsc_headers.json` | 对照证据：补自定义 RSC 请求头/响应流之前的 webpack 结果 |
| `evidence/p21_nextjs_compat/l2_cdp_turbopack.json` | L2 Chromium CDP 对照原始 JSON（Turbopack） |
| `evidence/p21_nextjs_compat/l2_cdp_webpack.json` | L2 Chromium CDP 对照原始 JSON（webpack） |
| `evidence/p21_nextjs_compat/l2_home_turbopack.png` 与 `l2_home_webpack.png` | L2 渲染完成后截图 PNG |
| `evidence/p21_nextjs_compat/web_api_surface.json` | 客户端产物 62 类 Web API 静态出现统计与动态执行特征统计 |
| `evidence/p21_nextjs_compat/build_inventory.json` | 版本、HTML script 引用顺序、全部静态 JS 文件大小与 SHA-256 清单 |
| `evidence/p21_nextjs_compat/next_build_turbo.log` 与 `next_build_webpack.log` | 两次生产构建完整控制台日志 |
| `evidence/p21_nextjs_compat/fixture_site/` | Next.js 测试应用全部源码、`package.json`、`package-lock.json` 与复现说明 |
| `evidence/p21_nextjs_compat/src_archive/` | 三个仓库外 Rust POC crate 的 `Cargo.toml`、`Cargo.lock` 与全部 `src`（含 L1 的 1,587 行 `prelude.js`），不含 `target` |

## 12. 签署栏（留白，代理不代签）

本报告为 POC 实测证据文档，状态保持 `DRAFT_PENDING_SIGNATURE`；其中涉及是否引入 Boa 依赖、是否突破纯 `std` 红线、HTML 解析器注释节点语义变更等产品化决策，均需人类委员会与法律/安全责任人正式评审并亲自签署。

| 角色 | 姓名 / 签署 | 日期 |
|---|---|---|
| 架构评审（人类） |  |  |
| 安全评审（人类） |  |  |
| 法务 / 许可证责任人（人类） |  |  |
