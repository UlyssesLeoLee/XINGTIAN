#!/usr/bin/env python3
"""Read-only validator for the P4-07 deliverable: SEC negative catalog v1.3.

Checks (never modifies anything, never calls git, stdlib only):
- docs/design/SEC_Negative_Catalog_v1.3.md exists and its YAML frontmatter
  carries document_id AIPWE-SEC-CAT-004, version 1.3.0 and status
  FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE;
- the catalog declares fixture-only / 非安全验收 semantics, keeps the honesty
  anchors (56 项群组/对抗计划全部保持 `未执行`, 公网保持关闭,
  `tests/results/verified_execution.json` 缺失, `release_gate` 仍为 BLOCKED),
  and contains no forbidden acceptance wording;
- docs/design/SEC_Negative_Catalog_v1.0.md, v1.1.md and v1.2.md are still
  present and byte-identical to their pinned whole-file SHA-256 digests
  (any byte change fails; historical files are never rewritten);
- exactly six `### ` module sections exist: origin_isolation (01),
  ssrf_guard (02), credential_broker (03), resource_limits (04),
  network_broker (05), sandbox_admission (06); each has >= 5 scenario rows
  with unique `P4-SEC-<module-number>-xx` ids, at least one backticked
  red_p4_* guard per row, and the exact expected guard mapping for its module;
- total scenario rows are within 30..60, no P4-SEC row sits outside the
  module sections, and there are >= 36 distinct red_p4_* guard names overall;
- every backticked red_p4_* name in the catalog exists as `fn <name>(` in
  crates/aiweb-core/tests/*.rs.
"""
import hashlib
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
CATALOG = ROOT / "docs/design/SEC_Negative_Catalog_v1.3.md"
V10 = ROOT / "docs/design/SEC_Negative_Catalog_v1.0.md"
V11 = ROOT / "docs/design/SEC_Negative_Catalog_v1.1.md"
V12 = ROOT / "docs/design/SEC_Negative_Catalog_v1.2.md"
TESTS_DIR = ROOT / "crates/aiweb-core/tests"

EXPECTED_ID = "AIPWE-SEC-CAT-004"
EXPECTED_VERSION = "1.3.0"
EXPECTED_STATUS = "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE"
V10_ID = "AIPWE-SEC-CAT-001"
V11_ID = "AIPWE-SEC-CAT-002"
V12_ID = "AIPWE-SEC-CAT-003"

# Pinned whole-file SHA-256 digests of the historical v1.0 / v1.1 / v1.2
# catalogs. Every byte (including whitespace and newlines) must stay identical.
HISTORICAL = (
    (V10, V10_ID, "0f5b01a5ee62672416263f60e9a852df3f031115cad0d2de38baf1747e747a1a"),
    (V11, V11_ID, "32b87475acc6b2ee115717a4a333eb762c29df2ff4500d72f7c8eed0d20601bb"),
    (V12, V12_ID, "a9d638fe8716de609f440357f6f9ad329d8114465682d2b3a317a1bb9ea78c3e"),
)

# module name -> scenario id numeric prefix (P4-SEC-<num>-xx)
MODULES = (
    ("origin_isolation", "01"),
    ("ssrf_guard", "02"),
    ("credential_broker", "03"),
    ("resource_limits", "04"),
    ("network_broker", "05"),
    ("sandbox_admission", "06"),
)

