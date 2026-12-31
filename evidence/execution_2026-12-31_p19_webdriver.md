---
document_id: AIPWE-P19-EVD-WEBDRIVER-001
title: P19-01 WebDriver 静态补缺执行证据
date: 2026-12-31
status: DRAFT_PENDING_SIGNATURE
---

# P19-01 WebDriver 静态补缺执行证据

> 分支：`wp-p19-webdriver`；worktree：`F:/XINGTIAN_wt/p19-webdriver`（未触碰 `F:/XINGTIAN` 主工作区）。
> 本证据记录本地纯 `std` HTML/CSS 子集引擎上的 WebDriver 子集补缺与局部变异证伪结果，**不构成 Chromium/WebKit 兼容声明、不构成正式 Linux 沙箱 ST 出关或安全验收**。引擎无 JavaScript、默认 `LoopbackOnly`、HTTPS 不支持；`tests/results/red_green_matrix.json`、`MANIFEST.sha256`、`test_registry.json`、`Cargo.toml`、`Cargo.lock`、`LICENSE`、`SBOM.json`、`run_all*`、SEC/契约测试均零改动；`CANONICAL_OPS` 保持 **31** 项不变，未新增池 op。

## 1. 变更文件与所有权边界

| 文件 | 变更内容 | 边界说明 |
| --- | --- | --- |
| `apps/aiweb-console/src/webdriver_compat.rs` | `tag name` 白名单 locator、`enabled`/`selected` 真实属性、`GET /element/{id}/screenshot` 路由与 `element_screenshot` | 本包独占文件 |
| `apps/aiweb-console/src/headless_pool/ops_observe.rs` | `op_screenshot` 可选参数 `element_ref` 及其私有辅助段（`resolve_screenshot_target_node`、`element_crop_region`、`crop_bgra_rows`）与 1 行 `BrowserSession` import | 仅改截图函数与私有辅助段；P18-01 strip 渲染函数 `render_scaled_screenshot_bgra` 逐字节未改 |
| `apps/aiweb-console/tests/p15_webdriver_tests.rs` | 3 个既有测试/夹具适配：`find_element_wraps_standard_key_and_empty_multiple_returns_array` 增 `xpath is not supported` message 断言；`element_interaction_and_introspection_routes` 的 `element_info` mock 按 `attr` 返回 `disabled`/`selected`；`explicitly_unsupported_operations_never_touch_pool` 移除已上线元素截图路径（测试函数数仍 13，全部通过） | 本包独占文件 |
| `apps/aiweb-console/tests/p19_webdriver_tests.rs` | 24 个新增独立集成测试（自动发现，不改 `Cargo.toml`） | 新增文件 |

`headless_api.rs` **未改**：已核实 `resolve_route` 的 flat `screenshot`（`GET`/`POST`）与 `/api/v1/sessions/{sid}/screenshot` 走 `build_args`，将 query/JSON body 键原样透传给 `pool.execute`（仅 `wait_ms` 做整数解析），无参数白名单。MCP `browser_screenshot` 的输入 schema 归 `mcp_catalog.rs` 本包未改；池层 `element_ref` 为可选参数，不传时输出与旧版完全一致。`p18_mcp_schema_tests.rs` 10/10 通过，`p18_pool_admission_tests.rs` 23/23 通过。

## 2. API 路由表（WebDriver 前缀 `/session/{sid}`，`{value: ...}` 包络）

