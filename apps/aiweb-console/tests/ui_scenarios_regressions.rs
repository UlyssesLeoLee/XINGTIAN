//! 边界声明：受控进程内夹具；不是浏览器 / 无头浏览器 / 沙箱 / 安全验收；
//! 仅监听回环地址，供 AI 调用展示。本文件只检查内嵌 HTML 常量的字符串内容，
//! 不启动进程、不联网、不做 DOM/JS 执行，也不构成浏览器兼容或安全验收证据。
//! Boundary: controlled in-process fixture; NOT browser / headless browser /
//! sandbox / security acceptance; loopback-only listener for AI invocation display.
//! These regressions only inspect the embedded HTML string constant: no process is
//! started, no network is used, no DOM/JS engine runs, and this is not evidence of
//! browser compatibility or security acceptance.
//!
//! The console is a binary-only crate, so the UI module under test is included by
//! path into this integration-test crate.

#[path = "../src/ui.rs"]
mod ui;

use ui::page_html;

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

fn forbidden_tokens() -> Vec<String> {
    vec![
        ["http", "://"].concat(),
        ["https", "://"].concat(),
        ["<", "link"].concat(),
        ["<script", " src"].concat(),
        ["@", "import"].concat(),
        ["url", "("].concat(),
        ["inner", "HTML"].concat(),
        ["ev", "al"].concat(),
        ["document", ".write"].concat(),
    ]
}

#[test]
fn red_p6_02_scenario_panel_lists_all_ids() {
    let html = page_html();
    for id in SCENARIO_IDS {
        let attr = format!("data-scenario=\"{id}\"");
        assert!(html.contains(&attr), "missing {}", attr);
        let button_id = format!("id=\"btn-scenario-{id}\"");
        assert!(html.contains(&button_id), "missing {}", button_id);
    }
    assert!(html.contains("夹具场景工作台 / Fixture scenarios"));
    assert!(html.contains("var SCENARIOS = ['origin-isolation'"));
    for id in SCENARIO_IDS {
        let quoted = format!("'{id}'");
        assert!(
            html.contains(&quoted),
            "scenario {} missing from script constants",
            id
        );
    }
    assert!(html.contains("id=\"steps\""));
    assert!(html.contains("id=\"btn-scenarios\""));
}

#[test]
fn red_p6_02_scenario_request_uses_run_endpoint() {
    let html = page_html();
    assert!(html.contains("var response = await fetch('/api/run', {"));
    assert!(html.contains("body: JSON.stringify({scenario: id})"));
    assert!(html.contains("'POST'"));
    assert!(html.contains("'Content-Type': 'application/json'"));
    assert!(html.contains("async function runScenario(id)"));
    assert!(html.contains("renderSteps(body);"));
    assert!(html.contains("render(body);"));
}

#[test]
fn red_p6_02_scenario_render_uses_text_content_only() {
    let html = page_html();
    assert!(html.contains("textContent"));
    assert!(html.contains("document.createElement"));
    assert!(html.contains("renderSteps"));
    assert!(html.contains("function renderSteps(body)"));
    assert!(html.contains("Array.isArray(body.steps)"));
    assert!(html.contains("stepsContainer.textContent = ''"));
    for needle in [
        ["inner", "HTML"].concat(),
        ["ev", "al"].concat(),
        ["document", ".write"].concat(),
    ] {
        assert!(!html.contains(needle.as_str()), "unsafe token present");
    }
}

#[test]
fn red_p6_02_no_external_urls_or_eval() {
    let html = page_html();
    for needle in forbidden_tokens() {
        assert!(
            !html.contains(needle.as_str()),
            "forbidden token present in fixture page"
        );
    }
}

#[test]
fn red_p6_02_boundary_banner_preserved() {
    let html = page_html();
    assert!(html.contains("非浏览器 / 非安全验收 / 仅夹具展示"));
    assert!(
        html.contains("controlled in-process fixture; NOT browser / sandbox / security acceptance")
    );
    assert!(html.contains("localhost-only"));
    assert!(html.contains("Localhost-only console for AI invocation"));
    assert!(html.contains("不加载真实网页"));
    assert!(html.contains("不是安全验收") || html.contains("不构成安全验收"));
    assert!(html.contains("场景只编排进程内夹具"));
}

#[test]
fn red_p6_02_existing_invoke_contract_preserved() {
    let html = page_html();
    assert!(html.contains("'/api/invoke'"));
    assert!(html.contains("'/api/capabilities'"));
    assert!(html.contains("'/api/health'"));
    for command in ["capabilities", "demo", "task-demo", "status-demo"] {
        assert!(html.contains(command), "missing {}", command);
    }
    assert!(html.contains("var ALLOWED = ['capabilities', 'demo', 'task-demo', 'status-demo'];"));
    assert!(html.contains("ALLOWED.indexOf(command) < 0"));
    assert!(html.contains("POST /api/invoke"));
    assert!(html.contains("GET /api/health"));
    assert!(html.contains("GET /api/capabilities"));
    assert!(html.contains("id=\"output\""));
}

#[test]
fn red_p6_02_scenarios_endpoint_listed() {
    let html = page_html();
    assert!(html.contains("'/api/scenarios'"));
    assert!(html.contains("GET /api/scenarios"));
    assert!(html.contains("POST /api/run"));
    assert!(html.contains("'/api/run'"));
    assert!(html.contains("fetch('/api/scenarios')"));
}

#[test]
fn red_p6_02_scenario_buttons_wired_to_runner() {
    let html = page_html();
    assert!(html.contains("querySelectorAll('[data-scenario]')"));
    assert!(html.contains("addEventListener('click'"));
    assert!(html.contains("runScenario("));
    assert!(html.contains("SCENARIOS.indexOf(id) < 0"));
    assert!(html.contains("runScenario(button.getAttribute('data-scenario'))"));
}
