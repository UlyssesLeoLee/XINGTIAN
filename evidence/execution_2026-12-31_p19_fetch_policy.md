# P19-02 Execution Evidence — `HttpFetcher` Tightening-Only Policy Hook Chain

- Date: 2026-12-31
- Branch: `wp-p19-fetch-policy`
- Base: `dev` `938f3e2280e5d73442fbf47370fdb1826283435c` (includes P17-01 transport)
- Worktree: `F:/XINGTIAN_wt/p19-fetch-policy` (all operations confined to this worktree)
- Target dir: `F:/XINGTIAN_wt/targets/p19-fetch-policy` (`CARGO_BUILD_JOBS=6`, all cargo invocations `--offline`, pure `std`)
- Final source SHA-256 (`crates/aiweb-core/src/http_client.rs`): `74100e0fc240cda524009e254df5185d861c068df1b0be850e06b7c3553dfcd4` (verified byte-identical after every mutation restore).

## 1. Changed Files (within WP ownership)

- `crates/aiweb-core/src/http_client.rs` (modified)
- `crates/aiweb-core/tests/p19_fetch_policy_tests.rs` (new, 10 tests)
- `evidence/execution_2026-12-31_p19_fetch_policy.md` (this evidence doc)

No changes to `browser.rs`, `Cargo.toml`, `Cargo.lock`, `LICENSE`, `SBOM.json`, `test_registry.json`, SEC files, `run_all*`, `run_red_green_gate.py`, `MANIFEST.sha256`, `tests/results/red_green_matrix.json`, or README. `run_red_green_gate.py` `main()` / `sync_isolated_worktree()` / `run_one_mutation()` were never called; only `importlib` load for `preflight_mutations`, `read_normalized_source`, `classify`, and `MUTATIONS`. Mutation loops were custom minimal scripts using explicit `CARGO_TARGET_DIR`.

## 2. Public API and Internal `FetchPolicyChain`

### Public API signatures (`crates/aiweb-core/src/http_client.rs`)

```rust
pub struct PolicyCheckContext<'a> {
    pub url: &'a Url,
    pub scheme: &'a str,
    pub host: &'a str,
    pub port: u16,                        // effective port (explicit or scheme default)
    pub path: &'a str,                    // path only, never includes ?query
    pub query: Option<&'a str>,
    pub redirect_hop: usize,              // 0 initial URL, 1 first redirect target, ...
    pub resolved_ips: &'a [std::net::IpAddr], // empty in pre-connect invocations
}

pub type ExtraPolicyHook =
    Arc<dyn Fn(&PolicyCheckContext<'_>) -> bool + Send + Sync>;

impl HttpFetcher {
    pub fn with_extra_policy_hook<F>(self, hook: F) -> Self
    where F: Fn(&PolicyCheckContext<'_>) -> bool + Send + Sync + 'static;
    pub fn add_policy_hook<F>(&mut self, hook: F)
    where F: Fn(&PolicyCheckContext<'_>) -> bool + Send + Sync + 'static;
}
```

- `true` means "this hook does not object; continue"; `false` refuses with error containing `fetch_policy_hook_blocked` (`fetch_policy_hook_blocked: extra policy hook rejected '<path>' (redirect_hop=<n>)`).
- No enum or variant exists that allows a hook to skip or relax built-in checks. Hooks are stored as `Vec<ExtraPolicyHook>` (`Arc` handles); `Clone for HttpFetcher` clones the `Vec<Arc<...>>`, sharing hook closures across clones alongside the shared cookie jar and connection pool.

### Internal structure and line locations

- `PolicyCheckContext`: `http_client.rs:71`
- `ExtraPolicyHook` type alias: `http_client.rs:95`
- `FetchPolicyChain<'a>` (module-private struct holding `policy: EgressPolicy` and `extra_hooks: &'a [ExtraPolicyHook]` — `self.policy` remains single source of truth): `http_client.rs:105`
  - `check_pre_connect(&self, url: &Url, redirect_hop: usize) -> Result<(), String>`: `http_client.rs:111`
  - `check_egress_host(&self, url: &Url) -> Result<(), String>`: `http_client.rs:140` (preserves `egress_blocked_public_internet_disabled: '<host>'` and `LoopbackOnly` default semantics)
  - `filter_loopback_addrs(&self, addrs, addr_string) -> Result<Vec<SocketAddr>, String>`: `http_client.rs:153` (preserves `policy == AllowAll || addr.ip().is_loopback()` and `no_socket_addresses_for_host: <addr>`)