| 方法与路径 | 池 op 与关键参数 | 200 成功值 | 主要错误（W3C `error` / HTTP） |
| --- | --- | --- | --- |
| `POST /element`、`POST /elements`（`using:"tag name"`） | `find_elements`：`selector=<lowercase tag>`（含 `:` 标签用 `"*"` 再按 `tag` 精确过滤），`limit=1`（单元素非 `:`）或 `500` | 单元素 `{"element-6066-11e4-a52e-4f735466cecf": "<ref>"}`；多元素为该对象数组（空结果 `[]`） | 非法标签名 HTTP 400 `invalid argument`（0 次池调用）；未知策略 HTTP 400 `invalid argument` 且 message 含 `xpath is not supported`（0 次池调用）；无匹配 HTTP 404 `no such element`（单元素） |
| `GET /element/{id}/enabled` | `element_info`：`element_ref=percent_decode(id)`、`attr:"disabled"` | `true` 或 `false`（规则见 §4） | 旧 generation/失效快照引用 HTTP 404 `stale element reference`；节点不存在 HTTP 404 `no such element`；非 GET 405 `unknown method`（0 次池调用） |
| `GET /element/{id}/selected` | `element_info`：`element_ref`、`attr:"selected"` | `true` 仅 `<option>` 有 `selected` 属性；其余 `false` | 同上 |
| `GET /element/{id}/screenshot` | `screenshot`：`element_ref`（percent 解码后的池 ref）、`highlight_refs:false`、`full_page:false` | `value` 为标准 base64 PNG 字符串（复用池返回的 `data_base64`） | 0 面积/完全超可见区 HTTP 400 `invalid argument`（附 `aiweb_code:"invalid_argument"`）；stale ref HTTP 404 `stale element reference`；无匹配 selector HTTP 404 `no such element`；非 GET 405（0 次池调用） |
| `GET /screenshot`（回归不变） | `screenshot`：`highlight_refs:false`、`full_page:false`，**不带** `element_ref` | `value` 为整幅视口 PNG base64 | 既有错误映射不变 |

`/api/v1` 路由入口（`headless_api::handle_request`）把 `/status`、`/session`、`/session/...` 原样委派给 `handle_webdriver_request`，上述端到端用例已同时覆盖直调 `handle_webdriver_request` 与经 `handle_request` 分派两条路径。

## 3. `tag name` 白名单与 selector 注入防护规则

1. `value` 必须为非空字符串。字节级校验：首字符必须 `is_ascii_alphabetic()`；后续字符必须为 `is_ascii_alphanumeric()` 或 `-`、`_`、`:`。
2. 因此明确拒绝：空串、首尾/内部任意空白（空格、`\t`、`\n`）、逗号 `,`、组合器 `>`/`+`/`~`、引号 `'`/`"`、尖括号 `<`/`>`、圆括号 `(` / `)`、方括号 `[`/`]`、`#`、`.`、`/`、`*`、反斜杠、花括号、非 ASCII 字符、数字开头（如 `1div`）以及 `"div, a"`、`"div a"`、`"input[type=text]"`、`"script>"` 等选择器拼接载荷。校验失败在 WebDriver 层返回 HTTP 400 `{"value":{"error":"invalid argument","message":...,"stacktrace":""}}`，**绝不调用池**（MockPool 断言 `calls` 增量 == 0）。
3. 通过后统一 `to_ascii_lowercase()`。普通标签（含自定义元素如 `my-widget`）直接作为 CSS tag selector 传给池 `find_elements`（池 `doc.tag_name` 本身已小写化，HTML `<DiV>`/`<DIV>`/`<DIV>` 混写源码可命中）。由于池 CSS parser 将顶层 `:` 视为伪类分隔符而 `:` 又在本次合法标签字符白名单内，含 `:` 的合法标签（如 `ns:card`）用 `selector:"*"`、`limit:500` 查询池后按返回项 `tag` 字段 `eq_ignore_ascii_case` 精确过滤（Mock 测试覆盖）。
4. 未知 `using`（`xpath`、`id`、`tag_name`、`TAG NAME` 等）维持原拒绝分支：HTTP 400 `invalid argument`，message 保留 `"xpath is not supported"` 子串（原错误串中该子串与现有断言精确格式保留），0 次池调用。`css selector`/`css`/`link text`/`partial link text` 行为不变。

## 4. `enabled` / `selected` 口径与边界

- **`enabled`**：调用一次池 `element_info`（`attr:"disabled"`，返回中同时含 `tag` 与 `attr_value`）。**目标元素自身 `disabled` 属性存在**（`attr_value` 非 `null`，无论属性值是 `""`、`"disabled"` 还是 `"false"`）→ `false`；**不存在** → `true`。非交互元素按同一属性存在性规则处理（普通无 `disabled` 的 `<div>` 为 `true`；显式带 `disabled` 属性的 `<div>` 为 `false`）。
  - 明确不模拟：祖先 `<fieldset disabled>` 向下传播、祖先 `<optgroup disabled>`、表单 owner 状态、CSS `:enabled`/`:disabled` 选择器与样式语义。代码 doc 注释已写明。
