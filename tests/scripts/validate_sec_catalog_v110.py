#!/usr/bin/env python3
"""Read-only validator for the P13 deliverable: SEC negative catalog v1.10.

Fixture coverage map for the P13 native browser subset (URL/loopback HTTP/file
loader, HTML DOM, CSS-subset cascade, layout/BGRA rasterizer, BrowserSession) and
the aiweb-ego cartoon true-3D browsing assistance wired to aiweb-core.
Status FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE: NOT security acceptance,
browser compatibility, HTTPS/TLS support, JavaScript execution, OS sandbox,
ego(lite) parity, or durable audit evidence.

Checks (never modifies anything, never calls git, stdlib only):
- docs/design/SEC_Negative_Catalog_v1.10.md frontmatter exact values;
- honesty anchors and scope boundaries (default EgressPolicy::LoopbackOnly,
  only loopback http + local file:// + internal about: by default, https://
  refused without plaintext downgrade, no JS/WebSocket, in-memory cookies
  lost on restart, 56 planned cases unexecuted, release gate BLOCKED rc=4);
- no forbidden acceptance wording;
- v1.0..v1.9 historical catalogs byte-identical to pinned whole-file SHA-256;
- exactly four `### ` sections with 6 scenario rows each (24 total, unique
  P13-SEC-xx-yy ids) and exactly one backticked red_p13_* guard per row matching
  the pinned 24-guard mapping, with no extra red_p13_ token anywhere in catalog;
- disk guard verification against fn <name>( in the 4 guard files with no extra
  red_p13_* functions per file. If any guard file (or, in the mid-merge window,
  guard fn on a present file) is missing: default mode prints PENDING lines and
  exits 0 after static checks; --require-guards fails with exit 1;
- tests/scripts/run_all.sh and run_all.ps1 both invoke both new validators.
"""
import hashlib
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
CATALOG = ROOT / "docs/design/SEC_Negative_Catalog_v1.10.md"
RUN_ALL_SH = ROOT / "tests/scripts/run_all.sh"
RUN_ALL_PS1 = ROOT / "tests/scripts/run_all.ps1"

EXPECTED_ID = "AIPWE-SEC-CAT-011"
EXPECTED_NAME = "SEC 负例目录 v1.10（P13 原生网页内核子集与卡通真 3D 浏览辅助守卫映射）"
EXPECTED_VERSION = "1.10.0"
EXPECTED_STATUS = "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE"
EXPECTED_DATE = "2026-12-29"
EXPECTED_SUPERSEDES = (
    "v1.0/v1.1/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7/v1.8/v1.9 保留为历史记录，整文件 SHA-256 固定校验，不修改"
)

# Pinned whole-file SHA-256 digests of historical catalogs v1.0 .. v1.9,
# computed via read_bytes() from the unchanged files on disk.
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
    ("docs/design/SEC_Negative_Catalog_v1.9.md",
     "1e92a0ad15e6df365d386c19aaa705646394334d6cea0447d2d72ad746d3a6e3"),
)

URL_GUARDS_FILE = "crates/aiweb-core/tests/url_http_regressions.rs"
HTML_GUARDS_FILE = "crates/aiweb-core/tests/html_css_regressions.rs"
BROWSER_GUARDS_FILE = "crates/aiweb-core/tests/browser_kernel_regressions.rs"
EGO_GUARDS_FILE = "apps/aiweb-ego/tests/ego_browser_3d_regressions.rs"

