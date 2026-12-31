#!/usr/bin/env python3
"""Read-only validator for the P11-03 deliverable: SEC negative catalog v1.9.

Fixture coverage map for the Ego-alignment semantic fixtures and cartoon true-3D
views (apps/aiweb-ego and apps/aiweb-console), NOT security acceptance, browser
compatibility, ego(lite) parity, durable audit evidence or penetration testing.
Checks (never modifies anything, never calls git, stdlib only):
- docs/design/SEC_Negative_Catalog_v1.9.md exists and its YAML frontmatter
  carries document_id AIPWE-SEC-CAT-010, the pinned name, version 1.9.0, status
  FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE, date 2026-12-29 and the pinned
  supersedes_note;
- the catalog declares fixture-only / 非安全验收 semantics, keeps the honesty
  anchors (56 项群组/对抗计划全部保持 `未执行`, 公网保持关闭,
  `tests/results/verified_execution.json` 缺失, `release_gate` 仍为 BLOCKED),
  states it neither loads real pages, sends network requests nor writes to disk,
  and contains no forbidden acceptance wording;
- docs/design/SEC_Negative_Catalog_v1.0.md .. v1.8.md are present and
  byte-identical to their pinned whole-file SHA-256 digests;
- exactly three `### ` sections exist: ego_fixture_contract (01),
  ego_semantics_and_true_3d (02), console_webgl_cartoon_view (03); each states
  fixture-only, references its guard file, and has exactly 8 scenario rows with
  unique `P11-SEC-<section-number>-xx` ids and exactly one backticked `red_p11_*`
  guard per row matching the pinned mapping;
- total scenario rows are exactly 24, no P11-SEC row sits outside the three
  sections, every backticked `red_p11_*` name belongs to the pinned 24 guards;
- P11-SEC-03-07 states the accurate DOM-writing boundary (dynamic text only via
  textContent; no DOM nodes built from untrusted content; innerHTML/eval/
  document.write forbidden), matching the static createElement/appendChild nodes
  already used by the console fixture;
- once both guard files exist (apps/aiweb-ego/tests/ego_contract_regressions.rs
  and apps/aiweb-console/src/ui.rs), every pinned guard must exist as
  `fn <name>(` in its own guard file, with no extra red_p11_* name outside the
  mapping. Before P11-01/P11-02 land the disk check reports PENDING (rc=0)
  unless --require-guards is passed;
- tests/scripts/run_all.sh invokes validate_sec_catalog_v19.py.
"""
import hashlib
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
CATALOG = ROOT / "docs/design/SEC_Negative_Catalog_v1.9.md"
RUN_ALL = ROOT / "tests/scripts/run_all.sh"

EXPECTED_ID = "AIPWE-SEC-CAT-010"
EXPECTED_NAME = "SEC 负例目录 v1.9（P11 Ego 对标语义与美式卡通真 3D 夹具守卫映射）"
EXPECTED_VERSION = "1.9.0"
EXPECTED_STATUS = "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE"
EXPECTED_DATE = "2026-12-29"
EXPECTED_SUPERSEDES = (
    "v1.0/v1.1/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7/v1.8 保留为历史记录，整文件 SHA-256 固定校验，不修改"
)

# Pinned whole-file SHA-256 digests of historical catalogs v1.0 .. v1.8,
# computed from the unchanged files on disk.
HISTORICAL = (
    ("docs/design/SEC_Negative_Catalog_v1.0.md",
     "0f5b01a5ee62672416263f60e9a852df3f031115cad0d2de38baf1747e747a1a"),
    ("docs/design/SEC_Negative_Catalog_v1.1.md",
     "32b87475acc6b2ee115717a4a333eb762c29df2ff4500d72f7c8eed0d20601bb"),
    ("docs/design/SEC_Negative_Catalog_v1.2.md",
     "a9d638fe8716de609f440357f6f9ad329d8114465682d2b3a317a1bb9ea78c3e"),
    ("docs/design/SEC_Negative_Catalog_v1.3.md",
     "6cb967f932b7a17194a6c4150992c2823534137908503381fb9d6b1cf5c29942"),
    ("docs/design/SEC_Negative_Catalog_v1.4.md",
     "b682dfd5fb63a330940a72f41d458afdac82e779add672e75c6874fe58e80996"),
    ("docs/design/SEC_Negative_Catalog_v1.5.md",
     "7ff0cd92ff256c12f11f8dcf92f7f82e6f42852c664a60be38c829a0abc9ee8d"),
    ("docs/design/SEC_Negative_Catalog_v1.6.md",
     "80679a2aa4288ba5f23d5d12273f3efb171c385e0c92052fe54f035830e5e7e4"),
    ("docs/design/SEC_Negative_Catalog_v1.7.md",
     "2c07f85da40eaacd95c15c2b3a963628242d3383f29c586b932e0585284b5bd7"),
    ("docs/design/SEC_Negative_Catalog_v1.8.md",
     "f80341e2fbdef7f2b9e52c882b732db8257b1823f2cd64cb5cf04c395d00bd73"),
)