- **`selected`**：调用一次池 `element_info`（`attr:"selected"`）。仅当元素 `tag`（不区分 ASCII 大小写比较）为 `option` **且** `selected` 属性存在（`attr_value` 非 `null`）时返回 `true`；非 `<option>` 元素一律返回 `false`（W3C 语义）。
  - 固定口径为 **DOM 初始 `selected` 属性存在性**（与 DOM 初值属性一致；`form_value.rs` 模型只维护 `<select>` 的字符串 live value、不改动 DOM 属性，也不为单个 `<option>` 维护独立 selected live 位）。因此不宣称模拟用户交互后 live selectedness 的完整 HTML 状态机；代码注释已写明。
- 两个端点在池 `element_info` 返回 `stale_element_reference`/`stale_snapshot`/`no_such_element` 时原样经 `pool_err_response` 映射为既有 W3C 错误（HTTP 404），真实池导航换代后的旧 `e<gen>-<node>` 已实测 404 `stale element reference` 不回归。

## 5. `screenshot` `element_ref` 引用解析、坐标公式与固定错误码

### 5.1 引用解析（池层 `resolve_screenshot_target_node`）

`element_ref` 未传或为 JSON `null`：走原路径，输出字段与字节内容与旧版完全一致（同会话同参数下 `data_base64`/`sha256` 逐字节相等已测试）。显式传入时必须是非空字符串（trim 后非空），支持三种现有池引用/定位形式：

1. `@ref`：调 `session.resolve_ref` 解析最新 snapshot 引用到 `node_id`；失效映射 `PoolError::from_engine_message`（`stale_snapshot` / `no_such_element`）。
2. `e<generation>-<node_id>`（首段数字形如 `e` 后接数字）：`parse_element_ref` 解析；`gen != session.generation()` 返回 HTTP 409 `stale_element_reference`（带 hint，与 `op_element_info` 一致）；节点或 tag 不存在返回 HTTP 404 `no_such_element`。
3. 其他非 `@`/非 `e<digit>...` 字符串按 CSS selector 处理：`selector_query` 首个匹配节点；语法错误映射 `invalid_selector`（池 HTTP 400），无匹配映射 `no_such_element`（池 HTTP 404）。

### 5.2 当前截图渲染方式与 `scroll_y` 坐标公式

先读代码确认的事实：P18-01 后 `op_screenshot` 的 `full_page:false` **是视口截图**（`draw_w = round(viewport_width)`，`draw_h = round(viewport_height)`，`effective_scroll = session.scroll_y()`）；`full_page:true` 时源区域从文档顶开始（`effective_scroll = 0`，`draw_h = clamp(content_height.ceil(), viewport_height, 8000)`）。`render_scaled_screenshot_bgra(layout, effective_scroll, draw_w, draw_h, rendered_w, rendered_h)` 每个 strip 调用 `paint_to_bgra(layout, effective_scroll + sy0, ...)`，因此**渲染缓冲第 0 行已经对应文档纵坐标 `effective_scroll`**（若按 `max_width` 缩放，`rendered_w < draw_w` 且 `rendered_h` 同比例缩放）。

设目标元素的文档空间布局矩形为 `R = (x, y, w, h)`（`find_node_rect` 返回文档坐标，`element_info` 的 `viewport_rect.y = rect.y - scroll_y` 也印证这一点）：

- 可见截图源区域（文档坐标）：`V = [0, draw_w] × [effective_scroll, effective_scroll + draw_h]`。
- 可见交集端点（**按可见交集裁剪，交集为空即拒绝**）：
  - `ix0 = max(x, 0)`，`iy0 = max(y, effective_scroll)`
  - `ix1 = min(x + w, draw_w)`，`iy1 = min(y + h, effective_scroll + draw_h)`
