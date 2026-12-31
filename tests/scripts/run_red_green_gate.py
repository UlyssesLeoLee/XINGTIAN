#!/usr/bin/env python3
"""Red-green mutation gate for adversarial-review fixes.

For each confirmed defect, revert the fix in an ISOLATED worktree, run the
guarding regression (expect FAIL = red), restore the fix (expect PASS = green),
and record a red/green matrix. This proves each regression actually catches the
defect instead of passing vacuously.

The gate covers 98 mutations. Unlike the original 8 (all guarding
`adversarial_regressions`), each entry may name its own regression test binary
via the optional `"target"` key (e.g. the P2 fixture regressions
`clock_lease_regressions`, `effect_journal_regressions`,
`audit_trail_regressions`, and the P3 fixture regressions
`a2a_task_regressions`, `handoff_regressions`,
`context_budget_regressions`, `observation_ref_regressions`); when omitted the
target defaults to `adversarial_regressions`. A `"target"` is the `--test
<name>` cargo target, not a file path.

Each entry may also name its cargo package via the optional `"package"` key;
when omitted the package defaults to `aiweb-core`. The P6 additions (from
mutation 20 onward) guard the console crate and use `"package":
"aiweb-console"` together with `--test <name>` integration targets. The P7
additions (mutations 24..27) guard the P7 console batch/session guards with
`"package": "aiweb-console"` and `--test console_batch_regressions`. The P8
additions (mutations 28..34) guard the P8-01 contract/transcript and P8-04
contract API routes with `"package": "aiweb-console"` and the
`contract_regressions`, `transcript_regressions` and
`console_contract_regressions` integration targets. Mutation 35 (P8-07) guards
the local loopback HTTP `Content-Length` framing fix with `"package":
"aiweb-console"` and the `http_framing_regressions` integration target. The P9
additions (mutations 36..43) guard the P9-01 step trace / snapshot core, P9-02
diagnostics UI and P9-04 diagnostics API routes with `"package":
"aiweb-console"` and the `trace_core_regressions`,
`ui_diagnostics_regressions` and `console_diagnostics_regressions` integration
targets. The P10 additions (mutations 44..49) guard the `aiweb-headed`
standalone headed GUI binary contract, CLI and model with `"package":
"aiweb-headed"` and the `headed_contract_regressions` integration target. The
P11 additions (mutations 50..55) guard the `aiweb-ego` standalone headed Ego
semantic-reference cartoon true-3D binary contract, semantics and true-3D
pipeline with `"package": "aiweb-ego"` and the `ego_contract_regressions`
integration target; the P11-02 WebGL console mutation uses `"package":
"aiweb-console"` and its `ui.rs` unit-test guard. Because `red_p11_02_*` are
`#[cfg(test)]` unit tests inside `src/ui.rs` (not integration tests), and `ui`
is also a library module (`pub mod ui` in `src/lib.rs`), mutation #55 (and #59,
#60 below) sets the optional `"lib": true` flag so `run_test` runs
`cargo test -p aiweb-console --lib -- --exact <test>` (no positional `target`
argument after `--lib`). The optional `"bin": true` flag remains supported for
any future binary-only unit test (`--bin <target>` with `target` positional);
when neither `"lib"` nor `"bin"` is set, the default is `--test <target>` (or
`adversarial_regressions`), unchanged. The P12 additions (mutations 56..60)
guard the P12 fixes: #56..#58 guard `aiweb-ego`'s `ego_contract_regressions`
for reset epoch monotonicity, handoff/take-over generation advancement, and
rejection of agent writes under user control; #59 and #60 guard
`aiweb-console`'s `ui.rs` unit tests (`ui::tests::red_p12_02_*`, `"lib": true`)
for the WebGL closed-hull outline depth bias and API-derived Ego state
replacing hardcoded epoch.
P13 additions (mutations 61..72) guard the native aiweb-core URL/egress/HTML/
CSS/layout/browser-session kernel with `"package": "aiweb-core"` and the
`url_http_regressions`, `html_css_regressions` and
`browser_kernel_regressions` integration targets: #61 relative dot-dot path
normalization, #62 HTTPS plaintext-downgrade refusal, #63 HTTP body cap,
#64 HTML void-element stack handling, #65 CSS specificity tuple order, #66
layout `display:none` subtree skipping, #67 snapshot generation ref
invalidation, and #68 browser agent-navigate epoch fencing. The P14 additions (mutations 73..82)
guard the P14 Chrome-like browsing basics and unified toon chrome:
#73 link_at URL resolution against current URL, #74 case-insensitive find query lowering, #75
zoom font-size scaling, #76 background-tab switch-back in open_in_new_tab,
#77 bookmark toggle removal, #78 omnibox LocalSearch routing, #79
about:clear-history interception, #80 toon Back button enabled state, #81
main-menu disabled-item guard and #82 CopyLinkUrl output buffer fill. The P14 adversarial-review additions (mutations 83..98) guard the HTTP CRLF/bare-CR header injection and file UNC percent-decode fixes, workspace pins/find/about-search/bookmark canonicalization fixes, extreme RectI/float/tab-count overflow guards, menu card surface click-through and middle-click guards, focus-independent Esc layering, visible suggestion selection bound, and honest bookmark-limit toggle toast.

Scope honesty: these are fixture-level mutation checks only; they are NOT
browser, sandbox or security evidence.

Outcome classification and retries: every cargo invocation is classified from
its exit code AND its output, so that build/link infrastructure noise on Windows
(e.g. LNK1104 "cannot open exe", a killed compiler, an empty output) can never
be mistaken for a red or a green:
  * "ok"          -> rc == 0 and output contains "test result: ok."
  * "test_failed" -> output contains "test result: FAILED" (assertion failure;
                     cargo normally exits 101)
  * "infra_error" -> anything else (compile error, link error, no
                     "test result:" summary, empty output, terminated run)
An "infra_error" is neither red nor green: the step is retried up to 4 attempts
(1.5s apart) via run_test_classified(); if all attempts are infra errors the
mutation is marked failed and the tail of the cargo output is printed with an
explicit INFRA_ERROR tag. A mutation is only counted as red when the mutant
actually fails a test assertion ("test_failed"), and only as green when both
the baseline and the restored run classify as "ok".

Never mutates the caller's working tree. Before running anything, a full
preflight checks every mutation's target file, non-empty/changed `fixed`
snippet and exactly-one `fixed` occurrence (after CRLF->LF normalization) in
the fresh isolated worktree checked out at the caller's current HEAD. Preflight
errors abort with exit code 2 without modifying any source file or writing the
matrix. Each mutant is written as UTF-8 bytes and restored byte-for-byte in a
`finally` block, followed by a green restored run. All mutations are attempted
and the matrix is written with an auto-generated `note` reflecting the actual
number of mutations measured. Output: tests/results/red_green_matrix.json

Sharding (P19-05): `--shards N` distributes the 98 mutations over N independent
git worktrees (detached at the caller's HEAD) and independent cargo target
directories (`.mutation_target/s{k}` by default). All shard worktrees pass full
`preflight_mutations` before any mutation runs; preflight errors exit with rc=2
without modifying sources or writing the matrix. `--dry-run-plan` prints the
deterministic compile-unit-clustered, quota-balanced shard plan as JSON and
exits rc=0 without touching anything. `--worktree-root` / `--target-root`
override the parent directories of shard worktrees / cargo target dirs (used
for isolated local runs and tests).

Fast linker auto-configuration: by default each process resolves a fast linker
once (cached so all cargo invocations share one identical environment) and merges
it into `run_test` for both sharded and legacy contexts: on Windows `rust-lld.exe`
from `rustc --print sysroot` is used for the host target linker; on Linux `clang`
+ `ld.lld` (`-fuse-ld=lld`) are used when available. Explicit caller settings such
as `CARGO_TARGET_<HOST>_LINKER` are never overridden. Set
`AIWEB_GATE_NO_FAST_LINKER=1` to opt out and reproduce the default system linker.
"""
import argparse, concurrent.futures, json, os, pathlib, shutil, subprocess, sys, time
from dataclasses import dataclass

ROOT = pathlib.Path(__file__).resolve().parents[2]
# Cross-platform relative layout: the isolated mutation worktree lives in a
# sibling "mutation" directory next to the repository root when this checkout
# is inside a sibling worktree directory (e.g. XINGTIAN_wt/<branch>), or under
# <parent-of-root>/XINGTIAN_wt/mutation for a main checkout named differently.
# Each run re-syncs this worktree to the calling repository's current HEAD.
if ROOT.parent.name == "XINGTIAN_wt":
    WT = ROOT.parent / "mutation"
else:
    WT = ROOT.parent / "XINGTIAN_wt" / "mutation"
# Default cargo `--test` target for entries without an explicit "target".
TEST = "adversarial_regressions"
ENV = {"CARGO_TARGET_DIR": str(ROOT / ".mutation_target")}

