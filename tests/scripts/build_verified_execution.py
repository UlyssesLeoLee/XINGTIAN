#!/usr/bin/env python3
"""Build verified execution evidence with a fail-closed promotion gate.

CRITICAL INVARIANT — READ BEFORE EDITING:
    此工具绝不伪造沙箱执行证据：它不会自行推断、升级或把任何用例写成 passed。
    正式文件 tests/results/verified_execution.json 只能由真实 CI 运行产生，
    必须由 CI 提供真实的 code_sha / linux_sandbox_digest / signed_adr_approvals，
    以及一份所有 P0 用例确实 passed 的真实执行结果产物；任何缺项都会拒绝提升。

    This tool NEVER fabricates, infers or upgrades sandbox execution evidence,
    and NEVER writes state="passed" on its own.  --stage (the default) records
    only what is actually observable in this workspace: all P0 cases become
    "not_available" and the immutable evidence fields are null.  Staging is
    documentation, never authorization, and the release gate stays BLOCKED.

    --promote is the ONLY path to the formal file, and it requires genuine
    inputs supplied by a real CI run (CLI flags or environment variables) plus
    a real P0 results artifact.  Any missing input aborts with a non-zero exit
    code and leaves the formal file untouched.
"""
from __future__ import annotations

import argparse
import datetime as _dt
import hashlib
import json
import os
import pathlib
import subprocess
import sys
import uuid

ROOT = pathlib.Path(__file__).resolve().parents[2]
RESULTS_DIR = ROOT / "tests" / "results"
STAGING_PATH = RESULTS_DIR / "verified_execution.staging.json"
FORMAL_PATH = RESULTS_DIR / "verified_execution.json"

# P0 scope enforced by tests/scripts/release_gate.py.
P0_IDS = (
    [f"RED-DD-{i:03d}" for i in range(1, 11)]
    + [f"RED-BD-{i:03d}" for i in range(19, 27)]
)

ENV_CODE_SHA = "VERIFIED_CODE_SHA"
ENV_SANDBOX_DIGEST = "VERIFIED_LINUX_SANDBOX_DIGEST"
ENV_ADR_APPROVALS = "VERIFIED_SIGNED_ADR_APPROVALS"
ENV_CASES_FILE = "VERIFIED_P0_CASES_FILE"

OUTPUT_ARTIFACTS = {
    "verified_execution.staging.json",
    "verified_execution.json",
}


def _utc_now() -> str:
    return (
        _dt.datetime.now(_dt.timezone.utc)
        .isoformat(timespec="seconds")
        .replace("+00:00", "Z")
    )


