//! P17-04b release_gate.py hardening and probe_release_readiness.py contract tests.
//!
//! All negative samples live exclusively in per-test subdirectories of the OS temp dir.
//! No test ever writes `tests/results/verified_execution.json` in the repository, and no
//! test signs an ADR in the repository. Synthetic fixtures only verify script logic.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const HEAD_SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const OTHER_SHA: &str = "89abcdef0123456789abcdef0123456789abcdef";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after UNIX_EPOCH")
            .as_nanos();
        let nonce = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
        let dir = std::env::temp_dir().join(format!(
            "p17_gate_test_{}_{}",
            std::process::id(),
            nanos + nonce
        ));
        fs::create_dir_all(&dir).expect("create dedicated temp test directory");
        Self { path: dir }
    }

    fn cleanup(&self) {
        let temp_base = std::env::temp_dir();
        let is_own_temp_child = self.path.parent() == Some(temp_base.as_path())
            && self
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.starts_with("p17_gate_test_"));
        assert!(
            is_own_temp_child,
            "refuse to clean non-temp directory: {}",
            self.path.display()
        );
        if self.path.exists() {
            fs::remove_dir_all(&self.path).expect("remove own temp test subdirectory");
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let temp_base = std::env::temp_dir();
        let is_own_temp_child = self.path.parent() == Some(temp_base.as_path())
            && self
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.starts_with("p17_gate_test_"));
        if is_own_temp_child && self.path.exists() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run_with_python(build_args: impl Fn(&str) -> Vec<OsString>) -> Output {
    for interpreter in ["python", "python3"] {
        let args = build_args(interpreter);
        match Command::new(interpreter).args(&args).output() {
            Ok(out) => return out,
            Err(_) => continue,
        }
    }
    panic!("neither `python` nor `python3` could be spawned");
}

fn run_gate(root: &Path, expected_sha: Option<&str>) -> (i32, String) {
    let script = repo_root().join("tests/scripts/release_gate.py");
    let root_str = root.to_string_lossy().into_owned();
    let sha_arg = expected_sha.map(str::to_owned);
    let out = run_with_python(|_py| {
        let mut args = vec![
            OsString::from(script.to_string_lossy().as_ref()),
            OsString::from("--root"),
            OsString::from(root_str.as_str()),
        ];
        if let Some(sha) = &sha_arg {
            args.push(OsString::from("--expected-code-sha"));
            args.push(OsString::from(sha.as_str()));
        }
        args
    });
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), combined)
}

fn p0_ids() -> Vec<String> {
    let mut ids: Vec<String> = (1..=10).map(|i| format!("RED-DD-{i:03}")).collect();
    ids.extend((19..=26).map(|i| format!("RED-BD-{i:03}")));
    ids
}

struct FixtureSpec {
    code_sha: String,
    environment_digest: String,
    sandbox_digest: String,
    approvals: String,
    run_id: String,
    evidence_subdir: String,
    all_passed: bool,
    include_cases: bool,
    include_environment_digest: bool,
    include_code_sha: bool,
    include_run_id: bool,
    executed_at: String,
}

impl Default for FixtureSpec {
    fn default() -> Self {
        Self {
            code_sha: HEAD_SHA.to_owned(),
            environment_digest: "b2".repeat(32),
            sandbox_digest: "a1".repeat(32),
            approvals: "docs/adr/ADR-TEST-001-signed.md".to_owned(),
            run_id: "ci-run-20261231-abcdef123456".to_owned(),
            evidence_subdir: "evidence".to_owned(),
            all_passed: true,
            include_cases: true,
            include_environment_digest: true,
            include_code_sha: true,
            include_run_id: true,
            executed_at: "2026-12-31T08:00:00Z".to_owned(),
        }
    }
}

