#!/usr/bin/env python3
"""Offline consistency gate for the Phase-2 (P2) WBS.

Never infers completion from the plan document alone:
- WP ids in the markdown and the index must match exactly;
- every status must be a known, non-claiming status token;
- gates may be marked achieved only with a separate evidence file that says passed;
- while verified_execution.json is absent, no gate may be achieved and release stays blocked;
- the plan must not claim signatures, approval, freeze, compatibility or production readiness.
"""
import json
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parents[2]
idx = json.loads((root / "tests/results/wbs_phase2_index.json").read_text(encoding="utf8"))
master = json.loads((root / "tests/results/wbs_index.json").read_text(encoding="utf8"))
md = (root / "docs/WBS_Phase2_v1.0.md").read_text(encoding="utf8")

assert idx["document_id"] == "AIPWE-WBS-P2-001", "phase-2 WBS id drift"
assert idx["version"] == "1.0.0", "phase-2 WBS version drift"
assert idx["parent_document"].startswith(master["document_id"]), "parent WBS drift"
assert idx.get("predecessor_document", "").startswith("AIPWE-WBS-P1-001"), "predecessor drift"
assert "NOT" in idx["status_semantics"], "status semantics must forbid completion claims"

wps = idx["work_packages"]
ids = [w["id"] for w in wps]
assert len(ids) == len(set(ids)), "duplicate P2 WP ids"
assert len(wps) >= 8, "P2 WBS unexpectedly small"
md_ids = set(re.findall(r"\bP2-\d{2}\b", md))
assert md_ids == set(ids), f"P2 id mismatch md={sorted(md_ids - set(ids))} idx={sorted(set(ids) - md_ids)}"

allowed_scopes = {"dossier_only", "fixture_only", "planning_only", "environment_dependent"}
allowed_status = {
    "planned",
    "in_progress",
    "dossier_ready_unsigned",
    "catalog_v1_1_fixture_only",
    "fixture_tests_passed",
    "mutation_gate_11_of_11_passed",
}
master_ids = {w["id"] for w in master["work_packages"]}
required = {"id", "name", "track", "parent_wps", "scope", "status",
            "blocking_decisions", "estimate_days", "owner_role", "exit_evidence"}
forbidden = re.compile(
    r"\b(production_ready|public_internet_enabled|security_approved|"
    r"chromium_compatible|frozen|signed|approved|achieved)\b"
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

# gates: ids consistent between doc and index
md_gates = set(re.findall(r"G-P2-\d", md))
assert md_gates == {g["id"] for g in idx["gates"]}, "gate id mismatch"

# no native-sandbox evidence => no gate may be achieved, and the license dossier must stay unsigned
verified = root / "tests/results/verified_execution.json"
if not verified.exists():
    assert all(not g["achieved"] for g in idx["gates"]), "gate achieved without verified execution"
    lic = [w for w in wps if w["id"] == "P2-01"]
    assert lic and lic[0]["status"] in {"in_progress", "dossier_ready_unsigned"}, "P2-01 license status must stay unsigned"

for g in idx["gates"]:
    if not g["achieved"]:
        continue
    ev = g.get("evidence_file")
    assert ev, (g["id"], "achieved without evidence file")
    path = root / ev
    assert path.exists(), (g["id"], "evidence file missing", ev)
    proof = json.loads(path.read_text(encoding="utf8"))
    assert proof.get("gate") == g["id"] and proof.get("state") == "passed", (g["id"], "evidence not passed")
    if g["id"] in ("G-P2-1", "G-P2-2", "G-P2-3", "G-P2-4"):
        assert verified.exists(), (g["id"], "gate needs verified execution")
        data = json.loads(verified.read_text(encoding="utf8"))
        assert data.get("code_sha") and data.get("linux_sandbox_digest") and data.get("signed_adr_approvals"), g["id"]

print(f"OK: {len(wps)} P2 work packages, {len(idx['gates'])} gates; ids/parents/decisions consistent; no unsourced completion claims")
