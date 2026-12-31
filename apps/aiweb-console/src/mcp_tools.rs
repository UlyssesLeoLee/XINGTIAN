//! MCP tool catalog bridge, `PoolMcpExecutor` and result/error formatting.
//!
//! Pure static catalog data (tool JSON Schemas, resource & prompt definitions,
//! protocol/server version constants) lives in the leaf module `mcp_catalog` and
//! is re-exported here so existing `mcp_tools::...` import paths remain unchanged.
use crate::headless_json::{field, JsonValue};
use crate::headless_pool::{HeadlessPool, PoolError};
use crate::mcp_protocol::McpExecutor;

pub use crate::mcp_catalog::{
    get_prompt, prompt_definitions, read_resource, read_resource_static_fallback,
    resource_definitions, resource_template_definitions, server_instructions, tool_definitions,
    DEFAULT_PROTOCOL_VERSION, HONESTY_BOUNDARY_TEXT, LATEST_PROTOCOL_VERSION, SERVER_NAME,
    SERVER_VERSION, SUPPORTED_PROTOCOL_VERSIONS,
};

const MAX_TEXT_PREVIEW_CHARS: usize = 60_000;

/// Maps only advertised tools to canonical pool ops.
pub fn tool_name_to_op(name: &str) -> Option<&'static str> {
    Some(match name {
        "browser_session_create" => "session_create",
        "browser_session_list" => "session_list",
        "browser_session_info" => "session_info",
        "browser_session_close" => "session_close",
        "browser_tab_list" => "tab_list",
        "browser_tab_new" => "tab_new",
        "browser_tab_select" => "tab_select",
        "browser_tab_close" => "tab_close",
        "browser_navigate" => "navigate",
        "browser_navigate_back" => "back",
        "browser_navigate_forward" => "forward",
        "browser_reload" => "reload",
        "browser_snapshot" => "snapshot",
        "browser_click" => "click",
        "browser_fill" => "fill",
        "browser_type" => "type",
        "browser_input_value" => "input_value",
        "browser_find_elements" => "find_elements",
        "browser_element_info" => "element_info",
        "browser_links" => "links",
        "browser_find" => "find",
        "browser_scroll" => "scroll",
        "browser_zoom" => "zoom",
        "browser_resize" => "viewport",
        "browser_extract" => "extract",
        "browser_screenshot" => "screenshot",
        "browser_wait_for" => "wait",
        "browser_batch" => "batch",
        "browser_events" => "events",
        "browser_handoff" => "handoff",
        "browser_capabilities" => "capabilities",
        _ => return None,
    })
}

/// Executor bound to a real `HeadlessPool`; used by both stdio and HTTP MCP binaries.
#[derive(Clone)]
pub struct PoolMcpExecutor(pub HeadlessPool);

impl McpExecutor for PoolMcpExecutor {
    fn execute_tool(&self, name: &str, arguments: &JsonValue) -> JsonValue {
        call_tool_via_pool(&self.0, name, arguments)
    }

    fn read_resource(&self, uri: &str) -> Result<JsonValue, PoolError> {
        read_resource(&self.0, uri)
    }

    fn get_prompt(&self, name: &str, arguments: &JsonValue) -> Result<JsonValue, PoolError> {
        get_prompt(name, arguments)
    }
}

fn text_block(text: String) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("text")),
        field("text", JsonValue::str(text)),
    ])
}

fn is_error_result(text: String, structured: JsonValue) -> JsonValue {
    JsonValue::obj(vec![
        field("content", JsonValue::arr(vec![text_block(text)])),
        field("structuredContent", structured),
        field("isError", JsonValue::Bool(true)),
    ])
}

fn unsupported_details(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "browser_evaluate" => (
            "Engine has no JavaScript engine; browser_evaluate is intentionally not exposed and never executes scripts.",
            "Use browser_extract, browser_snapshot, browser_links or browser_find_elements to read page state without JS.",
        ),
        "browser_press_key" => (
            "Synthetic keyboard key events are not part of the native DOM input model; browser_press_key is not exposed.",
            "Use browser_navigate action='back'|'reload' or supported snapshot/link tools instead.",
        ),
        "browser_select_option" => (
            "Form option selection depends on a DOM input-value model that this engine does not implement; browser_select_option is not exposed.",
            "Use browser_extract to inspect available options or browser_handoff for human selection.",
        ),
        "browser_hover" => (
            "Hover pointer emulation is not exposed in the MCP tool catalog; browser_hover is unavailable.",
            "Use browser_snapshot or browser_extract to inspect visible content, or browser_click for supported native link activation.",
        ),
        "browser_drag" => (
            "Drag-and-drop pointer emulation is not implemented by the native input subset; browser_drag is unavailable.",
            "Inspect page content with browser_extract or request human handling via browser_handoff.",
        ),
        "browser_handle_dialog" => (
            "JavaScript dialogs (alert/confirm/prompt) cannot occur because the engine has no JavaScript engine; browser_handle_dialog is unavailable.",
            "No dialog handling is needed; continue with browser_snapshot or browser_navigate.",
        ),
        _ => return None,
    })
}

