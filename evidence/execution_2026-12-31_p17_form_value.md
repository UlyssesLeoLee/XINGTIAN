# P17-02 Execution Evidence: Writable DOM Form Value Model & fill / type / input_value

- Work package: `P17-02`
- Branch: `wp-p17-form-value`
- Base commit: `054a4b9cbd5401f8b07a460dbe1a2c0dbaddb88d` (`dev`)
- Worktree: `F:/XINGTIAN_wt/p17-form-value` (isolated; main worktree `F:/XINGTIAN` untouched)
- Cargo target dir: `F:/XINGTIAN_wt/targets/p17-form-value` (`--offline` everywhere)
- Toolchain: `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1`
- Dependency boundary: pure Rust `std` only. `Cargo.toml`, `Cargo.lock`, `LICENSE`, `SBOM.json`, `MANIFEST.sha256`, `test_registry.json`, `tests/results/red_green_matrix.json` untouched.

---

## 1. Semantics & honesty boundary

### Live value vs HTML `value` attribute
- `BrowserSession` stores per-node live values in `live_values: HashMap<NodeId, String>` (`crates/aiweb-core/src/browser.rs`), initialized from DOM on load/navigation in `initial_live_values` (`crates/aiweb-core/src/browser/form_value.rs`):
  - `input`: HTML `value` attribute (or `""`).
  - `textarea`: text content.
  - `select`: first `<option>` carrying `selected`, else first non-`disabled` `<option>`, else first `<option>`, else `""`; option value is `value` attribute or trimmed text content.
- Writing a live value **never mutates** the HTML `value` attribute. `element_info.attr_value` still returns the HTML attribute, whereas the new `element_info.value` field returns live display value.

### fill / type / input_value
- `form_fill` (`fill` op, MCP `browser_fill`): **replaces** live value. Idempotent.
- `form_type` (`type` op, MCP `browser_type`): **appends** to current live value (`current_live_value` + `push_str`). Not idempotent. Does not emulate keyboard events.
- `input_value` (`input_value` op, MCP `browser_input_value`): returns the **real unmasked live value**, including for `type=password` (automation assertion surface).
- WebDriver:
  - `POST /session/{sid}/element/{id}/value` = Send Keys = **append**, maps to pool `type` (`text` string or `value` string / string array joined).
  - `POST /session/{sid}/element/{id}/clear` = **clear**, maps to pool `fill` with `value=""`.
  - `/execute/*` remains `unsupported operation` and never touches the pool.

### Target & size validation (atomic failure: no state change on error)
- Supported targets: text-like `<input>` (text, search, tel, url, email, password, and non-special input types), `<textarea>`, `<select>`.
- Explicitly rejected with 400 `invalid_argument` (MCP `isError:true`):
  - `input type=file` (explicit `ty == "file"` branch before other type checks).
  - `input type=checkbox` / `type=radio`.
  - Button-like inputs (`submit`/`button`/`reset`/`image`), non-form tags, out-of-bounds nodes.
  - `<select>` values whose result is not an existing descendant `<option>` value (`type` validates the appended result).
- Size limit: `MAX_FORM_VALUE_BYTES = 65_536` (64 KiB in UTF-8 bytes). Exactly `65536` accepted (tested ASCII & UTF-8), `65537` rejected (`ValueTooLarge` -> 400 `invalid_argument`). `type` checks the post-append length.

### Navigation lifecycle
- Successful navigation (`load_target`, `commit_generated_page`, reload, generated pages): builds new DOM and initial live values first, then swaps session state and relayouts -> live values reset to new DOM initial values.
- Failed navigation: leaves previous `doc`, `live_values` and layout untouched.

### Password masking policy (documented uniform rule)
- Constant: `PASSWORD_MASK = "********"` (fixed 8 asterisks; **never leaks password length**).
- Masked (`********`): layout `PaintItem::Text`, `InteractiveRegion.label`, snapshot ref labels & `text_summary`, `element_info.text`, `element_info.value`, `element_info.attr_value` when `attr="value"`, `fill`/`type` result `value` field (with `masked:true`), event log details (never contain values). `find_in_page` does not match password secrets.
- Unmasked: `input_value` op / `browser_input_value` tool / `BrowserSession::input_value` only.

