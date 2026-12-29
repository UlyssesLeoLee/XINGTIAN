#!/usr/bin/env python3
"""Read-only supply-chain / license consistency gate for XINGTIAN (AIWEB).

Validates:
  * Cargo.lock: exactly the five workspace packages, no `source =` (zero third-party crates).
  * docs/supply_chain/SBOM.json: no third-party crates, components match Cargo.lock,
    workspace license declaration matches root Cargo.toml.
  * member crates' effective license matches the workspace license.
  * LICENSE text vs declared license: a MIT-only LICENSE text combined with a non-`MIT`
    declaration is a mismatch; while it persists, the owner-decision memo must exist,
    stay DRAFT_PENDING_OWNER_SIGNATURE with a blank signature line, and
    LICENSE_MATRIX.md must document the difference.

This script NEVER writes or modifies any file. Uses Python 3 standard library only.
Exit code 0 = consistent or mismatch properly documented pending owner decision; 1 = failure.
"""
from __future__ import annotations

import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
EXPECTED_PACKAGES = {
    "aiweb-core": "0.1.0",
    "aiwebctl": "0.1.0",
    "aiweb-console": "0.1.0",
    "aiweb-headed": "0.1.0",
    "aiweb-ego": "0.1.0",
}
EXPECTED_SCHEMA = "aiweb-sbom/v1"
EXPECTED_MEMO_STATUS = "DRAFT_PENDING_OWNER_SIGNATURE"


class GateError(Exception):
    """Readable validation failure."""


def fail(message: str) -> None:
    raise GateError(message)


def read_text(rel: str) -> str:
    path = ROOT / rel
    if not path.is_file():
        fail(f"missing required file: {rel}")
    try:
        return path.read_text(encoding="utf-8")
    except OSError as exc:
        fail(f"cannot read {rel}: {exc}")


def strip_comment(line: str) -> str:
    """Strip a TOML/INI style comment outside of quotes (sufficient for simple manifests)."""
    out = []
    in_str = False
    quote = ""
    escaped = False
    for ch in line:
        if in_str:
            out.append(ch)
            if escaped:
                escaped = False
            elif ch == "\\" and quote == '"':
                escaped = True
            elif ch == quote:
                in_str = False
        else:
            if ch in ('"', "'"):
                in_str = True
                quote = ch
                out.append(ch)
            elif ch == "#":
                break
            else:
                out.append(ch)
    return "".join(out).strip()


def unquote(value: str) -> str:
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] and value[0] in ('"', "'"):
        return value[1:-1]
    return value


def load_toml(rel: str) -> dict:
    text = read_text(rel)
    try:
        import tomllib  # Python 3.11+ standard library
    except ImportError:  # pragma: no cover - fallback for older stdlib
        return parse_simple_toml(text, rel)
    try:
        return tomllib.loads(text)
    except Exception as exc:
        fail(f"cannot parse {rel}: {exc}")


def parse_simple_toml(text: str, rel: str) -> dict:
    """Very small TOML subset parser: tables, string/bool/int values."""
    data: dict = {}
    current = data
    for raw in text.splitlines():
        line = strip_comment(raw)
        if not line:
            continue
        if line.startswith("[") and line.endswith("]"):
            current = data
            for part in line[1:-1].strip().split("."):
                current = current.setdefault(part.strip(), {})
            continue
        if "=" not in line:
            fail(f"cannot parse line in {rel}: {raw!r}")
        key, _, raw_val = line.partition("=")
        key = key.strip()
        val = raw_val.strip()
        if val == "true":
            parsed: object = True
        elif val == "false":
            parsed = False
        elif val.startswith("[") and val.endswith("]"):
            parsed = [unquote(v) for v in val[1:-1].split(",") if v.strip()]
        else:
            parsed = unquote(val)
        current[key] = parsed
    return data


def parse_cargo_lock(rel: str) -> list[dict]:
    """Parse [[package]] blocks from Cargo.lock."""
    text = read_text(rel)
    packages: list[dict] = []
    block: dict | None = None
    array_depth = 0
    for raw in text.splitlines():
        line = strip_comment(raw)
        if not line:
            continue
        if array_depth > 0:
            # Inside a multi-line array value (e.g. `dependencies = [` ... `]`); skip its items.
            array_depth += line.count("[") - line.count("]")
            continue
        if line == "[[package]]":
            block = {"name": None, "version": None, "source": None, "keys": set()}
            packages.append(block)
            continue
        if line.startswith("["):
            # Any other table header ends the current package block (e.g. [metadata]).
            block = None
            continue
        if block is not None and "=" in line:
            key, _, raw_val = line.partition("=")
            key = key.strip()
            block["keys"].add(key)
            if key in ("name", "version"):
                block[key] = unquote(raw_val)
            elif key == "source":
                block[key] = raw_val.strip()
            if raw_val.count("[") > raw_val.count("]"):
                array_depth = raw_val.count("[") - raw_val.count("]")
    return packages


