# 许可证矩阵（License Matrix）

- 日期：2026-12-18
- 对应代码提交（`git rev-parse HEAD`）：`aac8ea3d0d63315297b05f73edc9f1eaae090346`
- 范围：`Cargo.toml` workspace 中的全部 crate（`aiweb-core`、`aiwebctl`）、Rust 标准库，以及当前第三方 Crate 的引入情况。
- 关联需求：NFR-018、FR-063；关联决策：DEC-03（解析/Styling/Layout 组件选型）。

## 1. 总览

| 对象 | 来源 | 许可 | 说明 |
|---|---|---|---|
| 项目自身代码（`aiweb-core`、`aiwebctl`） | 本仓库 | `LICENSE` 文件为 **MIT License**；`Cargo.toml [workspace.package]` 声明为 `MIT OR Apache-2.0` | 详见第 2 节的差异说明 |
| Rust 标准库 `std` | Rust 工具链（rustc） | **MIT OR Apache-2.0** 双许可 | 由工具链提供，不是 Cargo 包，不出现在 `Cargo.lock` 中 |
| 第三方 Rust Crate | crates.io 等外部仓库 | 无 | 当前**没有任何**第三方 Crate 依赖，因此无额外传递许可 |

## 2. 项目自身 LICENSE

仓库根目录 `LICENSE` 文件的实际内容是 **MIT License**，版权声明为 `Copyright (c) 2026 Ulysses Leo Lee`，包含 MIT 标准的授权与免责声明条款。

同时，根 `Cargo.toml` 的 `[workspace.package]` 段声明 `license = "MIT OR Apache-2.0"`，两个 crate 都通过 `license.workspace = true` 继承这一声明。也就是说：

- **文件层面**：仓库中只存在 MIT 许可文本，没有 `Apache-2.0` 许可文本；
- **清单层面**：crate 元数据声明为 MIT/Apache-2.0 双许可。

本矩阵如实记录这一差异，不做推测性修正。当前以仓库实际存在的 `LICENSE` 文件（MIT）作为已落地的许可文本；若后续要兑现双许可声明，需补充 Apache-2.0 许可文件，或将清单声明收敛为与 `LICENSE` 一致的 `MIT`。此项属于待办，不在本次 P1-04 的文件新增范围内。

## 3. Rust 标准库

当前 workspace 仅依赖 Rust 标准库：

- `aiweb-core` 的 `[dependencies]` 为空；
- `aiwebctl` 的 `[dependencies]` 仅包含对 `aiweb-core` 的 **workspace 内部路径依赖**（`../../crates/aiweb-core`），该依赖是本仓库自身代码，不是第三方组件；
- 源码中未引入任何外部 crate（无 `extern crate` 或来自第三方包的 `use`）。

Rust 标准库采用 **MIT OR Apache-2.0** 双许可，随 rustc 工具链分发，不由 Cargo 解析，因此不会出现在 `Cargo.lock` 中，也不构成第三方 Cargo 组件。

## 4. 第三方依赖与传递许可

**当前无第三方 Crate，因此没有额外的传递许可需要审查。**

`Cargo.lock` 仅包含两个包，均为 workspace 成员：

- `aiweb-core` 0.1.0
- `aiwebctl` 0.1.0（依赖 `aiweb-core`）

`Cargo.lock` 已被 Git 跟踪，本次工作未新增或修改它。完整的组件清单见同目录的 `SBOM.json`。

## 5. DEC-03 与未来变更义务

**DEC-03（解析/Styling/Layout 组件选型）尚未冻结**，当前状态为「待 POC」。上游设计中的候选（例如 HTML parser、Stylo 等 CSS/Layout 组件）**尚未引入**，本矩阵不为这些候选预设许可结论，也不编造其组件信息。

未来一旦引入任何第三方库（尤其是 HTML 解析、CSS Styling、Layout/Geometry 相关组件），必须：

1. 更新 `docs/supply_chain/SBOM.json`，登记组件名称、版本、来源、许可与传递依赖；
2. 更新本 `LICENSE_MATRIX.md`，逐项记录其许可证及传递许可，并评估是否与项目许可兼容；
3. 锁定 `Cargo.lock` 中的版本，随附来源与许可审查证据，完成安全与长期维护性评审（对应 RISK-10）；
4. 重新执行 `cargo build --locked --workspace` 等验证，确认锁文件一致且无未申报依赖。

在上述步骤完成前，不得宣称新增组件已通过许可审查。
