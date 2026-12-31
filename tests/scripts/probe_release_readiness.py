#!/usr/bin/env python3
"""只读放行就绪探针（P9-09，P17-04b 修正扫描口径与恒 BLOCKED 硬编码）。

严格只读、绝不生成或改写 tests/results/verified_execution.json、绝不把任何用例写成
passed、绝不代签任何 ADR/DEC/LICENSE；退出码 4 表示 BLOCKED（与 release_gate.py 一致）。
本脚本只把真实阻塞原因转化为可逐项核验、可复现的检查项，不是放行证据。
verdict 与退出码由 compute_readiness() 按实际条件计算：真条件未满足时仍为 BLOCKED/rc=4。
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
RELEASE_GATE_SCRIPT = pathlib.Path(__file__).resolve().parent / "release_gate.py"
HINT = "evidence/release_readiness_2026-12-28.md"

P0_IDS = (
    [f"RED-DD-{i:03d}" for i in range(1, 11)]
    + [f"RED-BD-{i:03d}" for i in range(19, 27)]
)
IMMUTABLE_FIELDS = ("code_sha", "linux_sandbox_digest", "signed_adr_approvals")
STATUS_NEGATIVE_TOKENS = (
    "DRAFT",
    "PENDING",
    "NOT_FROZEN",
    "PLANNING_ONLY",
    "UNSIGNED",
    "未签",
    "未冻结",
)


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


def _rel(root: pathlib.Path, path: pathlib.Path) -> str:
    return path.relative_to(root).as_posix()


def _git_code_sha(root: pathlib.Path = ROOT) -> str | None:
    try:
        proc = subprocess.run(
            ["git", "-C", str(root), "rev-parse", "HEAD"],
            check=True,
            capture_output=True,
            text=True,
            timeout=15,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    sha = proc.stdout.strip()
    return sha or None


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


def _parse_p0_cases(root: pathlib.Path = ROOT) -> dict:
    test_design = root / "docs" / "design" / "Test_Design_UT_IT_ST_v1.0.md"
    text = _read_text(test_design) or ""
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
        "source": _rel(root, test_design),
        "total": len(P0_IDS),
        "ready_count": ready_count,
        "blocked_count": len(P0_IDS) - ready_count,
        "cases": cases,
    }


def _run_release_gate(root: pathlib.Path = ROOT) -> int:
    try:
        proc = subprocess.run(
            [sys.executable, str(RELEASE_GATE_SCRIPT), "--root", str(root)],
            cwd=str(root),
            capture_output=True,
            text=True,
            timeout=60,
        )
        return proc.returncode
    except (OSError, subprocess.SubprocessError):
        return 4


def _formal_evidence(root: pathlib.Path, p0_cases: dict) -> dict:
    formal_evidence_path = root / "tests" / "results" / "verified_execution.json"
    exists = formal_evidence_path.is_file()
    release_gate_rc = _run_release_gate(root)
    cases_passed_count = 0
    immutable_fields_present = False
    if exists:
        text = _read_text(formal_evidence_path)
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
        "expected_total": p0_cases["total"],
    }


def _native_gates(root: pathlib.Path = ROOT) -> dict:
    security_text = _read_text(root / "tests" / "scripts" / "run_native_security_gate.sh") or ""
    perf_text = _read_text(root / "tests" / "scripts" / "run_native_perf_gate.sh") or ""
    return {
        "security_gate_blocked_declared": "BLOCKED" in security_text,
        "perf_gate_blocked_declared": "BLOCKED" in perf_text,
    }


def _extract_status(text: str) -> str | None:
    m = re.search(r"(?m)^status:\s*[\"']?([^\"'\n#]+)[\"']?\s*$", text)
    if m:
        return m.group(1).strip().strip("`").strip()
    m = re.search(r"(?m)^\|\s*status\s*\|\s*`?([^|`]+?)`?\s*\|", text)
    if m:
        return m.group(1).strip()
    return None


def _document_signature_state(text: str) -> dict:
    """Recognize actual signature status / signature rows, not prose keywords alone."""
    status = _extract_status(text)
    status_upper = (status or "").upper()
    status_unsigned = any(tok in status_upper for tok in STATUS_NEGATIVE_TOKENS)
    has_draft_marker = (
        "DRAFT_PENDING_SIGNATURE" in text
        or "DRAFT_PENDING_OWNER_SIGNATURE" in text
        or "签署栏（留空）" in text
    )

    has_signature_block = False
    blank_signature = False
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if line.startswith("|"):
            cells = [c.strip() for c in line.strip("|").split("|")]
            if not cells or set("".join(cells)) <= set("-: "):
                continue
            first = cells[0]
            if any(tag in first for tag in ("签署", "批准人", "评审人")):
                has_signature_block = True
                name_cell = cells[1] if len(cells) > 1 else ""
                if not name_cell or re.search(r"_{3,}", name_cell):
                    blank_signature = True
            continue
        if line.startswith(">"):
            # Blockquotes describing a blank-signature policy are not the signature line itself,
            # except explicit 签署栏（留空） marker already captured above.
            continue
        if (
            "签署：" in line
            or "签署:" in line
            or line.startswith(("架构委员会：", "架构委员会:", "要件方：", "要件方:"))
        ):
            has_signature_block = True
            if re.search(r"_{3,}", line):
                blank_signature = True
            else:
                # Verify non-whitespace payload after colon.
                tail = re.split(r"[:：]", line, maxsplit=1)[-1].strip()
                if not tail:
                    blank_signature = True

    signed = (
        not has_draft_marker
        and not status_unsigned
        and has_signature_block
        and not blank_signature
    )
    status_frozen = status is not None and (
        (
            "NOT_FROZEN" not in status_upper
            and any(
                tok in status_upper for tok in ("FROZEN", "SIGNED", "APPROVED", "FINAL")
            )
        )
        or any(tok in status for tok in ("已冻结", "已签署", "已批准"))
    )
    return {
        "status": status,
        "signed": signed,
        "frozen_and_signed": bool(signed and status_frozen),
        "has_signature_block": has_signature_block,
        "blank_signature": blank_signature,
    }


def _signatures(root: pathlib.Path = ROOT) -> dict:
    adr_dir = root / "docs" / "adr"
    assessment_dir = root / "docs" / "assessment"
    supply_dir = root / "docs" / "supply_chain"

    formal_paths: dict[pathlib.Path, None] = {}
    for path in sorted(adr_dir.glob("*.md")) if adr_dir.is_dir() else []:
        formal_paths[path] = None
    if assessment_dir.is_dir():
        for path in sorted(assessment_dir.glob("DEC-*-poc-protocol.md")):
            formal_paths[path] = None
        explicit_protocol = assessment_dir / "DEC-02-03-poc-protocol.md"
        if explicit_protocol.is_file():
            formal_paths[explicit_protocol] = None

    memo_paths: dict[pathlib.Path, None] = {}
    if assessment_dir.is_dir():
        for path in sorted(assessment_dir.glob("DEC-*-memo.md")):
            memo_paths[path] = None
    license_memo = supply_dir / "LICENSE_DECISION_MEMO.md"
    if license_memo.is_file():
        memo_paths[license_memo] = None

    informational_paths: list[pathlib.Path] = []
    if assessment_dir.is_dir():
        for path in sorted(assessment_dir.glob("*.md")):
            if path not in formal_paths and path not in memo_paths:
                informational_paths.append(path)

    formal_details: list[dict] = []
    unsigned_adr_dec_files: list[str] = []
    for path, _ in formal_paths.items():
        state = _document_signature_state(_read_text(path) or "")
        rel = _rel(root, path)
        formal_details.append({"path": rel, **state})
        if not state["signed"]:
            unsigned_adr_dec_files.append(rel)

    unsigned_memo_files: list[str] = []
    memo_details: list[dict] = []
    for path, _ in memo_paths.items():
        state = _document_signature_state(_read_text(path) or "")
        rel = _rel(root, path)
        memo_details.append({"path": rel, **state})
        if not state["signed"]:
            unsigned_memo_files.append(rel)

    dec_rel = "docs/assessment/DEC-02-03-poc-protocol.md"
    dec_detail = next(
        (d for d in formal_details if d["path"] == dec_rel),
        None,
    )
    dec_frozen_signed = bool(dec_detail and dec_detail["frozen_and_signed"])

    unsigned_files = unsigned_adr_dec_files + unsigned_memo_files
    docs_adr_unsigned = sum(
        1 for rel in unsigned_adr_dec_files if rel.startswith("docs/adr/")
    )
    informational_files = [_rel(root, p) for p in informational_paths]
    return {
        "formal_adr_dec_details": formal_details,
        "decision_memo_details": memo_details,
        "unsigned_adr_dec_files": unsigned_adr_dec_files,
        "unsigned_memo_files": unsigned_memo_files,
        "informational_files": informational_files,
        "informational_count": len(informational_files),
        "unsigned_files": unsigned_files,
        "unsigned_count": len(unsigned_files),
        "adr_unsigned_count": docs_adr_unsigned,
        "formal_adr_dec_unsigned_count": len(unsigned_adr_dec_files),
        "memo_unsigned_count": len(unsigned_memo_files),
        "adr_dec_signed": len(unsigned_adr_dec_files) == 0,
        "dec_02_03_frozen_signed": dec_frozen_signed,
    }


def _license_decision(root: pathlib.Path = ROOT) -> dict:
    license_text = _read_text(root / "LICENSE") or ""
    cargo_text = _read_text(root / "Cargo.toml") or ""
    license_file_spdx = "MIT" if "MIT License" in license_text else None
    match = re.search(r'^\s*license\s*=\s*"([^"]+)"', cargo_text, re.MULTILINE)
    cargo_license = match.group(1) if match else None
    return {
        "license_file_spdx": license_file_spdx,
        "cargo_license": cargo_license,
        "consistent": bool(license_file_spdx and license_file_spdx == cargo_license),
    }


def _blocking_reasons(
    root: pathlib.Path,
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
    # Check structured status + signature rows rather than matching the standing POC rule sentence,
    # so a genuinely frozen/signed protocol is not falsely flagged after human signature.
    if not signatures["dec_02_03_frozen_signed"]:
        reasons.append("DEC-02/03 not frozen/signed; real DOM/JS/layout implementation prohibited")
    if signatures["unsigned_count"]:
        reasons.append(
            f"{signatures['unsigned_count']} unsigned governance decision files "
            f"({signatures['formal_adr_dec_unsigned_count']} formal ADR/DEC incl. "
            f"{signatures['adr_unsigned_count']} in docs/adr, "
            f"{signatures['memo_unsigned_count']} decision memos); "
            f"{signatures['informational_count']} informational audit/assessment docs excluded"
        )
    if not license_decision["consistent"]:
        reasons.append("LICENSE vs Cargo.toml mismatch (MIT vs MIT OR Apache-2.0); owner decision pending")
    if native["security_gate_blocked_declared"] or native["perf_gate_blocked_declared"]:
        reasons.append("native gates declare BLOCKED (renderer, network broker, persistence not implemented)")
    return reasons


def compute_readiness(
    scan_root: str | pathlib.Path = ROOT,
    platform_info: dict | None = None,
) -> dict:
    """Pure, read-only readiness computation for `scan_root`. Never writes files or signs docs."""
    root = pathlib.Path(scan_root).resolve()
    p0_cases = _parse_p0_cases(root)
    formal = _formal_evidence(root, p0_cases)
    plat = dict(platform_info) if platform_info is not None else _detect_platform()
    native = _native_gates(root)
    signatures = _signatures(root)
    license_decision = _license_decision(root)
    reasons = _blocking_reasons(
        root, p0_cases, formal, plat, native, signatures, license_decision
    )
    verdict = "BLOCKED" if reasons else "READY"
    rc = 4 if reasons else 0

    return {
        "probe": "release_readiness",
        "generated_at_utc": _utc_now(),
        "scan_root": str(root),
        "code_sha": _git_code_sha(root),
        "platform": plat,
        "p0_cases": p0_cases,
        "formal_evidence": formal,
        "native_gates": native,
        "signatures": signatures,
        "license_decision": license_decision,
        "blocking_reasons": reasons,
        "verdict": verdict,
        "rc": rc,
        "hint": HINT,
    }


def main(argv: list[str] | None = None) -> int:
    import argparse

    parser = argparse.ArgumentParser(description="Read-only release readiness probe.")
    parser.add_argument("--root", default=str(ROOT), help="Root directory to scan (read-only).")
    args = parser.parse_args(argv)

    report = compute_readiness(args.root)
    verdict = report["verdict"]
    rc = report["rc"]
    reasons = report["blocking_reasons"]
    print(json.dumps(report, indent=2, ensure_ascii=False))
    print()
    print(f"放行就绪只读探针摘要：verdict={verdict}（rc={rc}）。")
    if reasons:
        print("当前阻塞原因如下：")
        for idx, reason in enumerate(reasons, 1):
            print(f"  {idx}. {reason}")
    else:
        print("各项只读前置检查通过；人类安全评审与性能门禁仍独立进行。")
    print(f"详细逐项核验清单见 {HINT}；探针不生成 passed、不代签、不改变任何门禁状态。")
    return rc


if __name__ == "__main__":
    sys.exit(main())
