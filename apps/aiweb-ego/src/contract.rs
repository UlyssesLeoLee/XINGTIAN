//! Phase 11 Ego 对标功能 + 美式卡通真 3D：独立有头桌面二进制契约。
//!
//! 边界声明：本二进制只提供确定性进程内夹具语义参照与纯软件 3D 卡通展示层，
//! 不依赖 `aiweb-core`，不共享进程或会话状态，不监听网络，不写审计文件；
//! 绝不宣称与 ego(lite) 功能对等、协议一致、浏览器兼容、DOM/JS/布局/渲染引擎
//! 或安全验收。

pub const MODE_ID: &str = "ego_cartoon_3d";
pub const BINARY: &str = "aiweb-ego";
pub const CONTRACT_VERSION: &str = "1.0.0";
pub const STYLE_ID: &str = "american_cartoon_true_3d";
pub const BOUNDARY: &str = concat!(
    "EGO_SEMANTIC_REFERENCE_FIXTURE_ONLY_NOT_BROWSER_NOT_HEADLESS_KERNEL",
    "_NOT_SECURITY_ACCEPTANCE_NOT_DURABLE_AUDIT_EVIDENCE",
    "_NOT_EGO_EQUIVALENCE_OR_COMPATIBILITY"
);
pub const MODE_BANNER: &str = concat!(
    "EGO-STYLE CARTOON 3D (fixture) | NOT headless kernel | NOT browser/DOM/JS/sandbox",
    " | NOT security acceptance | NOT durable audit evidence | NOT ego equivalence/compatibility"
);
pub const BENCHMARK_REFERENCE: &str =
    "ego(lite) public semantics (research only, NOT compatibility/equivalence)";
/// 显式边界声明：既非安全验收，也非持久化审计证据，更非 ego 对等/兼容。
pub const DISCLAIMERS: [&str; 3] = [
    "NOT security acceptance",
    "NOT durable audit evidence",
    "NOT ego equivalence/compatibility",
];

pub const HEADLESS_MODE_REFUSED: &str = "headless_mode_refused";
pub const UNKNOWN_SPACE: &str = "unknown_space";
pub const PLATFORM_UNSUPPORTED: &str = "headed_gui_platform_unsupported";
pub const INVALID_ARGUMENTS: &str = "invalid_arguments";

/// 与 `ego::SPACE_IDS` 一一对应的 4 个确定性 Space ID。
pub const SPACE_IDS: [&str; 4] = ["space-alpha", "space-beta", "space-gamma", "space-delta"];

/// 只作进程内语义参照的公开条目（不表示功能对等或兼容）。
pub const EGO_SEMANTICS: [&str; 7] = [
    "space",
    "snapshot",
    "handoff",
    "take_over",
    "page_ownership",
    "context_budget",
    "experience",
];

const ERROR_CODES: [&str; 4] = [
    HEADLESS_MODE_REFUSED,
    UNKNOWN_SPACE,
    PLATFORM_UNSUPPORTED,
    INVALID_ARGUMENTS,
];

/// 纯 std JSON 字符串转义：引号、反斜杠及所有控制字符。
pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn quoted(input: &str) -> String {
    format!("\"{}\"", json_escape(input))
}

fn quoted_array(items: &[&str]) -> String {
    let parts: Vec<String> = items.iter().map(|item| quoted(item)).collect();
    format!("[{}]", parts.join(","))
}

/// 确定性的单行启动契约 JSON；不含时钟、随机数、文件系统或网络访问。
pub fn launch_contract_json() -> String {
    format!(
        concat!(
            "{{\"fixture_only\":true,\"acceptance\":\"fixture_only\",",
            "\"style\":{style},\"benchmark_reference\":{benchmark},",
            "\"mode\":{mode},\"binary\":{binary},",
            "\"contract_version\":{version},\"boundary\":{boundary},",
            "\"disclaimers\":{disclaimers},",
            "\"kernel_isolation\":{{",
            "\"depends_on_headless_kernel\":false,",
            "\"shares_process\":false,",
            "\"shares_session_state\":false,",
            "\"network_listener\":false,",
            "\"separate_binary\":true}},",
            "\"launch_commands\":{{",
            "\"headed_ego\":\"cargo run -p aiweb-ego\",",
            "\"headed_fixture\":\"cargo run -p aiweb-headed\",",
            "\"headless_fixture_console\":\"cargo run -p aiweb-console\",",
            "\"headless_cli\":\"cargo run -p aiwebctl\"}},",
            "\"spaces\":{spaces},",
            "\"ego_semantics\":{semantics},",
            "\"error_codes\":{errors}}}"
        ),
        style = quoted(STYLE_ID),
        benchmark = quoted(BENCHMARK_REFERENCE),
        mode = quoted(MODE_ID),
        binary = quoted(BINARY),
        version = quoted(CONTRACT_VERSION),
        boundary = quoted(BOUNDARY),
        disclaimers = quoted_array(&DISCLAIMERS),
        spaces = quoted_array(&SPACE_IDS),
        semantics = quoted_array(&EGO_SEMANTICS),
        errors = quoted_array(&ERROR_CODES),
    )
}

