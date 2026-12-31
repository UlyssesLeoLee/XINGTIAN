//! Phase 11 Ego 对标功能 + 美式卡通真 3D：独立有头桌面二进制薄壳。
//!
//! P17-03：模块树、`parse_cli` / `run_cli` 与单元测试均位于 lib target `aiweb_ego`（`src/lib.rs`），
//! 本文件仅保留薄 `fn main()` 入口调用 lib 函数（lib+bin 双 target，Cargo 自动发现 `lib.rs`）。

fn main() {
    std::process::exit(aiweb_ego::run_cli(&std::env::args().collect::<Vec<_>>()));
}