# (defect, file, guard test, old[fixed], new[mutant], optional "target",
#  optional "package" defaulting to "aiweb-core")
MUTATIONS = [
    {
        "defect": "A-1 cross-tenant drop",
        "file": "crates/aiweb-core/src/storage_key.rs",
        "test": "adversarial_scoped_drop_does_not_cross_tenants",
        "fixed": """    pub fn drop_partition(&mut self, handle: &PartitionHandle) -> EngineResult<usize> {
        let key = self.resolve(handle)?;
        self.partitions.remove(&key);
        self.active.remove(&(key.tenant.clone(), key.site.clone()));
        Ok(1)
    }""",
        "mutant": """    pub fn drop_partition(&mut self, handle: &PartitionHandle) -> EngineResult<usize> {
        let _ = self.resolve(handle)?;
        let gen = handle.context_generation;
        let before = self.partitions.len();
        self.partitions.retain(|k, _| k.context_generation != gen);
        self.active.retain(|_, k| k.context_generation != gen);
        Ok(before - self.partitions.len())
    }""",
    },
    {
        "defect": "A-2 empty context identity",
        "file": "crates/aiweb-core/src/context.rs",
        "test": "adversarial_context_rejects_empty_identity",
        "fixed": """        if tenant.trim().is_empty() || site.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        self.next_id += 1;""",
        "mutant": """        self.next_id += 1;""",
    },
    {
        "defect": "A-3 Unauthorized -> 401",
        "file": "crates/aiweb-core/src/error_codes.rs",
        "test": "adversarial_unauthorized_maps_to_permission_denied",
        "fixed": "EngineError::Unauthorized => ApiErrorCode::PermissionDenied,",
        "mutant": "EngineError::Unauthorized => ApiErrorCode::Unauthenticated,",
    },
    {
        "defect": "B-1 uncertain effect retry_safe when reconciled",
        "file": "crates/aiweb-core/src/action_status.rs",
        "test": "adversarial_uncertain_effect_never_retry_safe",
        "fixed": """        let retry_safe = effects != WireEffectsState::Uncertain
            && (matches!(
                effect.business,
                BusinessOutcome::ConfirmedByTrustedReconciliation
            ) || matches!(
                effect.state,
                EffectState::FailedNoEffect | EffectState::Rejected
            ));""",
        "mutant": """        let retry_safe = matches!(
            effect.business,
            BusinessOutcome::ConfirmedByTrustedReconciliation
        ) || matches!(
            effect.state,
            EffectState::FailedNoEffect | EffectState::Rejected
        );""",
    },
    {
        "defect": "A-4 resume past barrier",
        "file": "crates/aiweb-core/src/event_cursor.rs",
        "test": "adversarial_resume_never_replays_post_barrier_events",
        "fixed": """            let barrier = *cursor
                .barriers
                .get(stream_id)
                .ok_or(EngineError::InvalidPrecondition)?;
            if barrier < *watermark {
                return Err(EngineError::InvalidPrecondition);
            }
            let events = stream
                .retained
                .iter()
                .filter(|event| event.seq > *watermark && event.seq <= barrier)
                .cloned()
                .collect();""",
        "mutant": """            let events = stream
                .retained
                .iter()
                .filter(|event| event.seq > *watermark)
                .cloned()
                .collect();""",
    },
    {
        "defect": "C-1 cross-page event order fabricated",
        "file": "crates/aiweb-core/src/page.rs",
        "test": "adversarial_cross_page_event_order_rejected",
        "fixed": """    if a.page_id != b.page_id {
        return Err(EngineError::InvalidPrecondition);
    }
    Ok(a.seq.cmp(&b.seq))""",
        "mutant": """    Ok(a.seq.cmp(&b.seq))""",
    },
    {
        "defect": "C-2 concurrent snapshot diff silently ordered",
        "file": "crates/aiweb-core/src/snapshot.rs",
        "test": "adversarial_concurrent_snapshot_diff_conflict",
        "fixed": """        if a.version.concurrent_with(&b.version) {
            return Err(EngineError::Conflict);
        }
""",
        "mutant": "",
    },
    {
        "defect": "C-3 stale locator reused after mutation",
        "file": "crates/aiweb-core/src/locator.rs",
        "test": "adversarial_stale_locator_rejected_after_mutation",
        "fixed": """    if resolved.tree_generation != tree.generation {
        return Err(EngineError::StaleSnapshot);
    }
""",
        "mutant": "",
    },
    {
        "defect": "P2-03 clock lease expiry boundary relaxed",
        "file": "crates/aiweb-core/src/clock_lease.rs",
        "test": "red_p2_03_expired_lease_rejected_at_boundary",
        "target": "clock_lease_regressions",
        "fixed": """        if clock.now_ms() >= lease.expires_ms {
            return Err(EngineError::Expired);
        }
        if self.revoked.contains(lease_id) {""",
        "mutant": """        if clock.now_ms() > lease.expires_ms {
            return Err(EngineError::Expired);
        }
        if self.revoked.contains(lease_id) {""",
    },
    {
        "defect": "P2-04 uncertain effect marked retry_safe",
        "file": "crates/aiweb-core/src/effect_journal.rs",
        "test": "red_p2_04_crash_after_dispatch_is_uncertain_not_retry_safe",
        "target": "effect_journal_regressions",
        "fixed": """            } else if p.dispatched {
                (RecoveredState::Uncertain, false, true)""",
        "mutant": """            } else if p.dispatched {
                (RecoveredState::Uncertain, true, true)""",
    },
    {
        "defect": "P2-08 sensitive key not redacted",
        "file": "crates/aiweb-core/src/audit_trail.rs",
        "test": "red_p2_08_sensitive_headers_never_stored_raw",
        "target": "audit_trail_regressions",
        "fixed": """        if Self::is_sensitive_key(key) {
            return REDACTED.into();
        }
        if value.is_empty() {""",
        "mutant": """        if value.is_empty() {""",
    },
    {
        "defect": "P3-02 A2A terminal states can be escaped",
        "file": "crates/aiweb-core/src/a2a_task.rs",
        "test": "red_p3_02_terminal_states_are_absorbing",
        "target": "a2a_task_regressions",
        "fixed": """    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            A2aState::Completed | A2aState::Failed | A2aState::Canceled
        )
    }""",
        "mutant": """    pub fn is_terminal(&self) -> bool {
        false
    }""",
    },
    {
        "defect": "P3-03 stale epoch accepted after handoff",
        "file": "crates/aiweb-core/src/handoff.rs",
        "test": "red_p3_03_handoff_suspends_agent_with_stale_epoch",
        "target": "handoff_regressions",
        "fixed": """        self.owner = ControlOwner::User;
        self.handoff_reason = Some(reason.to_string());
        self.epoch = next_epoch;
        Ok(next_epoch)""",
        "mutant": """        self.owner = ControlOwner::User;
        self.handoff_reason = Some(reason.to_string());
        Ok(next_epoch)""",
    },
    {
        "defect": "P3-04 compaction drops pinned items",
        "file": "crates/aiweb-core/src/context_budget.rs",
        "test": "red_p3_04_compaction_never_drops_pinned",
        "target": "context_budget_regressions",
        "fixed": """        for item in previous {
            if item.pinned {
                preserved_pinned.push(item.id.clone());
                kept.push(item);
            } else {
                dropped_ids.push(item.id.clone());
                self.retired_ids.insert(item.id);
            }
        }""",
        "mutant": """        for item in previous {
            dropped_ids.push(item.id.clone());
            self.retired_ids.insert(item.id);
        }""",
    },
    {
        "defect": "P3-05 stale snapshot reference accepted",
        "file": "crates/aiweb-core/src/observation_ref.rs",
        "test": "red_p3_05_stale_snapshot_ref_rejected",
        "target": "observation_ref_regressions",
        "fixed": """        let latest = match &slot.latest {
            Some(latest)
                if page_generation == slot.generation
                    && snapshot_version == latest.snapshot_version =>
            {
                latest
            }
            _ => return Err(EngineError::StaleSnapshot),
        };""",
        "mutant": """        let latest = match &slot.latest {
            Some(latest) => latest,
            _ => return Err(EngineError::StaleSnapshot),
        };""",
    },
    {
        "defect": "P4-01 stale generation accepted by read",
        "file": "crates/aiweb-core/src/origin_isolation.rs",
        "test": "red_p4_01_stale_generation_rejected",
        "target": "origin_isolation_regressions",
        "fixed": """        if binding.generation != caller.generation {
            return Err(EngineError::StaleLease);
        }
""",
        "mutant": "",
    },
    {
        "defect": "P4-03 expired credential handle accepted by use_handle",
        "file": "crates/aiweb-core/src/credential_broker.rs",
        "test": "red_p4_03_expired_handle_rejected",
        "target": "credential_broker_regressions",
        "fixed": """        if self.now_tick >= handle.expires_tick {
            return Err(EngineError::Expired);
        }
""",
        "mutant": "",
    },
    {
        "defect": "P4-04 divergent memory signals admitted by admit",
        "file": "crates/aiweb-core/src/resource_limits.rs",
        "test": "red_p4_04_divergent_memory_signals_rejected",
        "target": "resource_limits_regressions",
        "fixed": """    // 3. Only full equality of the three different lenses counts as a consistent
    //    memory signal; every other shape is a conservative rejection.
    let memory_signals_agree =
        usage.rss_bytes == usage.pss_bytes && usage.pss_bytes == usage.cgroup_current_bytes;

    if over_limit || !memory_signals_agree {
        Ok(AdmissionDecision::Rejected)
    } else {
        Ok(AdmissionDecision::Admitted)
    }
""",
        "mutant": """    // 3. mutation: divergent memory lenses are ignored (no conservative rejection).
    let memory_signals_agree = true;

    if over_limit || !memory_signals_agree {
        Ok(AdmissionDecision::Rejected)
    } else {
        Ok(AdmissionDecision::Admitted)
    }
""",
    },
    {
        "defect": "P4-06 missing capability admitted by sandbox admit",
        "file": "crates/aiweb-core/src/sandbox_admission.rs",
        "test": "red_p4_06_missing_userns_rejected",
        "target": "sandbox_admission_regressions",
        "fixed": """pub fn admit(snapshot: &CapabilitySnapshot) -> EngineResult<()> {
    if signals_complete(snapshot) {
        Ok(())
    } else {
        Err(EngineError::UnsupportedFeature)
    }
}
""",
        "mutant": """pub fn admit(snapshot: &CapabilitySnapshot) -> EngineResult<()> {
    let _ = snapshot;
    Ok(())
}
""",
    },
    {
        "defect": "P6-01 unknown scenario accepted by /api/run",
        "file": "apps/aiweb-console/src/api.rs",
        "test": "red_p6_01_api_run_unknown_scenario_400",
        "target": "console_scenarios_regressions",
        "package": "aiweb-console",
        "fixed": """    let Some(result) = scenarios::run_scenario(&scenario) else {
        return error_response(400, "Bad Request", "unknown_scenario");
    };""",
        "mutant": r"""    let result = match scenarios::run_scenario(&scenario) {
        Some(result) => result,
        None => {
            return json_response(
                200,
                "OK",
                format!(
                    "{{\"scenario\":\"{}\",\"ok\":true,\"steps\":[]}}",
                    json_escape(&scenario)
                ),
            )
        }
    };""",
    },
    {
        "defect": "P5-01 unknown invoke command accepted",
        "file": "apps/aiweb-console/src/api.rs",
        "test": "red_p5_01_unknown_command_400",
        "target": "console_api_regressions",
        "package": "aiweb-console",
        "fixed": """        "status-demo" => status_demo_lines(),
        _ => return error_response(400, "Bad Request", "unknown_command"),""",
        "mutant": """        "status-demo" => status_demo_lines(),
        _ => Vec::new(),""",
    },
    {
        "defect": "console response security header dropped (nosniff)",
        "file": "apps/aiweb-console/src/http.rs",
        "test": "red_p6_01_api_run_response_headers",
        "target": "console_scenarios_regressions",
        "package": "aiweb-console",
        "fixed": r"""        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n{}",""",
        "mutant": r"""        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{}",""",
    },
    {
        "defect": "console request-size cap removed",
        "file": "apps/aiweb-console/src/http.rs",
        "test": "red_p6_01_api_oversized_request_rejected",
        "target": "console_scenarios_regressions",
        "package": "aiweb-console",
        "fixed": """    if raw.len() > MAX_RAW_LEN {
        return None;
    }""",
        "mutant": """    if false {
        return None;
    }""",
    },
    {
        "defect": "P7-01 unknown batch scenario accepted",
        "file": "apps/aiweb-console/src/session.rs",
        "test": "red_p7_01_api_batch_unknown_scenario_400",
        "target": "console_batch_regressions",
        "package": "aiweb-console",
        "fixed": "            return Err(\"unknown_scenario\");",
        "mutant": "            continue;",
    },
    {
        "defect": "P7-01 report drops fixture-only boundary flag",
        "file": "apps/aiweb-console/src/api.rs",
        "test": "red_p7_01_api_runs_and_report_shape",
        "target": "console_batch_regressions",
        "package": "aiweb-console",
        "fixed": "\"fixture_only\":true",
        "mutant": "\"fixture_only\":false",
    },
    {
        "defect": "P7-01 session reset is a no-op",
        "file": "apps/aiweb-console/src/api.rs",
        "test": "red_p7_01_api_reset_clears_records",
        "target": "console_batch_regressions",
        "package": "aiweb-console",
        "fixed": "    session::reset();",
        "mutant": "    let _ = session::records();",
    },
    {
        "defect": "P7-01 single run not appended to session log",
        "file": "apps/aiweb-console/src/api.rs",
        "test": "red_p7_01_api_run_appends_record",
        "target": "console_batch_regressions",
        "package": "aiweb-console",
        "fixed": "    session::record_single(&result);",
        "mutant": "    let _ = &result;",
    },
    {
        "defect": "P8-01 contract drops fixture-only boundary flag",
        "file": "apps/aiweb-console/src/contract.rs",
        "test": "red_p8_01_contract_fixture_only_boundary",
        "target": "contract_regressions",
        "package": "aiweb-console",
        "fixed": 'r#"{{"fixture_only":true,"acceptance":"fixture_only","boundary":"{}","version":"{}","digest_algorithm":"sha256","digest_scope":"{}"',
        "mutant": 'r#"{{"fixture_only":false,"acceptance":"fixture_only","boundary":"{}","version":"{}","digest_algorithm":"sha256","digest_scope":"{}"',
    },
    {
        "defect": "P8-01 sha256 replaced with fixed digest",
        "file": "apps/aiweb-console/src/contract.rs",
        "test": "red_p8_01_sha256_known_vectors",
        "target": "contract_regressions",
        "package": "aiweb-console",
        "fixed": """pub fn sha256_hex(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut padded = Vec::with_capacity(((bytes.len() + 9) / 64 + 1) * 64);
    padded.extend_from_slice(bytes);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    padded.extend_from_slice(&bit_len.to_be_bytes());
    let mut state = INITIAL_STATE;
    for block in padded.as_chunks::<64>().0 {
        compress(&mut state, block);
    }
    let mut out = String::with_capacity(64);
    for word in state {
        out.push_str(&format!("{word:08x}"));
    }
    out
}""",
        "mutant": """pub fn sha256_hex(_input: &str) -> String {
    "0".repeat(64)
}""",
    },
    {
        "defect": "P8-01 transcript drops durable-audit boundary",
        "file": "apps/aiweb-console/src/transcript.rs",
        "test": "red_p8_01_transcript_boundary_and_shape",
        "target": "transcript_regressions",
        "package": "aiweb-console",
        "fixed": """        json_escape(CONTRACT_BOUNDARY),
        json_escape(DIGEST_SCOPE),
        json_escape(&digest),""",
        "mutant": """        json_escape("fixture_only"),
        json_escape("digest"),
        json_escape(&digest),""",
    },
    {
        "defect": "P8-01 compare ignores expected digest",
        "file": "apps/aiweb-console/src/transcript.rs",
        "test": "red_p8_01_compare_json_match_and_mismatch",
        "target": "transcript_regressions",
        "package": "aiweb-console",
        "fixed": "    let matched = expected_digest == actual;",
        "mutant": "    let matched = true;",
    },
    {
        "defect": "P8-01 runs query accepts unknown parameter",
        "file": "apps/aiweb-console/src/transcript.rs",
        "test": "red_p8_01_runs_query_filter_and_reject",
        "target": "transcript_regressions",
        "package": "aiweb-console",
        "fixed": "            _ => return Err(\"invalid_query\"),",
        "mutant": "            _ => {}",
    },
    {
        "defect": "P8-04 contract and transcript routes missing",
        "file": "apps/aiweb-console/src/api.rs",
        "test": "red_p8_04_contract_route_shape",
        "target": "console_contract_regressions",
        "package": "aiweb-console",
        "fixed": """        ("GET", "/api/contract") => json_response(200, "OK", contract::contract_json()),
        ("GET", "/api/transcript") => json_response(200, "OK", transcript::transcript_json()),
""",
        "mutant": "",
    },
    {
        "defect": "P8-04 invalid runs query silently serves all runs",
        "file": "apps/aiweb-console/src/api.rs",
        "test": "red_p8_04_runs_query_invalid_400",
        "target": "console_contract_regressions",
        "package": "aiweb-console",
        "fixed": """    let Ok((kind, limit)) = transcript::parse_runs_query(path) else {
        return error_response(400, "Bad Request", "invalid_query");
    };""",
        "mutant": """    let (kind, limit) = transcript::parse_runs_query(path).unwrap_or((None, None));""",
    },
    {
        "defect": "P8-07 HTTP request reader stops after first read",
        "file": "apps/aiweb-console/src/http.rs",
        "test": "red_p8_07_chunked_post_body_complete",
        "target": "http_framing_regressions",
        "package": "aiweb-console",
        "fixed": """    loop {
        let read = reader.read(&mut buf).ok()?;
        if read == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..read]);
        if raw.len() > MAX_RAW_LEN {
            return None;
        }
        let Some(end) = header_end(&raw) else {
            continue;
        };
        let body_len = declared_content_length(&raw[..end])?;
        if body_len > MAX_RAW_LEN - end {
            return None;
        }
        let needed = end + body_len;
        if raw.len() >= needed {
            return Some(String::from_utf8_lossy(&raw[..needed]).into_owned());
        }
    }
    None""",
        "mutant": """    let read = reader.read(&mut buf).ok()?;
    if read == 0 {
        return None;
    }
    raw.extend_from_slice(&buf[..read]);
    if raw.len() > MAX_RAW_LEN {
        return None;
    }
    let Some(end) = header_end(&raw) else {
        return None;
    };
    let body_len = declared_content_length(&raw[..end])?;
    if body_len > MAX_RAW_LEN - end {
        return None;
    }
    let needed = end + body_len;
    if raw.len() >= needed {
        return Some(String::from_utf8_lossy(&raw[..needed]).into_owned());
    }
    None""",
    },
    {
        "defect": "P9-01 step trace not captured on record",
        "file": "apps/aiweb-console/src/session.rs",
        "test": "red_p9_01_trace_captures_steps_and_digest",
        "target": "trace_core_regressions",
        "package": "aiweb-console",
        "fixed": """    for (trace_scenario, steps) in trace_sources {
        for step in *steps {
            guard.trace.push_back(StepTraceEntry {
                seq,
                scenario: trace_scenario.clone(),
                step: step.step.clone(),
                expected: step.expected,
                outcome: step.outcome,
                detail: step.detail.clone(),
            });
            if guard.trace.len() > MAX_TRACE_ENTRIES {
                guard.trace.pop_front();
            }
        }
    }""",
        "mutant": """    let _ = trace_sources;""",
    },
    {
        "defect": "P9-01 snapshot digest verification disabled",
        "file": "apps/aiweb-console/src/trace.rs",
        "test": "red_p9_01_snapshot_verify_detects_tampering",
        "target": "trace_core_regressions",
        "package": "aiweb-console",
        "fixed": """    if declared_session_digest != expected_session_digest
        || declared_trace_digest != expected_trace_digest
        || declared_snapshot_digest != expected_snapshot_digest
    {
        return Err(INVALID_SNAPSHOT);
    }""",
        "mutant": """    let _ = (
        expected_session_digest,
        expected_trace_digest,
        expected_snapshot_digest,
    );""",
    },
    {
        "defect": "P9-01 import skips session restore",
        "file": "apps/aiweb-console/src/trace.rs",
        "test": "red_p9_01_snapshot_import_restores_session_and_trace",
        "target": "trace_core_regressions",
        "package": "aiweb-console",
        "fixed": "    crate::session::restore_snapshot(&snapshot.records, &snapshot.entries);",
        "mutant": "    let _ = (&snapshot.records, &snapshot.entries);",
    },
    {
        "defect": "P9-01 diff always reports equal",
        "file": "apps/aiweb-console/src/trace.rs",
        "test": "red_p9_01_snapshot_diff_reports_differences",
        "target": "trace_core_regressions",
        "package": "aiweb-console",
        "fixed": """    let equal = left_snapshot.snapshot_digest == right_snapshot.snapshot_digest
        && session_digest_equal
        && trace_digest_equal
        && left_snapshot.records == right_snapshot.records
        && left_snapshot.entries == right_snapshot.entries;""",
        "mutant": """    let equal = true;""",
    },
    {
        "defect": "P9-02 diagnostics endpoint list missing",
        "file": "apps/aiweb-console/src/ui.rs",
        "test": "red_p9_02_diagnostics_endpoints_listed",
        "target": "ui_diagnostics_regressions",
        "package": "aiweb-console",
        "fixed": """    <p class="endpoints"><code>GET /api/trace</code> <code>GET /api/export</code> <code>POST /api/verify</code> <code>POST /api/import</code> <code>POST /api/diff</code> <code>GET /api/contract-p9</code></p>""",
        "mutant": """    <p class="endpoints">diagnostics endpoints omitted</p>""",
    },
    {
        "defect": "P9-02 diagnostics panel buttons missing",
        "file": "apps/aiweb-console/src/ui.rs",
        "test": "red_p9_02_diagnostics_panel_buttons_present",
        "target": "ui_diagnostics_regressions",
        "package": "aiweb-console",
        "fixed": """      <button id="btn-export" type="button" data-diagnostics-action="export">Export</button>
      <button id="btn-trace" type="button" data-diagnostics-action="trace">Trace</button>
      <button id="btn-verify-snapshot" type="button" data-diagnostics-action="verify-snapshot">Verify snapshot</button>
      <button id="btn-import" type="button" data-diagnostics-action="import">Import snapshot</button>
      <button id="btn-diff" type="button" data-diagnostics-action="diff">Diff snapshots</button>""",
        "mutant": "",
    },
    {
        "defect": "P9-04 diagnostics routes missing",
        "file": "apps/aiweb-console/src/api.rs",
        "test": "red_p9_04_export_route_shape",
        "target": "console_diagnostics_regressions",
        "package": "aiweb-console",
        "fixed": """        ("GET", "/api/trace") => json_response(200, "OK", trace::trace_json()),
        ("GET", "/api/export") => json_response(200, "OK", trace::snapshot_json()),
        ("POST", "/api/verify") => verify_route(&request.body),
        ("POST", "/api/import") => import_route(&request.body),
        ("POST", "/api/diff") => diff_route(&request.body),
        ("GET", "/api/contract-p9") => json_response(200, "OK", trace::extension_contract_json()),
""",
        "mutant": "",
    },
    {
        "defect": "P9-04 invalid snapshot accepted by verify route",
        "file": "apps/aiweb-console/src/api.rs",
        "test": "red_p9_04_verify_route_valid_and_tampered",
        "target": "console_diagnostics_regressions",
        "package": "aiweb-console",
        "fixed": """    if result.contains("\\"valid\\":false") {
        return error_response(400, "Bad Request", "invalid_snapshot");
    }
    json_response(200, "OK", result)""",
        "mutant": """    json_response(200, "OK", result)""",
    },
    {
        "defect": "P10-01 headless mode refusal removed",
        "file": "apps/aiweb-headed/src/lib.rs",
        "test": "red_p10_01_headless_mode_rejected",
        "target": "headed_contract_regressions",
        "package": "aiweb-headed",
        "fixed": """    if cli.mode == Mode::Headless {
        eprintln!(
            "{}: {}",
            contract::HEADLESS_MODE_REFUSED,
            contract::HEADLESS_MODE_REFUSED
        );
        return 2;
    }""",
        # The extra short-circuit avoids entering the Win32 GUI message loop on
        # Windows, where the unguarded headless call would block instead of
        # producing a test assertion failure.
        "mutant": """    if false {
        eprintln!(
            "{}: {}",
            contract::HEADLESS_MODE_REFUSED,
            contract::HEADLESS_MODE_REFUSED
        );
        return 2;
    }
    if cli.mode == Mode::Headless {
        return 0;
    }""",
    },
    {
        "defect": "P10-01 unknown --mode silently accepted",
        "file": "apps/aiweb-headed/src/lib.rs",
        "test": "red_p10_01_unknown_mode_rejected",
        "target": "headed_contract_regressions",
        "package": "aiweb-headed",
        "fixed": """                    other => {
                        return Err((
                            contract::INVALID_ARGUMENTS,
                            format!("invalid --mode value: {other}"),
                        ));
                    }""",
        # The trailing `Mode::Headed` keeps the match arm type-correct so the
        # mutant fails the guard assertion rather than failing to compile.
        "mutant": """                    other => {
                        let _ = other;
                        cli.mode = Mode::Headed;
                        Mode::Headed
                    }""",
    },
    {
        "defect": "P10-01 unknown scenario accepted",
        "file": "apps/aiweb-headed/src/model.rs",
        "test": "red_p10_01_unknown_scenario_rejected",
        "target": "headed_contract_regressions",
        "package": "aiweb-headed",
        "fixed": "                .ok_or(contract::UNKNOWN_SCENARIO)?,",
        "mutant": "                .unwrap_or(0),",
    },
    {
        "defect": "P10-01 bounded log cap removed",
        "file": "apps/aiweb-headed/src/model.rs",
        "test": "red_p10_02_view_model_log_buffer_bounded",
        "target": "headed_contract_regressions",
        "package": "aiweb-headed",
        "fixed": """        while self.log.len() > MAX_LOG_ENTRIES {
            self.log.pop_front();
        }""",
        "mutant": "        let _ = MAX_LOG_ENTRIES;",
    },
    {
        "defect": "P10-01 kernel isolation flag flipped",
        "file": "apps/aiweb-headed/src/contract.rs",
        "test": "fixture_red_p10_01_kernel_isolation_fields",
        "target": "headed_contract_regressions",
        "package": "aiweb-headed",
        "fixed": r'''            "\"depends_on_headless_kernel\":false,''',
        "mutant": r'''            "\"depends_on_headless_kernel\":true,''',
    },
    {
        "defect": "P10-01 mode banner weakened",
        "file": "apps/aiweb-headed/src/contract.rs",
        "test": "red_p10_01_banner_declares_non_kernel_fixture",
        "target": "headed_contract_regressions",
        "package": "aiweb-headed",
        "fixed": """pub const MODE_BANNER: &str =
    "HEADED GUI MODE (fixture) | NOT headless kernel | NOT browser/DOM/JS/sandbox";""",
        "mutant": """pub const MODE_BANNER: &str = "HEADED GUI MODE (fixture)";""",
    },
    {
        "defect": "P11-01 headless mode refusal removed",
        "file": "apps/aiweb-ego/src/lib.rs",
        "test": "red_p11_01_headless_mode_refused",
        "target": "ego_contract_regressions",
        "package": "aiweb-ego",
        "fixed": """    if cli.mode == Mode::Headless {
        eprintln!(
            "{}: {}",
            contract::HEADLESS_MODE_REFUSED,
            contract::HEADLESS_MODE_REFUSED
        );
        return 2;
    }""",
        # Short-circuit before the Win32 GUI message loop on Windows so the
        # unguarded headless call returns instead of blocking the guard test.
        "mutant": """    if false {
        eprintln!(
            "{}: {}",
            contract::HEADLESS_MODE_REFUSED,
            contract::HEADLESS_MODE_REFUSED
        );
        return 2;
    }
    if cli.mode == Mode::Headless {
        return 0;
    }""",
    },
    {
        "defect": "P11-01 unknown space accepted",
        "file": "apps/aiweb-ego/src/ego.rs",
        "test": "red_p11_01_unknown_space_rejected",
        "target": "ego_contract_regressions",
        "package": "aiweb-ego",
        "fixed": """            Some(id) => SPACE_IDS
                .iter()
                .position(|candidate| *candidate == id)
                .ok_or(contract::UNKNOWN_SPACE)?,""",
        "mutant": """            Some(_) => 0,""",
    },
    {
        "defect": "P11-01 handoff epoch fencing removed",
        "file": "apps/aiweb-ego/src/ego.rs",
        "test": "red_p11_01_handoff_epoch_fencing",
        "target": "ego_contract_regressions",
        "package": "aiweb-ego",
        "fixed": """        if epoch != self.current_epoch() {
            return Err(ERR_STALE_LEASE);
        }
        let new_epoch = self.next_epoch;""",
        "mutant": """        let _ = epoch;
        let new_epoch = self.next_epoch;""",
    },
    {
        "defect": "P11-01 z-buffer depth test disabled",
        "file": "apps/aiweb-ego/src/render3d.rs",
        "test": "red_p11_01_true_3d_uses_z_buffer_and_perspective",
        "target": "ego_contract_regressions",
        "package": "aiweb-ego",
        "fixed": "    if z < zbuf[idx] {",
        "mutant": "    if true {",
    },
    {
        "defect": "P11-01 toon outline pass removed",
        "file": "apps/aiweb-ego/src/render3d.rs",
        "test": "red_p11_01_cartoon_toon_shading_and_outline",
        "target": "ego_contract_regressions",
        "package": "aiweb-ego",
        "fixed": """    // 背面外扩（inverted hull）：先画放大壳的背面黑色描边，正面由后续彩色面覆盖。
    if outline {
        let hull = expanded_vertices(vertices, HULL_SCALE);
        for face in &FACES {
            if face_front_facing(&hull, face, yaw, pitch) {
                continue;
            }
            let p0 = perspective_project(hull[face[0]], yaw, pitch, width, height);
            let p1 = perspective_project(hull[face[1]], yaw, pitch, width, height);
            let p2 = perspective_project(hull[face[2]], yaw, pitch, width, height);
            let p3 = perspective_project(hull[face[3]], yaw, pitch, width, height);
            if let (Some(a), Some(b), Some(c), Some(d)) = (p0, p1, p2, p3) {
                rasterize_triangle(
                    a,
                    b,
                    c,
                    OUTLINE,
                    pixels,
                    zbuf,
                    width,
                    height,
                    HULL_DEPTH_BIAS,
                );
                rasterize_triangle(
                    a,
                    c,
                    d,
                    OUTLINE,
                    pixels,
                    zbuf,
                    width,
                    height,
                    HULL_DEPTH_BIAS,
                );
            }
        }
    }

    // 正面三角形：2~3 段卡通平涂色阶 + 逐像素深度测试。
    for face in &FACES {
        if !face_front_facing(vertices, face, yaw, pitch) {
            continue;
        }
        let color = toon_shade(base, face_normal(vertices, face));
        let p0 = perspective_project(vertices[face[0]], yaw, pitch, width, height);
        let p1 = perspective_project(vertices[face[1]], yaw, pitch, width, height);
        let p2 = perspective_project(vertices[face[2]], yaw, pitch, width, height);
        let p3 = perspective_project(vertices[face[3]], yaw, pitch, width, height);
        if let (Some(a), Some(b), Some(c), Some(d)) = (p0, p1, p2, p3) {
            rasterize_triangle(a, b, c, color, pixels, zbuf, width, height, 0.0);
            rasterize_triangle(a, c, d, color, pixels, zbuf, width, height, 0.0);
            if outline {
                for edge in [(a, b), (b, c), (c, d), (d, a)] {
                    draw_thick_line(
                        edge.0,
                        edge.1,
                        3,
                        pixels,
                        zbuf,
                        width,
                        height,
                        EDGE_DEPTH_BIAS,
                    );
                }
            }
        }
    }""",
        # Remove both the inverted-hull and thick-edge outline passes; flatten
        # toon bands so the cartoon guard sees the missing shading bands too.
        "mutant": """    // 正面三角形：平涂，无 inverted hull / 黑色粗描边 / 分段 toon 色阶。
    for face in &FACES {
        if !face_front_facing(vertices, face, yaw, pitch) {
            continue;
        }
        let color = base;
        let p0 = perspective_project(vertices[face[0]], yaw, pitch, width, height);
        let p1 = perspective_project(vertices[face[1]], yaw, pitch, width, height);
        let p2 = perspective_project(vertices[face[2]], yaw, pitch, width, height);
        let p3 = perspective_project(vertices[face[3]], yaw, pitch, width, height);
        if let (Some(a), Some(b), Some(c), Some(d)) = (p0, p1, p2, p3) {
            rasterize_triangle(a, b, c, color, pixels, zbuf, width, height, 0.0);
            rasterize_triangle(a, c, d, color, pixels, zbuf, width, height, 0.0);
        }
    }""",
    },
    {
        "defect": "P11-02 WebGL depth test removed",
        "file": "apps/aiweb-console/src/ui.rs",
        "test": "ui::tests::red_p11_02_webgl_depth_test_and_outline_pass",
        "target": "aiweb-console",
        "package": "aiweb-console",
        # red_p11_02_* are #[cfg(test)] unit tests in src/ui.rs (shared via lib.rs);
        # run the library unit-test target (--lib) rather than --test.
        "lib": True,
        "fixed": """    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);""",
        "mutant": """    gl.disable(gl.DEPTH_TEST);
    gl.depthFunc(gl.ALWAYS);""",
    },
    {
        "defect": "P12-01 reset epoch monotonicity removed",
        "file": "apps/aiweb-ego/src/ego.rs",
        "test": "red_p12_01_reset_epoch_and_snapshot_fencing",
        "target": "ego_contract_regressions",
        "package": "aiweb-ego",
        "fixed": """        self.next_epoch += 1;
        self.spaces = (0..4).map(default_space).collect();""",
        "mutant": """        let _ = &self.next_epoch;
        self.spaces = (0..4).map(default_space).collect();""",
    },
    {
        "defect": "P12-01 handoff generation advance removed",
        "file": "apps/aiweb-ego/src/ego.rs",
        "test": "red_p12_01_handoff_and_take_over_invalidate_refs",
        "target": "ego_contract_regressions",
        "package": "aiweb-ego",
        "fixed": """        // 交接使交接前取得的临时引用立即失效。
        space.generation += 1;""",
        "mutant": """        // 交接使交接前取得的临时引用立即失效。
        let _ = &mut space.generation;""",
    },
    {
        "defect": "P12-01 user control agent writes allowed",
        "file": "apps/aiweb-ego/src/ego.rs",
        "test": "red_p12_01_user_control_blocks_agent_writes",
        "target": "ego_contract_regressions",
        "package": "aiweb-ego",
        "fixed": """    pub fn close_page(&mut self, label: &str, epoch: u64) -> Result<(), &'static str> {
        if epoch != self.current_epoch() {
            return Err(ERR_STALE_LEASE);
        }
        if self.active_space().control == Control::User {
            return Err(ERR_UNAUTHORIZED);
        }""",
        "mutant": """    pub fn close_page(&mut self, label: &str, epoch: u64) -> Result<(), &'static str> {
        if epoch != self.current_epoch() {
            return Err(ERR_STALE_LEASE);
        }
        if false {
            return Err(ERR_UNAUTHORIZED);
        }""",
    },
    {
        "defect": "P12-02 WebGL outline depth bias removed",
        "file": "apps/aiweb-console/src/ui.rs",
        "test": "ui::tests::red_p12_02_closed_hull_outline_with_depth_bias",
        "target": "aiweb-console",
        "package": "aiweb-console",
        "lib": True,
        "fixed": r"""    'uniform float uOutlineDepthBias;\n' +""",
        "mutant": "",
    },
    {
        "defect": "P12-02 API-derived Ego state replaced with hardcoded epoch",
        "file": "apps/aiweb-console/src/ui.rs",
        "test": "ui::tests::red_p12_02_api_derived_ego_state",
        "target": "aiweb-console",
        "package": "aiweb-console",
        "lib": True,
        "fixed": """  function deriveEgoApiState() {
    var hasApiData = egoApi.scenarios !== null && egoApi.runs !== null;""",
        "mutant": """  function deriveEgoApiState() {
    var egoEpoch = 2;
    var hasApiData = egoApi.scenarios !== null && egoApi.runs !== null;""",
    },
    {
        "defect": "P13-01 relative dot-dot path normalization removed",
        "file": "crates/aiweb-core/src/url.rs",
        "test": "red_p13_url_relative_resolution_and_schemes",
        "target": "url_http_regressions",
        "package": "aiweb-core",
        "fixed": """            ".." => {
                segs.pop();""",
        "mutant": """            ".." => {
                if false {
                    segs.pop();
                }""",
    },
    {
        "defect": "P13-01 https refusal bypassed",
        "file": "crates/aiweb-core/src/http_client.rs",
        "test": "red_p13_https_refused_without_plaintext_downgrade",
        "target": "url_http_regressions",
        "package": "aiweb-core",
        "fixed": """                "https" => return Err("https_tls_unsupported_pure_std".to_string()),""",
        "mutant": """                "https" => {}""",
    },
    {
        "defect": "P13-01 http content-length body cap bypassed",
        "file": "crates/aiweb-core/src/http_client.rs",
        "test": "red_p13_http_body_cap_cookie_jar_and_file_loader",
        "target": "url_http_regressions",
        "package": "aiweb-core",
        "fixed": """            if len > self.max_body_bytes {""",
        "mutant": """            if false && len > self.max_body_bytes {""",
    },
    {
        "defect": "P13-02 html void element pushed onto open stack",
        "file": "crates/aiweb-core/src/html.rs",
        "test": "red_p13_html_dom_entities_attributes_and_void",
        "target": "html_css_regressions",
        "package": "aiweb-core",
        "fixed": """                    } else if !is_void(&tag) && !self_closing && open.len() < MAX_DEPTH {""",
        "mutant": """                    } else if !self_closing && open.len() < MAX_DEPTH {""",
    },
    {
        "defect": "P13-03 css specificity tuple order reversed",
        "file": "crates/aiweb-core/src/css.rs",
        "test": "red_p13_css_specificity_descendant_and_source_order",
        "target": "html_css_regressions",
        "package": "aiweb-core",
        "fixed": """                    let spec = (sel.ids, sel.classes, sel.tags, rule.order);""",
        "mutant": """                    let spec = (sel.tags, sel.classes, sel.ids, rule.order);""",
    },
    {
        "defect": "P13-04 layout display none subtree not skipped",
        "file": "crates/aiweb-core/src/layout.rs",
        "test": "red_p13_layout_display_none_and_overflow_wrapping",
        "target": "browser_kernel_regressions",
        "package": "aiweb-core",
        "fixed": """                        Display::None => {}""",
        "mutant": """                        Display::None => { self.process_children(engine, child, &cs, frames, out); }""",
    },
    {
        "defect": "P13-04 browser snapshot generation staleness check removed",
        "file": "crates/aiweb-core/src/browser.rs",
        "test": "red_p13_browser_navigate_history_and_generation_ref_invalidation",
        "target": "browser_kernel_regressions",
        "package": "aiweb-core",
        "fixed": """        if self.last_snapshot_generation != self.generation {""",
        "mutant": """        if false {""",
    },
    {
        "defect": "P13-04 browser agent_navigate epoch fencing bypassed",
        "file": "crates/aiweb-core/src/browser.rs",
        "test": "red_p13_browser_failed_fetch_keeps_page_and_user_control_blocks_agent_epoch",
        "target": "browser_kernel_regressions",
        "package": "aiweb-core",
        "fixed": """        self.handoff
            .agent_step(epoch, "navigate")
            .map_err(|e| engine_error_code(&e).to_string())?;""",
        "mutant": """        if false {
            self.handoff
                .agent_step(epoch, "navigate")
                .map_err(|e| engine_error_code(&e).to_string())?;
        }""",
    },
    {
        "defect": "P13-05 workspace pin generation staleness check removed",
        "file": "apps/aiweb-ego/src/workspace.rs",
        "test": "red_p13_ego_3d_snapshot_pins_come_from_live_dom_and_activate_links",
        "target": "ego_browser_3d_regressions",
        "package": "aiweb-ego",
        "fixed": "        if self.pins_generation != self.active_session().generation() {",
        "mutant": "        if false {",
    },
    {
        "defect": "P13-05 3D page quad click UV mapping removed",
        "file": "apps/aiweb-ego/src/scene3d.rs",
        "test": "red_p13_ego_3d_viewport_maps_click_to_page_hit_test_and_navigation",
        "target": "ego_browser_3d_regressions",
        "package": "aiweb-ego",
        "fixed": "    map_quad_point((x, y), overlay.page_quad_screen).map(|(u, v)| SceneClickTarget::PageUv(u, v))",
        "mutant": "    None",
    },
    {
        "defect": "P13-05 3D Back dock action replaced with Home navigation",
        "file": "apps/aiweb-ego/src/browser_window.rs",
        "test": "red_p13_ego_control_actions_nav_back_forward_reload_url_and_policy",
        "target": "ego_browser_3d_regressions",
        "package": "aiweb-ego",
        "fixed": """            DockAction::Back => {
                let _ = workspace.go_back();
            }""",
        "mutant": """            DockAction::Back => {
                let _ = workspace.go_home();
            }""",
    },
    {
        "defect": "P13-05 workspace agent_open_url bypasses handoff epoch fencing",
        "file": "apps/aiweb-ego/src/workspace.rs",
        "test": "red_p13_ego_user_control_state_blocks_agent_actions_in_3d_console",
        "target": "ego_browser_3d_regressions",
        "package": "aiweb-ego",
        "fixed": "        match self.active_session_mut().agent_navigate(epoch, url) {",
        "mutant": "        match self.open_target(url) {",
    },
    {
        "defect": "P14-01 link_at skips relative URL resolution and returns current page URL",
        "file": "crates/aiweb-core/src/browser.rs",
        "test": "link_at_resolves_links_and_skips_controls_text_and_empty_area",
        "target": "chrome_basics_regressions",
        "package": "aiweb-core",
        "fixed": "        let resolved = self.url.resolve(raw).ok()?;",
        "mutant": "        let resolved = { let _ = raw; self.url.clone() };",
    },
    {
        "defect": "P14-01 find_in_page query is not lowercased (case sensitivity regression)",
        "file": "crates/aiweb-core/src/browser.rs",
        "test": "find_in_page_is_case_insensitive_ordered_and_read_only",
        "target": "chrome_basics_regressions",
        "package": "aiweb-core",
        "fixed": "    let q_lower: String = trimmed.chars().flat_map(|c| c.to_lowercase()).collect();",
        "mutant": "    let q_lower: String = trimmed.chars().collect();",
    },
    {
        "defect": "P14-01 zoom relayout fails to scale font size",
        "file": "crates/aiweb-core/src/browser.rs",
        "test": "set_zoom_scales_layout_geometry_and_fonts_and_sanitizes_inputs",
        "target": "chrome_basics_regressions",
        "package": "aiweb-core",
        "fixed": "                run.font_size *= factor;",
        "mutant": "                run.font_size *= 1.0;",
    },
    {
        "defect": "P14-03 background open_in_new_tab steals foreground tab focus",
        "file": "apps/aiweb-ego/src/workspace.rs",
        "test": "next_prev_tab_wrap_around_and_open_in_new_tab_modes",
        "target": "chrome_workspace_regressions",
        "package": "aiweb-ego",
        "fixed": "        if background && orig < self.tab_count(self.active) {",
        "mutant": "        if false && background && orig < self.tab_count(self.active) {",
    },
    {
        "defect": "P14-03 toggle_bookmark_current fails to remove existing bookmark",
        "file": "apps/aiweb-ego/src/workspace.rs",
        "test": "bookmarks_api_enforces_dedup_bounds_and_cap",
        "target": "chrome_workspace_regressions",
        "package": "aiweb-ego",
        "fixed": """        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == canonical) {
            self.remove_bookmark(pos);
            false""",
        "mutant": """        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == canonical) {
            let _ = pos;
            false""",
    },
    {
        "defect": "P14-03 open_omnibox routes local search query to about:home instead of search",
        "file": "apps/aiweb-ego/src/workspace.rs",
        "test": "omnibox_local_search_renders_grouped_links_and_supports_back_forward",
        "target": "chrome_workspace_regressions",
        "package": "aiweb-ego",
        "fixed": """            OmniboxResolution::LocalSearch(query) => {
                let search_url = search_url_for_query(&query);
                let html = render_search_page(self, &query);
                self.open_generated_page(&search_url, &html, true)
            }""",
        "mutant": """            OmniboxResolution::LocalSearch(_) => {
                self.open_target("about:home")
            }""",
    },
    {
        "defect": "P14-03 open_target stops intercepting about:clear-history command",
        "file": "apps/aiweb-ego/src/workspace.rs",
        "test": "history_is_newest_first_deduped_capped_and_clearable_from_page",
        "target": "chrome_workspace_regressions",
        "package": "aiweb-ego",
        "fixed": '        if lower == "about:clear-history" {',
        "mutant": '        if false && lower == "about:clear-history" {',
    },
    {
        "defect": "P14-02 toon toolbar Back button remains clickable when history empty",
        "file": "apps/aiweb-ego/src/toon_chrome.rs",
        "test": "disabled_back_forward_are_not_clickable",
        "target": "toon_chrome_regressions",
        "package": "aiweb-ego",
        "fixed": "        (ChromeAction::Back, view.can_back, IconKind::Back, CYAN),",
        "mutant": "        (ChromeAction::Back, true, IconKind::Back, CYAN),",
    },
    {
        "defect": "P14-04 main menu disabled items bypass enabled guard and execute",
        "file": "apps/aiweb-ego/src/browser_window.rs",
        "test": "red_p14_04_main_menu_zoom_reset_respects_enabled_flag",
        "target": "toon_window_dispatch_regressions",
        "package": "aiweb-ego",
        "fixed": "    if !main_menu_entry(cmd, ws, *bookmarks_bar_visible).enabled {",
        "mutant": "    if false {",
    },
    {
        "defect": "P14-04 CopyLinkUrl context command fails to fill clipboard output buffer",
        "file": "apps/aiweb-ego/src/browser_window.rs",
        "test": "red_p14_04_context_dispatch_none_guards_and_copy_link_side_effect",
        "target": "toon_window_dispatch_regressions",
        "package": "aiweb-ego",
        "fixed": "                *copied_link_out = Some(url.clone());",
        "mutant": "                *copied_link_out = None;",
    },
    {
        "defect": "P14-ADV-01 Outbound HTTP request line/Host CRLF header injection via public Url fields",
        "file": "crates/aiweb-core/src/http_client.rs",
        "test": "http_request_target_crlf_injection_rejected_before_socket",
        "target": "p14_adversarial_core_regressions",
        "package": "aiweb-core",
        "fixed": "        if request_target_has_unsafe_chars(url) {",
        "mutant": "        if request_target_has_unsafe_chars(url) && url.path.is_empty() {"
    },
    {
        "defect": "P14-ADV-02 Bare CR control characters accepted inside HTTP response header lines and cookie jar",
        "file": "crates/aiweb-core/src/http_client.rs",
        "test": "http_response_bare_cr_in_header_rejected_not_stored_in_cookies",
        "target": "p14_adversarial_core_regressions",
        "package": "aiweb-core",
        "fixed": "            if text.chars().any(|c| c.is_control() && c != '\\t') {",
        "mutant": "            if text.chars().any(|c| c.is_control() && c != '\\t' && c != '\\r') {"
    },
    {
        "defect": "P14-ADV-03 Percent-encoded leading double slash in file URL path bypasses UNC/authority check",
        "file": "crates/aiweb-core/src/http_client.rs",
        "test": "file_percent_encoded_double_slash_unc_and_backslash_rejected",
        "target": "p14_adversarial_core_regressions",
        "package": "aiweb-core",
        "fixed": "        if decoded.starts_with(\"//\")",
        "mutant": "        if decoded.starts_with(\"//never-p14-unc\")"
    },
    {
        "defect": "P14-ADV-04 HttpFetcher file scheme ignores non-empty remote Url.host on directly constructed Url",
        "file": "crates/aiweb-core/src/http_client.rs",
        "test": "file_fetcher_direct_url_host_cannot_impersonate_remote_authority",
        "target": "p14_adversarial_core_regressions",
        "package": "aiweb-core",
        "fixed": "        if !url.host.is_empty() && !url.host.eq_ignore_ascii_case(\"localhost\") {",
        "mutant": "        if url.host.is_empty() && !url.host.eq_ignore_ascii_case(\"localhost\") {"
    },
    {
        "defect": "P14-ADV-05 Failed new_tab target leaves previous tab pins attached to fresh active session",
        "file": "apps/aiweb-ego/src/workspace.rs",
        "test": "failed_new_tab_target_keeps_workspace_pins_consistent_with_session",
        "target": "p14_adversarial_workspace_regressions",
        "package": "aiweb-ego",
        "fixed": "            if let Err(err) = self.open_target(url) {",
        "mutant": "            if let Err(err) = self.open_target(url) { return Err(err);"
    },
    {
        "defect": "P14-ADV-06 about:search prefix lookalike URLs wrongly intercepted as local search pages",
        "file": "apps/aiweb-ego/src/workspace.rs",
        "test": "about_search_and_remove_prefix_lookalikes_rejected_cleanly",
        "target": "p14_adversarial_workspace_regressions",
        "package": "aiweb-ego",
        "fixed": "        if is_about_search_target(trimmed) {",
        "mutant": "        if lower.starts_with(\"about:search\") {"
    },
    {
        "defect": "P14-ADV-07 Bookmark URLs stored without canonicalization causing dedup/toggle mismatch",
        "file": "apps/aiweb-ego/src/workspace.rs",
        "test": "bookmark_urls_canonicalized_for_dedup_and_current_toggle",
        "target": "p14_adversarial_workspace_regressions",
        "package": "aiweb-ego",
        "fixed": "        let canonical = canonical_bookmark_url(trimmed);",
        "mutant": "        let canonical = trimmed.to_string();"
    },
    {
        "defect": "P14-ADV-08 RectI::right overflows i32 on extreme rect coordinates instead of saturating",
        "file": "apps/aiweb-ego/src/chrome_layout_rules.rs",
        "test": "adversarial_rect_i_extreme_coordinates_never_overflow",
        "target": "p14_adversarial_ui_regressions",
        "package": "aiweb-ego",
        "fixed": "        self.x.saturating_add(self.w)",
        "mutant": "        self.x + self.w"
    },
    {
        "defect": "P14-ADV-09 Find highlight local coordinates overflow i32 addition before viewport clipping",
        "file": "apps/aiweb-ego/src/chrome_layout_rules.rs",
        "test": "adversarial_find_highlight_extreme_floats_never_panic",
        "target": "p14_adversarial_ui_regressions",
        "package": "aiweb-ego",
        "fixed": "            let x0 = (vx0 + lx).max(vx0).min(vx1);",
        "mutant": "            let x0 = f64::from(vp.x + hx.round() as i32);"
    },
    {
        "defect": "P14-ADV-10 Tab slot multiplication overflows i32 for very large tab counts",
        "file": "apps/aiweb-ego/src/chrome_layout_rules.rs",
        "test": "adversarial_huge_tab_and_space_counts_use_safe_slot_math",
        "target": "p14_adversarial_ui_regressions",
        "package": "aiweb-ego",
        "fixed": "            inner_x.saturating_add((i64::from(tabs_zone_w) * i as i64 / n_tabs as i64) as i32)",
        "mutant": "            inner_x + tabs_zone_w * i as i32"
    },
    {
        "defect": "P14-ADV-11 Context menu card surface missing hit blocker so non-item clicks fall through to tabs",
        "file": "apps/aiweb-ego/src/toon_chrome.rs",
        "test": "adversarial_menu_card_surfaces_do_not_leak_underlying_hits",
        "target": "p14_adversarial_ui_regressions",
        "package": "aiweb-ego",
        "fixed": "        add_hot(&mut t_context, card, ChromeAction::MenuSurface, true, win);",
        "mutant": "        let _ = card;"
    },
    {
        "defect": "P14-ADV-12 Main menu card surface missing hit blocker on header and separator areas",
        "file": "apps/aiweb-ego/src/toon_chrome.rs",
        "test": "adversarial_menu_card_surfaces_do_not_leak_underlying_hits",
        "target": "p14_adversarial_ui_regressions",
        "package": "aiweb-ego",
        "fixed": "    add_hot(hot, card, ChromeAction::MenuSurface, true, win);",
        "mutant": "    let _ = card;"
    },
    {
        "defect": "P14-ADV-13 Esc in Omnibox EDIT closes lower suggestion layer while higher context/main menu stays open",
        "file": "apps/aiweb-ego/src/browser_window.rs",
        "test": "adversarial_esc_layer_priority_is_identical_across_focus_targets",
        "target": "p14_adversarial_ui_regressions",
        "package": "aiweb-ego",
        "fixed": "pub fn esc_layer_for_focus(_kind: FocusKind, s: EscLayerState) -> EscLayer {\n    // 无论键盘焦点在主窗口、Omnibox EDIT 还是查找 EDIT，Esc 都关闭同一最上层浮层。\n    top_esc_layer(s)\n}",
        "mutant": "pub fn esc_layer_for_focus(kind: FocusKind, s: EscLayerState) -> EscLayer {\n    match kind {\n        FocusKind::Omnibox if s.suggestions_or_omnibox => EscLayer::Suggestions,\n        _ => top_esc_layer(s),\n    }\n}"
    },
    {
        "defect": "P14-ADV-14 Suggestion Up/Down keyboard selection cycles past 7 rendered rows into invisible items",
        "file": "apps/aiweb-ego/src/browser_window.rs",
        "test": "adversarial_suggestion_keyboard_selection_stays_on_visible_rows",
        "target": "p14_adversarial_ui_regressions",
        "package": "aiweb-ego",
        "fixed": "    let n = total.min(OMNIBOX_VISIBLE_SUGGESTIONS);",
        "mutant": "    let n = total;"
    },
    {
        "defect": "P14-ADV-15 Middle click guard inverted for menu_open allows closing tabs underneath open menus",
        "file": "apps/aiweb-ego/src/browser_window.rs",
        "test": "adversarial_menu_enabled_navigation_and_middle_click_guard",
        "target": "p14_adversarial_ui_regressions",
        "package": "aiweb-ego",
        "fixed": "pub fn middle_click_close_tab_target(\n    menu_open: bool,\n    action: Option<&ChromeAction>,\n) -> Option<usize> {\n    if menu_open {",
        "mutant": "pub fn middle_click_close_tab_target(\n    menu_open: bool,\n    action: Option<&ChromeAction>,\n) -> Option<usize> {\n    if !menu_open {"
    },
    {
        "defect": "P14-ADV-16 bookmark toggle toast reports removed when add fails at bookmark limit",
        "file": "apps/aiweb-ego/src/browser_window.rs",
        "test": "adversarial_bookmark_full_limit_never_reports_false_removal",
        "target": "p14_adversarial_ui_regressions",
        "package": "aiweb-ego",
        "fixed": "    if was_bookmarked {\n        \"Bookmark removed\"\n    } else if workspace.is_bookmarked_current() {\n        \"Bookmark added\"\n    } else {\n        \"Bookmark not added (limit reached)\"\n    }",
        "mutant": "    let added = workspace.toggle_bookmark_current();\n    if added { \"Bookmark added\" } else { \"Bookmark removed\" }"
    }
]


