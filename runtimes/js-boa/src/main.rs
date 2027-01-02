//! `xt-js-runtime`: standalone version-pinned Boa 0.22 JS runtime binary.
//! External uv-style managed runtime for `aiweb-core` (`--runtime-info` | `--self-test` | `--serve`).

mod dom_element;
mod dom_native;
mod dom_node;
mod engine;
mod events_native;
mod fetch_native;
mod host;
mod location_native;
mod page;
mod rpc;
mod selector;
mod selftest;
mod text_native;
mod timers_native;
mod url_native;

use aiweb_core::js_runtime::{RuntimeInfo, PROTOCOL_VERSION};

fn runtime_info_json() -> String {
    let info = RuntimeInfo {
        name: "xt-js-runtime".to_string(),
        engine: "boa".to_string(),
        engine_version: "0.22.0".to_string(),
        protocol_version: PROTOCOL_VERSION,
        capabilities: vec![
            "dom-rust".into(),
            "events-rust".into(),
            "timers-rust".into(),
            "fetch-stream-rust".into(),
            "spa-rsc".into(),
        ],
    };
    info.to_json().to_json_string()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--runtime-info") => {
            // One single-line JSON document on stdout, nothing else.
            let line = runtime_info_json();
            println!("{line}");
        }
        Some("--self-test") => {
            let Some(out_path) = args.get(2) else {
                eprintln!("usage: xt-js-runtime --self-test <out_json_path>");
                std::process::exit(2);
            };
            let code = selftest::run_self_test(out_path);
            std::process::exit(code);
        }
        Some("--serve") => {
            // run_serve() clears all TLS GC handles and drops PageRuntime before
            // returning; main then exits normally with code 0 (ADV-01).
            let _code = rpc::run_serve();
        }
        _ => {
            eprintln!("usage: xt-js-runtime [--runtime-info | --self-test <out_json> | --serve]");
            std::process::exit(2);
        }
    }
}
