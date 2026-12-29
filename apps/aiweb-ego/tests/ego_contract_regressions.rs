//! P11-01 Ego 对标有头桌面契约与语义夹具红测（纯 std 进程内参照）。
//!
//! 边界声明：只检查独立二进制的 CLI 契约、确定性夹具语义与源码边界；
//! **不是**与 ego(lite) 功能对等、协议一致、浏览器兼容、DOM/JS/布局/渲染引擎
//! 或安全验收证据。无网络监听、无共享进程/会话状态、无审计文件写入。

#[path = "../src/main.rs"]
mod app;

use app::{contract, ego, parse_cli, render3d, run_cli, window, Mode};

fn argv(items: &[&str]) -> Vec<String> {
    std::iter::once("aiweb-ego")
        .chain(items.iter().copied())
        .map(String::from)
        .collect()
}

#[test]
fn red_p11_01_headless_mode_refused() {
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
fn red_p11_01_unknown_space_rejected() {
    for hostile in [
        "",
        "bad",
        "space-omega",
        "../escape",
        "https://evil.example",
    ] {
        assert_eq!(
            ego::EgoFixture::new(Some(hostile)).err(),
            Some(contract::UNKNOWN_SPACE),
            "untrusted space accepted: {hostile:?}"
        );
        let cli = parse_cli(&argv(&["--space", hostile])).expect("arg syntax");
        assert_eq!(cli.space.as_deref(), Some(hostile));
        assert_eq!(run_cli(&argv(&["--space", hostile])), 2);
    }
    assert_eq!(contract::UNKNOWN_SPACE, "unknown_space");
    assert_eq!(
        parse_cli(&argv(&["--space=space-beta"]))
            .err()
            .map(|(code, _)| code),
        Some(contract::INVALID_ARGUMENTS)
    );
}

#[test]
fn red_p11_01_no_aiweb_core_dependency() {
    let toml = include_str!("../Cargo.toml");
    assert!(toml.contains("name = \"aiweb-ego\""));
    assert!(toml.contains("license.workspace = true"));
    let deps = toml.split("[dependencies]").nth(1).expect("deps section");
    for line in deps.lines().map(str::trim) {
        assert!(!line.contains('='), "dependency found: {line}");
    }
    assert!(!toml.contains("aiweb-core") && !toml.contains("aiweb_core"));
    for source in [
        include_str!("../src/main.rs"),
        include_str!("../src/contract.rs"),
        include_str!("../src/ego.rs"),
        include_str!("../src/render3d.rs"),
    ] {
        assert!(!source.contains("aiweb_core") && !source.contains("extern crate"));
    }
    let body = contract::launch_contract_json();
    assert!(body.contains("\"depends_on_headless_kernel\":false"));
    assert!(body.contains("\"shares_process\":false"));
    assert!(body.contains("\"shares_session_state\":false"));
    assert!(body.contains("\"separate_binary\":true"));
}

#[test]
fn red_p11_01_no_network_listener_or_egress() {
    for source in [
        include_str!("../src/main.rs"),
        include_str!("../src/contract.rs"),
        include_str!("../src/ego.rs"),
        include_str!("../src/render3d.rs"),
        include_str!("../src/window.rs"),
        include_str!("../src/win32.rs"),
    ] {
        for forbidden in [
            "TcpListener",
            "TcpStream",
            "UdpSocket",
            "reqwest",
            "socket",
            "getaddrinfo",
            "IWebBrowser2",
            "WebView2",
        ] {
            assert!(
                !source.contains(forbidden),
                "forbidden symbol {forbidden} in source"
            );
        }
    }
    assert!(contract::launch_contract_json().contains("\"network_listener\":false"));
}

#[test]
fn red_p11_01_banner_declares_non_kernel_fixture() {
    assert_eq!(contract::MODE_ID, "ego_cartoon_3d");
    assert_eq!(contract::STYLE_ID, "american_cartoon_true_3d");
    let banner = contract::MODE_BANNER;
    assert!(banner.contains("EGO-STYLE CARTOON 3D (fixture)"));
    assert!(banner.contains("NOT headless kernel"));
    assert!(banner.contains("NOT browser/DOM/JS/sandbox"));
    assert_eq!(
        contract::BOUNDARY,
        "EGO_SEMANTIC_REFERENCE_FIXTURE_ONLY_NOT_BROWSER_NOT_HEADLESS_KERNEL"
    );
    assert_eq!(window::CONTROL_LABELS[0], banner);
    let fixture = ego::EgoFixture::new(None).expect("default");
    assert_eq!(fixture.viewport_lines()[0], banner);
    assert!(fixture.status_line().contains("kernel=detached"));
    let body = contract::launch_contract_json();
    assert!(body.contains("\"fixture_only\":true"));
    assert!(body.contains("\"acceptance\":\"fixture_only\""));
    assert!(body.contains("\"style\":\"american_cartoon_true_3d\""));
    assert!(body.contains("\"benchmark_reference\":\"ego(lite) public semantics (research only, NOT compatibility/equivalence)\""));
    for command in [
        "\"headed_ego\":\"cargo run -p aiweb-ego\"",
        "\"headed_fixture\":\"cargo run -p aiweb-headed\"",
        "\"headless_fixture_console\":\"cargo run -p aiweb-console\"",
        "\"headless_cli\":\"cargo run -p aiwebctl\"",
    ] {
        assert!(body.contains(command), "missing {command}");
    }
}

#[test]
fn red_p11_01_bounded_output_no_audit_file() {
    assert_eq!(ego::MAX_LOG_ENTRIES, 64);
    assert_eq!(ego::CONTEXT_BUDGET, 120);
    let mut fixture = ego::EgoFixture::new(None).expect("default");
    for i in 0..ego::MAX_LOG_ENTRIES + 30 {
        fixture.mutate(&format!("event-{i}"));
        assert!(fixture.log_lines().len() <= ego::MAX_LOG_ENTRIES);
    }
    assert_eq!(fixture.log_lines().len(), ego::MAX_LOG_ENTRIES);
    assert!(fixture.viewport_lines().len() <= 11);
    assert_eq!(
        contract::launch_contract_json(),
        contract::launch_contract_json()
    );
    for source in [
        include_str!("../src/main.rs"),
        include_str!("../src/contract.rs"),
        include_str!("../src/ego.rs"),
        include_str!("../src/render3d.rs"),
        include_str!("../src/window.rs"),
        include_str!("../src/win32.rs"),
    ] {
        assert!(!source.contains("File::create") && !source.contains("OpenOptions"));
        assert!(!source.contains("std::fs"));
    }
}

#[test]
fn red_p11_01_space_isolation_fixture_only() {
    let mut fixture = ego::EgoFixture::new(Some("space-alpha")).expect("alpha");
    assert_eq!(ego::SPACE_IDS.len(), 4);
    assert_eq!(fixture.space_id(), "space-alpha");
    assert!(!fixture.select_space(4));
    assert!(!fixture.select_space_by_id("space-invalid"));
    assert_eq!(fixture.add_context("alpha-notes", true, 7), Ok(()));
    assert!(fixture.select_space(3));
    assert_eq!(fixture.space_id(), "space-delta");
    assert_eq!(fixture.context_units(), 0);
    assert!(fixture.pinned().is_empty());
    assert!(!fixture.viewport_lines()[1..8]
        .join("\n")
        .contains("alpha-notes"));
    assert!(fixture.select_space_by_id("space-alpha"));
    assert_eq!(fixture.context_units(), 7);
    assert_eq!(fixture.pinned(), &["alpha-notes".to_string()]);
    // 仅进程内夹具语义，不含 cookie / profile / 账号隔离声明。
    assert!(!contract::launch_contract_json().contains("cookie_isolation"));
}

#[test]
fn red_p11_01_snapshot_refs_stale_on_generation() {
    let mut fixture = ego::EgoFixture::new(None).expect("default");
    assert_eq!(fixture.snapshot("all"), Err(ego::ERR_INVALID_SCOPE));
    assert_eq!(fixture.resolve_ref("@1"), Err(ego::ERR_INVALID_LOCATOR));
    let r1 = fixture.snapshot("viewport").expect("viewport ref");
    assert_eq!(r1, "@1");
    assert_eq!(fixture.resolve_ref(&r1), Ok("viewport"));
    let r2 = fixture.snapshot("iframe").expect("iframe ref");
    assert_eq!(r2, "@2");
    assert_eq!(fixture.resolve_ref(&r2), Ok("iframe"));
    fixture.mutate("dom-free fixture state change");
    assert_eq!(fixture.resolve_ref(&r1), Err(ego::ERR_STALE_SNAPSHOT));
    assert_eq!(fixture.resolve_ref(&r2), Err(ego::ERR_STALE_SNAPSHOT));
    assert_eq!(fixture.snapshot("full").expect("full ref"), "@3");
}

#[test]
fn red_p11_01_handoff_epoch_fencing() {
    let mut fixture = ego::EgoFixture::new(None).expect("default");
    assert_eq!(fixture.hand_off(" "), Err(ego::ERR_EMPTY_REASON));
    assert_eq!(fixture.take_over(1), Err(ego::ERR_UNAUTHORIZED));
    let epoch = fixture.hand_off("user login").expect("handoff");
    assert_eq!(epoch, 2);
    assert_eq!(fixture.control(), ego::Control::User);
    assert!(fixture.spaces()[0].paused);
    assert_eq!(fixture.hand_off("again"), Err(ego::ERR_UNAUTHORIZED));
    assert_eq!(fixture.take_over(1), Err(ego::ERR_STALE_LEASE));
    assert_eq!(fixture.take_over(epoch + 9), Err(ego::ERR_STALE_LEASE));
    let resumed = fixture.take_over(epoch).expect("user returns control");
    assert_eq!(resumed, 3);
    assert_eq!(fixture.control(), ego::Control::Agent);
    assert_eq!(fixture.take_over(resumed), Err(ego::ERR_UNAUTHORIZED));
}

#[test]
fn red_p11_01_user_origin_page_protected() {
    let mut fixture = ego::EgoFixture::new(None).expect("default");
    let epoch = fixture.current_epoch();
    assert_eq!(
        fixture.close_page("user-tab-1", epoch),
        Err(ego::ERR_UNAUTHORIZED)
    );
    assert_eq!(fixture.spaces()[fixture.space_index()].pages.len(), 2);
    assert_eq!(
        fixture.close_page("user-tab-1", epoch + 1),
        Err(ego::ERR_STALE_LEASE)
    );
    assert_eq!(fixture.close_page("agent-task-1", epoch), Ok(()));
    assert_eq!(fixture.spaces()[fixture.space_index()].pages.len(), 1);
    assert_eq!(
        fixture.spaces()[fixture.space_index()].pages[0].label,
        "user-tab-1"
    );
}

#[test]
fn red_p11_01_context_budget_fails_closed() {
    let mut fixture = ego::EgoFixture::new(None).expect("default");
    assert_eq!(fixture.add_context("core", true, 60), Ok(()));
    assert_eq!(fixture.add_context("body", false, 60), Ok(()));
    assert_eq!(fixture.context_units(), ego::CONTEXT_BUDGET);
    let log_before = fixture.log_lines();
    assert_eq!(
        fixture.add_context("overflow", true, 1),
        Err(ego::ERR_CONTEXT_BUDGET_EXCEEDED)
    );
    assert_eq!(fixture.log_lines(), log_before);
    assert_eq!(fixture.context_units(), ego::CONTEXT_BUDGET);
    assert_eq!(fixture.pinned(), &["core".to_string()]);
    fixture.reset();
    assert_eq!(fixture.context_units(), 0);
    assert!(fixture.pinned().is_empty());
}

#[test]
fn red_p11_01_experience_only_successful_runs() {
    let mut fixture = ego::EgoFixture::new(None).expect("default");
    assert_eq!(
        fixture.record_experience("example.com", false),
        Err(ego::ERR_UNSUCCESSFUL_RUN)
    );
    assert!(fixture.experience_domains().is_empty());
    for bad in [
        "*",
        "*.example.com",
        "example.com/a",
        "http://example.com",
        "a..b",
    ] {
        assert_eq!(
            fixture.record_experience(bad, true),
            Err(ego::ERR_INVALID_EXPERIENCE_DOMAIN),
            "accepted {bad:?}"
        );
    }
    assert_eq!(fixture.record_experience("Example.COM", true), Ok(()));
    assert_eq!(fixture.record_experience("example.com", true), Ok(()));
    assert_eq!(fixture.experience_domains(), &["example.com".to_string()]);
}

#[test]
fn red_p11_01_true_3d_uses_z_buffer_and_perspective() {
    let src = include_str!("../src/render3d.rs");
    for needle in [
        "pub fn perspective_project",
        "pub struct Vec3",
        "1.0 / view.z",
        "NEAR_PLANE",
        "zbuf",
        "f32::INFINITY",
        "rasterize_triangle",
        "inv_z",
        "if z < zbuf[idx]",
    ] {
        assert!(src.contains(needle), "missing 3D pipeline symbol {needle}");
    }
    let near = render3d::perspective_project(
        render3d::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        },
        0.0,
        0.0,
        320,
        200,
    )
    .expect("near");
    let far = render3d::perspective_project(
        render3d::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 6.0,
        },
        0.0,
        0.0,
        320,
        200,
    )
    .expect("far");
    assert!(near.2 < far.2);
    assert!(render3d::perspective_project(
        render3d::Vec3 {
            x: 0.0,
            y: 0.0,
            z: -100.0
        },
        0.0,
        0.0,
        320,
        200,
    )
    .is_none());
}

