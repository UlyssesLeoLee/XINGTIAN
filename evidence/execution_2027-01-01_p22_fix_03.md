---
document_id: EVIDENCE-WP-FIX-03-2027-01-01
title: WP-FIX-03 对抗式审核 ADV-09 注释解析/序列化与 B 路 live_values 泄漏修复实测证据
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
evidence_scope: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
date: 2027-01-01
baseline_branch: 2a7b52b
work_branch: wp-fix-03-html
---

# WP-FIX-03 实测证据（ADV-09 + B 路 live_values 泄漏）

> **效力声明（最高优先级）**：本文 `status` 为 `DRAFT_PENDING_SIGNATURE`，证据口径 `POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`。所有结果仅为本工作分支（基线 `2a7b52b`）本地夹具级工程实测，**不是** WHATWG/Chromium 浏览器兼容认证、**不是** OS 安全沙箱或安全验收、**不是**发布出关证据。本代理未触碰任何红线文件，未代签任何 ADR/DEC/SEC/WBS 段落，未 merge/rebase/push。

## 1. 修复内容与语义权衡

严格仅修改 3 个文件：`crates/aiweb-core/src/html.rs`、`crates/aiweb-core/src/dom_tree.rs`、`crates/aiweb-core/tests/p22_dom_comment_tests.rs`（`layout.rs` 无需改动）；另新增 2 份本任务证据文件。

### 1.1 ADV-09 注释解析（`html.rs:210-228`、`html.rs:399-419`）

新增 `find_comment_end(bytes, start)`，按 WHATWG 注释结束状态扫描 `-->`、`--!>` 与多余的尾部 `-`（`<!-- a --->` → data `" a -"`），未闭合时保留到 EOF；在 `HtmlDocument::parse` 中前置处理 `<!-->` 与 `<!--->` 两种 abrupt-closing 空注释闭合。实测 `<!---><p>x</p>`、`<!--><p>y</p>`、`<!----><p>w</p>`、`<!-- c --!><p>z</p>`、`<!-- a ---><p>q</p>` 均正确产出 1 个注释节点与 1 个 `<p>`；`<!--oops<p>k</p>` 到 EOF 保留为单个 `Comment`；`script`/`style` raw text 中 `<!--` 仍不作为注释；归档 L0 React SSR `<!--$-->`、`<!--/$-->`、`<!--$?-->`、`<!--$!-->` 解析不变。

### 1.2 ADV-09 注释序列化 breakout（`dom_tree.rs:109-146`、`dom_tree.rs:238-250`）

HTML 注释内不解码字符实体，因此无法用 `&lt;` 等实体转义。采用**双层防御**：

1. **构造/变更层拒绝（fail-closed）**：`create_comment`、`set_node_value`、`set_data`、`set_text_content`（Comment）对包含 `--`（含 `-->`、`--!>`）、以 `>` 或 `->` 开头（abrupt-closing）、以 `-` 结尾的 data 返回 `Err("dom_invalid_comment_data")`，原数据不变。兼容性权衡：合法注释（含 `<!--raw & <tag>-->` 与全部 SSR 锚点）完全无损往返；通过 API 构造含非法 `--` 序列的注释从“静默允许注入”变为显式错误。
2. **序列化层规范化兜底**：`push_safe_comment` 供 `outer_html` 无条件调用。安全 data 逐字输出 `<!--{data}-->`（无损）；非法 data（来自 `HtmlDocument::nodes` 直接构造或解析 HTML 中的 `<!-- a --! b -->`）用空格分隔连续 `-` 并守护前导 `>`/`->` 与尾部 `-`，保证输出注释体内**不含任何 `--`**，故不可能出现 `-->`/`--!>` breakout。兼容性权衡：仅对非法数据有损规范化，且以确定性字符串替换代替丢弃节点。

### 1.3 B 路 live_values 泄漏（`dom_tree.rs:148-171` 及 detach 点）

新增迭代式、带 `nodes.len()` 步数上界的 `clear_live_values_subtree`，在 `remove_child`、`replace_child`、`set_text_content`、`set_inner_html` 脱离子树时递归清理整棵子树的 `live_values` 条目；**不修改 arena `NodeId` 编号、不调用 `Vec::remove`**，保持既有 tombstone 语义；移动节点（`insert_before`/跨父追加）不清理，仍保留 dirty 值。内部 `#[cfg(test)]` 单元测试 `dom_tree::tests::live_values_cleared_on_subtree_detach_without_renumbering` 直接读 `doc.live_values.len()`，不扩张公开 API，并覆盖 300 轮“创建 → 设大 dirty 值 → 追加 → 删除”循环后 map 归零。

## 2. 验证结果（均在本工作树执行）

环境变量：`CARGO_TARGET_DIR=F:/XINGTIAN_wt/fix-03-html/target`、`TEMP=TMP=F:/XINGTIAN_wt/tmp_fix`、`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=<rustc --print sysroot>/lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe`。

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | rc=0，无差异 |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | rc=0，0 警告 |
| `cargo test -p aiweb-core --offline --all-targets` | rc=0，710 passed / 0 failed |
| `cargo test --offline --workspace` | rc=0，**1415 passed / 0 failed**（基线 1412 + 新增 3 项守卫） |
| `crates/aiweb-core/tests/p22_dom_comment_tests.rs` | 23/23 passed（含 2 项新增 ADV-09 守卫） |
| 官方 98 项 `preflight_mutations()` | `errors: []`（98 个 `fixed` 锚点全部唯一存在） |

## 3. 红绿变异证伪（6/6）

归档：`evidence/p22_fix_mutations/wp_fix_03.json`。每项均在严格 `red rc=101` 且输出含 `test result: FAILED` 后按原始字节恢复，恢复后 SHA-256 与变异前完全一致，再跑 `green rc=0`；无超时，无需 `taskkill`。

| Guard | 变异点 | red rc / green rc | 原始字节恢复 |
| --- | --- | --- | --- |
| `adv09_comment_parser_abrupt_and_bang_closing` | `html.rs` 退回仅查 `-->` | 101 / 0 | SHA-256 一致 |
| `adv09_comment_serialization_normalization` | `dom_tree.rs` `outer_html` 退回裸 `<!--data-->` | 101 / 0 | SHA-256 一致 |
| `adv09_create_comment_rejects_unsafe_data` | 移除 `create_comment` 校验 | 101 / 0 | SHA-256 一致 |
| `adv09_set_character_data_rejects_unsafe_comment_data` | 移除 `set_character_data` Comment 校验 | 101 / 0 | SHA-256 一致 |
| `live_values_cleared_on_remove_child` | 移除 `remove_child` 子树清理 | 101 / 0 | SHA-256 一致 |
| `live_values_cleared_on_set_inner_html` | 移除 `set_inner_html` 旧子树清理 | 101 / 0 | SHA-256 一致 |

## 4. 红线与诚实边界

根/成员 `Cargo.toml`、`Cargo.lock`、`LICENSE`、`SBOM.json`、`test_registry.json`、`run_all.sh/ps1`、`release_gate.py`、`probe_release_readiness.py`、`run_red_green_gate.py`、`MANIFEST.sha256`、任何 ADR/DEC 签署栏、`SEC v1.0..11`、`docs/WBS_v1.0.md` 历史段落均零改动；`F:/XINGTIAN` 主工作区零改动；未执行 merge/rebase/push。本修复仅针对纯 `std` DOM 子集解析与序列化，不声称完整 HTML5 树构造或浏览器安全认证。
