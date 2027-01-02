#!/usr/bin/env python3
"""Independent P22 core-guard red/green mutation gate (ADV-03 / ADV-13).

This gate is deliberately SEPARATE from the official 98-mutation script
`run_red_green_gate.py`, which is a red-line file and must never be edited.
The official 98 MUTATIONS cover P1..P14 adversarial regressions and do NOT
cover the P22 native DOM/HTTP/JSON/JS-runtime/Boa guards. This script closes
that coverage gap with its own explicit mutation list.

Strict outcome rules (infrastructure failures are NEVER accepted as red):
  * red  : rc == 101 AND output contains "test result: FAILED"
           AND no compile/link error (error[E....], "could not compile",
           LNK...., "LINK : fatal error")
  * green: rc == 0 AND "test result: ok. N passed; ..." with N > 0
           AND no compile/link error
  * original file bytes are restored in a `finally` block and the SHA-256 is
    re-verified after restoration; no `git checkout` is used.

Every cargo invocation uses `subprocess.run(..., timeout=...)` with stdout/
stderr redirected to a log file (no pipe deadlock); on timeout the whole child
process tree is killed with `taskkill /PID <pid> /T /F` on Windows.

Usage:
  python3 tests/scripts/run_p22_guard_gate.py --preflight   # read-only checks
  python3 tests/scripts/run_p22_guard_gate.py --all         # full matrix
  python3 tests/scripts/run_p22_guard_gate.py --filter <id> # one or substring

Outputs: tests/results/p22_guard_matrix.json and
         tests/results/p22_guard_matrix.md (readable summary).

Scope honesty: fixture-level mutation checks only; NOT browser compatibility,
OS sandbox, or security acceptance evidence.
"""
import argparse
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
RESULTS_DIR = ROOT / "tests" / "results"
MATRIX_JSON = RESULTS_DIR / "p22_guard_matrix.json"
MATRIX_MD = RESULTS_DIR / "p22_guard_matrix.md"
DEFAULT_LOG_ROOT = ROOT.parent / "tmp_fix" / "p22_guard_logs"
DEFAULT_TIMEOUT_S = 240
PASS_RE = re.compile(r"test result: ok\.\s+(\d+)\s+passed;\s+(\d+)\s+failed")
INFRA_RE = re.compile(
    r"error\[E\d{4}\]|error: could not compile|LNK\d{4}|LINK : fatal error|"
    r"error: linker .* failed|error: no such (test|target)"
)