fn write_fixture(root: &Path, spec: &FixtureSpec) {
    fs::create_dir_all(root.join("tests/results")).unwrap();
    fs::create_dir_all(root.join("evidence")).unwrap();
    fs::create_dir_all(root.join("docs/adr")).unwrap();

    // Synthetic signed ADR fixture (temp dir only; never placed in the repository).
    fs::write(
        root.join("docs/adr/ADR-TEST-001-signed.md"),
        "---\nstatus: SIGNED\n---\n# Synthetic ADR fixture\n签署：Alice Chen\n",
    )
    .unwrap();

    let state = if spec.all_passed {
        "passed"
    } else {
        "not_available"
    };
    let mut case_blocks = Vec::new();
    for cid in p0_ids() {
        let evidence_rel = format!("{}/{}.log", spec.evidence_subdir, cid);
        if spec.evidence_subdir == "evidence" {
            fs::write(
                root.join("evidence").join(format!("{cid}.log")),
                format!("synthetic artifact body for {cid}\n"),
            )
            .unwrap();
        }
        case_blocks.push(format!(
            "    \"{cid}\": {{\"state\": \"{state}\", \"evidence\": \"{evidence_rel}\", \"executed_at\": \"{}\"}}",
            spec.executed_at
        ));
    }

    let mut fields = Vec::new();
    if spec.include_run_id {
        fields.push(format!("  \"run_id\": \"{}\"", spec.run_id));
    }
    if spec.include_code_sha {
        fields.push(format!("  \"code_sha\": \"{}\"", spec.code_sha));
    }
    fields.push(format!(
        "  \"linux_sandbox_digest\": \"{}\"",
        spec.sandbox_digest
    ));
    if spec.include_environment_digest {
        fields.push(format!(
            "  \"environment_digest\": \"{}\"",
            spec.environment_digest
        ));
    }
    fields.push(format!(
        "  \"signed_adr_approvals\": \"{}\"",
        spec.approvals
    ));
    if spec.include_cases {
        fields.push(format!(
            "  \"cases\": {{\n{}\n  }}",
            case_blocks.join(",\n")
        ));
    }

    fs::write(
        root.join("tests/results/verified_execution.json"),
        format!("{{\n{}\n}}\n", fields.join(",\n")),
    )
    .unwrap();
}

fn assert_blocked(root: &Path, expected_sha: Option<&str>, needle: &str) -> String {
    let (rc, out) = run_gate(root, expected_sha);
    assert_eq!(
        rc, 4,
        "expected fail-closed rc=4, got rc={rc}; output:\n{out}"
    );
    assert!(
        out.contains(needle),
        "expected output to contain {needle:?}; output:\n{out}"
    );
    out
}

#[test]
fn missing_verified_execution_file_returns_4() {
    let tmp = TempDir::new();
    assert_blocked(&tmp.path, Some(HEAD_SHA), "no verified_execution.json");
    tmp.cleanup();
}

#[test]
fn missing_environment_digest_returns_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        include_environment_digest: false,
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "environment_digest");
    tmp.cleanup();
}

#[test]
fn code_sha_not_equal_expected_head_returns_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        code_sha: OTHER_SHA.to_owned(),
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "code_sha mismatch");
    tmp.cleanup();
}

#[test]
fn environment_digest_ok_placeholder_returns_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        environment_digest: "ok".to_owned(),
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(
        &tmp.path,
        Some(HEAD_SHA),
        "environment_digest is a placeholder string",
    );
    tmp.cleanup();
}

#[test]
fn environment_digest_all_zeros_returns_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        environment_digest: "0".repeat(64),
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "environment_digest");
    tmp.cleanup();
}

#[test]
fn linux_sandbox_digest_pending_placeholder_returns_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        sandbox_digest: "pending".to_owned(),
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "linux_sandbox_digest");
    tmp.cleanup();
}

#[test]
fn code_sha_non_40_hex_format_returns_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        code_sha: "abc123".to_owned(),
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "code_sha must be a 40-character");
    tmp.cleanup();
}

#[test]
fn placeholder_signed_adr_approvals_returns_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        approvals: "ok".to_owned(),
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "signed_adr_approvals");
    tmp.cleanup();
}

#[test]
fn approval_referencing_unsigned_draft_adr_returns_4() {
    let tmp = TempDir::new();
    write_fixture(&tmp.path, &FixtureSpec::default());
    fs::write(
        tmp.path.join("docs/adr/ADR-TEST-001-signed.md"),
        "---\nstatus: DRAFT_PENDING_SIGNATURE\n---\n# Draft ADR\n架构委员会：______\n",
    )
    .unwrap();
    assert_blocked(&tmp.path, Some(HEAD_SHA), "DRAFT_PENDING");
    tmp.cleanup();
}

