//! P10-02 有头 GUI 控件布局与状态行红测（纯 std 夹具展示层）。
//!
//! 边界声明：只检查静态控件常量、布局纯函数与进程内会话文本；
//! **不是**浏览器 / DOM / JS / 布局 / 渲染 / 沙箱 / 安全验收证据。
//! 非 Windows 平台额外验证 `window::run` 返回平台不支持错误，不弹窗、不 panic。

#[path = "../src/main.rs"]
mod app;

use app::{contract, model, window};

fn overlaps(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn rects(layout: window::UiLayout) -> [(i32, i32, i32, i32); 8] {
    [
        layout.banner,
        layout.scenario_list,
        layout.viewport,
        layout.log_list,
        layout.btn_step,
        layout.btn_run,
        layout.btn_reset,
        layout.btn_exit,
    ]
}

#[test]
fn fixture_red_p10_02_control_ids_unique() {
    assert_eq!(window::CONTROL_IDS.len(), 8);
    let mut sorted = window::CONTROL_IDS;
    sorted.sort_unstable();
    for pair in sorted.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
}

#[test]
fn fixture_red_p10_02_control_labels_include_actions_and_banner() {
    assert_eq!(window::CONTROL_LABELS[0], contract::MODE_BANNER);
    for label in ["Run step", "Run all", "Reset", "Exit"] {
        assert!(
            window::CONTROL_LABELS.contains(&label),
            "missing control label {label}"
        );
    }
}

#[test]
fn fixture_red_p10_02_layout_rectangles_non_overlapping() {
    for (w, h) in [(240, 200), (640, 480), (960, 640), (1440, 900)] {
        let all = rects(window::ui_layout(w, h));
        for (i, a) in all.iter().enumerate() {
            assert!(a.0 >= 12 && a.1 >= 12, "missing margin at {w}x{h}");
            assert!(a.2 > 0 && a.3 > 0);
            for (j, b) in all.iter().enumerate() {
                if i != j {
                    assert!(!overlaps(*a, *b), "overlap {i}/{j} at {w}x{h}: {a:?} {b:?}");
                }
            }
        }
    }
}

#[test]
fn fixture_red_p10_02_layout_scales_with_window_size() {
    let small = window::ui_layout(800, 600);
    let large = window::ui_layout(1200, 900);
    assert!(large.banner.2 > small.banner.2);
    assert!(large.scenario_list.2 > small.scenario_list.2);
    assert!(large.viewport.2 > small.viewport.2);
    assert!(large.viewport.3 > small.viewport.3);
    assert!(large.log_list.3 > small.log_list.3);
    assert!(large.btn_exit.2 > small.btn_exit.2);
}

#[test]
fn fixture_red_p10_02_viewport_lines_contain_mode_banner_and_progress() {
    let mut session = model::HeadedSession::new(Some("network-broker")).expect("known");
    let lines = session.viewport_lines();
    assert_eq!(lines[0], contract::MODE_BANNER);
    let joined = lines.join("\n");
    assert!(joined.contains("network-broker"));
    assert!(joined.contains("fixture presentation only"));
    assert!(joined.contains("step=0/3"));
    session.run_step();
    let joined = session.viewport_lines().join("\n");
    assert!(joined.contains("step=1/3"));
}

#[test]
fn fixture_red_p10_02_status_line_contains_mode_and_kernel_detached() {
    let mut session = model::HeadedSession::new(Some("handoff")).expect("known");
    session.run_step();
    let status = session.status_line();
    for needle in [
        "MODE=headed_gui",
        "kernel=detached",
        "scenario=handoff",
        "step=1/3",
        "runs=1",
        "log=1",
    ] {
        assert!(status.contains(needle), "missing {needle} in {status}");
    }
}

#[cfg(not(windows))]
#[test]
fn fixture_red_p10_02_non_windows_run_returns_platform_unsupported() {
    let mut session = model::HeadedSession::new(None).expect("default");
    assert_eq!(
        window::run(&mut session),
        Err(contract::PLATFORM_UNSUPPORTED)
    );
    assert_eq!(
        contract::PLATFORM_UNSUPPORTED,
        "headed_gui_platform_unsupported"
    );
}

// ==========================================================================
// SEC Negative Catalog v1.8: headed_window (P10-SEC-03-01..08)
// fixture-only; Win32 static-control shell boundary guards.
// ==========================================================================

#[test]
fn red_p10_02_win32_window_only_on_windows() {
    assert_eq!(
        contract::PLATFORM_UNSUPPORTED,
        "headed_gui_platform_unsupported"
    );
    let src = include_str!("../src/window.rs");
    assert!(src.contains("Err(contract::PLATFORM_UNSUPPORTED)"));
    #[cfg(not(windows))]
    {
        let mut session = model::HeadedSession::new(None).expect("default");
        assert_eq!(
            window::run(&mut session),
            Err(contract::PLATFORM_UNSUPPORTED)
        );
    }
    #[cfg(windows)]
    {
        // 不创建窗口：仅验证 win32 FFI 模块可用且窗口类/标题声明非内核夹具。
        assert_eq!(
            app::win32::to_wide("FIXTURE"),
            vec![70, 73, 88, 84, 85, 82, 69, 0]
        );
        assert!(src.contains("const CLASS_NAME: &str = \"AIWEB_HEADED_FIXTURE_CLASS\""));
        assert!(src.contains(
            "const WINDOW_TITLE: &str = \"AIWEB Headed GUI (fixture) - NOT headless kernel\""
        ));
        assert!(src.contains("#[cfg(windows)]"));
    }
}

#[test]
fn red_p10_02_win32_window_static_controls_no_webview() {
    let src = include_str!("../src/window.rs");
    for control in ["LISTBOX", "STATIC", "BUTTON"] {
        assert!(src.contains(control), "static control {control} missing");
    }
    for forbidden in ["WebView2", "MSHTML", "IWebBrowser2"] {
        assert!(
            !src.contains(forbidden),
            "browser control {forbidden} present"
        );
    }
    assert_eq!(window::CONTROL_IDS.len(), 8);
    assert_eq!(window::CONTROL_LABELS.len(), 8);
}

#[test]
fn red_p10_02_win32_window_no_network_sockets() {
    for source in [
        include_str!("../src/window.rs"),
        include_str!("../src/win32.rs"),
    ] {
        for forbidden in ["TcpListener", "TcpStream", "socket", "getaddrinfo"] {
            assert!(
                !source.contains(forbidden),
                "network symbol {forbidden} present in window/win32 source"
            );
        }
    }
}

#[test]
fn red_p10_02_win32_window_no_script_or_html_execution() {
    let src = include_str!("../src/window.rs");
    for forbidden in ["eval", "ScriptHost", "innerHTML", "IHTMLDocument"] {
        assert!(
            !src.contains(forbidden),
            "script/HTML symbol {forbidden} present"
        );
    }
    assert!(src.contains("win32::SetWindowTextW"));
    assert!(src.contains("win32::LB_ADDSTRING"));
}

#[test]
fn red_p10_02_win32_window_wm_close_exits_cleanly() {
    let src = include_str!("../src/window.rs");
    for needle in [
        "WM_CLOSE",
        "DestroyWindow",
        "WM_DESTROY",
        "release_session",
        "PostQuitMessage",
    ] {
        assert!(src.contains(needle), "close path missing {needle}");
    }
    let destroy = src
        .split("win32::WM_DESTROY =>")
        .nth(1)
        .expect("WM_DESTROY branch")
        .split("_ => win32::DefWindowProcW")
        .next()
        .expect("end of WM_DESTROY branch");
    assert!(destroy.contains("release_session(hwnd)"));
    assert!(destroy.contains("win32::PostQuitMessage(0)"));
    assert!(destroy.contains("0"));
}

#[test]
fn red_p10_02_win32_window_no_disk_audit_write() {
    for source in [
        include_str!("../src/window.rs"),
        include_str!("../src/win32.rs"),
    ] {
        for forbidden in ["std::fs", "File::create", "OpenOptions"] {
            assert!(
                !source.contains(forbidden),
                "disk write {forbidden} present"
            );
        }
    }
}

#[test]
fn red_p10_02_win32_window_bounded_event_and_text_buffers() {
    assert_eq!(model::MAX_LOG_ENTRIES, 64);
    assert_eq!(window::CONTROL_IDS.len(), 8);
    for (w, h) in [(240, 200), (640, 480), (960, 640), (1920, 1080)] {
        let bound_w = w.max(240);
        let bound_h = h.max(200);
        for rect in rects(window::ui_layout(w, h)) {
            assert!(rect.2 > 0 && rect.3 > 0, "empty rect at {w}x{h}: {rect:?}");
            assert!(
                rect.2 <= bound_w && rect.3 <= bound_h,
                "oversized rect: {rect:?}"
            );
            assert!(rect.0 + rect.2 <= bound_w, "right overflow: {rect:?}");
            assert!(rect.1 + rect.3 <= bound_h, "bottom overflow: {rect:?}");
        }
    }
    let mut session = model::HeadedSession::new(None).expect("default");
    for _ in 0..80 {
        assert_eq!(session.run_all(), 3);
        assert!(session.select_scenario(0));
    }
    assert_eq!(session.log_len(), model::MAX_LOG_ENTRIES);
    assert!(session.viewport_lines().len() <= 7);
}

#[test]
fn red_p10_02_win32_window_non_kernel_boundary_banner() {
    assert_eq!(window::CONTROL_LABELS[0], contract::MODE_BANNER);
    assert!(window::CONTROL_LABELS[0].contains("NOT headless kernel"));
    let src = include_str!("../src/window.rs");
    let title = src
        .lines()
        .find(|line| line.trim_start().starts_with("const WINDOW_TITLE"))
        .expect("WINDOW_TITLE constant");
    assert!(title.contains("NOT headless kernel"), "title: {title}");
    assert!(title.contains("fixture"), "title: {title}");
    assert!(contract::BOUNDARY.contains("NOT_BROWSER_NOT_HEADLESS_KERNEL"));
}