def read_normalized_source(raw: bytes) -> str:
    """Decode UTF-8 and normalize CRLF to LF for snippet matching."""
    return raw.decode("utf-8").replace("\r\n", "\n")


def preflight_mutations(wt: pathlib.Path, mutations) -> list[str]:
    """Pure read-only preflight over `mutations` against worktree `wt`.

    Returns a list of human-readable error strings (empty list means OK).
    Checks that every target file exists and is a file, `fixed` is non-empty and
    differs from `mutant`, and `fixed` occurs EXACTLY ONCE in the LF-normalized
    UTF-8 file content (matching how main() replaces it).
    """
    errors = []
    for idx, m in enumerate(mutations, 1):
        label = f"#{idx} ({m.get('defect', '<no defect>')})"
        rel_file = m.get("file", "")
        path = wt / rel_file
        if not path.is_file():
            errors.append(f"{label}: file missing or not a regular file: {rel_file}")
            continue
        fixed = m.get("fixed", "")
        mutant = m.get("mutant", "")
        if not fixed:
            errors.append(f"{label}: 'fixed' snippet is empty")
        if fixed == mutant:
            errors.append(f"{label}: 'fixed' and 'mutant' snippets are identical")
        try:
            text = read_normalized_source(path.read_bytes())
        except (OSError, UnicodeDecodeError) as exc:
            errors.append(f"{label}: cannot read {rel_file} as UTF-8: {exc}")
            continue
        fixed_norm = fixed.replace("\r\n", "\n")
        if fixed_norm:
            count = text.count(fixed_norm)
            if count != 1:
                errors.append(
                    f"{label}: 'fixed' snippet must occur exactly once in {rel_file} "
                    f"(found {count})"
                )
    return errors


