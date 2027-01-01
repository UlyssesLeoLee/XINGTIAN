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
const ALLOWED_SCOPE: &[&str] = &["fixture_only"];
const FORBIDDEN_STATUS_TOKENS: &[&str] = &[
    "headless_browser_implemented",
    "browser_compatible",
    "achieved",
    "security_accepted",
    "chromium_compatible",
    "production_ready",
];
const FORMAL_WP_IDS: [&str; 5] = ["P22-01", "P22-02", "P22-03", "P22-04", "P22-05"];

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

/// Mirrors regex `P22-\d{2}` matches (same token shape, pure std scan).
fn collect_stage_wp_tokens(text: &str) -> BTreeSet<String> {
    let bytes = text.as_bytes();
    let mut out = BTreeSet::new();
    let mut i = 0;
    while i + 6 <= bytes.len() {
        if &bytes[i..i + 4] == b"P22-"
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

/// Collects parent WBS references shaped like `WP-<digits>.<digits>`.
fn collect_parent_wp_tokens(text: &str) -> BTreeSet<String> {
    let bytes = text.as_bytes();
    let mut out = BTreeSet::new();
    let mut i = 0;
    while i < bytes.len() {
        if i + 3 <= bytes.len() && &bytes[i..i + 3] == b"WP-" {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 3 && j < bytes.len() && bytes[j] == b'.' {
                j += 1;
                let digits_start = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > digits_start {
                    out.insert(text[i..j].to_string());
                    i = j;
                    continue;
                }
            }
        }
        i += 1;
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
        "runtimes/",
    ];
    PREFIXES.iter().any(|p| entry.starts_with(p)) && !entry.chars().any(char::is_whitespace)
}

fn load_parent_ids() -> BTreeSet<String> {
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
    parent_ids
}

#[test]
fn wbs_phase22_index_parses_and_enforces_whitelist_and_unachieved_gates() {
    let raw = read_root("tests/results/wbs_phase22_index.json");
    let idx = parse_json(&raw).expect("wbs_phase22_index.json must be valid JSON");
    assert_eq!(
        idx.get("project").and_then(JsonValue::as_str),
        Some("AIPWE")
    );
    assert_eq!(
        idx.get("document_id").and_then(JsonValue::as_str),
        Some("AIPWE-WBS-PHASE22-001")
    );
    assert_eq!(
        idx.get("version").and_then(JsonValue::as_str),
        Some("1.0.0")
    );
    assert_eq!(
        idx.get("date").and_then(JsonValue::as_str),
        Some("2027-01-01")
    );
    assert_eq!(
        idx.get("parent_document").and_then(JsonValue::as_str),
        Some("AIPWE-WBS-001 v1.0")
    );
    assert!(idx
        .get("predecessor_document")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .starts_with("AIPWE-WBS-P19-001"));
    let mapping_note = idx
        .get("mapping_note")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    assert!(mapping_note.contains("P20") && mapping_note.contains("P21"));
    assert!(idx
        .get("status_semantics")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .contains("NOT"));

    let parent_ids = load_parent_ids();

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
        for forbidden in FORBIDDEN_STATUS_TOKENS {
            assert!(
                !status.contains(forbidden),
                "forbidden status token: {status}"
            );
        }
        assert!(ALLOWED_SCOPE.contains(&scope), "bad scope: {scope}");
        assert_eq!(scope, "fixture_only");

        let parents = wp
            .get("parent_wps")
            .and_then(JsonValue::as_array)
            .expect("parent_wps array");
        assert!(!parents.is_empty(), "{id} parent_wps must not be empty");
        for p in parents {
            let pid = p.as_str().unwrap_or("");
            assert!(pid.starts_with("WP-"), "parent ref must be WP-*: {pid}");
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
                "{id} exit_evidence missing on disk: {es}"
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
            Some(format!("G-P22-{}", i + 1).as_str())
        );
        assert_eq!(g.get("achieved").and_then(JsonValue::as_bool), Some(false));
        assert!(g.get("evidence_file").map(|x| x.is_null()).unwrap_or(false));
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
fn wbs_phase22_markdown_matches_index_and_states_governance_red_lines() {
    let idx = parse_json(&read_root("tests/results/wbs_phase22_index.json")).expect("valid index");
    let md = read_root("docs/WBS_Phase22_v1.0.md");

    for needle in [
        "document_id: AIPWE-WBS-PHASE22-001",
        "status: DRAFT_PENDING_SIGNATURE",
        "AIPWE-WBS-P19-001",
        "AIPWE-WBS-001 v1.0",
        "LoopbackOnly",
        "https_tls_unsupported_pure_std",
        "OS child process isolation",
        "NOT durable audit evidence",
        "DRAFT_PENDING_SIGNATURE",
        "ADR-JS-001",
        "xt-js-runtime",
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
        "P20",
        "P21",
    ] {
        assert!(md.contains(needle), "markdown missing keyword: {needle}");
    }

    assert!(!md.contains("\"status\": \"achieved\""));
    assert!(!md.contains("\"achieved\": true"));
    assert!(!md.contains("validate_wbs_phase22.py"));
    assert!(!md.contains("production_ready"));
    assert!(!md.contains("chromium_compatible"));

    for wp in idx
        .get("work_packages")
        .and_then(JsonValue::as_array)
        .expect("wps")
    {
        let id = wp.get("id").and_then(JsonValue::as_str).unwrap();
        let scope = wp.get("scope").and_then(JsonValue::as_str).unwrap();
        assert!(ALLOWED_SCOPE.contains(&scope));
        assert_eq!(scope, "fixture_only");
        let expected_prefix = format!("`{scope}` / `");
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
        let row = rows[0];
        let pos = row
            .find(&expected_prefix)
            .unwrap_or_else(|| panic!("{id} md row missing scope/status cell"));
        let after = &row[pos + expected_prefix.len()..];
        let end = after
            .find('`')
            .expect("md row status token must be backticked");
        let md_status = &after[..end];
        assert!(
            ALLOWED_STATUS.contains(&md_status),
            "{id} md status not in whitelist: {md_status}"
        );
        for forbidden in FORBIDDEN_STATUS_TOKENS {
            assert!(!md_status.contains(forbidden));
        }
    }

    for i in 1..=4 {
        assert!(md.contains(&format!("G-P22-{i}")));
    }
    assert!(!md.contains("G-P22-5"));

    let parent_ids = load_parent_ids();
    for token in collect_parent_wp_tokens(&md) {
        assert!(
            parent_ids.contains(&token),
            "markdown references nonexistent parent WP id: {token}"
        );
    }

    let expected_tokens: BTreeSet<String> = FORMAL_WP_IDS.iter().map(|s| s.to_string()).collect();
    assert_eq!(collect_stage_wp_tokens(&md), expected_tokens);
    assert_eq!(
        collect_stage_wp_tokens(include_str!("p22_docs_contract_tests.rs")),
        expected_tokens
    );
}

#[test]
fn adr_js_001_unsigned_draft_has_uv_mapping_and_blank_signatures() {
    let adr = read_root("docs/design/ADR-JS-001_Uv_Style_Managed_JS_Runtime.md");
    for needle in [
        "document_id: ADR-JS-001",
        "status: DRAFT_PENDING_SIGNATURE",
        "POC_EVIDENCE_ONLY_NOT_ACCEPTANCE",
        "python-build-standalone",
        "xt-js-runtime",
        "boa_engine",
        "runtime-receipt.json",
        "XT_JS_RUNTIME",
        "xt-js-sitecustomize",
        "22 行",
        "HtmlDocument",
        "JsWorkerHandle",
        "LoopbackOnly",
        "https_tls_unsupported_pure_std",
        "G-P22-1",
        "rc=4",
        "56 项",
        "未执行",
        "签署栏",
    ] {
        assert!(adr.contains(needle), "ADR draft missing keyword: {needle}");
    }
    assert!(adr.contains("uv") && adr.contains("uv 风格"));
    assert!(!adr.contains("已签署"));
    assert!(!adr.contains("status: APPROVED"));
    assert!(!adr.contains("status: ACCEPTED"));
    for line in [
        "架构委员会：________",
        "要件方：________",
        "安全评审负责人：________",
        "日期：________",
    ] {
        assert!(
            adr.lines().any(|l| l.trim_end() == line),
            "signature line must remain blank placeholder: {line}"
        );
    }
    // Must stay outside docs/adr/ so release-readiness unsigned ADR scan count is unchanged.
    assert!(!root()
        .join("docs/adr/ADR-JS-001_Uv_Style_Managed_JS_Runtime.md")
        .exists());

    let p20 = read_root("docs/design/P20_Engine_Route_ADR_Preparation.md");
    assert!(p20.contains("status: DRAFT_PENDING_SIGNATURE"));
    assert!(p20.contains("签署："));
}

#[test]
fn run_all_keeps_27_validators_and_registry_mutations_and_gates_untouched() {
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
    assert!(
        !sh.contains("phase22"),
        "run_all.sh must not add phase22 script"
    );
    assert!(
        !ps1.contains("phase22"),
        "run_all.ps1 must not add phase22 script"
    );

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

    let red_green = read_root("tests/scripts/run_red_green_gate.py");
    let start = red_green
        .find("MUTATIONS = [")
        .expect("MUTATIONS list present");
    let tail = &red_green[start..];
    let end = tail
        .find("\ndef ")
        .expect("top-level definition after MUTATIONS present");
    let mutations_block = &tail[..end];
    assert_eq!(
        mutations_block.matches("\"defect\":").count(),
        98,
        "official MUTATIONS list must keep 98 mutations"
    );

    let mother_idx = parse_json(&read_root("tests/results/wbs_index.json")).expect("mother index");
    let milestones = mother_idx
        .get("milestones")
        .and_then(JsonValue::as_array)
        .expect("mother milestones array");
    let mut ac_checked = 0;
    for m in milestones {
        let gate = m.get("gate").and_then(JsonValue::as_str).unwrap_or("");
        if ["AC-01", "AC-02", "AC-03", "AC-04"].contains(&gate) {
            ac_checked += 1;
            assert_eq!(m.get("achieved").and_then(JsonValue::as_bool), Some(false));
        }
    }
    assert_eq!(ac_checked, 4, "AC-01..AC-04 milestones must all be present");
    let mother_wps = mother_idx
        .get("work_packages")
        .and_then(JsonValue::as_array)
        .expect("mother work_packages");
    let wp706 = mother_wps
        .iter()
        .find(|w| w.get("id").and_then(JsonValue::as_str) == Some("WP-7.06"))
        .expect("WP-7.06 must exist in mother WBS");
    assert!(wp706
        .get("status")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .contains("release_gate_blocked"));
}

#[test]
fn delivery_workspace_lockfile_and_manifest_stay_pure_std_five_packages() {
    let lock = read_root("Cargo.lock");
    assert_eq!(
        lock.matches("[[package]]").count(),
        5,
        "root Cargo.lock must contain exactly 5 workspace packages"
    );
    assert!(
        !lock.contains("source ="),
        "root Cargo.lock must have zero third-party registry source entries"
    );
    for pkg in [
        "aiweb-core",
        "aiwebctl",
        "aiweb-console",
        "aiweb-headed",
        "aiweb-ego",
    ] {
        assert!(lock.contains(&format!("name = \"{pkg}\"")));
    }
    let cargo_toml = read_root("Cargo.toml");
    assert!(
        !cargo_toml.contains("boa"),
        "root Cargo.toml must not depend on Boa"
    );
    assert!(cargo_toml.contains(
        "members = [\"crates/aiweb-core\", \"apps/aiwebctl\", \"apps/aiweb-console\", \"apps/aiweb-headed\", \"apps/aiweb-ego\"]"
    ));
}
