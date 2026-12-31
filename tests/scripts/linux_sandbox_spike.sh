#!/usr/bin/env bash
# Non-destructive Linux sandbox kernel-capability spike probe (D-5).
# - Probes user namespace, cgroup v2 controllers/delegated writability and seccomp.
# - Writes a structured JSON report to stdout and optionally to $1.
# - Never mutates system limits or existing cgroup files; any mkdir test happens only in
#   mktemp -d or inside a delegated writable cgroup dir and is immediately rmdir'd.
# - Always exits 0 (environment spike probe only, NOT a sandbox acceptance gate).

set -u
set -o pipefail

NOTE="spike probe only, NOT sandbox acceptance"
UNAME_S="$(uname -s 2>/dev/null || echo unknown)"
UNAME_R="$(uname -r 2>/dev/null || echo unknown)"
UNAME_M="$(uname -m 2>/dev/null || echo unknown)"
PY_BIN="$(command -v python3 2>/dev/null || command -v python 2>/dev/null || echo python)"

if [ "$UNAME_S" != "Linux" ]; then
    OUT_JSON="$UNAME_S" OUT_VER="$UNAME_R" OUT_ARCH="$UNAME_M" OUT_NOTE="$NOTE" "$PY_BIN" - "$@" <<'PY'
import json, os, sys
doc = {
    "probe": "linux_sandbox_spike",
    "platform": {
        "uname_s": os.environ["OUT_JSON"],
        "kernel_version": os.environ["OUT_VER"],
        "machine_arch": os.environ["OUT_ARCH"],
    },
    "skipped_non_linux": True,
    "sandbox_spike_feasibility": "skipped_non_linux",
    "user_namespace_available": False,
    "cgroup_v2_available": False,
    "cgroup_delegated_writable": False,
    "seccomp_available": False,
    "note": os.environ["OUT_NOTE"],
}
text = json.dumps(doc, ensure_ascii=False, indent=2)
sys.stdout.write(text + "\n")
if len(sys.argv) > 1 and sys.argv[1]:
    os.makedirs(os.path.dirname(os.path.abspath(sys.argv[1])), exist_ok=True)
    with open(sys.argv[1], "w", encoding="utf-8") as f:
        f.write(text + "\n")
PY
    exit 0
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/aiweb-sandbox-spike.XXXXXX")"
echo "[sandbox-spike] probing in temporary dir: $WORK" >&2

OS_PRETTY="unknown"
if [ -r /etc/os-release ]; then
    OS_PRETTY="$(grep -m1 '^PRETTY_NAME=' /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '"' || true)"
    [ -n "$OS_PRETTY" ] || OS_PRETTY="unknown"
fi

RUSTC_VER="unavailable"
CARGO_VER="unavailable"
if command -v rustc >/dev/null 2>&1; then
    RUSTC_VER="$(rustc --version 2>/dev/null || echo unavailable)"
fi
if command -v cargo >/dev/null 2>&1; then
    CARGO_VER="$(cargo --version 2>/dev/null || echo unavailable)"
fi

# 1. User namespace probe (unshare user+net namespaces for a child `true`)
USER_NS_RC=-1
USER_NS_AVAILABLE=false
if command -v unshare >/dev/null 2>&1; then
    unshare -Urn true >/dev/null 2>&1
    USER_NS_RC=$?
    if [ "$USER_NS_RC" -eq 0 ]; then
        USER_NS_AVAILABLE=true
    fi
fi

# 2. cgroup v2 controllers and delegated writability probe (mkdir+rmdir only)
CGROUP_V2_AVAILABLE=false
CGROUP_V2_CONTROLLERS=""
CGROUP_DELEGATED_WRITABLE=false
CGROUP_DELEGATED_TEST_DIR=""
if [ -f /sys/fs/cgroup/cgroup.controllers ]; then
    CGROUP_V2_AVAILABLE=true
    CGROUP_V2_CONTROLLERS="$(cat /sys/fs/cgroup/cgroup.controllers 2>/dev/null || true)"
