use aiweb_console::headless_json::{parse_json, JsonValue};
use std::collections::BTreeSet;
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
    "production_ready",
];
const FORMAL_WP_IDS: [&str; 5] = ["P19-01", "P19-02", "P19-03", "P19-04", "P19-05"];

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

fn is_ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn is_valid_decision_id(s: &str) -> bool {
    if let Some(rest) = s.strip_prefix("DEC-") {
        return rest.len() == 2 && is_ascii_digits(rest);
    }
    if let Some(rest) = s.strip_prefix("DD-") {
        return rest.len() == 3 && is_ascii_digits(rest);
    }
    for prefix in ["ADR-RED-", "ADR-DD-"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return rest.len() == 3 && is_ascii_digits(rest);
        }
    }
    false
}

/// Mirrors regex `P19-\d{2}` matches (same token shape, pure std scan).
fn collect_stage_wp_tokens(text: &str) -> BTreeSet<String> {
    let bytes = text.as_bytes();
    let mut out = BTreeSet::new();
    let mut i = 0;
    while i + 6 <= bytes.len() {
        if &bytes[i..i + 4] == b"P19-"
            && bytes[i + 4].is_ascii_digit()
            && bytes[i + 5].is_ascii_digit()
        {
            out.insert(text[i..i + 6].to_string());
            i += 6;
        } else {
            i += 1;
        }
    }
    out
}

fn is_repo_path_like(entry: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "crates/",
        "apps/",
        "docs/",
        "tests/",
        "evidence/",
        "schemas/",
        ".github/",
    ];
    PREFIXES.iter().any(|p| entry.starts_with(p)) && !entry.chars().any(char::is_whitespace)
}

#[test]
fn wbs_phase19_index_parses_and_enforces_whitelist_and_unachieved_gates() {
    let raw = read_root("tests/results/wbs_phase19_index.json");
    let idx = parse_json(&raw).expect("wbs_phase19_index.json must be valid JSON");
    assert_eq!(
        idx.get("document_id").and_then(JsonValue::as_str),
        Some("AIPWE-WBS-PHASE19-001")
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
        .starts_with("AIPWE-WBS-P18-001"));
    assert!(idx
        .get("status_semantics")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .contains("NOT"));

    let parent_idx = parse_json(&read_root("tests/results/wbs_index.json"))
        .expect("parent wbs_index.json must parse");
    let parent_ids: BTreeSet<String> = parent_idx
        .get("work_packages")
        .and_then(JsonValue::as_array)
        .expect("parent work_packages array")
        .iter()
        .filter_map(|wp| wp.get("id").and_then(JsonValue::as_str))
        .map(str::to_string)
        .collect();
    assert!(parent_ids.len() > 20, "parent WBS id set must be populated");

    let wps = idx
        .get("work_packages")
        .and_then(JsonValue::as_array)
        .expect("work_packages array");
    assert_eq!(wps.len(), 5, "formal WP set must have exactly 5 entries");
    let mut seen_ids = BTreeSet::new();
    for (i, wp) in wps.iter().enumerate() {
        let expected_id = FORMAL_WP_IDS[i];
        let id = wp.get("id").and_then(JsonValue::as_str).unwrap_or("");
        assert_eq!(id, expected_id);
        seen_ids.insert(id.to_string());

        let status = wp.get("status").and_then(JsonValue::as_str).unwrap_or("");
        let scope = wp.get("scope").and_then(JsonValue::as_str).unwrap_or("");
        assert!(ALLOWED_STATUS.contains(&status), "bad status: {status}");
        assert!(ALLOWED_SCOPE.contains(&scope), "bad scope: {scope}");
        assert_eq!(scope, "fixture_only");

        let parents = wp
            .get("parent_wps")
            .and_then(JsonValue::as_array)
            .expect("parent_wps array");
        assert!(!parents.is_empty(), "{id} parent_wps must not be empty");
        for p in parents {
            let pid = p.as_str().unwrap_or("");
            assert!(parent_ids.contains(pid), "{id} unknown parent WP id: {pid}");
        }

        let decisions = wp
            .get("blocking_decisions")
            .and_then(JsonValue::as_array)
            .expect("blocking_decisions array");
        assert!(!decisions.is_empty(), "{id} blocking_decisions empty");
        for d in decisions {
            let ds = d.as_str().unwrap_or("");
            assert!(is_valid_decision_id(ds), "{id} invalid decision id: {ds}");
        }

        let evidence = wp
            .get("exit_evidence")
            .and_then(JsonValue::as_array)
            .expect("exit_evidence array");
        assert!(!evidence.is_empty(), "{id} exit_evidence empty");
        for e in evidence {
            let es = e.as_str().expect("exit_evidence entry must be string");
            assert!(is_repo_path_like(es), "{id} non-path exit_evidence: {es}");
            assert!(
                root().join(es).is_file(),
                "{id} exit_evidence missing: {es}"
            );
        }
    }
    assert_eq!(
        seen_ids,
        FORMAL_WP_IDS.iter().map(|s| s.to_string()).collect()
    );

    let gates = idx
        .get("gates")
        .and_then(JsonValue::as_array)
        .expect("gates");
    assert_eq!(gates.len(), 4);
    for (i, g) in gates.iter().enumerate() {
        assert_eq!(
            g.get("id").and_then(JsonValue::as_str),
            Some(format!("G-P19-{}", i + 1).as_str())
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
            assert!(!FORBIDDEN_STATUS_TOKENS.contains(&s));
        }
        if key == "evidence_file" {
            assert!(val.is_null(), "gate evidence_file must stay null");
        }
    });
}

