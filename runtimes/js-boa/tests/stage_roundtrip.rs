use aiweb_core::js_runtime::{
    resolve_runtime_executable, stage_local_runtime, verify_managed_installation, InstallOutcome,
    JsWorkerHandle, RuntimeManagerConfig, DEFAULT_ENGINE_VERSION,
};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn stage_local_runtime_discovery_and_worker_roundtrip() {
    let src = PathBuf::from(env!("CARGO_BIN_EXE_xt-js-runtime"));
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!("xt-js-boa-stage-{}-{nonce}", std::process::id()));

    let (installed_exe, outcome) = stage_local_runtime(&src, &root, true).expect("first stage");
    assert_eq!(outcome, InstallOutcome::Installed);
    verify_managed_installation(&installed_exe, DEFAULT_ENGINE_VERSION).expect("receipt verified");

    let (_second_exe, outcome2) = stage_local_runtime(&src, &root, false).expect("second stage");
    assert_eq!(outcome2, InstallOutcome::AlreadyPresent);
    verify_managed_installation(&installed_exe, DEFAULT_ENGINE_VERSION)
        .expect("receipt still valid");

    let cfg = RuntimeManagerConfig {
        runtime_root: Some(root.clone()),
        executable: None,
        ..Default::default()
    };
    let resolved = resolve_runtime_executable(&cfg).expect("resolve via managed root");
    assert_eq!(resolved, installed_exe);

    let mut worker = JsWorkerHandle::spawn(&cfg).expect("spawn from managed discovery");
    worker.ping(5_000).expect("ping managed worker");
    worker.shutdown().expect("clean shutdown exit code 0");

    std::fs::remove_dir_all(&root).expect("cleanup temp managed root");
}
