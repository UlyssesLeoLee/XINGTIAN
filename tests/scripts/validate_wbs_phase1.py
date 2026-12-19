#!/usr/bin/env python3
"""Offline consistency gate for the Phase-1 (P1) WBS.

Never infers completion from the plan document alone:
- a gate may be marked achieved only when a separate evidence file exists and says passed;
- the release-gate-blocked status must stay blocked while verified_execution.json is absent;
- no status may claim signature, production readiness or browser/security approval.
"""
import json
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parents[2]
idx = json.loads((root / "tests/results/wbs_phase1_index.json").read_text(encoding="utf8"))
master = json.loads((root / "tests/results/wbs_index.json").read_text(encoding="utf8"))
md = (root / "docs/WBS_Phase1_v1.0.md").read_text(encoding="utf8")

assert idx["document_id"] == "AIPWE-WBS-P1-001", "phase WBS id drift"
assert idx["version"] == "1.0.0", "phase WBS version drift"
assert idx["parent_document"].startswith(master["document_id"]), "parent WBS drift"
assert "NOT" in idx["status_semantics"], "status semantics must forbid completion claims"

wps = idx["work_packages"]
ids = [w["id"] for w in wps]
assert len(ids) == len(set(ids)), "duplicate P1 WP ids"
assert len(wps) >= 12, "P1 WBS unexpectedly small"
md_ids = set(re.findall(r"\bP1-\d{2}\b", md))
assert md_ids == set(ids), f"P1 id mismatch md={sorted(md_ids - set(ids))} idx={sorted(set(ids) - md_ids)}"

allowed_scopes = {"dossier_only", "fixture_only", "planning_only", "environment_dependent"}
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
    assert isinstance(w["exit_evidence"], list) and w["exit_evidence"], (w["id"], "no exit evidence")
    assert isinstance(w["owner_role"], str) and w["owner_role"], (w["id"], "no owner")
    est = w["estimate_days"]
    assert est is None or (isinstance(est, list) and len(est) == 2 and all(isinstance(x, int) for x in est)), (w["id"], est)
    assert isinstance(w["blocking_decisions"], list), w["id"]
    for d in w["blocking_decisions"]:
        assert re.match(r"^(DEC-\d{2}|ADR-(RED|DD)-\d{3}|DD-\d{3})$", d), (w["id"], d)
    for p in w["parent_wps"]:
        assert p in master_ids, ("unknown parent WP", w["id"], p)
    assert not forbidden.search(w["status"]), (w["id"], "unsourced completion claim", w["status"])

# no native-sandbox evidence => evidence-chain WP cannot claim release readiness
verified = root / "tests/results/verified_execution.json"
if not verified.exists():
    chain = [w for w in wps if w["id"] == "P1-03"]
    assert chain and "release_gate_blocked" in chain[0]["status"], "evidence chain status inconsistent with missing evidence"
    assert all(not g["achieved"] for g in idx["gates"]), "gate achieved without verified execution"

# gates may be achieved only with a separate, explicit evidence file
md_gates = set(re.findall(r"G-P1-\d", md))
assert md_gates == {g["id"] for g in idx["gates"]}, "gate id mismatch"
required_p0 = {f"RED-DD-{i:03d}" for i in range(1, 11)} | {f"RED-BD-{i:03d}" for i in range(19, 27)}
for g in idx["gates"]:
    if not g["achieved"]:
        continue
    ev = g.get("evidence_file")
    assert ev, (g["id"], "achieved without evidence file")
    path = root / ev
    assert path.exists(), (g["id"], "evidence file missing", ev)
    proof = json.loads(path.read_text(encoding="utf8"))
    assert proof.get("gate") == g["id"] and proof.get("state") == "passed", (g["id"], "evidence not passed")
    if g["id"] in ("G-P1-1", "G-P1-2", "G-P1-4"):
        assert verified.exists(), (g["id"], "signed/decision/evidence gate needs verified execution")
        data = json.loads(verified.read_text(encoding="utf8"))
        assert data.get("code_sha") and data.get("linux_sandbox_digest") and data.get("signed_adr_approvals"), g["id"]
        assert all(data.get("cases", {}).get(t, {}).get("state") == "passed" for t in required_p0), g["id"]

print(f"OK: {len(wps)} P1 work packages, {len(idx['gates'])} gates; ids/parents/decisions consistent; no unsourced completion claims")