EXPECTED_GUARDS = {
    "origin_isolation": (
        "red_p4_01_cross_origin_read_rejected",
        "red_p4_01_cross_tenant_binding_rejected",
        "red_p4_01_stale_generation_rejected",
        "red_p4_01_blank_identity_rejected",
        "red_p4_01_duplicate_label_rejected",
        "red_p4_01_drop_stale_rejected",
        "red_p4_01_origin_with_userinfo_rejected",
        "red_p4_01_empty_partition_after_drop",
    ),
    "ssrf_guard": (
        "red_p4_02_non_http_scheme_rejected",
        "red_p4_02_userinfo_rejected",
        "red_p4_02_loopback_ip_rejected",
        "red_p4_02_private_ip_rejected",
        "red_p4_02_metadata_ip_rejected",
        "red_p4_02_obfuscated_ip_rejected",
        "red_p4_02_redirect_chain_bad_hop_rejected",
        "red_p4_02_empty_resolved_ips_rejected",
    ),
    "credential_broker": (
        "red_p4_03_expired_handle_rejected",
        "red_p4_03_cross_tenant_rejected",
        "red_p4_03_cross_origin_rejected",
        "red_p4_03_cross_action_rejected",
        "red_p4_03_digest_mismatch_rejected",
        "red_p4_03_broker_failure_fails_closed",
        "red_p4_03_replay_rejected",
        "red_p4_03_revoked_handle_rejected",
    ),
    "resource_limits": (
        "red_p4_04_memory_over_limit_rejected",
        "red_p4_04_pid_over_limit_rejected",
        "red_p4_04_cpu_over_limit_rejected",
        "red_p4_04_divergent_memory_signals_rejected",
        "red_p4_04_zero_budget_rejected",
        "red_p4_04_exact_limit_admitted",
        "red_p4_04_missing_cgroup_signal_rejected",
        "red_p4_04_pss_only_over_limit_rejected",
    ),
    "network_broker": (
        "red_p4_05_missing_task_grant_rejected",
        "red_p4_05_missing_target_grant_rejected",
        "red_p4_05_dispatch_without_intent_rejected",
        "red_p4_05_uncertain_not_retry_safe",
        "red_p4_05_intent_duplicate_rejected",
        "red_p4_05_reconcile_without_uncertain_rejected",
        "red_p4_05_redirect_requires_new_grant",
        "red_p4_05_uncertain_never_auto_replayed",
    ),
    "sandbox_admission": (
        "red_p4_06_missing_userns_rejected",
        "red_p4_06_missing_cgroup_rejected",
        "red_p4_06_missing_seccomp_rejected",
        "red_p4_06_missing_capability_drop_rejected",
        "red_p4_06_missing_readonly_fs_rejected",
        "red_p4_06_missing_reaping_rejected",
        "red_p4_06_non_root_required",
        "red_p4_06_all_signals_true_not_acceptance",
    ),
}

MIN_ROWS_PER_MODULE = 5
MIN_TOTAL_ROWS = 30
MAX_TOTAL_ROWS = 60
MIN_DISTINCT_RED_TOTAL = 36

FORBIDDEN = (
    "security_approved",
    "production_ready",
    "chromium_compatible",
    "已通过安全验收",
)

HONESTY_ANCHORS = (
    "56 项群组/对抗计划全部保持 `未执行`",
    "公网保持关闭",
    "`tests/results/verified_execution.json` 缺失",
    "`release_gate` 仍为 BLOCKED",
)

RED_IDENT = re.compile(r"^red_p4_[A-Za-z0-9_]+$")
ROW_ID = re.compile(r"^\|\s*(P4-SEC-(\d{2})-(\d{2}))\s*\|")


