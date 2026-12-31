#!/usr/bin/env python3
"""Read-only validator for SEC negative catalog v1.11 (AIPWE-SEC-CAT-012).

SEC v1.11 maps 24 P14 guard tests (6 in each of 4 new regression files) for the
whole-window American-comic toon chrome and Chrome-style basic browsing
interactions. Status is FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE: NOT
security acceptance, NOT browser/Chrome compatibility, NOT functional parity
with Chrome or ego(lite), NOT OS sandbox, and NOT durable audit evidence.

Checks (never modifies anything, never calls git, stdlib only):
- exact YAML frontmatter values and honesty/scope anchors; no forbidden acceptance wording;
- whole-file SHA-256 pins for historical catalogs v1.0 .. v1.10 (11 files);
- exactly four `### ` module sections with 6 scenario rows each (24 total, ids
  P14-SEC-01-01..P14-SEC-04-06), each row citing exactly ONE backticked test fn
  matching the pinned 24-tuple GUARDS mapping, and no backticked guard-file fn
  names outside the 24 scenario rows;
- on-disk verification (strict in BOTH default mode and --require-guards mode)
  that each pinned fn is declared exactly once in its specified guard file;
- tests/results/verified_execution.json absent and 56 planned cases all unexecuted;
- tests/scripts/run_all.sh and run_all.ps1 both invoke both new validators.
"""
import hashlib
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
CATALOG = ROOT / "docs/design/SEC_Negative_Catalog_v1.11.md"
RUN_ALL_SH = ROOT / "tests/scripts/run_all.sh"
RUN_ALL_PS1 = ROOT / "tests/scripts/run_all.ps1"
VERIFIED_EXECUTION = ROOT / "tests/results/verified_execution.json"
REGISTRY = ROOT / "tests/results/test_registry.json"

EXPECTED_ID = "AIPWE-SEC-CAT-012"
EXPECTED_NAME = "SEC 负例目录 v1.11（P14 全窗口卡通界面与 Chrome 风格基础浏览交互守卫映射）"
EXPECTED_VERSION = "1.11.0"
EXPECTED_STATUS = "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE"
EXPECTED_DATE = "2026-12-30"
EXPECTED_SUPERSEDES = (
    "v1.0/v1.1/v1.2/v1.3/v1.4/v1.5/v1.6/v1.7/v1.8/v1.9/v1.10 保留为历史记录，整文件 SHA-256 固定校验，不修改"
)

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
    ("docs/design/SEC_Negative_Catalog_v1.10.md",
     "b3e13027c2cc98689fcd7791970de679ce2f6a27ceaf5758aeae6abafcb7c99a"),
)

F_BASICS = "crates/aiweb-core/tests/chrome_basics_regressions.rs"
F_WORKSPACE = "apps/aiweb-ego/tests/chrome_workspace_regressions.rs"
F_TOON = "apps/aiweb-ego/tests/toon_chrome_regressions.rs"
F_DISPATCH = "apps/aiweb-ego/tests/toon_window_dispatch_regressions.rs"

