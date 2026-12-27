//! P8-02 边界声明（中文）：受控进程内夹具；不是浏览器 / 无头浏览器 / DOM 或 JS 引擎 /
//! 沙箱 / 安全验收；仅监听本地回环地址，供 AI 调用展示。会话记录与可复现摘要仅驻留
//! 进程内存，进程重启即丢失，不是持久化审计证据。本测试只检查内嵌 HTML 字符串常量，
//! 不启动进程、不联网、不执行 DOM/JS，不构成浏览器兼容、安全验收或持久化审计证据。
//!
//! Fixture boundary (English): controlled in-process fixture; NOT browser / headless
//! browser / DOM or JS engine / sandbox / security acceptance; loopback-only listener
//! for AI invocation display. Session records and the reproducibility digest live in
//! process memory only and are lost on process restart; they are NOT durable audit
//! evidence. These regressions only inspect the embedded HTML string constant: no
//! process is started, no network is used, no DOM/JS engine runs, and this is not
//! evidence of browser compatibility, security acceptance, or durable auditing.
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
fn red_p8_02_contract_panel_buttons_present() {
    let html = page_html();
    assert!(html.contains("AI 契约与可复现快照 / AI contract &amp; transcript"));
    for id in [
        "btn-contract",
        "btn-transcript",
        "btn-verify",
        "compare-digest",
        "contract",
        "transcript",
    ] {
        let attr = format!("id=\"{id}\"");
        assert!(html.contains(&attr), "missing {}", attr);
    }
    for label in ["Contract", "Transcript", "Verify digest"] {
        assert!(html.contains(label), "missing label {}", label);
    }
    assert!(html.contains(
        "var CONTRACT_ENDPOINTS = ['/api/contract', '/api/transcript', '/api/compare'];"
    ));
}

#[test]
fn red_p8_02_contract_endpoints_listed() {
    let html = page_html();
    for desc in [
        "GET /api/contract",
        "GET /api/transcript",
        "POST /api/compare",
        "GET /api/runs?kind=single|batch&limit=N",
    ] {
        assert!(html.contains(desc), "missing endpoint description {}", desc);
    }
    for path in ["'/api/contract'", "'/api/transcript'", "'/api/compare'"] {
        assert!(html.contains(path), "missing {}", path);
    }
}

#[test]
fn red_p8_02_contract_requests_use_expected_endpoints() {
    let html = page_html();
    assert!(html.contains("async function loadContract()"));
    assert!(html.contains("var response = await fetch('/api/contract', {"));
    assert!(html.contains("setStatus('Contract -> '"));
    assert!(html.contains("contract.textContent = JSON.stringify(data, null, 2);"));
    assert!(html.contains("async function loadTranscript()"));
    assert!(html.contains("var response = await fetch('/api/transcript', {"));
    assert!(html.contains("setStatus('Transcript -> '"));
    assert!(html.contains("transcript.textContent = JSON.stringify(data, null, 2);"));
    assert!(html.contains("async function verifyDigest()"));
    assert!(html.contains("var response = await fetch('/api/compare', {"));
    assert!(html.contains("method: 'POST',"));
    assert!(html.contains("headers: {'Content-Type': 'application/json'},"));
    assert!(html.contains("body: JSON.stringify({digest: digest}),"));
    assert!(html.contains("setStatus('Compare -> '"));
}

#[test]
fn red_p8_02_verify_digest_ui_wiring() {
    let html = page_html();
    assert!(html.contains("document.getElementById('compare-digest').value.trim()"));
    assert!(html.contains("/^[0-9a-f]{64}$/.test(digest)"));
    assert!(html.contains("document.getElementById('btn-contract').addEventListener('click'"));
    assert!(html.contains("document.getElementById('btn-transcript').addEventListener('click'"));
    assert!(html.contains("document.getElementById('btn-verify').addEventListener('click'"));
    assert!(html.contains("loadContract()"));
    assert!(html.contains("loadTranscript()"));
    assert!(html.contains("verifyDigest()"));
}

#[test]
fn red_p8_02_contract_render_uses_text_content_only() {
    let html = page_html();
    assert!(html.contains("textContent"));
    assert!(html.contains("document.createElement"));
    assert!(html.contains("contract.textContent = JSON.stringify(data, null, 2);"));
    assert!(html.contains("transcript.textContent = JSON.stringify(data, null, 2);"));
    for needle in [
        ["inner", "HTML"].concat(),
        ["ev", "al"].concat(),
        ["document", ".write"].concat(),
    ] {
        assert!(!html.contains(needle.as_str()), "unsafe token present");
    }
}

#[test]
fn red_p8_02_no_external_urls_or_eval() {
    let html = page_html();
    for needle in forbidden_tokens() {
        assert!(
            !html.contains(needle.as_str()),
            "forbidden token present in fixture page"
        );
    }
}

#[test]
fn red_p8_02_boundary_banner_and_non_durable_notice_preserved() {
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
    assert!(html.contains("可复现摘要"));
    assert!(html.contains("reproducibility checksum"));
    assert!(html.contains("NOT durable audit evidence"));
    assert!(html.contains("digest"));
}

#[test]
fn red_p8_02_existing_batch_and_scenario_contract_preserved() {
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
        let button_id = format!("id=\"btn-scenario-{id}\"");
        assert!(html.contains(&button_id), "missing {}", button_id);
    }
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
    assert!(html.contains("夹具场景工作台 / Fixture scenarios"));
    assert!(html.contains("Run all scenarios"));
    assert!(html.contains(
        "var BATCH_ENDPOINTS = ['/api/run-batch', '/api/runs', '/api/report', '/api/reset'];"
    ));
    assert!(html.contains("var SCENARIOS = ['origin-isolation', 'ssrf-guard'"));
    assert!(html.contains("GET /api/scenarios"));
    assert!(html.contains("POST /api/run"));
    assert!(html.contains("POST /api/run-batch"));
    assert!(html.contains("GET /api/runs"));
    assert!(html.contains("GET /api/report"));
    assert!(html.contains("POST /api/reset"));
    assert!(html.contains("id=\"steps\""));
    assert!(html.contains("id=\"output\""));
}
