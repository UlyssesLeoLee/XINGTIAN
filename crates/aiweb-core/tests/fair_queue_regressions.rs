//! WP P2-06 weighted-fair-queue red regressions (fixture-level only).
//! Deterministic in-process model; NOT a real scheduler and NOT a benchmark of AC-03 /
//! NFR-020. Tests are single-threaded, without clocks, randomness, network or files.
use aiweb_core::fair_queue::WeightedFairQueue;
use aiweb_core::EngineError;

fn queue(max: usize, weights: &[(&str, u32)]) -> WeightedFairQueue {
    WeightedFairQueue::new(max, weights).unwrap()
}

fn enqueue_ids(q: &mut WeightedFairQueue, tenant: &str, count: usize) {
    for i in 0..count {
        q.enqueue(tenant, &format!("{tenant}-{i}")).unwrap();
    }
}

fn owner(item: &str) -> &str {
    item.split('-').next().unwrap_or("")
}

fn drain(q: &mut WeightedFairQueue, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    for _ in 0..limit {
        match q.dequeue() {
            Some(item) => out.push(item),
            None => break,
        }
    }
    out
}

fn assert_windows_have(out: &[String], window: usize, expected: &[(&str, usize)]) {
    assert!(
        out.len() >= window,
        "need at least one window of {window}, got {} items",
        out.len()
    );
    for start in 0..=out.len() - window {
        let slice = &out[start..start + window];
        for (tenant, want) in expected {
            let got = slice.iter().filter(|item| owner(item) == *tenant).count();
            assert_eq!(
                got, *want,
                "window starting at {start} tenant {tenant}: {slice:?}"
            );
        }
    }
}

#[test]
fn red_p2_06_weighted_share_exact_over_full_round() {
    let weights = [("A", 3), ("B", 1), ("C", 2)];
    let mut q = queue(100, &weights);
    for (tenant, _) in weights {
        enqueue_ids(&mut q, tenant, 20);
    }
    assert_eq!(q.len(), 60);

    // First 36 dequeues = 6 full rounds; all tenants stay non-empty throughout
    // (A consumes 18 of 20, B 6 of 20, C 12 of 20).
    let out = drain(&mut q, 36);
    assert_eq!(out.len(), 36);
    assert_windows_have(&out, 6, &[("A", 3), ("B", 1), ("C", 2)]);
    assert_eq!(out.iter().filter(|i| owner(i) == "A").count(), 18);
    assert_eq!(out.iter().filter(|i| owner(i) == "B").count(), 6);
    assert_eq!(out.iter().filter(|i| owner(i) == "C").count(), 12);

    // Exact periodic block order: A^3 B^1 C^2 repeated.
    let expected_round = ["A", "A", "A", "B", "C", "C"];
    for (idx, item) in out.iter().enumerate() {
        assert_eq!(owner(item), expected_round[idx % 6], "index {idx}");
    }

    // Per-tenant FIFO order is preserved inside each block.
    let a_items: Vec<&String> = out.iter().filter(|i| owner(i) == "A").collect();
    let a_expected: Vec<String> = (0..18).map(|i| format!("A-{i}")).collect();
    assert_eq!(a_items, a_expected.iter().collect::<Vec<_>>());

    // Everything drains and then reports empty.
    let rest = drain(&mut q, 100);
    assert_eq!(out.len() + rest.len(), 60);
    assert!(q.is_empty());
    assert_eq!(q.dequeue(), None);
}

#[test]
fn red_p2_06_work_conserving_when_tenant_empties() {
    // Case 1: heavy tenant empties immediately; light tenant keeps the queue busy.
    let mut q = queue(16, &[("A", 3), ("B", 1)]);
    enqueue_ids(&mut q, "A", 1);
    enqueue_ids(&mut q, "B", 5);
    let mut out = Vec::new();
    while let Some(item) = q.dequeue() {
        out.push(item);
        assert!(
            out.len() <= 6,
            "dequeue must never yield more than enqueued"
        );
    }
    assert_eq!(
        out,
        vec!["A-0", "B-0", "B-1", "B-2", "B-3", "B-4"],
        "unused quota of an emptied tenant must not idle"
    );
    assert_eq!(q.dequeue(), None);

    // Case 2: three tenants, one always empty, another empties after two items.
    // weights A=5, B=1, C=1; every dequeue must return Some while work remains.
    let mut q = queue(16, &[("A", 5), ("B", 1), ("C", 1)]);
    enqueue_ids(&mut q, "A", 2);
    enqueue_ids(&mut q, "B", 3);
    let mut out = Vec::new();
    for step in 0..5 {
        let item = q
            .dequeue()
            .unwrap_or_else(|| panic!("idle dequeue at step {step} with work pending"));
        out.push(item);
    }
    assert_eq!(out, vec!["A-0", "A-1", "B-0", "B-1", "B-2"]);
    assert!(q.is_empty());
    assert_eq!(q.dequeue(), None);
    assert_eq!(q.pending("A"), Ok(0));
    assert_eq!(q.pending("B"), Ok(0));
    assert_eq!(q.pending("C"), Ok(0));
}