#[test]
fn approval_adr_path_traversal_outside_root_returns_4() {
    let tmp = TempDir::new();
    let outside = TempDir::new();
    write_fixture(&tmp.path, &FixtureSpec::default());
    fs::write(
        outside.path.join("external-signed-adr.md"),
        "---\nstatus: SIGNED\n---\n外部签署 ADR\n签署：External Reviewer\n",
    )
    .unwrap();
    let outside_name = outside.path.file_name().unwrap().to_str().unwrap();
    let traversal_rel = format!("../{outside_name}/external-signed-adr.md");
    assert!(outside.path.join("external-signed-adr.md").is_file());
    let spec = FixtureSpec {
        approvals: traversal_rel,
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "traversal");
    outside.cleanup();
    tmp.cleanup();
}

#[test]
fn missing_case_evidence_files_return_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        evidence_subdir: "evidence_missing".to_owned(),
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "evidence file missing");
    tmp.cleanup();
}

#[test]
fn p0_case_state_not_passed_returns_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        all_passed: false,
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "state=");
    tmp.cleanup();
}

#[test]
fn missing_cases_required_field_returns_4() {
    let tmp = TempDir::new();
    let spec = FixtureSpec {
        include_cases: false,
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "missing schema required fields");
    tmp.cleanup();
}

#[test]
fn non_git_root_without_expected_sha_returns_4() {
    let tmp = TempDir::new();
    write_fixture(&tmp.path, &FixtureSpec::default());
    assert_blocked(&tmp.path, None, "git HEAD");
    tmp.cleanup();
}

#[test]
fn invalid_json_and_placeholder_case_timestamp_return_4() {
    let tmp = TempDir::new();
    fs::create_dir_all(tmp.path.join("tests/results")).unwrap();
    fs::write(
        tmp.path.join("tests/results/verified_execution.json"),
        b"{not-valid-json",
    )
    .unwrap();
    assert_blocked(&tmp.path, Some(HEAD_SHA), "not valid JSON");

    let spec = FixtureSpec {
        executed_at: "pending".to_owned(),
        ..Default::default()
    };
    write_fixture(&tmp.path, &spec);
    assert_blocked(&tmp.path, Some(HEAD_SHA), "executed_at");
    tmp.cleanup();
}

#[test]
fn default_cli_on_real_repo_remains_blocked_and_creates_nothing() {
    let script = repo_root().join("tests/scripts/release_gate.py");
    let out = run_with_python(|_| vec![OsString::from(script.to_string_lossy().as_ref())]);
    assert_eq!(
        out.status.code(),
        Some(4),
        "default release_gate must stay rc=4"
    );
    assert!(!repo_root()
        .join("tests/results/verified_execution.json")
        .exists());
}

fn git_ok(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("spawn git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn write_probe_fixture(root: &Path) -> String {
    git_ok(root, &["init", "-q"]);
    git_ok(root, &["config", "user.name", "Fixture Bot"]);
    git_ok(root, &["config", "user.email", "fixture@example.invalid"]);
    git_ok(
        root,
        &["commit", "-q", "--allow-empty", "-m", "fixture init"],
    );
    let sha = git_ok(root, &["rev-parse", "HEAD"]);
    assert_eq!(sha.len(), 40);

    let spec = FixtureSpec {
        code_sha: sha.clone(),
        ..Default::default()
    };
    write_fixture(root, &spec);

    let mut table = String::from("| ID | c1 | title | c3 | impl | exec |\n");
    for cid in p0_ids() {
        table.push_str(&format!("| {cid} | c1 | t | c3 | 已实现 | 已执行 |\n"));
    }
    fs::create_dir_all(root.join("docs/design")).unwrap();
    fs::write(root.join("docs/design/Test_Design_UT_IT_ST_v1.0.md"), table).unwrap();

    fs::create_dir_all(root.join("docs/assessment")).unwrap();
    // Includes the standing prohibition sentence on purpose: once status and signature rows are
    // signed/frozen, that sentence alone must NOT trigger a false positive.
    fs::write(
        root.join("docs/assessment/DEC-02-03-poc-protocol.md"),
        "| status | FROZEN |\n\n## 签署栏\n\n| 角色 | 姓名 | 日期 | 结论 |\n|---|---|---|---|\n| 要件方签署 | Alice | 2026-12-31 | APPROVED |\n\n> 未冻结前不得实现真实 DOM/JS/布局，不得宣称浏览器兼容。\n",
    )
    .unwrap();
    fs::write(
        root.join("docs/assessment/p16-architecture-plugin-cluster-audit.md"),
        "---\nstatus: DRAFT_PENDING_SIGNATURE\n---\n# Engineering audit report (informational)\n",
    )
    .unwrap();

    fs::create_dir_all(root.join("tests/scripts")).unwrap();
    fs::write(
        root.join("tests/scripts/run_native_security_gate.sh"),
        "#!/usr/bin/env bash\nexit 0\n",
    )
    .unwrap();
    fs::write(
        root.join("tests/scripts/run_native_perf_gate.sh"),
        "#!/usr/bin/env bash\nexit 0\n",
    )
    .unwrap();
    fs::write(root.join("LICENSE"), "MIT License\n").unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[workspace.package]\nlicense = \"MIT\"\n",
    )
    .unwrap();

    sha
}

