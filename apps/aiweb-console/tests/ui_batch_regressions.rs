//! 夹具边界声明（中文）：受控进程内夹具；不是浏览器 / 无头浏览器 / DOM 或 JS 引擎 /
//! 沙箱 / 安全验收；仅监听本地回环地址，供 AI 调用展示。会话记录仅驻留进程内存，
//! 进程重启即丢失，不是持久化审计证据。本测试只检查内嵌 HTML 字符串常量，
//! 不启动进程、不联网、不执行 DOM/JS，不构成浏览器兼容、安全验收或持久化审计证据。
//!
//! Fixture boundary (English): controlled in-process fixture; NOT browser / headless
//! browser / DOM or JS engine / sandbox / security acceptance; loopback-only listener
//! for AI invocation display. Session records live in process memory only and are lost
//! on process restart; they are not persistent audit evidence. These regressions only
//! inspect the embedded HTML string constant: no process is started, no network is used,
//! no DOM/JS engine runs, and this is not evidence of browser compatibility, security
//! acceptance, or durable auditing.
//!
//! The console is a binary-only crate, so the UI module under test is included by path.

#[path = "../src/ui.rs"]
mod ui;

use ui::page_html;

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
fn red_p7_02_batch_panel_buttons_present() {
    let html = page_html();
    for id in [
        "btn-run-batch",
        "btn-runs",
        "btn-report",
        "btn-reset",
        "runs",
        "report",
    ] {
        let attr = format!("id=\"{id}\"");
        assert!(html.contains(&attr), "missing {}", attr);
    }
    assert!(html.contains("批量与会话记录 / Batch &amp; session log"));
    assert!(html.contains("Run all scenarios"));
    assert!(html.contains(
        "var BATCH_ENDPOINTS = ['/api/run-batch', '/api/runs', '/api/report', '/api/reset'];"
    ));
}

#[test]
fn red_p7_02_batch_request_uses_run_batch_endpoint() {
    let html = page_html();
    assert!(html.contains("fetch('/api/run-batch', {"));
    assert!(html.contains("method: 'POST'"));
    assert!(html.contains("'Content-Type': 'application/json'"));
    assert!(html.contains("body: body"));
    assert!(html.contains("JSON.stringify({all: true})"));
    assert!(html.contains("async function runBatch(body)"));
    assert!(html.contains("var response = await fetch('/api/run-batch', {"));
    assert!(html.contains("render(data);"));
    assert!(html.contains("setStatus("));
}

#[test]
fn red_p7_02_runs_report_reset_endpoints_listed() {
    let html = page_html();
    for token in [
        "'/api/run-batch'",
        "'/api/runs'",
        "'/api/report'",
        "'/api/reset'",
    ] {
        assert!(html.contains(token), "missing {}", token);
    }
    for desc in [
        "POST /api/run-batch",
        "GET /api/runs",
        "GET /api/report",
        "POST /api/reset",
        "GET /api/scenarios",
        "POST /api/run",
    ] {
        assert!(html.contains(desc), "missing endpoint description {}", desc);
    }
}

#[test]
fn red_p7_02_batch_render_uses_text_content_only() {
    let html = page_html();
    assert!(html.contains("textContent"));
    assert!(html.contains("document.createElement"));
    assert!(html.contains("renderSteps"));
    assert!(html.contains("runs.textContent = JSON.stringify(data, null, 2);"));
    assert!(html.contains("report.textContent = JSON.stringify(data, null, 2);"));
    assert!(html.contains("runs.textContent = ''"));
    assert!(html.contains("report.textContent = ''"));
    for needle in [
        ["inner", "HTML"].concat(),
        ["ev", "al"].concat(),
        ["document", ".write"].concat(),
    ] {
        assert!(!html.contains(needle.as_str()), "unsafe token present");
    }
}

#[test]
fn red_p7_02_no_external_urls_or_eval() {
    let html = page_html();
    for needle in forbidden_tokens() {
        assert!(
            !html.contains(needle.as_str()),
            "forbidden token present in fixture page"
        );
    }
}

#[test]
fn red_p7_02_boundary_banner_and_non_durable_notice_preserved() {
    let html = page_html();
    assert!(html.contains("非浏览器 / 非安全验收 / 仅夹具展示"));
    assert!(
        html.contains("controlled in-process fixture; NOT browser / sandbox / security acceptance")
    );
    assert!(html.contains("localhost-only"));
    assert!(html.contains("Localhost-only console for AI invocation"));
    assert!(html.contains("不加载真实网页"));
    assert!(html.contains("进程内存"));
    assert!(html.contains("重启即丢失"));
    assert!(html.contains("非持久化审计证据"));
    assert!(html.contains("不是持久化审计证据"));
    assert!(html.contains("process memory only"));
    assert!(html.contains("lost on process restart"));
    assert!(html.contains("批量只编排既有夹具"));
    assert!(html.contains("不构成安全验收"));
}

#[test]
fn red_p7_02_existing_scenario_contract_preserved() {
    let html = page_html();
    for id in [
        "origin-isolation",
        "ssrf-guard",
        "credential-broker",
        "resource-limits",
        "network-broker",
        "sandbox-admission",
        "handoff",
        "page-ownership",
    ] {
        let attr = format!("data-scenario=\"{id}\"");
        assert!(html.contains(&attr), "missing {}", attr);
    }
    assert!(html.contains("'/api/scenarios'"));
    assert!(html.contains("'/api/run'"));
    assert!(html.contains("fetch('/api/run', {"));
    assert!(html.contains("SCENARIOS.indexOf(id) < 0"));
    assert!(html.contains("var SCENARIOS = ['origin-isolation'"));
    assert!(html.contains("id=\"steps\""));
    assert!(html.contains("id=\"output\""));
}

#[test]
fn red_p7_02_batch_buttons_wired_to_handlers() {
    let html = page_html();
    assert!(html.contains("addEventListener('click'"));
    assert!(html.contains("runBatch("));
    assert!(html.contains("loadRuns("));
    assert!(html.contains("loadReport("));
    assert!(html.contains("resetSession("));
    assert!(html.contains("document.getElementById('btn-run-batch').addEventListener('click'"));
    assert!(html.contains("document.getElementById('btn-runs').addEventListener('click'"));
    assert!(html.contains("document.getElementById('btn-report').addEventListener('click'"));
    assert!(html.contains("document.getElementById('btn-reset').addEventListener('click'"));
    assert!(html.contains("async function loadRuns()"));
    assert!(html.contains("async function loadReport()"));
    assert!(html.contains("async function resetSession()"));
}
