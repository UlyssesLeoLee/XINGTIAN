use aiweb_console::headless_json::{parse_json, JsonValue};
use std::path::{Path, PathBuf};

const ALLOWED_STATUS: &[&str] = &[
    "planned",
    "in_progress",
    "dossier_ready_unsigned",
    "fixture_tests_passed",
    "delivery_synced",
];
const ALLOWED_SCOPE: &[&str] = &["dossier_only", "fixture_only", "planning_only"];
const FORBIDDEN_STATUS_TOKENS: &[&str] = &[
    "headless_browser_implemented",
    "browser_compatible",
    "achieved",
    "security_accepted",
    "chromium_compatible",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_root(rel: &str) -> String {
    let p = root().join(rel);
    let text =
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()));
    assert!(!text.trim().is_empty(), "{} must not be empty", rel);
    text
}

fn walk_json<'a>(v: &'a JsonValue, visit: &mut impl FnMut(&str, &'a JsonValue)) {
    match v {
        JsonValue::Object(entries) => {
            for (k, val) in entries {
                visit(k, val);
                walk_json(val, visit);
            }
        }
        JsonValue::Array(items) => {
            for item in items {
                walk_json(item, visit);
            }
        }
        _ => {}
    }
}

#[test]
fn wbs_phase16_index_parses_and_enforces_whitelist_and_unachieved_gates() {
    let raw = read_root("tests/results/wbs_phase16_index.json");
    let idx = parse_json(&raw).expect("wbs_phase16_index.json must be valid JSON");
    assert_eq!(
        idx.get("document_id").and_then(JsonValue::as_str),
        Some("AIPWE-WBS-P16-001")
    );
    assert_eq!(
        idx.get("version").and_then(JsonValue::as_str),
        Some("1.0.0")
    );
    assert_eq!(
        idx.get("date").and_then(JsonValue::as_str),
        Some("2026-12-31")
    );
    assert!(idx
        .get("predecessor_document")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .starts_with("AIPWE-WBS-P15-001"));
    assert!(idx
        .get("status_semantics")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .contains("NOT"));

    let wps = idx
        .get("work_packages")
        .and_then(JsonValue::as_array)
        .expect("work_packages array");
    assert_eq!(wps.len(), 6);
    for (i, wp) in wps.iter().enumerate() {
        let expected_id = format!("P16-{:02}", i + 1);
        assert_eq!(
            wp.get("id").and_then(JsonValue::as_str),
            Some(expected_id.as_str())
        );
        let status = wp.get("status").and_then(JsonValue::as_str).unwrap_or("");
        let scope = wp.get("scope").and_then(JsonValue::as_str).unwrap_or("");
        assert!(
            ALLOWED_STATUS.contains(&status),
            "bad status token: {status}"
        );
        assert!(ALLOWED_SCOPE.contains(&scope), "bad scope token: {scope}");
        assert!(wp
            .get("exit_evidence")
            .and_then(JsonValue::as_array)
            .is_some());
    }

    let gates = idx
        .get("gates")
        .and_then(JsonValue::as_array)
        .expect("gates");
    assert_eq!(gates.len(), 4);
    for (i, g) in gates.iter().enumerate() {
        assert_eq!(
            g.get("id").and_then(JsonValue::as_str),
            Some(format!("G-P16-{}", i + 1).as_str())
        );
        assert_eq!(g.get("achieved").and_then(JsonValue::as_bool), Some(false));
        assert!(g.get("evidence_file").is_some_and(JsonValue::is_null));
    }

    walk_json(&idx, &mut |key, val| {
        if key == "status" {
            let s = val.as_str().unwrap_or("");
            assert!(
                ALLOWED_STATUS.contains(&s),
                "recursive status violation: {s}"
            );
            assert!(
                !FORBIDDEN_STATUS_TOKENS.contains(&s),
                "forbidden status token used: {s}"
            );
        }
        if key == "evidence_file" {
            assert!(
                val.is_null(),
                "gate evidence_file must stay null (unachieved)"
            );
        }
    });
}

