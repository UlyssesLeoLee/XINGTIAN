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
fn red_p10_02_control_ids_unique() {
    assert_eq!(window::CONTROL_IDS.len(), 8);
    let mut sorted = window::CONTROL_IDS;
    sorted.sort_unstable();
    for pair in sorted.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
}

#[test]
fn red_p10_02_control_labels_include_actions_and_banner() {
    assert_eq!(window::CONTROL_LABELS[0], contract::MODE_BANNER);
    for label in ["Run step", "Run all", "Reset", "Exit"] {
        assert!(
            window::CONTROL_LABELS.contains(&label),
            "missing control label {label}"
        );
    }
}

#[test]
fn red_p10_02_layout_rectangles_non_overlapping() {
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
fn red_p10_02_layout_scales_with_window_size() {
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
fn red_p10_02_viewport_lines_contain_mode_banner_and_progress() {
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
fn red_p10_02_status_line_contains_mode_and_kernel_detached() {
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
fn red_p10_02_non_windows_run_returns_platform_unsupported() {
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