#[test]
fn wbs_phase19_markdown_matches_index_and_states_governance_red_lines() {
    let idx = parse_json(&read_root("tests/results/wbs_phase19_index.json")).expect("valid index");
    let md = read_root("docs/WBS_Phase19_v1.0.md");

    for needle in [
        "document_id: AIPWE-WBS-PHASE19-001",
        "status: DRAFT_PENDING_SIGNATURE",
        "AIPWE-WBS-P18-001",
        "全部按推荐默认，开工后续所有内容",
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
        "SEC v1.0..v1.11",
        "27 个离线校验器",
        "98 项",
        "MANIFEST.sha256",
        "verified_execution.json",
        "完整 2h",
        "尚未执行",
        "路线 B/C 预研文档（设计文档，不占独立 WP 编号）",
    ] {
        assert!(md.contains(needle), "markdown missing keyword: {needle}");
    }

    assert!(!md.contains("\"status\": \"achieved\""));
    assert!(!md.contains("\"achieved\": true"));
    assert!(!md.contains("validate_wbs_phase19.py"));
    assert!(!md.contains("production_ready"));
    assert!(!md.contains("chromium_compatible"));

    for wp in idx
        .get("work_packages")
        .and_then(JsonValue::as_array)
        .expect("wps")
    {
        let id = wp.get("id").and_then(JsonValue::as_str).unwrap();
        let scope = wp.get("scope").and_then(JsonValue::as_str).unwrap();
        let status = wp.get("status").and_then(JsonValue::as_str).unwrap();
        assert!(ALLOWED_STATUS.contains(&status));
        assert!(ALLOWED_SCOPE.contains(&scope));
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
        assert!(md.contains(&format!("G-P19-{i}")));
    }
    assert!(!md.contains("G-P19-5"));

    let expected_tokens: BTreeSet<String> = FORMAL_WP_IDS.iter().map(|s| s.to_string()).collect();
    assert_eq!(collect_stage_wp_tokens(&md), expected_tokens);
    assert_eq!(
        collect_stage_wp_tokens(include_str!("p19_docs_contract_tests.rs")),
        expected_tokens
    );
}

#[test]
fn phase19_capability_matrix_and_route_preparation_present() {
    let cap = read_root("docs/design/P19_Core_Capabilities_v1.0.md");
    for needle in [
        "export_session_state",
        "import_session_state",
        "33",
        "31",
        "tag name",
        "fetch_policy_hook_blocked",
        "format_version",
        "include_cookies",
        "--shards",
        "--dry-run-plan",
        "rc=2",
        "明确仍不支持",
    ] {
        assert!(cap.contains(needle), "capability doc missing {needle}");
    }
    assert!(!cap.contains("production_ready"));
    let route = read_root("docs/design/P20_Engine_Route_ADR_Preparation.md");
    assert!(route.contains("status: DRAFT_PENDING_SIGNATURE"));
    assert!(route.contains("签署："));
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

    let registry = parse_json(&read_root("tests/results/test_registry.json"))
        .expect("test_registry.json must parse");
    let cases = registry
        .get("test_cases")
        .and_then(JsonValue::as_array)
        .expect("test_cases array");
    assert_eq!(cases.len(), 56, "test_registry must keep 56 planned cases");
    for c in cases {
        assert_eq!(
            c.get("status").and_then(JsonValue::as_str),
            Some("未执行"),
            "all registry cases must stay unexecuted"
        );
    }
    assert!(!root()
        .join("tests/results/verified_execution.json")
        .exists());

    let mother_idx = parse_json(&read_root("tests/results/wbs_index.json")).expect("mother index");
    assert_eq!(
        mother_idx
            .get("next_phase_plan")
            .and_then(JsonValue::as_str),
        Some("docs/WBS_Phase19_v1.0.md")
    );
}