def cargo_target_kind(unit_bin=False, unit_lib=False):
    return "--lib" if unit_lib else ("--bin" if unit_bin else "--test")


@dataclass(frozen=True)
class ShardContext:
    """Immutable per-shard execution context (no shared global WT/ENV mutation)."""

    wt: pathlib.Path
    target_dir: pathlib.Path
    branch: str = ""


_FAST_LINKER_ENV_CACHE: dict | None = None


def _fast_linker_env() -> dict:
    """Compute (once per process) fast-linker cargo env vars, or {} to opt out.

    Cached so all threads/cargo calls in this process see an identical env and
    never trigger cargo fingerprint churn. `AIWEB_GATE_NO_FAST_LINKER=1` always
    returns {} (checked before the cache so toggling it takes effect at once).
    """
    global _FAST_LINKER_ENV_CACHE
    if os.environ.get("AIWEB_GATE_NO_FAST_LINKER") == "1":
        return {}
    if _FAST_LINKER_ENV_CACHE is not None:
        return dict(_FAST_LINKER_ENV_CACHE)
    result = {}
    try:
        if sys.platform == "win32":
            vv = subprocess.check_output(
                ["rustc", "-vV"], text=True, stderr=subprocess.DEVNULL, timeout=20)
            host = next((line.split(":", 1)[1].strip() for line in vv.splitlines()
                         if line.startswith("host:")), "")
            sysroot = subprocess.check_output(
                ["rustc", "--print", "sysroot"], text=True,
                stderr=subprocess.DEVNULL, timeout=20).strip()
            lld = pathlib.Path(sysroot) / "lib" / "rustlib" / host / "bin" / "rust-lld.exe"
            if not lld.is_file():
                lld = lld.with_name("rust-lld")
            key = f"CARGO_TARGET_{host.upper().replace('-', '_')}_LINKER"
            if host and lld.is_file():
                check = subprocess.run(
                    [str(lld), "-flavor", "gnu", "--version"],
                    capture_output=True, text=True, timeout=20)
                if check.returncode == 0 and key not in os.environ:
                    result[key] = str(lld)
        elif sys.platform.startswith("linux"):
            clang = shutil.which("clang")
            lld = shutil.which("ld.lld")
            if clang and lld:
                linker_key = "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER"
                rustflags_key = "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS"
                if linker_key not in os.environ:
                    result[linker_key] = clang
                flag_key = rustflags_key if rustflags_key in os.environ else "RUSTFLAGS"
                existing = os.environ.get(flag_key, "")
                if "-fuse-ld" not in existing:
                    result[flag_key] = (
                        f"{existing} -C link-arg=-fuse-ld=lld" if existing
                        else "-C link-arg=-fuse-ld=lld")
    except Exception:
        result = {}
    _FAST_LINKER_ENV_CACHE = dict(result)
    return result