# Explicit pinned 24-element mapping:
# (module_key, section_number, scenario_id, guard_file_rel, test_fn_name)
GUARDS = (
    ("kernel_basics_zoom_find_link", "01", "P14-SEC-01-01", F_BASICS, "history_flags_track_navigate_back_forward_and_reload"),
    ("kernel_basics_zoom_find_link", "01", "P14-SEC-01-02", F_BASICS, "set_zoom_scales_layout_geometry_and_fonts_and_sanitizes_inputs"),
    ("kernel_basics_zoom_find_link", "01", "P14-SEC-01-03", F_BASICS, "zoom_steps_walk_presets_and_clamp_at_min_and_max"),
    ("kernel_basics_zoom_find_link", "01", "P14-SEC-01-04", F_BASICS, "link_at_resolves_links_and_skips_controls_text_and_empty_area"),
    ("kernel_basics_zoom_find_link", "01", "P14-SEC-01-05", F_BASICS, "find_in_page_is_case_insensitive_ordered_and_read_only"),
    ("kernel_basics_zoom_find_link", "01", "P14-SEC-01-06", F_BASICS, "find_in_page_handles_cjk_and_expanding_lowercase_characters_safely"),

    ("workspace_tabs_bookmarks_omnibox", "02", "P14-SEC-02-01", F_WORKSPACE, "per_space_tabs_keep_independent_sessions_and_back_history"),
    ("workspace_tabs_bookmarks_omnibox", "02", "P14-SEC-02-02", F_WORKSPACE, "close_tab_handles_active_inactive_middle_and_last_tab"),
    ("workspace_tabs_bookmarks_omnibox", "02", "P14-SEC-02-03", F_WORKSPACE, "bookmarks_api_enforces_dedup_bounds_and_cap"),
    ("workspace_tabs_bookmarks_omnibox", "02", "P14-SEC-02-04", F_WORKSPACE, "history_is_newest_first_deduped_capped_and_clearable_from_page"),
    ("workspace_tabs_bookmarks_omnibox", "02", "P14-SEC-02-05", F_WORKSPACE, "omnibox_local_search_renders_grouped_links_and_supports_back_forward"),
    ("workspace_tabs_bookmarks_omnibox", "02", "P14-SEC-02-06", F_WORKSPACE, "find_in_page_wraps_scrolls_and_reports_texture_rects"),

    ("toon_chrome_rendering_hit_priority", "03", "P14-SEC-03-01", F_TOON, "full_window_layout_resolutions_and_non_overlap"),
    ("toon_chrome_rendering_hit_priority", "03", "P14-SEC-03-02", F_TOON, "cartoon_pixel_evidence_and_halftone_background"),
    ("toon_chrome_rendering_hit_priority", "03", "P14-SEC-03-03", F_TOON, "disabled_back_forward_are_not_clickable"),
    ("toon_chrome_rendering_hit_priority", "03", "P14-SEC-03-04", F_TOON, "priority_tab_close_context_menu_main_menu_and_suggestions"),
    ("toon_chrome_rendering_hit_priority", "03", "P14-SEC-03-05", F_TOON, "omnibox_layout_scheme_badges_and_buttons"),
    ("toon_chrome_rendering_hit_priority", "03", "P14-SEC-03-06", F_TOON, "hover_link_bubble_and_toast_texts_and_banner"),

    ("window_dispatch_menu_honesty", "04", "P14-SEC-04-01", F_DISPATCH, "red_p14_04_banner_title_and_demo_url_keep_honest_boundary"),
    ("window_dispatch_menu_honesty", "04", "P14-SEC-04-02", F_DISPATCH, "red_p14_04_main_menu_order_bounds_and_separators_never_execute"),
    ("window_dispatch_menu_honesty", "04", "P14-SEC-04-03", F_DISPATCH, "red_p14_04_main_menu_zoom_reset_respects_enabled_flag"),
    ("window_dispatch_menu_honesty", "04", "P14-SEC-04-04", F_DISPATCH, "red_p14_04_context_dispatch_none_guards_and_copy_link_side_effect"),
    ("window_dispatch_menu_honesty", "04", "P14-SEC-04-05", F_DISPATCH, "red_p14_04_scene_click_dispatch_dock_space_and_uv"),
    ("window_dispatch_menu_honesty", "04", "P14-SEC-04-06", F_DISPATCH, "red_p14_04_chrome_overlay_geometry_supports_chrome_like_hits"),
)

MODULE_ORDER = (
    ("kernel_basics_zoom_find_link", "01", F_BASICS),
    ("workspace_tabs_bookmarks_omnibox", "02", F_WORKSPACE),
    ("toon_chrome_rendering_hit_priority", "03", F_TOON),
    ("window_dispatch_menu_honesty", "04", F_DISPATCH),
)

FORBIDDEN = (
    "security_approved",
    "production_ready",
    "chromium_compatible",
    "ego_compatible",
    "functional_parity_verified",
    "browser_compatible",
    "parity_verified",
    "已通过安全验收",
)

HONESTY_ANCHORS = (
    "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE",
    "fixture_tests_passed",
    "56 项群组/对抗计划全部保持 `未执行`",
    "公网保持关闭",
    "LoopbackOnly",
    "`tests/results/verified_execution.json` 缺失",
    "`release_gate` 仍为 BLOCKED",
    "rc=4",
    "NOT durable audit evidence",
)