- Builder methods: `with_extra_policy_hook` at `http_client.rs:374`, `add_policy_hook` at `http_client.rs:383`, `policy_chain()` view at `http_client.rs:390`
- `connect_tcp` calls `policy_chain().filter_loopback_addrs(...)` after `to_socket_addrs()` (`http_client.rs:513`); `dns_resolution_failed (<addr>): ...` token unchanged.
- `fetch_http_once` (`http_client.rs:574`) calls `self.policy_chain().check_pre_connect(url, redirect_hop)?` at `http_client.rs:585`, after `request_target_has_unsafe_chars` check and **strictly before** `pool.take_idle` / `connect_tcp`.
- `PageFetcher::fetch` (`http_client.rs:1103`) keeps the exact scheme `match current.scheme.as_str()` (`"https" => return Err("https_tls_unsupported_pure_std".to_string()),`, `about`, `file`, `http`, `other`) and passes `hops` as `redirect_hop` into `fetch_http_once`. Redirect `max_redirects` / `too_many_redirects` check and `current.resolve(location)` are unchanged.

### Linear execution order per HTTP hop (no if/else bypass branches)

```text
PageFetcher::fetch loop (current URL, hops = redirect_hop, starting at 0)
  │
  ├─ 0. Scheme gate (unchanged linear match):
  │      https -> Err("https_tls_unsupported_pure_std")   [BEFORE any hook, no socket]
  │      about -> Err("about_scheme_is_handled_by_browser_session")
  │      file  -> fetch_file (existing local-file guards)
  │      other -> Err("unsupported_fetch_scheme: ...")
  │      http  -> fall through
  │
  └─ fetch_http_once(current, redirect_hop, deadline):
       1. request_target_has_unsafe_chars(url)?            [CRLF/whitespace refusal]
       2. FetchPolicyChain::check_pre_connect(url, hop) — linear, unconditional:
            Step 1: check_egress_host(url)?                [LoopbackOnly -> egress_blocked...]
            Step 2: for hook in extra_hooks:               [all hooks, registration order]
                        if !hook(&ctx) -> Err("fetch_policy_hook_blocked: ...")
       3. Connection pool checkout: pool.take_idle(origin_key, idle_timeout)
            (reached ONLY after Step 1 & Step 2 pass; TCP socket reused, path authorization never reused)
       4. On pool miss (or stale retry): connect_tcp(url, deadline)
            -> DNS to_socket_addrs()
            -> FetchPolicyChain::filter_loopback_addrs (loopback-only IP filter unless AllowAll)
            -> TcpStream::connect_timeout (socket connect)
       5. On response redirect (301/302/303/307/308): max_redirects check -> resolve Location
            -> loop back to top with hops + 1 -> full chain runs again before next hop connect/checkout
```

Consequences:
- Extra hooks cannot bypass `https_tls_unsupported_pure_std`, `egress_blocked...`, `too_many_redirects`, request-target safety, or DNS post-resolution loopback filtering.
- Extra hooks run for **every** hop (initial + every redirect target) before that hop's pool checkout and before any bytes are written.
- A hook-refused path never touches a pooled keep-alive socket (idle pool count stays unchanged), never writes bytes to the wire, and returns `fetch_policy_hook_blocked` without confusing it with `egress_blocked`.

## 3. Quality Gates & Package Tests

| Check | Command / Method | Result |
|---|---|---|
| P19 new integration tests | `cargo test -p aiweb-core --test p19_fetch_policy_tests --offline` | **10 passed, 0 failed**, rc=0 |
| `aiweb-core` full all-targets | `cargo test -p aiweb-core --all-targets --offline` | rc=0, **627 passed, 0 failed** across 40 test targets (baseline 617 + new 10) |
| `aiweb-console` full all-targets | `cargo test -p aiweb-console --all-targets --offline` | rc=0, **415 passed, 0 failed** across 32 test targets |
| Workspace clippy | `cargo clippy --workspace --all-targets --offline -- -D warnings` | rc=0 (no `assert_eq!(x, true)`) |
| Format | `cargo fmt --all -- --check` | rc=0 |
| 27 static validators | all `tests/scripts/validate_*.py` run via `sys.executable` | **27/27 rc=0**, 0 failed |
| Gate preflight (read-only) | `preflight_mutations(Path(worktree), m.MUTATIONS)` (98 entries) | **0 errors** (all 98 `fixed` snippets count==1 LF-normalized) |
| `http_client.rs` 6 `fixed` counts | LF-normalized `.count(fixed)` | all 6 **count == 1** |