#[test]
fn wbs_phase16_markdown_matches_index_and_states_governance_red_lines() {
    let idx = parse_json(&read_root("tests/results/wbs_phase16_index.json"))
        .expect("valid phase16 index");
    let md = read_root("docs/WBS_Phase16_v1.0.md");

    for needle in [
        "document_id: AIPWE-WBS-P16-001",
        "status: DRAFT_PENDING_SIGNATURE",
        "AIPWE-WBS-P15-001",
        "整体架构是否处于解耦原子化的plugin集群组成的app集群？各个模块之间协作是否正确，从架构重构的角度，把这个项目改良成高性能高品质的rust浏览器和无头浏览器核心",
        "LoopbackOnly",
        "https_tls_unsupported_pure_std",
        "NOT durable audit evidence",
        "DRAFT_PENDING_SIGNATURE",
        "未达成",
        "release_gate",
        "rc=4",
        "56",
        "未执行",
        "公网默认关闭",
        "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE",
        "SEC v1.12",
        "27 个离线校验器",
        "98 项",
        "MANIFEST.sha256",
        "verified_execution.json",
    ] {
        assert!(md.contains(needle), "WBS markdown missing keyword: {needle}");
    }

    assert!(!md.contains("\"status\": \"achieved\""));
    assert!(!md.contains("\"achieved\": true"));

    for wp in idx
        .get("work_packages")
        .and_then(JsonValue::as_array)
        .expect("wps")
    {
        let id = wp.get("id").and_then(JsonValue::as_str).unwrap();
        let scope = wp.get("scope").and_then(JsonValue::as_str).unwrap();
        let status = wp.get("status").and_then(JsonValue::as_str).unwrap();
        let expected = format!("`{scope}` / `{status}`");
        let rows: Vec<&str> = md
            .lines()
            .filter(|line| {
                line.trim_start()
                    .strip_prefix('|')
                    .and_then(|s| s.trim_start().strip_prefix(id))
                    .is_some_and(|rest| rest.trim_start().starts_with('|'))
            })
            .collect();
        assert_eq!(rows.len(), 1, "expected exactly one md row for {id}");
        assert!(
            rows[0].contains(&expected),
            "{id} md row must contain {expected}"
        );
    }

    for i in 1..=4 {
        assert!(md.contains(&format!("G-P16-{i}")));
    }
    assert!(!md.contains("G-P16-5"));
}

#[test]
fn architecture_audit_and_benchmark_baseline_exist_and_are_honest() {
    let audit = read_root("docs/assessment/p16-architecture-plugin-cluster-audit.md");
    for needle in [
        "AIPWE-ARCH-P16-001",
        "不是",
        "mcp_protocol",
        "mcp_tools",
        "ports.rs",
        "#[path]",
        "0.7x",
        "1140.6",
        "LoopbackOnly",
        "https_tls_unsupported_pure_std",
        "NOT durable audit evidence",
        "DRAFT_PENDING_SIGNATURE",
    ] {
        assert!(audit.contains(needle), "audit doc missing: {needle}");
    }
    // Report must not overpromise: it explicitly states it is not a dynamic ABI plugin platform.
    assert!(audit.contains("仍非第三方动态插件平台"));

    let bench_raw = read_root("evidence/p16_bench_before.json");
    let bench = parse_json(&bench_raw).expect("p16_bench_before.json must parse");
    for key in [
        "seq_32_nav_extract_ms",
        "par_32_nav_extract_wall_ms",
        "fast_nav_while_slow_600ms_fetch_ms",
        "session_info_during_1200ms_wait_ms",
        "http_keepalive_tcp_connections_used",
        "http_keepalive_failures",
    ] {
        assert!(
            bench.get(key).is_some(),
            "benchmark baseline missing key {key}"
        );
    }
    // Baseline evidence must record the pre-refactor failure modes truthfully.
    assert!(bench
        .get("http_keepalive_failures")
        .and_then(JsonValue::as_u64)
        .is_some_and(|n| n > 0));
    assert!(bench
        .get("session_info_during_1200ms_wait_ms")
        .and_then(JsonValue::as_f64)
        .is_some_and(|ms| ms > 800.0));
}

#[test]
fn run_all_keeps_27_validators_and_registry_and_release_gate_untouched() {
    let sh = read_root("tests/scripts/run_all.sh");
    let ps1 = read_root("tests/scripts/run_all.ps1");
    let sh_count = sh
        .lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with('#') && t.contains("python3 tests/scripts/validate_")
        })
        .count();
    let ps_count = ps1
        .lines()
        .filter(|l| {
            let t = l.trim();
            !t.starts_with('#') && t.contains("python tests/scripts/validate_")
        })
        .count();
    assert_eq!(sh_count, 27, "run_all.sh must keep exactly 27 validators");
    assert_eq!(ps_count, 27, "run_all.ps1 must keep exactly 27 validators");

    assert!(read_root("tests/results/test_registry.json").contains("未执行"));
    assert!(!root()
        .join("tests/results/verified_execution.json")
        .exists());
}