- 输出缩放系数：`scale_x = rendered_w / draw_w`，`scale_y = rendered_h / draw_h`。
- 映射到已渲染视口缓冲的像素偏移（**关键：`scroll_y` 在此处扣除一次**）：
  - `local_x = ix0 * scale_x`
  - `local_y = (iy0 - effective_scroll) * scale_y`（`full_page:false` 时 `effective_scroll == scroll_y`）
  - `bw = min(rendered_w, max(1, round((ix1 - ix0) * scale_x)))`，`bh` 同理
  - `bx0 = min(rendered_w - bw, floor(max(local_x, 0)))`，`by0 = min(rendered_h - bh, floor(max(local_y, 0)))`
- 最终输出 PNG 宽高为 `(bw, bh)`（默认 `max_width` 不触发缩放时即可见交集 `(round(ix1-ix0), round(iy1-iy0))`）。若忽略 `scroll_y` 写成 `local_y = iy0 * scale_y`，会把文档坐标直接当视口缓冲坐标，裁剪落到背景/相邻色块行——实测滚动后中心像素由目标绿 `[24,160,88,255]` 错采成蓝色背景 `[32,48,160,255]`（M1 变异红）。

### 5.3 固定错误码与部分越界策略

- **部分超出截图区域**：按可见交集 `I = R ∩ V` 裁剪，交集像素宽高 > 0 即返回（IHDR 宽高等于 `(bw, bh)`）。已测试顶部越界 20px 的 `#deepbox` 只输出剩余可见高度。
- **固定失败 token（写死）**：池错误码统一为 **`invalid_argument`**（`http_status = 400`）用于：
  1. 显式 `element_ref` 为空串/纯空白（或非字符串，`opt_str` 报 `argument 'element_ref' must be a string`）；
  2. 元素 `rect` 不存在（如 `display:none` 无布局矩形）或 `w <= 0`/`h <= 0`/非有限值（0 面积或无效面积）；
  3. 元素与可见截图源区域交集为空（完全在当前视口上方或下方等超视口情况，包括 `full_page:true` 超全页源区）。
- **WebDriver 映射**：经既有 `pool_error_to_w3c`，`invalid_argument` → **HTTP 400 + `"error":"invalid argument"`**，并附 `aiweb_code:"invalid_argument"`；`stale_element_reference`/`stale_snapshot` → HTTP 404 `"stale element reference"`；`no_such_element` → HTTP 404 `"no such element"`；`invalid_selector` → HTTP 400 `"invalid argument"`。所有上述口径均有池层与 WebDriver 层双重断言。

## 6. 测试、静态门禁与治理只读核验（实测）

环境：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p19-webdriver`、`CARGO_BUILD_JOBS=6`，所有 cargo 命令 `--offline`。未运行 `run_red_green_gate.py` 主入口/`main()`/`sync_isolated_worktree()`。

| 检查项 | 实测结果 |
| --- | --- |
| `cargo test -p aiweb-console --all-targets --offline` | **rc=0**；40 个测试目标 `test result: ok.`；合计 **435 passed; 0 failed**（日志留存于 target 目录外仓库外路径 `F:/XINGTIAN_wt/targets/p19-webdriver/final_aiweb_console_all_targets.log`）。其中 `p15_webdriver_tests` **13 passed**，`p19_webdriver_tests` **24 passed**；P17/P18 合入测试（含 P18 schema 10、P18 admission 23、长轮询 13 等）全部通过 |
| 新增/改写测试数核算 | 独立新增 **24** 个（≥14）；`p15_webdriver_tests.rs` 中改写适配既有测试 **3** 个（xpath 错误串测试、enabled/selected 路由断言所在测试、unsupported 数组测试）；新增+改写合计 **27**（≥16）。未删除任何既有 `#[test]` 函数（`p15` 仍 13 个） |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | **rc=0**（无 `bool_assert_comparison`、无 warning） |
| `cargo fmt --all -- --check` | **rc=0**（仅用 `rustfmt --edition 2021` 格式化本包 4 个 Rust 文件，diff hunk 均在本包函数段内） |
| 门禁预检（`importlib.util` 调 `preflight_mutations(Path(worktree), m.MUTATIONS)`） | **0 错误**；额外逐条核验 **98/98** 条 `fixed` 片段在 LF 规范化源码中 `count == 1`（本包改动文件不在官方 98 项 `file` 列表中，未触碰任何既有 `fixed`） |
| 27 个 `tests/scripts/validate_*.py`（与 `run_all.sh` 相同默认无参调用方式逐一运行） | **27/27 rc=0** |
| `python tests/scripts/release_gate.py` | **rc=4**（预期 BLOCKED：无真实 Linux 沙箱 `verified_execution.json`；治理门槛未伪造） |
| `CANONICAL_OPS` / 禁改文件 | `CANONICAL_OPS` 保持 31 项（`caps.rs` 无 diff）；`headless_api.rs`、`mcp_catalog.rs` 等全部无 diff；`tests/results/red_green_matrix.json` 零改动；未改 `MANIFEST.sha256` |

