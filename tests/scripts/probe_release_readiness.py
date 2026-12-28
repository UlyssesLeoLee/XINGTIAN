#!/usr/bin/env python3
"""只读放行就绪探针（P9-09）。

严格只读、绝不生成或改写 tests/results/verified_execution.json、绝不把任何用例写成
passed、绝不代签任何 ADR/DEC/LICENSE；退出码 4 表示 BLOCKED（与 release_gate.py 一致）。
本脚本只把真实阻塞原因转化为可逐项核验、可复现的检查项，不是放行证据。
"""
from __future__ import annotations

import datetime as _dt
import json
import os
import pathlib
import platform
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
TEST_DESIGN = ROOT / "docs" / "design" / "Test_Design_UT_IT_ST_v1.0.md"
FORMAL_EVIDENCE = ROOT / "tests" / "results" / "verified_execution.json"
RELEASE_GATE = ROOT / "tests" / "scripts" / "release_gate.py"
SECURITY_GATE = ROOT / "tests" / "scripts" / "run_native_security_gate.sh"
PERF_GATE = ROOT / "tests" / "scripts" / "run_native_perf_gate.sh"
LICENSE_FILE = ROOT / "LICENSE"
CARGO_TOML = ROOT / "Cargo.toml"
DEC_02_03 = ROOT / "docs" / "assessment" / "DEC-02-03-poc-protocol.md"
HINT = "evidence/release_readiness_2026-12-28.md"

P0_IDS = (
    [f"RED-DD-{i:03d}" for i in range(1, 11)]
    + [f"RED-BD-{i:03d}" for i in range(19, 27)]
)
IMMUTABLE_FIELDS = ("code_sha", "linux_sandbox_digest", "signed_adr_approvals")
UNSIGNED_MARKERS = ("DRAFT_PENDING_SIGNATURE", "签署栏（留空）")


def _utc_now() -> str:
    return (
        _dt.datetime.now(_dt.timezone.utc)
        .isoformat(timespec="seconds")
        .replace("+00:00", "Z")
    )


def _read_text(path: pathlib.Path) -> str | None:
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None


def _git_code_sha() -> str | None:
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
    return sha or None


def _rel(path: pathlib.Path) -> str:
    return path.relative_to(ROOT).as_posix()


def _detect_platform() -> dict:
    system = platform.system()
    machine = platform.machine()
    release_lower = platform.release().lower()
    env = {k.upper(): v for k, v in os.environ.items()}
    msys_or_cygwin = (
        any(tag in (system.lower() + " " + release_lower) for tag in ("msys", "cygwin", "mingw"))
        or "MSYS" in env
        or "MSYSTEM" in env
        or "CYGWIN" in env
        or "MINGW_PREFIX" in env
    )
    is_native_linux = (
        system == "Linux"
        and "microsoft" not in release_lower
        and not msys_or_cygwin
    )
    return {
        "system": system,
        "machine": machine,
        "is_native_linux": is_native_linux,
    }


def _parse_p0_cases() -> dict:
    text = _read_text(TEST_DESIGN) or ""
    rows: dict[str, list[str]] = {}
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped.startswith("|"):
            continue
        cells = [c.strip() for c in stripped.strip("|").split("|")]
        for case_id in P0_IDS:
            if cells and cells[0].strip("`") == case_id:
                rows[case_id] = cells
                break

    cases: dict[str, dict] = {}
    for case_id in P0_IDS:
        cells = rows.get(case_id)
        if cells and len(cells) >= 6:
            title = cells[2]
            implementation_status = cells[4]
            execution_status = cells[5]
        else:
            title = None
            implementation_status = None
            execution_status = None
        ready = (
            implementation_status not in ("待实现", None)
            and execution_status not in ("未执行", None)
        )
        cases[case_id] = {
            "title": title,
            "implementation_status": implementation_status,
            "execution_status": execution_status,
            "ready_for_real_sandbox": ready,
        }

    ready_count = sum(1 for c in cases.values() if c["ready_for_real_sandbox"])
    return {
        "source": _rel(TEST_DESIGN),
        "total": len(P0_IDS),
        "ready_count": ready_count,
        "blocked_count": len(P0_IDS) - ready_count,
        "cases": cases,
    }


def _run_release_gate() -> int:
    python = "python3"
    try:
        proc = subprocess.run(
            [python, str(RELEASE_GATE)],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
            timeout=60,
        )
        return proc.returncode
    except (OSError, subprocess.SubprocessError):
        proc = subprocess.run(
            [sys.executable, str(RELEASE_GATE)],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
            timeout=60,
        )
        return proc.returncode


def _formal_evidence(p0_cases: dict) -> dict:
    exists = FORMAL_EVIDENCE.is_file()
    release_gate_rc = _run_release_gate()
    cases_passed_count = 0
    immutable_fields_present = False
    if exists:
        text = _read_text(FORMAL_EVIDENCE)
        try:
            data = json.loads(text or "{}")
        except (ValueError, TypeError):
            data = {}
        if isinstance(data, dict):
            case_map = data.get("cases")
            if isinstance(case_map, dict):
                cases_passed_count = sum(
                    1
                    for cid in P0_IDS
                    if isinstance(case_map.get(cid), dict)
                    and case_map[cid].get("state") == "passed"
                )
            immutable_fields_present = all(
                isinstance(data.get(field), str) and bool(data[field].strip())
                for field in IMMUTABLE_FIELDS
            )
    return {
        "exists": exists,
        "release_gate_rc": release_gate_rc,
        "cases_passed_count": cases_passed_count,
        "immutable_fields_present": immutable_fields_present,
    }


