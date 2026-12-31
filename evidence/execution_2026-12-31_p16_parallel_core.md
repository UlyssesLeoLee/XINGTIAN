# P16-01 Execution Evidence: Kernel Send-ification, Per-Session Parallel HeadlessPool, Decomposition & Operation Plugin Registry

- Work package: `P16-01`
- Branch: `wp-p16-parallel-core`
- Base commit: `c0c4ec6cde210790469754e82ef57f0f654f27dc` (`dev`)
- Worktree: `F:/XINGTIAN_wt/p16-parallel` (isolated; main worktree untouched)
- Cargo target dir: `F:/XINGTIAN_wt/targets/p16-parallel` (outside repository)
- Toolchain: `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1`
- Dependency boundary: pure Rust `std` only. `Cargo.toml`, `Cargo.lock` (5 packages, 0 `source =`), `LICENSE` byte-identical (`git diff --exit-code Cargo.toml Cargo.lock LICENSE` rc=0). No runtime dynamic library loading (`.dll`/`.so`) anywhere.

---

## 1. Task A — Thread-safe kernel (`HttpFetcher`, `PageFetcher`, `BrowserSession`)

### Changes in `crates/aiweb-core/src/http_client.rs`
- Replaced `use std::cell::RefCell;` with `use std::sync::Mutex;`.
- `HttpFetcher.cookies` changed from `RefCell<BTreeMap<String, BTreeMap<String, String>>>` to `Mutex<BTreeMap<String, BTreeMap<String, String>>>` (initialized with `Mutex::new(BTreeMap::new())`).
- `store_cookies` and `cookie_header` acquire locks via `.lock().unwrap_or_else(|e| e.into_inner())` (poison recovery so a contained panic never permanently wedges the cookie jar). Lock scope stays tight: `store_cookies` holds the guard only for the jar insert loop and performs no IO inside it; `cookie_header` builds and returns the joined `Cookie` string inside a scoped guard before dropping it. Cookie header construction still happens before writing to the TCP stream (no lock held across socket IO).
- `pub trait PageFetcher: Send` supertrait added; blanket impl changed to `impl<F: Fn(&Url) -> Result<FetchResponse, String> + Send> PageFetcher for F`.
- Because `BrowserSession` holds `Box<dyn PageFetcher>` (now `Box<dyn PageFetcher + Send>` via the supertrait) and all remaining fields are `Send`, `BrowserSession` automatically implements `Send` **without touching `browser.rs`** (`browser.rs` byte-untouched).

### Preserved security invariants (verified by existing unmodified P13/P14 tests + gate preflight)
- `EgressPolicy::default()` remains `LoopbackOnly` (public internet egress closed before DNS/connect, checked on every redirect hop).
- HTTPS/TLS refused before socket connect (`https_tls_unsupported_pure_std`), never downgraded.
- `file://` authority/UNC/percent-encoding guards and CRLF/bare-CR header guards untouched.
- `Connection: close` upstream HTTP/1.1 behavior unchanged (upstream keep-alive pool is P16-02 scope, intentionally untouched here).
- All 6 gate `fixed` snippets in `http_client.rs` occur `count == 1`; `preflight_mutations` prints `PREFLIGHT_ERRORS 0`.

### Send verification
- Compile-time helpers in `crates/aiweb-core/tests/p16_plugin_tests.rs` and `apps/aiweb-console/tests/p16_parallel_pool_tests.rs`:
  - `assert_send_sync::<HttpFetcher>()`
  - `assert_send::<BrowserSession>()`
  - `assert_send_sync::<HeadlessPool>()` and `assert_send_sync::<PluginRegistry<...>>()`