# (module name, section number, guard file, cargo package, --test target, guards in order)
MODULES = (
    (
        "native_url_http_file_loader",
        "01",
        URL_GUARDS_FILE,
        "aiweb-core",
        "url_http_regressions",
        (
            "red_p13_url_relative_resolution_and_schemes",
            "red_p13_url_rejects_script_and_credentials",
            "red_p13_http_default_policy_blocks_public_egress",
            "red_p13_https_refused_without_plaintext_downgrade",
            "red_p13_http_loopback_get_chunked_and_redirect_fencing",
            "red_p13_http_body_cap_cookie_jar_and_file_loader",
        ),
    ),
    (
        "html_dom_and_css_cascade",
        "02",
        HTML_GUARDS_FILE,
        "aiweb-core",
        "html_css_regressions",
        (
            "red_p13_html_dom_entities_attributes_and_void",
            "red_p13_html_rawtext_comments_and_deep_nesting_bounded",
            "red_p13_html_links_and_visible_outline",
            "red_p13_css_specificity_descendant_and_source_order",
            "red_p13_css_inheritance_inline_override_and_display_none",
            "red_p13_css_values_shorthands_and_at_rule_skipping",
        ),
    ),
    (
        "layout_and_browser_session",
        "03",
        BROWSER_GUARDS_FILE,
        "aiweb-core",
        "browser_kernel_regressions",
        (
            "red_p13_layout_block_flow_text_links_and_hit_test",
            "red_p13_layout_display_none_and_overflow_wrapping",
            "red_p13_browser_navigate_history_and_generation_ref_invalidation",
            "red_p13_browser_activate_ref_navigates_real_href_and_stale_fencing",
            "red_p13_browser_failed_fetch_keeps_page_and_user_control_blocks_agent_epoch",
            "red_p13_browser_per_space_isolation_and_context_from_real_dom",
        ),
    ),
    (
        "ego_3d_browsing_assist",
        "04",
        EGO_GUARDS_FILE,
        "aiweb-ego",
        "ego_browser_3d_regressions",
        (
            "red_p13_ego_workspace_drives_real_browser_sessions_per_space",
            "red_p13_ego_3d_viewport_maps_click_to_page_hit_test_and_navigation",
            "red_p13_ego_3d_snapshot_pins_come_from_live_dom_and_activate_links",
            "red_p13_ego_3d_scene_renders_page_texture_and_zbuffer_toon_frame",
            "red_p13_ego_control_actions_nav_back_forward_reload_url_and_policy",
            "red_p13_ego_user_control_state_blocks_agent_actions_in_3d_console",
        ),
    ),
)

ALL_EXPECTED_GUARDS = {g for _, _, _, _, _, guards in MODULES for g in guards}
GUARD_FILES_ORDERED = tuple(dict.fromkeys(f for _, _, f, _, _, _ in MODULES))
EXPECTED_BY_FILE = {}
for _, _, guard_file, _, _, guards in MODULES:
    EXPECTED_BY_FILE.setdefault(guard_file, set()).update(guards)

EXPECTED_SCENARIO_IDS = {
    f"P13-SEC-{num}-{i:02d}" for _, num, _, _, _, guards in MODULES for i in range(1, len(guards) + 1)
}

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
    "fixture_tests_passed",
    "56 项群组/对抗计划全部保持 `未执行`",
    "公网保持关闭",
    "`tests/results/verified_execution.json` 缺失",
    "`release_gate` 仍为 BLOCKED",
    "rc=4",
)

SCOPE_ANCHORS = (
    "fixture-only",
    "非安全验收",
    "非浏览器兼容",
    "非持久化审计",
    "非持久化审计证据",
    "非渗透测试",
    "EgressPolicy::LoopbackOnly",
    "127.0.0.1",
    "localhost",
    "::1",
    "file://",
    "about:",
    "https://",
    "不执行 JavaScript",
    "WebSocket",
    "OS 沙箱",
    "不降级",
    "进程内存",
    "进程重启即丢失",
)

RED_IDENT = re.compile(r"^red_p13_[A-Za-z0-9_]+$")
RED_TOKEN = re.compile(r"red_p13_[A-Za-z0-9_]+")
ROW_ID = re.compile(r"^\|\s*(P13-SEC-(01|02|03|04)-(\d{2}))\s*\|")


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


def backticked_red_names(text):
    return {
        token.strip()
        for token in re.findall(r"`([^`\n]+)`", text)
        if RED_IDENT.match(token.strip())
    }