def _native_gates() -> dict:
    security_text = _read_text(SECURITY_GATE) or ""
    perf_text = _read_text(PERF_GATE) or ""
    return {
        "security_gate_blocked_declared": "BLOCKED" in security_text,
        "perf_gate_blocked_declared": "BLOCKED" in perf_text,
    }


def _signatures() -> dict:
    unsigned_files: list[str] = []
    adr_unsigned_count = 0
    for folder in ("docs/adr", "docs/assessment"):
        for path in sorted((ROOT / folder).glob("*.md")):
            text = _read_text(path) or ""
            if any(marker in text for marker in UNSIGNED_MARKERS):
                unsigned_files.append(_rel(path))
                if folder == "docs/adr":
                    adr_unsigned_count += 1
    return {
        "unsigned_files": unsigned_files,
        "unsigned_count": len(unsigned_files),
        "adr_unsigned_count": adr_unsigned_count,
        "adr_dec_signed": len(unsigned_files) == 0,
    }


def _license_decision() -> dict:
    license_text = _read_text(LICENSE_FILE) or ""
    cargo_text = _read_text(CARGO_TOML) or ""
    license_file_spdx = "MIT" if "MIT License" in license_text else None
    match = re.search(r'^\s*license\s*=\s*"([^"]+)"', cargo_text, re.MULTILINE)
    cargo_license = match.group(1) if match else None
    return {
        "license_file_spdx": license_file_spdx,
        "cargo_license": cargo_license,
        "consistent": bool(license_file_spdx and license_file_spdx == cargo_license),
    }


def _blocking_reasons(
    p0_cases: dict,
    formal: dict,
    plat: dict,
    native: dict,
    signatures: dict,
    license_decision: dict,
) -> list[str]:
    reasons: list[str] = []
    if not formal["exists"]:
        reasons.append("no formal verified_execution.json")
    elif (
        formal["release_gate_rc"] != 0
        or formal["cases_passed_count"] < p0_cases["total"]
        or not formal["immutable_fields_present"]
    ):
        reasons.append(
            "formal verified_execution.json insufficient: "
            f"{formal['cases_passed_count']}/{p0_cases['total']} P0 passed, "
            f"immutable_fields_present={formal['immutable_fields_present']}, "
            f"release_gate_rc={formal['release_gate_rc']}"
        )
    if p0_cases["blocked_count"]:
        reasons.append(
            f"{p0_cases['blocked_count']} of {p0_cases['total']} P0 cases still 待实现/未执行"
        )
    if not plat["is_native_linux"]:
        reasons.append(
            "not native Linux (no real Linux sandbox; Docker daemon not running, wsl.exe blocked)"
        )
    dec_text = _read_text(DEC_02_03) or ""
    if "未冻结前不得实现真实 DOM/JS/布局" in dec_text:
        reasons.append("DEC-02/03 not frozen/signed; real DOM/JS/layout implementation prohibited")
    if signatures["unsigned_count"]:
        reasons.append(
            f"{signatures['unsigned_count']} unsigned ADR/DEC drafts or assessment docs "
            f"({signatures['adr_unsigned_count']} in docs/adr, "
            f"{signatures['unsigned_count'] - signatures['adr_unsigned_count']} in docs/assessment)"
        )
    if not license_decision["consistent"]:
        reasons.append("LICENSE vs Cargo.toml mismatch (MIT vs MIT OR Apache-2.0); owner decision pending")
    if native["security_gate_blocked_declared"] or native["perf_gate_blocked_declared"]:
        reasons.append("native gates declare BLOCKED (renderer, network broker, persistence not implemented)")
    return reasons


def main() -> int:
    p0_cases = _parse_p0_cases()
    formal = _formal_evidence(p0_cases)
    plat = _detect_platform()
    native = _native_gates()
    signatures = _signatures()
    license_decision = _license_decision()
    reasons = _blocking_reasons(p0_cases, formal, plat, native, signatures, license_decision)

    report = {
        "probe": "release_readiness",
        "generated_at_utc": _utc_now(),
        "code_sha": _git_code_sha(),
        "platform": plat,
        "p0_cases": p0_cases,
        "formal_evidence": formal,
        "native_gates": native,
        "signatures": signatures,
        "license_decision": license_decision,
        "blocking_reasons": reasons,
        "verdict": "BLOCKED",
        "hint": HINT,
    }
    print(json.dumps(report, indent=2, ensure_ascii=False))
    print()
    print("放行就绪只读探针摘要：verdict=BLOCKED（rc=4），真实阻塞原因如下：")
    for idx, reason in enumerate(reasons, 1):
        print(f"  {idx}. {reason}")
    print(f"详细逐项核验清单见 {HINT}；探针不生成 passed、不代签、不改变任何门禁状态。")
    return 4


if __name__ == "__main__":
    sys.exit(main())