Official 6 `http_client.rs` `fixed` snippets preserved verbatim (including 16-space indentation of the `"https"` match arm):
1. `                "https" => return Err("https_tls_unsupported_pure_std".to_string()),` (MUTATIONS index 61, 0-based)
2. `            if len > self.max_body_bytes {` (index 62)
3. `        if request_target_has_unsafe_chars(url) {` (index 82)
4. `            if text.chars().any(|c| c.is_control() && c != '\t') {` (index 83)
5. `        if decoded.starts_with("//")` (index 84)
6. `        if !url.host.is_empty() && !url.host.eq_ignore_ascii_case("localhost") {` (index 85)

## 4. Official Gate Mutations (`http_client.rs` 6/6) — Real Execution

Custom minimal driver in our worktree: `green baseline -> write mutant bytes -> red -> restore exact original bytes -> green restored`, `cargo test -p aiweb-core --test <target> --offline -- --exact <test>` with `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p19-fetch-policy`. Classification via `run_red_green_gate.py`'s pure `classify(rc, out)` plus explicit `" 1 passed; "` check on green runs. Original SHA-256 `74100e0f...53dfcd4` matched after every restore.

| # | MUTATIONS idx | Test (`--exact`) | Target (`--test`) | fixed count | Green base rc / class | Red rc / class (`1 failed`) | Green restored rc / class | SHA-256 restored | Passed |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 61 | `red_p13_https_refused_without_plaintext_downgrade` | `url_http_regressions` | 1 | 0 / `ok` | **101 / `test_failed`** | 0 / `ok` | yes | YES |
| 2 | 62 | `red_p13_http_body_cap_cookie_jar_and_file_loader` | `url_http_regressions` | 1 | 0 / `ok` | **101 / `test_failed`** | 0 / `ok` | yes | YES |
| 3 | 82 | `http_request_target_crlf_injection_rejected_before_socket` | `p14_adversarial_core_regressions` | 1 | 0 / `ok` | **101 / `test_failed`** | 0 / `ok` | yes | YES |
| 4 | 83 | `http_response_bare_cr_in_header_rejected_not_stored_in_cookies` | `p14_adversarial_core_regressions` | 1 | 0 / `ok` | **101 / `test_failed`** | 0 / `ok` | yes | YES |
| 5 | 84 | `file_percent_encoded_double_slash_unc_and_backslash_rejected` | `p14_adversarial_core_regressions` | 1 | 0 / `ok` | **101 / `test_failed`** | 0 / `ok` | yes | YES |
| 6 | 85 | `file_fetcher_direct_url_host_cannot_impersonate_remote_authority` | `p14_adversarial_core_regressions` | 1 | 0 / `ok` | **101 / `test_failed`** | 0 / `ok` | yes | YES |

Red panic locations (assertion failures, not compile errors):
1. `url_http_regressions.rs:243:5` — `unexpected error: line_read_error...` (`assert!(err.contains("https_tls_unsupported"))` failed; `test result: FAILED. 0 passed; 1 failed`).
2. `url_http_regressions.rs:378:10` — `called Result::unwrap_err() on an Ok value: FetchResponse { ... "/big-cl" ... }` (`test result: FAILED. 0 passed; 1 failed`).
3. `p14_adversarial_core_regressions.rs:66:63` — CRLF-injected query not rejected (`test result: FAILED. 0 passed; 1 failed`).
4. `p14_adversarial_core_regressions.rs:123:21` — bare CR header accepted (`test result: FAILED. 0 passed; 1 failed`).
5. `p14_adversarial_core_regressions.rs:144:9` — `%2F%2F` UNC path not rejected (`test result: FAILED. 0 passed; 1 failed`).
6. `p14_adversarial_core_regressions.rs:163:5` — file remote host not rejected (`test result: FAILED. 0 passed; 1 failed`).