def run_test(test, target=TEST, package="aiweb-core", unit_bin=False, unit_lib=False,
             ctx: ShardContext | None = None):
    kind = cargo_target_kind(unit_bin=unit_bin, unit_lib=unit_lib)
    cmd = ["cargo", "test", "-p", package, kind]
    if not unit_lib:
        cmd.append(target)
    cmd += ["--", "--exact", test]
    if ctx is not None:
        cwd = ctx.wt
        env = dict(os.environ, CARGO_TARGET_DIR=str(ctx.target_dir))
    else:
        # Legacy module-level fallback for external callers overriding WT/ENV.
        cwd = WT
        env = dict(os.environ)
        env.update(ENV)
    env.update(_fast_linker_env())
    p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
    return p.returncode, (p.stdout + p.stderr)


def classify(rc, output):
    """Classify one cargo run as 'ok', 'test_failed' or 'infra_error'."""
    text = output or ""
    if rc == 0 and "test result: ok." in text:
        return "ok"
    if "test result: FAILED" in text:
        return "test_failed"
    return "infra_error"


def run_test_classified(test, target=TEST, package="aiweb-core", attempts=4, delay_s=1.5,
                        unit_bin=False, unit_lib=False, ctx: ShardContext | None = None):
    """Run a test, retrying transient infrastructure errors.

    Returns (rc, kind, output, attempts_used). Any non-infra_error outcome is
    returned immediately; infra errors are retried up to `attempts` times.
    """
    rc, kind, output = None, "infra_error", ""
    for attempt in range(1, attempts + 1):
        rc, output = run_test(test, target, package, unit_bin, unit_lib, ctx=ctx)
        kind = classify(rc, output)
        if kind != "infra_error":
            return rc, kind, output, attempt
        if attempt < attempts:
            time.sleep(delay_s)
    return rc, "infra_error", output, attempts


