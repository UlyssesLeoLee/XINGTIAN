#!/usr/bin/env python3
"""Fail-closed release gate; requires evidence written by actual CI, never infers pass from docs.

Exit code 0 is returned ONLY when every strict schema, immutable SHA, non-placeholder digest,
signed ADR reference, and on-disk P0 case evidence check passes. Any negative sample, missing
file, non-git root (without an explicit expected SHA), or malformed field returns rc=4 with
machine-readable reasons. Synthetic fixture tests passing only prove script logic and are
never release evidence.
"""
from __future__ import annotations

import argparse
import json
import pathlib
import re
import subprocess
import sys
from typing import Any

ROOT = pathlib.Path(__file__).resolve().parents[2]
SCHEMA_PATH = ROOT / "schemas" / "verified_execution.schema.json"
EVIDENCE_REL = "tests/results/verified_execution.json"

P0_IDS = tuple(
    [f"RED-DD-{i:03d}" for i in range(1, 11)]
    + [f"RED-BD-{i:03d}" for i in range(19, 27)]
)
# Mirrors schemas/verified_execution.schema.json required list; cross-checked with schema below.
REQUIRED_FIELDS = (
    "run_id",
    "code_sha",
    "linux_sandbox_digest",
    "environment_digest",
    "signed_adr_approvals",
    "cases",
)
CASE_REQUIRED_FIELDS = ("state", "evidence", "executed_at")

CODE_SHA_RE = re.compile(r"^[0-9a-fA-F]{40}$")
DIGEST64_RE = re.compile(r"^[0-9a-fA-F]{64}$")
TIMESTAMP_RE = re.compile(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}")

PLACEHOLDER_STRINGS = frozenset(
    {
        "",
        "ok",
        "okay",
        "pending",
        "todo",
        "tbd",
        "test",
        "testing",
        "none",
        "null",
        "n/a",
        "na",
        "yes",
        "no",
        "true",
        "false",
        "pass",
        "passed",
        "approve",
        "approved",
        "signed",
        "signature",
        "fake",
        "dummy",
        "placeholder",
        "changeme",
        "unknown",
        "unavailable",
        "not_available",
        "draft",
    }
)

SYNTHETIC_NOTE = (
    "Synthetic fixture tests passing only prove script logic; they are never release evidence. "
    "合成 fixture 测试通过只证明脚本逻辑，非出关证据。"
)


def _is_placeholder(value: Any) -> bool:
    if not isinstance(value, str):
        return True
    stripped = value.strip()
    lowered = stripped.lower()
    if lowered in PLACEHOLDER_STRINGS:
        return True
    if stripped and all(ch in "_-. \t" for ch in stripped):
        return True
    if "draft_pending" in lowered or "placeholder" in lowered:
        return True
    return False


def _is_valid_digest(value: Any) -> bool:
    if not isinstance(value, str) or not DIGEST64_RE.fullmatch(value):
        return False
    # Reject degenerate repeated-nibble digests such as "0"*64 or "a"*64.
    return len(set(value.lower())) > 1


def _resolve_inside_root(root: pathlib.Path, raw: str) -> pathlib.Path | None:
    if not isinstance(raw, str) or not raw.strip() or "\x00" in raw:
        return None
    candidate_path = pathlib.Path(raw)
    candidate = (
        candidate_path.resolve()
        if candidate_path.is_absolute()
        else (root / candidate_path).resolve()
    )
    try:
        candidate.relative_to(root)
    except ValueError:
        return None
    return candidate


