---
document_id: EVIDENCE-P22-FIX-02-2027-01-01
title: WP-FIX-02 对抗式审核 HIGH ADV-04/ADV-05 与 MEDIUM ADV-06 修复实测证据
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
document_state: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
evidence_scope: POC_EVIDENCE_ONLY_NOT_ACCEPTANCE
date: 2027-01-01
baseline_commit: 2a7b52b
branch: wp-fix-02-http
worktree: F:/XINGTIAN_wt/fix-02-http
---

# WP-FIX-02 对抗式审核 HIGH ADV-04/ADV-05 与 MEDIUM ADV-06 修复实测证据

> **效力声明（最高优先级）**：本文 `status` 为 `DRAFT_PENDING_SIGNATURE`，证据口径 `POC_EVIDENCE_ONLY_NOT_ACCEPTANCE`。以下均为本地回环夹具与隔离 worktree 的工程实测与红绿变异证伪，**不是**浏览器兼容性认证、**不是** OS 安全沙箱证明、**不是**安全验收、**不是**发布出关证据。未触碰任何红线文件，未代签任何 ADR/DEC/SEC 文件，主工作区 `F:/XINGTIAN` 零改动。

## 1. 修复范围与实现要点

严格限定 5 个文件（3 源码 + 2 集成测试）：

1. **MEDIUM ADV-06 — `crates/aiweb-core/src/http_stream.rs`**
   - `ChunkStage::Size`（`http_stream.rs:336`）：解析出 `size` 后立即校验 `size <= self.max_body_bytes.saturating_sub(self.decoded_bytes)`，超限直接 `self.fail("body_too_large: chunked body exceeds max ...")`，不进入 `ChunkStage::Data`。
   - `ChunkStage::Data`（`http_stream.rs:355`）：`want = limit.min(remaining).min(budget)`，其中 `budget = max_body_bytes - decoded_bytes`；`want == 0` 时返回 `body_too_large`。`ContentLength` 与 `Eof` 分支同样把 `want` clamp 到剩余预算。任意调用方传 `usize::MAX` 都不会触发 `vec![0u8; huge]` capacity overflow panic。
   - 守卫测试：`p22_http_stream_tests.rs:1079`（`ffffffffffffffff` + `read_chunk(usize::MAX)` 与累计预算子用例）、`p22_http_stream_tests.rs:1121`（合法 128 字节块 + `read_chunk(usize::MAX)` 分配上限）。

2. **HIGH ADV-05 — `crates/aiweb-core/src/http_client.rs`**
   - `exchange_on_stream`（`http_client.rs:762`）：把 `te.to_ascii_lowercase().contains("chunked")` 改为与 `http_stream.rs:870-880` 一致的严格单 token `chunked` 校验（大小写不敏感、单 token），`gzip, chunked` / `chunked, chunked` / `xchunked` 统一返回 `unsupported_transfer_encoding: ...`。
   - `read_chunked_body` trailer 循环（`http_client.rs:947`）：增加与 `read_header_block` 一致的 UTF-8 与 CR/LF/NUL/非 TAB 控制字符校验，拒绝 `chunk_trailer_invalid_characters`。
   - `http_client.rs:747` 官方 98 项变异 #63 精确 `fixed` 锚点 `            if len > self.max_body_bytes {` 字节未变。
   - 守卫对比测试：`p22_http_stream_tests.rs:1141`，对 `fetch()`（缓冲路径）与 `open_stream()`+`read_all()`（流路径）逐一比对 6 组恶意响应与 1 组合法控制响应。

3. **HIGH ADV-04 — `crates/aiweb-core/src/js_runtime/install.rs`**
   - `had_backup` / `backup_dir` 在 `verify_managed_installation` 与 post-install `--runtime-info` probe/版本校验**全部通过之后**才删除（`install.rs:327,344`）。
   - 任一校验失败时：`fs::rename(&target_dir, &staging_dir)` 挪走失效安装，再 `fs::rename(&backup_dir, &target_dir)` 回滚既有有效安装，清理临时目录后返回原错误；无备份的新装失败时删除失效目标目录。
   - 守卫测试：`p22_js_runtime_tests.rs:1151`（B 路复现：先装有效 0.22.0，用不同字节、pre-probe 相同但装后 probe 报 0.99.0 的有效源 overwrite，断言 `js_runtime_post_install_probe_mismatch` 且旧 exe 字节/SHA-256/收据完整恢复、根目录无残留）。

## 2. 验证结果

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`（`cargo clippy -D warnings`）：通过。
- `cargo test -p aiweb-core --offline --all-targets`：通过，44 个测试目标 / 711 个用例全 `ok`。
- `run_all.sh` 末尾 27 项 Python 校验器：27/27 OK，0 FAIL。
- 官方 98 项变异锚点：`tests/scripts/run_red_green_gate.py` `preflight_mutations() == errors: []`；#63 `fixed` 锚点（`http_client.rs:747`）唯一且字节不变。
- 红线文件 `git status` 零改动；仅上述 5 文件 + `evidence/p22_fix_mutations/wp_fix_02.json` + 本文。

## 3. 红绿变异证伪（5 项守卫，5/5 通过）

归档：`evidence/p22_fix_mutations/wp_fix_02.json`（含 old/new/fixed 锚点、red/green 输出尾部、原始/恢复 SHA-256）。严格判据：`red rc=101` 且输出含 `test result: FAILED`（编译错误/LNK1104 一律不计）；字节精确恢复 SHA-256 一致；`green rc=0`。

| ID | 变异点（fixed → new） | 守卫测试 | red rc | green rc | SHA-256 恢复 |
| --- | --- | --- | --- | --- | --- |
| M1 ADV06-size-cap | 删除 `Size` 阶段剩余预算校验 | `adv06_huge_chunk_size_rejected_before_data_stage_without_panic` | 101 (`FAILED`) | 0 | 一致 |
| M2 ADV06-want-clamp | `want = limit.min(remaining).min(budget)` → `limit` | `adv06_read_chunk_usize_max_clamps_want_to_remaining_budget` | 101 (`FAILED`) | 0 | 一致 |
| M3 ADV05-strict-te | 单 token `chunked` → `contains("chunked")` | `adv05_buffered_and_stream_paths_agree_on_strict_te_and_trailer_control_chars` | 101 (`FAILED`) | 0 | 一致 |
| M4 ADV05-trailer-ctrl | 删除 trailer 控制字符校验 | 同上 | 101 (`FAILED`) | 0 | 一致 |
| M5 ADV04-backup-restore | 在校验前提前删除 `backup_dir` | `adv04_overwrite_failure_rolls_back_previous_valid_installation` | 101 (`FAILED`) | 0 | 一致 |

超时保护：每次 cargo 调用重定向到 `F:/XINGTIAN_wt/tmp_fix/*.log`，超时按 `taskkill /PID <pid> /T /F` 杀进程树。M5 初次 180s 超时因并行工作树 release 构建占满 CPU 导致，调整超时至 600s 后单独重跑并合并归档，全部 5 项红绿严格通过。
