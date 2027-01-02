---
document_id: EVIDENCE-ADVERSARIAL-REVIEW-2027-01-01
title: Phase 22 交付对抗式审核（红队证伪与主会话独立复核）
version: 1.0.0
status: DRAFT_PENDING_SIGNATURE
document_state: ADVERSARIAL_REVIEW_ONLY_NOT_ACCEPTANCE
evidence_scope: ADVERSARIAL_REVIEW_ONLY_NOT_ACCEPTANCE
date: 2027-01-01
reviewed_commit: 2a7b52bd34ac7318779aacf3f362c52397db3aa6
baseline_branch: dev
---

# Phase 22 交付对抗式审核

> 证据口径：`ADVERSARIAL_REVIEW_ONLY_NOT_ACCEPTANCE`。本轮只做红队证伪与证据链核验，不修复代码、不代签任何 ADR/DEC、不置位任何门槛、不修改治理红线文件、不推送。四路子代理在各自独立 worktree（`F:/XINGTIAN_wt/adv-{gov,core,boa,evidence}`）作业并已全部清理；主工作区保持 `2a7b52b` 零代码改动。主会话对全部高危结论做了独立复核，不采信子代理自报。

## 1. 总览判定

- **治理红线：未击穿**。无代签、无门槛置位、56 项群组测试仍 `未执行`、`release_gate.py`/`probe_release_readiness.py` 均 `rc=4`、`MANIFEST.sha256` 42/42 匹配、根 workspace 5 包零第三方 crate、27 校验器同序、CI 未放宽、`main`(`b087c5e`) 与 `v0.14.0`(`111458ff`) 未动。
- **实现与证据链：存在 1 项 BLOCKER、4 项 HIGH、9 项 MEDIUM/LOW 真实问题**，其中 BLOCKER 为主会话亲手复现的 `--serve` 正常退出崩溃；另发现 2 项假红变异与官方门禁对 P22 零覆盖，导致“远端 CI 全绿”不能作为 P22 正确性的支撑证据。

## 2. 已证实缺陷清单

