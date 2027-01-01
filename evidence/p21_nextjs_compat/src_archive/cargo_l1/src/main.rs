mod dom;
mod engine;
mod json;
mod page;
mod scan;

use std::env;
use std::fs;
use std::path::Path;

fn main() {
    // Keep all temp files and build artifacts on F: even when invoked directly.
    for (k, v) in [
        ("TMP", "F:/XINGTIAN_next_poc/tmp"),
        ("TEMP", "F:/XINGTIAN_next_poc/tmp"),
        ("TMPDIR", "F:/XINGTIAN_next_poc/tmp"),
        ("CARGO_TARGET_DIR", "F:/XINGTIAN_next_poc/cargo_l1/target"),
    ] {
        env::set_var(k, v);
    }
    let _ = fs::create_dir_all(Path::new("F:/XINGTIAN_next_poc/tmp"));

    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("");
    let rc = match cmd {
        "parse-scan" if args.len() >= 4 => scan::run_parse_scan(&args[2], &args[3]),
        "run-page" if args.len() >= 5 => {
            let budget: u64 = args[4].parse().unwrap_or(8000);
            page::run_page(&args[2], &args[3], budget)
        }
        "self-test" if args.len() >= 3 => page::run_selftest(&args[2]),
        _ => {
            eprintln!("Usage:\n  cargo_l1 parse-scan <js_dir> <out_json>\n  cargo_l1 run-page <page_url> <out_json> <budget_ms>\n  cargo_l1 self-test <out_json>");
            2
        }
    };
    std::process::exit(rc);
}