def _new_run_id() -> str:
    stamp = _dt.datetime.now(_dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    return f"verified-{stamp}-{uuid.uuid4().hex[:12]}"


def _git_code_sha() -> str | None:
    """Real commit SHA from git, or None (never a fabricated value)."""
    try:
        proc = subprocess.run(
            ["git", "-C", str(ROOT), "rev-parse", "HEAD"],
            check=True,
            capture_output=True,
            text=True,
            timeout=15,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    sha = proc.stdout.strip()
    return sha if len(sha) == 40 else None


def _discover_artifacts() -> list[pathlib.Path]:
    """Only real, on-disk artifacts are considered."""
    found: list[pathlib.Path] = []
    for base in (ROOT / "evidence", RESULTS_DIR):
        if not base.is_dir():
            continue
        for path in sorted(base.glob("*.json")):
            if path.name in OUTPUT_ARTIFACTS:
                continue
            found.append(path)
    return found


def _environment_digest(artifacts: list[pathlib.Path]) -> str:
    """Digest over the real artifacts observed; informational, not authorization."""
    digest = hashlib.sha256()
    for path in artifacts:
        digest.update(path.relative_to(ROOT).as_posix().encode("utf-8"))
        digest.update(b"\0")
        try:
            digest.update(path.read_bytes())
        except OSError:
            digest.update(b"<unreadable>")
        digest.update(b"\0")
    return "sha256:" + digest.hexdigest()


def _reference_evidence(artifacts: list[pathlib.Path]) -> str:
    """Point to a real artifact that documents the current (absent) sandbox state."""
    for path in artifacts:
        if path.parent.name == "evidence" and path.name.startswith("execution"):
            return path.relative_to(ROOT).as_posix()
    if artifacts:
        return artifacts[0].relative_to(ROOT).as_posix()
    return "unavailable: no real artifact discovered"


def _build_staging() -> dict:
    artifacts = _discover_artifacts()
    reference = _reference_evidence(artifacts)
    cases = {
        case_id: {
            "state": "not_available",
            "evidence": reference,
            "executed_at": None,
        }
        for case_id in P0_IDS
    }
    return {
        "run_id": _new_run_id(),
        "code_sha": _git_code_sha(),
        "linux_sandbox_digest": None,
        "environment_digest": _environment_digest(artifacts),
        "signed_adr_approvals": None,
        "cases": cases,
    }


def cmd_stage() -> int:
    data = _build_staging()
    states = {entry["state"] for entry in data["cases"].values()}
    if states != {"not_available"}:
        print(
            "INTERNAL ERROR: staging must mark every P0 case not_available",
            file=sys.stderr,
        )
        return 3

    RESULTS_DIR.mkdir(parents=True, exist_ok=True)
    STAGING_PATH.write_text(
        json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"STAGED: {STAGING_PATH.relative_to(ROOT).as_posix()}")
    print(f"  run_id={data['run_id']} code_sha={data['code_sha'] or 'null'}")
    print(
        f"  P0 cases={len(data['cases'])} states={sorted(states)} "
        "(no case is passed)"
    )
    print(
        "  linux_sandbox_digest=null, signed_adr_approvals=null "
        "(no genuine sandbox/ADR evidence)"
    )
    print("  NOTE: staging is documentation only; release gate stays BLOCKED.")
    return 0


def _load_ci_cases(raw_path: str) -> tuple[dict | None, list[str]]:
    """Load a real CI-produced P0 results artifact; never synthesize one."""
    path = pathlib.Path(raw_path)
    if not path.is_absolute():
        path = ROOT / path
    if not path.is_file():
        return None, [f"CI P0 cases file not found: {raw_path}"]
    try:
        doc = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return None, [f"cannot parse CI P0 cases file {raw_path}: {exc}"]

    cases = doc.get("cases") if isinstance(doc, dict) else None
    if not isinstance(cases, dict):
        return None, [f"CI P0 cases file {raw_path} has no 'cases' object"]

    errors: list[str] = []
    normalized: dict[str, dict] = {}
    for case_id in P0_IDS:
        entry = cases.get(case_id)
        if not isinstance(entry, dict):
            errors.append(f"{case_id}: missing case entry")
            continue
        state = entry.get("state")
        evidence = entry.get("evidence")
        executed_at = entry.get("executed_at")
        if state != "passed":
            errors.append(f"{case_id}: state={state!r}, required 'passed'")
        if not isinstance(evidence, str) or not evidence.strip():
            errors.append(f"{case_id}: missing real evidence path")
        if not isinstance(executed_at, str) or not executed_at.strip():
            errors.append(f"{case_id}: missing executed_at")
        normalized[case_id] = {
            "state": state,
            "evidence": evidence,
            "executed_at": executed_at,
        }
    if errors:
        return None, errors
    return normalized, []


def cmd_promote(args: argparse.Namespace) -> int:
    reasons: list[str] = []

    code_sha = (args.code_sha or os.environ.get(ENV_CODE_SHA) or "").strip()
    if not code_sha:
        reasons.append(f"missing code_sha (use --code-sha or {ENV_CODE_SHA})")

    sandbox = (
        args.linux_sandbox_digest
        or os.environ.get(ENV_SANDBOX_DIGEST)
        or ""
    ).strip()
    if not sandbox:
        reasons.append(
            f"missing linux_sandbox_digest "
            f"(use --linux-sandbox-digest or {ENV_SANDBOX_DIGEST})"
        )

    adr = (
        args.signed_adr_approvals
        or os.environ.get(ENV_ADR_APPROVALS)
        or ""
    ).strip()
    if not adr:
        reasons.append(
            f"missing signed_adr_approvals "
            f"(use --signed-adr-approvals or {ENV_ADR_APPROVALS})"
        )

    cases_file = (
        args.cases_file or os.environ.get(ENV_CASES_FILE) or ""
    ).strip()
    normalized: dict | None = None
    if not cases_file:
        reasons.append(
            f"missing CI P0 cases file (use --cases-file or {ENV_CASES_FILE}); "
            "refusing to invent passed states"
        )
    else:
        normalized, case_errors = _load_ci_cases(cases_file)
        reasons.extend(case_errors)

    if reasons:
        print("PROMOTION REJECTED — fail-closed; nothing written:")
        for reason in reasons:
            print(f"  - {reason}")
        print("The formal verified_execution.json was NOT created or modified.")
        print("Only a real Linux CI run producing genuine evidence may promote.")
        return 2

    formal = {
        "run_id": _new_run_id(),
        "code_sha": code_sha,
        "linux_sandbox_digest": sandbox,
        "environment_digest": _environment_digest(_discover_artifacts()),
        "signed_adr_approvals": adr,
        "cases": normalized,
    }
    RESULTS_DIR.mkdir(parents=True, exist_ok=True)
    FORMAL_PATH.write_text(
        json.dumps(formal, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(
        f"PROMOTED: {FORMAL_PATH.relative_to(ROOT).as_posix()} "
        f"(all {len(P0_IDS)} P0 passed, genuine CI evidence supplied)"
    )
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Build staged or promoted verified execution evidence."
    )
    parser.add_argument(
        "--stage",
        action="store_true",
        help="build the staging file with all P0 cases not_available (default)",
    )
    parser.add_argument(
        "--promote",
        action="store_true",
        help="promote to the formal file; requires genuine CI evidence, fail-closed",
    )
    parser.add_argument("--code-sha", default=None, help=f"or env {ENV_CODE_SHA}")
    parser.add_argument(
        "--linux-sandbox-digest",
        default=None,
        help=f"or env {ENV_SANDBOX_DIGEST}",
    )
    parser.add_argument(
        "--signed-adr-approvals",
        default=None,
        help=f"or env {ENV_ADR_APPROVALS}",
    )
    parser.add_argument(
        "--cases-file",
        default=None,
        help=f"CI-produced JSON with all P0 cases passed; or env {ENV_CASES_FILE}",
    )
    args = parser.parse_args(argv)

    if args.promote and args.stage:
        print("ERROR: --stage and --promote are mutually exclusive", file=sys.stderr)
        return 2
    if args.promote:
        return cmd_promote(args)
    return cmd_stage()


if __name__ == "__main__":
    sys.exit(main())
