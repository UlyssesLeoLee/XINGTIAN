#!/usr/bin/env python3
"""Red-green mutation gate for adversarial-review fixes.

For each confirmed defect, revert the fix in an ISOLATED worktree, run the
guarding regression (expect FAIL = red), restore the fix (expect PASS = green),
and record a red/green matrix. This proves each regression actually catches the
defect instead of passing vacuously.

The gate covers 11 mutations. Unlike the original 8 (all guarding
`adversarial_regressions`), each entry may name its own regression test binary
via the optional `"target"` key (e.g. the P2 fixture regressions
`clock_lease_regressions`, `effect_journal_regressions`,
`audit_trail_regressions`); when omitted the target defaults to
`adversarial_regressions`. A `"target"` is the `--test <name>` cargo target,
not a file path.

Scope honesty: these are fixture-level mutation checks only; they are NOT
browser, sandbox or security evidence.

Never mutates the caller's working tree. Output: tests/results/red_green_matrix.json
"""
import json, pathlib, shutil, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
# Works both from the main workspace (F:/XINGTIAN) and from a sibling worktree
# under F:/XINGTIAN_wt: the isolated mutation worktree is always
# F:/XINGTIAN_wt/mutation.
if ROOT.parent.name == "XINGTIAN_wt":
    WT = ROOT.parent / "mutation"
else:
    WT = ROOT.parent / "XINGTIAN_wt" / "mutation"
# Default cargo `--test` target for entries without an explicit "target".
TEST = "adversarial_regressions"
ENV = {"CARGO_TARGET_DIR": str(ROOT / ".mutation_target")}

# (defect, file, guard test, old[fixed], new[mutant], optional "target")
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
]


def run_test(test, target=TEST):
    import os
    env = dict(os.environ)
    env.update(ENV)
    cmd = ["cargo", "test", "-p", "aiweb-core", "--test", target, "--", "--exact", test]
    p = subprocess.run(cmd, cwd=WT, env=env, capture_output=True, text=True)
    return p.returncode, (p.stdout + p.stderr)


def main():
    if not WT.exists():
        # Remove a stale branch from an earlier aborted run, if present.
        subprocess.run(["git", "branch", "-D", "wp-redgreen-audit"],
                       cwd=ROOT, capture_output=True, text=True)
        subprocess.run(["git", "worktree", "add", "-b", "wp-redgreen-audit",
                        str(WT), "HEAD"], cwd=ROOT, check=True,
                       capture_output=True, text=True)

    results = []
    all_ok = True
    for m in MUTATIONS:
        test_target = m.get("target", TEST)
        path = WT / m["file"]
        original = path.read_text(encoding="utf8")
        if m["fixed"] not in original:
            print(f"ERROR: fixed snippet not found for {m['defect']}")
            all_ok = False
            break
        mutated = original.replace(m["fixed"], m["mutant"], 1)

        # GREEN baseline (fix present)
        green_rc, green_out = run_test(m["test"], test_target)
        # RED (fix reverted)
        path.write_text(mutated, encoding="utf8")
        red_rc, red_out = run_test(m["test"], test_target)
        # Restore
        path.write_text(original, encoding="utf8")
        restored_rc, restored_out = run_test(m["test"], test_target)

        red_ok = red_rc != 0
        green_ok = green_rc == 0 and restored_rc == 0
        ok = red_ok and green_ok
        all_ok = all_ok and ok
        results.append({
            "defect": m["defect"],
            "guard_test": m["test"],
            "test_target": test_target,
            "green_baseline_rc": green_rc,
            "red_mutant_rc": red_rc,
            "green_restored_rc": restored_rc,
            "red": red_ok,
            "green": green_ok,
            "passed": ok,
        })
        print(f"[{'PASS' if ok else 'FAIL'}] {m['defect']}: target={test_target} red={red_ok} (rc={red_rc}) green={green_ok} (rc={green_rc}/{restored_rc})")
        if not red_ok:
            print("  WARNING: mutation did NOT turn test red — guard may be vacuous")

    matrix = {
        "document_id": "AIPWE-REDGREEN-001",
        "date": "2026-12-19",
        "method": "mutation testing in isolated worktree; revert fix => red, restore fix => green",
        "mutations": results,
        "all_passed": all_ok,
        "note": "fixture-level only; not browser/sandbox/security evidence",
    }
    out = ROOT / "tests/results/red_green_matrix.json"
    out.write_text(json.dumps(matrix, ensure_ascii=False, indent=2) + "\n", encoding="utf8")
    print(f"\nMatrix written to {out.relative_to(ROOT)}")
    return 0 if all_ok else 1


if __name__ == "__main__":
    sys.exit(main())