def _registered_worktrees(repo_root: pathlib.Path) -> list[pathlib.Path]:
    p = subprocess.run(["git", "worktree", "list", "--porcelain"],
                       cwd=repo_root, capture_output=True, text=True, check=True)
    out = []
    for line in p.stdout.splitlines():
        if line.startswith("worktree "):
            out.append(pathlib.Path(line[len("worktree "):].strip()).resolve())
    return out


def sync_isolated_worktree(repo_root: pathlib.Path = ROOT, wt: pathlib.Path = WT,
                           branch: str = "", ref: str = "HEAD") -> None:
    """Re-create the isolated mutation worktree at repo_root's ref (default HEAD).

    By default uses a detached HEAD so shards never contend for or delete shared
    branch names (such as `wp-redgreen-audit`); only an explicit non-empty
    `branch` creates/deletes that specific temporary branch.
    """
    wt_resolved = wt.resolve()
    registered = _registered_worktrees(repo_root)
    if wt_resolved in registered or os.path.normcase(str(wt_resolved)) in {
            os.path.normcase(str(p)) for p in registered}:
        subprocess.run(["git", "worktree", "remove", "--force", str(wt)],
                       cwd=repo_root, capture_output=True, text=True, check=True)
    subprocess.run(["git", "worktree", "prune"],
                   cwd=repo_root, capture_output=True, text=True, check=True)
    if branch:
        subprocess.run(["git", "branch", "-D", branch],
                       cwd=repo_root, capture_output=True, text=True)
        subprocess.run(["git", "worktree", "add", "-b", branch, str(wt), ref],
                       cwd=repo_root, check=True, capture_output=True, text=True)
    else:
        subprocess.run(["git", "worktree", "add", "--detach", str(wt), ref],
                       cwd=repo_root, check=True, capture_output=True, text=True)


