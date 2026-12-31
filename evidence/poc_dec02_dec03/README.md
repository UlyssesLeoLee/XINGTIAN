# GOV-POC-A（DEC-02 / DEC-03）仓库外隔离 POC 证据归档索引

- **授权来源**：Owner 于 2026-12-31 确认 Post-P16 总体计划 §12.2 决策门 **D-4**（授权在交付仓库之外 `F:/XINGTIAN_poc/` 开展上游 DEC-02 JS 引擎与 DEC-03 HTML/CSS 候选组件隔离实验，含经 crates.io 下载已核对版本与许可证的候选包；严禁改动交付 workspace 依赖与任何 `Cargo.toml`/`Cargo.lock`）。
- **证据状态**：本目录全部评估结论均为 **`DRAFT_PENDING_SIGNATURE`**，待人类架构/内核/安全/QA/要件委员会评审决定“冻结 / 退回补证 / 维持未冻结”。代理评估建议为 **Boa 0.22.0 退回补证（维持 DEC-02 未冻结）**、**html5ever 0.40.1 parser 退回补证（维持 DEC-03 未冻结，不采用 `markup5ever_rcdom` 作生产 DOM）**、**Stylo 0.26.0 维持未冻结（本周期不做全量编译 spike）**。
- **与交付仓库的关系**：本目录只是 POC 证据的只读归档副本。原始 POC 工程源码、Cargo 缓存解析产物与独立构建 `target` 仍保留在仓库外 `F:/XINGTIAN_poc/`（本归档不含 `target` 编译产物）。本归档**不修改交付 workspace 依赖、不引入任何第三方 crate、不改变任何 ADR/DEC 签署状态、不构成能力已交付声明**；仓库 `Cargo.lock` 仍为 5 个纯 `std` 工作区包。
- **相对路径对照说明**：报告原文按 `F:/XINGTIAN_poc/` 为根引用 `logs/...`、`boa_results.json`、`dec02-boa/...` 等相对路径；在本目录内已按相同相对层级归档，报告内相对文件引用均可直接在本目录下打开。报告中的 `F:/XINGTIAN/...` 绝对路径仅指向交付仓基线 `054a4b9` 的只读对照源文件（当前仓库对应文件路径为 `crates/aiweb-core/...`），不在本归档内复制交付仓源码。

## 目录内容索引

- `POC_REPORT_DEC02_DEC03.md`：主实验证据报告（与 `F:/XINGTIAN_poc/POC_REPORT_DEC02_DEC03.md` 字节一致；frontmatter `status: DRAFT_PENDING_SIGNATURE`，文末 §9 签署表保持空白）。
- `poc_summary.json`：POC 环境、版本与交付仓前后哈希汇总。
- Boa 结果与闭包：`boa_results.json`（四类红绿用例、微任务顺序、40 次冷启动原始样本与 RSS）、`boa_license_closure.json`（135 全目标 / 131 Windows 包许可证闭包）、`boa_metadata.json`（cargo metadata 原始输出）。
- HTML/Stylo 结果与闭包：`html_cases_results.json`（18 个畸形 HTML 用例完整规范化树与 `body_exact`/F1 结果）、`html_license_closure.json`（35 全目标 / 30 Windows 包许可证闭包）、`html_metadata.json`、`stylo_license_closure.json`（142 第三方包、14 个 MPL-2.0 只读闭包）。
- 可复现源码与脚本（仅 POC 独立工程，不在交付 workspace 内）：
  - `license_audit.py`：许可证闭包汇总与审计脚本。
  - `dec02-boa/`：`boa_engine = "=0.22.0"`、`default-features = false` 隔离 harness（`Cargo.toml`/`Cargo.lock`/`src/main.rs`/`examples/probe_default_globals.rs`）。
  - `dec03-html/`：`html5ever = "=0.40.1"` + `markup5ever_rcdom = "=0.40.1"` 对比 harness（`Cargo.toml`/`Cargo.lock`/`src/main.rs`）。
  - `stylo-probe/`：Stylo metadata 只读探测工程清单与空壳 `src/main.rs`（未编译 Stylo）。
  - `trait-red/bad_impl.rs`：`HtmlBackend` trait 错误签名编译红测样本（实测 `rustc rc=1`）。
- `logs/`：完整保留原 POC `logs/` 下全部日志与元数据快照，覆盖：
  - 环境、交付仓零改动完整性核对（`environment_info.txt`、`delivery_hashes_before.txt`、`delivery_hashes_after.txt`、`delivery_integrity_check.txt`）；
  - Boa 绿套件与 rc（`boa_green.log`、`boa_green_rc.log`）、4 项红测日志与 `boa_red_rcs.log`、跨 Context 泄漏与默认/host 死循环子进程日志（`boa_child_*.log`）、默认全局检查、依赖树与 crates.io API 快照；
  - HTML 绿套件与 rc（`html_green.log`、`html_green_rc.log`）、4 项红测日志与 `html_red_rcs.log`（几何 oracle 缺失保持 `partial_oracle_not_installed`）、依赖树与 crates.io API 快照；
  - 许可证汇总（`license_summary.txt`、`license_audit_stdout.log`）与 Stylo 只读 metadata/tree（`stylo_metadata.json`、`stylo_metadata.stderr.log`、`stylo_tree.txt`）；
  - 中间构建日志（如 `boa_build.log`、`boa_full_build*.log`、`boa_minimal_build*.log`、`html_full_build.log`）原样保留以便审计追溯报告 §8.2/§8.3 的全部引用；早期失败日志覆盖或 harness 中间迭代错误的说明以报告 §8.3 原文为准。
