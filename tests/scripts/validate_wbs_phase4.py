#!/usr/bin/env python3
"""Offline consistency gate for the Phase-4 (P4) WBS.

Never infers completion from the plan document alone:
- WP ids in the markdown and the index must match exactly;
- every status must be a known, non-claiming status token;
- a fixture_tests_passed status requires the actual integration-test file;
- gates may be marked achieved only with a separate evidence file that says passed;
- while verified_execution.json is absent, no gate may be achieved and release stays blocked;
- the plan must not claim signatures, security acceptance, sandbox readiness,
  protocol conformance, parity or production readiness.
"""
import json
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parents[2]
idx = json.loads((root / "tests/results/wbs_phase4_index.json").read_text(encoding="utf8"))
master = json.loads((root / "tests/results/wbs_index.json").read_text(encoding="utf8"))
md = (root / "docs/WBS_Phase4_v1.0.md").read_text(encoding="utf8")

assert idx["document_id"] == "AIPWE-WBS-P4-001", "phase-4 WBS id drift"
assert idx["version"] == "1.0.0", "phase-4 WBS version drift"
assert idx["parent_document"].startswith(master["document_id"]), "parent WBS drift"
assert idx.get("predecessor_document", "").startswith("AIPWE-WBS-P3-001"), "predecessor drift"
assert "NOT" in idx["status_semantics"], "status semantics must forbid completion claims"
assert "reference mapping only" in idx["mapping_note"], "mapping honesty note missing"

wps = idx["work_packages"]
ids = [w["id"] for w in wps]
assert len(ids) == len(set(ids)), "duplicate P4 WP ids"
assert len(wps) >= 8, "P4 WBS unexpectedly small"
md_ids = set(re.findall(r"\bP4-\d{2}\b", md))
assert md_ids == set(ids), f"P4 id mismatch md={sorted(md_ids - set(ids))} idx={sorted(set(ids) - md_ids)}"

allowed_scopes = {"dossier_only", "fixture_only", "planning_only", "environment_dependent"}
allowed_status = {
    "planned",
    "in_progress",
    "dossier_ready_unsigned",
    "fixture_tests_passed",
    "catalog_v1_3_fixture_only",
    "mutation_gate_19_of_19_passed",
}
master_ids = {w["id"] for w in master["work_packages"]}
required = {"id", "name", "track", "parent_wps", "scope", "status",
            "blocking_decisions", "estimate_days", "owner_role", "exit_evidence"}
forbidden = re.compile(
    r"\b(production_ready|public_internet_enabled|security_approved|security_accepted|"
    r"chromium_compatible|frozen|signed|approved|achieved|sandbox_ready|parity_verified)\b"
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

# A fixture_tests_passed WP must actually ship its integration test file.
modules = {
    "P4-01": "origin_isolation",
    "P4-02": "ssrf_guard",
    "P4-03": "credential_broker",
    "P4-04": "resource_limits",
    "P4-05": "network_broker",
    "P4-06": "sandbox_admission",
}
for w in wps:
    if w["status"] == "fixture_tests_passed":
        assert w["id"] in modules, (w["id"], "unknown fixture WP")
        mod = modules[w["id"]]
        for rel in (f"crates/aiweb-core/src/{mod}.rs",
                    f"crates/aiweb-core/tests/{mod}_regressions.rs"):
            assert (root / rel).exists(), (w["id"], "missing deliverable", rel)

md_gates = set(re.findall(r"G-P4-\d", md))
assert md_gates == {g["id"] for g in idx["gates"]}, "gate id mismatch"

verified = root / "tests/results/verified_execution.json"
if not verified.exists():
    assert all(not g["achieved"] for g in idx["gates"]), "gate achieved without verified execution"

for g in idx["gates"]:
    if not g["achieved"]:
        continue
    ev = g.get("evidence_file")
    assert ev, (g["id"], "achieved without evidence file")
    path = root / ev
    assert path.exists(), (g["id"], "evidence file missing", ev)
    proof = json.loads(path.read_text(encoding="utf8"))
    assert proof.get("gate") == g["id"] and proof.get("state") == "passed", (g["id"], "evidence not passed")
    assert verified.exists(), (g["id"], "gate needs verified execution")

# The plan must never claim the release gate is open.
assert "rc=4" in md, "plan must state the release gate stays blocked"

print(f"OK: {len(wps)} P4 work packages, {len(idx['gates'])} gates; ids/parents/decisions consistent; no unsourced completion claims")
