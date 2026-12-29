//! P10-01 有头 GUI 启动契约与 CLI 红测（纯 std 夹具展示层）。
//!
//! 边界声明：只检查本地桌面窗口夹具的契约字符串、CLI 解析与进程内会话模型；
//! **不是**浏览器 / 无头浏览器 / DOM / JS / 沙箱 / 安全验收证据。
//! 与无头内核零依赖、零共享进程、零共享会话状态、零网络监听。

#[path = "../src/main.rs"]
mod app;

use app::{contract, model, parse_cli, run_cli, win32, Mode};

fn argv(items: &[&str]) -> Vec<String> {
    std::iter::once("aiweb-headed")
        .chain(items.iter().copied())
        .map(String::from)
        .collect()
}

fn json_field(body: &str, field: &str) -> String {
    let prefix = format!("\"{field}\":");
    let start = body
        .find(&prefix)
        .unwrap_or_else(|| panic!("missing {field} in {body}"));
    let rest = &body[start + prefix.len()..];
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped
            .find('"')
            .unwrap_or_else(|| panic!("unterminated {field}"));
        stripped[..end].to_string()
    } else {
        let end = rest.find([',', '}', ']']).unwrap_or(rest.len());
        rest[..end].to_string()
    }
}

#[test]
fn red_p10_01_kernel_isolation_fields() {
    let body = contract::launch_contract_json();
    assert_eq!(json_field(&body, "fixture_only"), "true");
    assert_eq!(json_field(&body, "acceptance"), "fixture_only");
    assert_eq!(json_field(&body, "mode"), "headed_gui");
    assert_eq!(json_field(&body, "binary"), "aiweb-headed");
    assert_eq!(json_field(&body, "contract_version"), "1.0.0");
    assert_eq!(
        json_field(&body, "boundary"),
        "HEADED_GUI_FIXTURE_ONLY_NOT_BROWSER_NOT_HEADLESS_KERNEL"
    );
    let isolation = body
        .split("\"kernel_isolation\":")
        .nth(1)
        .expect("kernel_isolation")
        .split("\"launch_commands\":")
        .next()
        .expect("kernel_isolation end");
    for field in [
        "\"depends_on_headless_kernel\":false",
        "\"shares_process\":false",
        "\"shares_session_state\":false",
        "\"network_listener\":false",
        "\"separate_binary\":true",
    ] {
        assert!(isolation.contains(field), "missing {field} in {isolation}");
    }
}

#[test]
fn red_p10_01_launch_commands() {
    let body = contract::launch_contract_json();
    let commands = body
        .split("\"launch_commands\":")
        .nth(1)
        .expect("launch_commands")
        .split("\"scenarios\":")
        .next()
        .expect("launch_commands end");
    for needle in [
        "\"headed\":\"cargo run -p aiweb-headed\"",
        "\"headless_fixture_console\":\"cargo run -p aiweb-console\"",
        "\"headless_cli\":\"cargo run -p aiwebctl\"",
    ] {
        assert!(commands.contains(needle), "missing {needle}");
    }
}

#[test]
fn red_p10_01_scenarios_and_error_codes() {
    let body = contract::launch_contract_json();
    assert!(!body.contains('\n') && !body.contains('\r'));
    assert_eq!(body, contract::launch_contract_json());
    let scenarios = body
        .split("\"scenarios\":")
        .nth(1)
        .expect("scenarios")
        .split("\"error_codes\":")
        .next()
        .expect("scenarios end");
    let expected = [
        "origin-isolation",
        "ssrf-guard",
        "credential-broker",
        "resource-limits",
        "network-broker",
        "sandbox-admission",
        "handoff",
        "page-ownership",
    ];
    for id in expected {
        assert!(scenarios.contains(&format!("\"{id}\"")), "missing {id}");
    }
    assert_eq!(scenarios.matches("\",\"").count() + 1, 8);
    for code in [
        "headless_mode_refused",
        "unknown_scenario",
        "headed_gui_platform_unsupported",
    ] {
        assert!(
            body.contains(&format!("\"{code}\"")),
            "missing error code {code}"
        );
    }
}

#[test]
fn red_p10_01_cli_headed_and_probe_parse() {
    let cli = parse_cli(&argv(&["--mode", "headed", "--probe"])).expect("parse");
    assert_eq!(cli.mode, Mode::Headed);
    assert!(cli.probe);
    assert!(!cli.help);
    let cli = parse_cli(&argv(&["--scenario", "handoff"])).expect("scenario");
    assert_eq!(cli.mode, Mode::Headed);
    assert_eq!(cli.scenario.as_deref(), Some("handoff"));
    assert_eq!(run_cli(&argv(&["--help"])), 0);
    assert_eq!(run_cli(&argv(&["--probe"])), 0);
}

