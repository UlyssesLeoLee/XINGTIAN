# AIWEB — Agent-Native Parallel Web Engine / controlled Rust POC v0.1

**This is a source-code and test-design starter, NOT a production browser engine.**

> **2026-12-19 progress**: All 13 Phase-1 WBS work packages (`docs/WBS_Phase1_v1.0.md`) are now delivered. Seven subagents in parallel git worktrees completed P1-02/06/07/08/11/12/13; every branch was rebased onto `dev` and merged. New fixture modules: `page.rs` (page/realm generations + agent-loop ordering), `snapshot.rs` (versioned semantic snapshot/diff), `locator.rs` (dynamic locator + strict CAS arbitration); plus DEC-13/DEC-05 draft dossiers, an 8/8 mutation red-green gate, a real Chromium oracle bootstrap (2/2 reference tests), and a SEC negative catalog. Full verification: **156 passed / 0 failed**. **All ADR/DEC remain unsigned; 56 planned group cases remain unexecuted; release gate remains BLOCKED.** See `evidence/execution_2026-12-19_p1_wave2.md`.

> **2026-12-18 progress**: Added `docs/WBS_v1.0.md` (44 work packages across R0–R4, governance, test and ops). Four subagents worked in parallel git worktrees; each branch was rebased onto `dev` and merged. Seven work packages advanced with real regressions: `task.rs` (lifecycle + orthogonal effects_state), `action_status.rs` (structured wire contract), `capability_manifest.rs` (capability discovery), `context.rs` (context isolation lifecycle), `error_codes.rs` (API error → HTTP semantics), `event_cursor.rs` (multi-stream cursor barrier), `storage_key.rs` (partitioned storage isolation). Full verification: **100 passed / 0 failed** (2 fixture stress tests ignored by design, not ST evidence). See `evidence/execution_2026-12-18.json` and `evidence/execution_2026-12-18_parallel.md`. **Still no browser engine / sandbox / public-internet capability; release gate remains BLOCKED.**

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
- `context`: context isolation lifecycle — tenant-bound handles, generations, 1000× cleanup (WP-3.01)
- `error_codes`: API error → HTTP semantics and retry policy; uncertain effects never auto-replay (WP-2.05)
- `event_cursor`: multi-stream cursor with watermarks/barrier and EVENT_GAP recovery (WP-4.07)
- `storage_key`: partition key isolation across tenant/site/generation with zero residue (WP-3.09)
- `effects`: in-memory idempotency/effect journal, uncertainty without auto replay
- `security`: simulated authenticated-channel / lease / permit checks, never opens sockets
- `events`, `time`: per-stream gap and boot-scoped monotonic comparisons
- `capabilities`: authoritative unsupported feature list

## Not implemented

HTML5/DOM real parser, JavaScript VM, Web Agent event loop, CSS/layout, paint, native Playwright driver, network broker, process sandbox, durable effect storage, real browser navigation, WPT compatibility, and real Chrome-comparative benchmarks. **Do not use this prototype to browse untrusted websites or execute untrusted scripts.**

The source is explicitly limited to fixture semantics; neither `cargo test` success nor the Chromium-only Playwright oracle tests count as native browser correctness or security certification.

## Verification & status

- Rust fixture tests really executed (cargo 1.99.1, isolated target dir): **156 passed / 0 failed** — 75 unit + 11 adversarial-review regressions (mutation-verified: 8/8 revert-to-red, restore-to-green) + 70 integration/red suites (context 5 / error_codes 6 / event_cursor 5 / storage_key 5 / locator 8 / page 7 / snapshot 8 / types_ports 6 / R0-R1 6 / legacy red 14); 2 fixture stress tests ignored by design, NOT ST evidence. See `evidence/red_green_report_2026-12-18.md` and `tests/results/red_green_matrix.json`.
- Chromium oracle really bootstrapped (2026-12-19): Playwright 1.56.1 + Chromium 141.0.7390.37 installed, oracle reference tests 2 passed / 0 failed. The oracle runs real Chromium, NOT aiweb-native; it proves nothing about native engine compatibility. See `evidence/chromium_oracle_bootstrap_2026-12-19.md`.
- The 34+22 planned group/red cases remain `未执行`: passing unit fixtures is not group-level acceptance.
- Static gates pass (traceability, WBS, inventory, bash syntax). `release_gate.py` still returns 4 (BLOCKED) because `verified_execution.json` is absent; docs and scripts cannot replace real sandbox evidence.
- ST/SEC/WPT/PERF and public-internet browsing are not executed/open; DEC-* and ADR-* are unsigned, so tentative interfaces are not stable public APIs.

## Governance

Requirements v1.1, basic design v1.1, and detailed design v1.1 are bundled as upstream copies in `docs/upstream/`. Primary reference `AIPWE-DD-001`; 157 upstream IDs and 81 DD IDs are preserved. WBS v1.0 (`docs/WBS_v1.0.md`) decomposes the work into 44 tracked work packages across R0–R4. `tests/scripts/release_gate.py` fails closed by default.