fi
CG_REL="$(awk -F: '$1=="0" && $2=="" {print $3; exit}' /proc/self/cgroup 2>/dev/null || true)"
# Walk from current cgroup up to root to find nearest delegated writable cgroup directory.
CUR_DIR="/sys/fs/cgroup${CG_REL:-/}"
while :; do
    if [ -d "$CUR_DIR" ]; then
        PROBE_DIR="$CUR_DIR/.spike-delegation-probe-$$"
        if mkdir "$PROBE_DIR" 2>/dev/null; then
            rmdir "$PROBE_DIR" 2>/dev/null || true
            CGROUP_DELEGATED_WRITABLE=true
            CGROUP_DELEGATED_TEST_DIR="$CUR_DIR"
            break
        fi
    fi
    [ "$CUR_DIR" = "/sys/fs/cgroup" ] && break
    case "$CUR_DIR" in
        /sys/fs/cgroup/*)
            CUR_DIR="$(dirname "$CUR_DIR")"
            ;;
        *)
            break
            ;;
    esac
done

# 3. Seccomp probe: compile minimal prctl(PR_SET_NO_NEW_PRIVS) + PR_SET_SECCOMP C probe
#    into mktemp dir and execute as a child process. Failure records false, never aborts.
SECCOMP_AVAILABLE=false
SECCOMP_COMPILER="none"
SECCOMP_COMPILE_RC=-1
SECCOMP_RUN_RC=-1
CC_BIN="$(command -v cc 2>/dev/null || command -v gcc 2>/dev/null || true)"
if [ -n "$CC_BIN" ]; then
    SECCOMP_COMPILER="$CC_BIN"
    cat > "$WORK/seccomp_probe.c" <<'C'
#include <stddef.h>
#include <stdio.h>
#include <unistd.h>
#include <sys/prctl.h>
#include <linux/seccomp.h>
#include <linux/filter.h>

int main(void) {
    if (prctl(PR_SET_NO_NEW_PRIVS, 1UL, 0UL, 0UL, 0UL) != 0) {
        perror("PR_SET_NO_NEW_PRIVS");
        return 2;
    }
    struct sock_filter filter[] = {
        { .code = BPF_LD | BPF_W | BPF_ABS, .jt = 0, .jf = 0, .k = 0 },
        { .code = BPF_RET | BPF_K, .jt = 0, .jf = 0, .k = SECCOMP_RET_ALLOW },
    };
    struct sock_fprog prog;
    prog.len = (unsigned short)(sizeof(filter) / sizeof(filter[0]));
    prog.filter = filter;
    if (prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &prog, 0UL, 0UL) != 0) {
        perror("PR_SET_SECCOMP");
        return 3;
    }
    return getpid() > 0 ? 0 : 4;
}
C
    "$CC_BIN" -O0 -Wall "$WORK/seccomp_probe.c" -o "$WORK/seccomp_probe" > "$WORK/seccomp_build.log" 2>&1
    SECCOMP_COMPILE_RC=$?
    if [ "$SECCOMP_COMPILE_RC" -eq 0 ] && [ -x "$WORK/seccomp_probe" ]; then
        "$WORK/seccomp_probe" >/dev/null 2>&1
        SECCOMP_RUN_RC=$?
        if [ "$SECCOMP_RUN_RC" -eq 0 ]; then
            SECCOMP_AVAILABLE=true
        fi
    else
        SECCOMP_COMPILER="${CC_BIN} (compile failed: $(tail -n 1 "$WORK/seccomp_build.log" 2>/dev/null || echo unknown))"
    fi
fi

if [ "$USER_NS_AVAILABLE" = "true" ] && [ "$SECCOMP_AVAILABLE" = "true" ] && [ "$CGROUP_V2_AVAILABLE" = "true" ]; then
    FEASIBILITY="user_ns_seccomp_cgroup2_primitives_present_followup_sandbox_spike_recommended"
elif [ "$USER_NS_AVAILABLE" = "true" ] && [ "$SECCOMP_AVAILABLE" = "true" ]; then
    FEASIBILITY="user_ns_and_seccomp_present_cgroup_v2_missing_or_unmounted"
elif [ "$SECCOMP_AVAILABLE" = "true" ]; then
    FEASIBILITY="partial_primitives_seccomp_only_userns_or_delegation_restricted"
else
    FEASIBILITY="sandbox_primitives_missing_or_restricted_on_this_runner"
fi

# Remove only files we created in our own mktemp dir (no rm -rf).
rm -f "$WORK/seccomp_probe.c" "$WORK/seccomp_probe" "$WORK/seccomp_build.log" 2>/dev/null || true
rmdir "$WORK" 2>/dev/null || true

OUT_S="$UNAME_S" OUT_R="$UNAME_R" OUT_M="$UNAME_M" OUT_PRETTY="$OS_PRETTY" \
OUT_USR_NS="$USER_NS_AVAILABLE" OUT_USR_NS_RC="$USER_NS_RC" \
OUT_CG2="$CGROUP_V2_AVAILABLE" OUT_CG2_CTRL="$CGROUP_V2_CONTROLLERS" \
OUT_CG_DEL="$CGROUP_DELEGATED_WRITABLE" OUT_CG_DIR="$CGROUP_DELEGATED_TEST_DIR" \
OUT_SECCOMP="$SECCOMP_AVAILABLE" OUT_SECCOMP_COMP="$SECCOMP_COMPILER" \
OUT_SECCOMP_CC_RC="$SECCOMP_COMPILE_RC" OUT_SECCOMP_RUN_RC="$SECCOMP_RUN_RC" \
OUT_RUSTC="$RUSTC_VER" OUT_CARGO="$CARGO_VER" OUT_FEAS="$FEASIBILITY" OUT_NOTE="$NOTE" \
"$PY_BIN" - "$@" <<'PY'
import json, os, sys

def b(name):
    return os.environ[name] == "true"

def i(name):
    try:
        return int(os.environ[name])
    except ValueError:
        return -1

doc = {
    "probe": "linux_sandbox_spike",
    "platform": {
        "uname_s": os.environ["OUT_S"],
        "kernel_version": os.environ["OUT_R"],
        "machine_arch": os.environ["OUT_M"],
        "os_pretty_name": os.environ["OUT_PRETTY"],
    },
    "skipped_non_linux": False,
    "toolchain": {
        "rustc": os.environ["OUT_RUSTC"],
        "cargo": os.environ["OUT_CARGO"],
    },
    "user_namespace": {
        "probe_command": "unshare -Urn true",
        "rc": i("OUT_USR_NS_RC"),
        "available": b("OUT_USR_NS"),
    },
    "user_namespace_available": b("OUT_USR_NS"),
    "cgroup_v2": {
        "cgroup_controllers_exists": b("OUT_CG2"),
        "controllers": os.environ["OUT_CG2_CTRL"].split() if os.environ["OUT_CG2_CTRL"] else [],
        "delegated_writable_mkdir_test": b("OUT_CG_DEL"),
        "delegated_test_dir": os.environ["OUT_CG_DIR"] or None,
    },
    "cgroup_v2_available": b("OUT_CG2"),
    "cgroup_delegated_writable": b("OUT_CG_DEL"),
    "seccomp": {
        "compiler": os.environ["OUT_SECCOMP_COMP"],
        "compile_rc": i("OUT_SECCOMP_CC_RC"),
        "probe_run_rc": i("OUT_SECCOMP_RUN_RC"),
        "prctl_no_new_privs_and_filter_allow_all_child_only": b("OUT_SECCOMP"),
    },
    "seccomp_available": b("OUT_SECCOMP"),
    "sandbox_spike_feasibility": os.environ["OUT_FEAS"],
    "note": os.environ["OUT_NOTE"],
}
text = json.dumps(doc, ensure_ascii=False, indent=2)
sys.stdout.write(text + "\n")
if len(sys.argv) > 1 and sys.argv[1]:
    os.makedirs(os.path.dirname(os.path.abspath(sys.argv[1])), exist_ok=True)
    with open(sys.argv[1], "w", encoding="utf-8") as f:
        f.write(text + "\n")
PY

exit 0
