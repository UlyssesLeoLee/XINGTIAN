# `xt-js-runtime` (WP P22-04 — external standalone Boa 0.22 JS runtime)

`xt-js-runtime` is a **standalone, version-locked Boa 0.22.0 JavaScript runtime binary** for `aiweb-core`'s managed JS runtime toolchain. It implements DOM, events, timers/microtasks, URL/Headers, and progressive streaming `fetch` **natively in Rust** on top of `aiweb-core`, with a tiny (~269-line) JS glue layer for stream spec shapes and DOM facades.

## 1. External toolchain positioning (`uv` analogy, workspace isolation)

- This crate has its **own `[workspace]`**, `Cargo.toml`, `Cargo.lock` and `/target/` directory (ignored by `.gitignore`). It is **NOT a member** of the repository root's 5-crate pure-`std` workspace.
- Root `Cargo.toml` / `Cargo.lock` are untouched. Just as `uv` manages and launches CPython externally while Python packages are not part of the host binary, `aiweb-core::js_runtime` stages, discovers, verifies, pools and launches `xt-js-runtime` as an external child process speaking framed JSON RPC over stdin/stdout.
- `xt-js-boa` is `publish = false` and omits the `license` manifest field so it neither inherits nor alters root workspace license policy.

### License & SBOM isolation

- `boa_engine` / `boa_parser` / `boa_gc` are pinned to `=0.22.0` (`default-features = false`). Boa 0.22 is licensed **`Unlicense OR MIT`** and pulls a tree of third-party transitive crates recorded only in `runtimes/js-boa/Cargo.lock`.
- This sub-workspace is **excluded from the delivery pure-`std` 5-crate claim and from delivery `SBOM.json` / `LICENSE`** for the 5-crate workspace. Its own dependency licenses belong to this external toolchain distribution.

## 2. Build, test and formatting commands

Run **inside `runtimes/js-boa/`** (never `cargo fmt --all` at the repository root):

```bash
export CARGO_TARGET_DIR=F:/XINGTIAN_wt/p22-04-boa/runtimes/js-boa/target
export TEMP=F:/XINGTIAN_wt/tmp_p22 TMP=F:/XINGTIAN_wt/tmp_p22
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="$(rustc --print sysroot)/lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe"

cargo build --release --offline --locked
cargo test --release --offline
cargo clippy --release --offline --all-targets -- -D warnings
cargo fmt --all -- --check
```

Integration tests in `tests/` (all use `env!("CARGO_BIN_EXE_xt-js-runtime")` and `aiweb-core` only — never linking Boa into the test binary):

| File | Coverage |
| --- | --- |
| `tests/runtime_info.rs` | `--runtime-info` single-line JSON: `name="xt-js-runtime"`, `engine="boa"`, `engine_version="0.22.0"`, `protocol_version=1`, non-empty capabilities |
| `tests/self_test.rs` | `--self-test <temp>` exits 0, `passed == true`, every named check flag `true`; deletes temp output |
| `tests/worker_rpc.rs` | `JsWorkerHandle::spawn` (hello handshake), `ping`, `init_page`, 40 varied `eval` calls (unicode round-trip via `value_string`/`value_json`, numbers, objects, two 512 KiB string returns), `eval` error returns `result.ok == false` with worker still healthy on next `ping`, `pump`, `snapshot`, clean `shutdown` |
| `tests/stage_roundtrip.rs` | `stage_local_runtime` `Installed` then `AlreadyPresent` into a temp managed root, `verify_managed_installation` receipt SHA-256/size check, `resolve_runtime_executable` discovery, `JsWorkerHandle` spawn (`runtime_root: Some(root)`, `executable: None`) + `ping` + `shutdown`, `remove_dir_all` cleanup |
| `tests/next_fixture.rs` | Opt-in via `XT_NEXT_FIXTURE_URL` (skips cleanly and passes when unset) full Next scenario through `JsWorkerHandle` |

The fixture test was verified with `XT_NEXT_FIXTURE_URL` unset, `http://127.0.0.1:3223/` and `http://127.0.0.1:3224/`.

## 3. CLI and framed JSON RPC contract

