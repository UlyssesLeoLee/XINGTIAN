#!/usr/bin/env python3
"""Offline WBS consistency gate. Never marks a work package complete from docs alone."""
import json, pathlib, sys, re

root = pathlib.Path(__file__).resolve().parents[2]
wbs_path = root / "docs/WBS_v1.0.md"
idx_path = root / "tests/results/wbs_index.json"
registry = json.loads((root / "tests/results/test_registry.json").read_text(encoding="utf8"))
idx = json.loads(idx_path.read_text(encoding="utf8"))
md = wbs_path.read_text(encoding="utf8")

# stable document identity
assert idx["document_id"] == "AIPWE-WBS-001", "WBS id drift"
assert idx["version"] == "1.0.0"

wps = idx["work_packages"]
ids = [w["id"] for w in wps]
assert len(ids) == len(set(ids)), "duplicate WP ids"
assert len(wps) >= 40, "WBS unexpectedly small"

# every WP defined in markdown tree must be in index and vice versa
md_ids = set(re.findall(r"WP-[1-8]\.\d{2}", md))
idx_ids = set(ids)
assert md_ids == idx_ids, f"WP id mismatch md={sorted(md_ids-idx_ids)} idx={sorted(idx_ids-md_ids)}"

# every blocking decision id referenced must exist in design registry controls or DEC/ADR ranges
known = {c["id"] for c in registry["design_controls"]}
for w in wps:
    assert isinstance(w["blocking_decisions"], list), w["id"]
    for d in w["blocking_decisions"]:
        assert re.match(r"^(DEC-\d{2}|ADR-(RED|DD)-\d{3}|DD-\d{3})$", d), (w["id"], d)

# no status string may claim production/browser/security completion
forbidden = ("production_ready", "public_internet_enabled", "security_approved", "chromium_compatible")
for w in wps:
    for token in forbidden:
        assert token not in w["status"], (w["id"], token)
assert idx["status_semantics"] and "NOT" in idx["status_semantics"]

# evidence honesty: no verified_execution.json => the evidence-chain WP must stay blocked
verified = root / "tests/results/verified_execution.json"
if not verified.exists():
    gating = [w for w in wps if w["id"] == "WP-7.06"]
    assert gating and "release_gate_blocked" in gating[0]["status"], "gate status inconsistent with missing evidence"

# milestones must not claim AC-01..AC-04 achieved without evidence
for m in idx["milestones"]:
    if m["gate"] in ("AC-01", "AC-02", "AC-03", "AC-04"):
        assert m["achieved"] is False, m

print(f"OK: {len(wps)} work packages, {len(idx['milestones'])} milestones, ids consistent with WBS md; no unsourced completion claims")