def validate_lockfile() -> set[tuple[str, str]]:
    packages = parse_cargo_lock("Cargo.lock")
    if not packages:
        fail("Cargo.lock contains no [[package]] blocks")
    found: dict[str, str] = {}
    for pkg in packages:
        name, version = pkg.get("name"), pkg.get("version")
        if not name or not version:
            fail(f"Cargo.lock [[package]] block missing name/version: {pkg}")
        if "source" in pkg["keys"] or pkg.get("source") is not None:
            fail(f"Cargo.lock package {name} has a `source` entry (third-party crate not allowed): {pkg.get('source')}")
        if name in found:
            fail(f"Cargo.lock lists duplicate package {name}")
        found[name] = version
    if found != EXPECTED_PACKAGES:
        fail(f"Cargo.lock packages mismatch: expected {EXPECTED_PACKAGES}, got {found}")
    print("OK: Cargo.lock has exactly five workspace packages (aiweb-core, aiwebctl, aiweb-console, aiweb-headed, aiweb-ego 0.1.0); no source entries; 0 third-party crates")
    return {(n, v) for n, v in found.items()}


def validate_sbom(lock_set: set[tuple[str, str]]) -> dict:
    rel = "docs/supply_chain/SBOM.json"
    text = read_text(rel)
    try:
        sbom = json.loads(text)
    except json.JSONDecodeError as exc:
        fail(f"cannot parse {rel}: {exc}")
    if sbom.get("schema") != EXPECTED_SCHEMA:
        fail(f"{rel}: schema is {sbom.get('schema')!r}, expected {EXPECTED_SCHEMA!r}")
    third_party = sbom.get("third_party_crates")
    if third_party != []:
        fail(f"{rel}: third_party_crates must be an empty list, got {third_party!r}")
    components = sbom.get("components")
    if not isinstance(components, list) or not components:
        fail(f"{rel}: components missing or empty")
    comp_set: set[tuple[str, str]] = set()
    for comp in components:
        if not isinstance(comp, dict) or not comp.get("name") or not comp.get("version"):
            fail(f"{rel}: component missing name/version: {comp!r}")
        comp_set.add((str(comp["name"]), str(comp["version"])))
    if comp_set != lock_set:
        fail(f"{rel}: components {sorted(comp_set)} do not match Cargo.lock packages {sorted(lock_set)}")
    declared = sbom.get("workspace", {}).get("workspace_package_license_declaration")
    root_manifest = load_toml("Cargo.toml")
    root_license = root_manifest.get("workspace", {}).get("package", {}).get("license")
    if not isinstance(root_license, str) or not root_license.strip():
        fail("Cargo.toml: [workspace.package] license is missing or not a string")
    if declared != root_license:
        fail(f"{rel}: workspace_package_license_declaration {declared!r} != Cargo.toml workspace license {root_license!r}")
    print(f"OK: SBOM.json third_party_crates = []; components match Cargo.lock; workspace declaration matches Cargo.toml ({root_license!r})")
    return {"declared": root_license, "root_manifest": root_manifest}


def validate_members(root_manifest: dict, root_license: str) -> None:
    workspace = root_manifest.get("workspace", {})
    members = workspace.get("members")
    if not isinstance(members, list) or not members:
        fail("Cargo.toml: [workspace] members missing or empty")
    for member in members:
        rel = f"{member}/Cargo.toml"
        manifest = load_toml(rel)
        pkg = manifest.get("package", {})
        lic = pkg.get("license")
        if isinstance(lic, str):
            effective = lic
        elif isinstance(lic, dict) and lic.get("workspace") is True:
            effective = root_license
        else:
            fail(f"{rel}: [package] license missing (neither a string nor `license.workspace = true`)")
        if effective != root_license:
            fail(f"{rel}: effective license {effective!r} != workspace license {root_license!r}")
    print(f"OK: {len(members)} member crates inherit/declare license consistent with workspace ({root_license!r})")