def run_one_mutation(m, ctx: ShardContext | None = None):
    """Run green -> red -> byte-exact restore -> green restored for one mutation."""
    test_target = m.get("target", TEST)
    package = m.get("package", "aiweb-core")
    unit_bin = m.get("bin", False)
    unit_lib = m.get("lib", False)
    base_wt = ctx.wt if ctx is not None else WT
    path = base_wt / m["file"]
    raw_bytes = path.read_bytes()
    text = read_normalized_source(raw_bytes)
    fixed_norm = m["fixed"].replace("\r\n", "\n")
    mutant_norm = m["mutant"].replace("\r\n", "\n")
    if text.count(fixed_norm) != 1:
        raise RuntimeError(f"fixed snippet count != 1 for {m['defect']}")
    mutated = text.replace(fixed_norm, mutant_norm, 1)

    # GREEN baseline (fix present)
    green_rc, green_kind, green_out, green_n = run_test_classified(
        m["test"], test_target, package, unit_bin=unit_bin, unit_lib=unit_lib, ctx=ctx)
    # RED (fix reverted); raw bytes are always restored in finally.
    try:
        path.write_bytes(mutated.encode("utf-8"))
        red_rc, red_kind, red_out, red_n = run_test_classified(
            m["test"], test_target, package, unit_bin=unit_bin, unit_lib=unit_lib, ctx=ctx)
    finally:
        path.write_bytes(raw_bytes)
    # GREEN restored (only run after original bytes are back on disk)
    restored_rc, restored_kind, restored_out, restored_n = run_test_classified(
        m["test"], test_target, package, unit_bin=unit_bin, unit_lib=unit_lib, ctx=ctx)

    # Red must be a real test assertion failure; infra errors never count.
    red_ok = red_kind == "test_failed"
    green_ok = green_kind == "ok" and restored_kind == "ok"
    ok = red_ok and green_ok
    entry = {
        "defect": m["defect"],
        "guard_test": m["test"],
        "test_target": test_target,
        "package": package,
        "cargo_mode": cargo_target_kind(unit_bin=unit_bin, unit_lib=unit_lib),
        "green_baseline_rc": green_rc,
        "red_mutant_rc": red_rc,
        "green_restored_rc": restored_rc,
        "red": red_ok,
        "green": green_ok,
        "passed": ok,
        "red_classification": red_kind,
        "green_baseline_classification": green_kind,
        "green_restored_classification": restored_kind,
        "attempts": {
            "green_baseline": green_n,
            "red": red_n,
            "green_restored": restored_n,
        },
    }
    logs = []
    for step_name, step_rc, step_kind, step_out, step_n in (
        ("green_baseline", green_rc, green_kind, green_out, green_n),
        ("red", red_rc, red_kind, red_out, red_n),
        ("green_restored", restored_rc, restored_kind, restored_out, restored_n),
    ):
        if step_kind == "infra_error":
            tail = (step_out or "").splitlines()[-20:]
            logs.append(f"  INFRA_ERROR [{step_name}]: rc={step_rc} after "
                        f"{step_n} attempt(s); last {len(tail)} line(s) of cargo output:")
            logs.extend(f"    | {line}" for line in tail)
    if not red_ok:
        if red_kind == "infra_error":
            logs.append("  INFRA_ERROR: red step never produced a test failure; "
                        "mutation is NOT counted as red")
        else:
            logs.append("  WARNING: mutation did NOT turn test red — guard may be vacuous")
    return entry, ok, logs


# ---------------------------------------------------------------------------
# P19-05 shard scheduling layer
# ---------------------------------------------------------------------------

# Static relative compile-cost weights by crate and cargo unit kind. Larger
# crates and full-library unit-test harnesses cost more to build/run.
_PACKAGE_WEIGHT = {
    "aiweb-core": 12,
    "aiweb-console": 18,
    "aiweb-ego": 20,
    "aiweb-headed": 14,
}


def estimate_mutation_weight(m) -> int:
    """Deterministic static weight used by LPT bin packing (pure, no I/O)."""
    w = _PACKAGE_WEIGHT.get(m.get("package", "aiweb-core"), 12)
    if m.get("lib", False):
        w += 8
    elif m.get("bin", False):
        w += 4
    # Small deterministic tie-spreader derived from target name length so
    # distinct regression binaries interleave across shards.
    w += len(m.get("target", TEST)) % 5
    return w


# Relative estimated cold-start (first compile+link of a unit binary in a shard's
# fresh target dir) and per-item marginal rebuild+link costs. Keeping a test
# target's mutations together in one shard avoids paying the cold link repeatedly.
_GROUP_SETUP_BASE = {
    "aiweb-core": 40,
    "aiweb-console": 60,
    "aiweb-ego": 85,
    "aiweb-headed": 75,
}
_ITEM_MARGINAL_BASE = {
    "aiweb-core": 12,
    "aiweb-console": 18,
    "aiweb-ego": 26,
    "aiweb-headed": 22,
}


def _unit_group_key(m) -> tuple[str, str, str]:
    """Compile-unit identity: (package, cargo unit kind, test target or '')."""
    unit_lib = bool(m.get("lib", False))
    unit_bin = bool(m.get("bin", False))
    return (
        m.get("package", "aiweb-core"),
        cargo_target_kind(unit_bin=unit_bin, unit_lib=unit_lib),
        "" if unit_lib else m.get("target", TEST),
    )


def _group_setup_cost(key) -> int:
    pkg, kind, _ = key
    cost = _GROUP_SETUP_BASE.get(pkg, 40)
    if kind == "--lib":
        cost += 20
    elif kind == "--bin":
        cost += 8
    return cost


def _item_marginal_cost(m) -> int:
    cost = _ITEM_MARGINAL_BASE.get(m.get("package", "aiweb-core"), 12)
    if m.get("lib", False):
        cost += 4
    return cost


def assign_shards(mutations, n: int) -> list[list[int]]:
    """Compile-unit clustered, exact-quota deterministic shard assignment.

    Bucket sizes are exactly `[base+1 if k < rem else base]` (`divmod(N, n)`).
    Uses bounded beam search over whole compile-unit groups to minimize bucket
    estimated cost `sum(setup of groups present) + sum(item marginal costs)`
    (primary `max(bucket_cost)`), with a capacity-constrained group-aware greedy
    fallback that mathematically guarantees exact target quotas. Pure, read-only,
    and independent of Python hash randomization.
    """
    if n < 1:
        raise ValueError(f"shards must be >= 1, got {n}")
    if n == 1:
        return [list(range(len(mutations)))]
    total_items = len(mutations)
    base, rem = divmod(total_items, n)
    target_sizes = tuple(base + 1 if k < rem else base for k in range(n))
    if total_items == 0:
        return [[] for _ in range(n)]

    grouped = {}
    for idx, m in enumerate(mutations):
        grouped.setdefault(_unit_group_key(m), []).append(idx)
    groups = []
    for key, idxs in sorted(
            grouped.items(),
            key=lambda kv: (-len(kv[1]), -_group_setup_cost(kv[0]), kv[0])):
        idxs_t = tuple(sorted(idxs))
        mcosts = tuple(_item_marginal_cost(mutations[i]) for i in idxs_t)
        groups.append((key, idxs_t, _group_setup_cost(key), mcosts, sum(mcosts)))

    # State: (counts_tuple, cost_loads_tuple, group_bitmask_per_bucket, index_tuples)
    zero_c = (0,) * n
    zero_l = (0,) * n
    zero_m = (0,) * n
    zero_b = ((),) * n
    beam = [(zero_c, zero_l, zero_m, zero_b)]
    width = 512
    for gi, (_, gidxs, setup, _, marginal_sum) in enumerate(groups):
        gc = len(gidxs)
        nxt = {}
        for counts, loads, masks, buckets in beam:
            for b in range(n):
                if counts[b] + gc > target_sizes[b]:
                    continue
                nc = list(counts)
                nc[b] += gc
                nl = list(loads)
                nl[b] += setup + marginal_sum
                nm = list(masks)
                nm[b] |= (1 << gi)
                nm_t = tuple(nm)
                if nm_t in nxt:
                    continue
                nb = list(buckets)
                nb[b] = nb[b] + gidxs
                nxt[nm_t] = (tuple(nc), tuple(nl), nm_t, tuple(nb))
        if not nxt:
            break

        def rank(st):
            _, loads, masks, _ = st
            s = sum(loads)
            dev = sum(abs(l * n - s) for l in loads)
            return (max(loads) * n + dev, sum(l * l for l in loads), masks)

        beam = sorted(nxt.values(), key=rank)[:width]

    exact = [st for st in beam if st[0] == target_sizes]
    if exact:
        best = min(exact, key=lambda st: (
            max(st[1]), sum(l * l for l in st[1]), tuple(sorted(b) for b in st[3])))
        return [sorted(b) for b in best[3]]

    # Guaranteed fallback: group-major items placed into non-full min-load buckets,
    # preferring buckets already holding the same compile unit. Since sum(target_sizes)
    # == total_items and every item goes to a non-full bucket, quotas are exact.
    buckets = [[] for _ in range(n)]
    loads = [0] * n
    counts = [0] * n
    present = [set() for _ in range(n)]
    for gkey, idxs, setup, mcosts, _ in groups:
        for i, mc in zip(idxs, mcosts):
            b = min(
                (k for k in range(n) if counts[k] < target_sizes[k]),
                key=lambda k: (0 if gkey in present[k] else 1, loads[k], counts[k], k))
            already = gkey in present[b]
            buckets[b].append(i)
            present[b].add(gkey)
            counts[b] += 1
            loads[b] += mc if already else (mc + setup)
    return [sorted(b) for b in buckets]