/// Honest `isError:true` explanation for model-hallucinated tools that we never advertise.
pub fn unsupported_tool_result(name: &str) -> Option<JsonValue> {
    let (message, hint) = unsupported_details(name)?;
    let err = PoolError::new("unsupported_operation", message)
        .with_http_status(501)
        .with_hint(hint);
    Some(is_error_result(
        err.to_json().to_json_string(),
        JsonValue::obj(vec![field("error", err.to_json())]),
    ))
}

fn object_or_value(val: &JsonValue) -> JsonValue {
    if val.is_object() {
        val.clone()
    } else {
        JsonValue::obj(vec![field("value", val.clone())])
    }
}

/// Formats a pool `Ok` value as an MCP CallToolResult (object root for structuredContent).
pub fn format_tool_success_result(tool_name: &str, val: &JsonValue) -> JsonValue {
    if tool_name == "browser_screenshot" {
        if let Some(b64) = val.get("data_base64").and_then(JsonValue::as_str) {
            let mut meta_entries: Vec<(String, JsonValue)> = val
                .as_object()
                .unwrap_or(&[])
                .iter()
                .filter(|(k, _)| k != "data_base64")
                .cloned()
                .collect();
            meta_entries.push(field("image_content_included", JsonValue::Bool(true)));
            let metadata = JsonValue::obj(meta_entries);
            return JsonValue::obj(vec![
                field(
                    "content",
                    JsonValue::arr(vec![
                        JsonValue::obj(vec![
                            field("type", JsonValue::str("image")),
                            field("data", JsonValue::str(b64)),
                            field("mimeType", JsonValue::str("image/png")),
                        ]),
                        text_block(metadata.to_json_string()),
                    ]),
                ),
                field("structuredContent", metadata),
                field("isError", JsonValue::Bool(false)),
            ]);
        }
    }

    let full_text = val.to_json_string();
    let text = if full_text.chars().count() > MAX_TEXT_PREVIEW_CHARS {
        let mut preview: String = full_text.chars().take(MAX_TEXT_PREVIEW_CHARS).collect();
        preview.push_str("\n...[text preview truncated; complete object is in structuredContent]");
        preview
    } else {
        full_text
    };
    JsonValue::obj(vec![
        field("content", JsonValue::arr(vec![text_block(text)])),
        field("structuredContent", object_or_value(val)),
        field("isError", JsonValue::Bool(false)),
    ])
}

/// Formats a pool error as MCP tool-level `isError:true` (never a JSON-RPC error).
pub fn format_tool_error_result(err: &PoolError) -> JsonValue {
    is_error_result(
        err.to_json().to_json_string(),
        JsonValue::obj(vec![field("error", err.to_json())]),
    )
}

