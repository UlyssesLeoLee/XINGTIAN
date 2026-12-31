#!/usr/bin/env python3
"""Read-only validator for the P3-08 deliverable: SEC negative catalog v1.2.

Checks (never modifies anything, never calls git, stdlib only):
- docs/design/SEC_Negative_Catalog_v1.2.md exists and its YAML frontmatter
  carries document_id AIPWE-SEC-CAT-003, version 1.2.0 and status
  FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE;
- the catalog mentions all 7 P3 fixture modules (agent_card, a2a_task, handoff,
  context_budget, observation_ref, page_ownership, experience);
- each module has exactly one dedicated `### ` section whose table carries
  >= 5 `| P3-SEC-<module-number>-xx |` scenario rows, unique ids, valid id
  prefix, at least one backticked red_p3_* guard per row, and >= 4 distinct
  red_p3_* guard names inside that section;
- total scenario rows are within 35..50 and no P3-SEC row sits outside the
  module sections;
- every backticked red_p3_* name in the catalog exists as `fn <name>(` in
  crates/aiweb-core/tests/*.rs; there are >= 28 distinct guard names overall;
- the text explicitly declares fixture-only / 非安全验收 semantics, keeps the
  full honesty anchor phrases ("56 项群组/对抗计划全部保持 `未执行`", 公网保持关闭,
  "`tests/results/verified_execution.json` 缺失", "`release_gate` 仍为 BLOCKED")
  and does not contain forbidden acceptance wording (security_approved,
  production_ready, chromium_compatible, 已通过安全验收);
- docs/design/SEC_Negative_Catalog_v1.0.md (AIPWE-SEC-CAT-001) and
  docs/design/SEC_Negative_Catalog_v1.1.md (AIPWE-SEC-CAT-002) are still
  present with their original document_id AND byte-identical to their pinned
  SHA-256 digests (any byte change fails; the old files are never rewritten).
"""
import hashlib
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
CATALOG = ROOT / "docs/design/SEC_Negative_Catalog_v1.2.md"
V10 = ROOT / "docs/design/SEC_Negative_Catalog_v1.0.md"
V11 = ROOT / "docs/design/SEC_Negative_Catalog_v1.1.md"
TESTS_DIR = ROOT / "crates/aiweb-core/tests"

EXPECTED_ID = "AIPWE-SEC-CAT-003"
EXPECTED_VERSION = "1.2.0"
EXPECTED_STATUS = "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE"
V10_ID = "AIPWE-SEC-CAT-001"
V11_ID = "AIPWE-SEC-CAT-002"
# Pinned whole-file SHA-256 digests of the historical v1.0 / v1.1 catalogs.
# Both files must stay byte-identical (any content/whitespace/newline change fails).
V10_SHA256 = "0f5b01a5ee62672416263f60e9a852df3f031115cad0d2de38baf1747e747a1a"
V11_SHA256 = "32b87475acc6b2ee115717a4a333eb762c29df2ff4500d72f7c8eed0d20601bb"

# module name -> scenario id numeric prefix (P3-SEC-<num>-xx)
MODULES = (
    ("agent_card", "01"),
    ("a2a_task", "02"),
    ("handoff", "03"),
    ("context_budget", "04"),
    ("observation_ref", "05"),
    ("page_ownership", "06"),
    ("experience", "07"),
)

MIN_ROWS_PER_MODULE = 5
MIN_TOTAL_ROWS = 35
MAX_TOTAL_ROWS = 50
MIN_DISTINCT_RED_PER_MODULE = 4
MIN_DISTINCT_RED_TOTAL = 28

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

RED_IDENT = re.compile(r"^red_p3_[A-Za-z0-9_]+$")
ROW_ID = re.compile(r"^\|\s*(P3-SEC-(\d{2})-(\d{2}))\s*\|")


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