#[test]
fn red_p2_06_no_starvation_bound_holds() {
    let weights = [("A", 3u32), ("B", 1u32), ("C", 2u32)];
    let total_weight: u32 = weights.iter().map(|(_, w)| *w).sum();
    let mut q = queue(200, &weights);
    for (tenant, _) in weights {
        enqueue_ids(&mut q, tenant, 40);
    }

    // 60 dequeues = 10 rounds; all tenants stay non-empty (A uses 30 of 40).
    let out = drain(&mut q, 60);
    assert_eq!(out.len(), 60);

    for (tenant, weight) in weights {
        let mut last: Option<usize> = None;
        let mut seen = 0usize;
        for (idx, item) in out.iter().enumerate() {
            if owner(item) != tenant {
                continue;
            }
            if let Some(prev) = last {
                let others_between = idx - prev - 1;
                let bound = (total_weight - weight) as usize;
                assert!(
                    others_between <= bound,
                    "tenant {tenant} starved: {others_between} other dequeues between \
                     positions {prev} and {idx} exceeds bound {bound}"
                );
            }
            last = Some(idx);
            seen += 1;
        }
        assert!(seen > 0, "tenant {tenant} never served");
    }

    // The rest still drains completely; None only when empty.
    let rest = drain(&mut q, 200);
    assert_eq!(out.len() + rest.len(), 120);
    assert!(q.is_empty());
    assert_eq!(q.dequeue(), None);
}

#[test]
fn red_p2_06_late_arrival_served_within_bound() {
    let weights = [("A", 2u32), ("B", 2u32), ("C", 2u32)];
    let mut q = queue(100, &weights);
    enqueue_ids(&mut q, "A", 20);
    enqueue_ids(&mut q, "B", 20);

    // Consume one item so the rotation is mid-round, then C (previously empty) arrives.
    assert_eq!(q.dequeue(), Some("A-0".to_string()));
    q.enqueue("C", "C-0").unwrap();
    assert_eq!(q.pending("C"), Ok(1));

    let others_bound = (weights.iter().map(|(_, w)| *w).sum::<u32>() - 2) as usize;
    let mut others_before_c = 0usize;
    let mut c_seen = false;
    for _ in 0..=others_bound {
        let item = q.dequeue().expect("work pending");
        if owner(&item) == "C" {
            assert_eq!(item, "C-0");
            c_seen = true;
            break;
        }
        others_before_c += 1;
    }
    assert!(c_seen, "late-arriving tenant C was starved past its bound");
    assert!(
        others_before_c <= others_bound,
        "C waited {others_before_c} dequeues, bound is {others_bound}"
    );
    // Deterministic model: A-1, then B's block, then C.
    assert_eq!(others_before_c, 3);
}

#[test]
fn red_p2_06_unknown_tenant_unauthorized() {
    let mut q = queue(8, &[("A", 1), ("B", 2)]);
    assert_eq!(q.enqueue("C", "c-0"), Err(EngineError::Unauthorized));
    assert_eq!(q.enqueue("a", "a-0"), Err(EngineError::Unauthorized));
    assert_eq!(q.enqueue(" A", "a-0"), Err(EngineError::Unauthorized));
    assert_eq!(q.enqueue("", "a-0"), Err(EngineError::Unauthorized));
    assert_eq!(q.pending("C"), Err(EngineError::Unauthorized));
    assert_eq!(q.remove_tenant("C"), Err(EngineError::Unauthorized));
    assert_eq!(q.weight("C"), Err(EngineError::Unauthorized));
    // Rejections leave the fixture untouched.
    assert!(q.is_empty());
    assert_eq!(q.pending("A"), Ok(0));
    assert_eq!(q.pending("B"), Ok(0));

    // Known tenant with a blank item id is an invalid precondition, not Unauthorized.
    assert_eq!(q.enqueue("A", ""), Err(EngineError::InvalidPrecondition));
    assert_eq!(
        q.enqueue("A", "  \t"),
        Err(EngineError::InvalidPrecondition)
    );
    assert!(q.is_empty());

    assert_eq!(q.weight("A"), Ok(1));
    assert_eq!(q.weight("B"), Ok(2));
    assert!(q.enqueue("A", "a-0").is_ok());
}

