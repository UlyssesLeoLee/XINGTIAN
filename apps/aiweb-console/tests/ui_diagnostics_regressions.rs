//! P9-02 边界声明（中文）：受控进程内夹具；不是浏览器 / 无头浏览器 / DOM 或 JS 引擎 /
//! 沙箱 / 安全验收；仅监听本地回环地址，供 AI 调用展示。快照导出、步骤级轨迹与摘要仅
//! 是当前进程内会话的可复现性校验值（reproducibility checksum），驻留进程内存，进程重启
//! 即丢失，NOT durable audit evidence，不是持久化审计证据。本测试只检查内嵌 HTML 字符串
//! 常量，不启动进程、不联网、不执行 DOM/JS，不构成浏览器兼容、安全验收或持久化审计证据。
//!
//! Fixture boundary (English): controlled in-process fixture; NOT browser / headless
//! browser / DOM or JS engine / sandbox / security acceptance; loopback-only listener
//! for AI invocation display. Exported snapshots, step-level traces and digests are
//! reproducibility checksums for the current in-process session only; they live in
//! process memory, are lost on restart, and are NOT durable audit evidence. These
//! regressions only inspect the embedded HTML string constant: no process is started,
//! no network is used, no DOM/JS engine runs, and this is not evidence of browser
//! compatibility, security acceptance, or durable auditing.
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
fn red_p9_02_diagnostics_panel_buttons_present() {
    let html = page_html();
    assert!(html.contains("快照导出与轨迹诊断 / Snapshot export &amp; trace diagnostics"));
    for id in [
        "btn-export",
        "btn-trace",
        "btn-verify-snapshot",
        "btn-import",
        "btn-diff",
        "snapshot-input",
        "compare-input",
        "diagnostics",
    ] {
        let attr = format!("id=\"{id}\"");
        assert!(html.contains(&attr), "missing {}", attr);
    }
    for label in [
        "Export",
        "Trace",
        "Verify snapshot",
        "Import snapshot",
        "Diff snapshots",
    ] {
        assert!(html.contains(label), "missing label {}", label);
    }
    assert!(html.contains(
        "var TRACE_ENDPOINTS = ['/api/trace', '/api/export', '/api/verify', '/api/import', '/api/diff', '/api/contract-p9'];"
    ));
}

#[test]
fn red_p9_02_diagnostics_endpoints_listed() {
    let html = page_html();
    for desc in [
        "GET /api/trace",
        "GET /api/export",
        "POST /api/verify",
        "POST /api/import",
        "POST /api/diff",
        "GET /api/contract-p9",
    ] {
        assert!(html.contains(desc), "missing endpoint description {}", desc);
    }
    for path in [
        "'/api/trace'",
        "'/api/export'",
        "'/api/verify'",
        "'/api/import'",
        "'/api/diff'",
        "'/api/contract-p9'",
    ] {
        assert!(html.contains(path), "missing {}", path);
    }
}

#[test]
fn red_p9_02_diagnostics_requests_use_expected_endpoints() {
    let html = page_html();
    assert!(html.contains("async function exportSnapshot()"));
    assert!(html.contains("var response = await fetch('/api/export', {"));
    assert!(html.contains("setStatus('Export -> '"));
    assert!(html.contains(
        "document.getElementById('snapshot-input').value = JSON.stringify(data, null, 2);"
    ));
    assert!(html.contains("async function loadTrace()"));
    assert!(html.contains("var response = await fetch('/api/trace', {"));
    assert!(html.contains("setStatus('Trace -> '"));
    assert!(html.contains("async function verifySnapshot()"));
    assert!(html.contains("var response = await fetch('/api/verify', {"));
    assert!(html.contains("method: 'POST',"));
    assert!(html.contains("headers: {'Content-Type': 'application/json'},"));
    assert!(html.contains("body: JSON.stringify({snapshot: snapshot}),"));
    assert!(html.contains("setStatus('Verify snapshot -> '"));
    assert!(html.contains("async function importSnapshot()"));
    assert!(html.contains("var response = await fetch('/api/import', {"));
    assert!(html.contains("body: JSON.stringify({snapshot: snapshot}),"));
    assert!(html.contains("setStatus('Import snapshot -> '"));
    assert!(html.contains("async function diffSnapshots()"));
    assert!(html.contains("var response = await fetch('/api/diff', {"));
    assert!(html.contains("body: JSON.stringify({left: snapshot, right: compare}),"));
    assert!(html.contains("setStatus('Diff snapshots -> '"));
    assert!(html.contains("diagnostics.textContent = JSON.stringify(data, null, 2);"));
}