SCOPE_ANCHORS = (
    "fixture-only",
    "非安全验收",
    "非浏览器兼容",
    "非 Chrome 功能对等",
    "非 ego(lite) 功能对等",
    "非持久化审计证据",
    "非渗透测试",
    "OS 沙箱",
    "EgressPolicy::LoopbackOnly",
    "127.0.0.1",
    "localhost",
    "::1",
    "file://",
    "about:",
    "https://",
    "https_tls_unsupported_pure_std",
    "不执行 JavaScript",
    "WebSocket",
    "不降级",
    "进程内存",
    "进程重启即丢失",
)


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


_CHAR_LIT_RE = re.compile(
    r"'(?:\\(?:[nrt\\'\"0]|x[0-9A-Fa-f]{2}|u\{[0-9A-Fa-f_]{1,6}\})|[^'\\\n\r])'"
)


def strip_rust_comments_and_strings(src: str) -> str:
    """Replace Rust comments and string/char literals with spaces.

    Preserves newlines and character positions so line numbers and structure
    stay intact. Handles `//` line comments, nestable `/* ... */` block comments,
    normal `"..."` strings (with backslash escapes), raw strings `r"..."` /
    `r#"..."#` (arbitrary `#` count), byte strings `b"..."` / `br#"..."#`, and
    char literals (`'.'`, `'\\n'`, `'\\u{1F600}'`, `b'x'`). Lifetimes such as
    `'a` are NOT treated as char literals (only exact char-literal shapes match).
    """
    out = list(src)
    n = len(src)

    def blank(start, end):
        for k in range(start, min(end, n)):
            if out[k] != "\n":
                out[k] = " "

    def prev_is_ident(idx):
        return idx > 0 and (src[idx - 1].isalnum() or src[idx - 1] == "_")

    i = 0
    while i < n:
        ch = src[i]
        if src.startswith("//", i):
            end = src.find("\n", i + 2)
            end = n if end == -1 else end
            blank(i, end)
            i = end
            continue
        if src.startswith("/*", i):
            depth = 1
            j = i + 2
            while j < n and depth > 0:
                if src.startswith("/*", j):
                    depth += 1
                    j += 2
                elif src.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            blank(i, j)
            i = j
            continue
        if ch == '"':
            j = i + 1
            while j < n:
                if src[j] == "\\":
                    j += 2
                    continue
                if src[j] == '"':
                    j += 1
                    break
                j += 1
            blank(i, j)
            i = min(j, n)
            continue
        if not prev_is_ident(i):
            if src.startswith('b"', i):
                j = i + 2
                while j < n:
                    if src[j] == "\\":
                        j += 2
                        continue
                    if src[j] == '"':
                        j += 1
                        break
                    j += 1
                blank(i, j)
                i = min(j, n)
                continue
            r_pos = None
            if ch == "r":
                r_pos = i
            elif ch == "b" and src.startswith("br", i):
                r_pos = i + 1
            if r_pos is not None:
                k = r_pos + 1
                hashes = 0
                while k < n and src[k] == "#":
                    hashes += 1
                    k += 1
                if k < n and src[k] == '"':
                    term = '"' + "#" * hashes
                    end_pos = src.find(term, k + 1)
                    j = n if end_pos == -1 else end_pos + len(term)
                    blank(i, j)
                    i = j
                    continue
            if src.startswith("b'", i):
                m = _CHAR_LIT_RE.match(src, i + 1)
                if m:
                    blank(i, m.end())
                    i = m.end()
                    continue
        if ch == "'":
            m = _CHAR_LIT_RE.match(src, i)
            if m:
                blank(i, m.end())
                i = m.end()
                continue
        i += 1
    return "".join(out)


def effective_sh_python_calls(text: str) -> list[str]:
    """Extract non-comment `python3 tests/scripts/validate_*.py` call paths."""
    calls = []
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        code_part = line.split(" #", 1)[0]
        m = re.search(r"\bpython3\s+(tests/scripts/validate_[A-Za-z0-9_]*\.py)\b", code_part)
        if m:
            calls.append(m.group(1))
    return calls


def effective_ps1_python_calls(text: str) -> list[str]:
    """Extract non-comment `python tests/scripts/validate_*.py` call paths."""
    calls = []
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        code_part = line.split(" #", 1)[0]
        m = re.search(r"\bpython\s+(tests/scripts/validate_[A-Za-z0-9_]*\.py)\b", code_part)
        if m:
            calls.append(m.group(1))
    return calls