EGO_GUARDS_FILE = "apps/aiweb-ego/tests/ego_contract_regressions.rs"
CONSOLE_GUARDS_FILE = "apps/aiweb-console/src/ui.rs"

# (module name, scenario-id numeric prefix, guard file relative to root, guards)
MODULES = (
    (
        "ego_fixture_contract",
        "01",
        EGO_GUARDS_FILE,
        (
            "red_p11_01_headless_mode_refused",
            "red_p11_01_unknown_space_rejected",
            "red_p11_01_no_aiweb_core_dependency",
            "red_p11_01_no_network_listener_or_egress",
            "red_p11_01_banner_declares_non_kernel_fixture",
            "red_p11_01_bounded_output_no_audit_file",
            "red_p11_01_space_isolation_fixture_only",
            "red_p11_01_snapshot_refs_stale_on_generation",
        ),
    ),
    (
        "ego_semantics_and_true_3d",
        "02",
        EGO_GUARDS_FILE,
        (
            "red_p11_01_handoff_epoch_fencing",
            "red_p11_01_user_origin_page_protected",
            "red_p11_01_context_budget_fails_closed",
            "red_p11_01_experience_only_successful_runs",
            "red_p11_01_true_3d_uses_z_buffer_and_perspective",
            "red_p11_01_cartoon_toon_shading_and_outline",
            "red_p11_01_render_frame_deterministic",
            "red_p11_01_non_windows_fails_closed",
        ),
    ),
    (
        "console_webgl_cartoon_view",
        "03",
        CONSOLE_GUARDS_FILE,
        (
            "red_p11_02_webgl_toon_shader_present",
            "red_p11_02_webgl_depth_test_and_outline_pass",
            "red_p11_02_no_external_url_or_innerhtml",
            "red_p11_02_cartoon_palette_and_ink_outlines",
            "red_p11_02_canvas_3d_scene_bound_to_api",
            "red_p11_02_ego_space_snapshot_handoff_panels",
            "red_p11_02_textcontent_only_rendering",
            "red_p11_02_fixture_boundary_declared",
        ),
    ),
)

ALL_EXPECTED_GUARDS = {g for _, _, _, guards in MODULES for g in guards}
GUARD_FILES = {f for _, _, f, _ in MODULES}

EXPECTED_TOTAL_ROWS = 24
EXPECTED_DISTINCT_GUARDS = 24

FORBIDDEN = (
    "security_approved",
    "production_ready",
    "chromium_compatible",
    "ego_compatible",
    "functional_parity_verified",
    "已通过安全验收",
)

HONESTY_ANCHORS = (
    "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE",
    "56 项群组/对抗计划全部保持 `未执行`",
    "公网保持关闭",
    "`tests/results/verified_execution.json` 缺失",
    "`release_gate` 仍为 BLOCKED",
)

SCOPE_ANCHORS = (
    "fixture-only",
    "非安全验收",
    "非浏览器兼容",
    "非持久化审计证据",
    "非渗透测试",
    "不加载真实网页",
    "不发网络请求",
    "不落盘",
    "进程内存",
    "进程重启即丢失",
    "apps/aiweb-ego/tests/...",
)

RED_IDENT = re.compile(r"^red_p11_(01|02)_[A-Za-z0-9_]+$")
ROW_ID = re.compile(r"^\|\s*(P11-SEC-(01|02|03)-(\d{2}))\s*\|")


