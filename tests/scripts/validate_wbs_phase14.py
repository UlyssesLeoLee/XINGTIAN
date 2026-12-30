#!/usr/bin/env python3
"""Offline consistency gate for the Phase-14 (P14) cartoon chrome and basic browsing WBS.

Never infers completion from the plan document alone:
- WP ids in the markdown and the index must match exactly (P14-01..P14-05);
- statuses and scopes must be known non-claiming tokens;
- fixture_tests_passed requires the native core and toon window source files to
  exist (unless --skip-source-check is passed for pre-merge checks);
- gates are G-P14-1..G-P14-4 and may be achieved only with verified execution evidence;
- the plan must state release_gate stays rc=4, 56 planned cases stay unexecuted,
  and public internet stays closed.

Read-only, stdlib only, never calls git.
"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

REPO_PATH_PREFIXES = ("docs/", "evidence/", "crates/", "apps/", "tests/")


def is_repo_path_evidence(entry: str) -> bool:
    """True if an exit_evidence entry is a repo-relative file path (not a command)."""
    return entry.startswith(REPO_PATH_PREFIXES) and not any(c.isspace() for c in entry)


def check_exit_evidence_files(wps, root: pathlib.Path, skip_source_check: bool = False) -> None:
    """Assert repo-path exit_evidence entries exist as files (unless skipped)."""
    if skip_source_check:
        return
    for w in wps:
        for e in w["exit_evidence"]:
            if is_repo_path_evidence(e):
                assert (root / e).is_file(), (
                    f"{w['id']}: exit_evidence file path does not exist on disk: {e}"
                )


def check_md_table_scope_status(md: str, wps) -> None:
    """Assert each P14 WP markdown table row carries exact `<scope>` / `<status>`."""
    md_rows = {}
    for line in md.splitlines():
        m = re.match(r"^\|\s*(P14-\d{2})\s*\|", line)
        if m:
            wid = m.group(1)
            assert wid not in md_rows, f"duplicate markdown WP table row for {wid}"
            md_rows[wid] = line
    for w in wps:
        wid = w["id"]
        assert wid in md_rows, f"markdown WP table row missing for {wid}"
        expected = f"`{w['scope']}` / `{w['status']}`"
        assert expected in md_rows[wid], (
            f"{wid}: markdown row must contain exact `{expected}` "
            f"(JSON scope={w['scope']!r}, status={w['status']!r})"
        )


def main():
    skip_source_check = "--skip-source-check" in sys.argv[1:]
    try:
        idx = json.loads((ROOT / "tests/results/wbs_phase14_index.json").read_text(encoding="utf8"))
        master = json.loads((ROOT / "tests/results/wbs_index.json").read_text(encoding="utf8"))
        md = (ROOT / "docs/WBS_Phase14_v1.0.md").read_text(encoding="utf8")
    except (OSError, ValueError) as exc:
        print(f"FAIL: cannot read WBS phase 14 inputs: {exc}", file=sys.stderr)
        return 1

    try:
        assert idx["document_id"] == "AIPWE-WBS-P14-001", "phase-14 WBS id drift"
        assert idx["version"] == "1.0.0", "phase-14 WBS version drift"
        assert idx["date"] == "2026-12-30", "phase-14 WBS date drift"
        assert idx["parent_document"].startswith(master["document_id"]), "parent WBS drift"
        assert idx.get("predecessor_document", "").startswith("AIPWE-WBS-P13-001"), "predecessor drift"
        assert "NOT" in idx["status_semantics"], "status semantics must forbid completion claims"
        assert "reference tooling only" in idx["mapping_note"], "mapping honesty note missing"
        assert isinstance(idx["notes"], str) and "restart" in idx["notes"], "restart note missing"
        assert "NOT durable audit evidence" in idx["notes"], "non-durable audit note missing"
        assert isinstance(idx.get("not_in_scope"), list) and idx["not_in_scope"], "not_in_scope missing"

        wps = idx["work_packages"]
        ids = [w["id"] for w in wps]
        assert len(ids) == len(set(ids)), "duplicate P14 WP ids"
        assert ids == [f"P14-{i:02d}" for i in range(1, 6)], f"P14 WPs must be P14-01..P14-05 in order: {ids}"
        md_ids = set(re.findall(r"\bP14-\d{2}\b", md))
        assert md_ids == set(ids), f"P14 id mismatch md={sorted(md_ids - set(ids))} idx={sorted(set(ids) - md_ids)}"

        allowed_scopes = {"dossier_only", "fixture_only", "planning_only"}
        allowed_status = {"planned", "in_progress", "dossier_ready_unsigned", "fixture_tests_passed", "delivery_synced"}
        master_ids = {w["id"] for w in master["work_packages"]}
        required = {"id", "name", "track", "parent_wps", "scope", "status",
                    "blocking_decisions", "estimate_days", "owner_role", "exit_evidence"}
        forbidden = re.compile(
            r"\b(production_ready|public_internet_enabled|security_approved|headless_browser_implemented|"
            r"chromium_compatible|frozen|signed|approved|achieved|browser_compatible|parity_verified)\b"
        )
        for w in wps:
            assert required <= w.keys(), (w["id"], "missing fields", required - w.keys())
            assert w["scope"] in allowed_scopes, (w["id"], w["scope"])
            assert w["status"] in allowed_status, (w["id"], "unknown status token", w["status"])
            assert isinstance(w["exit_evidence"], list) and w["exit_evidence"], (w["id"], "no exit evidence")
            assert all(isinstance(e, str) and e for e in w["exit_evidence"]), (w["id"], "bad exit evidence")
            assert isinstance(w["owner_role"], str) and w["owner_role"], (w["id"], "no owner")
            assert isinstance(w["track"], str) and w["track"], (w["id"], "no track")
            assert isinstance(w["name"], str) and w["name"], (w["id"], "no name")
            est = w["estimate_days"]
            assert est is None or (isinstance(est, list) and len(est) == 2
                                   and all(isinstance(x, int) and not isinstance(x, bool) for x in est)), (w["id"], est)
            assert isinstance(w["blocking_decisions"], list), w["id"]
            for d in w["blocking_decisions"]:
                assert re.match(r"^(DEC-\d{2}|ADR-(RED|DD)-\d{3}|DD-\d{3})$", d), (w["id"], d)
            assert isinstance(w["parent_wps"], list) and w["parent_wps"], (w["id"], "no parent WP")
            for p in w["parent_wps"]:
                assert p in master_ids, ("unknown parent WP", w["id"], p)
            assert not forbidden.search(w["status"]), (w["id"], "unsourced completion claim", w["status"])

        check_exit_evidence_files(wps, ROOT, skip_source_check)
        check_md_table_scope_status(md, wps)

        if any(w["status"] == "fixture_tests_passed" for w in wps) and not skip_source_check:
            for rel in (
                "crates/aiweb-core/src/url.rs",
                "crates/aiweb-core/src/http_client.rs",
                "crates/aiweb-core/src/html.rs",
                "crates/aiweb-core/src/css.rs",
                "crates/aiweb-core/src/layout.rs",
                "crates/aiweb-core/src/browser.rs",
                "apps/aiweb-ego/Cargo.toml",
                "apps/aiweb-ego/src/toon_chrome.rs",
                "apps/aiweb-ego/src/workspace.rs",
                "apps/aiweb-ego/src/browser_window.rs",
            ):
                assert (ROOT / rel).is_file(), f"native core / chrome source file missing: {rel}"

        gates = idx["gates"]
        md_gates = set(re.findall(r"G-P14-\d", md))
        assert md_gates == {g["id"] for g in gates}, "gate id mismatch"
        assert {g["id"] for g in gates} == {f"G-P14-{i}" for i in range(1, 5)}, "P14 gate ids must be G-P14-1..4"
        assert len(gates) == 4, "P14 gates must be exactly 4"

        verified = ROOT / "tests/results/verified_execution.json"
        if not verified.exists():
            assert all(not g["achieved"] for g in gates), "gate achieved without verified execution"
        for g in gates:
            if not g["achieved"]:
                assert g.get("evidence_file") is None, (g["id"], "unachieved gate must have null evidence_file")
                continue
            ev = g.get("evidence_file")
            assert ev and (ROOT / ev).is_file(), (g["id"], "achieved without evidence")
            assert verified.is_file(), (g["id"], "gate needs verified execution")

        assert "rc=4" in md, "plan must state release gate stays rc=4"
        assert "未执行" in md, "plan must state planned tests stay unexecuted"
        assert ("公网保持关闭" in md) or ("公网默认关闭" in md), "plan must state public internet stays closed"
        assert "FIXTURE_COVERAGE_MAP_NOT_SECURITY_ACCEPTANCE" in md, "SEC v1.11 non-acceptance status missing"
    except AssertionError as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1

    print(
        f"OK: {len(wps)} P14 work packages, {len(gates)} unachieved gates; "
        f"ids/parents/decisions consistent; no unsourced completion claims"
        + (" (--skip-source-check: source existence assertions skipped)" if skip_source_check else "")
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
