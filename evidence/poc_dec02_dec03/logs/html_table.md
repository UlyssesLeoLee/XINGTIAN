| ID | 输入（截短） | html5ever vs 自研 body 子树 | tag F1 / edge F1 | 结构差异结论 |
|---|---|---|---|---|
| H01_adoption_b_i | `<b><i>x</b>y</i>` | 不一致 | 0.500 / 0.444 | 不一致：html5ever 走 adoption agency 生成兄弟 `<b><i>x</i></b>` 与 `<i>y</i>`（均在 body 内）；自研无 adoption agency，`y` 留在 `<b>` 内（见原始树 `b(i("x"), text("y"))` 与 h5 对照）。 |
| H02_table_foster_div | `<table><div>x</div><tr><td>1</td><…` | 不一致 | 0.667 / 0.429 | 不一致：html5ever 将 `<div>` foster parent 到 `<table>` 前（body 子节点），并隐式插入 `<tbody>`；自研把 `<div>` 留在 table 内、直接挂 `<tr>`。 |
| H03_p_autoclose | `<p>a<p>b` | 一致 | 0.571 / 0.500 | body 子树一致（body_exact=true）：两者都把 `<p>a<p>b` 自动闭合为两个兄弟 `<p>`；整树差异仅因 html5ever 补 html/head/body。 |
| H04_implicit_head_body | `<title>T</title><div>X</div>` | 不一致 | 0.571 / 0.500 | 不一致：html5ever 把 `<title>` 放进隐式 `<head>`、`<div>` 放进 `<body>`；自研把 `<title>` 与 `<div>` 都平铺在 Document 根下（title 文本仍可读取）。 |
| H05_nested_a | `<a href='1'>a<a href='2'>b</a>c</a…` | 不一致 | 0.571 / 0.364 | 不一致：html5ever 忽略嵌套 `<a>` 起始标签并闭合前者，得到两个兄弟 `<a>` 加文本 `c`；自研保留 `<a href="2">` 嵌套在 `<a href="1">` 内部。 |
| H06_nested_form | `<form id=a><form id=b><input name=…` | 不一致 | 0.500 / 0.333 | 不一致：html5ever 忽略嵌套 `<form id=b>`（仅 1 个 form，input 归属外层 form）；自研生成嵌套双 form，input 在内层 form 内。 |
| H07_dup_attrs | `<div id=a id=b class='x' CLASS='y'…` | 一致 | 0.400 / 0.400 | body 子树一致（body_exact=true）：两者重复属性均“首值优先”（`id=a`、`class=x`）；整树差异仅骨架。 |
| H08_weird_attr_malformed_end | `<div =bad / foo=bar>z</ div>` | 不一致 | 0.400 / 0.400 | 不一致：HTML5 tokenizer 中 `<div =bad ...>` 生成属性名 `=bad`（自研因 `=` 非 attr name 字节而跳过成 `bad`）；`</ div>` 中 html5ever 视为非法结束标签并闭合 `<div>`，自研把 `</ div>` 字面文本留在 div 内。 |
| H09_utf8_entities | `<p>中文😀&nbsp;&#x0;&#x1F600;&copy;&b…` | 不一致 | 0.400 / 0.400 | 不一致：html5ever 解码完整 HTML5 named entities（`&nbsp;` 保留 U+00A0 非断行空格，`&copy;`→`©`），`&#x0;`→`U+FFFD`；自研把 `&nbsp;` 转成 ASCII 空格、`&copy;` 原样保留为字面文本（`html.rs:120-166`）。 |
| H10_implicit_tbody | `<table><tr><td>1</td><td>2</td></t…` | 不一致 | 0.667 / 0.571 | 不一致：html5ever 在 `<table>` 与 `<tr>` 之间插入隐式 `<tbody>`；自研直接 `table > tr`。 |
| H11_foster_text | `<table>abc<tr><td>ok</td></tr></ta…` | 不一致 | 0.600 / 0.333 | 不一致：html5ever 将表格内游离文本 `abc` foster parent 到 table 之前并插入 `<tbody>`；自研把 `abc` 作为 table 的首个文本子节点。 |
| H12_nonvoid_selfclose | `<div/>after<span>s</span>` | 不一致 | 0.571 / 0.286 | 不一致：HTML5 忽略非 void `<div/>` 的自关闭标志，后续 `after` 与 `<span>` 都成为 `<div>` 子节点；自研尊重 `self_closing` 立即闭合 div，使 `after` 与 `span` 落在根级。 |
| H13_li_autoclose | `<ul><li>1<li>2</ul>` | 一致 | 0.667 / 0.727 | body 子树一致（body_exact=true）：两者都把 `<li>1<li>2` 闭合为两个兄弟 `<li>`（自研 `close_open_li` 规则与本案一致）。 |
| H14_table_form | `<table><form><tr><td>x</td></tr></…` | 不一致 | 0.667 / 0.500 | 不一致：HTML5 “in table” 模式下 `<form>` 特殊处理为空 form 元素挂于 table 下（不形成 form 包含 tr 的开放栈嵌套），tr 进入隐式 tbody；自研把 tr/td 嵌进 `<form>` 内且 tbody 缺失。 |
| H15_rawtext_script | `<script>if(a<b){x='</script>'}afte…` | 不一致 | 0.400 / 0.333 | 不一致：两者都在首个 `</script>` 结束 script（内容为 `if(a<b){x='`），但 html5ever 将 script 归入隐式 `<head>`、剩余文本 `' }after()` 归入 `<body>`（实际文本见原始树），自研把 script 和尾部文本平铺在根。 |
| H16_malformed_lt | `<div>a < b <!doctype html><p>c</p>` | 一致 | 0.571 / 0.667 | body 子树一致（body_exact=true）：游离 `<`、错位 `<!doctype html>`（自研跳过、html5ever 忽略 body 内 doctype token）及 `<p>` 结果在 body 层一致；整树仅骨架差异。 |
| H17_select_in_table | `<table><select><option>o</select><…` | 不一致 | 0.667 / 0.444 | 不一致：html5ever 对 `<table><select>` 触发 foster parenting 将 `<select><option>` 放到 table 前、table 留空；自研把 `<select>` 保留在 table 内。 |
| H18_deep_unclosed | `<section><h3>head<div>body</sectio…` | 一致 | 0.667 / 0.667 | body 子树一致（body_exact=true）：本案 `</section>` 截断开放栈使 h3/div 闭合，文本 `tail` 落根/body；整树仅 html/head/body 骨架差异。 |