def shard_paths(shards: int, k: int, worktree_root=None, target_root=None):
    """Return (worktree_path, target_dir) for shard k of `shards` shards."""
    if worktree_root is None and shards == 1:
        wt_path = WT
    else:
        wt_root = pathlib.Path(worktree_root).resolve() if worktree_root is not None \
            else WT.parent
        wt_path = wt_root / (WT.name if shards == 1 else f"{WT.name}_s{k}")
    if target_root is None and shards == 1:
        target_dir = ROOT / ".mutation_target"
    else:
        t_root = pathlib.Path(target_root).resolve() if target_root is not None \
            else (ROOT / ".mutation_target")
        target_dir = t_root / f"s{k}"
    return wt_path, target_dir


def build_shard_plan(mutations, shards: int, worktree_root=None, target_root=None) -> dict:
    """Pure read-only shard plan JSON structure."""
    buckets = assign_shards(mutations, shards)
    shard_objs = []
    for k, indices in enumerate(buckets):
        wt_path, target_dir = shard_paths(shards, k, worktree_root, target_root)
        shard_objs.append({
            "shard": k,
            "indices": indices,
            "names": [mutations[i]["defect"] for i in indices],
            "worktree": str(wt_path),
            "target_dir": str(target_dir),
            "weight": sum(estimate_mutation_weight(mutations[i]) for i in indices),
            "count": len(indices),
        })
    return {
        "shards": shard_objs,
        "num_shards": shards,
        "shard_count": shards,
        "total": len(mutations),
        "total_mutations": len(mutations),
        "mutation_order": [m["defect"] for m in mutations],
    }


def _error_entry(m):
    return {
        "defect": m.get("defect", "<unknown>"),
        "guard_test": m.get("test", ""),
        "test_target": m.get("target", TEST),
        "package": m.get("package", "aiweb-core"),
        "cargo_mode": cargo_target_kind(unit_bin=m.get("bin", False),
                                       unit_lib=m.get("lib", False)),
        "green_baseline_rc": -1,
        "red_mutant_rc": -1,
        "green_restored_rc": -1,
        "red": False,
        "green": False,
        "passed": False,
        "red_classification": "infra_error",
        "green_baseline_classification": "infra_error",
        "green_restored_classification": "infra_error",
        "attempts": {"green_baseline": 0, "red": 0, "green_restored": 0},
    }


def _format_item_lines(m, entry, ok, logs, exc_msg=None):
    lines = []
    if exc_msg is not None:
        lines.append(f"[FAIL] {m.get('defect')}: unexpected error: {exc_msg}")
        return lines
    lines.append(f"[{'PASS' if ok else 'FAIL'}] {m['defect']}: package={entry['package']} "
                 f"target={entry['test_target']} "
                 f"red={entry['red']} (rc={entry['red_mutant_rc']}, {entry['red_classification']}, "
                 f"attempts={entry['attempts']['red']}) "
                 f"green={entry['green']} (rc={entry['green_baseline_rc']}/{entry['green_restored_rc']}, "
                 f"{entry['green_baseline_classification']}/{entry['green_restored_classification']}, "
                 f"attempts={entry['attempts']['green_baseline']}/{entry['attempts']['green_restored']})")
    lines.extend(logs)
    return lines


def _run_shard_worker(positions, mutations, ctx, shard_id=0, shard_total=None):
    """Run one shard's items serially (by ascending position) inside its context.

    Returns list of (position, entry, ok, lines) tuples. Never touches rg.WT or
    rg.ENV globals. Source bytes of each item are restored in run_one_mutation's
    finally block; a final best-effort worktree status check is left to cleanup.
    Emits flushed per-item progress and a summary line without altering `lines`.
    """
    if shard_total is None:
        shard_total = len(positions)
    out = []
    t0 = time.monotonic()
    for done, pos in enumerate(positions, 1):
        m = mutations[pos]
        item_t0 = time.monotonic()
        try:
            entry, ok, logs = run_one_mutation(m, ctx=ctx)
            lines = _format_item_lines(m, entry, ok, logs)
        except Exception as exc:
            entry, ok = _error_entry(m), False
            lines = _format_item_lines(m, entry, ok, [], exc_msg=str(exc))
        item_s = time.monotonic() - item_t0
        elapsed_s = time.monotonic() - t0
        print(f"[shard {shard_id}] {done}/{shard_total} idx={pos} "
              f"{'PASS' if ok else 'FAIL'} item_s={item_s:.2f} "
              f"elapsed_s={elapsed_s:.2f}", flush=True)
        out.append((pos, entry, ok, lines))
    ok_n = sum(1 for item in out if item[2])
    print(f"[shard {shard_id}] summary ok={ok_n}/{len(out)} "
          f"elapsed_s={time.monotonic() - t0:.2f}", flush=True)
    return out


def _remove_worktree_safely(repo_root: pathlib.Path, wt: pathlib.Path) -> None:
    """Remove ONLY the exact shard worktree path we created (never user paths)."""
    try:
        registered = _registered_worktrees(repo_root)
        if wt.resolve() in {p.resolve() for p in registered}:
            subprocess.run(["git", "worktree", "remove", "--force", str(wt)],
                           cwd=repo_root, capture_output=True, text=True)
        subprocess.run(["git", "worktree", "prune"],
                       cwd=repo_root, capture_output=True, text=True)
    except Exception as exc:  # cleanup must never mask the real gate result
        print(f"WARNING: shard worktree cleanup for {wt} reported: {exc}", file=sys.stderr)


def run_mutations_with_shards(mutations_or_indices=None, shards=1,
                              worktree_root=None, target_root=None,
                              matrix_path=None, *, indices=None, repo_root=ROOT):
    """Sync shard worktrees, run full preflight, then execute mutations.

    `mutations_or_indices` may be a list of mutation dicts (default MUTATIONS) or
    a list of int indices into MUTATIONS (also settable via `indices=`). Returns
    `(rc, matrix_dict_or_None)`; matrix is written to `matrix_path` (default
    `<repo_root>/tests/results/red_green_matrix.json`) only when preflight passed
    and all mutations ran. `matrix["mutations"]` is always ordered by the input
    sequence (for full MUTATIONS this is original global order 0..97).
    """
    if shards < 1:
        raise ValueError(f"--shards must be >= 1, got {shards}")
    repo_root = pathlib.Path(repo_root)
    if indices is not None:
        mutations = [MUTATIONS[i] for i in indices]
    elif mutations_or_indices is None:
        mutations = list(MUTATIONS)
    elif len(mutations_or_indices) > 0 and isinstance(mutations_or_indices[0], int):
        mutations = [MUTATIONS[i] for i in mutations_or_indices]
    else:
        mutations = list(mutations_or_indices)

    plan = build_shard_plan(mutations, shards, worktree_root, target_root)
    contexts = [
        ShardContext(wt=pathlib.Path(s["worktree"]),
                     target_dir=pathlib.Path(s["target_dir"]),
                     branch="")
        for s in plan["shards"]
    ]
    # Default --shards 1 keeps the legacy `mutation` worktree after the run;
    # parallel shards and custom worktree roots are cleaned up afterwards.
    cleanup_wts = shards > 1 or worktree_root is not None

    head_p = subprocess.run(["git", "rev-parse", "HEAD"], cwd=repo_root,
                            capture_output=True, text=True, check=True)
    head_sha = head_p.stdout.strip()
    synced = []
    try:
        try:
            for ctx in contexts:
                sync_isolated_worktree(repo_root, ctx.wt, branch="", ref=head_sha)
                synced.append(ctx)
        except subprocess.CalledProcessError as exc:
            print(f"ERROR: failed to sync isolated shard worktree to HEAD {head_sha}: {exc}",
                  file=sys.stderr)
            if getattr(exc, "stderr", None):
                print(exc.stderr, file=sys.stderr)
            return 2, None

        # Full preflight on EVERY shard worktree before running any mutation.
        errors = []
        for k, ctx in enumerate(contexts):
            for err in preflight_mutations(ctx.wt, mutations):
                errors.append(f"shard {k}: {err}")
        if errors:
            print(f"ERROR: red-green gate preflight failed with {len(errors)} error(s); "
                  f"no tests run, no sources modified, matrix NOT written:", file=sys.stderr)
            for err in errors:
                print(f"  - {err}", file=sys.stderr)
            return 2, None

        total = len(mutations)
        results = [None] * total
        all_ok = True
        if shards == 1:
            for pos, entry, ok, lines in _run_shard_worker(
                    list(range(total)), mutations, contexts[0],
                    shard_id=0, shard_total=total):
                all_ok = all_ok and ok
                results[pos] = entry
                for line in lines:
                    print(line, flush=True)
        else:
            with concurrent.futures.ThreadPoolExecutor(max_workers=shards) as pool:
                futures = []
                for k, s in enumerate(plan["shards"]):
                    if s["indices"]:
                        print(f"[shard {k}] running {len(s['indices'])} mutations in "
                              f"{contexts[k].wt} (target {contexts[k].target_dir})", flush=True)
                    futures.append(pool.submit(_run_shard_worker, s["indices"],
                                               mutations, contexts[k],
                                               shard_id=k, shard_total=len(s["indices"])))
                for fut in futures:
                    for pos, entry, ok, lines in fut.result():
                        all_ok = all_ok and ok
                        results[pos] = entry
                        for line in lines:
                            print(line, flush=True)

        matrix_all_ok = bool(all_ok and all(r is not None for r in results)
                             and len(results) == len(mutations))
        matrix = {
            "document_id": "AIPWE-REDGREEN-001",
            "date": "2026-12-19",
            "method": "mutation testing in isolated worktree; revert fix => red, restore fix => green",
            "classification": "red requires test_failed assertion failure; build/link/infra errors are retried and never counted as red or green",
            "mutations": results,
            "all_passed": matrix_all_ok,
            "note": "fixture-level only; not browser/sandbox/security evidence"
                    + f"; generated end-to-end by run_red_green_gate.py over {len(mutations)} mutations "
                      "in isolated worktree at current HEAD (all entries measured by run_test_classified "
                      "in this run; no manual JSON edits)",
        }
        out = pathlib.Path(matrix_path) if matrix_path is not None \
            else (repo_root / "tests/results/red_green_matrix.json")
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(matrix, ensure_ascii=False, indent=2) + "\n", encoding="utf8")
        try:
            label = out.relative_to(repo_root)
        except ValueError:
            label = out
        print(f"\nMatrix written to {label}")
        return (0 if matrix_all_ok else 1), matrix
    finally:
        if cleanup_wts:
            for ctx in synced:
                _remove_worktree_safely(repo_root, ctx.wt)


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Red-green mutation gate with cross-worktree shard parallelism.")
    parser.add_argument("--shards", type=int, default=1,
                        help="number of parallel shards (default 1, must be >= 1)")
    parser.add_argument("--dry-run-plan", action="store_true",
                        help="print deterministic shard plan JSON and exit 0 read-only")
    parser.add_argument("--worktree-root", default=None,
                        help="parent directory for shard worktrees (default: sibling of repo)")
    parser.add_argument("--target-root", default=None,
                        help="parent directory for shard CARGO_TARGET_DIR (default: .mutation_target)")
    args = parser.parse_args(argv)

    if args.shards < 1:
        print(f"ERROR: --shards must be an integer >= 1, got {args.shards} "
              "(no sources, matrix or worktrees touched)", file=sys.stderr)
        return 2

    worktree_root = pathlib.Path(args.worktree_root).resolve() if args.worktree_root else None
    target_root = pathlib.Path(args.target_root).resolve() if args.target_root else None

    if args.dry_run_plan:
        plan = build_shard_plan(MUTATIONS, args.shards, worktree_root, target_root)
        print(json.dumps(plan, ensure_ascii=False, indent=2))
        return 0

    rc, _ = run_mutations_with_shards(
        MUTATIONS, args.shards, worktree_root=worktree_root, target_root=target_root,
        matrix_path=ROOT / "tests/results/red_green_matrix.json", repo_root=ROOT)
    return rc


if __name__ == "__main__":
    sys.exit(main())
