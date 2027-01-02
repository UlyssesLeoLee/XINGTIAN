use aiweb_core::js_runtime::{JsWorkerHandle, RuntimeManagerConfig};
use aiweb_core::json::{field, JsonValue};
use std::path::PathBuf;

fn s(v: &str) -> JsonValue {
    JsonValue::str(v)
}

fn snapshot_of(res: &JsonValue) -> JsonValue {
    res.get("snapshot").cloned().unwrap_or_else(|| res.clone())
}

fn snap_str<'a>(snap: &'a JsonValue, k: &str) -> Option<&'a str> {
    snap.get(k).and_then(JsonValue::as_str)
}

#[test]
fn next_fixture_full_scenario_via_js_worker_handle() {
    let Ok(url) = std::env::var("XT_NEXT_FIXTURE_URL") else {
        eprintln!("skipping external Next.js fixture test (XT_NEXT_FIXTURE_URL unset)");
        return;
    };
    if url.trim().is_empty() {
        eprintln!("skipping external Next.js fixture test (XT_NEXT_FIXTURE_URL unset)");
        return;
    }

    let exe = PathBuf::from(env!("CARGO_BIN_EXE_xt-js-runtime"));
    let cfg = RuntimeManagerConfig {
        executable: Some(exe),
        ..Default::default()
    };
    let mut worker = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    worker.ping(5_000).expect("ping");
    worker
        .call(
            "init_page",
            JsonValue::obj(vec![field("url", s(&url))]),
            10_000,
        )
        .expect("init_page");

    let nav = worker
        .call(
            "navigate",
            JsonValue::obj(vec![
                field("url", s(&url)),
                field("budget_ms", JsonValue::num_u64(20_000)),
            ]),
            45_000,
        )
        .expect("navigate");
    assert_eq!(
        nav.get("ok").and_then(JsonValue::as_bool),
        Some(true),
        "navigate failed: {nav}"
    );
    let init_snap = snapshot_of(&nav);
    assert_eq!(snap_str(&init_snap, "effect_mark"), Some("effect-ran"));
    assert_eq!(snap_str(&init_snap, "ssr_text"), Some("SSR ready"));
    assert_eq!(snap_str(&init_snap, "count_text"), Some("0"));

    worker
        .call(
            "eval",
            JsonValue::obj(vec![field(
                "code",
                s("window.__SPA_MARKER__ = 'xt-keep-marker-42'; 'ok'"),
            )]),
            10_000,
        )
        .expect("stamp marker");

    let mut prev_count = "0".to_string();
    for expected in ["1", "2"] {
        let r = worker
            .call(
                "click",
                JsonValue::obj(vec![
                    field("selector", s("#inc-btn")),
                    field("pump_ms", JsonValue::num_u64(200)),
                ]),
                20_000,
            )
            .expect("click inc");
        let snap = snapshot_of(&r);
        assert_eq!(
            snap_str(&snap, "count_text"),
            Some(expected),
            "after prev={prev_count}"
        );
        prev_count = expected.to_string();
    }

    let inp = worker
        .call(
            "input",
            JsonValue::obj(vec![
                field("selector", s("#name-input")),
                field("value", s("rust-uv-next")),
                field("pump_ms", JsonValue::num_u64(200)),
            ]),
            20_000,
        )
        .expect("input");
    let inp_snap = snapshot_of(&inp);
    assert_eq!(snap_str(&inp_snap, "input_value"), Some("rust-uv-next"));
    assert!(snap_str(&inp_snap, "echo_text")
        .unwrap_or("")
        .contains("rust-uv-next"));

    worker
        .call(
            "click",
            JsonValue::obj(vec![
                field("selector", s("#to-about")),
                field("pump_ms", JsonValue::num_u64(2500)),
                field("wait_selector", s("#about-title")),
            ]),
            25_000,
        )
        .expect("click to-about");

    let mut about_snap = snapshot_of(
        &worker
            .call(
                "pump",
                JsonValue::obj(vec![field("ms", JsonValue::num_u64(100))]),
                15_000,
            )
            .expect("pump about"),
    );
    for _ in 0..80 {
        if snap_str(&about_snap, "about_title") == Some("About Page")
            && snap_str(&about_snap, "pathname") == Some("/about")
            && about_snap.get("ssr_text").map(|v| v.is_null()) == Some(true)
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        about_snap = snapshot_of(
            &worker
                .call(
                    "pump",
                    JsonValue::obj(vec![field("ms", JsonValue::num_u64(100))]),
                    15_000,
                )
                .expect("pump about poll"),
        );
    }
    assert_eq!(snap_str(&about_snap, "pathname"), Some("/about"));
    assert_eq!(snap_str(&about_snap, "about_title"), Some("About Page"));
    assert_eq!(about_snap.get("ssr_text").map(|v| v.is_null()), Some(true));
    assert_eq!(
        snap_str(&about_snap, "spa_marker"),
        Some("xt-keep-marker-42")
    );

    worker
        .call(
            "click",
            JsonValue::obj(vec![
                field("selector", s("#to-home")),
                field("pump_ms", JsonValue::num_u64(2500)),
                field("wait_selector", s("#count")),
            ]),
            25_000,
        )
        .expect("click to-home");

    let mut home_snap = snapshot_of(
        &worker
            .call(
                "pump",
                JsonValue::obj(vec![field("ms", JsonValue::num_u64(80))]),
                15_000,
            )
            .expect("pump home"),
    );
    for _ in 0..100 {
        if snap_str(&home_snap, "pathname") == Some("/")
            && home_snap.get("count_text").map(|v| !v.is_null()) == Some(true)
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        home_snap = snapshot_of(
            &worker
                .call(
                    "pump",
                    JsonValue::obj(vec![field("ms", JsonValue::num_u64(80))]),
                    15_000,
                )
                .expect("pump home poll"),
        );
    }

    assert_eq!(snap_str(&home_snap, "pathname"), Some("/"));
    assert!(home_snap
        .get("count_text")
        .map(|v| !v.is_null())
        .unwrap_or(false));
    assert_eq!(
        snap_str(&home_snap, "spa_marker"),
        Some("xt-keep-marker-42")
    );
    for k in [
        "console_error_count",
        "uncaught_error_count",
        "promise_rejection_count",
        "dyn_scripts_failed",
    ] {
        assert_eq!(
            home_snap.get(k).and_then(JsonValue::as_u64),
            Some(0),
            "{k} not zero"
        );
    }
    assert!(
        home_snap
            .get("dyn_scripts_loaded")
            .and_then(JsonValue::as_u64)
            .unwrap_or(0)
            > 0
    );
    let nav_log: Vec<&str> = home_snap
        .get("navigation_log")
        .and_then(JsonValue::as_array)
        .map(|arr| arr.iter().filter_map(JsonValue::as_str).collect())
        .unwrap_or_default();
    assert!(
        !nav_log.iter().any(|l| l.starts_with("location.assign")),
        "location.assign used: {nav_log:?}"
    );

    worker.shutdown().expect("clean shutdown exit code 0");
}