# Each entry:
#   id          unique identifier
#   file        repo-relative mutated source file
#   fixed       unique anchor in LF-normalized UTF-8 source (preflight checked)
#   old / new   exact replacement pair (old defaults to fixed)
#   package     cargo -p package
#   target      cargo --test <target> (or None with unit_lib/unit_bin)
#   test        exact test name passed after `-- --exact`
#   workspace   repo-relative cargo workspace root (default ".")
#   description what guard is falsified
MUTATIONS = [
    {
        "id": "P22G-01_dom_comment_parser",
        "file": "crates/aiweb-core/src/html.rs",
        "fixed": "                        kind: NodeKind::Comment(data.to_string()),",
        "old": "                        kind: NodeKind::Comment(data.to_string()),",
        "new": "                        kind: NodeKind::Text(data.to_string()),",
        "package": "aiweb-core",
        "target": "p22_dom_comment_tests",
        "test": "ssr_comment_markers_parse_as_native_comment_nodes",
        "description": "HTML parser emits native Comment nodes (nodeType=8) instead of Text.",
    },
    {
        "id": "P22G-02_dom_comment_text_content",
        "file": "crates/aiweb-core/src/html.rs",
        "fixed": (
            "                NodeKind::Comment(text) => {\n"
            "                    if cur == id {\n"
            "                        out.push_str(text);\n"
            "                    }\n"
            "                }"
        ),
        "old": (
            "                NodeKind::Comment(text) => {\n"
            "                    if cur == id {\n"
            "                        out.push_str(text);\n"
            "                    }\n"
            "                }"
        ),
        "new": "                NodeKind::Comment(text) => out.push_str(text),",
        "package": "aiweb-core",
        "target": "p22_dom_comment_tests",
        "test": "outline_and_title_exclude_comment_content",
        "description": "text_content excludes descendant Comment data (SSR anchors leak).",
    },
    {
        "id": "P22G-03_dom_hierarchy_cycle",
        "file": "crates/aiweb-core/src/dom_tree.rs",
        "fixed": (
            "        if self.ancestor_chain_contains(parent, child) {\n"
            "            return Err(\"dom_hierarchy_cycle\".to_string());\n"
            "        }"
        ),
        "old": (
            "        if self.ancestor_chain_contains(parent, child) {\n"
            "            return Err(\"dom_hierarchy_cycle\".to_string());\n"
            "        }"
        ),
        "new": (
            "        if false && self.ancestor_chain_contains(parent, child) {\n"
            "            return Err(\"dom_hierarchy_cycle\".to_string());\n"
            "        }"
        ),
        "package": "aiweb-core",
        "target": "p22_dom_comment_tests",
        "test": "hierarchy_cycle_document_noncontainer_and_depth_rejections",
        "description": "Rejects inserting an ancestor under its own descendant (cycle guard).",
    },
    {
        "id": "P22G-04_dom_escape_text_ampersand",
        "file": "crates/aiweb-core/src/dom_tree.rs",
        "fixed": (
            "        match ch {\n"
            "            '&' => out.push_str(\"&amp;\"),\n"
            "            '<' => out.push_str(\"&lt;\"),"
        ),
        "old": (
            "        match ch {\n"
            "            '&' => out.push_str(\"&amp;\"),\n"
            "            '<' => out.push_str(\"&lt;\"),"
        ),
        "new": (
            "        match ch {\n"
            "            '&' => out.push('&'),\n"
            "            '<' => out.push_str(\"&lt;\"),"
        ),
        "package": "aiweb-core",
        "target": "p22_dom_comment_tests",
        "test": "serialization_escapes_void_rawtext_and_literal_comments",
        "description": "innerHTML/outerHTML escapes '&' in text nodes.",
    },
    {
        "id": "P22G-05_http_header_value_crlf_guard",
        "file": "crates/aiweb-core/src/http_stream.rs",
        "fixed": "        if value.chars().any(|c| c.is_control() && c != '\\t') {",
        "old": "        if value.chars().any(|c| c.is_control() && c != '\\t') {",
        "new": "        if false && value.chars().any(|c| c.is_control() && c != '\\t') {",
        "package": "aiweb-core",
        "target": "p22_http_stream_tests",
        "test": "invalid_or_forbidden_request_rejected_before_any_socket",
        "description": "ADV-02 M1: reject CR/LF/NUL control chars in custom header values pre-socket.",
    },
    {
        "id": "P22G-06_http_forbidden_content_length",
        "file": "crates/aiweb-core/src/http_stream.rs",
        "fixed": '    "content-length",\n',
        "old": '    "content-length",\n',
        "new": '    "x-allowed-content-length",\n',
        "package": "aiweb-core",
        "target": "p22_http_stream_tests",
        "test": "invalid_or_forbidden_request_rejected_before_any_socket",
        "description": (
            "ADV-02 M2: forbid caller-supplied Content-Length (array-length-preserving "
            "replacement keeps FORBIDDEN_REQUEST_HEADERS at 12 entries)."
        ),
    },
    {
        "id": "P22G-07_http_te_plus_cl_smuggling",
        "file": "crates/aiweb-core/src/http_stream.rs",
        "fixed": "    if has_te && has_cl {",
        "old": "    if has_te && has_cl {",
        "new": "    if false && has_te && has_cl {",
        "package": "aiweb-core",
        "target": "p22_http_stream_tests",
        "test": "anti_smuggling_strict_headers_and_non_chunked_te_rejected_not_pooled",
        "description": "Refuses responses carrying both Transfer-Encoding and Content-Length.",
    },
    {
        "id": "P22G-08_http_client_strip_line_ending_cr",
        "file": "crates/aiweb-core/src/http_client.rs",
        "fixed": (
            "    if bytes.last() == Some(&b'\\r') {\n"
            "        bytes = &bytes[..bytes.len() - 1];\n"
            "    }"
        ),
        "old": (
            "    if bytes.last() == Some(&b'\\r') {\n"
            "        bytes = &bytes[..bytes.len() - 1];\n"
            "    }"
        ),
        "new": (
            "    if false && bytes.last() == Some(&b'\\r') {\n"
            "        bytes = &bytes[..bytes.len() - 1];\n"
            "    }"
        ),
        "package": "aiweb-core",
        "target": "p22_http_stream_tests",
        "test": "header_overrides_dedup_and_custom_headers_verbatim",
        "description": "strip_line_ending removes trailing CR from HTTP header lines.",
    },
    {
        "id": "P22G-09_json_trailing_characters",
        "file": "crates/aiweb-core/src/json.rs",
        "fixed": "    if parser.pos != parser.bytes.len() {",
        "old": "    if parser.pos != parser.bytes.len() {",
        "new": "    if false && parser.pos != parser.bytes.len() {",
        "package": "aiweb-core",
        "target": "p22_js_runtime_tests",
        "test": "json_rejects_duplicates_trailing_control_and_bad_numbers",
        "description": "parse_json rejects trailing non-whitespace characters.",
    },
    {
        "id": "P22G-10_js_runtime_frame_length_cap",
        "file": "crates/aiweb-core/src/js_runtime/framing.rs",
        "fixed": "    if len == 0 || u64::from(len) > MAX_FRAME_BYTES as u64 {",
        "old": "    if len == 0 || u64::from(len) > MAX_FRAME_BYTES as u64 {",
        "new": "    if false {",
        "package": "aiweb-core",
        "target": "p22_js_runtime_tests",
        "test": "framing_rejects_partial_header_truncated_body_bad_length_and_non_utf8",
        "description": "IPC frame header rejects zero/oversized u32 BE length before allocation.",
    },
    {
        "id": "P22G-11_js_runtime_sha256_iv",
        "file": "crates/aiweb-core/src/js_runtime/sha256.rs",
        "fixed": "const H0: [u32; 8] = [\n    0x6a09e667,",
        "old": "const H0: [u32; 8] = [\n    0x6a09e667,",
        "new": "const H0: [u32; 8] = [\n    0x6a09e668,",
        "package": "aiweb-core",
        "target": "p22_js_runtime_tests",
        "test": "sha256_matches_nist_and_python_vectors",
        "description": "Pure-std SHA-256 initial hash constant H0[0] matches FIPS 180-4.",
    },
    {
        "id": "P22G-12_js_runtime_info_validation",
        "file": "crates/aiweb-core/src/js_runtime/discovery.rs",
        "fixed": (
            "            if s.is_empty() {\n"
            "                return Err(format!(\"runtime_info_invalid: empty {key}\"));\n"
            "            }"
        ),
        "old": (
            "            if s.is_empty() {\n"
            "                return Err(format!(\"runtime_info_invalid: empty {key}\"));\n"
            "            }"
        ),
        "new": "            // mutant: empty string accepted",
        "package": "aiweb-core",
        "target": "p22_js_runtime_tests",
        "test": "runtime_info_from_json_validation",
        "description": "RuntimeInfo::from_json rejects empty required string fields.",
    },
    {
        "id": "P22G-13_js_runtime_worker_hello",
        "file": "crates/aiweb-core/src/js_runtime/worker.rs",
        "fixed": "        if !hello.is_object() || !proto_ok {",
        "old": "        if !hello.is_object() || !proto_ok {",
        "new": "        if false {",
        "package": "aiweb-core",
        "target": "p22_js_runtime_tests",
        "test": "worker_spawn_rejects_bad_hello_and_kills_child",
        "description": "Worker spawn validates `hello` protocol_version response and kills the child.",
    },
    {
        "id": "P22G-14_boa_runtime_info",
        "file": "runtimes/js-boa/src/main.rs",
        "fixed": "            let line = runtime_info_json();",
        "old": "            let line = runtime_info_json();",
        "new": '            let line = "{}".to_string();',
        "package": "xt-js-boa",
        "target": "runtime_info",
        "test": "runtime_info_reports_pinned_boa_engine_and_protocol",
        "workspace": "runtimes/js-boa",
        "release": True,
        "description": "Managed Boa runtime `--runtime-info` reports identity/engine/protocol.",
    },
    {
        "id": "P22G-15_boa_hello_engine_version",
        "file": "runtimes/js-boa/src/rpc.rs",
        "fixed": '                    field("engine_version", JsonValue::str("0.22.0")),',
        "old": '                    field("engine_version", JsonValue::str("0.22.0")),',
        "new": '                    field("engine_version", JsonValue::str("0.21.0")),',
        "package": "xt-js-boa",
        "target": "worker_rpc",
        "test": "js_worker_handle_framing_40_evals_error_recovery_and_shutdown",
        "workspace": "runtimes/js-boa",
        "release": True,
        "description": "Boa `--serve` hello reports pinned engine_version 0.22.0 (checked by spawn).",
    },
    {
        "id": "P22G-16_boa_node_type_comment",
        "file": "runtimes/js-boa/src/dom_node.rs",
        "fixed": "    Ok(JsValue::from(f64::from(t)))",
        "old": "    Ok(JsValue::from(f64::from(t)))",
        "new": "    Ok(JsValue::from(3.0))",
        "package": "xt-js-boa",
        "target": "self_test",
        "test": "self_test_passes_all_named_checks_and_cleans_output",
        "workspace": "runtimes/js-boa",
        "release": True,
        "description": "Boa native `Node.nodeType` returns 8 for Comment nodes.",
    },
]