#[test]
fn red_p9_02_export_import_diff_ui_wiring() {
    let html = page_html();
    assert!(html.contains("document.getElementById('snapshot-input').value.trim()"));
    assert!(html.contains("document.getElementById('compare-input').value.trim()"));
    assert!(html.contains("if (!snapshot) {"));
    assert!(html.contains("if (!snapshot || !compare) {"));
    assert!(html.contains("setStatus('Verify snapshot rejected: snapshot input is empty')"));
    assert!(html.contains("setStatus('Import snapshot rejected: snapshot input is empty')"));
    assert!(html.contains(
        "setStatus('Diff snapshots rejected: snapshot and compare inputs are required')"
    ));
    assert!(html.contains("document.getElementById('btn-export').addEventListener('click'"));
    assert!(html.contains("document.getElementById('btn-trace').addEventListener('click'"));
    assert!(
        html.contains("document.getElementById('btn-verify-snapshot').addEventListener('click'")
    );
    assert!(html.contains("document.getElementById('btn-import').addEventListener('click'"));
    assert!(html.contains("document.getElementById('btn-diff').addEventListener('click'"));
    assert!(html.contains("exportSnapshot()"));
    assert!(html.contains("loadTrace()"));
    assert!(html.contains("verifySnapshot()"));
    assert!(html.contains("importSnapshot()"));
    assert!(html.contains("diffSnapshots()"));
}

#[test]
fn red_p9_02_diagnostics_render_uses_text_content_only() {
    let html = page_html();
    assert!(html.contains("textContent"));
    assert!(html.contains("document.createElement"));
    assert!(html.contains("diagnostics.textContent = JSON.stringify(data, null, 2);"));
    for needle in [
        ["inner", "HTML"].concat(),
        ["ev", "al"].concat(),
        ["document", ".write"].concat(),
    ] {
        assert!(!html.contains(needle.as_str()), "unsafe token present");
    }
}

#[test]
fn red_p9_02_no_external_urls_or_eval() {
    let html = page_html();
    for needle in forbidden_tokens() {
        assert!(
            !html.contains(needle.as_str()),
            "forbidden token present in fixture page"
        );
    }
}

#[test]
fn red_p9_02_boundary_banner_and_non_durable_notice_preserved() {
    let html = page_html();
    assert!(html.contains("非浏览器 / 非安全验收 / 仅夹具展示"));
    assert!(
        html.contains("controlled in-process fixture; NOT browser / sandbox / security acceptance")
    );
    assert!(html.contains("localhost-only"));
    assert!(html.contains("Localhost-only console for AI invocation"));
    assert!(html.contains("不加载真实网页"));
    assert!(html.contains("快照导出"));
    assert!(html.contains("步骤级轨迹"));
    assert!(html.contains("reproducibility checksum"));
    assert!(html.contains("NOT durable audit evidence"));
    assert!(html.contains("进程内存"));
    assert!(html.contains("重启即丢失"));
    assert!(html.contains("非持久化审计证据"));
    assert!(html.contains("不是持久化审计证据"));
    assert!(html.contains("process memory only"));
    assert!(html.contains("lost on process restart"));
}

#[test]
fn red_p9_02_existing_p8_panels_preserved() {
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
    assert!(html.contains("批量与会话记录 / Batch &amp; session log"));
    assert!(html.contains("AI 契约与可复现快照 / AI contract &amp; transcript"));
    assert!(html.contains("夹具场景工作台 / Fixture scenarios"));
    assert!(html.contains("Run all scenarios"));
    assert!(html.contains(
        "var BATCH_ENDPOINTS = ['/api/run-batch', '/api/runs', '/api/report', '/api/reset'];"
    ));
    assert!(html.contains(
        "var CONTRACT_ENDPOINTS = ['/api/contract', '/api/transcript', '/api/compare'];"
    ));
    assert!(html.contains("setStatus('Compare -> '"));
    assert!(html.contains("document.getElementById('btn-verify').addEventListener('click'"));
    assert!(html.contains("id=\"steps\""));
    assert!(html.contains("id=\"output\""));
}