- `--runtime-info`: prints one JSON line (`xt-js-runtime`, `boa`, `0.22.0`, `protocol_version: 1`, capabilities `["dom-rust","events-rust","timers-rust","fetch-stream-rust","spa-rsc"]`).
- `--self-test <out_json_path>`: runs 28 self-contained checks against an in-process loopback HTTP server (comments, outerHTML/innerHTML, Fragment, attribute order, native value descriptor, events, timers/microtasks, UTF-8, history, 307 redirect RSC header, multi-chunk streaming, rejection tracker). Writes `{passed, checks, bootstrap_js_*, streams_js_*, js_glue_* , ...}` and exits `0`/`1` cleanly (clears all GC-handle thread-locals before dropping `Context`).
- `--serve`: reads 4-byte big-endian length-prefixed UTF-8 JSON frames from stdin and writes only framed responses to stdout (zero non-frame stdout pollution). Request envelope `{"id": N, "method": M, "params": P}` → response `{"id": N, "ok": true, "result": R}` or `{"id": N, "ok": false, "error": E}`. EOF on stdin exits cleanly.
  - `hello`: if `params.protocol_version` is present and `!= 1`, returns envelope error; otherwise `result` has `protocol_version: 1`, `engine_version: "0.22.0"`, `name`, `engine`, `bootstrap_sha256`, `js_glue_sha256`.
  - `ping` → `{"pong": true}`.
  - `init_page {url}` → `{"ok": true, "url"}` (fresh context on a new page).
  - `navigate {url, budget_ms}` → `{"ok", "navigate_ms", "hydrated_at_ms", "snapshot"}` (HTML fetch failure returns `ok:false` without crashing the worker).
  - `click {selector, pump_ms, wait_selector?}` → `{"ok": true, "clicked", "snapshot"}`.
  - `input {selector, value, pump_ms}` → `{"ok": true, "snapshot"}` (native live value update + `input`/`change` bubbling events + pump).
  - `pump {ms, wait_selector?}` → `{"ok": true, "snapshot"}`.
  - `eval {code}` → envelope `ok: true`; `result` is `{"ok": true, "value_string", "value_json"}` on success or `{"ok": false, "error", "value_string": "", "value_json": "null"}` on JS exception (explicit `eval` errors are **not** counted into page error metrics). `value_string`: `"undefined"` for `undefined`, `"null"` for `null`, otherwise JS `ToString` (`to_std_string_escaped()`). `value_json` is the `JSON.stringify(v)` string (`"null"` if `stringify` yields undefined/fails).
  - `snapshot {}` → `{"ok": true, "snapshot"}`.
  - `shutdown` → writes the response frame, breaks the loop and exits via `std::process::exit(0)` after releasing handles.
  - Child process environment when spawned by `JsWorkerHandle` uses `.env_clear()` + minimal cross-platform allowlist + configured `extra_env`.

## 4. Rust native boundary vs JS glue

### Implemented natively in Rust (`src/*.rs`: 11,620 lines / 382,443 bytes total across 16 files, LF-normalized git blob bytes)