def normalized(raw: bytes) -> str:
    return raw.decode("utf-8").replace("\r\n", "\n")


def restore_line_endings(text: str, raw: bytes) -> bytes:
    crlf_lines = raw.count(b"\r\n")
    lf_lines = raw.count(b"\n")
    if crlf_lines and crlf_lines == lf_lines:
        return text.replace("\n", "\r\n").encode("utf-8")
    return text.encode("utf-8")


def fast_linker_env() -> dict:
    if os.environ.get("P22_GUARD_NO_FAST_LINKER") == "1":
        return {}
    try:
        if sys.platform != "win32":
            return {}
        vv = subprocess.check_output(
            ["rustc", "-vV"], text=True, stderr=subprocess.DEVNULL, timeout=20
        )
        host = next(
            (ln.split(":", 1)[1].strip() for ln in vv.splitlines() if ln.startswith("host:")),
            "",
        )
        sysroot = subprocess.check_output(
            ["rustc", "--print", "sysroot"], text=True, stderr=subprocess.DEVNULL, timeout=20
        ).strip()
        lld = pathlib.Path(sysroot) / "lib" / "rustlib" / host / "bin" / "rust-lld.exe"
        key = f"CARGO_TARGET_{host.upper().replace('-', '_')}_LINKER"
        if host and lld.is_file() and key not in os.environ:
            return {key: str(lld)}
    except Exception:
        return {}
    return {}


