//! Phase 10 有头 GUI 模式契约（纯 std 夹具展示层）。
//!
//! 边界声明：本二进制是本地桌面窗口的**夹具展示层**，与无头浏览器内核彻底隔离；
//! 不依赖 `aiweb-core`，不共享进程或会话状态，不监听网络，不是真实浏览器 /
//! DOM / JS / 布局 / 渲染 / OS 沙箱 / 网络安全验收证据。
//!
//! Boundary: standalone headed desktop fixture presentation layer. It is NOT a
//! browser, NOT a headless kernel, NOT DOM/JS/layout/render/OS sandbox or any
//! security acceptance artifact; zero third-party crates, zero kernel dependency.

pub const MODE_ID: &str = "headed_gui";
pub const BINARY: &str = "aiweb-headed";
pub const CONTRACT_VERSION: &str = "1.0.0";
pub const BOUNDARY: &str = "HEADED_GUI_FIXTURE_ONLY_NOT_BROWSER_NOT_HEADLESS_KERNEL";
pub const MODE_BANNER: &str =
    "HEADED GUI MODE (fixture) | NOT headless kernel | NOT browser/DOM/JS/sandbox";
pub const HEADLESS_MODE_REFUSED: &str = "headless_mode_refused";
pub const UNKNOWN_SCENARIO: &str = "unknown_scenario";
pub const PLATFORM_UNSUPPORTED: &str = "headed_gui_platform_unsupported";
pub const INVALID_ARGUMENTS: &str = "invalid_arguments";

/// 固定顺序的 8 个展示场景 ID；与 `model::SCENARIOS` 一一对应。
const SCENARIO_IDS: [&str; 8] = [
    "origin-isolation",
    "ssrf-guard",
    "credential-broker",
    "resource-limits",
    "network-broker",
    "sandbox-admission",
    "handoff",
    "page-ownership",
];

const ERROR_CODES: [&str; 4] = [
    HEADLESS_MODE_REFUSED,
    UNKNOWN_SCENARIO,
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
            "\"mode\":{mode},\"binary\":{binary},",
            "\"contract_version\":{version},\"boundary\":{boundary},",
            "\"kernel_isolation\":{{",
            "\"depends_on_headless_kernel\":false,",
            "\"shares_process\":false,",
            "\"shares_session_state\":false,",
            "\"network_listener\":false,",
            "\"separate_binary\":true}},",
            "\"launch_commands\":{{",
            "\"headed\":\"cargo run -p aiweb-headed\",",
            "\"headless_fixture_console\":\"cargo run -p aiweb-console\",",
            "\"headless_cli\":\"cargo run -p aiwebctl\"}},",
            "\"scenarios\":{scenarios},",
            "\"error_codes\":{errors}}}"
        ),
        mode = quoted(MODE_ID),
        binary = quoted(BINARY),
        version = quoted(CONTRACT_VERSION),
        boundary = quoted(BOUNDARY),
        scenarios = quoted_array(&SCENARIO_IDS),
        errors = quoted_array(&ERROR_CODES),
    )
}

#[cfg(test)]
mod unit_contract_constants {
    use super::*;

    #[test]
    fn unit_contract_mode_and_boundary_constants() {
        assert_eq!(MODE_ID, "headed_gui");
        assert_eq!(BINARY, "aiweb-headed");
        assert_eq!(CONTRACT_VERSION, "1.0.0");
        assert_eq!(
            BOUNDARY,
            "HEADED_GUI_FIXTURE_ONLY_NOT_BROWSER_NOT_HEADLESS_KERNEL"
        );
        assert_eq!(
            MODE_BANNER,
            "HEADED GUI MODE (fixture) | NOT headless kernel | NOT browser/DOM/JS/sandbox"
        );
    }

    #[test]
    fn unit_contract_error_code_constants() {
        assert_eq!(HEADLESS_MODE_REFUSED, "headless_mode_refused");
        assert_eq!(UNKNOWN_SCENARIO, "unknown_scenario");
        assert_eq!(PLATFORM_UNSUPPORTED, "headed_gui_platform_unsupported");
        assert_eq!(INVALID_ARGUMENTS, "invalid_arguments");
    }

    #[test]
    fn unit_contract_launch_json_deterministic_and_single_line() {
        let first = launch_contract_json();
        let second = launch_contract_json();
        assert_eq!(first, second);
        assert!(!first.contains('\n') && !first.contains('\r'));
        assert!(first.starts_with('{') && first.ends_with('}'));
        assert!(first.contains("\"fixture_only\":true"));
        assert!(first.contains("\"acceptance\":\"fixture_only\""));
        assert!(first.contains("\"depends_on_headless_kernel\":false"));
        assert!(first.contains("\"separate_binary\":true"));
        assert_eq!(first.matches("\"scenarios\":[").count(), 1);
        assert_eq!(first.matches("\"error_codes\":[").count(), 1);
    }

    #[test]
    fn unit_contract_json_escape_controls_and_unicode() {
        assert_eq!(json_escape("a\"b\\c\n\t\r"), "a\\\"b\\\\c\\n\\t\\r");
        assert_eq!(json_escape("\u{0001}\u{001f}"), "\\u0001\\u001f");
        assert_eq!(json_escape("中文\u{1F600}"), "中文\u{1F600}");
    }
}
