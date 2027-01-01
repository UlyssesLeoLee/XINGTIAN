use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn self_test_passes_all_named_checks_and_cleans_output() {
    let exe = env!("CARGO_BIN_EXE_xt-js-runtime");
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out_path = std::env::temp_dir().join(format!(
        "xt-js-boa-selftest-{}-{nonce}.json",
        std::process::id()
    ));
    let status = Command::new(exe)
        .arg("--self-test")
        .arg(&out_path)
        .status()
        .expect("spawn --self-test");
    assert!(status.success(), "--self-test exit status: {status}");
    let raw = std::fs::read_to_string(&out_path).expect("read self-test JSON");
    let v = aiweb_core::json::parse_json(&raw).expect("parse self-test JSON");
    assert_eq!(
        v.get("passed").and_then(|b| b.as_bool()),
        Some(true),
        "passed=false: {raw}"
    );
    let checks = v
        .get("checks")
        .and_then(|c| c.as_object())
        .expect("checks object");
    assert!(
        checks.len() >= 20,
        "expected >=20 checks, got {}",
        checks.len()
    );
    for (name, val) in checks {
        assert_eq!(val.as_bool(), Some(true), "self-test check failed: {name}");
    }
    let _ = std::fs::remove_file(&out_path);
}