def fail(message):
    print(f"FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def rel(path):
    try:
        return path.relative_to(ROOT)
    except ValueError:
        return path


def read_text(path, label):
    if not path.is_file():
        fail(f"{label} missing: {rel(path)}")
    try:
        return path.read_text(encoding="utf8")
    except OSError as exc:
        fail(f"cannot read {label} ({rel(path)}): {exc}")


def read_bytes(path, label):
    if not path.is_file():
        fail(f"{label} missing: {rel(path)}")
    try:
        return path.read_bytes()
    except OSError as exc:
        fail(f"cannot read {label} ({rel(path)}): {exc}")


def sha256_hex(data):
    return hashlib.sha256(data.replace(b"\r\n", b"\n")).hexdigest()


def parse_frontmatter(text):
    if not text.startswith("---\n") and not text.startswith("---\r\n"):
        fail("catalog has no YAML frontmatter starting at line 1")
    lines = text.splitlines()
    end = None
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            end = i
            break
    if end is None:
        fail("catalog frontmatter is not terminated by '---'")
    fm = {}
    for line in lines[1:end]:
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if ":" not in line:
            fail(f"malformed frontmatter line: {line!r}")
        key, value = line.split(":", 1)
        value = value.strip()
        if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
            value = value[1:-1]
        fm[key.strip()] = value
    return fm


def function_names(path):
    try:
        src = path.read_text(encoding="utf8")
    except OSError as exc:
        fail(f"cannot read {path.name}: {exc}")
    return set(re.findall(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", src))


def backticked_red_names(text):
    return {
        token.strip()
        for token in re.findall(r"`([^`\n]+)`", text)
        if RED_IDENT.match(token.strip())
    }


def main():
    text = read_text(CATALOG, "SEC catalog v1.3")
    fm = parse_frontmatter(text)

    if fm.get("document_id") != EXPECTED_ID:
        fail(f"frontmatter document_id is {fm.get('document_id')!r}, expected {EXPECTED_ID!r}")
    if fm.get("version") != EXPECTED_VERSION:
        fail(f"frontmatter version is {fm.get('version')!r}, expected {EXPECTED_VERSION!r}")
    if fm.get("status") != EXPECTED_STATUS:
        fail(f"frontmatter status is {fm.get('status')!r}, expected {EXPECTED_STATUS!r}")
    if EXPECTED_STATUS not in text:
        fail(f"catalog body must contain honesty anchor {EXPECTED_STATUS!r}")

    for module, _ in MODULES:
        if not re.search(rf"(?<![A-Za-z0-9_]){re.escape(module)}(?![A-Za-z0-9_])", text):
            fail(f"catalog never mentions P4 fixture module {module!r}")

    # Honest-scope declarations and forbidden completion wording.
    if "fixture-only" not in text:
        fail("catalog must explicitly declare 'fixture-only' coverage")
    if "非安全验收" not in text:
        fail("catalog must explicitly declare it is not a security acceptance (非安全验收)")
    lowered = text.lower()
    for word in FORBIDDEN:
        hit = word.lower() if word.isascii() else word
        if hit in lowered:
            fail(f"catalog contains forbidden acceptance wording: {word!r}")
    for needle in HONESTY_ANCHORS:
        if needle not in text:
            fail(f"catalog is missing honesty anchor {needle!r}")
    for doc_id in (V10_ID, V11_ID, V12_ID):
        if doc_id not in text:
            fail(f"catalog must relate itself to historical document_id {doc_id!r}")

    # Historical catalogs must remain byte-identical to their pinned digests.
    for path, doc_id, expected_sha in HISTORICAL:
        data = read_bytes(path, f"SEC catalog {path.stem[-4:]}")
        digest = sha256_hex(data)
        if digest != expected_sha:
            fail(
                f"SHA-256 mismatch for {rel(path)}: expected {expected_sha}, "
                f"got {digest} (historical file must stay unmodified)"
            )
        old_text = data.decode("utf8")
        if not re.search(rf"document_id[^\n]{{0,60}}{re.escape(doc_id)}", old_text):
            fail(f"{rel(path)} no longer carries document_id {doc_id!r}")

    # Real guard functions: integration tests only.
    test_fns = set()
    test_files = sorted(TESTS_DIR.glob("*.rs"))
    if not test_files:
        fail(f"no integration test files under {rel(TESTS_DIR)}")
    for path in test_files:
        test_fns |= function_names(path)

    red_names = sorted(backticked_red_names(text))
    if not red_names:
        fail("no red_p4_* guard test names found in backticks")
    missing = [name for name in red_names if name not in test_fns]
    if missing:
        fail(f"guard test name(s) not found as fn <name>( in tests/*.rs: {missing}")
    if len(red_names) < MIN_DISTINCT_RED_TOTAL:
        fail(
            f"only {len(red_names)} distinct red_p4_* guard names, "
            f"need >= {MIN_DISTINCT_RED_TOTAL}"
        )

    # Section boundaries: exactly six `### ` module headings, each ending at
    # the next heading of level 1..3.
    lines = text.splitlines()
    heading_lines = [line for line in lines if line.startswith("### ")]
    if len(heading_lines) != len(MODULES):
        fail(
            f"expected exactly {len(MODULES)} '### ' module sections, "
            f"found {len(heading_lines)}"
        )
    heading_idx = {}
    for i, line in enumerate(lines):
        if not line.startswith("### "):
            continue
        for module, _ in MODULES:
            if re.search(rf"(?<![A-Za-z0-9_]){re.escape(module)}(?![A-Za-z0-9_])", line):
                if module in heading_idx:
                    fail(f"module {module!r} has more than one ### section heading")
                heading_idx[module] = i
    missing_headings = [m for m, _ in MODULES if m not in heading_idx]
    if missing_headings:
        fail(f"no dedicated ### section with table for module(s): {missing_headings}")

    total_rows = 0
    seen_ids = set()
    per_module_rows = {}
    per_module_distinct = {}
    for module, num in MODULES:
        start = heading_idx[module]
        end = len(lines)
        for j in range(start + 1, len(lines)):
            if re.match(r"^#{1,3}\s", lines[j]):
                end = j
                break
        section_lines = lines[start:end]
        section_text = "\n".join(section_lines)
        if "fixture-only" not in section_text:
            fail(f"module section {module!r} does not state fixture-only")

        rows = [ln for ln in section_lines if ln.startswith("| P4-SEC-")]
        if len(rows) < MIN_ROWS_PER_MODULE:
            fail(
                f"module {module!r} has {len(rows)} scenario rows, "
                f"need >= {MIN_ROWS_PER_MODULE}"
            )

        expected = set(EXPECTED_GUARDS[module])
        section_red = backticked_red_names(section_text)
        unexpected = sorted(section_red - expected)
        if unexpected:
            fail(f"module {module!r} cites guard(s) outside its mapping: {unexpected}")
        not_cited = sorted(expected - section_red)
        if not_cited:
            fail(f"module {module!r} section is missing expected guard(s): {not_cited}")

        row_guard_union = set()
        for row in rows:
            id_match = ROW_ID.match(row)
            if not id_match:
                fail(f"malformed scenario row id in {module!r}: {row[:80]!r}")
            sid, row_num, _ = id_match.groups()
            if row_num != num:
                fail(f"scenario id {sid} in {module!r} should start with 'P4-SEC-{num}-'")
            if sid in seen_ids:
                fail(f"duplicate scenario id {sid!r}")
            seen_ids.add(sid)
            row_guards = backticked_red_names(row)
            if not row_guards:
                fail(f"scenario row {sid} in {module!r} cites no red_p4_* guard test")
            for guard in row_guards:
                if guard not in test_fns:
                    fail(f"scenario row {sid} cites missing guard fn {guard!r}")
            row_guard_union |= row_guards
        if row_guard_union != expected:
            fail(
                f"module {module!r} row guards do not match its mapping: "
                f"missing={sorted(expected - row_guard_union)}, "
                f"extra={sorted(row_guard_union - expected)}"
            )

        per_module_rows[module] = len(rows)
        per_module_distinct[module] = len(section_red)
        total_rows += len(rows)

    all_rows = [ln for ln in lines if ln.startswith("| P4-SEC-")]
    if len(all_rows) != total_rows:
        fail(f"{len(all_rows) - total_rows} P4-SEC row(s) sit outside the 6 module sections")
    if total_rows < MIN_TOTAL_ROWS:
        fail(f"only {total_rows} scenario rows in total, need >= {MIN_TOTAL_ROWS}")
    if total_rows > MAX_TOTAL_ROWS:
        fail(f"{total_rows} scenario rows in total, expected <= {MAX_TOTAL_ROWS}")

    print(
        f"OK: SEC negative catalog v1.3 covers {len(MODULES)} P4 fixtures, "
        f"{total_rows} scenarios, {len(red_names)} distinct guard tests, all resolved; "
        f"v1.0/v1.1/v1.2 SHA-256 pinned"
    )
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SystemExit:
        raise
    except Exception as exc:  # keep failures readable and non-zero, no traceback
        print(f"FAIL: unexpected validator error: {exc}", file=sys.stderr)
        sys.exit(1)
