# AIWEB — Agent-Native Parallel Web Engine / controlled Rust POC v0.1

**This is a source-code and test-design starter, NOT a production browser engine.**

> **2026-12-20 (P6) progress**: All 5 Phase-6 WBS work packages (`docs/WBS_Phase6_v1.0.md`, 4 gates) were delivered as a **scenario workbench on the localhost fixture console** (plan baseline `a222939`). Independent worktrees/branches implemented and merged sequentially: P6-01 scenario runner + scenario API (branch `wp-p6-01`, commit `d81b96a`, merge `6914961`; `apps/aiweb-console/src/scenarios.rs` with 8 scenarios, `src/api.rs` adding `GET /api/scenarios` and `POST /api/run`, `tests/scenario_runner_regressions.rs` 10 tests, `tests/console_scenarios_regressions.rs` 10 tests); P6-02 scenario panel UI (branch `wp-p6-02`, commit `0893cb2`, merge `ea262af`; `src/ui.rs` extension, `tests/ui_scenarios_regressions.rs` 8 tests); P6-03 SEC negative catalog v1.4 (branch `wp-p6-03`, commit `4c91720`, merge `babe072`; `docs/design/SEC_Negative_Catalog_v1.4.md`, AIPWE-SEC-CAT-005, 3 sections, 28 scenarios / 28 guards, `tests/scripts/validate_sec_catalog_v14.py`, v14 line in `run_all.sh`; v1.0..v1.3 whole-file SHA-256 unchanged); P6-04 red-green gate 19→23 (branch `wp-p6-04`, commit `1b3a0a8`, merge `5923bfd`; optional `package` field defaulting to `aiweb-core`, new mutations #20 unknown scenario→200, #21 unknown invoke command accepted, #22 nosniff header dropped, #23 request-size cap removed); P6-05 is this documentation/evidence sync (branch `wp-p6-05`). The 8 scenario ids in fixed order are `origin-isolation`, `ssrf-guard`, `credential-broker`, `resource-limits`, `network-broker`, `sandbox-admission`, `handoff`, `page-ownership`. Existing routes `GET /`, `GET /api/health`, `GET /api/capabilities`, `POST /api/invoke` remain unchanged. Independent verification in this worktree (`CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p6-05`): **667 passed / 0 failed / 2 ignored** from `cargo test --workspace --all-targets --quiet` (2 stress fixtures ignored by design; 37 test targets), `cargo fmt --all -- --check` rc=0, `cargo clippy --workspace --all-targets -- -D warnings` rc=0, all **13** offline validators rc=0, red-green gate **19→23** with **23/23** red→green (measured by P6-04 in its isolated worktree; `tests/results/red_green_matrix.json` has 23 entries and `all_passed=true`), `release_gate.py` rc=4 (BLOCKED, `verified_execution.json` absent). **The `aiweb-console` crate has no lib target — `cargo test -p aiweb-console --lib` is N/A (rc=101), not a failure.** **All four P6 gates remain unachieved; ADR/DEC and LICENSE decisions remain unsigned; 56 planned group cases remain unexecuted.** **This is scenario orchestration and display in a local loopback fixture console — NOT a real headless browser / DOM / JS implementation, NOT browser-compatibility evidence and NOT security acceptance; scenarios only sequence existing fixtures and add no security semantics.** See `evidence/execution_2026-12-20_p6_workbench.md`.
>
> **2026-12-20 (P5) progress**: All 3 Phase-5 WBS work packages (`docs/WBS_Phase5_v1.0.md`, 4 gates) were delivered as a **localhost-only fixture console**. Two worktrees worked in parallel: P5-01 (loopback HTTP service + JSON invoke API, branch `wp-p5-01`, commit `224b5fd`, merge `4144027`) and P5-02 (embedded HTML control panel, branch `wp-p5-02`, commit `9c2ebaf`, merge `943a041`); P5-03 is this documentation/evidence sync. Full independent verification: **554 passed / 0 failed** (from `cargo test --workspace --all-targets --quiet`, 2 stress fixtures ignored by design), `cargo fmt --all -- --check` rc=0, `cargo clippy --workspace --all-targets -- -D warnings` rc=0, `validate_wbs_phase5.py` + `validate_supply_chain.py` rc=0, `release_gate.py` rc=4 (BLOCKED). **The `aiweb-console` crate has no lib target — it is binary-only (`main.rs`); `cargo test -p aiweb-console --lib` is N/A (rc=101) and is NOT a failure. Console coverage runs via `--bin aiweb-console` or `--workspace --all-targets`.** **This is a local loopback control panel, NOT a real headless browser / DOM / JS implementation, NOT browser-compatibility evidence and NOT security acceptance. All four P5 gates remain unachieved (`verified_execution.json` absent); ADR/DEC and LICENSE decisions remain unsigned; 56 planned group cases remain unexecuted.** See `evidence/execution_2026-12-20_p5_console.md`.
>
> **2026-12-19 (P4) progress**: All 8 Phase-4 WBS work packages (`docs/WBS_Phase4_v1.0.md`, 4 gates) were delivered. Six security-boundary fixtures (P4-01..06) ran in parallel git worktrees (branches `wp-p4-01`..`wp-p4-06`, commits `60148c7`/`20e54e3`/`909c20f`/`f94432f`/`6260c76`/`0aa2ecc`), each rebased onto `dev` and merged in order (merge commits `172ab05`..`08cb6ad`); P4-07 (SEC negative catalog v1.3 + `validate_sec_catalog_v13.py`, branch `wp-p4-07`, commit `f3d6a21`, merge `9fcfca6`) and P4-08 (red-green gate 15→19 and delivery sync, branch `wp-p4-08`, commit `e46ba94`, merge `fd3495a`) followed in a second wave; final `dev` verification was rerun independently in the main workspace. New controlled in-process fixtures: `origin_isolation.rs` (site lock / origin binding and response partition), `ssrf_guard.rs` (deny-by-default URL classification), `credential_broker.rs` (short-lived context-bound credential handles), `resource_limits.rs` (numeric resource admission with conservative signal-divergence rejection), `network_broker.rs` (dual permission gate and effect intent), `sandbox_admission.rs` (fail-closed capability snapshot) — semantic references only, no real OS sandbox, DNS/socket, credential storage or browser. Full verification: **515 passed / 0 failed** (265 unit + 250 integration/red; 2 stress fixtures ignored by design), clippy/fmt clean, ten registered validators rc=0, **19/19** mutations red→green (P4-01/03/04/06 added). **All ADR/DEC and the LICENSE decision remain unsigned; 56 planned group cases remain unexecuted; release gate remains BLOCKED (rc=4); all four P4 gates remain unachieved (`verified_execution.json` absent); P4 claims no security acceptance, sandbox readiness or requirement coverage.** See `evidence/execution_2026-12-19_p4_parallel.md` and `tests/results/red_green_matrix.json`.
>
> **2026-12-19 (P3) progress**: All 10 Phase-3 WBS work packages (`docs/WBS_Phase3_v1.0.md`, 4 gates) were delivered. Seven fixture packages (P3-01..07) ran in parallel git worktrees by subagents, each rebased onto `dev` and merged; P3-08 (SEC negative catalog v1.2: 50 scenarios / 66 guards; v1.0 and v1.1 untouched, verified by whole-file SHA-256) and P3-09 (mutation gate 11→15) followed in a second wave; P3-10 is an unsigned ego(lite) capability-alignment research memo. New controlled in-process fixtures: `agent_card.rs` (A2A Agent Card manifest), `a2a_task.rs` (A2A task lifecycle), `handoff.rs` (human takeover/handoff with epoch fencing), `context_budget.rs` (abstract token budget, explicit compaction), `observation_ref.rs` (ephemeral refs invalidated by snapshot/page generation), `page_ownership.rs` (user pages protected, Space registry; NOT account/cookie isolation), `experience.rs` (success-only distillation, scoped replay) — semantic references only, no A2A protocol, DOM/JS, network, sandbox, tokenizer or persistence. Full verification: **376 passed / 0 failed** (180 unit + 196 integration/red; 2 stress fixtures ignored by design), clippy/fmt clean, eight validators rc=0, 15/15 mutations red→green. **All ADR/DEC and the LICENSE decision remain unsigned; 56 planned group cases remain unexecuted; release gate remains BLOCKED (rc=4); P3 claims no requirement coverage, no A2A conformance and no competitor parity.** See `evidence/execution_2026-12-19_p3_parallel.md`; review-fix baseline in `evidence/execution_2026-12-19_p3_review_fix.md`.
>
> **2026-12-19 (P2) progress**: All 8 work packages of the Phase-2 WBS (`docs/WBS_Phase2_v1.0.md`, 4 gates) were delivered in two parallel waves of subagent worktrees, each rebased onto `dev` and merged. New controlled in-process fixtures: `clock_lease.rs` (lease expiry, monotonic epoch fencing, rollback/cross-boot rejection), `effect_journal.rs` (append-only effect journal, crash recovery, uncertain never retry-safe), `negotiation.rs` (version/feature negotiation, no implicit downgrade), `fair_queue.rs` (weighted quota round-robin, work-conserving, starvation bound), `audit_trail.rs` (redaction, bounded retention with `dropped` counter, tenant isolation, hash chain). Plus `docs/supply_chain/LICENSE_DECISION_MEMO.md` (A/B/C options, unsigned; `LICENSE` and `Cargo.toml` untouched) with `validate_supply_chain.py`, SEC negative catalog v1.1 (50 scenarios) with `validate_sec_catalog.py`, and the red-green mutation gate extended 8→11. Full verification: **240 passed / 0 failed** (110 unit + 130 integration/red; 2 stress fixture ignored by design), clippy/fmt clean, six validators rc=0, 11/11 mutations red→green. **All ADR/DEC and the LICENSE decision remain unsigned; 56 planned group cases remain unexecuted; release gate remains BLOCKED (rc=4).** No real DOM/JS/network/sandbox/durability capability was added. See `evidence/execution_2026-12-19_p2_parallel.md`.
>
> **2026-12-19 (P1) progress**: All 13 Phase-1 WBS work packages (`docs/WBS_Phase1_v1.0.md`) are delivered. Seven subagents in parallel git worktrees completed P1-02/06/07/08/11/12/13; every branch was rebased onto `dev` and merged. New fixture modules: `page.rs` (page/realm generations + agent-loop ordering), `snapshot.rs` (versioned semantic snapshot/diff), `locator.rs` (dynamic locator + strict CAS arbitration); plus DEC-13/DEC-05 draft dossiers, an 8/8 mutation red-green gate, a real Chromium oracle bootstrap (2/2 reference tests), and a SEC negative catalog. Full verification: **156 passed / 0 failed**. **All ADR/DEC remain unsigned; 56 planned group cases remain unexecuted; release gate remains BLOCKED.** See `evidence/execution_2026-12-19_p1_wave2.md`.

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
python3 tests/scripts/validate_wbs_phase1.py
python3 tests/scripts/validate_wbs_phase2.py
python3 tests/scripts/validate_wbs_phase3.py
python3 tests/scripts/validate_supply_chain.py
python3 tests/scripts/validate_sec_catalog.py
python3 tests/scripts/validate_sec_catalog_v12.py
bash tests/scripts/run_all.sh
```

The Rust core uses only the Rust standard library. On Windows run `tests/scripts/run_all.ps1`. To run the separate Chromium *oracle* suite, install dependencies in `tests/playwright/` and run `npm test` after installing the Chromium browser.

## Phase 5 fixture console (localhost only)

```bash
cargo run -p aiweb-console
```

The console binds to `127.0.0.1` on port **8787** by default; override the port with the `AIWEB_CONSOLE_PORT` environment variable (a non-zero `u16`). It serves an embedded HTML page and a small JSON API using only the Rust standard library — no outbound connections, no external assets, no real browser engine.

API routes:

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/` | Embedded HTML control panel (no external scripts/fonts/styles) |
| `GET` | `/api/health` | `{"status":"ok","engine":"fixture-console","acceptance":"fixture_only"}` |
| `GET` | `/api/capabilities` | JSON capability manifest from `aiweb_core::capability_manifest` |
| `POST` | `/api/invoke` | Body `{"command":"capabilities\|demo\|task-demo\|status-demo"}`; unknown command → 400 `{"ok":false,"error":"unknown_command"}` |

This console is **not** a headless browser, DOM/JS implementation, browser-compatibility test or security acceptance artifact. It only invokes controlled in-process fixtures for display. The `aiweb-console` crate has no lib target; `cargo test -p aiweb-console --lib` is not applicable (rc=101). See `evidence/execution_2026-12-20_p5_console.md`.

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
- `clock_lease`: in-process lease clock, expiry boundary, monotonic epoch fencing token, rollback and cross-boot rejection
- `effect_journal`: append-only journal records, crash-tail recovery, `Uncertain` never `retry_safe`, gap→`EventGap` (not a storage engine)
- `negotiation`: protocol version + feature negotiation, highest common version, explicit `UnsupportedFeature`, strict features
- `fair_queue`: weighted quota round-robin fixture, work-conserving, starvation bound (not a performance benchmark)
- `audit_trail`: redacting, bounded, tenant-isolated, hash-chained audit log fixture with JSONL export
- P3 semantic-reference fixtures (in-process only): `agent_card` (Agent Card manifest validation, capability fail-closed, canonical JSON, registry), `a2a_task` (task lifecycle, terminal states absorbing), `handoff` (human takeover/handoff, monotonic epoch fencing), `context_budget` (abstract token ledger, explicit compaction, pinned never silently dropped), `observation_ref` (ephemeral refs invalidated across snapshot versions/page generations), `page_ownership` (user pages protected, Space page registry; NOT account/cookie isolation), `experience` (success-only distillation, scoped replay)
- `security`: simulated authenticated-channel / lease / permit checks, never opens sockets
- `events`, `time`: per-stream gap and boot-scoped monotonic comparisons
- `capabilities`: authoritative unsupported feature list

## Not implemented

HTML5/DOM real parser, JavaScript VM, Web Agent event loop, CSS/layout, paint, native Playwright driver, network broker, process sandbox, durable effect storage, real browser navigation, WPT compatibility, and real Chrome-comparative benchmarks. **Do not use this prototype to browse untrusted websites or execute untrusted scripts.**

The source is explicitly limited to fixture semantics; neither `cargo test` success nor the Chromium-only Playwright oracle tests count as native browser correctness or security certification.

## Verification & status

- P6 scenario workbench delivery rerun (2026-12-20, isolated `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p6-05`): **667 passed / 0 failed / 2 ignored** from `cargo test --workspace --all-targets --quiet` (37 test targets; 2 stress fixtures ignored by design); fmt/clippy rc=0; all 13 offline validators rc=0; red-green gate **23/23** (19→23, P6-04 isolated-worktree measurement, matrix `all_passed=true`); `release_gate.py` rc=4 (BLOCKED). The +113 over P5's 554 comes from the new/extended console test targets (`scenario_runner_regressions`, `console_scenarios_regressions`, `ui_scenarios_regressions`) plus module unit tests included via `#[path]`; `aiweb-core` unit tests remain 265. `aiweb-console` has no lib target (`--lib` rc=101 is N/A). Not browser compatibility, headless-browser implementation or security acceptance; all four P6 gates remain unachieved. See `evidence/execution_2026-12-20_p6_workbench.md`.
- P5 console delivery rerun (2026-12-20, isolated `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p5-03`): **554 passed / 0 failed** from `cargo test --workspace --all-targets --quiet` (2 stress fixtures ignored by design); fmt/clippy rc=0; `validate_wbs_phase5.py` + `validate_supply_chain.py` rc=0; `release_gate.py` rc=4 (BLOCKED). The 554 includes 12 new console API red tests and 265 core unit tests; P4's 515 is the prior baseline. See `evidence/execution_2026-12-20_p5_console.md`.
- Rust fixture tests really executed (cargo 1.100.1 / rustc 1.100.1, isolated target dir; P4 delivery rerun, see evidence/execution_2026-12-19_p4_parallel.md): **515 passed / 0 failed** — 265 unit + 250 integration/red suites (adversarial-review 11 / a2a_task 8 / agent_card 8 / audit_trail 9 / clock_lease 8 / context 5 / context_budget 10 / credential_broker 8 / effect_journal 11 / error_codes 6 / event_cursor 5 / experience 10 / fair_queue 11 / handoff 10 / locator 8 / negotiation 10 / network_broker 10 / observation_ref 10 / origin_isolation 8 / page 7 / page_ownership 10 / R0-R1 6 / legacy red 14 / resource_limits 8 / sandbox_admission 8 / snapshot 8 / ssrf_guard 12 / storage_key 5 / types_ports 6); mutation red-green gate **19/19** (revert mutant → test_failed red, restore → ok green; infra errors retried, never counted); 2 fixture stress tests ignored by design, NOT ST evidence. See `evidence/execution_2026-12-19_p4_parallel.md`, `evidence/execution_2026-12-19_p3_review_fix.md`, `evidence/execution_2026-12-19_p2_parallel.md`, `evidence/red_green_report_2026-12-18.md` and `tests/results/red_green_matrix.json`.
- Chromium oracle really bootstrapped (2026-12-19): Playwright 1.56.1 + Chromium 141.0.7390.37 installed, oracle reference tests 2 passed / 0 failed. The oracle runs real Chromium, NOT aiweb-native; it proves nothing about native engine compatibility. See `evidence/chromium_oracle_bootstrap_2026-12-19.md`.
- The 34+22 planned group/red cases remain `未执行`: passing unit fixtures is not group-level acceptance.
- Static gates pass (traceability, WBS, inventory, bash syntax). `release_gate.py` still returns 4 (BLOCKED) because `verified_execution.json` is absent; docs and scripts cannot replace real sandbox evidence.
- ST/SEC/WPT/PERF and public-internet browsing are not executed/open; DEC-* and ADR-* are unsigned, so tentative interfaces are not stable public APIs.

## Governance

Requirements v1.1, basic design v1.1, and detailed design v1.1 are bundled as upstream copies in `docs/upstream/`. Primary reference `AIPWE-DD-001`; 157 upstream IDs and 81 DD IDs are preserved. WBS v1.0 (`docs/WBS_v1.0.md`) decomposes the work into 44 tracked work packages across R0–R4; iteration plans `docs/WBS_Phase1_v1.0.md` (13 packages), `docs/WBS_Phase2_v1.0.md` (8 packages) and `docs/WBS_Phase3_v1.0.md` (10 packages) track the non-sandbox groundwork. P3 includes an unsigned ego(lite) capability-alignment research memo (`docs/assessment/ego-lite-capability-alignment.md`). `tests/scripts/release_gate.py` fails closed by default. License: `LICENSE` is MIT while `Cargo.toml` declares `MIT OR Apache-2.0`; the discrepancy is recorded in `docs/supply_chain/LICENSE_DECISION_MEMO.md` and awaits the rights holder's decision.