#[cfg(test)]
mod unit_contract {
    use super::*;

    #[test]
    fn unit_contract_constants_exact() {
        assert_eq!(MODE_ID, "ego_cartoon_3d");
        assert_eq!(BINARY, "aiweb-ego");
        assert_eq!(CONTRACT_VERSION, "1.0.0");
        assert_eq!(STYLE_ID, "american_cartoon_true_3d");
        assert_eq!(
            BOUNDARY,
            "EGO_SEMANTIC_REFERENCE_FIXTURE_ONLY_NOT_BROWSER_NOT_HEADLESS_KERNEL_NOT_SECURITY_ACCEPTANCE_NOT_DURABLE_AUDIT_EVIDENCE_NOT_EGO_EQUIVALENCE_OR_COMPATIBILITY"
        );
        assert_eq!(
            MODE_BANNER,
            "EGO-STYLE CARTOON 3D (fixture) | NOT headless kernel | NOT browser/DOM/JS/sandbox | NOT security acceptance | NOT durable audit evidence | NOT ego equivalence/compatibility"
        );
        for disclaimer in DISCLAIMERS {
            assert!(MODE_BANNER.contains(disclaimer), "missing {disclaimer}");
            assert!(BOUNDARY.contains(
                &disclaimer
                    .replace(' ', "_")
                    .replace('/', "_OR_")
                    .to_ascii_uppercase()
            ));
        }
        assert_eq!(HEADLESS_MODE_REFUSED, "headless_mode_refused");
        assert_eq!(UNKNOWN_SPACE, "unknown_space");
        assert_eq!(PLATFORM_UNSUPPORTED, "headed_gui_platform_unsupported");
        assert_eq!(INVALID_ARGUMENTS, "invalid_arguments");
    }

    #[test]
    fn unit_contract_json_deterministic_single_line_and_fields() {
        let first = launch_contract_json();
        assert_eq!(first, launch_contract_json());
        assert!(!first.contains('\n') && !first.contains('\r'));
        assert!(first.starts_with('{') && first.ends_with('}'));
        for needle in [
            "\"fixture_only\":true",
            "\"acceptance\":\"fixture_only\"",
            "\"style\":\"american_cartoon_true_3d\"",
            "\"benchmark_reference\":\"ego(lite) public semantics (research only, NOT compatibility/equivalence)\"",
            "\"disclaimers\":[\"NOT security acceptance\",\"NOT durable audit evidence\",\"NOT ego equivalence/compatibility\"]",
            "\"depends_on_headless_kernel\":false",
            "\"shares_process\":false",
            "\"shares_session_state\":false",
            "\"network_listener\":false",
            "\"separate_binary\":true",
            "\"headed_ego\":\"cargo run -p aiweb-ego\"",
            "\"headed_fixture\":\"cargo run -p aiweb-headed\"",
            "\"headless_fixture_console\":\"cargo run -p aiweb-console\"",
            "\"headless_cli\":\"cargo run -p aiwebctl\"",
        ] {
            assert!(first.contains(needle), "missing {needle}");
        }
        let spaces = first
            .split("\"spaces\":")
            .nth(1)
            .expect("spaces")
            .split("\"ego_semantics\":")
            .next()
            .expect("spaces end");
        assert_eq!(
            spaces.trim_end_matches(','),
            "[\"space-alpha\",\"space-beta\",\"space-gamma\",\"space-delta\"]"
        );
        for semantic in [
            "space",
            "snapshot",
            "handoff",
            "take_over",
            "page_ownership",
            "context_budget",
            "experience",
        ] {
            assert!(
                first.contains(&format!("\"{semantic}\"")),
                "missing {semantic}"
            );
        }
        for code in ERROR_CODES {
            assert!(first.contains(&format!("\"{code}\"")), "missing {code}");
        }
    }

    #[test]
    fn unit_contract_json_escape_controls_unicode_and_quotes() {
        assert_eq!(json_escape("a\"b\\c\n\t\r"), "a\\\"b\\\\c\\n\\t\\r");
        assert_eq!(
            json_escape("\u{0000}\u{0008}\u{000C}\u{001f}"),
            "\\u0000\\b\\f\\u001f"
        );
        assert_eq!(json_escape("中文\u{1F600}"), "中文\u{1F600}");
    }
}
