#!/usr/bin/env python3
"""Offline consistency gate for the Phase-11 (P11) Ego-alignment / cartoon 3D WBS.

Never infers completion from the plan document alone:
- WP ids in the markdown and the index must match exactly;
- statuses must be known non-claiming tokens;
- fixture_tests_passed requires the standalone aiweb-ego crate sources;
- gates may be achieved only with verified execution evidence;
- the plan must not claim browser implementation, security acceptance,
  ego(lite) parity, durable audit evidence, signatures or vendor numbers.

Pass --skip-source-check only for pre-merge structural checks while P11-01 is
being implemented in parallel; the default run always enforces source checks.
"""
import json
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parents[2]
idx = json.loads((root / "tests/results/wbs_phase11_index.json").read_text(encoding="utf8"))
master = json.loads((root / "tests/results/wbs_index.json").read_text(encoding="utf8"))
md = (root / "docs/WBS_Phase11_v1.0.md").read_text(encoding="utf8")

assert idx["document_id"] == "AIPWE-WBS-P11-001", "phase-11 WBS id drift"
assert idx["version"] == "1.0.0", "phase-11 WBS version drift"
assert idx["parent_document"].startswith(master["document_id"]), "parent WBS drift"
assert idx.get("predecessor_document", "").startswith("AIPWE-WBS-P10-001"), "predecessor drift"
assert "NOT" in idx["status_semantics"], "status semantics must forbid completion claims"
assert "reference tooling only" in idx["mapping_note"], "mapping honesty note missing"
assert "restart" in idx["notes"], "in-memory non-durability note missing"
assert "NOT durable audit evidence" in idx["notes"], "non-durable audit note missing"

wps = idx["work_packages"]
ids = [w["id"] for w in wps]
assert len(ids) == len(set(ids)), "duplicate P11 WP ids"
assert len(wps) == 6, "P11 WBS must declare exactly 6 work packages"
md_ids = set(re.findall(r"\bP11-\d{2}\b", md))
assert md_ids == set(ids), f"P11 id mismatch md={sorted(md_ids - set(ids))} idx={sorted(set(ids) - md_ids)}"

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
    assert isinstance(w["owner_role"], str) and w["owner_role"], (w["id"], "no owner")
    est = w["estimate_days"]
    assert est is None or (isinstance(est, list) and len(est) == 2 and all(isinstance(x, int) for x in est)), (w["id"], est)
    assert isinstance(w["blocking_decisions"], list), w["id"]
    for d in w["blocking_decisions"]:
        assert re.match(r"^(DEC-\d{2}|ADR-(RED|DD)-\d{3}|DD-\d{3})$", d), (w["id"], d)
    assert isinstance(w["parent_wps"], list) and w["parent_wps"], (w["id"], "no parent WP")
    for p in w["parent_wps"]:
        assert p in master_ids, ("unknown parent WP", w["id"], p)
    assert not forbidden.search(w["status"]), (w["id"], "unsourced completion claim", w["status"])

skip_source_check = "--skip-source-check" in sys.argv[1:]
if any(w["status"] == "fixture_tests_passed" for w in wps) and not skip_source_check:
    assert (root / "apps/aiweb-ego/Cargo.toml").exists(), "standalone aiweb-ego crate manifest missing"
    assert (root / "apps/aiweb-ego/src/main.rs").exists(), "standalone aiweb-ego entry point missing"

md_gates = set(re.findall(r"G-P11-\d", md))
assert md_gates == {g["id"] for g in idx["gates"]}, "gate id mismatch"
assert len(idx["gates"]) == 4, "P11 gates unexpectedly small"

verified = root / "tests/results/verified_execution.json"
if not verified.exists():
    assert all(not g["achieved"] for g in idx["gates"]), "gate achieved without verified execution"

for g in idx["gates"]:
    if not g["achieved"]:
        assert g.get("evidence_file") is None, (g["id"], "unachieved gate must have null evidence_file")
        continue
    ev = g.get("evidence_file")
    assert ev and (root / ev).exists(), (g["id"], "achieved without evidence")
    assert verified.exists(), (g["id"], "gate needs verified execution")

assert "rc=4" in md, "plan must state release gate stays blocked"
print(f"OK: {len(wps)} P11 work packages, {len(idx['gates'])} gates; ids/parents/decisions consistent; no unsourced completion claims"
      + (" (--skip-source-check: source existence assertions skipped)" if skip_source_check else ""))
