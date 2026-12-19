# AIWEB — Agent-Native Parallel Web Engine / controlled Rust POC v0.1

**This is a source-code and test-design starter, NOT a production browser engine.**

> **2026-12-18 progress**: Added `docs/WBS_v1.0.md` (43 work packages across R0–R4, governance, test and ops). Advanced three R0/R1 gaps with real regressions: `task.rs` (lifecycle + orthogonal effects_state + cancel tree), `action_status.rs` (structured ActionStatus wire contract), `capability_manifest.rs` (capability discovery). The toolchain IS available here; tests were really executed: 53 passed / 0 failed (2 fixture stress tests pass explicitly but are not ST evidence). See `evidence/execution_2026-12-18.json`. **Still no browser engine / sandbox / public-internet capability; release gate remains BLOCKED.**

Chinese guide: [README.zh-CN.md](README.zh-CN.md). WBS: `docs/WBS_v1.0.md`. Full test design: `docs/design/Test_Design_UT_IT_ST_v1.0.md` and `docs/design/Test_Traceability_v1.0.xlsx`.

## Run

```bash
cargo test --workspace --all-targets
cargo run -p aiwebctl -- capabilities
cargo run -p aiwebctl -- manifest       # structured capability discovery (IF-009)
cargo run -p aiwebctl -- task-demo      # task lifecycle + orthogonal effects_state
cargo run -p aiwebctl -- status-demo    # structured ActionStatus wire contract
cargo run -p aiwebctl -- demo
python3 tests/scripts/validate_traceability.py
python3 tests/scripts/validate_wbs.py
bash tests/scripts/run_all.sh
```

The Rust core uses only the Rust standard library. On Windows run `tests/scripts/run_all.ps1`. To run the separate Chromium *oracle* suite, install dependencies in `tests/playwright/` and run `npm test` after installing the Chromium browser.

## Code

- `graph`: DAG rejection and topological order
- `scheduler`: bounded per-tenant round-robin and budget tokens (not OS resource enforcement)
- `state`, `action`: version-vector strict CAS, fixture locator and single-dispatch guard
- `task`: task lifecycle state machine, orthogonal `effects_state`, cancel tree without orphans (WP-2.04)
- `action_status`: structured ActionStatus wire contract — dispatch/transport/business separated (WP-3.06)
- `capability_manifest`: machine-queryable capability discovery with explicit UNSUPPORTED_FEATURE (WP-3.07)
- `effects`: in-memory idempotency/effect journal, uncertainty without auto replay
- `security`: simulated authenticated-channel / lease / permit checks, never opens sockets
- `events`, `time`: per-stream gap and boot-scoped monotonic comparisons
- `capabilities`: authoritative unsupported feature list

## Not implemented

HTML5/DOM real parser, JavaScript VM, Web Agent event loop, CSS/layout, paint, native Playwright driver, network broker, process sandbox, durable effect storage, real browser navigation, WPT compatibility, and real Chrome-comparative benchmarks. **Do not use this prototype to browse untrusted websites or execute untrusted scripts.**

The source is explicitly limited to fixture semantics; neither `cargo test` success nor the Chromium-only Playwright oracle tests count as native browser correctness or security certification.

## Verification & status

- Rust fixture tests really executed (cargo 1.99.1): 53 passed / 0 failed — 33 unit + 6 new R0/R1 integration + 14 existing red regressions; 2 fixture stress tests pass explicitly but are NOT ST evidence.
- The 34+22 planned group/red cases remain `未执行`: passing unit fixtures is not group-level acceptance.
- Static gates pass (traceability, WBS, inventory, bash syntax). `release_gate.py` still returns 4 (BLOCKED) because `verified_execution.json` is absent; docs and scripts cannot replace real sandbox evidence.
- ST/SEC/WPT/PERF and public-internet browsing are not executed/open; DEC-* and ADR-* are unsigned, so tentative interfaces are not stable public APIs.

## Governance

Requirements v1.1, basic design v1.1, and detailed design v1.1 are bundled as upstream copies in `docs/upstream/`. Primary reference `AIPWE-DD-001`; 157 upstream IDs and 81 DD IDs are preserved. WBS v1.0 (`docs/WBS_v1.0.md`) decomposes the work into 43 tracked work packages across R0–R4. `tests/scripts/release_gate.py` fails closed by default.
