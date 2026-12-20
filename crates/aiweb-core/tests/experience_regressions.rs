//! Deterministic red regressions for WP P3-07 experience distillation and
//! stable replay fixture.
//!
//! Controlled in-process semantic model only: NOT a real script executor, NOT
//! an automatic learning system, NOT a persistent store, and NOT a security
//! mechanism. No clock, threads, randomness, network or filesystem.
use aiweb_core::experience::{normalize_domain, RecipeBook, RunOutcome};
use aiweb_core::EngineError;

#[test]
fn red_p3_07_failed_or_canceled_run_cannot_be_distilled() {
    let mut book = RecipeBook::new();
    assert_eq!(
        book.save(
            "example.com",
            "login",
            &["user"],
            &["fill user", "click submit"],
            "run-fail",
            RunOutcome::Failed,
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        book.save(
            "example.com",
            "login",
            &["user"],
            &["fill user"],
            "run-cancel",
            RunOutcome::Canceled,
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert!(book.is_empty());
    assert_eq!(book.len(), 0);
    assert_eq!(book.total_versions(), 0);
    assert!(book.latest("example.com", "login").is_none());
    assert!(book.versions("example.com", "login").is_empty());

    // The first successful save still starts at version 1: no version burned.
    let ok = book
        .save(
            "example.com",
            "login",
            &["user"],
            &["fill user", "click submit"],
            "run-ok",
            RunOutcome::Succeeded,
        )
        .unwrap();
    assert_eq!(ok.version(), 1);
    assert_eq!(ok.source_run_id(), "run-ok");

    // A failure after a success neither adds a version nor overwrites history.
    assert_eq!(
        book.save(
            "example.com",
            "login",
            &["user"],
            &["other step"],
            "run-fail-2",
            RunOutcome::Failed,
        ),
        Err(EngineError::InvalidPrecondition)
    );
    let history = book.versions("example.com", "login");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].version(), 1);
    assert_eq!(history[0].source_run_id(), "run-ok");
    assert_eq!(book.latest("example.com", "login").unwrap().version(), 1);
}

#[test]
fn red_p3_07_versions_monotonic_history_retained() {
    let mut book = RecipeBook::new();
    let runs = [
        ("r1", &["open home"][..], &["q"][..]),
        ("r2", &["open home", "type query"][..], &["q", "lang"][..]),
        (
            "r3",
            &["open home", "type query", "submit"][..],
            &["q", "lang"][..],
        ),
    ];
    let mut observed = Vec::new();
    for (run_id, steps, params) in runs {
        let saved = book
            .save(
                "example.com",
                "search",
                params,
                steps,
                run_id,
                RunOutcome::Succeeded,
            )
            .unwrap();
        observed.push(saved.version());
        assert_eq!(saved.version(), observed.len() as u64);
    }
    assert_eq!(observed, vec![1, 2, 3]);

    let history = book.versions("example.com", "search");
    assert_eq!(history.len(), 3);
    let versions: Vec<u64> = history.iter().map(|recipe| recipe.version()).collect();
    assert_eq!(versions, vec![1, 2, 3]);
    let run_ids: Vec<&str> = history
        .iter()
        .map(|recipe| recipe.source_run_id())
        .collect();
    assert_eq!(run_ids, vec!["r1", "r2", "r3"]);
    // Older versions are preserved intact, not overwritten by newer ones.
    assert_eq!(history[0].steps().len(), 1);
    assert_eq!(history[0].params(), &["q".to_string()]);
    assert_eq!(history[1].steps().len(), 2);
    assert_eq!(history[2].steps().len(), 3);
    assert_eq!(history[2].params(), &["q".to_string(), "lang".to_string()]);
    assert_eq!(book.total_versions(), 3);
    assert_eq!(book.len(), 1);
}

#[test]
fn red_p3_07_cross_domain_replay_unauthorized() {
    let mut book = RecipeBook::new();
    book.save(
        "example.com",
        "checkout",
        &["item"],
        &["click buy"],
        "r1",
        RunOutcome::Succeeded,
    )
    .unwrap();
    for foreign in [
        "www.example.com",
        "evil-example.com",
        "other.com",
        "sub.example.com",
        "example.com.au",
    ] {
        assert_eq!(
            book.replay(foreign, "checkout", &[("item", "sku-1")]),
            Err(EngineError::Unauthorized),
            "domain {foreign} must not replay example.com recipe"
        );
        assert!(book.latest(foreign, "checkout").is_none());
        assert!(book.versions(foreign, "checkout").is_empty());
    }
    // Exact same domain is allowed.
    let recipe = book
        .replay("example.com", "checkout", &[("item", "sku-1")])
        .unwrap();
    assert_eq!(recipe.domain(), "example.com");
    assert_eq!(recipe.name(), "checkout");
    assert_eq!(recipe.version(), 1);
}

#[test]
fn red_p3_07_wildcard_and_malformed_domain_rejected() {
    let mut book = RecipeBook::new();
    for bad in [
        "",
        "   ",
        "*",
        "*.example.com",
        "example.com*",
        "https://example.com",
        "http://example.com",
        "example.com/path",
        "example.com?x=1",
        "example.com/login?x=1",
        "example.com:443",
        "user@example.com",
        "exa mple.com",
        ".example.com",
        "example.com.",
        "example..com",
    ] {
        assert_eq!(
            normalize_domain(bad),
            Err(EngineError::InvalidPrecondition),
            "{bad:?} must fail normalization"
        );
        assert_eq!(
            book.save(bad, "op", &[], &["step"], "r1", RunOutcome::Succeeded),
            Err(EngineError::InvalidPrecondition),
            "{bad:?} must be rejected by save"
        );
        assert_eq!(
            book.replay(bad, "op", &[]),
            Err(EngineError::InvalidPrecondition),
            "{bad:?} must be rejected by replay"
        );
        assert!(book.latest(bad, "op").is_none());
        assert!(book.versions(bad, "op").is_empty());
    }
    assert!(book.is_empty());
    assert_eq!(book.total_versions(), 0);
    assert_eq!(normalize_domain("Example.COM").unwrap(), "example.com");
}

#[test]
fn red_p3_07_missing_extra_or_blank_args_rejected() {
    let mut book = RecipeBook::new();
    book.save(
        "example.com",
        "search",
        &["query", "page"],
        &["fill query", "set page", "submit"],
        "r1",
        RunOutcome::Succeeded,
    )
    .unwrap();
    let cases: &[&[(&str, &str)]] = &[
        &[("query", "cats")],                                // missing "page"
        &[],                                                 // missing all
        &[("query", "cats"), ("page", "1"), ("extra", "x")], // extra/unknown
        &[("query", "cats"), ("other", "1")],                // unknown + missing
        &[("query", "cats"), ("page", "   ")],               // blank value
        &[("query", ""), ("page", "1")],                     // empty value
        &[("  ", "cats"), ("page", "1")],                    // blank name
        &[("query", "cats"), ("page", " \t\n")],             // whitespace-only value
    ];
    for args in cases {
        assert_eq!(
            book.replay("example.com", "search", args),
            Err(EngineError::InvalidPrecondition),
            "args {args:?} must be rejected"
        );
    }
    // Valid args (order-independent) still succeed and return latest.
    let recipe = book
        .replay("example.com", "search", &[("page", "1"), ("query", "cats")])
        .unwrap();
    assert_eq!(recipe.version(), 1);
}

#[test]
fn red_p3_07_duplicate_params_and_blank_steps_rejected() {
    let mut book = RecipeBook::new();
    // Duplicate parameter names in a single save are rejected.
    assert_eq!(
        book.save(
            "example.com",
            "op",
            &["item", "item"],
            &["click"],
            "r1",
            RunOutcome::Succeeded
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // A whitespace-padded duplicate (which would collide after trimming) is
    // rejected as well.
    assert_eq!(
        book.save(
            "example.com",
            "op",
            &["item", " item "],
            &["click"],
            "r1",
            RunOutcome::Succeeded
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Duplicate arg names rejected at replay even when the set would match.
    book.save(
        "example.com",
        "op",
        &["item"],
        &["click"],
        "r2",
        RunOutcome::Succeeded,
    )
    .unwrap();
    assert_eq!(
        book.replay("example.com", "op", &[("item", "a"), ("item", "b")]),
        Err(EngineError::InvalidPrecondition)
    );
    // Steps: empty list or any blank step is rejected.
    assert_eq!(
        book.save("example.com", "two", &[], &[], "r3", RunOutcome::Succeeded),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        book.save(
            "example.com",
            "two",
            &[],
            &["ok step", "   "],
            "r3",
            RunOutcome::Succeeded
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert!(book.latest("example.com", "two").is_none());
    // The failed saves did not consume a version for "op".
    assert_eq!(
        book.save(
            "example.com",
            "op",
            &["item"],
            &["click"],
            "r4",
            RunOutcome::Succeeded
        )
        .unwrap()
        .version(),
        2
    );
}

#[test]
fn red_p3_07_latest_replay_uses_highest_version() {
    let mut book = RecipeBook::new();
    book.save(
        "example.com",
        "order",
        &["sku"],
        &["open order", "submit"],
        "r1",
        RunOutcome::Succeeded,
    )
    .unwrap();
    book.save(
        "example.com",
        "order",
        &["sku", "qty"],
        &["open order", "set qty", "submit"],
        "r2",
        RunOutcome::Succeeded,
    )
    .unwrap();
    // Latest (v2) params are {sku, qty}; v1-only args no longer validate.
    assert_eq!(
        book.replay("example.com", "order", &[("sku", "A1")]),
        Err(EngineError::InvalidPrecondition)
    );
    let latest = book
        .replay("example.com", "order", &[("qty", "2"), ("sku", "A1")])
        .unwrap();
    assert_eq!(latest.version(), 2);
    assert_eq!(latest.source_run_id(), "r2");
    assert_eq!(latest.params().len(), 2);

    book.save(
        "example.com",
        "order",
        &["sku", "qty"],
        &["open order", "set qty", "submit", "confirm"],
        "r3",
        RunOutcome::Succeeded,
    )
    .unwrap();
    let newest = book
        .replay("example.com", "order", &[("sku", "A1"), ("qty", "2")])
        .unwrap();
    assert_eq!(newest.version(), 3);
    assert_eq!(newest.source_run_id(), "r3");
    assert_eq!(newest.steps().len(), 4);
}

#[test]
fn red_p3_07_invalid_inputs_rejected() {
    let mut book = RecipeBook::new();
    // Blank run id.
    assert_eq!(
        book.save(
            "example.com",
            "op",
            &[],
            &["step"],
            "  ",
            RunOutcome::Succeeded
        ),
        Err(EngineError::InvalidPrecondition)
    );
    // Blank / whitespace-bearing name.
    for bad_name in ["", "   ", "a b", "op\t", " op"] {
        assert_eq!(
            book.save(
                "example.com",
                bad_name,
                &[],
                &["step"],
                "r1",
                RunOutcome::Succeeded
            ),
            Err(EngineError::InvalidPrecondition),
            "name {bad_name:?} must be rejected"
        );
    }
    // Blank or whitespace-bearing params.
    for bad_params in [&[""][..], &["   "][..], &["a b"][..], &[" x"][..]] {
        assert_eq!(
            book.save(
                "example.com",
                "op",
                bad_params,
                &["step"],
                "r1",
                RunOutcome::Succeeded
            ),
            Err(EngineError::InvalidPrecondition),
            "params {bad_params:?} must be rejected"
        );
    }
    // Replay blanks and unknown names.
    book.save(
        "example.com",
        "op",
        &[],
        &["step"],
        "r1",
        RunOutcome::Succeeded,
    )
    .unwrap();
    assert_eq!(
        book.replay("example.com", "", &[]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        book.replay("example.com", "unknown", &[]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        book.replay("example.com", "op", &[("unexpected", "1")]),
        Err(EngineError::InvalidPrecondition)
    );
    // Empty params are legal and replay with no args.
    let recipe = book.replay("example.com", "op", &[]).unwrap();
    assert_eq!(recipe.version(), 1);
    assert!(recipe.params().is_empty());
    // Rejections never changed the book.
    assert_eq!(book.len(), 1);
    assert_eq!(book.total_versions(), 1);
}

#[test]
fn red_p3_07_domain_normalization_exact_scope() {
    let mut book = RecipeBook::new();
    let saved = book
        .save(
            "  EXAMPLE.COM  ",
            "op",
            &["x"],
            &["step"],
            " r1 ",
            RunOutcome::Succeeded,
        )
        .unwrap();
    assert_eq!(saved.domain(), "example.com");
    assert_eq!(saved.source_run_id(), "r1");
    // Case-insensitive same scope: replay under other casings succeeds.
    let replay = book.replay("Example.Com", "op", &[("x", "1")]).unwrap();
    assert_eq!(replay.version(), 1);
    // Subdomain is NOT the same scope even though the base domain matches.
    assert_eq!(
        book.replay("www.EXAMPLE.com", "op", &[("x", "1")]),
        Err(EngineError::Unauthorized)
    );
    assert!(book.latest("www.example.com", "op").is_none());
    // A subdomain save creates its own separate version line.
    let sub = book
        .save(
            "www.example.com",
            "op",
            &["x"],
            &["step"],
            "r2",
            RunOutcome::Succeeded,
        )
        .unwrap();
    assert_eq!(sub.version(), 1);
    assert_eq!(sub.domain(), "www.example.com");
    assert_eq!(book.len(), 2);
    assert_eq!(book.latest("example.com", "op").unwrap().version(), 1);
    assert_eq!(book.latest("www.example.com", "op").unwrap().version(), 1);
}

#[test]
fn red_p3_07_replay_is_pure_and_validates_before_lookup() {
    let mut book = RecipeBook::new();
    let snapshot_before = (
        book.len(),
        book.total_versions(),
        book.versions("example.com", "missing").len(),
    );
    assert_eq!(
        book.replay("example.com", "missing", &[]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        (
            book.len(),
            book.total_versions(),
            book.versions("example.com", "missing").len(),
        ),
        snapshot_before
    );
    assert!(book.is_empty());

    book.save(
        "example.com",
        "op",
        &["a"],
        &["step"],
        "r1",
        RunOutcome::Succeeded,
    )
    .unwrap();
    let snapshot: Vec<_> = book
        .versions("example.com", "op")
        .into_iter()
        .cloned()
        .collect();
    // Cross-domain request with malformed args: args are validated first.
    assert_eq!(
        book.replay("other.com", "op", &[("a", "")]),
        Err(EngineError::InvalidPrecondition)
    );
    // Invalid domain with well-formed args: domain check precedes lookup.
    assert_eq!(
        book.replay("bad domain", "op", &[("a", "1")]),
        Err(EngineError::InvalidPrecondition)
    );
    // Valid replay returns the stored recipe and mutates nothing.
    let recipe = book.replay("example.com", "op", &[("a", "1")]).unwrap();
    assert_eq!(recipe.source_run_id(), "r1");
    let after: Vec<_> = book
        .versions("example.com", "op")
        .into_iter()
        .cloned()
        .collect();
    assert_eq!(after, snapshot);
    assert_eq!(book.len(), 1);
    assert_eq!(book.total_versions(), 1);
}
