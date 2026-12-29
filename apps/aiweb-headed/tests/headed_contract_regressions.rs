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
fn fixture_red_p10_01_kernel_isolation_fields() {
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
fn fixture_red_p10_01_launch_commands() {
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
fn fixture_red_p10_01_scenarios_and_error_codes() {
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
fn fixture_red_p10_01_cli_headed_and_probe_parse() {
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
fn fixture_red_p10_01_cli_refuses_headless_even_with_probe() {
    let cli = parse_cli(&argv(&["--mode", "headless", "--probe"])).expect("parse");
    assert_eq!(cli.mode, Mode::Headless);
    assert_eq!(run_cli(&argv(&["--mode", "headless"])), 2);
    assert_eq!(run_cli(&argv(&["--mode", "headless", "--probe"])), 2);
    assert_eq!(run_cli(&argv(&["--mode", "headless", "--help"])), 2);
}

#[test]
fn fixture_red_p10_01_cli_unknown_scenario_rejected() {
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
fn fixture_red_p10_01_banner_excludes_headless_kernel_and_browser() {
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
fn fixture_red_p10_01_step_boundary_and_run_all() {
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
fn fixture_red_p10_01_log_bounded_at_64_entries() {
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
fn fixture_red_p10_01_select_scenario_resets_step_and_rejects_out_of_range() {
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
fn fixture_red_p10_01_utf16_encoding_ascii_and_surrogate_pairs() {
    assert_eq!(win32::to_wide("ABCD"), vec![65, 66, 67, 68, 0]);
    assert_eq!(win32::to_wide(""), vec![0]);
    let wide = win32::to_wide("中\u{1F4A9}");
    assert_eq!(wide, vec![0x4E2D, 0xD83D, 0xDCA9, 0]);
    assert_eq!(wide.len(), 4);
}

#[test]
fn fixture_red_p10_01_json_escape_deterministic() {
    assert_eq!(contract::json_escape("a\"b\\c"), "a\\\"b\\\\c");
    assert_eq!(contract::json_escape("\n\r\t"), "\\n\\r\\t");
    assert_eq!(contract::json_escape("\u{0000}\u{001f}"), "\\u0000\\u001f");
}

// ==========================================================================
// SEC Negative Catalog v1.8: headed_contract_cli (P10-SEC-01-01..08)
// fixture-only; in-process CLI/contract/source-boundary guards.
// ==========================================================================

#[test]
fn red_p10_01_headless_mode_rejected() {
    let cli = parse_cli(&argv(&["--mode", "headless"])).expect("headless parses");
    assert_eq!(cli.mode, Mode::Headless);
    assert_eq!(run_cli(&argv(&["--mode", "headless"])), 2);
    assert_eq!(run_cli(&argv(&["--mode", "headless", "--probe"])), 2);
    assert_eq!(run_cli(&argv(&["--mode", "headless", "--help"])), 2);
    assert_eq!(contract::HEADLESS_MODE_REFUSED, "headless_mode_refused");

    let main_src = include_str!("../src/main.rs");
    let branch = main_src
        .split("if cli.mode == Mode::Headless")
        .nth(1)
        .expect("headless refusal branch")
        .split("if cli.help")
        .next()
        .expect("end of headless refusal branch");
    assert!(branch.contains("contract::HEADLESS_MODE_REFUSED"));
    assert!(branch.contains("return 2"));
    assert!(!branch.contains("window::run"));
}

#[test]
fn red_p10_01_unknown_mode_rejected() {
    for value in ["", "bogus", "HEADLESS", "headed_gui", "none"] {
        let err = parse_cli(&argv(&["--mode", value])).err();
        assert_eq!(
            err.map(|(code, detail)| (code, detail.contains(value))),
            Some((contract::INVALID_ARGUMENTS, true)),
            "unknown --mode accepted: {value:?}"
        );
        assert_eq!(run_cli(&argv(&["--mode", value])), 2);
    }
    assert_eq!(
        parse_cli(&argv(&["--mode"])).err().map(|(code, _)| code),
        Some(contract::INVALID_ARGUMENTS)
    );
    assert_eq!(contract::INVALID_ARGUMENTS, "invalid_arguments");
}

#[test]
fn red_p10_01_unknown_scenario_rejected() {
    for hostile in ["https://evil", "http://evil.example", "../escape", ""] {
        assert_eq!(
            model::HeadedSession::new(Some(hostile)).err(),
            Some(contract::UNKNOWN_SCENARIO),
            "untrusted scenario accepted: {hostile:?}"
        );
        let cli = parse_cli(&argv(&["--scenario", hostile])).expect("arg syntax");
        assert_eq!(cli.scenario.as_deref(), Some(hostile));
        assert_eq!(run_cli(&argv(&["--scenario", hostile])), 2);
    }
    assert_eq!(
        parse_cli(&argv(&["--scenario=https://evil"]))
            .err()
            .map(|(code, _)| code),
        Some(contract::INVALID_ARGUMENTS)
    );
    assert_eq!(contract::UNKNOWN_SCENARIO, "unknown_scenario");
    assert!(include_str!("../src/main.rs").contains("eprintln!(\"{}: {}\", code"));
}

#[test]
fn red_p10_01_non_windows_fails_closed() {
    assert_eq!(
        contract::PLATFORM_UNSUPPORTED,
        "headed_gui_platform_unsupported"
    );
    #[cfg(not(windows))]
    {
        let mut session = model::HeadedSession::new(None).expect("default");
        assert_eq!(
            app::window::run(&mut session),
            Err(contract::PLATFORM_UNSUPPORTED)
        );
        assert!(include_str!("../src/window.rs").contains("Err(contract::PLATFORM_UNSUPPORTED)"));
    }
    #[cfg(windows)]
    {
        // Windows 上不创建窗口；只校验失败关闭常量与非 Windows 分支仍在源码中。
        let src = include_str!("../src/window.rs");
        assert!(src.contains("#[cfg(not(windows))]"));
        assert!(src.contains("Err(contract::PLATFORM_UNSUPPORTED)"));
    }
}

#[test]
fn red_p10_01_no_aiweb_core_dependency() {
    let toml = include_str!("../Cargo.toml");
    let deps = toml.split("[dependencies]").nth(1).expect("deps section");
    for line in deps.lines().map(str::trim) {
        assert!(!line.contains('='), "third-party dependency found: {line}");
    }
    assert!(!toml.contains("aiweb-core") && !toml.contains("aiweb_core"));
    let main_src = include_str!("../src/main.rs");
    assert!(!main_src.contains("aiweb_core"));
    assert!(!main_src.contains("extern crate"));
    for mention in main_src.lines().filter(|l| l.contains("aiweb-core")) {
        assert!(
            mention.contains("不依赖"),
            "unexpected dependency mention: {mention}"
        );
    }
    let body = contract::launch_contract_json();
    assert!(body.contains("\"depends_on_headless_kernel\":false"));
    assert!(body.contains("\"shares_process\":false"));
}

#[test]
fn red_p10_01_no_network_listener_or_egress() {
    for source in [
        include_str!("../src/main.rs"),
        include_str!("../src/contract.rs"),
        include_str!("../src/model.rs"),
        include_str!("../src/window.rs"),
    ] {
        for forbidden in ["TcpListener", "TcpStream", "UdpSocket", "reqwest", "http::"] {
            assert!(
                !source.contains(forbidden),
                "network symbol {forbidden} found in source"
            );
        }
    }
    assert!(contract::launch_contract_json().contains("\"network_listener\":false"));
}

#[test]
fn red_p10_01_banner_declares_non_kernel_fixture() {
    assert!(contract::MODE_BANNER.contains("HEADED GUI"));
    assert!(contract::MODE_BANNER.contains("NOT headless kernel"));
    assert!(contract::MODE_BANNER.contains("NOT browser/DOM/JS/sandbox"));
    assert!(contract::BOUNDARY.contains("NOT_BROWSER_NOT_HEADLESS_KERNEL"));
    let body = contract::launch_contract_json();
    assert!(body.contains("\"fixture_only\":true"));
    assert!(body.contains("\"acceptance\":\"fixture_only\""));
    assert!(body.contains(&format!("\"boundary\":\"{}\"", contract::BOUNDARY)));
    assert!(
        include_str!("../src/main.rs").contains("refused: use aiweb-console or aiwebctl instead")
    );
}

#[test]
fn red_p10_01_bounded_output_no_audit_file() {
    assert_eq!(model::MAX_LOG_ENTRIES, 64);
    let mut session = model::HeadedSession::new(None).expect("default");
    for round in 0..30 {
        session.run_all();
        assert!(
            session.log_len() <= model::MAX_LOG_ENTRIES,
            "round {round} exceeded log bound"
        );
        assert!(session.viewport_lines().len() <= 7);
        if round % 5 == 4 {
            session.reset();
            assert_eq!(session.log_len(), 0);
        }
    }
    for source in [
        include_str!("../src/main.rs"),
        include_str!("../src/contract.rs"),
        include_str!("../src/model.rs"),
        include_str!("../src/window.rs"),
        include_str!("../src/win32.rs"),
    ] {
        assert!(!source.contains("File::create") && !source.contains("OpenOptions"));
    }
}

// ==========================================================================
// SEC Negative Catalog v1.8: headed_view_model (P10-SEC-02-01..08)
// fixture-only; deterministic in-memory presentation model guards.
// ==========================================================================

#[test]
fn red_p10_02_view_model_deterministic_and_fixture_only() {
    let mut first = model::HeadedSession::new(Some("origin-isolation")).expect("known");
    let mut second = model::HeadedSession::new(Some("origin-isolation")).expect("known");
    assert_eq!(first.viewport_lines(), second.viewport_lines());
    assert_eq!(first.status_line(), second.status_line());
    assert_eq!(first.log_lines(), second.log_lines());

    for session in [&mut first, &mut second] {
        assert!(session.select_scenario(3));
        assert_eq!(session.run_all(), 3);
        assert!(session.select_scenario(1));
        assert!(session.run_step().is_some());
        session.reset();
        assert_eq!(session.run_all(), 3);
    }
    assert_eq!(first.viewport_lines(), second.viewport_lines());
    assert_eq!(first.status_line(), second.status_line());
    assert_eq!(first.log_lines(), second.log_lines());
    let joined = first.viewport_lines().join("\n");
    assert!(joined.contains("fixture presentation only"));
    assert!(joined.contains("NOT browser/DOM/JS/sandbox, NOT headless kernel"));
}

#[test]
fn red_p10_02_view_model_rejects_untrusted_url_or_html() {
    for input in [
        "http://evil.example/page",
        "https://evil",
        "<script>alert(1)</script>",
        "<html>body</html>",
        "../etc/passwd",
        "javascript:alert(1)",
        "file:///C:/secret",
    ] {
        assert_eq!(
            model::HeadedSession::new(Some(input)).err(),
            Some(contract::UNKNOWN_SCENARIO),
            "untrusted input accepted: {input}"
        );
        assert_eq!(run_cli(&argv(&["--scenario", input])), 2);
        let mut session = model::HeadedSession::new(None).expect("default");
        assert!(!session.select_scenario_by_id(input));
    }
}

#[test]
fn red_p10_02_view_model_has_no_shared_console_session_state() {
    let model_src = include_str!("../src/model.rs");
    let main_src = include_str!("../src/main.rs");
    for forbidden in ["aiweb_console", "aiweb-console", "session::", "trace::"] {
        assert!(
            !model_src.contains(forbidden),
            "shared console symbol {forbidden} in model.rs"
        );
    }
    for forbidden in ["aiweb_console", "session::", "trace::", "extern crate"] {
        assert!(
            !main_src.contains(forbidden),
            "shared console symbol {forbidden} in main.rs"
        );
    }
    // main.rs 中唯一的 aiweb-console 字样是拒绝 headless 时的帮助文案，不是导入或状态引用。
    let references: Vec<&str> = main_src
        .lines()
        .filter(|line| line.contains("aiweb-console"))
        .collect();
    assert_eq!(references.len(), 1);
    assert!(references[0].trim_start().starts_with("--mode headless"));
    assert!(references[0].contains("refused: use aiweb-console or aiwebctl instead"));
    assert!(main_src.contains("model::HeadedSession::new(cli.scenario.as_deref())"));
}

#[test]
fn red_p10_02_view_model_log_buffer_bounded() {
    assert_eq!(model::MAX_LOG_ENTRIES, 64);
    let mut session = model::HeadedSession::new(None).expect("default");
    for _ in 0..80 {
        assert_eq!(session.run_all(), 3);
        assert!(session.select_scenario(0));
    }
    assert_eq!(session.run_count(), 240);
    assert_eq!(session.log_len(), model::MAX_LOG_ENTRIES);
    let lines = session.log_lines();
    assert_eq!(lines.len(), model::MAX_LOG_ENTRIES);
    assert!(lines[0].contains("[run 177]"), "oldest: {}", lines[0]);
    assert!(lines[63].contains("[run 240]"), "newest: {}", lines[63]);
    assert!(!lines.iter().any(|line| line.contains("[run 1] ")));
}

#[test]
fn red_p10_02_view_model_no_dom_js_or_layout_semantics() {
    let model_src = include_str!("../src/model.rs");
    for forbidden in ["NodeKey", "eval", "Document", "StyleSheet", "LayoutBox"] {
        assert!(
            !model_src.contains(forbidden),
            "DOM/JS/layout symbol {forbidden} in model.rs"
        );
    }
    let mut session = model::HeadedSession::new(Some("page-ownership")).expect("known");
    assert_eq!(session.run_all(), 3);
    let joined = session.viewport_lines().join("\n");
    assert!(joined.contains("Fixture presentation only"));
    assert!(joined.contains("NOT browser/DOM/JS/sandbox"));
}

#[test]
fn red_p10_02_view_model_no_filesystem_or_registry_access() {
    let model_src = include_str!("../src/model.rs");
    for forbidden in ["std::fs", "File", "OpenOptions", "Registry"] {
        assert!(
            !model_src.contains(forbidden),
            "I/O symbol {forbidden} in model.rs"
        );
    }
    assert!(model_src.contains("use std::collections::VecDeque;"));
}

#[test]
fn red_p10_02_view_model_banner_and_boundary_text_preserved() {
    let session = model::HeadedSession::new(Some("resource-limits")).expect("known");
    assert_eq!(session.viewport_lines()[0], contract::MODE_BANNER);
    assert!(session.viewport_lines()[0].contains("fixture"));
    assert!(session
        .viewport_lines()
        .join("\n")
        .contains("fixture presentation only"));
    assert_eq!(session.mode_banner(), contract::MODE_BANNER);
    let body = contract::launch_contract_json();
    assert!(body.contains("\"fixture_only\":true"));
    assert!(body.contains("\"acceptance\":\"fixture_only\""));
    assert!(body.contains("NOT_BROWSER_NOT_HEADLESS_KERNEL"));
    assert!(session.status_line().contains("kernel=detached"));
}

#[test]
fn red_p10_02_view_model_restart_clears_state() {
    let mut old = model::HeadedSession::new(Some("handoff")).expect("known");
    assert_eq!(old.run_all(), 3);
    assert_eq!(old.step_index(), 3);
    assert_eq!(old.run_count(), 3);
    assert_eq!(old.log_len(), 3);
    let old_viewport = old.viewport_lines();

    let mut fresh = model::HeadedSession::new(None).expect("fresh instance");
    assert_eq!(fresh.step_index(), 0);
    assert_eq!(fresh.log_len(), 0);
    assert_eq!(fresh.run_count(), 0);
    assert_eq!(fresh.reset_count(), 0);
    assert!(fresh.log_lines().is_empty());
    assert_eq!(fresh.scenario_id(), "origin-isolation");
    assert!(fresh.viewport_lines()[2].contains("step=0/3"));

    assert_eq!(fresh.run_all(), 3);
    assert_eq!(old.viewport_lines(), old_viewport);
    assert_eq!(old.step_index(), 3);
    assert_eq!(old.log_len(), 3);
    assert!(fresh.status_line().contains("runs=3"));
    assert!(old.status_line().contains("runs=3"));
}
