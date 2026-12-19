#!/usr/bin/env python3
"""Read-only validator for the P2-02 deliverable: SEC negative catalog v1.1.

Checks (never modifies anything, never calls git, stdlib only):
- docs/design/SEC_Negative_Catalog_v1.1.md exists and its YAML frontmatter carries
  document_id AIPWE-SEC-CAT-002 and status
  FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE;
- the 5 P2 fixture modules (clock_lease, effect_journal, negotiation, fair_queue,
  audit_trail) each have their own table section with >= 5 P2-SEC scenario rows and
  >= 4 distinct red_p2_* guard test names;
- every backticked red_p2_* guard name exists as `fn <name>(` in
  crates/aiweb-core/tests/*.rs;
- the single [unit] whitelist entry exists in crates/aiweb-core/src/audit_trail.rs
  and is marked `[unit]` in the catalog;
- the text declares fixture-only / 非安全验收 semantics and does not use forbidden
  completion words (whole-word) or the Chinese phrase 已验收;
- docs/design/SEC_Negative_Catalog_v1.0.md is still present and keeps its original
  document_id AIPWE-SEC-CAT-001 (the v1.0 file is only read, never rewritten).
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
CATALOG = ROOT / "docs/design/SEC_Negative_Catalog_v1.1.md"
V10 = ROOT / "docs/design/SEC_Negative_Catalog_v1.0.md"
TESTS_DIR = ROOT / "crates/aiweb-core/tests"
SRC_DIR = ROOT / "crates/aiweb-core/src"

EXPECTED_ID = "AIPWE-SEC-CAT-002"
EXPECTED_STATUS = "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE"
EXPECTED_VERSION = "1.1.0"
V10_ID = "AIPWE-SEC-CAT-001"

MODULES = ("clock_lease", "effect_journal", "negotiation", "fair_queue", "audit_trail")
MIN_ROWS_PER_MODULE = 5
MIN_DISTINCT_RED_PER_MODULE = 4
MIN_TOTAL_ROWS = 25
MIN_DISTINCT_RED = 20

# Unit tests inside src modules that may be cited when marked `[unit]`.
# name -> module file stem (must contain `fn <name>(`).
UNIT_ALLOWLIST = {
    "tampering_is_detected_as_conflict": "audit_trail",
}

FORBIDDEN_WORDS = re.compile(
    r"\b(security_approved|production_ready|chromium_compatible|approved|signed|frozen|achieved)\b",
    re.IGNORECASE,
)
FORBIDDEN_ZH = "已验收"


def fail(message):
    print(f"FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def read_text(path, label):
    if not path.is_file():
        fail(f"{label} missing: {path.relative_to(ROOT) if path.is_relative_to(ROOT) else path}")
    try:
        return path.read_text(encoding="utf8")
    except OSError as exc:
        fail(f"cannot read {label}: {exc}")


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


def main():
    text = read_text(CATALOG, "SEC catalog v1.1")
    fm = parse_frontmatter(text)

    if fm.get("document_id") != EXPECTED_ID:
        fail(f"frontmatter document_id is {fm.get('document_id')!r}, expected {EXPECTED_ID!r}")
    if fm.get("status") != EXPECTED_STATUS:
        fail(f"frontmatter status is {fm.get('status')!r}, expected {EXPECTED_STATUS!r}")
    if fm.get("version") != EXPECTED_VERSION:
        fail(f"frontmatter version is {fm.get('version')!r}, expected {EXPECTED_VERSION!r}")

    # Honest-scope declarations and forbidden completion wording.
    if "fixture-only" not in text:
        fail("catalog must explicitly declare 'fixture-only' coverage")
    if "非安全验收" not in text:
        fail("catalog must explicitly declare it is not a security acceptance (非安全验收)")
    hit = FORBIDDEN_WORDS.search(text)
    if hit:
        fail(f"catalog contains forbidden completion wording: {hit.group(0)!r}")
    if FORBIDDEN_ZH in text:
        fail(f"catalog must not contain the phrase {FORBIDDEN_ZH!r}")
    for needle in ("56", "未执行", "release_gate", "BLOCKED", "verified_execution.json"):
        if needle not in text:
            fail(f"catalog is missing honesty anchor {needle!r}")
    if "与 v1.0 的关系" not in text or V10_ID not in text:
        fail("catalog must relate itself to v1.0 (AIPWE-SEC-CAT-001)")

    # v1.0 remains present with its original id (read-only verification, no git).
    v10_text = read_text(V10, "SEC catalog v1.0")
    m = re.search(r"\|\s*document_id\s*\|\s*(AIPWE-SEC-CAT-\d+)\s*\|", v10_text)
    if not m:
        fail("v1.0 catalog is missing its document_id table row")
    if m.group(1) != V10_ID:
        fail(f"v1.0 catalog document_id changed: {m.group(1)!r} != {V10_ID!r}")
    if "### 1.15" not in v10_text:
        fail("v1.0 catalog no longer carries its original §1.15 sections")

    # Real guard functions.
    test_fns = set()
    test_files = sorted(TESTS_DIR.glob("*.rs"))
    if not test_files:
        fail(f"no integration test files under {TESTS_DIR}")
    for path in test_files:
        test_fns |= function_names(path)

    tokens = re.findall(r"`([^`\n]+)`", text)
    red_ident = re.compile(r"^red_p2_[A-Za-z0-9_]+$")
    red_names = sorted({t.strip() for t in tokens if red_ident.match(t.strip())})
    if not red_names:
        fail("no red_p2_* guard test names found in backticks")
    missing = [name for name in red_names if name not in test_fns]
    if missing:
        fail(f"guard test name(s) not found as fn <name>( in tests/*.rs: {missing}")

    # Unit whitelist entries must be marked [unit] and exist in their module.
    unit_used = []
    for unit_name, module in UNIT_ALLOWLIST.items():
        if unit_name not in tokens:
            fail(f"expected [unit] test {unit_name!r} is not cited in the catalog")
        if f"`{unit_name}` [unit]" not in text:
            fail(f"[unit] test {unit_name!r} is not marked `{unit_name}` [unit]")
        src_fns = function_names(SRC_DIR / f"{module}.rs")
        if unit_name not in src_fns:
            fail(f"[unit] test {unit_name!r} not found as fn in src/{module}.rs")
        unit_used.append(unit_name)

    # Per-module sections and their tables.
    lines = text.splitlines()
    heading_idx = {}
    for i, line in enumerate(lines):
        if line.startswith("### "):
            for module in MODULES:
                if re.search(rf"(?<![A-Za-z0-9_]){module}(?![A-Za-z0-9_])", line):
                    if module in heading_idx:
                        fail(f"module {module!r} has more than one ### section heading")
                    heading_idx[module] = i
    missing_headings = [m for m in MODULES if m not in heading_idx]
    if missing_headings:
        fail(f"no dedicated ### section with table for module(s): {missing_headings}")

    total_rows = 0
    seen_ids = set()
    row_guard_re = re.compile(
        r"`(" + "|".join(["red_p2_[A-Za-z0-9_]+"] + [re.escape(u) for u in UNIT_ALLOWLIST]) + r")`"
    )
    per_module_rows = {}
    per_module_distinct = {}
    for module in MODULES:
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
        rows = [ln for ln in section_lines if ln.startswith("| P2-SEC-")]
        if len(rows) < MIN_ROWS_PER_MODULE:
            fail(f"module {module!r} has {len(rows)} scenario rows, need >= {MIN_ROWS_PER_MODULE}")
        sec_red = {
            t.strip()
            for t in re.findall(r"`([^`\n]+)`", section_text)
            if red_ident.match(t.strip())
        }
        if len(sec_red) < MIN_DISTINCT_RED_PER_MODULE:
            fail(
                f"module {module!r} cites only {len(sec_red)} distinct red_p2_* guards, "
                f"need >= {MIN_DISTINCT_RED_PER_MODULE}"
            )
        for row in rows:
            id_match = re.match(r"^\|\s*(P2-SEC-\d{2}-\d{2})\s*\|", row)
            if not id_match:
                fail(f"malformed scenario row id in {module!r}: {row[:80]!r}")
            sid = id_match.group(1)
            if sid in seen_ids:
                fail(f"duplicate scenario id {sid!r}")
            seen_ids.add(sid)
            if not row_guard_re.search(row):
                fail(f"scenario row {sid} in {module!r} cites no guard test")
            expected_prefix = f"P2-SEC-{module_to_num(module)}-"
            if not sid.startswith(expected_prefix):
                fail(f"scenario id {sid} in {module!r} should start with {expected_prefix!r}")
        per_module_rows[module] = len(rows)
        per_module_distinct[module] = len(sec_red)
        total_rows += len(rows)

    all_rows = [ln for ln in lines if ln.startswith("| P2-SEC-")]
    if len(all_rows) != total_rows:
        fail(f"{len(all_rows) - total_rows} P2-SEC row(s) sit outside the 5 module sections")
    if total_rows < MIN_TOTAL_ROWS:
        fail(f"only {total_rows} scenario rows in total, need >= {MIN_TOTAL_ROWS}")
    if len(red_names) < MIN_DISTINCT_RED:
        fail(f"only {len(red_names)} distinct red_p2_* guards, need >= {MIN_DISTINCT_RED}")

    distinct_guards = len(red_names) + len(unit_used)
    print(f"v1.0 document_id={m.group(1)} present (read-only check; not modified by this script)")
    print(
        f"OK: SEC negative catalog v1.1 covers 5 P2 fixtures, {total_rows} scenarios, "
        f"{distinct_guards} distinct guard tests, all resolved"
    )


def module_to_num(module):
    return {
        "clock_lease": "03",
        "effect_journal": "04",
        "negotiation": "05",
        "fair_queue": "06",
        "audit_trail": "08",
    }[module]


if __name__ == "__main__":
    main()