def main():
    if len(GUARDS) != 24 or len({g[2] for g in GUARDS}) != 24 or len({g[4] for g in GUARDS}) != 24:
        fail("internal pinned GUARDS mapping must contain 24 unique scenario ids and 24 unique test fns")

    text = read_text(CATALOG, "SEC catalog v1.11")
    fm = parse_frontmatter(text)
    expected_fm = (
        ("document_id", EXPECTED_ID),
        ("name", EXPECTED_NAME),
        ("version", EXPECTED_VERSION),
        ("status", EXPECTED_STATUS),
        ("date", EXPECTED_DATE),
        ("language", "zh-CN"),
        ("supersedes_note", EXPECTED_SUPERSEDES),
    )
    for key, expected in expected_fm:
        if fm.get(key) != expected:
            fail(f"frontmatter {key} is {fm.get(key)!r}, expected {expected!r}")
    if fm.get("status") != "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE":
        fail("status must be FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE")

    for anchor in SCOPE_ANCHORS:
        if anchor not in text:
            fail(f"catalog must explicitly contain scope anchor {anchor!r}")
    for anchor in HONESTY_ANCHORS:
        if anchor not in text:
            fail(f"catalog is missing honesty anchor {anchor!r}")
    lowered = text.lower()
    for word in FORBIDDEN:
        hit = word.lower() if word.isascii() else word
        if hit in lowered:
            fail(f"catalog contains forbidden acceptance wording: {word!r}")

    for rel_path, expected_sha in HISTORICAL:
        digest = hashlib.sha256(read_bytes(ROOT / rel_path, "historical catalog").replace(b"\r\n", b"\n")).hexdigest()
        if digest != expected_sha:
            fail(f"SHA-256 mismatch for {rel_path}: expected {expected_sha}, got {digest}")

    scenario_tokens = re.findall(r"P14-SEC-\d{2}-\d{2}", text)
    expected_sids = {g[2] for g in GUARDS}
    if len(scenario_tokens) != 24 or set(scenario_tokens) != expected_sids:
        fail(
            f"scenario id tokens must be the exact 24 unique ids once each: count={len(scenario_tokens)}, "
            f"extra={sorted(set(scenario_tokens) - expected_sids)}, missing={sorted(expected_sids - set(scenario_tokens))}"
        )

    lines = text.splitlines()
    headings = [(i, ln) for i, ln in enumerate(lines) if ln.startswith("### ")]
    if len(headings) != 4:
        fail(f"expected exactly four '### ' module sections, found {len(headings)}")
    heading_idx = {}
    for i, line in headings:
        matched = [m for m, _, _ in MODULE_ORDER if m in line]
        if len(matched) != 1:
            fail(f"### heading must name exactly one P14 module key: {line!r}")
        if matched[0] in heading_idx:
            fail(f"duplicate ### heading for module {matched[0]}")
        heading_idx[matched[0]] = i

    all_expected_fns = {g[4] for g in GUARDS}
    scenario_row_lines = set()
    total_rows = 0
    for module, num, guard_file in MODULE_ORDER:
        start = heading_idx[module]
        end = len(lines)
        for j in range(start + 1, len(lines)):
            if re.match(r"^#{1,3}\s", lines[j]):
                end = j
                break
        section_lines = lines[start:end]
        section_text = "\n".join(section_lines)
        if "fixture-only" not in section_text:
            fail(f"module {module} must state fixture-only")
        if guard_file not in section_text:
            fail(f"module {module} must reference guard file {guard_file}")

        expected_rows = [g for g in GUARDS if g[0] == module]
        rows = [ln for ln in section_lines if ln.startswith("| P14-SEC-")]
        if len(rows) != 6:
            fail(f"module {module} has {len(rows)} scenario rows, expected 6")
        for idx_in_sec, row in enumerate(rows):
            sid = expected_rows[idx_in_sec][2]
            prefix = f"| {sid} |"
            if not row.startswith(prefix):
                fail(f"expected row {idx_in_sec + 1} in module {module} to start with {prefix!r}, got {row[:50]!r}")
            bt = re.findall(r"`([^`\n]+)`", row)
            expected_fn = expected_rows[idx_in_sec][4]
            if bt != [expected_fn]:
                fail(f"row {sid} must have exactly one backticked token equal to {expected_fn!r}, got {bt}")
            if guard_file.split("/")[-1] in row and guard_file.split("/")[-1] not in section_lines[0]:
                fail(f"row {sid} should not cite another guard file in its row cells: {row}")
            scenario_row_lines.add(row)
            total_rows += 1

    if total_rows != 24:
        fail(f"expected 24 total scenario rows, found {total_rows}")

    # Each guard function string must appear exactly once in the catalog (in its own row).
    for fn in all_expected_fns:
        if text.count(fn) != 1 or f"`{fn}`" not in text:
            fail(f"guard function {fn} must appear verbatim exactly once in backticks in its scenario row")

    # Outside the 24 scenario rows, no backticked token may be a fn declared in any of the 4 guard files.
    non_row_text = "\n".join(ln for ln in lines if ln not in scenario_row_lines)
    outside_bt = set(re.findall(r"`([^`\n]+)`", non_row_text))
    guard_files = tuple(dict.fromkeys(f for _, _, f in [(m, n, gf) for m, n, gf in MODULE_ORDER]))
    all_guard_file_fns = set()
    for gf in guard_files:
        src = strip_rust_comments_and_strings(read_text(ROOT / gf, f"guard file {gf}"))
        all_guard_file_fns.update(re.findall(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", src))
    leaked = sorted(outside_bt & all_guard_file_fns)
    if leaked:
        fail(f"guard file function names must only be backticked inside the 24 scenario rows, leaked outside: {leaked}")

    # Strict on-disk resolution in BOTH default and --require-guards mode; no PENDING pass.
    # Comments and string/char literals are stripped first so fake `fn name(` text
    # inside them can never satisfy or inflate the guard declaration count.
    src_cache = {
        gf: strip_rust_comments_and_strings(read_text(ROOT / gf, f"guard file {gf}"))
        for gf in guard_files
    }
    for _, _, sid, gf, fn in GUARDS:
        pattern = r"\bfn\s+" + re.escape(fn) + r"\s*\("
        count = len(re.findall(pattern, src_cache[gf]))
        if count != 1:
            fail(f"{sid}: expected exactly one 'fn {fn}(' in {gf}, found {count}")

    # run_all.sh / run_all.ps1 sync (non-comment effective execution lines only).
    run_all_sh = read_text(RUN_ALL_SH, "tests/scripts/run_all.sh")
    run_all_ps1 = read_text(RUN_ALL_PS1, "tests/scripts/run_all.ps1")
    sh_calls = effective_sh_python_calls(run_all_sh)
    ps1_calls = effective_ps1_python_calls(run_all_ps1)
    if len(sh_calls) != 27:
        fail(f"run_all.sh must have exactly 27 effective python3 validate_*.py lines, found {len(sh_calls)}")
    if len(ps1_calls) != 27:
        fail(f"run_all.ps1 must have exactly 27 effective python validate_*.py lines, found {len(ps1_calls)}")
    if sh_calls != ps1_calls:
        fail(f"run_all.sh and run_all.ps1 validator call order mismatch: sh={sh_calls} ps1={ps1_calls}")
    for name in ("validate_wbs_phase14.py", "validate_sec_catalog_v111.py"):
        rel_script = f"tests/scripts/{name}"
        if rel_script not in sh_calls:
            fail(f"tests/scripts/run_all.sh does not invoke {name} on an effective python3 line")
        if rel_script not in ps1_calls:
            fail(f"tests/scripts/run_all.ps1 does not invoke {name} on an effective python line")

    # Governance state checks.
    if VERIFIED_EXECUTION.exists():
        fail("tests/results/verified_execution.json must not exist")
    try:
        reg = json.loads(read_text(REGISTRY, "test_registry.json"))
        cases = reg["test_cases"]
    except ValueError as exc:
        fail(f"test_registry.json is invalid JSON: {exc}")
    if len(cases) != 56 or any(c.get("status") != "未执行" for c in cases):
        fail("test_registry.json must keep all 56 planned cases with status 未执行")

    mode_note = " (--require-guards strict flag)" if "--require-guards" in sys.argv[1:] else ""
    print(
        f"OK: SEC negative catalog v1.11 covers 4 P14 guard suites, 24 scenarios, 24 distinct guard tests; "
        f"v1.0..v1.10 SHA-256 pinned; all 24 disk guard functions verified on exact files{mode_note}"
    )
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SystemExit:
        raise
    except Exception as exc:
        print(f"FAIL: unexpected validator error: {exc}", file=sys.stderr)
        sys.exit(1)