## 7. 局部变异证伪明细（3/3 红→字节恢复→绿）

方法：Python 最小脚本（存于仓库外 `F:/XINGTIAN_wt/targets/p19-webdriver/p19_local_mutations.py`）直接修改本 worktree 内源文件 bytes，机器可读记录存于 `p19_local_mutations.json`（`all_passed: true`）。每次先备份原始 bytes 与 SHA-256，断言替换片段恰出现 1 次；写入变异后定向跑单个 `--exact` 测试（`cargo test --offline -j 6 -p aiweb-console --test p19_webdriver_tests <test> -- --exact --nocapture`），确认 **rc=101**、含 `panicked at` 断言失败与 `test result: FAILED.`、无 `error[E`/链接编译错误（`compile_error=False`）；随后在 `finally`/顺序恢复中写回原始 bytes 并核对 **SHA-256 完全一致** 且 bytes 相等，再复跑同一测试确认 **绿 rc=0**。

（实测备注：沙箱 supervisor 在测试子进程退出后会短暂持有刚执行的测试 exe 句柄，因此脚本在各次 cargo 调用间留出数秒释放窗口并确保恢复文件 mtime 晚于变异二进制，避免 `LNK1104` 链接锁与 cargo mtime 新鲜度误判运行旧二进制；最终 3 项一次干净通过，无任何 `LNK1104`/编译错误计入红。）

| 编号 | 文件与变异替换 | 定向测试 | 原文件 SHA-256（恢复后完全相同） | 变异红（rc=101，断言失败，非编译错） | 恢复绿 |
| --- | --- | --- | --- | --- | --- |
| M1 元素截图忽略 `scroll_y` | `ops_observe.rs`：`let local_y = (iy0 - view_top) * scale_y;` → `let local_y = iy0 * scale_y;` | `pool_element_screenshot_after_scroll_maps_scroll_y_and_pixels` | `5b018db2c427b62bc455698d7186327f1d267a56cb4c74337c81d7e492357b94` | **rc=101**；`pixel (55,35) mismatch in 110x70`：`left: [32, 48, 160, 255]`（蓝色背景行）≠ `right: [24, 160, 88, 255]`（目标绿）；`0 passed; 1 failed` | rc=0 |
| M2 `tag name` 未做字符白名单 | `webdriver_compat.rs`：`    if !valid {` → `    if false && !valid {`（跳过白名单拒绝直接透传） | `tag_name_comma_space_and_combinator_injection_rejected_without_pool` | `926344c321649d38908b88ecb583ecf8e3936fa0d0eb137e615bba0088d7b589`（M2/M3 同一源文件恢复态 SHA） | **rc=101**；`"div, a"` 载荷透传给 mock 后返回 404 而非 400：`assertion left == right failed: body={"using":"tag name","value":"div, a"}`，`left: 404` / `right: 400`；`0 passed; 1 failed` | rc=0 |
| M3 `enabled` 恒 `true` | `webdriver_compat.rs`：`        return ok_value(JsonValue::Bool(!attr_present));` → `        return ok_value(JsonValue::Bool(true));` | `enabled_reads_disabled_attribute_presence_via_element_info` | `926344c321649d38908b88ecb583ecf8e3936fa0d0eb137e615bba0088d7b589` | **rc=101**；`enabled_reads_disabled_attribute_presence_via_element_info` 内 `assert!(!get_bool_value(&pool, "btn-dis-empty", "enabled"))` panic（`assertion failed`），`0 passed; 1 failed` | rc=0 |

文档签名：____________________　日期：____________（`DRAFT_PENDING_SIGNATURE`）
