# `aiweb-headed` 冻结薄壳定位与 `aiweb-ego` lib+bin 结构说明（P17-03）

- `document_id`：AIPWE-DESIGN-P17-03-SHELL-001
- 日期：2026-12-31
- 依据：`docs/plans/Post_P16_Development_Plan_v1.0.md` §2 D-6、§3.4、§5.1（P17-03）、§8.1、§9
- 性质：工程结构说明文档（非 WBS 变更、非 SEC 目录变更、非出关/安全验收证据）

## 1. `aiweb-headed`：冻结的 P10 fixture 展示薄壳（决策 D-6）

`aiweb-headed` 正式定位为**冻结的 P10 fixture 展示薄壳**：

- **保留 crate、保留二进制壳（`src/main.rs`）、保留 lib 薄壳（`src/lib.rs`，crate 名 `aiweb_headed`）**。
- **不投新功能、不删除、不并入 `aiweb-ego`**（也不并入 `aiweb-console`）。

必须保留的硬约束原因：

1. **5 包供应链硬编码**：`validate_supply_chain.py` 与 `Cargo.lock` 钉死工作区恰好 5 个包（`aiweb-core`、`aiwebctl`、`aiweb-console`、`aiweb-headed`、`aiweb-ego`，版本 `0.1.0`、零第三方依赖）；删除或合并 `aiweb-headed` 会立即击穿供应链校验与 `Cargo.lock`（本阶段严禁改 `Cargo.toml`/`Cargo.lock`）。
2. **P10 历史 WBS 钉点**：`tests/scripts/validate_wbs_phase10.py` 断言 `apps/aiweb-headed/Cargo.toml` 与 `apps/aiweb-headed/src/main.rs` 均存在。因此薄二进制入口 `src/main.rs` 必须保留（历史 P10 WBS 文档本身不改）。
3. **SEC v1.8 目录钉点**：`validate_sec_catalog_v18.py` 钉死 24 个 P10 守卫函数名与 `apps/aiweb-headed/tests/` 下的测试文件路径（`headed_contract_regressions.rs`、`headed_window_regressions.rs`）。因此测试文件名与测试文件内顶层守卫函数名保持不变。
4. **6 项官方红绿门禁**：98 项官方红绿门禁中有 6 项针对 `aiweb-headed`（原 `main.rs` 2 项、`model.rs` 2 项、`contract.rs` 2 项，编号 #44–#49）。lib 化后 #44/#45 的 `file` 字段由 `apps/aiweb-headed/src/main.rs` 指向承载 `run_cli`/`parse_cli` 的 `apps/aiweb-headed/src/lib.rs`，其余 4 项路径不变。

诚实边界：`aiweb-headed` 只是本地静态展示夹具（纯 `std`、零第三方依赖、不依赖 `aiweb-core`），**不是**真实浏览器、无头内核、DOM/JS/布局/渲染引擎、OS 沙箱或网络安全验收证据。

## 2. `aiweb-ego`：lib+bin 双 target 结构

`aiweb-ego` 采用标准 Cargo 自动发现的 lib+bin 双 target（不修改 `Cargo.toml`/`Cargo.lock`）：

- `apps/aiweb-ego/src/lib.rs`（lib target `aiweb_ego`）：
  - 声明全部 9 个 `pub mod`：`browser_window`、`contract`、`ego`、`render3d`、`scene3d`、`toon_chrome`、`win32`、`window`、`workspace`；
  - 承载 `HELP_TEXT`、`Mode`、`Cli`、`parse_cli`、`run_cli` 以及原 `main.rs` 的 `unit_main_cli` 单元测试（`#[cfg(test)]`）；
  - 各模块内的 `use crate::...` / `use super::...` 自然以 lib crate 根解析，无需任何 `#[path]` 兼容别名。
- `apps/aiweb-ego/src/main.rs`（bin target `aiweb-ego`）：薄二进制入口，仅执行
  `std::process::exit(aiweb_ego::run_cli(&std::env::args().collect::<Vec<_>>()))`。

`aiweb-headed` 同样采用 lib+bin 双 target 薄壳形态：`src/lib.rs`（lib target `aiweb_headed`）声明 `pub mod contract; model; win32; window;` 并承载 `parse_cli`/`run_cli` 与单元测试；`src/main.rs` 仅调用 `aiweb_headed::run_cli`（满足 WBS v10 对 `src/main.rs` 路径的存在性要求）。

## 3. 测试去 `#[path]` 与门禁映射原则

- 12 处测试 `#[path]` 全部清零（由 12 → 0）：
  - `aiweb-ego` 9 处 `#[path = "../src/main.rs"] mod app;` → `use aiweb_ego as app;`；1 处 `#[path = "../src/toon_chrome.rs"] mod toon_chrome;` → `use aiweb_ego::toon_chrome;`。
  - `aiweb-headed` 2 处 `#[path = "../src/main.rs"] mod app;` → `use aiweb_headed as app;`。
  - 原先 `include_str!("../src/main.rs")` 用于断言 `run_cli` 分支与契约常量的源码级守卫，随实现迁移改为 `include_str!("../src/lib.rs")`，断言逻辑不变。
- 测试文件名不变、每个测试文件顶层 `#[test]` 函数名集合与基线（HEAD `054a4b9`）完全相等（12 个文件合计 149 个：ego 106、headed 43），SEC v1.8/v1.9/v1.10/v1.11 与 WBS 校验器零修改即通过。
- 官方红绿门禁脚本 `run_red_green_gate.py`：
  - 仅 #44、#45、#50 三条 dict 的 `"file"` 字段由 `src/main.rs` 改为 `src/lib.rs`；`target`（集成测试 `--test headed_contract_regressions` / `ego_contract_regressions`）、`test`、`package`、`fixed`、`mutant` 全部不变。
  - 未新增 `"lib": true` 字段（`--lib` 模式属后续 P18-04 S2 范围），也未给 ego/headed 增加 `"bin": true`（三者 `bin` 均为默认 `false`，运行 `--test` 集成目标，避免 `--bin` 编译薄壳 `main.rs` 而漏测 lib）。
  - `MUTATIONS` 总数保持 98、顺序不变，`preflight_mutations` 0 错误（98 条 `fixed` 片段 LF 规范化后均 `count == 1`）。
- `tests/results/red_green_matrix.json` 不由本 WP 局部改写或提交；由主会话合并收口时统一运行官方门禁生成。