Note on environment/transient behavior: on Windows, rapid recompile-and-run after replacing a freshly executed test binary occasionally produced a transient infra-classified run without test execution (the same phenomenon `run_red_green_gate.py` handles via `run_test_classified(attempts=4)`). Using the same bounded retry (4 attempts, 1.5s backoff) for `infra_error` only — never retrying away a `test_failed` — produced clean 1-attempt red `test_failed` for all 6 mutants (and #1 green baseline passed on attempt 2). All 6 final red runs occurred on mutant attempt 1 and returned `rc=101` `test_failed`.

## 5. Three Local Mutations — Falsification Proof

Each mutation backed up original bytes + SHA-256 (`74100e0f...53dfcd4`), mutated `http_client.rs`, ran targeted test via `cargo test -p aiweb-core --test p19_fetch_policy_tests --offline -- <name> --exact`, verified red `rc=101` classified `test_failed` with **zero compile errors** (`error[E` absent and `test result: FAILED` present), restored exact original bytes, verified SHA-256 match, and re-ran green `rc=0`.

| ID | Mutation applied | Targeted test (`--exact`) | Baseline green | Red mutant rc / class | Compile error? | Red panic / summary | Restored SHA-256 == orig | Restored green |
|---|---|---|---|---|---|---|---|---|
| L1 | Hook allow short-circuit: in `FetchPolicyChain::check_pre_connect`, if all extra hooks return true, `return Ok(())` **before** `self.check_egress_host(url)?` (skips built-in egress policy) | `allow_all_hook_cannot_bypass_https_or_public_egress` | 0 / `ok` | **101 / `test_failed`** | No | `p19_fetch_policy_tests.rs:338:9` (`assert!(err.contains("egress_blocked"))` failed: mutant returned `no_socket_addresses_for_host`/other error instead of `egress_blocked`; `test result: FAILED. 0 passed; 1 failed`) | Yes | 0 / `ok` |
| L2 | Only first hop runs extra hooks: `if redirect_hop == 0 { check_pre_connect(...) } else { check_egress_host(url)? }` in `fetch_http_once` | `hook_blocks_redirect_target_and_stops_following_chain` | 0 / `ok` | **101 / `test_failed`** | No | `p19_fetch_policy_tests.rs:271:52` (`fetch(...).unwrap_err()` got `Ok`, redirect target `/private` was fetched; `test result: FAILED. 0 passed; 1 failed`) | Yes | 0 / `ok` |
| L3 | Pool hit skips path hook: removed pre-checkout `check_pre_connect` and ran it only `if !reused` after `pool.take_idle` | `keep_alive_pool_reuse_still_enforces_path_hook_without_touching_pool` | 0 / `ok` | **101 / `test_failed`** | No | `p19_fetch_policy_tests.rs:424:54` (`fetch("/private").unwrap_err()` got `Ok` on pooled connection; `test result: FAILED. 0 passed; 1 failed`) | Yes | 0 / `ok` |

## 6. New Integration Tests (10 tests, all passing)

1. `hook_blocks_private_first_hop_before_any_request`
2. `hook_blocks_redirect_target_and_stops_following_chain`
3. `multiple_hooks_compose_by_tightening_not_override`
4. `allow_all_hook_cannot_bypass_https_or_public_egress`
5. `hook_context_fields_redirect_hop_and_exact_path_match`
6. `keep_alive_pool_reuse_still_enforces_path_hook_without_touching_pool`
7. `default_fetcher_without_hooks_matches_baseline_behavior`
8. `cloned_fetcher_inherits_hooks_and_shares_pool`
9. `hook_applies_even_with_allow_all_egress_policy_for_loopback_hostnames`
10. `redirect_loop_is_still_capped_before_excess_hook_hops`

Scope/honesty notes: hooks are extra restrictions only, not a full SSRF/DNS-rebinding sandbox; `resolved_ips` is documented as empty in pre-connect hook invocations. `BrowserSession` builder methods were left untouched because `HttpFetcher` methods satisfy the WP specification (`browser.rs` ownership belongs to other WPs).