- **DOM** (`dom_native.rs`, `dom_node.rs`, `dom_element.rs`, `selector.rs`): wrapper identity cache (`===` stable per node), `Document`/`Element`/`Text`/`Comment`/`DocumentFragment` prototypes, `innerHTML`/`outerHTML` serialization (including comments), live `attribute_at` order, native `HTMLInputElement.prototype.value` getter/setter with live dirty `value` vs `defaultValue` (compatible with React's `_valueTracker`), `ownerDocument`, tag-specific prototypes, `createRange().createContextualFragment`, CSS selector engine, mutation hooks that queue external `<script src>` and `<link rel=stylesheet>` for pump-time loading.
- **Events** (`events_native.rs`): `EventTarget` listener table, full capture → target (capture+non-capture) → bubble phases, `stopPropagation`/`stopImmediatePropagation`/`preventDefault`, `once` removal during dispatch, listener removal during dispatch, `on*` property handlers (with `oninput` etc. presence), `Event`/`CustomEvent`/`UIEvent`/`MouseEvent`/`KeyboardEvent`/`InputEvent`/`PopStateEvent`/`FocusEvent`/`WheelEvent`/`PointerEvent`, `AbortController`/`AbortSignal` (`timeout`/`any`), `MessageChannel`/`MessagePort` with **macrotask** delivery from the host pump (crucial for React Scheduler), and `PromiseRejectionEvent` (native presence prevents core-js from replacing Boa's native `Promise` with its polyfill).
- **Timers, microtasks & pump** (`timers_native.rs`, `engine.rs`): `setTimeout`/`setInterval`/`clear*`/`setImmediate`/`requestAnimationFrame`/`requestIdleCallback`, `queueMicrotask` (microtask-ordered with `Promise.then`), `performance.now()`, and `XtJobExecutor` (custom Boa `JobExecutor`) which drains Promise/Generic jobs FIFO with a 50,000-job budget per drain slice so runaway microtask chains cannot hang the host thread forever, and polls `NativeAsyncJob` futures a bounded number of times instead of `SimpleJobExecutor`'s unbounded blocking `FutureGroup` loop. `pump` polls streams, runs due timers and queued port macrotasks, loads dynamic scripts, and runs microtask jobs with a 5ms tick.
- **Fetch & progressive streaming** (`fetch_native.rs`): native `Headers` (case-insensitive, comma-joined multi-values), `Request` (subset) and `Response` (`status`, `statusText`, `ok`, `url`, `headers`, `body`, `text()`, `json()`, `arrayBuffer()`). Each `fetch` opens an `HttpFetcher::open_stream` stream on a background thread and streams `Head`/`Chunk`/`End`/`Error` messages over an `mpsc` channel. `poll_streams` on the pump thread resolves Rust-side pending Promises (returning `Uint8Array` chunks or `null` EOF) and settles `Response` promises, while a minimal JS `ReadableStream` wrapper exposes spec-shaped `getReader()` / `reader.read()`. Supports concurrent in-flight fetches (e.g. an ack `fetch` issued from inside the first `reader.read()` continuation — verified causally by `p22_e2e stream`). Forbids hop-by-hop/unsafe request headers (12-entry forbidden list), preserves 307/308 method/body via `aiweb-core`, strips cross-origin `authorization` per `aiweb-core`.
- **Other native modules**: `url_native.rs` (`URL`, `URLSearchParams`, canonical relative resolution), `text_native.rs` (`TextEncoder`/`TextDecoder` UTF-8), `location_native.rs` (`location`, `history` push/replace/back, navigation log), `host.rs` (`console` methods, metrics counters, thread-local handle cleanup), `page.rs` (page lifecycle, initial scripts in document order with `document.currentScript`, `DOMContentLoaded`/`load` dispatch, snapshot builder), `rpc.rs` (frame loop + panic guard per dispatch), `selftest.rs`, `main.rs`.

### Remaining JS glue (exact inventory)

| File | Lines | Bytes | SHA-256 |
| --- | --- | --- | --- |
| `src/streams.js` | 253 | 10,643 | `cc92a2c92ca549c505e152d878e0dead2baafcfe106e22a28ca2fc188b678f93` |
| `src/bootstrap.js` | 126 | 7,118 | `05452d81b329d32489b899137ba19bacec732a84128568defcfabafb4dc90808` |
| **Total runtime glue** | **379** | **17,761** | combined (`streams.js` + `NUL` + `bootstrap.js`) = `8cd918046d84f77d231b343b6c9f8be225ba6fde985c3cc230bcd4d376fd259d` |

All line/byte counts and SHA-256 digests in this inventory use LF-normalized git blob bytes (Windows CRLF worktrees add one byte per line on disk). For comparison, the L1 in-process `prelude.js` baseline is **1,587 lines / 81,803 bytes** (**-76.12% lines, -78.29% bytes**). In addition to the two files above, `engine::load_js_glue` evaluates `aiweb_core::js_runtime::bootstrap_source()` first (the `aiweb-core` embedded `sitecustomize` `bootstrap.js`, **22 lines / 749 bytes**, SHA-256 `16508b9f0b101579e9d2abf00096fcc41e09f5c5ea3ee959faa2e1caaa8a3185`, reported as `bootstrap_sha256` in `hello`), then `streams.js`, then `bootstrap.js` and `__xtGlueInit(page_url)`.

Why these remain JS:
- `streams.js` (`DOMException`, `ReadableStream`/`ReadableStreamDefaultReader` with pull serialization and queue backpressure, plus minimal `WritableStream`/`TransformStream` stubs): consumer bundles call spec-shaped JS stream methods, pass JS callbacks to `pull`/`start`, and read `.value`/`.done` in JS — network buffering and chunk delivery themselves are all in Rust (`pull` calls native `__xtFetchPull` and returns its Rust Promise).
- `bootstrap.js`: tiny facades forwarding to native Rust rather than implementing logic in JS — `__xtDomHelper` (`style`/`classList`/`attributes`/`dataset` views backed by native `getAttribute`/`setAttribute`/`getAttributeNames`), `__xtMakeFetchBody` (connects native `__xtFetchPull`/`__xtFetchCancel` to a `ReadableStream`), and `__xtGlueInit` (`CSS.escape`, `MutationObserver` and other observer no-op stubs, `getComputedStyle`/`matchMedia`/`customElements` minimal stubs).

## 5. Exact metric definitions (`snapshot`)

- `url`/`href`/`pathname`: current location (`pathname` from parsed `Url.path`).
- `title`, `count_text` (`#count` text or `Null`), `input_value` (`#name-input` live native `input_value` or `Null`), `echo_text` (`#echo` text or `Null`), `ssr_text` (`#ssr-text` text or `Null` — `Null` once the home route is unmounted on `/about`), `about_title` (`#about-title` or `Null`), `effect_mark` (`#effect-mark` text or `Null`).
- `hydrated_flag`: `u64` when `globalThis.__HYDRATED__` is a finite number `>= 0` (otherwise `Null`).
- `spa_marker`: string `globalThis.__SPA_MARKER__` or `Null`.
- `hydrated_at_ms` (top-level `navigate` result, pump-relative): `pump` checks every 4th pump slice for `__HYDRATED__ >= 1` AND `#effect-mark` `textContent == "effect-ran"`; when found it records pump-relative elapsed ms and continues a 200ms settle window (capped by budget). `navigate_ms` is the wall-clock duration of the whole `navigate` RPC handler.
- `console_error_count`: number of `console.error(...)` calls plus `console.assert(false, ...)` calls (native `console` implementation). React/Next handled warnings via `console.warn` are not counted.
- `uncaught_error_count`: `len(UNCAUGHT_ERRORS) + JOB_ERRORS`. `UNCAUGHT_ERRORS` records uncaught page-script eval errors during initial navigation, uncaught event-listener / `on*` handler exceptions, uncaught timer callback exceptions and `MessagePort` dispatch exceptions. `JOB_ERRORS` counts Boa `run_jobs` errors encountered during page pumps (excluding explicit `eval` RPC errors, which return `result.ok:false` without touching these counters).
- `promise_rejection_count`: count of recorded rejections in `PROMISE_REJECTIONS` populated by the pure-Rust `HostHooks::promise_rejection_tracker` (`OperationType::Reject` only, deduplicated per promise object identity in `REJECTED_PROMISES`, with a native `xtNativeOnRejected` handler recording the formatted reason; no JS probe function needed). Self-test explicitly verifies a real `Promise.reject(...)` is caught by this tracker and resets its own probe record afterwards.
- `dyn_scripts_loaded` / `dyn_scripts_failed`: DOM insertion hooks queue external `<script src>` (and `<link rel=stylesheet>` for load events) inserted dynamically after initial HTML parsing; `dyn_scripts_loaded` increments on each queued external script successfully fetched and evaluated without JS exception during pump (`dyn_scripts_failed` increments on fetch or eval failure). Initial SSR `<script src>` tags loaded during `navigate` are not counted here.
- `navigation_log`: chronological string list (`pushState:<url>`, `replaceState:<url>`, `location.assign:<raw>`, `location.replace:<raw>`, `location.reload`, etc.). `location.assign` is never used by Next `<Link>` navigation in the passing runs.
- `fetch_log`: up to 200 `{url, method, status, bytes, req_rsc}` entries (insertion-ordered, `status` and `bytes` updated live as background stream data arrives; `req_rsc` is the `rsc` request header value).
- `body_text`: `HtmlDocument::to_outline_text(20_000)` outline text.

## 6. Security, network and honest limitations

- **External runtime, no pure-`std` claim**: `aiweb-core` stays 5 pure-`std` crates; this binary links Boa and its transitive crates.
- **No OS sandbox**: the child process runs with the full OS privileges of the spawning user. `.env_clear()` reduces environment leakage, but filesystem, process and syscall access are not sandboxed.
- **Loopback-only egress by default**: `HttpFetcher` defaults to `EgressPolicy::LoopbackOnly` — non-loopback hosts are rejected pre-DNS (`egress_blocked...` policy error) with post-DNS loopback IP filtering and redirect re-checks.
- **Plaintext HTTP only, no TLS**: `https://` URLs are refused **before** opening any socket with `https_tls_unsupported_pure_std` and are never silently downgraded to `http://`. No WebSocket/EventSource implementation.
- **Not browser compatibility or security acceptance**: nothing here is Chromium equivalence or a browser security boundary.
- **WebIDL subset & stubs**: `Event`/DOM support covers the React 19 / Next 16 fixture and self-test scenarios, not the full W3C WebIDL surface. Layout is not computed: `getBoundingClientRect()` / `getClientRects()` return a fixed zero-size stub box (`x/y/width/height/top/left/right/bottom = 0`, `clientWidth`/`clientHeight` similarly fixed). `MutationObserver` and `IntersectionObserver`/`ResizeObserver` are inert stubs (initial scripts run directly; observers never callback). `Response.clone()` returns the same `Response`/body handle (bodies are not independently tee'd). `customElements` is a minimal stub.
- **Scheduler/executor limits**: each `XtJobExecutor::run_jobs` call drains at most 50,000 microtasks (leftover jobs remain queued for the next pump slice — prevents infinite spin on pathological microtask loops). Boa `NativeAsyncJob` futures (e.g. native ESM `import()` module-loader futures) are polled at most 8 times and not parked across slices — Turbopack/webpack load chunks through their own JS chunk loaders and DOM `<script>` insertion, which work fully.
- **Local receipt, not a signature**: `stage_local_runtime` writes a local SHA-256 + byte-size receipt (`verify_managed_installation` checks local integrity only); this is tamper-evidence against accidental mismatch, **not** a cryptographic signature or supply-chain authenticity proof.
- **Context lifetime / GC rule**: Boa GC handles held in Rust `thread_local!` caches are all cleared before dropping `Context` and before process exit (avoids `ExitProcess` TLS destructors dropping `JsObject` after GC heap teardown).

## 7. Measured verification results (release build, `--locked`, offline)

Measured on Windows x86_64 against live Next.js 16.5.3 / React 19 **production** fixtures: Turbopack on `127.0.0.1:3123` and webpack on `127.0.0.1:3124` (raw JSON: `evidence/p22_js_runtime/drive.json`). Source-manifest byte counts and SHA-256 digests quoted in this README (JS/Rust glue and file lists in sections 4 and 8) use the **LF-normalized git blob** convention (`git show HEAD:<path>`), not CRLF working-tree bytes.

- `cargo build --release --offline --locked`: passes, 0 compiler warnings.
- `cargo clippy --release --offline --all-targets -- -D warnings`: passes with 0 warnings.
- `cargo fmt --all -- --check` (inside `runtimes/js-boa`): passes.
- `--self-test`: **28/28 checks `true`**, exit code `0`, no crash, JS glue 379 lines / 17,761 B (LF-normalized); 5 consecutive clean-env runs all `rc=0`.
- `cargo test --release --offline`: **6/6 integration test files (12 tests) pass**, including `adversarial_ipc_tests.rs` (7 adversarial tests: clean `0xC0000005`-free `--serve` shutdown/EOF, `serve_args` injection rejection, >32 MiB frame error recovery, malformed frame id rejection, timer/listener quotas, `reader.closed`/`pipeTo`/`tee`, huge time params).
- External pure-`std` harness `p22_e2e` (links only `aiweb-core`, never Boa) — all return exit 0 and `passed: true` (and `drive`/`stream` were run repeatedly with identical passes):
  - `stage`: `outcome=Installed` (cold staging measured **869 ms** including verify+probe), `idempotent_already_present=true`, receipt SHA-256 verified, managed-root discovery resolves staged binary.
  - `drive` (via `JsRuntimePool` prewarm/acquire + `JsWorkerHandle` framed RPC on the staged managed binary):
    - Turbopack 3123: all 19 checks pass. `navigate` RPC wall **508 ms** (client `Instant` wall-clock RPC round-trip, including SSR fetch + script execution + hydrate), counter `0→1→2`, controlled input `rust-uv-next` / `echo:rust-uv-next`, SPA `/`→`/about` (`about_title="About Page"`, `ssr_text=null`, `spa_marker` kept, `/about` RSC `fetch` logged) with `about_wall_ms` **130 ms** (`about_poll_ms=0` — settled inside initial click pump + 80 ms wait-selector settle) and back to `/` with `home_wall_ms` **190 ms**, `dyn_scripts_loaded=2`, `dyn_scripts_failed=0`, all error/rejection/console metrics **0**, no `location.assign`. Pool prewarm 1 worker **77 ms**.
    - webpack 3124: all 19 checks pass. `navigate` RPC wall **494 ms**, `about_wall_ms` **126 ms**, `home_wall_ms` **186 ms**, `dyn_scripts_loaded=1`, all failure metrics **0**.
  - `stream`: server withholds chunk 2 until JS `reader.read()` resolves chunk 1 and issues a separate ack `fetch`; client delivered **3 chunks** (sizes `[1041, 1041, 1043]`), custom `X-Stream-Test` header received, monotonic arrival timestamps, exact byte reassembly, total done-poll **107 ms**, all 8 stream checks `true`.

## 8. Source layout size summary

| Category | Files | Lines | Bytes |
| --- | --- | --- | --- |
| JS glue (`src/bootstrap.js`, `src/streams.js`) | 2 | 379 | 17,761 |
| Rust runtime source (`src/*.rs`, incl. `selftest.rs`) | 16 | 11,620 | 382,443 |
| Rust integration tests (`tests/*.rs`) | 6 | 1,078 | 35,200 |