def fail(message):
    print(f"FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def rel(path):
    try:
        return path.relative_to(ROOT).as_posix()
    except ValueError:
        return path.as_posix()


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
    text = read_text(CATALOG, "SEC catalog v1.9")
    fm = parse_frontmatter(text)

    if fm.get("document_id") != EXPECTED_ID:
        fail(
            f"frontmatter document_id is {fm.get('document_id')!r}, "
            f"expected {EXPECTED_ID!r}"
        )
    if fm.get("name") != EXPECTED_NAME:
        fail(
            f"frontmatter name is {fm.get('name')!r}, "
            f"expected {EXPECTED_NAME!r}"
        )
    if fm.get("version") != EXPECTED_VERSION:
        fail(
            f"frontmatter version is {fm.get('version')!r}, "
            f"expected {EXPECTED_VERSION!r}"
        )
    if fm.get("status") != EXPECTED_STATUS:
        fail(
            f"frontmatter status is {fm.get('status')!r}, "
            f"expected {EXPECTED_STATUS!r}"
        )
    if fm.get("date") != EXPECTED_DATE:
        fail(
            f"frontmatter date is {fm.get('date')!r}, "
            f"expected {EXPECTED_DATE!r}"
        )
    if fm.get("supersedes_note") != EXPECTED_SUPERSEDES:
        fail(
            f"frontmatter supersedes_note is {fm.get('supersedes_note')!r}, "
            f"expected {EXPECTED_SUPERSEDES!r}"
        )
    if EXPECTED_STATUS not in text:
        fail(f"catalog body must contain honesty anchor {EXPECTED_STATUS!r}")

    # Honest-scope declarations and forbidden completion wording.
    for anchor in SCOPE_ANCHORS:
        if anchor not in text:
            fail(f"catalog must explicitly contain scope declaration {anchor!r}")
    lowered = text.lower()
    for word in FORBIDDEN:
        hit = word.lower() if word.isascii() else word
        if hit in lowered:
            fail(f"catalog contains forbidden acceptance wording: {word!r}")
    for needle in HONESTY_ANCHORS:
        if needle not in text:
            fail(f"catalog is missing honesty anchor {needle!r}")

    # Historical catalogs must remain byte-identical to their pinned digests.
    for rel_path, expected_sha in HISTORICAL:
        path = ROOT / rel_path
        data = read_bytes(path, f"SEC catalog {path.stem[-4:]}")
        digest = sha256_hex(data)
        if digest != expected_sha:
            fail(
                f"SHA-256 mismatch for {rel_path}: expected {expected_sha}, "
                f"got {digest} (historical file must stay unmodified)"
            )

    # Published guard mapping in the catalog must be internally consistent.
    red_names = sorted(backticked_red_names(text))
    if not red_names:
        fail("no red_p11_* guard test names found in backticks")
    outside = sorted(set(red_names) - ALL_EXPECTED_GUARDS)
    if outside:
        fail(f"catalog cites red_p11_* guard(s) outside the pinned mapping: {outside}")
    absent = sorted(ALL_EXPECTED_GUARDS - set(red_names))
    if absent:
        fail(f"catalog is missing pinned expected guard name(s): {absent}")
    if len(red_names) != EXPECTED_DISTINCT_GUARDS:
        fail(
            f"expected exactly {EXPECTED_DISTINCT_GUARDS} distinct red_p11_* "
            f"guard names, found {len(red_names)}"
        )

    # Section boundaries: exactly three `### ` module headings, each ending at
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
        matched = [
            module
            for module, _, _, _ in MODULES
            if re.search(
                rf"(?<![A-Za-z0-9_]){re.escape(module)}(?![A-Za-z0-9_])", line
            )
        ]
        if len(matched) != 1:
            fail(f"'### ' heading must name exactly one P11 module: {line!r}")
        module = matched[0]
        if module in heading_idx:
            fail(f"module {module!r} has more than one ### section heading")
        heading_idx[module] = i
    missing_headings = [m for m, _, _, _ in MODULES if m not in heading_idx]
    if missing_headings:
        fail(f"no dedicated ### section with table for module(s): {missing_headings}")

    total_rows = 0
    seen_ids = set()
    for module, num, guard_file, guards in MODULES:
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
        if guard_file not in section_text:
            fail(
                f"module section {module!r} must reference guard file "
                f"{guard_file!r}"
            )

        rows = [ln for ln in section_lines if ln.startswith("| P11-SEC-")]
        if len(rows) != len(guards):
            fail(
                f"module {module!r} has {len(rows)} scenario rows, "
                f"expected exactly {len(guards)}"
            )

        expected = set(guards)
        section_red = backticked_red_names(section_text)
        unexpected = sorted(section_red - expected)
        if unexpected:
            fail(f"module {module!r} cites guard(s) outside its mapping: {unexpected}")
        not_cited = sorted(expected - section_red)
        if not_cited:
            fail(f"module {module!r} section is missing expected guard(s): {not_cited}")

        row_guard_union = set()
        for row_index, row in enumerate(rows):
            id_match = ROW_ID.match(row)
            if not id_match:
                fail(f"malformed scenario row id in {module!r}: {row[:80]!r}")
            sid, row_num, seq = id_match.groups()
            if row_num != num:
                fail(f"scenario id {sid} in {module!r} should start with 'P11-SEC-{num}-'")
            if int(seq) != row_index + 1:
                fail(f"scenario id {sid} in {module!r} is out of sequence")
            if sid in seen_ids:
                fail(f"duplicate scenario id {sid!r}")
            seen_ids.add(sid)
            row_guards = backticked_red_names(row)
            if len(row_guards) != 1:
                fail(
                    f"scenario row {sid} in {module!r} must cite exactly one "
                    f"backticked red_p11_* guard, found {sorted(row_guards)}"
                )
            guard = next(iter(row_guards))
            if guard != guards[row_index]:
                fail(
                    f"scenario row {sid} cites guard {guard!r}, expected "
                    f"{guards[row_index]!r}"
                )
            row_guard_union.add(guard)
        if row_guard_union != expected:
            fail(
                f"module {module!r} row guards do not match its mapping: "
                f"missing={sorted(expected - row_guard_union)}, "
                f"extra={sorted(row_guard_union - expected)}"
            )
        total_rows += len(rows)

    all_rows = [ln for ln in lines if ln.startswith("| P11-SEC-")]
    if len(all_rows) != total_rows:
        fail(f"{len(all_rows) - total_rows} P11-SEC row(s) sit outside the 3 module sections")
    if total_rows != EXPECTED_TOTAL_ROWS:
        fail(
            f"expected exactly {EXPECTED_TOTAL_ROWS} scenario rows in total, "
            f"found {total_rows}"
        )

    # P11-SEC-03-07 must not overstate the DOM boundary: static nodes are built
    # with createElement/appendChild, while dynamic text goes through textContent.
    textcontent_anchor = (
        "动态文本写入仅经 `textContent`；不构造带不可信内容的 DOM 节点，"
        "禁止 `innerHTML`/`eval`/`document.write`"
    )
    row_0307 = [ln for ln in lines if ln.startswith("| P11-SEC-03-07 |")]
    if len(row_0307) != 1 or textcontent_anchor not in row_0307[0]:
        fail(
            "P11-SEC-03-07 must state dynamic text only via `textContent`, no "
            "DOM nodes built from untrusted content, and forbid "
            "`innerHTML`/`eval`/`document.write`"
        )

    # Disk guard verification: strict once the parallel P11-01/P11-02 guard
    # functions land; before that, report PENDING rather than claiming a false
    # pass. --require-guards forces a hard failure in the pre-merge window.
    missing_files = sorted(
        f for f in GUARD_FILES if not (ROOT / f).is_file()
    )
    guard_status = "all 24 disk guard functions resolved"
    if missing_files:
        if "--require-guards" in sys.argv[1:]:
            fail(f"guard file(s) missing (--require-guards): {', '.join(missing_files)}")
        guard_status = f"PENDING: guard file(s) not yet merged: {', '.join(missing_files)}"
    else:
        all_fns = set()
        for module, _, guard_file, guards in MODULES:
            fns = function_names(ROOT / guard_file)
            all_fns |= fns
            missing = [g for g in guards if g not in fns]
            if missing:
                fail(
                    f"guard file {guard_file} lacks fn <name>( for: {missing}"
                )
        missing_disk = [name for name in red_names if name not in all_fns]
        if missing_disk:
            fail(
                "guard test name(s) not found as fn <name>( in "
                f"{EGO_GUARDS_FILE} / {CONSOLE_GUARDS_FILE}: {missing_disk}"
            )
        disk_red = {name for name in all_fns if RED_IDENT.match(name)}
        extra_disk = sorted(disk_red - ALL_EXPECTED_GUARDS)
        if extra_disk:
            fail(f"guard file(s) declare red_p11_* outside the pinned mapping: {extra_disk}")

    run_all = read_text(RUN_ALL, "tests/scripts/run_all.sh")
    if "python3 tests/scripts/validate_sec_catalog_v19.py" not in run_all:
        fail("tests/scripts/run_all.sh does not invoke validate_sec_catalog_v19.py")

    print(
        f"OK: SEC negative catalog v1.9 covers {len(MODULES)} P11 guard suites, "
        f"{total_rows} scenarios, {len(red_names)} distinct guard tests; "
        f"v1.0..v1.8 SHA-256 pinned; {guard_status}"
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