def cargo_env() -> dict:
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = os.environ.get("P22_GUARD_TARGET_DIR", str(ROOT / "target"))
    tmp = env.get("TEMP") or env.get("TMP") or str(ROOT.parent / "tmp_fix")
    pathlib.Path(tmp).mkdir(parents=True, exist_ok=True)
    env["TEMP"] = env["TMP"] = str(tmp)
    env.update(fast_linker_env())
    return env


def cargo_cmd(m: dict) -> list[str]:
    cmd = ["cargo", "test", "--offline"]
    if m.get("release"):
        cmd.append("--release")
    cmd += ["-p", m["package"]]
    if m.get("unit_lib"):
        cmd.append("--lib")
    elif m.get("unit_bin"):
        cmd += ["--bin", m["target"]]
    else:
        cmd += ["--test", m["target"]]
    cmd += ["--", "--exact", m["test"]]
    return cmd


def cargo_workspace(m: dict) -> pathlib.Path:
    return ROOT / m.get("workspace", ".")


def target_sources(metadata: dict, package: str, m: dict) -> list[pathlib.Path]:
    ws = cargo_workspace(m)
    pkg = next((p for p in metadata.get("packages", []) if p["name"] == package), None)
    if pkg is None:
        return []
    kind = "lib" if m.get("unit_lib") else ("bin" if m.get("unit_bin") else "test")
    targets = [t for t in pkg.get("targets", []) if kind in t.get("kind", [])]
    if kind == "test":
        targets = [t for t in targets if t["name"] == m["target"]]
    elif kind == "bin":
        targets = [t for t in targets if t["name"] == m["target"]]
    return [pathlib.Path(t["src_path"]) for t in targets]


