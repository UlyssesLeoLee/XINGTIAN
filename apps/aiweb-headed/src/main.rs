//! Phase 10 有头 GUI 模式：冻结的 P10 fixture 展示薄壳（二进制入口）。
//!
//! D-6 / P17-03：保留 crate 与二进制壳，不投新功能、不删除、不并入 Ego crate。
//! 模块树与 `run_cli` 位于 lib target `aiweb_headed`（`src/lib.rs`）。

fn main() {
    std::process::exit(aiweb_headed::run_cli(&std::env::args().collect::<Vec<_>>()));
}