#[test]
fn red_p11_01_cartoon_toon_shading_and_outline() {
    let fixture = ego::EgoFixture::new(None).expect("default");
    let frame = render3d::render_frame(&fixture, 0.25, 0.10, 320, 200);
    assert_eq!(frame.len(), 320 * 200 * 4);
    let black = frame
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] == 0 && p[1] == 0 && p[2] == 0 && p[3] == 255)
        .count();
    assert!(black > 200, "missing thick black outlines: {black}");
    let mut colors = std::collections::BTreeSet::new();
    for p in frame.as_chunks::<4>().0 {
        colors.insert((p[2], p[1], p[0]));
    }
    assert!(
        colors.len() >= 8,
        "missing toon color bands: {}",
        colors.len()
    );
    let src = include_str!("../src/render3d.rs");
    assert!(src.contains("toon_shade"));
    assert!(src.contains("HULL_SCALE"));
    assert!(src.contains("draw_thick_line"));
}

#[test]
fn red_p11_01_render_frame_deterministic() {
    let fixture = ego::EgoFixture::new(Some("space-gamma")).expect("gamma");
    let a = render3d::render_frame(&fixture, 0.33, -0.11, 240, 160);
    let b = render3d::render_frame(&fixture, 0.33, -0.11, 240, 160);
    assert_eq!(a, b);
    let rotated = render3d::render_frame(&fixture, 0.88, -0.11, 240, 160);
    assert_ne!(a, rotated);
}

#[test]
fn red_p11_01_non_windows_fails_closed() {
    assert_eq!(
        contract::PLATFORM_UNSUPPORTED,
        "headed_gui_platform_unsupported"
    );
    let src = include_str!("../src/window.rs");
    assert!(src.contains("#[cfg(not(windows))]"));
    assert!(src.contains("Err(contract::PLATFORM_UNSUPPORTED)"));
    assert!(src.contains("AIWEB_EGO_CARTOON3D_CLASS"));
    assert!(src.contains("Ego-style Cartoon 3D (fixture) | NOT headless kernel"));
    #[cfg(not(windows))]
    {
        let mut fixture = ego::EgoFixture::new(None).expect("default");
        assert_eq!(
            window::run(&mut fixture),
            Err(contract::PLATFORM_UNSUPPORTED)
        );
    }
    assert!(contract::launch_contract_json().contains("\"separate_binary\":true"));
}
