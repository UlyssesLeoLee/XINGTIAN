//! P19-05 red-green gate runner read-only contract tests.
//!
//! These tests ONLY invoke `run_red_green_gate.py` in `--dry-run-plan` mode or
//! with invalid `--shards` values that abort before any worktree sync, source
//! write or matrix write. They NEVER run a real mutation pass.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

use aiweb_console::headless_json::{parse_json, JsonValue};
use aiweb_console::headless_png::sha256_hex_bytes;

const EXPECTED_MUTATION_ORDER: [&str; 98] = [
    "A-1 cross-tenant drop",
    "A-2 empty context identity",
    "A-3 Unauthorized -> 401",
    "B-1 uncertain effect retry_safe when reconciled",
    "A-4 resume past barrier",
    "C-1 cross-page event order fabricated",
    "C-2 concurrent snapshot diff silently ordered",
    "C-3 stale locator reused after mutation",
    "P2-03 clock lease expiry boundary relaxed",
    "P2-04 uncertain effect marked retry_safe",
    "P2-08 sensitive key not redacted",
    "P3-02 A2A terminal states can be escaped",
    "P3-03 stale epoch accepted after handoff",
    "P3-04 compaction drops pinned items",
    "P3-05 stale snapshot reference accepted",
    "P4-01 stale generation accepted by read",
    "P4-03 expired credential handle accepted by use_handle",
    "P4-04 divergent memory signals admitted by admit",
    "P4-06 missing capability admitted by sandbox admit",
    "P6-01 unknown scenario accepted by /api/run",
    "P5-01 unknown invoke command accepted",
    "console response security header dropped (nosniff)",
    "console request-size cap removed",
    "P7-01 unknown batch scenario accepted",
    "P7-01 report drops fixture-only boundary flag",
    "P7-01 session reset is a no-op",
    "P7-01 single run not appended to session log",
    "P8-01 contract drops fixture-only boundary flag",
    "P8-01 sha256 replaced with fixed digest",
    "P8-01 transcript drops durable-audit boundary",
    "P8-01 compare ignores expected digest",
    "P8-01 runs query accepts unknown parameter",
    "P8-04 contract and transcript routes missing",
    "P8-04 invalid runs query silently serves all runs",
    "P8-07 HTTP request reader stops after first read",
    "P9-01 step trace not captured on record",
    "P9-01 snapshot digest verification disabled",
    "P9-01 import skips session restore",
    "P9-01 diff always reports equal",
    "P9-02 diagnostics endpoint list missing",
    "P9-02 diagnostics panel buttons missing",
    "P9-04 diagnostics routes missing",
    "P9-04 invalid snapshot accepted by verify route",
    "P10-01 headless mode refusal removed",
    "P10-01 unknown --mode silently accepted",
    "P10-01 unknown scenario accepted",
    "P10-01 bounded log cap removed",
    "P10-01 kernel isolation flag flipped",
    "P10-01 mode banner weakened",
    "P11-01 headless mode refusal removed",
    "P11-01 unknown space accepted",
    "P11-01 handoff epoch fencing removed",
    "P11-01 z-buffer depth test disabled",
    "P11-01 toon outline pass removed",
    "P11-02 WebGL depth test removed",
    "P12-01 reset epoch monotonicity removed",
    "P12-01 handoff generation advance removed",
    "P12-01 user control agent writes allowed",
    "P12-02 WebGL outline depth bias removed",
    "P12-02 API-derived Ego state replaced with hardcoded epoch",
    "P13-01 relative dot-dot path normalization removed",
    "P13-01 https refusal bypassed",
    "P13-01 http content-length body cap bypassed",
    "P13-02 html void element pushed onto open stack",
    "P13-03 css specificity tuple order reversed",
    "P13-04 layout display none subtree not skipped",
    "P13-04 browser snapshot generation staleness check removed",
    "P13-04 browser agent_navigate epoch fencing bypassed",
    "P13-05 workspace pin generation staleness check removed",
    "P13-05 3D page quad click UV mapping removed",
    "P13-05 3D Back dock action replaced with Home navigation",
    "P13-05 workspace agent_open_url bypasses handoff epoch fencing",
    "P14-01 link_at skips relative URL resolution and returns current page URL",
    "P14-01 find_in_page query is not lowercased (case sensitivity regression)",
    "P14-01 zoom relayout fails to scale font size",
    "P14-03 background open_in_new_tab steals foreground tab focus",
    "P14-03 toggle_bookmark_current fails to remove existing bookmark",
    "P14-03 open_omnibox routes local search query to about:home instead of search",
    "P14-03 open_target stops intercepting about:clear-history command",
    "P14-02 toon toolbar Back button remains clickable when history empty",
    "P14-04 main menu disabled items bypass enabled guard and execute",
    "P14-04 CopyLinkUrl context command fails to fill clipboard output buffer",
    "P14-ADV-01 Outbound HTTP request line/Host CRLF header injection via public Url fields",
    "P14-ADV-02 Bare CR control characters accepted inside HTTP response header lines and cookie jar",
    "P14-ADV-03 Percent-encoded leading double slash in file URL path bypasses UNC/authority check",
    "P14-ADV-04 HttpFetcher file scheme ignores non-empty remote Url.host on directly constructed Url",
    "P14-ADV-05 Failed new_tab target leaves previous tab pins attached to fresh active session",
    "P14-ADV-06 about:search prefix lookalike URLs wrongly intercepted as local search pages",
    "P14-ADV-07 Bookmark URLs stored without canonicalization causing dedup/toggle mismatch",
    "P14-ADV-08 RectI::right overflows i32 on extreme rect coordinates instead of saturating",
    "P14-ADV-09 Find highlight local coordinates overflow i32 addition before viewport clipping",
    "P14-ADV-10 Tab slot multiplication overflows i32 for very large tab counts",
    "P14-ADV-11 Context menu card surface missing hit blocker so non-item clicks fall through to tabs",
    "P14-ADV-12 Main menu card surface missing hit blocker on header and separator areas",
    "P14-ADV-13 Esc in Omnibox EDIT closes lower suggestion layer while higher context/main menu stays open",
    "P14-ADV-14 Suggestion Up/Down keyboard selection cycles past 7 rendered rows into invisible items",
    "P14-ADV-15 Middle click guard inverted for menu_open allows closing tabs underneath open menus",
    "P14-ADV-16 bookmark toggle toast reports removed when add fails at bookmark limit",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn matrix_path() -> PathBuf {
    repo_root().join("tests/results/red_green_matrix.json")
}

fn run_script(args: &[&str]) -> Output {
    for interpreter in ["python", "python3"] {
        let mut full_args = Vec::<OsString>::new();
        full_args.push(OsString::from("tests/scripts/run_red_green_gate.py"));
        for a in args {
            full_args.push(OsString::from(a));
        }
        match Command::new(interpreter)
            .args(&full_args)
            .current_dir(repo_root())
            .output()
        {
            Ok(out) => return out,
            Err(_) => continue,
        }
    }
    panic!("neither `python` nor `python3` could be spawned");
}

struct MatrixSnapshot {
    bytes: Vec<u8>,
    sha256: String,
    modified: SystemTime,
}

fn snapshot_matrix() -> MatrixSnapshot {
    let p = matrix_path();
    let bytes = fs::read(&p).expect("read existing red_green_matrix.json");
    let modified = fs::metadata(&p)
        .and_then(|m| m.modified())
        .expect("matrix mtime");
    let sha256 = sha256_hex_bytes(&bytes);
    MatrixSnapshot {
        bytes,
        sha256,
        modified,
    }
}

impl MatrixSnapshot {
    fn assert_unchanged(&self) {
        let now = snapshot_matrix();
        assert_eq!(self.sha256, now.sha256, "matrix SHA-256 changed");
        assert_eq!(self.bytes, now.bytes, "matrix bytes changed");
        assert_eq!(self.modified, now.modified, "matrix mtime changed");
    }
}

fn parse_plan(out: &Output) -> JsonValue {
    assert!(
        out.status.success(),
        "expected rc=0, got {:?}: stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::str::from_utf8(&out.stdout).expect("utf8 stdout");
    parse_json(text).expect("stdout is valid JSON")
}

fn shard_array(plan: &JsonValue, expected_shards: usize) -> &[JsonValue] {
    assert_eq!(plan.get("total").and_then(JsonValue::as_u64), Some(98));
    assert_eq!(
        plan.get("total_mutations").and_then(JsonValue::as_u64),
        Some(98)
    );
    assert_eq!(
        plan.get("num_shards").and_then(JsonValue::as_u64),
        Some(expected_shards as u64)
    );
    plan.get("shards")
        .and_then(JsonValue::as_array)
        .expect("shards array")
}

fn collect_and_verify_partition(plan: &JsonValue, expected_shards: usize) -> Vec<usize> {
    let shards = shard_array(plan, expected_shards);
    assert_eq!(shards.len(), expected_shards);
    let order: Vec<&str> = plan
        .get("mutation_order")
        .and_then(JsonValue::as_array)
        .expect("mutation_order array")
        .iter()
        .map(|v| v.as_str().expect("mutation name str"))
        .collect();
    assert_eq!(order.len(), 98);

    let mut seen = [false; 98];
    let mut union_indices = Vec::new();
    for shard in shards {
        let indices: Vec<usize> = shard
            .get("indices")
            .and_then(JsonValue::as_array)
            .expect("indices array")
            .iter()
            .map(|v| v.as_u64().expect("index u64") as usize)
            .collect();
        assert!(!indices.is_empty(), "every shard must be non-empty");
        for pair in indices.windows(2) {
            assert!(pair[0] < pair[1], "indices within shard must be ascending");
        }
        let names = shard
            .get("names")
            .and_then(JsonValue::as_array)
            .expect("names array");
        assert_eq!(names.len(), indices.len());
        assert!(shard.get("worktree").and_then(JsonValue::as_str).is_some());
        assert!(shard
            .get("target_dir")
            .and_then(JsonValue::as_str)
            .is_some());
        for (pos, &idx) in indices.iter().enumerate() {
            assert!(idx < 98, "index {idx} out of range");
            assert!(!seen[idx], "duplicate index {idx}");
            seen[idx] = true;
            assert_eq!(
                names[pos].as_str(),
                Some(order[idx]),
                "shard name must match mutation_order[index]"
            );
            union_indices.push(idx);
        }
    }
    assert!(seen.iter().all(|x| *x), "union must cover all 0..97");
    union_indices.sort_unstable();
    assert_eq!(union_indices, (0..98).collect::<Vec<usize>>());
    union_indices
}

#[test]
fn default_and_shards1_dry_run_plan_complete_and_read_only() {
    let before = snapshot_matrix();
    for args in [
        &["--dry-run-plan"][..],
        &["--shards", "1", "--dry-run-plan"][..],
    ] {
        let out = run_script(args);
        let plan = parse_plan(&out);
        let union = collect_and_verify_partition(&plan, 1);
        assert_eq!(union, (0..98).collect::<Vec<usize>>());
    }
    before.assert_unchanged();
}

#[test]
fn shards4_dry_run_plan_partitions_0_to_97_disjointly() {
    let before = snapshot_matrix();
    let out = run_script(&["--shards", "4", "--dry-run-plan"]);
    let plan = parse_plan(&out);
    collect_and_verify_partition(&plan, 4);
    let counts: Vec<u64> = plan
        .get("shards")
        .and_then(JsonValue::as_array)
        .unwrap()
        .iter()
        .map(|s| s.get("count").and_then(JsonValue::as_u64).unwrap())
        .collect();
    for c in &counts {
        assert!(
            (24..=25).contains(c),
            "expected ~24-25 per shard, got {counts:?}"
        );
    }
    before.assert_unchanged();
}

#[test]
fn shards8_dry_run_plan_deterministic_and_complete() {
    let before = snapshot_matrix();
    let out1 = run_script(&["--shards", "8", "--dry-run-plan"]);
    let out2 = run_script(&["--shards", "8", "--dry-run-plan"]);
    let plan1 = parse_plan(&out1);
    parse_plan(&out2);
    assert_eq!(
        out1.stdout, out2.stdout,
        "dry-run plan must be deterministic across runs"
    );
    collect_and_verify_partition(&plan1, 8);
    before.assert_unchanged();
}

#[test]
fn invalid_shards_exit_2_without_touching_matrix() {
    let before = snapshot_matrix();
    for args in [
        &["--shards", "0"][..],
        &["--shards", "-3"][..],
        &["--shards", "0", "--dry-run-plan"][..],
    ] {
        let out = run_script(args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected rc=2 for {args:?}, got {:?}",
            out.status.code()
        );
        assert!(
            out.stdout.is_empty(),
            "no plan or log expected on invalid shards"
        );
    }
    before.assert_unchanged();
}

#[test]
fn mutation_order_matches_canonical_98_defect_sequence() {
    let before = snapshot_matrix();
    let out = run_script(&["--shards", "4", "--dry-run-plan"]);
    let plan = parse_plan(&out);
    collect_and_verify_partition(&plan, 4);
    let order: Vec<&str> = plan
        .get("mutation_order")
        .and_then(JsonValue::as_array)
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(order, EXPECTED_MUTATION_ORDER.to_vec());
    before.assert_unchanged();
}