| ID | 级别 | 位置 | 实证与影响 | 建议 |
| --- | --- | --- | --- | --- |
| ADV-01 | BLOCKER | `runtimes/js-boa/src/rpc.rs:155,160,189,198`；`crates/aiweb-core/src/js_runtime/worker.rs:277-302` | `--serve` 在 Boa `Context` 与 TLS GC 句柄未清理时 `std::process::exit(0)`，退出触发 TLS 析构 UAF。主会话复现：`hello+shutdown` `rc=0`；`hello+init_page+shutdown` 与 `hello+init_page+EOF` 均 `rc=3221225477 (0xC0000005)`。对照 `selftest.rs:499-501` 已正确 `clear_context_locals(); rt.ctx.take(); drop(rt)`。`worker` 不检查退出码，`worker_rpc.rs:140` 因此假绿。 | 所有退出路径统一清理并 `drop(rt)` 后正常返回；`worker` 将非零退出视为错误。 |
| ADV-02 | HIGH | `evidence/p22_mutations/wp_p22_02.json` `mutations[0..1]`；`evidence/execution_2027-01-01_p22_rust_native_uv_runtime.md:98` | 8 项中 2 项 `red_rc=101` 非测试失败：M1 `LINK : fatal error LNK1104`，M2 `error[E0308] expected an array with a size of 12, found one with a size of 11`，均无 `test result: FAILED`。D 路重建 M2 复现同样编译错误。证据报告称“8/8 通过”，实为 6 项有效 + 2 项假红。 | 补做 M1/M2 的真实守卫变异（删除单条头字符串后须仍能编译且测试失败），或更正为 6/8 并重放。 |
| ADV-03 | HIGH | `tests/scripts/run_red_green_gate.py:138-1449`；`Cargo.toml:2`；`.github/workflows/ci.yml` | 98 项官方 `MUTATIONS` 对 `dom_tree.rs`/`http_stream.rs`/`json.rs`/`js_runtime`/`js-boa` 命中数 = 0；`runtimes/js-boa` 独立 workspace 不在根 5 成员内；CI 两 job 只跑根 workspace + 98 旧变异。远端 `53136605002` 全绿仅证明旧门禁零漂移，与 P22 新代码无关。 | 在官方门禁中新增 P22 守卫变异，并明确 CI 覆盖范围声明；外部运行时需单独门禁记录。 |
| ADV-04 | HIGH | `crates/aiweb-core/src/js_runtime/install.rs:336-349` | overwrite 安装在 `verify_managed_installation`/post-install probe 之前即 `fs::remove_dir_all(&backup_dir)`，失败无回滚。B 路实证 probe 失配后 `js_runtime_post_install_probe_mismatch`、`[old-install-restored] false`，既有有效安装被破坏。 | 全部验证通过后再删 `backup_dir`；失败时 `rename(backup_dir, target_dir)` 回滚。 |
| ADV-05 | HIGH | `crates/aiweb-core/src/http_client.rs:761-763,929-943` vs `http_stream.rs:870-880` | 缓冲路径 `te.to_ascii_lowercase().contains("chunked")` 且 trailer 不校验控制字符；流式路径严格单 token 校验。B 路实证 `Transfer-Encoding: gzip, chunked` 与 trailer `X-Bad: a\0b` 在 `fetch()` 返回 `Ok("hello")`，在 `open_stream()` 返回 `unsupported_transfer_encoding`。两条路径接受度分歧，存在请求/响应走私面。 | 共用严格 TE token 与 trailer 控制字符校验。 |
| ADV-06 | MEDIUM | `crates/aiweb-core/src/http_stream.rs:329-348,244-247` | `ChunkStage::Size` 解析后未校验 `size <= max_body_bytes - decoded_bytes`；`read_chunk` 以调用方 `max_bytes` 预分配。调用 `read_chunk(usize::MAX)` 配合远端 `ffffffffffffffff` 块长触发 `capacity overflow` panic。**主会话可达性修正**：仓库内两个调用点（`http_stream.rs:458`、`fetch_native.rs:869`）均固定 `16 * 1024`，因此交付路径不可触发 panic；属公共 API 防御缺口而非远端一键 RCE/崩溃。 | 解析 chunk-size 后立即校验剩余预算，`want` clamp 到剩余预算。 |
| ADV-07 | MEDIUM | `runtimes/js-boa/src/rpc.rs:188-190` | 响应 > 32 MiB 时 `write_frame` 失败直接 `exit(0)`，不回错误帧；C 路实证父端只见 `js_runtime_disconnected: eof`。 | 截断 `eval` 输出或回 `response_envelope_err(id, "js_frame_too_large")`。 |
| ADV-08 | MEDIUM | `crates/aiweb-core/src/js_runtime/worker.rs:99`；`runtimes/js-boa/src/main.rs:47-53`；`selftest.rs:548-555` | `config.serve_args` 原样透传，可传 `--self-test <任意路径>` 触发 `create_dir_all` + `fs::write`。C 路实证写入 `pwn_by_serve_args.json`。非新权限提升（能启动该 exe 者本可直接执行 `--self-test`），但宿主若向不可信租户暴露 `serve_args` 即为越权写。 | `serve_args` 白名单仅允许 `--serve`；`--self-test` 输出限定受控目录。 |
| ADV-09 | MEDIUM | `crates/aiweb-core/src/html.rs:381-399`；`dom_tree.rs:792-796` | 注释短闭合/错误闭合 `<!--->`、`<!-->`、`<!-- c --!>`、未闭合注释吞掉后续全部文档（`nodes=2 p_count=0 text_content=""`）；`create_comment("x--><script>...<!--")` 可序列化 breakout 注入标签。 | 实现 WHATWG 注释闭合规则；序列化时拒绝或转义含 `--`/`--!>` 的注释数据。 |
| ADV-10 | MEDIUM | `runtimes/js-boa/README.md:113,118,123-124`；`evidence/p22_js_runtime/drive.json` | 第 7 节实测数字与端口陈旧：声称 dev fixtures `3223/3224`、Turbopack `523/121/192 ms`、webpack `492/115/190 ms`；归档 `drive.json` 为生产构建 `3123/3124`、`508/130/190`、`494/126/186`。**主会话纠正子代理误判**：README 第 4/8 节的 JS/Rust 字节数与 SHA-256 均为 LF 规范化（git blob）口径，与 LF 归一化计算 100% 吻合（`streams.js` 143 行 6,688 B `480d98f0…`、`bootstrap.js` 126 行 7,118 B `05452d81…`、合计 `d80470d4…`、Rust src 378,145 B、tests 16,383 B），并非“过期哈希”。 | 仅同步第 7 节实测段落，并注明清单字节/哈希采用 LF 规范化口径。 |
| ADV-11 | MEDIUM | `evidence/execution_2027-01-01_p22_rust_native_uv_runtime.md:87-88` | 称 `drive` “18/18 `checks` 全 true”；`drive.json` 中 `turbopack`/`webpack` 各 **19** 项检查（全 true）。 | 更正为 19/19。 |
| ADV-12 | MEDIUM | `runtimes/js-boa/src/rpc.rs:79-83,91-95,110-114,164`；`timers_native.rs:35-49`；`events_native.rs:154-171`；`streams.js:79-96` | 时间参数无上限（`pump{"ms":9007199254740993}` 实测挂死，须 `taskkill /T /F`）；定时器 200,000 个 0.17s 注册成功无配额；`reader.closed` 仅在 `releaseLock` 解析、`pipeTo` 空实现、`tee` 返回 `[this,this]`；缺失/非法 id 静默归 0，非对象帧被当作 `method=""`。 | 时间参数上限 60s、定时器/监听器配额、补齐 `closed` 语义、严格校验 u64 id 与对象帧。 |
| ADV-13 | MEDIUM | `tests/scripts/run_red_green_gate.py:1457-1492,1579-1590` | `subprocess.run` 无 timeout 与进程树清理，挂起会阻断 `finally` 字节恢复；`preflight_mutations` 仅查 `fixed` 唯一（伪造路径仍 `errors: []`）；`classify` 可将空跑 `0 passed` 判为 `ok`。 | 加超时 + `taskkill /PID /T /F`、锚点存在性与目标有效性预检、要求 `passed > 0`。 |
| ADV-14 | MEDIUM | `docs/design/ADR-JS-001_Uv_Style_Managed_JS_Runtime.md:16`；`docs/WBS_Phase22_v1.0.md:15`；`apps/aiweb-console/tests/p22_docs_contract_tests.rs:424-427`；`tests/scripts/probe_release_readiness.py:280-300` | 明文“有意置于 `docs/design/` 而非 `docs/adr/`，避免改变 `probe` 扫描的未签署正式 ADR 数量”；探针报 20 项未签，实际未签决策文档 22 份。另 `DEC-02/03` 未冻结禁令（“不得实现真实 DOM/JS/布局”）与已落地的 `dom_tree.rs`/外部 Boa 运行时存在治理张力；`README.md:35` 低估 `sandbox-spike.yml` 的 `push` 触发面。无代签、rc 仍 4，但属治理计数规避与需人类裁决的边界。 | 由人类决定是否将 ADR-JS-001 纳入正式未签计数、是否解冻/修订 DEC-02/03、是否修正 README 触发面描述。 |
| ADV-15 | LOW | `runtimes/js-boa/src/selftest.rs:419-435,451-460`；`evidence/p22_js_runtime/self_test_result.json` | `r.text()`/rejection 计数使用 4s 轮询，子代理连跑 4 次出现 1 次 `rc=1 passed=false failures=2`；主会话连跑 5 次均 `rc=0 28/28`，属低可复现性时序抖动，非必现。 | 加确定性等待/重试并归档 env 与原始日志。 |