fn run_probe_mode(root: &Path, mode: &str) {
    let probe_script = repo_root().join("tests/scripts/probe_release_readiness.py");
    let script_str = probe_script.to_string_lossy().replace('\\', "/");
    let root_str = root.to_string_lossy().replace('\\', "/");
    let snippet = r#"
import importlib.util, sys
mod_path, scan_root, mode = sys.argv[1], sys.argv[2], sys.argv[3]
spec_obj = importlib.util.spec_from_file_location("probe_release_readiness", mod_path)
mod = importlib.util.module_from_spec(spec_obj)
spec_obj.loader.exec_module(mod)
plat = {"system": "Linux", "machine": "x86_64", "is_native_linux": True}
report = mod.compute_readiness(scan_root, platform_info=plat)
sig = report["signatures"]
audit_rel = "docs/assessment/p16-architecture-plugin-cluster-audit.md"
assert audit_rel in sig["informational_files"], sig
assert audit_rel not in sig["unsigned_files"], sig
if mode == "positive":
    assert report["verdict"] != "BLOCKED", report["blocking_reasons"]
    assert report["rc"] == 0, report
    assert report["blocking_reasons"] == [], report["blocking_reasons"]
    assert sig["dec_02_03_frozen_signed"], sig
elif mode == "unsigned_adr":
    assert report["verdict"] == "BLOCKED" and report["rc"] == 4, report
elif mode == "unfrozen_dec":
    assert report["verdict"] == "BLOCKED" and report["rc"] == 4, report
    assert not sig["dec_02_03_frozen_signed"], sig
else:
    raise AssertionError(f"unknown mode {mode}")
print("probe branch check OK:", mode, report["verdict"], report["rc"])
"#;
    let out = run_with_python(|_| {
        vec![
            OsString::from("-c"),
            OsString::from(snippet),
            OsString::from(&script_str),
            OsString::from(&root_str),
            OsString::from(mode),
        ]
    });
    assert_eq!(
        out.status.code(),
        Some(0),
        "probe pure-function branch check ({mode}) failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn probe_compute_readiness_positive_branch_not_blocked() {
    let tmp = TempDir::new();
    write_probe_fixture(&tmp.path);
    run_probe_mode(&tmp.path, "positive");
    tmp.cleanup();
}

#[test]
fn probe_compute_readiness_unsigned_adr_negative_branch_blocked() {
    let tmp = TempDir::new();
    write_probe_fixture(&tmp.path);
    fs::write(
        tmp.path.join("docs/adr/ADR-DD-099-new-draft.md"),
        "---\nstatus: DRAFT_PENDING_SIGNATURE\n---\n# New ADR draft\n架构委员会：______\n",
    )
    .unwrap();
    run_probe_mode(&tmp.path, "unsigned_adr");
    tmp.cleanup();
}

#[test]
fn probe_compute_readiness_unfrozen_dec_negative_branch_blocked() {
    let tmp = TempDir::new();
    write_probe_fixture(&tmp.path);
    fs::write(
        tmp.path.join("docs/assessment/DEC-02-03-poc-protocol.md"),
        "| status | `PLANNING_ONLY_DEC_NOT_FROZEN` |\n| 要件方签署 |  |  |  |\n> 未冻结前不得实现真实 DOM/JS/布局，不得宣称浏览器兼容。\n",
    )
    .unwrap();
    run_probe_mode(&tmp.path, "unfrozen_dec");
    tmp.cleanup();
}

#[test]
fn probe_cli_on_real_repo_returns_4_and_blocked() {
    let script = repo_root().join("tests/scripts/probe_release_readiness.py");
    let out = run_with_python(|_| vec![OsString::from(script.to_string_lossy().as_ref())]);
    assert_eq!(out.status.code(), Some(4));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"verdict\": \"BLOCKED\""));
    assert!(stdout.contains("\"informational_files\""));
    assert!(stdout.contains("verdict=BLOCKED（rc=4）"));
}