### Layout & placeholder rule
- `layout_document_with_values(doc, styles, viewport_width, values)` added; `layout_document` keeps its original signature and delegates with `None`.
- `BrowserSession::relayout` is `pub(crate)` and passes `Some(&self.live_values)` so zoom/resize keep live labels.
- Input label: password -> `********`; live value non-empty -> collapsed live value; live value empty -> collapsed `placeholder` (never falls back to stale HTML `value` attribute after clear). `add_inline_block` takes `engine: &Engine` to stay within clippy's 7-argument limit.

### Pool, fencing, and locator rules
- `CANONICAL_OPS` and `BUILTIN_PLUGIN_SPECS`: **28 -> 31** (`fill`, `type` non-read-only interaction; `input_value` read-only element op appended after `handoff`).
- Owner fencing: `ensure_agent_owner` + `session.agent_fill/agent_type(epoch)` -> `HandoffSession::agent_step` epoch check. Human owner or stale epoch -> 409 `control_owner_conflict`. Read-only `input_value` does not require agent ownership.
- Locators: exactly one of `element_ref` / `ref` / `selector` (non-empty), optional `using` in `css selector`/`css`/`ref`/`element_ref`. Unknown `using` (e.g. `xpath`), zero/multiple locators, malformed `e<gen>-<node>` -> 400 `invalid_argument`. Stale generation `e<old_gen>-<node>` or stale `@N` -> 409 `stale_element_reference`. CSS selector with no match -> 404 `no_such_element`.
- Optional `epoch` arg on `fill`/`type` tested to reject stale epochs.

### Explicitly still unsupported (honesty text & capabilities consistent)
- JavaScript execution (`browser_evaluate` remains unlisted and returns `isError:true` / `unsupported_operation`).
- HTTPS/TLS.
- Form `action` POST submission (values are writable in DOM model only; no form submission pipeline).
- File upload (`type=file` rejected).
- Dispatching JS `input`/`change` events (or keyboard events; `browser_press_key` still unsupported).
- Image rendering.

---

## 2. Files changed

Core:
- `crates/aiweb-core/src/browser.rs` (live_values field, lifecycle commit, relayout, `mod form_value;` + re-exports, honesty doc)
- `crates/aiweb-core/src/browser/form_value.rs` (new: state machine, validation, initial values, fencing wrappers)
- `crates/aiweb-core/src/layout.rs` (`PASSWORD_MASK`, `layout_document_with_values`, live `label_for`, `Engine.values`)

Console pool / API / WebDriver / MCP:
- `apps/aiweb-console/src/headless_pool/ops_form.rs` (new: `op_fill`, `op_type`, `op_input_value`, locator & error mapping)
- `apps/aiweb-console/src/headless_pool.rs` (`mod ops_form;`, doc 28->31)
- `apps/aiweb-console/src/headless_pool/caps.rs` (`CANONICAL_OPS` 28->31, capabilities fields & `unsupported_tools` cleanup)
- `apps/aiweb-console/src/headless_pool/registry.rs` (3 plugin wrappers & `BUILTIN_PLUGIN_SPECS` entries, doc 28->31)
- `apps/aiweb-console/src/headless_pool/ops_observe.rs` (`op_element_info` live `value`, password mask for text/value/attr_value)
- `apps/aiweb-console/src/headless_api.rs` (3 lines in `flat_op_spec` so REST `/api/v1/fill`, `/type`, `/input_value` reach pool)
- `apps/aiweb-console/src/webdriver_compat.rs` (`/value` -> `type`, `/clear` -> `fill ""`, doc update)
- `apps/aiweb-console/src/mcp_tools.rs` (routing, unsupported table cleanup, unit test updates)
- `apps/aiweb-console/src/mcp_catalog.rs` (`HONESTY_BOUNDARY_TEXT`, `server_instructions`, 3 ToolSpecs at indices 28-30, prompt text updates)
- `apps/aiweb-console/src/mcp_protocol.rs` (unit test tools length 28->31 only)

Tests:
- `crates/aiweb-core/tests/p17_form_value_tests.rs` (new: **17** tests, requirement >=14)
- `apps/aiweb-console/tests/p17_form_api_tests.rs` (new: **25** tests, requirement >=20, includes real stdio MCP subprocess test spawning `aiweb-mcp`)
- Old tests minimally updated (see section 4). `ops_element.rs` was not touched because `element_info` is implemented in `ops_observe.rs`.

---

