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
fn wbs_phase15_index_parses_and_uses_whitelisted_tokens_and_unachieved_gates() {
    let raw = read_root("tests/results/wbs_phase15_index.json");
    let idx = parse_json(&raw).expect("wbs_phase15_index.json must be valid JSON");
    assert_eq!(
        idx.get("document_id").and_then(JsonValue::as_str),
        Some("AIPWE-WBS-P15-001")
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
        .starts_with("AIPWE-WBS-P14-001"));
    assert!(idx
        .get("status_semantics")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .contains("NOT"));

    let wps = idx
        .get("work_packages")
        .and_then(JsonValue::as_array)
        .expect("work_packages array");
    assert_eq!(wps.len(), 5);
    for (i, wp) in wps.iter().enumerate() {
        let expected_id = format!("P15-{:02}", i + 1);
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
    // P15-05 is closed by the main session after post-merge verification and delivery sync.
    assert_eq!(
        wps[4].get("status").and_then(JsonValue::as_str),
        Some("delivery_synced")
    );

    let gates = idx
        .get("gates")
        .and_then(JsonValue::as_array)
        .expect("gates array");
    assert_eq!(gates.len(), 4);
    for (i, g) in gates.iter().enumerate() {
        assert_eq!(
            g.get("id").and_then(JsonValue::as_str),
            Some(format!("G-P15-{}", i + 1).as_str())
        );
        assert_eq!(g.get("achieved").and_then(JsonValue::as_bool), Some(false));
        assert!(g.get("evidence_file").is_some_and(JsonValue::is_null));
    }

    // Recursive guard: no nested node may sneak in an unwhitelisted status token
    // or a non-null evidence_file anywhere in the document.
    walk_json(&idx, &mut |key, val| {
        if key == "status" {
            let s = val.as_str().unwrap_or("");
            assert!(
                ALLOWED_STATUS.contains(&s),
                "recursive status violation: {s}"
            );
        }
        if key == "evidence_file" {
            assert!(
                val.is_null(),
                "evidence_file must be null everywhere pre-release"
            );
        }
    });
}

#[test]
fn wbs_phase15_markdown_matches_index_and_states_governance_red_lines() {
    let raw_json = read_root("tests/results/wbs_phase15_index.json");
    let idx = parse_json(&raw_json).unwrap();
    let md = read_root("docs/WBS_Phase15_v1.0.md");

    for needle in [
        "document_id: AIPWE-WBS-P15-001",
        "status: DRAFT_PENDING_SIGNATURE",
        "AIPWE-WBS-P14-001",
        "搜集竞品的功能，择优引入。作为无头浏览器，我希望它有丰富的对接api以及配套mcp功能，便于ai操作它",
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
    assert!(!md.contains("validate_wbs_phase15.py"));

    for wp in idx.get("work_packages").unwrap().as_array().unwrap() {
        let id = wp.get("id").unwrap().as_str().unwrap();
        let scope = wp.get("scope").unwrap().as_str().unwrap();
        let status = wp.get("status").unwrap().as_str().unwrap();
        let expected = format!("`{scope}` / `{status}`");
        let matching_rows: Vec<&str> = md
            .lines()
            .filter(|line| {
                line.trim_start()
                    .strip_prefix('|')
                    .and_then(|s| s.trim_start().strip_prefix(id))
                    .is_some_and(|rest| rest.trim_start().starts_with('|'))
            })
            .collect();
        assert_eq!(matching_rows.len(), 1, "expected one md row for {id}");
        assert!(
            matching_rows[0].contains(&expected),
            "{id} row must contain {expected}"
        );
    }

    for i in 1..=4 {
        assert!(md.contains(&format!("G-P15-{i}")));
    }
    assert!(!md.contains("G-P15-5"));
}

#[test]
fn competitor_matrix_covers_required_competitors_boundaries_and_configs() {
    let md = read_root("docs/design/P15_Competitor_Feature_Matrix_v1.0.md");
    for needle in [
        "document_id: AIPWE-P15-COMP-001",
        "status: DRAFT_PENDING_SIGNATURE",
        "Playwright MCP",
        "Puppeteer",
        "Selenium",
        "WebDriver BiDi",
        "Chrome DevTools MCP",
        "Stagehand",
        "browser-use",
        "HandoffSession",
        "control_owner_conflict",
        "browser_batch",
        "browser_extract",
        "browser_events",
        "highlight_refs",
        "element-6066-11e4-a52e-4f735466cecf",
        "unsupported operation",
        "unknown method",
        "LoopbackOnly",
        "https_tls_unsupported_pure_std",
        "NOT durable audit evidence",
        "2025-11-25",
        "2026-07-28",
        "server/discover",
        "Mcp-Method",
        "DNS rebinding",
        "mcpServers",
        "aiweb-mcp.exe",
        "http://127.0.0.1:8788/mcp",
        "webdriver.Remote(",
        "command_executor=",
        "非第三方 crate",
        "NOT durable audit evidence",
    ] {
        if needle == "非第三方 crate" {
            assert!(
                md.contains("零第三方 crate") || md.contains("无第三方 crate"),
                "missing zero-crate note"
            );
        } else {
            assert!(md.contains(needle), "competitor matrix missing: {needle}");
        }
    }
}

#[test]
fn p15_evidence_document_exists_and_records_mutation_falsification() {
    let ev = read_root("evidence/execution_2026-12-31_p15_webdriver_compat.md");
    assert!(ev.contains("webdriver_compat.rs"));
    assert!(ev.contains("rc=101") && ev.contains("rc=0"));
}