#[test]
fn red_p10_01_cli_refuses_headless_even_with_probe() {
    let cli = parse_cli(&argv(&["--mode", "headless", "--probe"])).expect("parse");
    assert_eq!(cli.mode, Mode::Headless);
    assert_eq!(run_cli(&argv(&["--mode", "headless"])), 2);
    assert_eq!(run_cli(&argv(&["--mode", "headless", "--probe"])), 2);
    assert_eq!(run_cli(&argv(&["--mode", "headless", "--help"])), 2);
}

#[test]
fn red_p10_01_cli_unknown_scenario_rejected() {
    assert_eq!(
        model::HeadedSession::new(Some("bad-id")).err(),
        Some(contract::UNKNOWN_SCENARIO)
    );
    assert_eq!(run_cli(&argv(&["--scenario", "bad-id"])), 2);
    assert_eq!(
        parse_cli(&argv(&["--nope"])).err().map(|(c, _)| c),
        Some(contract::INVALID_ARGUMENTS)
    );
    assert_eq!(
        parse_cli(&argv(&["--mode"])).err().map(|(c, _)| c),
        Some(contract::INVALID_ARGUMENTS)
    );
}

#[test]
fn red_p10_01_banner_excludes_headless_kernel_and_browser() {
    let banner = contract::MODE_BANNER;
    assert!(banner.contains("HEADED GUI MODE (fixture)"));
    assert!(banner.contains("NOT headless kernel"));
    assert!(banner.contains("NOT browser/DOM/JS/sandbox"));
    let session = model::HeadedSession::new(None).expect("default");
    assert_eq!(session.mode_banner(), banner);
    assert_eq!(session.viewport_lines()[0], banner);
    assert!(!banner.contains("headless kernel acceptance"));
}

#[test]
fn red_p10_01_step_boundary_and_run_all() {
    let mut session = model::HeadedSession::new(Some("origin-isolation")).expect("known");
    let first = session.run_step().expect("step 1");
    assert!(first.starts_with("[run 1] origin-isolation step 1/3"));
    assert_eq!(session.run_all(), 2);
    assert_eq!(session.step_index(), 3);
    assert_eq!(session.run_count(), 3);
    assert_eq!(session.run_step(), None);
    assert_eq!(session.run_all(), 0);
    assert_eq!(session.log_lines().len(), 3);
}

#[test]
fn red_p10_01_log_bounded_at_64_entries() {
    let mut session = model::HeadedSession::new(None).expect("default");
    for _ in 0..30 {
        assert_eq!(session.run_all(), 3);
        assert!(session.select_scenario(0));
    }
    assert_eq!(session.run_count(), 90);
    assert_eq!(session.log_len(), model::MAX_LOG_ENTRIES);
    assert_eq!(session.log_len(), 64);
    assert!(session.log_lines()[0].contains("[run 27]"));
    assert!(session.log_lines()[63].contains("[run 90]"));
}

#[test]
fn red_p10_01_select_scenario_resets_step_and_rejects_out_of_range() {
    let mut session = model::HeadedSession::new(None).expect("default");
    assert_eq!(session.run_all(), 3);
    assert!(!session.select_scenario(8));
    assert_eq!(session.step_index(), 3);
    assert!(session.select_scenario(2));
    assert_eq!(session.scenario_id(), "credential-broker");
    assert_eq!(session.step_index(), 0);
    assert!(!session.select_scenario_by_id("no-such-id"));
    assert!(session.select_scenario_by_id("page-ownership"));
    assert_eq!(session.scenario_id(), "page-ownership");
    assert_eq!(session.step_index(), 0);
}

#[test]
fn red_p10_01_utf16_encoding_ascii_and_surrogate_pairs() {
    assert_eq!(win32::to_wide("ABCD"), vec![65, 66, 67, 68, 0]);
    assert_eq!(win32::to_wide(""), vec![0]);
    let wide = win32::to_wide("中\u{1F4A9}");
    assert_eq!(wide, vec![0x4E2D, 0xD83D, 0xDCA9, 0]);
    assert_eq!(wide.len(), 4);
}

#[test]
fn red_p10_01_json_escape_deterministic() {
    assert_eq!(contract::json_escape("a\"b\\c"), "a\\\"b\\\\c");
    assert_eq!(contract::json_escape("\n\r\t"), "\\n\\r\\t");
    assert_eq!(contract::json_escape("\u{0000}\u{001f}"), "\\u0000\\u001f");
}
