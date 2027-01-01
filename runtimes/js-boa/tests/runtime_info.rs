use std::process::Command;

#[test]
fn runtime_info_reports_pinned_boa_engine_and_protocol() {
    let exe = env!("CARGO_BIN_EXE_xt-js-runtime");
    let out = Command::new(exe)
        .arg("--runtime-info")
        .output()
        .expect("spawn xt-js-runtime --runtime-info");
    assert!(out.status.success(), "non-zero exit: {out:?}");
    assert!(out.stderr.is_empty(), "stderr not empty: {:?}", out.stderr);
    let text = String::from_utf8(out.stdout).expect("utf8 stdout");
    assert_eq!(text.lines().count(), 1, "expected single-line JSON: {text}");
    let v = aiweb_core::json::parse_json(text.trim()).expect("valid JSON");
    assert_eq!(
        v.get("name").and_then(|x| x.as_str()),
        Some("xt-js-runtime")
    );
    assert_eq!(v.get("engine").and_then(|x| x.as_str()), Some("boa"));
    assert_eq!(
        v.get("engine_version").and_then(|x| x.as_str()),
        Some("0.22.0")
    );
    assert_eq!(v.get("protocol_version").and_then(|x| x.as_u64()), Some(1));
    let caps = v.get("capabilities").and_then(|c| c.as_array());
    assert!(
        caps.map(|c| !c.is_empty()).unwrap_or(false),
        "capabilities missing"
    );
}
