#!/usr/bin/env python3
"""Offline consistency gate for the Phase-3 (P3) WBS.

Never infers completion from the plan document alone:
- WP ids in the markdown and the index must match exactly;
- every status must be a known, non-claiming status token;
- gates may be marked achieved only with a separate evidence file that says passed;
- while verified_execution.json is absent, no gate may be achieved and release stays blocked;
- the plan must not claim signatures, approval, freeze, A2A conformance, parity or production readiness;
- the alignment memo must stay unsigned and must not claim parity/compatibility.
"""
import json
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parents[2]
idx = json.loads((root / "tests/results/wbs_phase3_index.json").read_text(encoding="utf8"))
master = json.loads((root / "tests/results/wbs_index.json").read_text(encoding="utf8"))
md = (root / "docs/WBS_Phase3_v1.0.md").read_text(encoding="utf8")

assert idx["document_id"] == "AIPWE-WBS-P3-001", "phase-3 WBS id drift"
assert idx["version"] == "1.0.0", "phase-3 WBS version drift"
assert idx["parent_document"].startswith(master["document_id"]), "parent WBS drift"
assert idx.get("predecessor_document", "").startswith("AIPWE-WBS-P2-001"), "predecessor drift"
assert "NOT" in idx["status_semantics"], "status semantics must forbid completion claims"
assert "mapping_note" in idx and "reference mappings only" in idx["mapping_note"], "mapping honesty note missing"

wps = idx["work_packages"]
ids = [w["id"] for w in wps]
assert len(ids) == len(set(ids)), "duplicate P3 WP ids"
assert len(wps) >= 10, "P3 WBS unexpectedly small"
md_ids = set(re.findall(r"\bP3-\d{2}\b", md))
assert md_ids == set(ids), f"P3 id mismatch md={sorted(md_ids - set(ids))} idx={sorted(set(ids) - md_ids)}"

allowed_scopes = {"dossier_only", "fixture_only", "planning_only", "environment_dependent"}
allowed_status = {
    "planned",
    "in_progress",
    "dossier_ready_unsigned",
    "fixture_tests_passed",
    "catalog_v1_2_fixture_only",
    "mutation_gate_15_of_15_passed",
}
master_ids = {w["id"] for w in master["work_packages"]}
required = {"id", "name", "track", "parent_wps", "scope", "status",
            "blocking_decisions", "estimate_days", "owner_role", "exit_evidence"}
forbidden = re.compile(
    r"\b(production_ready|public_internet_enabled|security_approved|"
    r"chromium_compatible|frozen|signed|approved|achieved|a2a_conformant|parity_verified)\b"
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
md_gates = set(re.findall(r"G-P3-\d", md))
assert md_gates == {g["id"] for g in idx["gates"]}, "gate id mismatch"

# alignment memo must exist, stay unsigned and avoid parity/compatibility claims
memo_rel = "docs/assessment/ego-lite-capability-alignment.md"
memo = root / memo_rel
assert memo.exists(), "alignment memo missing"
memo_text = memo.read_text(encoding="utf8")
assert "DRAFT_PENDING_SIGNATURE" in memo_text or "dossier_ready_unsigned" in memo_text or "未签署" in memo_text, \
    "alignment memo must state unsigned draft status"
for bad in ("已通过安全验收", "与 ego lite 完全对等", "chromium_compatible", "production_ready", "security_approved"):
    assert bad not in memo_text, f"alignment memo must not claim {bad!r}"

# no native-sandbox evidence => no gate may be achieved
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
    if g["id"] in ("G-P3-1", "G-P3-2", "G-P3-3", "G-P3-4"):
        assert verified.exists(), (g["id"], "gate needs verified execution")
        data = json.loads(verified.read_text(encoding="utf8"))
        assert data.get("code_sha") and data.get("linux_sandbox_digest") and data.get("signed_adr_approvals"), g["id"]

print(f"OK: {len(wps)} P3 work packages, {len(idx['gates'])} gates; ids/parents/decisions consistent; no unsourced completion claims")