def line_is_blank_signature(memo: str, label_pattern: str) -> bool:
    """True when a line with the label ends in a non-empty underscore run followed only by whitespace."""
    pattern = re.compile(rf"^.*(?:{label_pattern})\s*_{{3,}}\s*$", re.MULTILINE)
    return pattern.search(memo) is not None


def validate_mismatch_documented() -> str:
    memo_rel = "docs/supply_chain/LICENSE_DECISION_MEMO.md"
    missing: list[str] = []
    if not (ROOT / memo_rel).is_file():
        missing.append(f"{memo_rel} does not exist")
    else:
        memo = read_text(memo_rel)
        if not re.search(rf"^status:\s*[\"']?{EXPECTED_MEMO_STATUS}[\"']?\s*$", memo, re.MULTILINE):
            missing.append(f"{memo_rel} does not declare frontmatter `status: {EXPECTED_MEMO_STATUS}`")
        if not line_is_blank_signature(memo, r"签署[：:]"):
            missing.append(f"{memo_rel} has no blank signature line matching `签署：___` (underscore-only tail)")
        if not line_is_blank_signature(memo, r"日期[：:]"):
            missing.append(f"{memo_rel} has no blank date line matching `日期：___` (underscore-only tail)")
        if re.search(r"status:\s*[\"']?(?:SIGNED|APPROVED|FINAL)\b", memo, re.MULTILINE | re.IGNORECASE):
            missing.append(f"{memo_rel} appears to be marked SIGNED/APPROVED/FINAL")
    matrix_rel = "docs/supply_chain/LICENSE_MATRIX.md"
    if not (ROOT / matrix_rel).is_file():
        missing.append(f"{matrix_rel} does not exist")
    else:
        matrix = read_text(matrix_rel)
        if "MIT OR Apache-2.0" not in matrix:
            missing.append(f"{matrix_rel} does not mention `MIT OR Apache-2.0`")
        if "差异" not in matrix:
            missing.append(f"{matrix_rel} does not document the difference (`差异`)")
    if missing:
        fail("license mismatch is not properly documented pending owner decision: " + "; ".join(missing))
    print("OK: license mismatch documented in LICENSE_DECISION_MEMO.md (status DRAFT_PENDING_OWNER_SIGNATURE, signature blank) and LICENSE_MATRIX.md")
    return "mismatch_documented_pending_owner_decision"


def main() -> int:
    lock_set = validate_lockfile()
    sbom_info = validate_sbom(lock_set)
    root_license = sbom_info["declared"]
    validate_members(sbom_info["root_manifest"], root_license)

    license_text = read_text("LICENSE")
    license_is_mit = "MIT License" in license_text
    declared_is_plain_mit = root_license.strip() == "MIT"
    declared_mentions_apache = "Apache" in root_license
    apache_texts = [p.name for p in ROOT.iterdir() if p.is_file() and "APACHE" in p.name.upper()] if ROOT.is_dir() else []

    if license_is_mit and not declared_is_plain_mit:
        print(f"license_consistency: LICENSE text is MIT but declared license is {root_license!r}; mismatch detected")
        state = validate_mismatch_documented()
        print(f"license_consistency: {state}")
    elif not license_is_mit:
        fail("LICENSE does not contain `MIT License`; unsupported license text, owner review required")
    elif declared_mentions_apache and not apache_texts:
        # Defensive: a declared Apache term without any Apache text file is also an unresolved mismatch.
        print(f"license_consistency: declared {root_license!r} but no Apache license text file found")
        state = validate_mismatch_documented()
        print(f"license_consistency: {state}")
    else:
        if declared_is_plain_mit:
            state = "consistent"
            print(f"OK: LICENSE text is MIT and declared license is {root_license!r}")
            print("license_consistency: consistent")
            if apache_texts:
                print(f"note: Apache text file(s) present ({', '.join(sorted(apache_texts))}) but declaration is plain MIT; informational only")
        else:
            fail(f"LICENSE text is not MIT and declared license {root_license!r} is not covered by this gate")

    package_count = len(lock_set)
    print(f"OK: supply chain consistent; {package_count} workspace packages, 0 third-party crates; license_consistency={state}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except GateError as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        sys.exit(1)
    except Exception as exc:  # keep failures readable, never a silent pass
        print(f"FAIL: unexpected error: {type(exc).__name__}: {exc}", file=sys.stderr)
        sys.exit(1)