## 3. 主会话独立复核记录

1. **ADV-01 亲手复现**：使用已构建的 `runtimes/js-boa/target/release/xt-js-runtime.exe`，净环境（白名单 PATH/SystemRoot/TEMP/TMP）发送长度前缀 JSON 帧：
   - `hello + shutdown` → `rc=0`, `stdout_bytes=331`
   - `hello + init_page(about:blank) + shutdown` → `rc=3221225477 (0xC0000005)`, `stdout_bytes=394`
   - `hello + init_page(about:blank) + EOF` → `rc=3221225477 (0xC0000005)`, `stdout_bytes=351`
2. **ADV-02 直接读档**：`wp_p22_02.json` 8 项 `red_output_tail` 中仅 `mutations[2..7]` 含 `test result: FAILED`；`mutations[0]` 为 `LNK1104`、`mutations[1]` 为 `E0308`。
3. **ADV-05/B1/B3/B4 代码级核对**：`http_stream.rs:329-348`、`http_client.rs:761-763,929-943`、`install.rs:336-349`、`rpc.rs:145-205`、`selftest.rs:499-501`、`worker.rs:90-120`、`main.rs:40-60`、`html.rs:378-402`、`dom_tree.rs:788-800` 均与子代理描述一致。
4. **ADV-10 纠正误判**：按 LF 归一化重算 `streams.js`/`bootstrap.js`/`src/*.rs`/`tests/*.rs` 的字节数与 SHA-256，与 `runtimes/js-boa/README.md` 全部分毫不差；差异恰等于 CRLF 行数（143/126/11503/488），确认为口径未声明而非数据过期。
5. **ADV-11/14 复核**：`drive.json` 确为 19 checks × 2；`probe_release_readiness.py` 输出 `"20 unsigned governance decision files"`、`"DEC-02/03 not frozen/signed; real DOM/JS/layout implementation prohibited"`、`"rc": 4`。
6. **排除的怀疑**：无代签/冒充批准、56 项 `未执行`、`G-P22-1..4` 与 `AC-*` 全 `false`/`null`、`verified_execution.json` 不存在、`MANIFEST.sha256` 42/42、27 校验器同序、本地 `cargo test --workspace --all-targets` = 109 套件 / 1412 passed / 0 failed / 2 ignored、根依赖零第三方、`https` 在 socket 前拒绝、帧长度先校验后分配、`JsWorkerHandle` 超时 kill+reap 防串号、30 组恶意 JS 与 17 组畸形帧无桥 panic。

## 4. 建议处理优先级

1. **立即修复**：ADV-01（退出崩溃）→ ADV-04（安装回滚）→ ADV-05（TE/trailer 解析统一）→ ADV-02（重放 2 项假红变异）。
2. **门禁补强**：ADV-03（官方 98 项门禁纳入 P22 守卫变异）→ ADV-13（超时与空跑判定）。
3. **纵深防御**：ADV-06/07/08/09/12。
4. **口径与治理人类裁决**：ADV-10/11（文档数字同步）、ADV-14（ADR 计数与 DEC-02/03 张力）、ADV-15（自检确定性）。

本轮未修改任何源码、门禁、治理文档与 `MANIFEST.sha256`；待人类确认后再决定是否按上述优先级进入修复轮次。
