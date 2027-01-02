# P22 independent guard mutation gate summary

Scope: fixture-level red/green mutation checks only (NOT browser/security acceptance).
Declared mutations: 16; executed: 16; passed: 16/16.
Preflight errors: 0.

| ID | File | Test | red rc | green rc | restore | result |
| --- | --- | --- | --- | --- | --- | --- |
| `P22G-01_dom_comment_parser` | `crates/aiweb-core/src/html.rs` | `ssr_comment_markers_parse_as_native_comment_nodes` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-02_dom_comment_text_content` | `crates/aiweb-core/src/html.rs` | `outline_and_title_exclude_comment_content` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-03_dom_hierarchy_cycle` | `crates/aiweb-core/src/dom_tree.rs` | `hierarchy_cycle_document_noncontainer_and_depth_rejections` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-04_dom_escape_text_ampersand` | `crates/aiweb-core/src/dom_tree.rs` | `serialization_escapes_void_rawtext_and_literal_comments` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-05_http_header_value_crlf_guard` | `crates/aiweb-core/src/http_stream.rs` | `invalid_or_forbidden_request_rejected_before_any_socket` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-06_http_forbidden_content_length` | `crates/aiweb-core/src/http_stream.rs` | `invalid_or_forbidden_request_rejected_before_any_socket` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-07_http_te_plus_cl_smuggling` | `crates/aiweb-core/src/http_stream.rs` | `anti_smuggling_strict_headers_and_non_chunked_te_rejected_not_pooled` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-08_http_client_strip_line_ending_cr` | `crates/aiweb-core/src/http_client.rs` | `header_overrides_dedup_and_custom_headers_verbatim` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-09_json_trailing_characters` | `crates/aiweb-core/src/json.rs` | `json_rejects_duplicates_trailing_control_and_bad_numbers` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-10_js_runtime_frame_length_cap` | `crates/aiweb-core/src/js_runtime/framing.rs` | `framing_rejects_partial_header_truncated_body_bad_length_and_non_utf8` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-11_js_runtime_sha256_iv` | `crates/aiweb-core/src/js_runtime/sha256.rs` | `sha256_matches_nist_and_python_vectors` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-12_js_runtime_info_validation` | `crates/aiweb-core/src/js_runtime/discovery.rs` | `runtime_info_from_json_validation` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-13_js_runtime_worker_hello` | `crates/aiweb-core/src/js_runtime/worker.rs` | `worker_spawn_rejects_bad_hello_and_kills_child` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-14_boa_runtime_info` | `runtimes/js-boa/src/main.rs` | `runtime_info_reports_pinned_boa_engine_and_protocol` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-15_boa_hello_engine_version` | `runtimes/js-boa/src/rpc.rs` | `js_worker_handle_framing_40_evals_error_recovery_and_shutdown` | 101 (red) | 0 (green, 1 passed) | True | OK |
| `P22G-16_boa_node_type_comment` | `runtimes/js-boa/src/dom_node.rs` | `self_test_passes_all_named_checks_and_cleans_output` | 101 (red) | 0 (green, 1 passed) | True | OK |