/// Calls a pool operation via canonical mapping and wraps results per MCP rules.
pub fn call_tool_via_pool(pool: &HeadlessPool, name: &str, arguments: &JsonValue) -> JsonValue {
    if let Some(result) = unsupported_tool_result(name) {
        return result;
    }
    let Some(op) = tool_name_to_op(name) else {
        let message = format!(
            "tool_not_found: unknown or unadvertised tool '{name}'. This server exposes {} tools (see tools/list); it has no JavaScript evaluation or key-press event tools.",
            tool_definitions().len()
        );
        return is_error_result(
            message.clone(),
            JsonValue::obj(vec![field(
                "error",
                PoolError::new("tool_not_found", message)
                    .with_hint("Call tools/list for the exact 31-tool catalog.")
                    .to_json(),
            )]),
        );
    };

    let mut args = match arguments {
        JsonValue::Null => Vec::new(),
        JsonValue::Object(entries) => entries.clone(),
        _ => {
            return format_tool_error_result(&PoolError::invalid_argument(
                "tool arguments must be a JSON object (or omitted/null)",
            ))
        }
    };

    if name == "browser_wait_for" {
        let has_time_ms = args.iter().any(|(k, _)| k == "time_ms");
        if !has_time_ms {
            if let Some(seconds) = args
                .iter()
                .find(|(k, _)| k == "time")
                .and_then(|(_, v)| v.as_f64())
            {
                args.retain(|(k, _)| k != "time");
                args.push(field("time_ms", JsonValue::num_f64(seconds * 1000.0)));
            }
        }
    }

    let arg_obj = JsonValue::obj(args);
    match pool.execute(op, &arg_obj) {
        Ok(val) => format_tool_success_result(name, &val),
        Err(err) => format_tool_error_result(&err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless_pool::PoolError;
    use std::collections::BTreeSet;

    #[test]
    fn catalog_has_exact_31_tools_and_valid_schemas_annotations() {
        let tools = tool_definitions();
        assert_eq!(tools.len(), 31);
        let names: Vec<&str> = tools
            .iter()
            .filter_map(|t| t.get("name")?.as_str())
            .collect();
        let unique: BTreeSet<&&str> = names.iter().collect();
        assert_eq!(unique.len(), 31);
        assert_eq!(names[0], "browser_session_create");
        assert_eq!(names[27], "browser_capabilities");
        assert_eq!(names[28], "browser_fill");
        assert_eq!(names[29], "browser_type");
        assert_eq!(names[30], "browser_input_value");
        assert_eq!(tool_name_to_op("browser_fill"), Some("fill"));
        assert_eq!(tool_name_to_op("browser_type"), Some("type"));
        assert_eq!(tool_name_to_op("browser_input_value"), Some("input_value"));
        assert!(unsupported_tool_result("browser_fill").is_none());
        assert!(unsupported_tool_result("browser_type").is_none());
        for forbidden in [
            "browser_evaluate",
            "browser_press_key",
            "browser_select_option",
            "browser_hover",
            "browser_drag",
            "browser_handle_dialog",
        ] {
            assert!(
                !names.contains(&forbidden),
                "{forbidden} must not be advertised"
            );
            assert_eq!(tool_name_to_op(forbidden), None);
            let result =
                unsupported_tool_result(forbidden).expect("honest unsupported explanation");
            assert_eq!(
                result.get("isError").and_then(JsonValue::as_bool),
                Some(true)
            );
        }
        for tool in &tools {
            let schema = tool.get("inputSchema").unwrap();
            assert_eq!(
                schema.get("type").and_then(JsonValue::as_str),
                Some("object")
            );
            assert_eq!(
                schema
                    .get("additionalProperties")
                    .and_then(JsonValue::as_bool),
                Some(false)
            );
            let props = schema
                .get("properties")
                .and_then(JsonValue::as_object)
                .unwrap();
            for req in schema
                .get("required")
                .and_then(JsonValue::as_array)
                .unwrap()
            {
                let req = req.as_str().unwrap();
                assert!(
                    props.iter().any(|(k, _)| k == req),
                    "missing required property {req}"
                );
            }
            assert_eq!(
                tool.get("outputSchema")
                    .and_then(|s| s.get("type"))
                    .and_then(JsonValue::as_str),
                Some("object")
            );
            let ann = tool.get("annotations").unwrap();
            assert!(ann.get("title").and_then(JsonValue::as_str).is_some());
            for key in [
                "readOnlyHint",
                "destructiveHint",
                "idempotentHint",
                "openWorldHint",
            ] {
                assert!(ann.get(key).and_then(JsonValue::as_bool).is_some(), "{key}");
            }
        }
        assert_eq!(tool_name_to_op("browser_navigate_back"), Some("back"));
        assert_eq!(tool_name_to_op("browser_resize"), Some("viewport"));
        assert_eq!(tool_name_to_op("browser_wait_for"), Some("wait"));
        let listed_again: Vec<String> = tool_definitions()
            .iter()
            .map(|t| t.get("name").unwrap().as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            names,
            listed_again.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn screenshot_success_splits_base64_image_from_structured_metadata() {
        let val = JsonValue::obj(vec![
            field("data_base64", JsonValue::str("iVBORw0KGgo=")),
            field("width", JsonValue::num_u64(800)),
            field("height", JsonValue::num_u64(600)),
            field("sha256", JsonValue::str("abc")),
        ]);
        let out = format_tool_success_result("browser_screenshot", &val);
        assert_eq!(out.get("isError").and_then(JsonValue::as_bool), Some(false));
        let blocks = out.get("content").and_then(JsonValue::as_array).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(
            blocks[0].get("type").and_then(JsonValue::as_str),
            Some("image")
        );
        assert_eq!(
            blocks[0].get("mimeType").and_then(JsonValue::as_str),
            Some("image/png")
        );
        assert_eq!(
            blocks[0].get("data").and_then(JsonValue::as_str),
            Some("iVBORw0KGgo=")
        );
        assert_eq!(
            blocks[1].get("type").and_then(JsonValue::as_str),
            Some("text")
        );
        let sc = out.get("structuredContent").unwrap();
        assert!(sc.is_object());
        assert!(sc.get("data_base64").is_none());
        assert_eq!(sc.get("width").and_then(JsonValue::as_u64), Some(800));
        assert_eq!(
            sc.get("image_content_included")
                .and_then(JsonValue::as_bool),
            Some(true)
        );

        let non_obj = format_tool_success_result("browser_session_info", &JsonValue::str("ok"));
        assert!(non_obj.get("structuredContent").unwrap().is_object());
    }

    #[test]
    fn error_and_unsupported_results_are_tool_errors_with_hints() {
        let err = PoolError::new("stale_snapshot", "old ref").with_hint("take a fresh snapshot");
        let out = format_tool_error_result(&err);
        assert_eq!(out.get("isError").and_then(JsonValue::as_bool), Some(true));
        let text = out.get("content").unwrap().as_array().unwrap()[0]
            .get("text")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(text.contains("stale_snapshot") && text.contains("fresh snapshot"));
        assert!(out.get("structuredContent").unwrap().get("error").is_some());

        let eval = unsupported_tool_result("browser_evaluate").unwrap();
        assert_eq!(eval.get("isError").and_then(JsonValue::as_bool), Some(true));
        let eval_text = eval.get("content").unwrap().as_array().unwrap()[0]
            .get("text")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(eval_text.contains("JavaScript") && eval_text.contains("browser_extract"));
        let key_text = unsupported_tool_result("browser_press_key")
            .unwrap()
            .get("content")
            .unwrap()
            .as_array()
            .unwrap()[0]
            .get("text")
            .unwrap()
            .as_str()
            .unwrap()
            .to_string();
        assert!(key_text.contains("keyboard"));
        assert!(unsupported_tool_result("browser_fill").is_none());
        assert!(unsupported_tool_result("browser_totally_unknown").is_none());
    }

    #[test]
    fn call_tool_via_pool_real_pool_capabilities_and_error_paths() {
        let pool = HeadlessPool::new();
        let cap = call_tool_via_pool(&pool, "browser_capabilities", &JsonValue::Null);
        assert_eq!(cap.get("isError").and_then(JsonValue::as_bool), Some(false));
        assert_eq!(
            cap.get("structuredContent")
                .and_then(|v| v.get("javascript_supported"))
                .and_then(JsonValue::as_bool),
            Some(false)
        );

        let real_list = call_tool_via_pool(&pool, "browser_session_list", &JsonValue::obj(vec![]));
        assert_eq!(
            real_list.get("isError").and_then(JsonValue::as_bool),
            Some(false)
        );

        let real_err = call_tool_via_pool(
            &pool,
            "browser_session_info",
            &JsonValue::obj(vec![field(
                "session_id",
                JsonValue::str("s-does-not-exist"),
            )]),
        );
        assert_eq!(
            real_err.get("isError").and_then(JsonValue::as_bool),
            Some(true)
        );
        assert!(real_err
            .get("structuredContent")
            .unwrap()
            .get("error")
            .is_some());

        let unknown = call_tool_via_pool(&pool, "made_up_tool", &JsonValue::obj(vec![]));
        assert_eq!(
            unknown.get("isError").and_then(JsonValue::as_bool),
            Some(true)
        );
        assert!(unknown.get("content").unwrap().as_array().unwrap()[0]
            .get("text")
            .unwrap()
            .as_str()
            .unwrap()
            .contains("tool_not_found"));

        let bad_args = call_tool_via_pool(&pool, "browser_capabilities", &JsonValue::num_i64(7));
        assert_eq!(
            bad_args.get("isError").and_then(JsonValue::as_bool),
            Some(true)
        );
    }

    #[test]
    fn static_resources_and_prompts_work_and_unknowns_fail_cleanly() {
        let pool = HeadlessPool::new();
        for uri in ["aiweb://capabilities", "aiweb://boundary"] {
            let r = read_resource(&pool, uri).unwrap();
            assert!(r.get("contents").unwrap().as_array().unwrap()[0]
                .get("text")
                .is_some());
        }
        assert_eq!(
            read_resource(&pool, "aiweb://nope").unwrap_err().code,
            "not_found"
        );
        assert_eq!(
            read_resource_static_fallback("aiweb://nope")
                .unwrap_err()
                .code,
            "not_found"
        );
        assert_eq!(resource_definitions().len(), 3);
        assert!(!resource_template_definitions().is_empty());

        assert_eq!(prompt_definitions().len(), 3);
        let p = get_prompt(
            "browse_and_extract",
            &JsonValue::obj(vec![field("url", JsonValue::str("http://127.0.0.1:1/"))]),
        )
        .unwrap();
        let msg = p.get("messages").unwrap().as_array().unwrap()[0]
            .get("content")
            .unwrap()
            .get("text")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(msg.contains("http://127.0.0.1:1/") && msg.contains("browser_snapshot"));
        for name in ["ref_safe_browsing_workflow", "human_handoff_workflow"] {
            assert!(get_prompt(name, &JsonValue::obj(vec![])).is_ok());
        }
        assert_eq!(
            get_prompt("nope", &JsonValue::obj(vec![]))
                .unwrap_err()
                .code,
            "invalid_argument"
        );
        assert!(get_prompt("browse_and_extract", &JsonValue::obj(vec![])).is_err());
    }
}