- Runtime thread handoff test moves a `BrowserSession` to a spawned thread, navigates over loopback HTTP, moves it back to the original thread and navigates again.
- Minimal test-only compatibility conversion in `crates/aiweb-core/tests/browser_kernel_regressions.rs` (allowed file #4): 3 closure capture sites using `Rc<Cell<usize>>` / `Rc<RefCell<Vec<String>>>` converted to `Arc<AtomicUsize>` / `Arc<Mutex<Vec<String>>>` preserving every test function name, test logic and assertion. No other lines/logic altered (aside from rustfmt of touched lines).
- Repo-wide check confirmed no non-`Send` `PageFetcher` implementors exist outside that test file (`aiweb-ego`, `aiweb-headed`, `aiwebctl` all compiled and passed unmodified).

---

## 2. Task B — Static core plugin registry (`crates/aiweb-core/src/plugin.rs`)

- Added `pub mod plugin;` to `crates/aiweb-core/src/lib.rs` (the ONLY edit to that file).
- Pure-`std` compile-time/static plugin registry for statically linked `Arc<T>` adapters and metadata descriptors. Dynamic `.dll`/`.so` ABI loading is explicitly out of scope and not used (Rust has no stable dynamic ABI; unsafe runtime loading adds risk without capability).
- Public items:
  - `PluginKind` enum: `Fetcher`, `Parser`, `StyleEngine`, `LayoutEngine`, `PaintBackend`, `SelectorEngine`, `SessionOperation`, `ProtocolAdapter`, with `as_str()` and `Display`.
  - `PluginDescriptor { id, version, kind, capabilities, summary, enabled_by_default, limitations }` with ergonomic `new` / `with_*` builders and `has_capability`.
  - `PluginError` (`DuplicatePluginId`, `InvalidPluginId`, `InvalidVersion`) implementing `Display` and `std::error::Error`.
  - `PluginRegistry<T: Send + Sync>` backed by insertion-ordered `Vec<(PluginDescriptor, Arc<T>)>` plus `HashMap<String, usize>` index for O(1) lookup:
    - `register` validates `id` (`1..=128` ASCII alphanumeric/`_`/`-`/`.` starting with alphanumeric) and `version` (`MAJOR.MINOR.PATCH` numeric) and duplicate id **before** mutating `entries` or `index` — atomic rejection.
    - `get`, `descriptor`, `list` (deterministic insertion order), `find_by_capability` (insertion order), `find_by_kind`, `len`, `is_empty`.
  - `builtin_core_descriptors()` and `builtin_core_plugins() -> PluginRegistry<()>` describing 8 native components in fixed order:
    `aiweb.url`, `aiweb.http_loopback`, `aiweb.html_subset`, `aiweb.css_subset`, `aiweb.block_inline_layout`, `aiweb.software_bgra_raster`, `aiweb.handoff_epoch_fencing`, `aiweb.css_selector_matcher`.
    Each carries explicit `limitations` (no HTTPS/TLS, loopback-only egress by default, `Connection: close` only, no compression/HTTP2, not full HTML5/CSS3 spec engine, no grid/flexbox spec layout, no pseudo-selectors, not Chromium pixel parity). Never uses `headless_browser_implemented` / `browser_compatible` / `achieved` as status values.
- Unit tests in `plugin.rs` (`5` tests) and integration tests in `crates/aiweb-core/tests/p16_plugin_tests.rs` (`5` tests) cover duplicate atomicity, invalid id/version atomicity, deterministic order, capability/kind queries, cross-thread sharing of `Arc` registry and handles, builtin descriptor honesty.

---

## 3. Task C — Decomposed, per-session parallel `HeadlessPool` + operation plugin registry

### Module decomposition (pure-`std` Cargo 2018 module layout)
`apps/aiweb-console/src/headless_pool.rs` is now a 51-line facade declaring child modules and re-exporting every previously public item:

| File | Responsibility |
|---|---|
| `headless_pool.rs` (51 lines) | Module root, public `pub use` re-exports (`HeadlessPool`, `PoolError`, `capabilities_document`, `CANONICAL_OPS`, `selector_query`, all 8 public constants), plus new `pool_operation_plugins`, `PoolOpDescriptor`, `PoolOperationPlugin`; `#[cfg(test)] mod tests;` |
| `headless_pool/error.rs` | `PoolError` and exact `default_http_status` mapping (unchanged codes/statuses) |
| `headless_pool/caps.rs` | `MAX_SESSIONS=64`, `MAX_TABS_PER_SESSION=16`, `MAX_BATCH_STEPS=32`, `MAX_EVENTS_PER_SESSION=500`, viewport constants, `COMMAND_TIMEOUT_SECS=30`, `CANONICAL_OPS` (28 literals in exact order), `capabilities_document()` (all original fields + `command_timeout_secs` preserved; additive top-level `concurrency_model: "per_session_parallel"` and `plugin_model`) |
| `headless_pool/pool.rs` | `HeadlessPool` (`Arc<PoolInner>`), `PoolInner`, `Directory`, `execute` + `catch_unwind`, registry resolution, session resolution / auto-default, `create_session_slot`, `with_session` |
| `headless_pool/registry.rs` | `PoolOperationPlugin` trait, `PoolOpDescriptor`, `BuiltinPoolOp` handler-fn plugin struct, static `BUILTIN_PLUGIN_SPECS` table in exact `CANONICAL_OPS` order, `default_operation_plugins()`, `pool_operation_plugins()` |
| `headless_pool/session.rs` | `TabEntry`, `EventRecord`, `SessionEntry`, `SessionSlot` (`Mutex<SessionEntry>` with poison-tolerant `lock()`), `resolve_tab_index`, summary/event helpers, `session_not_found`/`tab_not_found` |
| `headless_pool/ops_session.rs` | `session_create/list/info/close`, `tab_list/new/select/close`, `handoff` |
| `headless_pool/ops_nav.rs` | `navigate`, `back`/`forward`/`reload` (`op_history`), `wait` (fixed tab reporting) |
| `headless_pool/ops_observe.rs` | `snapshot`, `screenshot`, `find_elements`, `element_info`, `links`, `find`, `extract`, `events` |
| `headless_pool/ops_element.rs` | `click`, `scroll`, `zoom`, `viewport` |
| `headless_pool/ops_batch.rs` | `batch` validation, step inheritance, `stop_on_error` default true, per-step `self.execute` routing |
| `headless_pool/selector.rs` | CSS-subset selector tokenizer/parser/matcher (`selector_query` public via re-export) + preorder walker |
| `headless_pool/util.rs` | JSON arg parsers, viewport parsing, element_ref parsing, rect/href helpers, session construction, PNG downsample |
| `headless_pool/tests.rs` | Wired via `#[cfg(test)] mod tests;` so unit test path remains `headless_pool::tests::...` (`cargo test -p aiweb-console --lib headless_pool` finds them). Retains original 3 unit tests + new mutex-poison recovery test |

No external `#[path]` include of `headless_pool.rs` exists (`grep` verified). All external consumers (`headless_api.rs`, `mcp_tools.rs`, `webdriver_compat.rs`, `aiweb-browserd.rs`, `aiweb-mcp.rs`, P15 tests) compile and pass **unmodified**.

### Concurrency model (eliminating global serialization)
- **Before**: one global worker thread (`mpsc::channel<PoolCommand>` + `worker_loop` over `PoolState`), a fresh mpsc reply channel pair per `execute`, and `recv_timeout` up to `COMMAND_TIMEOUT_SECS`. Any `wait(1200ms)` or `/slow` fetch serialized every session in the process.
- **After**: `#[derive(Clone)] pub struct HeadlessPool { inner: Arc<PoolInner> }` with:
  - `Mutex<Directory>` holding `HashMap<String, Arc<SessionSlot>>` and monotonic `next_session_num`, `next_session_order`.
  - Lock-free `AtomicU64` `next_tab_id` on `PoolInner` starting at 1 (globally unique, monotonically increasing, never reused within pool; never touches directory mutex).
  - Per-session `SessionSlot { entry: Mutex<SessionEntry> }` and prebuilt operation plugin registry (`Vec<Arc<dyn PoolOperationPlugin>>` + `HashMap<&'static str, usize>`).
  - `HeadlessPool::execute` runs directly on the calling thread (e.g. each HTTP connection thread in `aiweb-browserd`), with no worker hop and no per-call mpsc allocation.

### Strict lock discipline (documented in `pool.rs` and verified by tests)
1. **Directory lock brief & leaf-only w.r.t. session locks**: acquired ONLY for map get/insert/remove and `next_session_num`/`next_session_order` counters, immediately cloned/released before touching any session mutex, network IO, sleep, layout or paint. `alloc_tab_id` uses an atomic counter so no directory lock is ever taken inside a session lock.
2. **At most one session lock held at a time**: single-session ops run inside `with_session` (locks exactly one `SessionSlot` mutex).
   - `session_list` clones `Arc<SessionSlot>` handles under brief directory lock, drops it, then locks one session at a time to build summaries sorted by `created_order` ascending.
   - `op_wait` locks the target session ONLY for the per-iteration condition evaluation and URL/title read, drops the guard, checks directory membership briefly (returns `session_not_found` 404 if session was closed mid-wait, matching prior semantics), then sleeps **without holding any lock**. Consequently `wait(1200)` blocks neither other sessions nor `session_list`, and even same-session observation never blocks for 1.2s.
   - `batch` never holds an outer session lock. Every step routes through `self.execute(&step_op, &merged_args)` -> registry plugin `execute` -> handler, acquiring and releasing its own target session lock per step. `extract` matches `mode` before taking a session lock so its `"links"` branch can call `op_links` without re-locking the non-reentrant session mutex.
3. **Race-safe `session_create`**:
   - Custom `session_id` validation preserved (`trim`, `<=128` chars, no control chars -> `invalid_argument` 400). Duplicate returns `session_already_exists` HTTP `409` (exact `.with_http_status(409)`).
   - `initial_url` network fetch runs outside the directory lock; failed navigation inserts nothing and leaves counters/sessions untouched.
   - Capacity (`MAX_SESSIONS = 64`, `capacity_exceeded` HTTP `429`) and duplicate id are re-checked atomically under one directory lock immediately before insertion, with autogenerated `s<N>` selected under that same lock while skipping taken ids. Concurrent 100+ create storm never exceeds 64 live sessions and never mints duplicate ids.
4. **Atomic `tab_new` / `MAX_TABS_PER_SESSION`**: capacity check, browser construction, atomic global `tab_id` allocation and tab vector insertion happen under the single target session lock. Concurrent `tab_new` storm never produces >16 tabs and all `tab_id` values are globally unique.
5. **`session_close`**: removes `Arc<SessionSlot>` from the map under directory lock only; in-flight holders of `Arc<SessionSlot>` finish safely; subsequent lookups return `session_not_found` HTTP `404` (unless omitted-`session_id` auto-default behavior applies). Response counts (`removed_tabs`) read under brief slot lock.
6. **Events and handoff**: per-session `next_event_seq` monotonic with bounded `VecDeque` (500) preserved. Handoff epoch fencing and `control_owner_conflict` HTTP `409` on AI writes (`navigate`/`back`/`forward`/`reload`/`click`) while `owner_is_user()`, with read-only observation allowed, preserved.
7. **Panic containment and poison resilience**:
   - Every top-level `execute` wraps dispatch in `std::panic::catch_unwind(std::panic::AssertUnwindSafe(...))`; a panic returns `PoolError` code `internal_engine_panic` HTTP `500` with unchanged message shape (`operation '<op>' panicked internally and was contained`).
   - Every pool mutex lock (directory, `SessionSlot::entry`) uses `.lock().unwrap_or_else(|e| e.into_inner())`. Unit test `headless_pool::tests::poisoned_session_and_directory_mutexes_recover` deliberately poisons a session mutex and the directory mutex inside `catch_unwind` and proves subsequent `session_info` and `session_list` succeed.

### `op_wait` bug fix
- `op_wait` previously evaluated `satisfied_now` on the requested `tab_id` tab (falling back to active tab when `tab_id` absent/not found) but returned `url`/`title` from `active_tab`.
- Fixed: `select_wait_tab` picks the tab once per poll iteration and both condition evaluation and returned `url`/`title` use that same tab. Missing/nonexistent `tab_id` fallback, `time_ms` clamp (`.min(10_000)`, default 500), pure time-wait `satisfied` semantics and `satisfied`/`waited_ms`/`url`/`title` output keys are unchanged. Verified by `wait_on_explicit_non_active_tab_reports_that_tabs_url_and_title`.

### Operation plugin registry (`headless_pool/registry.rs`)
- Trait: `pub trait PoolOperationPlugin: Send + Sync { fn descriptor(&self) -> PoolOpDescriptor; fn execute(&self, pool: &HeadlessPool, args: &JsonValue) -> Result<JsonValue, PoolError>; }`.
- `PoolOpDescriptor { name: &'static str, category: &'static str, read_only: bool, summary: &'static str }` (`category` in `session`/`tab`/`navigation`/`observation`/`element`/`interaction`/`lifecycle`).
- All 28 `CANONICAL_OPS` registered as `Arc<dyn PoolOperationPlugin>` trait objects in exact `CANONICAL_OPS` order; `HeadlessPool::execute` resolves `op` by name via prebuilt index and calls trait-object `.execute`. Unknown op returns exact `PoolError::new("unsupported_operation", format!("unknown pool operation '{op}'")).with_http_status(501)` (and non-object `args` still fails first with `invalid_argument` 400, as in prior `dispatch`).
- Inspection APIs: `pub fn pool_operation_plugins() -> Vec<PoolOpDescriptor>` and `HeadlessPool::operation_plugins(&self) -> Vec<PoolOpDescriptor>` (also re-exported at `aiweb_console::headless_pool::{...}`).
- `read_only` accuracy: `true` for `capabilities`, `session_list`, `session_info`, `tab_list`, `snapshot`, `find_elements`, `element_info`, `links`, `find`, `extract`, `events` (plus `wait` which never mutates session state). `snapshot` refreshes internal generation-bound ref bookkeeping only and never changes page/navigation/scroll/ownership state. `screenshot` appends a session event and may refresh refs (`highlight_refs`), so it is marked `read_only = false`.

### Cookie isolation model (actual code behavior, no over-claim)
- `make_browser_session` constructs each `TabEntry`'s `BrowserSession` with its **own** `HttpFetcher::default()`. Cookies therefore live in a **per-tab** `HttpFetcher` jar (host-keyed minimal name=value map, no domain/path/secure attribute isolation), **not** a shared browser-profile cookie jar shared across tabs or sessions. Each new tab starts with an empty cookie jar.
- `parallel_four_sessions_and_per_tab_cookie_isolation` verifies 4 sessions each send only their own cookie to `/cookie/echo`, and that a new tab in session 0 does NOT inherit session 0 tab 0's cookie.

### Local concurrency benchmark (`cargo run -p aiweb-console --example p16_bench --offline -j 4` on P16-01 pool)
Measured JSON on this machine (other jobs running; informational, loopback only):
```json
{"loopback_only":true,"seq_32_nav_extract_ms":160.7,"par_32_nav_extract_wall_ms":51.5,"parallel_speedup_vs_seq":3.1,"fast_nav_while_slow_600ms_fetch_ms":4.6,"slow_still_running_when_fast_nav_done":true,"session_info_during_1200ms_wait_ms":0.1,"snapshot_during_1200ms_wait_ms":1.3,"wait_still_running_when_fast_ops_done":true,"thousand_session_info_us":8655,"http_close_100_ms":54,"http_close_errors":0,"http_keepalive_100_ms":28.3,"http_keepalive_tcp_connections_used":50,"http_keepalive_failures":50}
```
`http_keepalive_*` reflects pre-existing `Connection: close` HTTP server behavior (owned by sibling work package P16-02, untouched by P16-01).

---

## 4. Verification commands and results

All cargo commands run from `F:/XINGTIAN_wt/p16-parallel` with `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-parallel`:

| Command | rc | Result |
|---|---|---|
| `cargo fmt --all` then `cargo fmt --all -- --check` | 0 | clean (note: `cargo fmt --all` applied pure formatting-only wrapping to pre-existing `apps/aiweb-console/examples/p16_bench.rs`, zero semantic changes) |
| `cargo clippy --workspace --all-targets --offline -j 4 -- -D warnings` | 0 | 0 warnings, 0 errors. Code also avoids `assert_eq!(expr, true/false)` for stricter Rust 1.101 `bool_assert_comparison` |
| `cargo test -p aiweb-core --all-targets --offline -j 4` | 0 | 574 passed, 0 failed, 2 ignored (pre-existing) across 37 suites (includes 5 `plugin` unit tests + 5 new `p16_plugin_tests`) |
| `cargo test -p aiweb-console --all-targets --offline -j 4` | 0 | 988 passed, 0 failed, 0 ignored across 26 suites (all P15 tests unmodified + 11 new `p16_parallel_pool_tests` + 4 pool lib unit tests) |
| `cargo test --workspace --all-targets --offline -j 4` | 0 | 2202 passed, 0 failed, 2 ignored across 78 suites (final tree after cleanup) |
| `python -c "... preflight_mutations ..."` | 0 | `PREFLIGHT_ERRORS 0` |
| `git diff --exit-code Cargo.toml Cargo.lock LICENSE` | 0 | byte-identical manifests/lockfile/license |

New test inventory:
- `crates/aiweb-core/tests/p16_plugin_tests.rs` (5 tests): Send/Sync compile bounds, BrowserSession cross-thread move+navigate, `Box<dyn PageFetcher>` Send closure cross-thread use, concurrent shared `HttpFetcher` cookie jar use, core registry duplicate/capability behavior.
- `apps/aiweb-console/tests/p16_parallel_pool_tests.rs` (11 tests): Send bounds + BrowserSession thread move; `/slow` fetch isolation via mpsc server-arrival signal (B nav+snapshot+info `< 400ms` while A still sleeping 600ms); `wait(1200)` isolation for B `session_info`/`session_list`/`snapshot`; 4-session parallel throughput + per-tab cookie isolation; 8-thread duplicate `session_create` (exactly 1 Ok, 7 409) + 128-attempt capacity storm (exactly 64 live, rest 429) + invalid session_id rejection; concurrent `tab_new` (<=16, unique global tab ids across sessions) + concurrent `tab_select` event sequence contiguity; `session_close` racing readers; handoff epoch fencing under concurrency + atomic nested-batch rejection; plugin registry coverage/flags/unknown-op 501 contract; `wait` non-active `tab_id` reporting; cross-session concurrent `batch` non-deadlock.
- Unit tests added: `plugin::tests` (5 in `plugin.rs`) and `headless_pool::tests::poisoned_session_and_directory_mutexes_recover` (`headless_pool/tests.rs`).

---

## 5. Local targeted mutation falsification (red -> green)

Executed locally with a small script (outside the repository, deleted afterwards) that:
1. Recorded pre-mutation SHA-256 and original bytes of the target file.
2. Applied a single targeted guard mutation, ran the exact cargo test command, recorded `red_rc` and failure excerpt.
3. Restored original bytes in a `finally` block and asserted post-restore SHA-256 == pre-mutation SHA-256 (`restored_sha256_match = true` for all 5).
4. Re-ran the exact command on the restored tree and recorded `green_rc`.
The official gate script (`run_red_green_gate.py` main) was **NOT** run; only read-only `preflight_mutations` was called.

All 5 mutations produced `red_rc = 101` due to runtime test assertion/panic failures (`test result: FAILED` / `panicked at`), **not** compile errors, and `green_rc = 0` after restoration.

### Mutation 1 — `MAX_SESSIONS` capacity guard disabled
- File: `apps/aiweb-console/src/headless_pool/pool.rs`
- Pre-mutation SHA-256: `7dd415397aad4022e3ceef4be7fa4c34b1c09ba33e2e731388e77a7264a2f1e7`
- Mutation: `if dir.sessions.len() >= MAX_SESSIONS {` -> `if false && dir.sessions.len() >= MAX_SESSIONS {` (both occurrences)
- Command: `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-parallel cargo test -p aiweb-console --test p16_parallel_pool_tests concurrent_session_create_duplicate_and_capacity_storms --offline -j 4`
- Red result: `rc=101`, runtime assertion failure (`assertion left == right failed: left: 128, right: 64` on `total_ok == MAX_SESSIONS` at `p16_parallel_pool_tests.rs:477`), `restored_sha256_match=true`, Green `rc=0`.

### Mutation 2 — Session mutex poison recovery disabled
- File: `apps/aiweb-console/src/headless_pool/session.rs`
- Pre-mutation SHA-256: `971f9f4b0d7fbcdee101b72eb0624a57a0b610cc1ed9175d5f3326279716dc57`
- Mutation: `self.entry.lock().unwrap_or_else(|e| e.into_inner())` -> `self.entry.lock().unwrap()`
- Command: `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-parallel cargo test -p aiweb-console --lib headless_pool::tests::poisoned_session_and_directory_mutexes_recover --offline -j 4`
- Red result: `rc=101`, runtime `PoisonError` panic caught by `catch_unwind` (turning into `internal_engine_panic` so `.unwrap()` at `tests.rs:110` fails) plus `PoisonError` panic at `session.rs:166`, `restored_sha256_match=true`, Green `rc=0`.

### Mutation 3 — Nested `batch` rejection disabled
- File: `apps/aiweb-console/src/headless_pool/ops_batch.rs`
- Pre-mutation SHA-256: `ecab03fb9246e589f1da818e0a62e4bb4d401a5362c4f804ee8b706ba7cdb703`
- Mutation: `if op_name == "batch" {` -> `if false && op_name == "batch" {`
- Command: `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-parallel cargo test -p aiweb-console --test p16_parallel_pool_tests handoff_epoch_fencing_under_concurrency_and_batch_non_nesting --offline -j 4`
- Red result: `rc=101`, runtime panic on `.unwrap_err()` at `p16_parallel_pool_tests.rs:738` because nested batch was no longer rejected with an immediate `Err` (earlier steps would run), `restored_sha256_match=true`, Green `rc=0`.

### Mutation 4 — `op_wait` tab selection forced back to active tab
- File: `apps/aiweb-console/src/headless_pool/ops_nav.rs`
- Pre-mutation SHA-256: `53df8f1cefe9e8aa2bfc0fc16a341fcae1d6f4dd6d7d077d93f3717c14b45bd8`
- Mutation: after `let active = &entry.tabs[entry.active_tab.min(entry.tabs.len() - 1)];` inserted `if args.get("tab_id").is_some() { return active; }` (ignoring requested `tab_id` in `select_wait_tab`)
- Command: `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-parallel cargo test -p aiweb-console --test p16_parallel_pool_tests wait_on_explicit_non_active_tab_reports_that_tabs_url_and_title --offline -j 4`
- Red result: `rc=101`, runtime `assertion left == right failed` at `p16_parallel_pool_tests.rs:860`: `left: "http://127.0.0.1:60690/tab_two"`, `right: "http://127.0.0.1:60690/tab_one"`, `restored_sha256_match=true`, Green `rc=0`.

### Mutation 5 — Core plugin registry duplicate-id check disabled
- File: `crates/aiweb-core/src/plugin.rs`
- Pre-mutation SHA-256: `c9c9485037e625e7c57fb8fe916ebd5b383be0c595d1e48d3d32630a5f208e22`
- Mutation: `if self.index.contains_key(&descriptor.id) {` -> `if false && self.index.contains_key(&descriptor.id) {`
- Command: `CARGO_TARGET_DIR=F:/XINGTIAN_wt/targets/p16-parallel cargo test -p aiweb-core --lib plugin::tests::register_lookup_and_duplicate_atomicity --offline -j 4`
- Red result: `rc=101`, runtime `assertion left == right failed` at `plugin.rs:364`: `left: Ok(())`, `right: Err(DuplicatePluginId("alpha"))`, `restored_sha256_match=true`, Green `rc=0`.

---

## 6. Integration notes for main session

- `PageFetcher` now has a `Send` supertrait and blanket impl `F: Fn(&Url) -> Result<FetchResponse, String> + Send`. Sibling branches introducing custom `PageFetcher` closures capturing `Rc`/`RefCell` must use `Arc`/`Mutex` or `Arc`/`AtomicUsize`.
- `HeadlessPool` public API is unchanged and additive-only:
  - Preserved: `HeadlessPool::{new, default, execute, capabilities}`, `PoolError` and its methods, `capabilities_document()`, `selector_query()`, `CANONICAL_OPS`, all constants (`MAX_SESSIONS`, `MAX_TABS_PER_SESSION`, `MAX_BATCH_STEPS`, `MAX_EVENTS_PER_SESSION`, `DEFAULT_VIEWPORT_WIDTH`, `DEFAULT_VIEWPORT_HEIGHT`, `COMMAND_TIMEOUT_SECS`).
  - Added: `HeadlessPool::operation_plugins()`, free `pool_operation_plugins()`, types `PoolOpDescriptor`, `PoolOperationPlugin`, and two additive top-level `capabilities_document` fields (`concurrency_model`, `plugin_model`). `limits` object keys and values unchanged (`command_timeout_secs` retained).
- No edits made to `browser.rs`, `apps/aiweb-console/src/lib.rs`, `apps/aiweb-console/src/main.rs`, any P15 test file, scripts, catalog/registry JSON, README/ADR/DEC docs, or `MANIFEST.sha256`. `tests/results/verified_execution.json` not created. `.workbuddy/memory/*` and `继续推进开发.miora` untouched and never staged.