#[test]
fn red_p2_06_capacity_and_duplicate_item_rejected() {
    let mut q = queue(3, &[("A", 1), ("B", 1)]);

    q.enqueue("A", "A-0").unwrap();
    assert_eq!(q.enqueue("A", "A-0"), Err(EngineError::Conflict));
    q.enqueue("B", "B-0").unwrap();
    assert_eq!(q.enqueue("B", "A-0"), Err(EngineError::Conflict));
    assert_eq!(q.len(), 2);

    q.enqueue("A", "A-1").unwrap();
    assert_eq!(q.len(), 3);
    assert_eq!(q.pending("A"), Ok(2));
    assert_eq!(q.pending("B"), Ok(1));

    // Capacity is bounded across all tenants.
    assert_eq!(q.enqueue("B", "B-1"), Err(EngineError::ResourceExhausted));
    assert_eq!(q.len(), 3);
    assert_eq!(q.pending("B"), Ok(1));

    // Documented precedence: duplicate check precedes capacity check.
    assert_eq!(q.enqueue("A", "A-1"), Err(EngineError::Conflict));

    // A dequeued id is free again.
    assert_eq!(q.dequeue(), Some("A-0".to_string()));
    assert_eq!(q.len(), 2);
    q.enqueue("B", "A-0").unwrap();
    assert_eq!(q.len(), 3);
    assert_eq!(q.enqueue("B", "B-1"), Err(EngineError::ResourceExhausted));

    // remove_tenant frees both capacity and item ids.
    assert_eq!(q.remove_tenant("A"), Ok(1));
    assert_eq!(q.len(), 2);
    assert_eq!(q.pending("A"), Ok(0));
    q.enqueue("B", "A-1").unwrap();
    assert_eq!(q.len(), 3);
    assert_eq!(q.enqueue("A", "A-2"), Err(EngineError::ResourceExhausted));

    let rest = drain(&mut q, 10);
    assert_eq!(rest, vec!["B-0", "A-0", "A-1"]);
    assert!(q.is_empty());
}

