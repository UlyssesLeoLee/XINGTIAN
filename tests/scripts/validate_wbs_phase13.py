#!/usr/bin/env python3
"""Offline consistency gate for the Phase-13 (P13) native browser subset WBS.

Never infers completion from the plan document alone:
- WP ids in the markdown and the index must match exactly (P13-01..P13-06);
- statuses must be known non-claiming tokens;
- fixture_tests_passed requires the native core source files and aiweb-ego
  manifest to exist (unless --skip-source-check is passed for pre-merge checks);
  guard test files owned by parallel agents are intentionally NOT asserted here;
- gates may be achieved only with verified execution evidence;
- the plan must state release_gate stays rc=4, 56 planned cases stay unexecuted,
  and public internet stays closed.

Read-only, stdlib only, never calls git.
"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]


def main():
    skip_source_check = "--skip-source-check" in sys.argv[1:]
    try:
        idx = json.loads((ROOT / "tests/results/wbs_phase13_index.json").read_text(encoding="utf8"))
        master = json.loads((ROOT / "tests/results/wbs_index.json").read_text(encoding="utf8"))
        md = (ROOT / "docs/WBS_Phase13_v1.0.md").read_text(encoding="utf8")
    except (OSError, ValueError) as exc:
        print(f"FAIL: cannot read WBS phase 13 inputs: {exc}", file=sys.stderr)
        return 1

    try:
        assert idx["document_id"] == "AIPWE-WBS-P13-001", "phase-13 WBS id drift"
        assert idx["version"] == "1.0.0", "phase-13 WBS version drift"
        assert idx["date"] == "2026-12-29", "phase-13 WBS date drift"
        assert idx["parent_document"].startswith(master["document_id"]), "parent WBS drift"
        assert idx.get("predecessor_document", "").startswith("AIPWE-WBS-P11-001"), "predecessor drift"
        assert "NOT" in idx["status_semantics"], "status semantics must forbid completion claims"
        assert "reference tooling only" in idx["mapping_note"], "mapping honesty note missing"
        assert isinstance(idx["notes"], str) and "restart" in idx["notes"], "restart note missing"
        assert "NOT durable audit evidence" in idx["notes"], "non-durable audit note missing"

        wps = idx["work_packages"]
        ids = [w["id"] for w in wps]
        assert len(ids) == len(set(ids)), "duplicate P13 WP ids"
        assert ids == [f"P13-{i:02d}" for i in range(1, 7)], f"P13 WPs must be P13-01..P13-06 in order: {ids}"
        md_ids = set(re.findall(r"\bP13-\d{2}\b", md))
        assert md_ids == set(ids), f"P13 id mismatch md={sorted(md_ids - set(ids))} idx={sorted(set(ids) - md_ids)}"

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

        if any(w["status"] == "fixture_tests_passed" for w in wps) and not skip_source_check:
            for rel in (
                "crates/aiweb-core/src/url.rs",
                "crates/aiweb-core/src/http_client.rs",
                "crates/aiweb-core/src/html.rs",
                "crates/aiweb-core/src/css.rs",
                "crates/aiweb-core/src/layout.rs",
                "crates/aiweb-core/src/browser.rs",
                "apps/aiweb-ego/Cargo.toml",
            ):
                assert (ROOT / rel).is_file(), f"native core source file missing: {rel}"

        gates = idx["gates"]
        md_gates = set(re.findall(r"G-P13-\d", md))
        assert md_gates == {g["id"] for g in gates}, "gate id mismatch"
        assert len(gates) == 4, "P13 gates must be exactly 4"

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
    except AssertionError as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1

    print(
        f"OK: {len(wps)} P13 work packages, {len(gates)} unachieved gates; "
        f"ids/parents/decisions consistent; no unsourced completion claims"
        + (" (--skip-source-check: source existence assertions skipped)" if skip_source_check else "")
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