def main():
    text = read_text(CATALOG, "SEC catalog v1.2")
    fm = parse_frontmatter(text)

    if fm.get("document_id") != EXPECTED_ID:
        fail(f"frontmatter document_id is {fm.get('document_id')!r}, expected {EXPECTED_ID!r}")
    if fm.get("version") != EXPECTED_VERSION:
        fail(f"frontmatter version is {fm.get('version')!r}, expected {EXPECTED_VERSION!r}")
    if fm.get("status") != EXPECTED_STATUS:
        fail(f"frontmatter status is {fm.get('status')!r}, expected {EXPECTED_STATUS!r}")

    for module, _ in MODULES:
        if not re.search(rf"(?<![A-Za-z0-9_]){re.escape(module)}(?![A-Za-z0-9_])", text):
            fail(f"catalog never mentions P3 fixture module {module!r}")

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
    if V10_ID not in text or V11_ID not in text:
        fail("catalog must relate itself to v1.0 (AIPWE-SEC-CAT-001) and v1.1 (AIPWE-SEC-CAT-002)")

    # v1.0 / v1.1 must remain byte-identical to their pinned historical digests
    # AND still carry their original document_id (read-only checks).
    v10_bytes = read_bytes(V10, "SEC catalog v1.0")
    v10_digest = sha256_hex(v10_bytes)
    if v10_digest != V10_SHA256:
        fail(
            f"v1.0 catalog SHA-256 mismatch for {rel(V10)}: "
            f"expected {V10_SHA256}, got {v10_digest} (historical file must stay unmodified)"
        )
    v10_text = v10_bytes.decode("utf8")
    if not re.search(r"document_id[^\n]{0,60}AIPWE-SEC-CAT-001", v10_text):
        fail(f"v1.0 catalog no longer carries document_id {V10_ID!r}")
    v11_bytes = read_bytes(V11, "SEC catalog v1.1")
    v11_digest = sha256_hex(v11_bytes)
    if v11_digest != V11_SHA256:
        fail(
            f"v1.1 catalog SHA-256 mismatch for {rel(V11)}: "
            f"expected {V11_SHA256}, got {v11_digest} (historical file must stay unmodified)"
        )
    v11_text = v11_bytes.decode("utf8")
    if not re.search(r"document_id[^\n]{0,60}AIPWE-SEC-CAT-002", v11_text):
        fail(f"v1.1 catalog no longer carries document_id {V11_ID!r}")

    # Real guard functions: integration tests only.
    test_fns = set()
    test_files = sorted(TESTS_DIR.glob("*.rs"))
    if not test_files:
        fail(f"no integration test files under {rel(TESTS_DIR)}")
    for path in test_files:
        test_fns |= function_names(path)

    tokens = re.findall(r"`([^`\n]+)`", text)
    red_names = sorted({t.strip() for t in tokens if RED_IDENT.match(t.strip())})
    if not red_names:
        fail("no red_p3_* guard test names found in backticks")
    missing = [name for name in red_names if name not in test_fns]
    if missing:
        fail(f"guard test name(s) not found as fn <name>( in tests/*.rs: {missing}")
    if len(red_names) < MIN_DISTINCT_RED_TOTAL:
        fail(
            f"only {len(red_names)} distinct red_p3_* guard names, "
            f"need >= {MIN_DISTINCT_RED_TOTAL}"
        )

    # Per-module sections and their tables. Section boundaries: a module section
    # starts at the unique `### ` heading mentioning the module token and ends at
    # the next heading of level 1..3.
    lines = text.splitlines()
    heading_idx = {}
    for i, line in enumerate(lines):
        if line.startswith("### "):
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
        rows = [ln for ln in section_lines if ln.startswith("| P3-SEC-")]
        if len(rows) < MIN_ROWS_PER_MODULE:
            fail(
                f"module {module!r} has {len(rows)} scenario rows, "
                f"need >= {MIN_ROWS_PER_MODULE}"
            )
        sec_red = {
            t.strip()
            for t in re.findall(r"`([^`\n]+)`", section_text)
            if RED_IDENT.match(t.strip())
        }
        if len(sec_red) < MIN_DISTINCT_RED_PER_MODULE:
            fail(
                f"module {module!r} cites only {len(sec_red)} distinct red_p3_* guards, "
                f"need >= {MIN_DISTINCT_RED_PER_MODULE}"
            )
        for row in rows:
            id_match = ROW_ID.match(row)
            if not id_match:
                fail(f"malformed scenario row id in {module!r}: {row[:80]!r}")
            sid, row_num, _ = id_match.groups()
            if row_num != num:
                fail(f"scenario id {sid} in {module!r} should start with 'P3-SEC-{num}-'")
            if sid in seen_ids:
                fail(f"duplicate scenario id {sid!r}")
            seen_ids.add(sid)
            row_tokens = [t.strip() for t in re.findall(r"`([^`\n]+)`", row)]
            row_guards = [t for t in row_tokens if RED_IDENT.match(t)]
            if not row_guards:
                fail(f"scenario row {sid} in {module!r} cites no red_p3_* guard test")
            for guard in row_guards:
                if guard not in test_fns:
                    fail(f"scenario row {sid} cites missing guard fn {guard!r}")
        per_module_rows[module] = len(rows)
        per_module_distinct[module] = len(sec_red)
        total_rows += len(rows)

    all_rows = [ln for ln in lines if ln.startswith("| P3-SEC-")]
    if len(all_rows) != total_rows:
        fail(f"{len(all_rows) - total_rows} P3-SEC row(s) sit outside the 7 module sections")
    if total_rows < MIN_TOTAL_ROWS:
        fail(f"only {total_rows} scenario rows in total, need >= {MIN_TOTAL_ROWS}")
    if total_rows > MAX_TOTAL_ROWS:
        fail(f"{total_rows} scenario rows in total, expected <= {MAX_TOTAL_ROWS}")

    print(
        f"OK: SEC negative catalog v1.2 covers {len(MODULES)} P3 fixtures, "
        f"{total_rows} scenarios, {len(red_names)} distinct guard tests, all resolved"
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
