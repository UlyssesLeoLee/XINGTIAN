#!/usr/bin/env python3
"""Read-only platform / sandbox prerequisite probe for P1-10.

This script ONLY observes the local host. It never creates a namespace, never
changes system configuration, never starts a process sandbox and never touches
the network. It is a prerequisite *signal* collector, not a security gate or an
acceptance test.

Exit code is always 0 when the probe itself completes successfully, even when
it reports that a sandbox is unavailable.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import sys
from typing import Any, Dict, List, Optional

SCHEMA_VERSION = 1

# Candidate cgroup v2 mount indicators. Presence of one of these only proves
# that the kernel exposes a unified hierarchy; it does NOT prove that we may
# write to it or that a sandbox can be installed.
CGROUP_V2_CANDIDATES = (
    "/sys/fs/cgroup/cgroup.controllers",
    "/sys/fs/cgroup/unified/cgroup.controllers",
)


def _read_text(path: str) -> Optional[str]:
    """Best-effort read of a small procfs/sysfs text file. Never writes."""
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as handle:
            return handle.read().strip()
    except (OSError, ValueError):
        return None


def _exists(path: str) -> bool:
    """Best-effort existence check; read-only."""
    try:
        return os.path.exists(path)
    except (OSError, ValueError):
        return False


def _seccomp_mode() -> Optional[str]:
    """Read Seccomp mode from /proc/self/status, if available."""
    status = _read_text("/proc/self/status")
    if not status:
        return None
    for line in status.splitlines():
        if line.startswith("Seccomp:"):
            return line.split(":", 1)[1].strip()
    return None


def collect() -> Dict[str, Any]:
    system = platform.system()
    is_linux = system == "Linux"

    # Gate all procfs/sysfs inspection on Linux so a non-Linux host does not
    # accidentally resolve "/proc/..." against a drive root.
    proc_ns_exists = _exists("/proc/self/ns") if is_linux else False
    unshare_available = hasattr(os, "unshare")

    cgroup_v2_paths: List[str] = []
    if is_linux:
        for candidate in CGROUP_V2_CANDIDATES:
            if _exists(candidate):
                cgroup_v2_paths.append(candidate)

    seccomp = _seccomp_mode() if is_linux else None
    userns_clone: Optional[str] = None
    if is_linux:
        userns_clone = _read_text("/proc/sys/kernel/unprivileged_userns_clone")

    signals: Dict[str, Any] = {
        "is_linux": is_linux,
        "proc_self_ns_exists": proc_ns_exists,
        "os_unshare_available": unshare_available,
        "cgroup_v2_paths": cgroup_v2_paths,
        "cgroup_v2_detected": bool(cgroup_v2_paths),
        "seccomp_mode": seccomp,
        "unprivileged_userns_clone": userns_clone,
    }

    reasons: List[str] = []
    if not is_linux:
        reasons.append(
            "host is not Linux (platform.system()={!r}); DEC-04 designates "
            "Linux x86_64 as the only sandbox production target".format(system)
        )
    else:
        if not proc_ns_exists:
            reasons.append("/proc/self/ns is absent: namespace visibility unavailable")
        if not unshare_available:
            reasons.append("os.unshare is unavailable in this Python runtime")
        if not cgroup_v2_paths:
            reasons.append("no cgroup v2 controller indicator found under /sys/fs/cgroup")

    sandbox_available = is_linux and proc_ns_exists and unshare_available and bool(cgroup_v2_paths)

    if sandbox_available:
        reason = (
            "read-only prerequisite signals present on Linux; actual sandbox "
            "installation is NOT tested and NOT permitted by this probe"
        )
    else:
        reason = "; ".join(reasons) if reasons else "sandbox prerequisites not satisfied"

    return {
        "probe": "probe_platform",
        "schema_version": SCHEMA_VERSION,
        "read_only": True,
        "modifications_attempted": False,
        "network_access_attempted": False,
        "namespace_creation_attempted": False,
        "python": {
            "version": platform.python_version(),
            "implementation": platform.python_implementation(),
            "executable": sys.executable,
        },
        "platform": {
            "system": system,
            "machine": platform.machine(),
            "release": platform.release(),
            "node": platform.node(),
        },
        "signals": signals,
        "sandbox_available": sandbox_available,
        "reason": reason,
        "decision_status": {
            "dec_04": "PRINCIPLE_LOCKED_TECH_PENDING",
            "dec_10": "PUBLIC_WEB_CLOSED",
            "security_acceptance": "NOT_AN_ACCEPTANCE_TEST",
        },
        "note": (
            "只读前置探测：未创建 namespace、未修改系统、未联网；"
            "DEC-04/DEC-10 未冻结，公网保持关闭，本文不构成安全验收。"
        ),
    }


def render_text(result: Dict[str, Any]) -> str:
    py = result["python"]
    pf = result["platform"]
    signals = result["signals"]
    lines: List[str] = [
        "Platform & Sandbox Prerequisite Probe (read-only)",
        "=" * 48,
        "python_version          : {} ({})".format(py["version"], py["implementation"]),
        "python_executable       : {}".format(py["executable"]),
        "platform.system()       : {}".format(pf["system"]),
        "platform.machine()      : {}".format(pf["machine"]),
        "platform.release()      : {}".format(pf["release"]),
        "platform.node()         : {}".format(pf["node"]),
        "-" * 48,
        "is_linux                : {}".format(signals["is_linux"]),
        "/proc/self/ns exists    : {}".format(signals["proc_self_ns_exists"]),
        "os.unshare available    : {}".format(signals["os_unshare_available"]),
        "cgroup v2 detected      : {}".format(signals["cgroup_v2_detected"]),
        "cgroup v2 paths         : {}".format(
            ", ".join(signals["cgroup_v2_paths"]) if signals["cgroup_v2_paths"] else "(none)"
        ),
        "seccomp mode            : {}".format(signals["seccomp_mode"]),
        "unprivileged_userns     : {}".format(signals["unprivileged_userns_clone"]),
        "-" * 48,
        "sandbox_available: {}".format(str(result["sandbox_available"]).lower()),
        "reason: {}".format(result["reason"]),
        "DEC-04 / DEC-10: {} / {}".format(
            result["decision_status"]["dec_04"], result["decision_status"]["dec_10"]
        ),
        "note: {}".format(result["note"]),
        "No namespace created, no system change, no network access attempted.",
    ]
    return "\n".join(lines)


def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(
        description="Read-only platform / sandbox prerequisite probe (P1-10)."
    )
    parser.add_argument(
        "--json", action="store_true", help="emit machine-readable JSON instead of text"
    )
    args = parser.parse_args(argv)

    result = collect()
    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2, sort_keys=False))
    else:
        print(render_text(result))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