#[test]
fn red_p2_06_invalid_config_rejected() {
    assert_eq!(
        WeightedFairQueue::new(0, &[("A", 1)]).err(),
        Some(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        WeightedFairQueue::new(4, &[]).err(),
        Some(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        WeightedFairQueue::new(4, &[("", 1)]).err(),
        Some(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        WeightedFairQueue::new(4, &[(" ", 1)]).err(),
        Some(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        WeightedFairQueue::new(4, &[("A", 0), ("B", 1)]).err(),
        Some(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        WeightedFairQueue::new(4, &[("A", 1), ("B", 2), ("A", 3)]).err(),
        Some(EngineError::InvalidPrecondition)
    );

    let mut q = queue(4, &[("B", 2), ("A", 1)]);
    assert_eq!(q.max_queued(), 4);
    assert!(q.is_empty());
    assert_eq!(q.len(), 0);
    assert_eq!(
        q.weights(),
        vec![("A".to_string(), 1), ("B".to_string(), 2)]
    );
    assert_eq!(q.weight("A"), Ok(1));
    assert_eq!(q.weight("B"), Ok(2));
    assert_eq!(q.dequeue(), None);
}

#[test]
fn red_p2_06_remove_tenant_drops_pending_and_preserves_fairness() {
    let mut q = queue(100, &[("A", 3), ("B", 1), ("C", 2)]);
    enqueue_ids(&mut q, "A", 20);
    enqueue_ids(&mut q, "B", 9);
    enqueue_ids(&mut q, "C", 20);
    assert_eq!(q.len(), 49);

    assert_eq!(q.remove_tenant("B"), Ok(9));
    assert_eq!(q.len(), 40);
    assert_eq!(q.pending("B"), Ok(0));
    assert_eq!(q.pending("A"), Ok(20));
    assert_eq!(q.pending("C"), Ok(20));
    assert_eq!(q.remove_tenant("B"), Ok(0));

    // Remaining tenants share the full window 5 = 3 A + 2 C with no B residue.
    // 30 dequeues keep both tenants non-empty throughout (A uses 18 of 20, C 12 of 20).
    let out = drain(&mut q, 30);
    assert_eq!(out.len(), 30);
    assert_windows_have(&out, 5, &[("A", 3), ("C", 2)]);
    assert!(out.iter().all(|item| owner(item) != "B"));
    let rest = drain(&mut q, 100);
    assert_eq!(out.len() + rest.len(), 40);
    assert!(q.is_empty());
    assert_eq!(q.dequeue(), None);

    // Re-adding the removed tenant after the rotation went empty starts a clean round.
    assert_eq!(q.remove_tenant("A"), Ok(0));
    assert_eq!(q.remove_tenant("C"), Ok(0));
    enqueue_ids(&mut q, "A", 20);
    enqueue_ids(&mut q, "B", 20);
    enqueue_ids(&mut q, "C", 20);
    let out = drain(&mut q, 36);
    assert_eq!(out.len(), 36);
    assert_windows_have(&out, 6, &[("A", 3), ("B", 1), ("C", 2)]);
    let rest = drain(&mut q, 100);
    assert_eq!(out.len() + rest.len(), 60);
}

#[test]
fn red_p2_06_remove_cursor_tenant_rotation_remains_fair() {
    let mut q = queue(100, &[("A", 1), ("B", 1), ("C", 1)]);
    enqueue_ids(&mut q, "A", 10);
    enqueue_ids(&mut q, "B", 10);
    enqueue_ids(&mut q, "C", 10);

    // After one dequeue the cursor points at B; remove B while it is the cursor tenant.
    assert_eq!(q.dequeue(), Some("A-0".to_string()));
    assert_eq!(q.remove_tenant("B"), Ok(10));
    assert_eq!(q.len(), 19);

    // Remaining A and C alternate 1:1 (any window of 2 has one of each); B never appears.
    let out = drain(&mut q, 8);
    assert_eq!(out.len(), 8);
    assert_windows_have(&out, 2, &[("A", 1), ("C", 1)]);
    assert!(out.iter().all(|item| owner(item) != "B"));
    assert_eq!(
        out,
        vec!["C-0", "A-1", "C-1", "A-2", "C-2", "A-3", "C-3", "A-4"]
    );

    let rest = drain(&mut q, 100);
    assert_eq!(out.len() + rest.len(), 19);
    assert!(q.is_empty());
}

#[test]
fn red_p2_06_single_tenant_fifo_and_empty_lifecycle() {
    let mut q = queue(4, &[("solo", 3)]);
    assert!(q.is_empty());
    assert_eq!(q.dequeue(), None);
    assert_eq!(q.len(), 0);

    q.enqueue("solo", "solo-0").unwrap();
    q.enqueue("solo", "solo-1").unwrap();
    q.enqueue("solo", "solo-2").unwrap();
    q.enqueue("solo", "solo-3").unwrap();
    assert_eq!(q.len(), 4);
    assert!(!q.is_empty());
    assert_eq!(q.pending("solo"), Ok(4));
    assert_eq!(
        q.enqueue("solo", "solo-4"),
        Err(EngineError::ResourceExhausted)
    );

    assert_eq!(q.dequeue(), Some("solo-0".to_string()));
    assert_eq!(q.dequeue(), Some("solo-1".to_string()));
    assert_eq!(q.dequeue(), Some("solo-2".to_string()));
    assert_eq!(q.dequeue(), Some("solo-3".to_string()));
    assert!(q.is_empty());
    assert_eq!(q.dequeue(), None);
    assert_eq!(q.pending("solo"), Ok(0));
}

fn run_script(reversed_config: bool) -> (Vec<String>, usize, Vec<usize>) {
    let mut q = if reversed_config {
        queue(64, &[("C", 2), ("B", 1), ("A", 3)])
    } else {
        queue(64, &[("A", 3), ("B", 1), ("C", 2)])
    };
    let mut out = Vec::new();
    for round in 0..4 {
        for tenant in ["A", "B", "C"] {
            for k in 0..2 {
                q.enqueue(tenant, &format!("{tenant}-{round}-{k}")).unwrap();
            }
        }
        out.extend(drain(&mut q, 3));
    }
    // Interleave removals, late arrivals and plain enqueues deterministically.
    let dropped = q.remove_tenant("B").unwrap();
    q.enqueue("C", "C-late").unwrap();
    q.enqueue("B", "B-late").unwrap();
    q.enqueue("A", "A-late").unwrap();
    out.extend(drain(&mut q, 6));
    for i in 0..5 {
        q.enqueue("A", &format!("A-tail-{i}")).unwrap();
        if i % 2 == 0 {
            q.enqueue("C", &format!("C-tail-{i}")).unwrap();
        }
    }
    out.extend(drain(&mut q, 64));
    let counts = vec![
        q.pending("A").unwrap(),
        q.pending("B").unwrap(),
        q.pending("C").unwrap(),
    ];
    (out, dropped, counts)
}

#[test]
fn red_p2_06_deterministic_replay() {
    let first = run_script(false);
    let second = run_script(false);
    assert_eq!(
        first, second,
        "identical op sequences must replay identically"
    );
    assert!(first.1 >= 1, "remove_tenant drops B's pending items");
    assert_eq!(first.2, vec![0, 0, 0]);
    assert!(first.0.len() > 20);
    assert!(first.0.iter().any(|i| owner(i) == "B"));

    // Rotation order is tenant-name order, independent of config declaration order.
    let reversed = run_script(true);
    assert_eq!(first, reversed);
}