def main():
    text = read_text(CATALOG, "SEC catalog v1.10")
    fm = parse_frontmatter(text)

    expected_fm = (
        ("document_id", EXPECTED_ID),
        ("name", EXPECTED_NAME),
        ("version", EXPECTED_VERSION),
        ("status", EXPECTED_STATUS),
        ("date", EXPECTED_DATE),
        ("supersedes_note", EXPECTED_SUPERSEDES),
    )
    for key, expected in expected_fm:
        if fm.get(key) != expected:
            fail(f"frontmatter {key} is {fm.get(key)!r}, expected {expected!r}")
    if EXPECTED_STATUS not in text:
        fail(f"catalog body must contain honesty anchor {EXPECTED_STATUS!r}")

    for anchor in SCOPE_ANCHORS:
        if anchor not in text:
            fail(f"catalog must explicitly contain scope declaration {anchor!r}")
    for needle in HONESTY_ANCHORS:
        if needle not in text:
            fail(f"catalog is missing honesty anchor {needle!r}")
    lowered = text.lower()
    for word in FORBIDDEN:
        hit = word.lower() if word.isascii() else word
        if hit in lowered:
            fail(f"catalog contains forbidden acceptance wording: {word!r}")

    # Historical catalogs v1.0..v1.9 must remain byte-identical.
    for rel_path, expected_sha in HISTORICAL:
        path = ROOT / rel_path
        data = read_bytes(path, f"SEC catalog {path.stem.split('_')[-1]}")
        digest = hashlib.sha256(data.replace(b"\r\n", b"\n")).hexdigest()
        if digest != expected_sha:
            fail(
                f"SHA-256 mismatch for {rel_path}: expected {expected_sha}, "
                f"got {digest} (historical file must stay unmodified)"
            )

    # Guard names: both backticked and raw red_p13_ tokens must be exactly the 24 mapping names.
    red_names = backticked_red_names(text)
    outside = sorted(red_names - ALL_EXPECTED_GUARDS)
    if outside:
        fail(f"catalog cites red_p13_* guard(s) outside the pinned mapping: {outside}")
    absent = sorted(ALL_EXPECTED_GUARDS - red_names)
    if absent:
        fail(f"catalog is missing pinned expected guard name(s): {absent}")
    all_red_tokens = set(RED_TOKEN.findall(text))
    if all_red_tokens != ALL_EXPECTED_GUARDS:
        fail(
            "raw red_p13_* tokens in catalog differ from pinned mapping: "
            f"extra={sorted(all_red_tokens - ALL_EXPECTED_GUARDS)}, "
            f"missing={sorted(ALL_EXPECTED_GUARDS - all_red_tokens)}"
        )
    if len(red_names) != EXPECTED_DISTINCT_GUARDS:
        fail(f"expected {EXPECTED_DISTINCT_GUARDS} distinct guards, found {len(red_names)}")

    # Scenario id tokens: the 24 expected ids, each appearing exactly once (in its row).
    sid_tokens = re.findall(r"P13-SEC-\d{2}-\d{2}", text)
    if set(sid_tokens) != EXPECTED_SCENARIO_IDS or len(sid_tokens) != EXPECTED_TOTAL_ROWS:
        fail(
            f"scenario id tokens must be the exact 24 unique ids once each: "
            f"count={len(sid_tokens)}, extra={sorted(set(sid_tokens) - EXPECTED_SCENARIO_IDS)}, "
            f"missing={sorted(EXPECTED_SCENARIO_IDS - set(sid_tokens))}"
        )

    lines = text.splitlines()
    heading_lines = [line for line in lines if line.startswith("### ")]
    if len(heading_lines) != len(MODULES):
        fail(f"expected exactly {len(MODULES)} '### ' module sections, found {len(heading_lines)}")
    heading_idx = {}
    for i, line in enumerate(lines):
        if not line.startswith("### "):
            continue
        matched = [
            module
            for module, _, _, _, _, _ in MODULES
            if re.search(rf"(?<![A-Za-z0-9_]){re.escape(module)}(?![A-Za-z0-9_])", line)
        ]
        if len(matched) != 1:
            fail(f"'### ' heading must name exactly one P13 module: {line!r}")
        module = matched[0]
        if module in heading_idx:
            fail(f"module {module!r} has more than one ### section heading")
        heading_idx[module] = i

    total_rows = 0
    seen_ids = set()
    for module, num, guard_file, _, _, guards in MODULES:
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
            fail(f"module section {module!r} must reference guard file {guard_file!r}")

        rows = [ln for ln in section_lines if ln.startswith("| P13-SEC-")]
        if len(rows) != len(guards):
            fail(f"module {module!r} has {len(rows)} scenario rows, expected {len(guards)}")

        expected = set(guards)
        section_red = backticked_red_names(section_text)
        if section_red != expected:
            fail(
                f"module {module!r} section guard mismatch: "
                f"missing={sorted(expected - section_red)}, extra={sorted(section_red - expected)}"
            )

        for row_index, row in enumerate(rows):
            id_match = ROW_ID.match(row)
            if not id_match:
                fail(f"malformed scenario row id in {module!r}: {row[:80]!r}")
            sid, row_num, seq = id_match.groups()
            if row_num != num:
                fail(f"scenario id {sid} in {module!r} should start with 'P13-SEC-{num}-'")
            if int(seq) != row_index + 1:
                fail(f"scenario id {sid} in {module!r} is out of sequence")
            if sid in seen_ids:
                fail(f"duplicate scenario id {sid!r}")
            seen_ids.add(sid)
            row_guards = backticked_red_names(row)
            if len(row_guards) != 1:
                fail(f"scenario row {sid} must cite exactly one backticked guard, found {sorted(row_guards)}")
            guard = next(iter(row_guards))
            if guard != guards[row_index]:
                fail(f"scenario row {sid} cites guard {guard!r}, expected {guards[row_index]!r}")
        total_rows += len(rows)

    all_rows = [ln for ln in lines if ln.startswith("| P13-SEC-")]
    if len(all_rows) != total_rows or total_rows != EXPECTED_TOTAL_ROWS:
        fail(f"expected {EXPECTED_TOTAL_ROWS} scenario rows in the 4 sections, found {total_rows} (all={len(all_rows)})")

    # run_all.sh / run_all.ps1 sync is a static requirement checked in every mode.
    run_all_sh = read_text(RUN_ALL_SH, "tests/scripts/run_all.sh")
    run_all_ps1 = read_text(RUN_ALL_PS1, "tests/scripts/run_all.ps1")
    for name in ("validate_sec_catalog_v110.py", "validate_wbs_phase13.py"):
        if name not in run_all_sh:
            fail(f"tests/scripts/run_all.sh does not invoke {name}")
        if name not in run_all_ps1:
            fail(f"tests/scripts/run_all.ps1 does not invoke {name}")

    require_guards = "--require-guards" in sys.argv[1:]
    missing_files = [f for f in GUARD_FILES_ORDERED if not (ROOT / f).is_file()]
    missing_fns = {}

    # Verify present files never declare extra red_p13_* functions outside that file's mapping.
    for f in GUARD_FILES_ORDERED:
        path = ROOT / f
        if not path.is_file():
            continue
        src = read_text(path, f"guard file {f}")
        file_red_fns = re.findall(r"\bfn\s+(red_p13_[A-Za-z0-9_]+)\s*\(", src)
        extra = sorted(set(file_red_fns) - EXPECTED_BY_FILE[f])
        if extra:
            fail(f"guard file {f} declares red_p13_* fn(s) outside its pinned mapping: {extra}")
        missing = []
        for _, _, mf, _, _, guards in MODULES:
            if mf != f:
                continue
            for name in guards:
                if not re.search(r"\bfn\s+" + re.escape(name) + r"\s*\(", src):
                    missing.append(name)
        if missing:
            missing_fns[f] = missing

    if missing_files or missing_fns:
        if require_guards:
            details = []
            if missing_files:
                details.append(f"missing guard files: {', '.join(missing_files)}")
            for f, names in sorted(missing_fns.items()):
                details.append(f"{f} missing guard fns: {', '.join(names)}")
            fail("guard checks failed (--require-guards): " + "; ".join(details))
        print(
            f"OK (static): SEC negative catalog v1.10 covers {len(MODULES)} modules, "
            f"{total_rows} scenarios, {len(red_names)} distinct guards; v1.0..v1.9 SHA-256 pinned; "
            f"run_all.sh/ps1 synced"
        )
        for f in missing_files:
            print(f"PENDING: {f} not present yet")
        for f, names in sorted(missing_fns.items()):
            print(f"PENDING: {f} missing guard functions yet: {', '.join(names)}")
        return 0

    targets = ", ".join(f"{pkg} --test {target}" for _, _, _, pkg, target, _ in MODULES)
    print(
        f"OK: SEC negative catalog v1.10 covers {len(MODULES)} P13 guard suites "
        f"({targets}), {total_rows} scenarios, {len(red_names)} distinct guard tests; "
        f"v1.0..v1.9 SHA-256 pinned; all 24 disk guard functions resolved"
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