def preflight(mutations=None) -> list[str]:
    """Read-only preflight: unique anchors, existing files, existing cargo targets."""
    mutations = MUTATIONS if mutations is None else mutations
    errors = []
    seen_ids = set()
    meta_cache = {}
    env = cargo_env()
    for idx, m in enumerate(mutations, 1):
        label = f"#{idx} {m.get('id', '<no id>')}"
        mid = m.get("id", "")
        if not mid or mid in seen_ids:
            errors.append(f"{label}: missing or duplicate id")
        seen_ids.add(mid)
        rel = m.get("file", "")
        path = ROOT / rel
        if not path.is_file():
            errors.append(f"{label}: file missing: {rel}")
            continue
        fixed = m.get("fixed", "").replace("\r\n", "\n")
        old = m.get("old", fixed).replace("\r\n", "\n")
        new = m.get("new", "").replace("\r\n", "\n")
        if not fixed or not old or old == new:
            errors.append(f"{label}: empty anchor or unchanged old->new mutation")
            continue
        try:
            text = normalized(path.read_bytes())
        except (OSError, UnicodeDecodeError) as exc:
            errors.append(f"{label}: cannot decode {rel} as UTF-8: {exc}")
            continue
        for name, snippet in (("fixed", fixed), ("old", old)):
            count = text.count(snippet)
            if count != 1:
                errors.append(f"{label}: '{name}' must occur exactly once in {rel} (found {count})")
        ws = cargo_workspace(m)
        if ws not in meta_cache:
            cmd = ["cargo", "metadata", "--no-deps", "--offline", "--format-version", "1"]
            try:
                p = subprocess.run(
                    cmd, cwd=ws, env=env, capture_output=True, text=True, timeout=120
                )
                meta_cache[ws] = json.loads(p.stdout) if p.returncode == 0 else {"_error": p.stderr}
            except Exception as exc:
                meta_cache[ws] = {"_error": str(exc)}
        meta = meta_cache[ws]
        if "_error" in meta:
            errors.append(f"{label}: cargo metadata failed in {ws}: {meta['_error'].strip()[:200]}")
            continue
        pkg = m["package"]
        kind = "lib" if m.get("unit_lib") else ("bin" if m.get("unit_bin") else "test")
        target = next(
            (
                t
                for p in meta.get("packages", [])
                if p["name"] == pkg
                for t in p.get("targets", [])
                if kind in t.get("kind", [])
                and (kind == "lib" or t["name"] == m["target"])
            ),
            None,
        )
        if target is None:
            errors.append(f"{label}: cargo target missing: -p {pkg} --{kind} {m.get('target', '')}")
            continue
        srcs = target_sources(meta, pkg, m)
        if not srcs or not any(
            s.is_file() and f"fn {m['test']}(" in normalized(s.read_bytes()) for s in srcs
        ):
            errors.append(
                f"{label}: test '{m['test']}' not found in target source(s): "
                f"{[str(s.relative_to(ROOT)) for s in srcs if s.is_file()]}"
            )
    return errors