## 3. Test & lint results (all offline, isolated CARGO_TARGET_DIR)

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | rc=0 |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | rc=0 (no warnings, no `assert_eq!(x, true)`), final run after mutation restore also rc=0 |
| `cargo test -p aiweb-core --all-targets --offline` | rc=0: **591 passed, 0 failed** across 38 test targets (includes `p17_form_value_tests` 17 passed; also `1` doc-target summary had 2 ignored pre-existing tests) |
| `cargo test -p aiweb-console --all-targets --offline` | rc=0: **378 passed, 0 failed** across 29 test targets (includes `p17_form_api_tests` 25 passed in ~2.04s) |
| Performance: `pool_fill_plus_layout_average_under_50ms` | 30 rounds of pool `fill` + `element_info` (layout rect read) after warmup; asserted average `< 50ms` and passed |
| Official gate `preflight_mutations(wt, m.MUTATIONS)` | `MUTATIONS` = **98**, preflight errors = **0** (checked after rustfmt and again after all 6 mutation restores) |
| Official gate `fixed` snippets | **98/98** `fixed` strings occur `count == 1` under LF normalization (6 snippets touching this WP's files — layout.rs idx 65 and browser.rs idx 66/67/72/73/74 — untouched). `run_red_green_gate.py` was not run end-to-end so `tests/results/red_green_matrix.json` has zero diff. |
| Offline validators `tests/scripts/validate_*.py` | **27 / 27 rc=0** (re-run after mutation restores, 0 failures). `run_red_green_gate.py` dict was NOT modified. |

---

## 4. Old test / assertion changes (complete list)

1. `apps/aiweb-console/src/mcp_protocol.rs:1075` — unit test `tools` length `28` -> `31`.
2. `apps/aiweb-console/src/mcp_tools.rs:253-275, 412-423` (unit tests inside owned source file):
   - Renamed `catalog_has_exact_28_tools_and_valid_schemas_annotations` -> `catalog_has_exact_31_tools_and_valid_schemas_annotations`; `tools.len()` and `unique.len()` `28` -> `31` (:255, :261).
   - `names[27] == "browser_capabilities"` kept, added `names[28..=30]` checks for the 3 new tools and `tool_name_to_op` mappings and `unsupported_tool_result` returning `None` for fill/type.
   - Removed `"browser_fill"` and `"browser_type"` from forbidden-unsupported list in that unit test.
   - Unsupported-message test switched from `unsupported_tool_result("browser_fill")` ("input value model") to `unsupported_tool_result("browser_press_key")` ("keyboard") and asserts `unsupported_tool_result("browser_fill").is_none()`.
3. `apps/aiweb-console/tests/p16_parallel_pool_tests.rs:747` — `plugins.len(), 28` -> `31` (only that count line changed; pure-read/write lists and Cookie sections untouched).
4. `apps/aiweb-console/tests/p15_cross_integration_tests.rs:376` — extra minimal count fix found during full test run: MCP `tools.len(), 28` -> `31`.
5. `apps/aiweb-console/tests/p15_mcp_tests.rs:118, 160-189, 228-229` — MCP `tools` count `Some(28)` -> `Some(31)`; former `browser_fill` `isError:true` smoke block replaced: navigate to `about:styles` (`id:60`, asserts success), then `browser_fill` with `{"selector":"input","value":"x"}` (`id:6`) asserting `isError==Some(false)` and `structuredContent.value=="x"`; expected captured JSON-RPC response count `8` -> `9` (`captured.len()` assertion updated).
6. `apps/aiweb-console/tests/p15_webdriver_tests.rs:675-676, 699+` — removed `/element/e1-1/value` and `/element/e1-1/clear` from `explicitly_unsupported_operations_never_touch_pool` (`/execute/*` and other unsupported routes kept asserting zero pool calls); added `element_value_and_clear_call_type_and_fill_pool_ops` MockPool positive test.
7. `crates/aiweb-core/tests/browser_kernel_regressions.rs:1183-1188` — `red_p13_browser_per_space_isolation_and_context_from_real_dom`: snapshot ref label lookup for password input `r.label == "pw123"` -> `r.label == "********"` (mandated password masking). Verified: file not in `MANIFEST.sha256`, no `validate_*.py` pins its content, SEC v110 only checks guard function names (all unchanged), and full `aiweb-core` suite is green.

**Governance assertions NOT touched**: 27 offline validators, 98 gate `MUTATIONS` entries (dict and `fixed`/`mutant` strings all original), `preflight` logic, `achieved=false`, SEC catalog tests (`p15_docs_contract_tests.rs`, `p16_docs_contract_tests.rs` untouched and passing), `verified_execution.json`, `MANIFEST.sha256`, `test_registry.json`, README, `run_all.sh`/`run_all.ps1`, `http_client.rs`, `util.rs`, `pool.rs`, `ops_session.rs`, `lib.rs` — all byte-identical (`git diff` empty for them). Also changed by this WP outside the initially enumerated list: `headless_api.rs` (3 lines `flat_op_spec`, needed for REST `/api/v1/fill` reachability) and `ops_observe.rs` (`element_info` actual location).

---

## 5. Local mutation falsification (6/6, strictly serial)

Protocol per mutation: read original bytes -> record SHA-256 -> write mutant bytes -> run single targeted test (`--exact`) -> verify `rc == 101`, output contains `FAILED`/`panicked` and **no** `error[E` compile error -> restore original bytes in `finally` -> verify SHA-256 identical -> re-run same targeted test -> `rc == 0`.

| # | Mutation point & file | Mutant description | Targeted test | Red rc | Failure kind | SHA-256 match after restore | Re-run green rc |
|---|---|---|---|---|---|---|---|
| 1 | `ops_observe.rs` (`op_element_info` `value` field) | Revert `element_info.value` to `session.doc().attr(node_id, "value")` (HTML value attr) | console `pool_element_info_live_value_field_not_html_value_attr` | 101 | assertion panic at `p17_form_api_tests.rs:341:5`, `FAILED` | yes (`510f1153a8f1e398a6fd1b2924e5dcc1e1e2b88a3700917b7a6840a79b700ad2`) | 0 |
| 2 | `form_value.rs` (`agent_fill`) | Remove `self.handoff.agent_step(epoch, "fill")...?` (`let _ = epoch;`) | core `agent_fill_and_agent_type_enforce_epoch_and_handoff_fencing` | 101 | assertion panic at `p17_form_value_tests.rs:316:5`, `FAILED` | yes (`dc0c6ce35acbf218071aa1871eb32b3701be731762c43d2829e8a0d7a8dfb8c7`) | 0 |
| 3 | `form_value.rs` (`form_type`) | Replace append (`current_live_value` + `push_str`) with overwrite `text.to_string()` | core `type_appends_and_never_overwrites` | 101 | assertion panic at `p17_form_value_tests.rs:71:5`, `FAILED` | yes (same `form_value.rs` SHA above) | 0 |
| 4 | `form_value.rs` (`validate_form_target`) | Delete explicit `if ty == "file"` rejection block | core `file_input_rejected_for_both_fill_and_type` | 101 | `unwrap_err()` panic on `Ok` at `p17_form_value_tests.rs:171:44`, `FAILED` | yes (same `form_value.rs` SHA above) | 0 |
| 5 | `form_value.rs` (`display_form_value`) | Delete password `return Some(PASSWORD_MASK.to_string());` mask branch | core `password_masked_in_layout_and_snapshot_but_real_in_input_value` | 101 | assertion panic at `p17_form_value_tests.rs:84:5`, `FAILED` | yes (same `form_value.rs` SHA above) | 0 |
| 6 | `mcp_tools.rs` (`call_tool_via_pool`) | Prepend `if name == "browser_fill" { return unsupported_tool_result("browser_evaluate").unwrap(); }` | console `mcp_call_tool_via_pool_routes_form_ops_and_returns_iserror_on_failures` | 101 | assertion panic at `p17_form_api_tests.rs:1282:5`, `FAILED` | yes (`84358a90973e16d5c70135d709b3fd424f2ffa2545e5e37b78a6b16333344719`) | 0 |

All 6 verified `red_has_compile_error: false`, `red_rc: 101`, `sha_match: true`, `green_rc: 0`. After all restores, full core (591 passed) and console (378 passed) suites, workspace clippy `-D warnings`, `cargo fmt --check`, 98-item preflight (`fixed` all `count==1`), and all 27 `validate_*.py` were re-run and passed.

---

## 6. Verification log locations (outside worktree)

Raw cargo logs and machine-readable mutation records are stored in `F:/XINGTIAN_wt/tmp_p17/` (outside the repository, does not affect `git status`).