def _git_head_sha(root: pathlib.Path) -> str | None:
    try:
        proc = subprocess.run(
            ["git", "-C", str(root), "rev-parse", "HEAD"],
            capture_output=True,
            text=True,
            timeout=15,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if proc.returncode != 0:
        return None
    sha = proc.stdout.strip()
    return sha if CODE_SHA_RE.fullmatch(sha) else None


def _check_signed_adr_file(root: pathlib.Path, raw_rel: str) -> str | None:
    path = _resolve_inside_root(root, raw_rel)
    if path is None:
        return f"signed_adr_approvals ADR path escapes --root (directory traversal rejected): {raw_rel}"
    if not path.is_file():
        return f"signed_adr_approvals ADR file does not exist under root: {raw_rel}"
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError as exc:
        return f"signed_adr_approvals ADR file unreadable: {raw_rel} ({exc})"
    if "DRAFT_PENDING" in text or "签署栏（留空）" in text:
        return f"signed_adr_approvals ADR file is still DRAFT_PENDING/unsigned: {raw_rel}"
    for line in text.splitlines():
        if ("签署" in line or "日期" in line) and re.search(r"_{3,}", line):
            return f"signed_adr_approvals ADR file has a blank signature/date line: {raw_rel}"
    return None


def _check_approvals(root: pathlib.Path, value: Any, reasons: list[str]) -> None:
    if isinstance(value, str):
        if _is_placeholder(value):
            reasons.append("signed_adr_approvals is empty or a placeholder approval string")
            return
        items = [value]
    elif isinstance(value, list):
        if not value:
            reasons.append("signed_adr_approvals approval list is empty")
            return
        for idx, item in enumerate(value):
            if _is_placeholder(item):
                reasons.append(f"signed_adr_approvals[{idx}] is empty or placeholder")
        items = [item for item in value if isinstance(item, str) and not _is_placeholder(item)]
    else:
        reasons.append("signed_adr_approvals must be a non-placeholder string (or string list)")
        return

    ref_pattern = re.compile(
        r"[A-Za-z0-9_.\-/\\]+\.(?:md|json|txt|log)|ADR-[A-Z]+-\d{3}|DEC-\d{2}"
    )
    refs: list[str] = []
    for item in items:
        refs.extend(ref_pattern.findall(item))
        if not ref_pattern.search(item):
            # Allow a bare relative record filename (e.g. approvals-123.json without dirs handled above).
            resolved_direct = _resolve_inside_root(root, item.strip())
            if resolved_direct is not None and resolved_direct.is_file():
                refs.append(item.strip())

    if not refs:
        reasons.append(
            "signed_adr_approvals has no verifiable ADR path/ID or approval record file reference"
        )
        return

    seen: set[str] = set()
    for ref in refs:
        if ref in seen:
            continue
        seen.add(ref)
        if ref.endswith(".md") or "/" in ref or "\\" in ref:
            if ref.endswith(".md"):
                err = _check_signed_adr_file(root, ref)
                if err:
                    reasons.append(err)
            else:
                target = _resolve_inside_root(root, ref)
                if target is None or not target.is_file():
                    reasons.append(f"signed_adr_approvals record file missing under root: {ref}")
            continue
        # Bare ADR/DEC identifier: resolve to matching files under root/docs/adr or docs/assessment.
        matches: list[pathlib.Path] = []
        for folder in ("docs/adr", "docs/assessment"):
            directory = root / folder
            if directory.is_dir():
                matches.extend(sorted(directory.glob(f"{ref}*.md")))
        if not matches:
            reasons.append(f"signed_adr_approvals references {ref} but no matching file exists under root")
            continue
        for match in matches:
            rel_match = match.relative_to(root).as_posix()
            err = _check_signed_adr_file(root, rel_match)
            if err:
                reasons.append(err)


def _load_schema() -> dict:
    try:
        return json.loads(SCHEMA_PATH.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def evaluate_gate(
    root: str | pathlib.Path,
    expected_sha: str | None = None,
) -> tuple[int, dict]:
    """Pure evaluation of the release gate under `root`; returns (rc, report). Never writes files."""
    root_path = pathlib.Path(root).resolve()
    reasons: list[str] = []

    resolved_expected: str | None
    if expected_sha is None:
        resolved_expected = _git_head_sha(root_path)
        if resolved_expected is None:
            reasons.append(
                f"cannot resolve git HEAD under --root ({root_path}); "
                "non-git root without --expected-code-sha is fail-closed BLOCKED"
            )
    else:
        resolved_expected = expected_sha.strip()
        if not CODE_SHA_RE.fullmatch(resolved_expected):
            reasons.append("--expected-code-sha must be a 40-character hexadecimal git SHA")
            resolved_expected = None

    schema = _load_schema()
    schema_required = schema.get("required") if isinstance(schema, dict) else None
    required_fields = list(
        dict.fromkeys(
            list(schema_required if isinstance(schema_required, list) else [])
            + list(REQUIRED_FIELDS)
        )
    )
    schema_props = schema.get("properties") if isinstance(schema, dict) else None

    file = root_path / EVIDENCE_REL
    data: dict | None = None
    if not file.is_file():
        reasons.append("no verified_execution.json from actual native Linux sandbox test run")
    else:
        try:
            parsed = json.loads(file.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            reasons.append(f"verified_execution.json is not valid JSON: {exc}")
            parsed = None
        if parsed is not None and not isinstance(parsed, dict):
            reasons.append("verified_execution.json top-level JSON value must be an object")
        else:
            data = parsed

    code_sha_value: Any = None
    if data is not None:
        missing_fields = [f for f in required_fields if f not in data]
        if missing_fields:
            reasons.append("missing schema required fields: " + ", ".join(missing_fields))

        if isinstance(schema_props, dict):
            extra_fields = sorted(set(data.keys()) - set(schema_props.keys()))
            if extra_fields:
                reasons.append("additionalProperties rejected by schema: " + ", ".join(extra_fields))

        run_id = data.get("run_id")
        if "run_id" in data and _is_placeholder(run_id):
            reasons.append("run_id is empty or a placeholder value")

        if "code_sha" in data:
            code_sha_value = data.get("code_sha")
            if not isinstance(code_sha_value, str) or not CODE_SHA_RE.fullmatch(code_sha_value):
                reasons.append("code_sha must be a 40-character hexadecimal git commit SHA")
            elif resolved_expected is not None and code_sha_value.lower() != resolved_expected.lower():
                reasons.append(
                    f"code_sha mismatch: evidence code_sha={code_sha_value} != expected HEAD sha={resolved_expected}"
                )

        for digest_field in ("environment_digest", "linux_sandbox_digest"):
            if digest_field not in data:
                continue
            digest_value = data.get(digest_field)
            if _is_placeholder(digest_value):
                reasons.append(f"{digest_field} is a placeholder string (rejected)")
            elif not _is_valid_digest(digest_value):
                reasons.append(f"{digest_field} must be a 64-character hexadecimal digest (non-zero/non-degenerate)")

        if "signed_adr_approvals" in data:
            _check_approvals(root_path, data.get("signed_adr_approvals"), reasons)

        if "cases" in data:
            cases = data.get("cases")
            if not isinstance(cases, dict):
                reasons.append("cases must be a JSON object keyed by P0 test ID")
            else:
                for cid in P0_IDS:
                    entry = cases.get(cid)
                    if not isinstance(entry, dict):
                        reasons.append(f"P0 case {cid} missing or not an object")
                        continue
                    missing_case_keys = [k for k in CASE_REQUIRED_FIELDS if k not in entry]
                    if missing_case_keys:
                        reasons.append(
                            f"P0 case {cid} missing required fields: {', '.join(missing_case_keys)}"
                        )
                        continue
                    if entry.get("state") != "passed":
                        reasons.append(f"P0 case {cid} state={entry.get('state')!r}, required 'passed'")
                    evidence_ref = entry.get("evidence")
                    if _is_placeholder(evidence_ref):
                        reasons.append(f"P0 case {cid} evidence reference is empty or placeholder")
                    else:
                        evidence_path = _resolve_inside_root(root_path, evidence_ref)
                        if evidence_path is None or not evidence_path.is_file():
                            reasons.append(
                                f"P0 case {cid} evidence file missing under root or outside root: {evidence_ref}"
                            )
                    executed_at = entry.get("executed_at")
                    if (
                        _is_placeholder(executed_at)
                        or not isinstance(executed_at, str)
                        or not TIMESTAMP_RE.search(executed_at)
                    ):
                        reasons.append(f"P0 case {cid} executed_at is missing or placeholder timestamp")

    rc = 0 if not reasons else 4
    report = {
        "gate": "release_gate",
        "verdict": "PASS" if rc == 0 else "BLOCKED",
        "rc": rc,
        "root": str(root_path),
        "expected_code_sha": resolved_expected,
        "code_sha": code_sha_value if isinstance(code_sha_value, str) else None,
        "evidence_file": EVIDENCE_REL,
        "reasons": reasons,
        "note": SYNTHETIC_NOTE,
        "human_review_boundary": (
            "Even rc=0 only means P0 evidence metadata checks passed; human security review "
            "and performance gate remain independent."
        ),
    }
    return rc, report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Fail-closed P0 release evidence gate.")
    parser.add_argument(
        "--root",
        default=str(ROOT),
        help="Repository/evidence root directory (defaults to repository root of this script).",
    )
    parser.add_argument(
        "--expected-code-sha",
        default=None,
        help="Expected HEAD SHA override (test injection only; default: git rev-parse HEAD in --root).",
    )
    args = parser.parse_args(argv)

    rc, report = evaluate_gate(args.root, args.expected_code_sha)
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if rc != 0:
        print("BLOCKED: release gate rc=4; reasons:")
        for reason in report["reasons"]:
            print(f"  - {reason}")
        print(report["note"])
    else:
        print("P0 evidence metadata complete; human security review and performance gate remain independent.")
        print(report["note"])
    return rc


if __name__ == "__main__":
    sys.exit(main())