def run_cargo(m: dict, log_path: pathlib.Path, timeout_s: int) -> tuple[int, str, float]:
    cmd = cargo_cmd(m)
    env = cargo_env()
    t0 = time.time()
    rc = -9
    with open(log_path, "wb") as log:
        try:
            p = subprocess.run(
                cmd,
                cwd=cargo_workspace(m),
                env=env,
                stdout=log,
                stderr=subprocess.STDOUT,
                timeout=timeout_s,
            )
            rc = p.returncode
        except subprocess.TimeoutExpired as exc:
            proc = getattr(exc, "process", None)
            pid = getattr(proc, "pid", None)
            if pid and sys.platform == "win32":
                subprocess.run(
                    ["taskkill", "/PID", str(pid), "/T", "/F"],
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
                try:
                    proc.wait(timeout=15)
                except Exception:
                    pass
            elif proc is not None:
                try:
                    proc.kill()
                    proc.wait(timeout=15)
                except Exception:
                    pass
    output = log_path.read_bytes().decode("utf-8", errors="replace")
    return rc, output, round(time.time() - t0, 2)


def classify(rc: int, output: str) -> tuple[str, int]:
    match = PASS_RE.search(output or "")
    passed = int(match.group(1)) if match else 0
    infra = bool(INFRA_RE.search(output or "")) or "test result:" not in (output or "")
    if rc == 101 and "test result: FAILED" in (output or "") and not infra:
        return "red", passed
    if rc == 0 and passed > 0 and not infra:
        return "green", passed
    return "infra_error", passed


def run_one(m: dict, log_root: pathlib.Path, timeout_s: int) -> dict:
    path = ROOT / m["file"]
    raw = path.read_bytes()
    orig_sha = hashlib.sha256(raw).hexdigest()
    text = normalized(raw)
    fixed = m["fixed"].replace("\r\n", "\n")
    old = m.get("old", fixed).replace("\r\n", "\n")
    new = m["new"].replace("\r\n", "\n")
    if text.count(fixed) != 1 or text.count(old) != 1:
        return {
            "id": m["id"],
            "all_ok": False,
            "error": "anchor preflight failed at execution time",
            "source_sha256_restored": hashlib.sha256(path.read_bytes()).hexdigest() == orig_sha,
        }
    red_log = log_root / f"{m['id']}.red.log"
    green_log = log_root / f"{m['id']}.green.log"
    result = {
        "id": m["id"],
        "file": m["file"],
        "package": m["package"],
        "target": m["target"],
        "test": m["test"],
        "workspace": m.get("workspace", "."),
        "fixed": fixed,
        "old": old,
        "new": new,
        "description": m["description"],
        "cargo_command": " ".join(cargo_cmd(m)),
        "source_sha256_original": orig_sha,
        "red_output_log": str(red_log),
        "green_output_log": str(green_log),
    }
    try:
        path.write_bytes(restore_line_endings(text.replace(old, new, 1), raw))
        red_rc, red_out, red_s = run_cargo(m, red_log, timeout_s)
        red_class, red_passed = classify(red_rc, red_out)
        result.update(
            red_rc=red_rc,
            red_class=red_class,
            red_passed=red_passed,
            red_s=red_s,
            red_output_tail=red_out[-1400:],
        )
    finally:
        path.write_bytes(raw)
        restored_sha = hashlib.sha256(path.read_bytes()).hexdigest()
        result["source_sha256_restored"] = restored_sha == orig_sha
    green_rc, green_out, green_s = run_cargo(m, green_log, timeout_s)
    green_class, green_passed = classify(green_rc, green_out)
    result.update(
        green_rc=green_rc,
        green_class=green_class,
        green_passed=green_passed,
        green_s=green_s,
        green_output_tail=green_out[-600:],
    )
    result["all_ok"] = (
        red_class == "red"
        and green_class == "green"
        and result["source_sha256_restored"]
        and hashlib.sha256(path.read_bytes()).hexdigest() == orig_sha
    )
    return result


def write_summary(matrix: dict) -> None:
    lines = [
        "# P22 independent guard mutation gate summary",
        "",
        f"Scope: fixture-level red/green mutation checks only (NOT browser/security acceptance).",
        f"Declared mutations: {matrix['declared_count']}; executed: {matrix['executed_count']}; "
        f"passed: {matrix['passed']}/{matrix['executed_count']}.",
        f"Preflight errors: {len(matrix['preflight_errors'])}.",
        "",
        "| ID | File | Test | red rc | green rc | restore | result |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for r in matrix["results"]:
        lines.append(
            f"| `{r['id']}` | `{r.get('file', '')}` | `{r.get('test', '')}` | "
            f"{r.get('red_rc', '-')} ({r.get('red_class', '-')}) | "
            f"{r.get('green_rc', '-')} ({r.get('green_class', '-')}, "
            f"{r.get('green_passed', '-')} passed) | "
            f"{r.get('source_sha256_restored', False)} | "
            f"{'OK' if r.get('all_ok') else 'FAIL'} |"
        )
    lines.append("")
    MATRIX_MD.write_text("\n".join(lines), encoding="utf-8")


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description="Independent P22 guard red/green mutation gate")
    mode = ap.add_mutually_exclusive_group(required=True)
    mode.add_argument("--preflight", action="store_true", help="read-only preflight")
    mode.add_argument("--all", action="store_true", help="run all declared mutations")
    mode.add_argument("--filter", metavar="ID", help="run mutation id or id substring")
    ap.add_argument("--timeout", type=int, default=DEFAULT_TIMEOUT_S, help="per-cargo timeout (s)")
    args = ap.parse_args(argv)

    errors = preflight(MUTATIONS)
    if args.preflight:
        print(json.dumps({"mode": "preflight", "declared_count": len(MUTATIONS), "errors": errors},
                         indent=2, ensure_ascii=False))
        return 0 if not errors else 2
    if errors:
        print(json.dumps({"mode": "run", "preflight_errors": errors}, indent=2, ensure_ascii=False))
        return 2

    selected = MUTATIONS if args.all else [
        m for m in MUTATIONS if args.filter in m["id"]
    ]
    if not selected:
        print(f"ERROR: --filter '{args.filter}' matched no mutation", file=sys.stderr)
        return 2
    log_root = pathlib.Path(os.environ.get("P22_GUARD_LOG_DIR", str(DEFAULT_LOG_ROOT)))
    log_root.mkdir(parents=True, exist_ok=True)
    results = []
    for m in selected:
        r = run_one(m, log_root, args.timeout)
        results.append(r)
        print(
            f"[{ 'OK' if r['all_ok'] else 'FAIL' }] {m['id']}: "
            f"red={r.get('red_rc')}/{r.get('red_class')} "
            f"green={r.get('green_rc')}/{r.get('green_class')} "
            f"passed={r.get('green_passed')} sha_restored={r.get('source_sha256_restored')}",
            flush=True,
        )
    # Accumulate real results across sequential --filter runs so the matrix
    # reflects every mutation actually measured in this worktree.
    merged = {}
    if MATRIX_JSON.is_file():
        try:
            prior = json.loads(MATRIX_JSON.read_text(encoding="utf-8"))
            if prior.get("declared_ids") == [m["id"] for m in MUTATIONS]:
                valid = set(m["id"] for m in MUTATIONS)
                for r in prior.get("results", []):
                    if r.get("id") in valid:
                        merged[r["id"]] = r
        except (OSError, ValueError):
            pass
    for r in results:
        merged[r["id"]] = r
    ordered = [merged[m["id"]] for m in MUTATIONS if m["id"] in merged]
    matrix = {
        "gate": "P22 independent guard gate (ADV-03 / ADV-13)",
        "declared_count": len(MUTATIONS),
        "declared_ids": [m["id"] for m in MUTATIONS],
        "executed_count": len(ordered),
        "passed": sum(1 for r in ordered if r["all_ok"]),
        "preflight_errors": errors,
        "results": ordered,
        "note": (
            "Fixture-level mutation evidence only; NOT browser compatibility, "
            "OS sandbox, or security acceptance."
        ),
    }
    RESULTS_DIR.mkdir(parents=True, exist_ok=True)
    MATRIX_JSON.write_text(json.dumps(matrix, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    write_summary(matrix)
    print(f"Matrix: {MATRIX_JSON}")
    print(f"Summary: {MATRIX_MD}")
    return 0 if all(r["all_ok"] for r in results) else 1


if __name__ == "__main__":
    sys.exit(main())
