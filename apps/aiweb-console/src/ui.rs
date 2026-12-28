//! P5-02：本地 Web 夹具控制台的内嵌 HTML 页面。
//!
//! 中文：这是受控进程内夹具（controlled in-process fixture）；仅供 AI 调用与展示夹具状态。
//! 页面运行在用户自己的浏览器中，只是夹具状态展示，不加载真实网页，不发起外部请求。
//! 它不是浏览器、无头浏览器实现、DOM/JS 引擎、沙箱或安全边界；不构成浏览器兼容性或安全验收证据。
//!
//! English: Controlled in-process fixture only. The page is a localhost-only console for AI
//! invocation and fixture-state display; it loads no real page and makes no outbound request.
//! It is NOT a browser, headless browser, sandbox, security boundary, engine DOM/JS implementation,
//! or evidence of browser compatibility or security acceptance.

#[allow(dead_code)]
pub fn page_html() -> &'static str {
    const HTML: &str = r####"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>AIWEB fixture console</title>
<style>
:root { color-scheme: dark; }
* { box-sizing: border-box; }
body {
  margin: 0;
  min-height: 100vh;
  padding-bottom: 64px;
  font-family: system-ui, -apple-system, "Segoe UI", sans-serif;
  background: #0b1020;
  color: #e6edf3;
}
.banner {
  padding: 14px 18px;
  border-bottom: 2px solid #f0b429;
  background: #3a2600;
  display: flex;
  flex-wrap: wrap;
  gap: 8px 18px;
  align-items: baseline;
}
.banner strong { color: #ffd166; font-size: 1.05rem; letter-spacing: .03em; }
.banner span { color: #ffe8b3; font-size: .92rem; }
main { max-width: 980px; margin: 0 auto; padding: 18px; }
h1 { margin: 0 0 8px; font-size: 1.55rem; }
h2 { margin: 0 0 12px; font-size: 1.1rem; color: #9ecbff; }
h3 { margin: 0 0 8px; font-size: .98rem; color: #9ecbff; }
p { line-height: 1.6; color: #c9d1d9; }
.log-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 14px; }
.panel {
  margin: 14px 0;
  padding: 14px;
  border: 1px solid #30363d;
  border-radius: 10px;
  background: #111827;
}
.buttons { display: flex; flex-wrap: wrap; gap: 10px; margin-bottom: 14px; }
button {
  border: 1px solid #4b6cb7;
  border-radius: 7px;
  padding: 8px 14px;
  background: #1f3a68;
  color: #f0f6fc;
  font: inherit;
  cursor: pointer;
}
button:hover { background: #2a4f8a; }
button:focus-visible, input:focus-visible { outline: 2px solid #79c0ff; outline-offset: 2px; }
.invoke-row { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }
label { color: #c9d1d9; }
input {
  flex: 1 1 320px;
  min-width: 220px;
  border: 1px solid #30363d;
  border-radius: 7px;
  padding: 8px 10px;
  background: #0d1424;
  color: #e6edf3;
  font: inherit;
}
.hint { font-size: .9rem; color: #8b949e; }
code { padding: 2px 6px; border-radius: 5px; background: #0d1424; color: #a5d6ff; }
pre#output {
  min-height: 320px;
  max-height: 52vh;
  overflow: auto;
  margin: 0;
  padding: 12px;
  border: 1px solid #30363d;
  border-radius: 8px;
  background: #070b14;
  color: #d6e4ff;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: .9rem;
  line-height: 1.45;
  white-space: pre-wrap;
  word-break: break-word;
}
pre#runs, pre#report {
  min-height: 120px;
  max-height: 40vh;
  overflow: auto;
  margin: 0;
  padding: 12px;
  border: 1px solid #30363d;
  border-radius: 8px;
  background: #070b14;
  color: #d6e4ff;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: .9rem;
  line-height: 1.45;
  white-space: pre-wrap;
  word-break: break-word;
}
pre#contract, pre#transcript {
  min-height: 120px;
  max-height: 40vh;
  overflow: auto;
  margin: 0;
  padding: 12px;
  border: 1px solid #30363d;
  border-radius: 8px;
  background: #070b14;
  color: #d6e4ff;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: .9rem;
  line-height: 1.45;
  white-space: pre-wrap;
  word-break: break-word;
}
pre#diagnostics {
  min-height: 120px;
  max-height: 40vh;
  overflow: auto;
  margin: 0;
  padding: 12px;
  border: 1px solid #30363d;
  border-radius: 8px;
  background: #070b14;
  color: #d6e4ff;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: .9rem;
  line-height: 1.45;
  white-space: pre-wrap;
  word-break: break-word;
}
.steps { display: flex; flex-direction: column; gap: 8px; }
.steps .hint { margin: 0; }
.step-row {
  padding: 8px 10px;
  border: 1px solid #30363d;
  border-radius: 7px;
  background: #0d1424;
}
.step-head { display: flex; flex-wrap: wrap; gap: 8px; align-items: baseline; }
.step-index { color: #8b949e; font-size: .85rem; }
.step-name { color: #a5d6ff; font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; }
.step-field { color: #c9d1d9; font-size: .9rem; line-height: 1.5; }
footer#status {
  position: fixed;
  left: 0;
  right: 0;
  bottom: 0;
  padding: 12px 18px;
  border-top: 1px solid #30363d;
  background: #111827;
  color: #7ee787;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: .9rem;
}
</style>
</head>
<body>
<div class="banner" role="alert">
  <strong>非浏览器 / 非安全验收 / 仅夹具展示</strong>
  <span>controlled in-process fixture; NOT browser / sandbox / security acceptance</span>
</div>
<main>
  <h1>AIWEB fixture console</h1>
  <p>localhost-only 控制台：供 AI 调用与展示夹具状态；不加载真实网页，不发起外部请求。</p>
  <p>Localhost-only console for AI invocation and fixture-state display; no real page is loaded.</p>

  <section class="panel">
    <h2>夹具调用</h2>
    <div class="buttons">
      <button id="btn-health" type="button">Health</button>
      <button id="btn-capabilities" type="button">Capabilities</button>
      <button id="btn-demo" type="button">Demo (CAS)</button>
      <button id="btn-task" type="button">Task demo</button>
      <button id="btn-status" type="button">Status demo</button>
    </div>
    <div class="invoke-row">
      <label for="command">自定义命令</label>
      <input id="command" type="text" autocomplete="off" spellcheck="false" placeholder="capabilities | demo | task-demo | status-demo">
      <button id="btn-invoke" type="button">Invoke</button>
    </div>
    <p class="hint">仅允许：capabilities / demo / task-demo / status-demo；POST 请求头固定为 Content-Type: application/json。</p>
  </section>

  <section class="panel" id="scenario-panel">
    <h2>夹具场景工作台 / Fixture scenarios</h2>
    <p class="hint">场景只编排进程内夹具，不是安全验收，不加载真实网页。</p>
    <p class="hint">Scenario controls only orchestrate the in-process fixture; not security acceptance, and no real page is loaded.</p>
    <div class="buttons" id="scenario-buttons">
      <button id="btn-scenarios" type="button">Scenarios</button>
      <button id="btn-scenario-origin-isolation" type="button" data-scenario="origin-isolation">origin-isolation</button>
      <button id="btn-scenario-ssrf-guard" type="button" data-scenario="ssrf-guard">ssrf-guard</button>
      <button id="btn-scenario-credential-broker" type="button" data-scenario="credential-broker">credential-broker</button>
      <button id="btn-scenario-resource-limits" type="button" data-scenario="resource-limits">resource-limits</button>
      <button id="btn-scenario-network-broker" type="button" data-scenario="network-broker">network-broker</button>
      <button id="btn-scenario-sandbox-admission" type="button" data-scenario="sandbox-admission">sandbox-admission</button>
      <button id="btn-scenario-handoff" type="button" data-scenario="handoff">handoff</button>
      <button id="btn-scenario-page-ownership" type="button" data-scenario="page-ownership">page-ownership</button>
    </div>
    <div id="steps" class="steps"><p class="hint">尚未运行场景 / no scenario run yet。</p></div>
  </section>

  <section class="panel" id="batch-panel">
    <h2>批量与会话记录 / Batch &amp; session log</h2>
    <p class="hint">批量只编排既有夹具，不构成安全验收、不加载真实网页。</p>
    <p class="hint">Batch only orchestrates existing fixtures; not security acceptance, and no real page is loaded.</p>
    <p class="hint">会话记录仅驻留进程内存，进程重启即丢失，不是持久化审计证据（非持久化审计证据）。</p>
    <p class="hint">Session records live in process memory only and are lost on process restart; they are not persistent audit evidence.</p>
    <div class="buttons">
      <button id="btn-run-batch" type="button" data-batch-action="run-batch">Run all scenarios</button>
      <button id="btn-runs" type="button" data-batch-action="runs">Runs</button>
      <button id="btn-report" type="button" data-batch-action="report">Report</button>
      <button id="btn-reset" type="button" data-batch-action="reset">Reset</button>
    </div>
    <div class="log-grid">
      <div>
        <h3>运行记录 / Runs</h3>
        <pre id="runs">no runs yet / 暂无运行记录</pre>
      </div>
      <div>
        <h3>批量报告 / Report</h3>
        <pre id="report">no report yet / 暂无报告</pre>
      </div>
    </div>
  </section>

  <section class="panel" id="contract-panel">
    <h2>AI 契约与可复现快照 / AI contract &amp; transcript</h2>
    <p class="hint">可复现摘要（reproducibility checksum）仅是当前进程内会话的可复现性校验值，驻留进程内存，进程重启即丢失，NOT durable audit evidence，不是持久化审计证据（非持久化审计证据）。</p>
    <p class="hint">The digest is a reproducibility checksum for the current in-process session only; it lives in process memory, is lost on restart, and is NOT durable audit evidence. No real page is loaded.</p>
    <p class="endpoints"><code>GET /api/contract</code> <code>GET /api/transcript</code> <code>POST /api/compare</code> <code>GET /api/runs?kind=single|batch&limit=N</code></p>
    <div class="buttons">
      <button id="btn-contract" type="button">Contract</button>
      <button id="btn-transcript" type="button">Transcript</button>
    </div>
    <div class="invoke-row">
      <label for="compare-digest">Compare digest (64 lowercase hex)</label>
      <input id="compare-digest" type="text" autocomplete="off" spellcheck="false" placeholder="64 lowercase hex digest">
      <button id="btn-verify" type="button">Verify digest</button>
    </div>
    <div class="log-grid">
      <div>
        <h3>AI 契约 / Contract</h3>
        <pre id="contract">no contract yet / 暂无契约</pre>
      </div>
      <div>
        <h3>可复现快照 / Transcript</h3>
        <pre id="transcript">no transcript yet / 暂无快照</pre>
      </div>
    </div>
  </section>

  <section class="panel" id="diagnostics-panel">
    <h2>快照导出与轨迹诊断 / Snapshot export &amp; trace diagnostics</h2>
    <p class="hint">快照导出与步骤级轨迹（含摘要）仅是当前进程内会话的可复现性校验值（reproducibility checksum），驻留进程内存，进程重启即丢失，NOT durable audit evidence，不是持久化审计证据（非持久化审计证据）。</p>
    <p class="hint">Exported snapshots, step-level traces and digests are reproducibility checksums for the current in-process session only; they live in process memory, are lost on restart, and are NOT durable audit evidence. No real page is loaded.</p>
    <p class="endpoints"><code>GET /api/trace</code> <code>GET /api/export</code> <code>POST /api/verify</code> <code>POST /api/import</code> <code>POST /api/diff</code> <code>GET /api/contract-p9</code></p>
    <div class="buttons">
      <button id="btn-export" type="button" data-diagnostics-action="export">Export</button>
      <button id="btn-trace" type="button" data-diagnostics-action="trace">Trace</button>
      <button id="btn-verify-snapshot" type="button" data-diagnostics-action="verify-snapshot">Verify snapshot</button>
      <button id="btn-import" type="button" data-diagnostics-action="import">Import snapshot</button>
      <button id="btn-diff" type="button" data-diagnostics-action="diff">Diff snapshots</button>
    </div>
    <div class="invoke-row">
      <label for="snapshot-input">Snapshot JSON</label>
      <input id="snapshot-input" type="text" autocomplete="off" spellcheck="false" placeholder="snapshot JSON from Export">
    </div>
    <div class="invoke-row">
      <label for="compare-input">Compare snapshot JSON</label>
      <input id="compare-input" type="text" autocomplete="off" spellcheck="false" placeholder="second snapshot JSON for Diff snapshots">
    </div>
    <h3>轨迹诊断 / Trace diagnostics</h3>
    <pre id="diagnostics">no diagnostics yet / 暂无诊断输出</pre>
  </section>

  <section class="panel">
    <h2>JSON 输出</h2>
    <pre id="output">fixture console ready
{}
</pre>
  </section>

  <section class="panel">
    <h2>本地端点</h2>
    <p class="endpoints"><code>GET /</code> <code>GET /api/health</code> <code>GET /api/capabilities</code> <code>POST /api/invoke</code> <code>GET /api/scenarios</code> <code>POST /api/run</code> <code>POST /api/run-batch</code> <code>GET /api/runs</code> <code>GET /api/report</code> <code>POST /api/reset</code></p>
  </section>
</main>
<footer id="status" role="status" aria-live="polite">HTTP 状态：idle</footer>
<script>
(function () {
  'use strict';
  var ENDPOINTS = ['/', '/api/health', '/api/capabilities', '/api/invoke', '/api/scenarios', '/api/run', '/api/run-batch', '/api/runs', '/api/report', '/api/reset'];
  var BATCH_ENDPOINTS = ['/api/run-batch', '/api/runs', '/api/report', '/api/reset'];
  var CONTRACT_ENDPOINTS = ['/api/contract', '/api/transcript', '/api/compare'];
  var TRACE_ENDPOINTS = ['/api/trace', '/api/export', '/api/verify', '/api/import', '/api/diff', '/api/contract-p9'];
  var ALLOWED = ['capabilities', 'demo', 'task-demo', 'status-demo'];
  var SCENARIOS = ['origin-isolation', 'ssrf-guard', 'credential-broker', 'resource-limits', 'network-broker', 'sandbox-admission', 'handoff', 'page-ownership'];
  var output = document.getElementById('output');
  var status = document.getElementById('status');
  var input = document.getElementById('command');
  var stepsContainer = document.getElementById('steps');
  var runs = document.getElementById('runs');
  var report = document.getElementById('report');
  var contract = document.getElementById('contract');
  var transcript = document.getElementById('transcript');
  var diagnostics = document.getElementById('diagnostics');

  function setStatus(text) {
    status.textContent = 'HTTP 状态：' + text;
  }

  function render(value) {
    if (typeof value === 'string') {
      output.textContent = value;
      return;
    }
    try {
      output.textContent = JSON.stringify(value, null, 2);
    } catch (err) {
      output.textContent = String(value);
    }
  }

  async function readBody(response) {
    var text = await response.text();
    try {
      return JSON.parse(text);
    } catch (err) {
      return { raw: text };
    }
  }

  async function finish(label, response) {
    var body = await readBody(response);
    render(body);
    setStatus(label + ' -> ' + response.status + ' ' + response.statusText);
  }

  async function health() {
    setStatus('Health requesting');
    try {
      var response = await fetch('/api/health');
      await finish('Health', response);
    } catch (err) {
      output.textContent = String(err);
      setStatus('Health request failed');
    }
  }

  async function capabilities() {
    setStatus('Capabilities requesting');
    try {
      var response = await fetch('/api/capabilities');
      await finish('Capabilities', response);
    } catch (err) {
      output.textContent = String(err);
      setStatus('Capabilities request failed');
    }
  }

  async function invoke(command) {
    if (ALLOWED.indexOf(command) < 0) {
      output.textContent = 'rejected command: ' + command + '\nallowed: ' + ALLOWED.join(', ');
      setStatus('Invoke rejected by fixture UI');
      return;
    }
    setStatus('Invoke ' + command + ' requesting');
    try {
      var response = await fetch('/api/invoke', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({command:command})
      });
      await finish('Invoke ' + command, response);
    } catch (err) {
      output.textContent = String(err);
      setStatus('Invoke ' + command + ' request failed');
    }
  }

  function stepValue(item, field) {
    if (item && item[field] !== undefined && item[field] !== null) {
      return String(item[field]);
    }
    return '';
  }

  function renderSteps(body) {
    if (!stepsContainer) {
      return;
    }
    stepsContainer.textContent = '';
    var steps = body && Array.isArray(body.steps) ? body.steps : null;
    if (!steps) {
      var note = document.createElement('p');
      note.className = 'hint';
      note.textContent = '响应不含 steps 数组 / response has no steps array.';
      stepsContainer.appendChild(note);
      return;
    }
    if (steps.length === 0) {
      var empty = document.createElement('p');
      empty.className = 'hint';
      empty.textContent = '场景未返回步骤 / scenario returned no steps.';
      stepsContainer.appendChild(empty);
      return;
    }
    steps.forEach(function (item, index) {
      var row = document.createElement('div');
      row.className = 'step-row';
      var head = document.createElement('div');
      head.className = 'step-head';
      var stepIndex = document.createElement('span');
      stepIndex.className = 'step-index';
      stepIndex.textContent = 'step ' + (index + 1);
      var stepName = document.createElement('span');
      stepName.className = 'step-name';
      stepName.textContent = stepValue(item, 'step');
      head.appendChild(stepIndex);
      head.appendChild(stepName);
      row.appendChild(head);
      var fields = ['expected', 'outcome', 'detail'];
      fields.forEach(function (field) {
        var line = document.createElement('div');
        line.className = 'step-field';
        line.textContent = field + ': ' + stepValue(item, field);
        row.appendChild(line);
      });
      stepsContainer.appendChild(row);
    });
  }

  async function listScenarios() {
    setStatus('Scenarios requesting');
    try {
      var response = await fetch('/api/scenarios');
      var body = await readBody(response);
      renderStepList(body);
      render(body);
      setStatus('Scenarios -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      output.textContent = String(err);
      setStatus('Scenarios request failed');
    }
  }

  function renderStepList(body) {
    if (!stepsContainer) {
      return;
    }
    stepsContainer.textContent = '';
    var items = body && Array.isArray(body.scenarios) ? body.scenarios : null;
    if (!items) {
      return;
    }
    items.forEach(function (item) {
      var row = document.createElement('div');
      row.className = 'step-row';
      var name = document.createElement('span');
      name.className = 'step-name';
      var id = typeof item === 'string' ? item : stepValue(item, 'id');
      var title = typeof item === 'string' ? '' : stepValue(item, 'title');
      name.textContent = title ? id + ' — ' + title : id;
      row.appendChild(name);
      stepsContainer.appendChild(row);
    });
  }

  async function runScenario(id) {
    if (SCENARIOS.indexOf(id) < 0) {
      output.textContent = 'rejected scenario: ' + id;
      setStatus('Scenario rejected by fixture UI');
      return;
    }
    setStatus('Scenario ' + id + ' requesting');
    try {
      var response = await fetch('/api/run', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({scenario: id})
      });
      var body = await readBody(response);
      renderSteps(body);
      render(body);
      setStatus('Scenario ' + id + ' -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      output.textContent = String(err);
      setStatus('Scenario ' + id + ' request failed');
    }
  }

  async function runBatch(body) {
    setStatus('Batch requesting');
    try {
      var response = await fetch('/api/run-batch', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: body
      });
      var data = await readBody(response);
      render(data);
      setStatus('Batch -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      output.textContent = String(err);
      setStatus('Batch request failed');
    }
  }

  async function loadRuns() {
    setStatus('Runs requesting');
    try {
      var response = await fetch('/api/runs');
      var data = await readBody(response);
      runs.textContent = JSON.stringify(data, null, 2);
      setStatus('Runs -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      runs.textContent = String(err);
      setStatus('Runs request failed');
    }
  }

  async function loadReport() {
    setStatus('Report requesting');
    try {
      var response = await fetch('/api/report');
      var data = await readBody(response);
      report.textContent = JSON.stringify(data, null, 2);
      setStatus('Report -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      report.textContent = String(err);
      setStatus('Report request failed');
    }
  }

  async function resetSession() {
    setStatus('Reset requesting');
    try {
      var response = await fetch('/api/reset', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: '{}'
      });
      var data = await readBody(response);
      runs.textContent = '';
      report.textContent = '';
      render(data);
      setStatus('Reset -> ' + response.status + ' ' + response.statusText + ' (in-memory session cleared)');
    } catch (err) {
      runs.textContent = '';
      report.textContent = '';
      output.textContent = String(err);
      setStatus('Reset request failed');
    }
  }

  async function loadContract() {
    setStatus('Contract requesting');
    try {
      var response = await fetch('/api/contract', {
        method: 'GET',
        headers: {'Accept': 'application/json'}
      });
      var data = await readBody(response);
      contract.textContent = JSON.stringify(data, null, 2);
      setStatus('Contract -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      contract.textContent = String(err);
      setStatus('Contract request failed');
    }
  }

  async function loadTranscript() {
    setStatus('Transcript requesting');
    try {
      var response = await fetch('/api/transcript', {
        method: 'GET',
        headers: {'Accept': 'application/json'}
      });
      var data = await readBody(response);
      transcript.textContent = JSON.stringify(data, null, 2);
      setStatus('Transcript -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      transcript.textContent = String(err);
      setStatus('Transcript request failed');
    }
  }

  async function verifyDigest() {
    var digest = document.getElementById('compare-digest').value.trim();
    if (!/^[0-9a-f]{64}$/.test(digest)) {
      setStatus('Compare rejected: digest must be 64 lowercase hex characters');
      return;
    }
    setStatus('Compare requesting');
    try {
      var response = await fetch('/api/compare', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({digest: digest}),
      });
      var data = await readBody(response);
      render(data);
      setStatus('Compare -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      output.textContent = String(err);
      setStatus('Compare request failed');
    }
  }

  async function exportSnapshot() {
    setStatus('Export requesting');
    try {
      var response = await fetch('/api/export', {
        method: 'GET',
        headers: {'Accept': 'application/json'}
      });
      var data = await readBody(response);
      document.getElementById('snapshot-input').value = JSON.stringify(data, null, 2);
      diagnostics.textContent = JSON.stringify(data, null, 2);
      setStatus('Export -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      diagnostics.textContent = String(err);
      setStatus('Export request failed');
    }
  }

  async function loadTrace() {
    setStatus('Trace requesting');
    try {
      var response = await fetch('/api/trace', {
        method: 'GET',
        headers: {'Accept': 'application/json'}
      });
      var data = await readBody(response);
      diagnostics.textContent = JSON.stringify(data, null, 2);
      setStatus('Trace -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      diagnostics.textContent = String(err);
      setStatus('Trace request failed');
    }
  }

  async function verifySnapshot() {
    var snapshot = document.getElementById('snapshot-input').value.trim();
    if (!snapshot) {
      setStatus('Verify snapshot rejected: snapshot input is empty');
      return;
    }
    setStatus('Verify snapshot requesting');
    try {
      var response = await fetch('/api/verify', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({snapshot: snapshot}),
      });
      var data = await readBody(response);
      diagnostics.textContent = JSON.stringify(data, null, 2);
      setStatus('Verify snapshot -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      diagnostics.textContent = String(err);
      setStatus('Verify snapshot request failed');
    }
  }

  async function importSnapshot() {
    var snapshot = document.getElementById('snapshot-input').value.trim();
    if (!snapshot) {
      setStatus('Import snapshot rejected: snapshot input is empty');
      return;
    }
    setStatus('Import snapshot requesting');
    try {
      var response = await fetch('/api/import', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({snapshot: snapshot}),
      });
      var data = await readBody(response);
      diagnostics.textContent = JSON.stringify(data, null, 2);
      setStatus('Import snapshot -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      diagnostics.textContent = String(err);
      setStatus('Import snapshot request failed');
    }
  }

  async function diffSnapshots() {
    var snapshot = document.getElementById('snapshot-input').value.trim();
    var compare = document.getElementById('compare-input').value.trim();
    if (!snapshot || !compare) {
      setStatus('Diff snapshots rejected: snapshot and compare inputs are required');
      return;
    }
    setStatus('Diff snapshots requesting');
    try {
      var response = await fetch('/api/diff', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({left: snapshot, right: compare}),
      });
      var data = await readBody(response);
      diagnostics.textContent = JSON.stringify(data, null, 2);
      setStatus('Diff snapshots -> ' + response.status + ' ' + response.statusText);
    } catch (err) {
      diagnostics.textContent = String(err);
      setStatus('Diff snapshots request failed');
    }
  }

  document.getElementById('btn-health').addEventListener('click', function () { health(); });
  document.getElementById('btn-capabilities').addEventListener('click', function () { capabilities(); });
  document.getElementById('btn-demo').addEventListener('click', function () { invoke('demo'); });
  document.getElementById('btn-task').addEventListener('click', function () { invoke('task-demo'); });
  document.getElementById('btn-status').addEventListener('click', function () { invoke('status-demo'); });
  document.getElementById('btn-invoke').addEventListener('click', function () { invoke(input.value.trim()); });
  document.getElementById('btn-scenarios').addEventListener('click', function () { listScenarios(); });
  document.querySelectorAll('[data-scenario]').forEach(function (button) {
    button.addEventListener('click', function () {
      runScenario(button.getAttribute('data-scenario'));
    });
  });
  document.getElementById('btn-run-batch').addEventListener('click', function () {
    runBatch(JSON.stringify({all: true}));
  });
  document.getElementById('btn-runs').addEventListener('click', function () { loadRuns(); });
  document.getElementById('btn-report').addEventListener('click', function () { loadReport(); });
  document.getElementById('btn-reset').addEventListener('click', function () { resetSession(); });
  document.getElementById('btn-contract').addEventListener('click', function () { loadContract(); });
  document.getElementById('btn-transcript').addEventListener('click', function () { loadTranscript(); });
  document.getElementById('btn-verify').addEventListener('click', function () { verifyDigest(); });
  document.getElementById('btn-export').addEventListener('click', function () { exportSnapshot(); });
  document.getElementById('btn-trace').addEventListener('click', function () { loadTrace(); });
  document.getElementById('btn-verify-snapshot').addEventListener('click', function () { verifySnapshot(); });
  document.getElementById('btn-import').addEventListener('click', function () { importSnapshot(); });
  document.getElementById('btn-diff').addEventListener('click', function () { diffSnapshots(); });
  input.addEventListener('keydown', function (event) {
    if (event.key === 'Enter') {
      invoke(input.value.trim());
    }
  });

  render({fixture:'ready', endpoints:ENDPOINTS, batchEndpoints:BATCH_ENDPOINTS, contractEndpoints:CONTRACT_ENDPOINTS, traceEndpoints:TRACE_ENDPOINTS, allowed:ALLOWED});
  setStatus('idle');
}());
</script>
</body>
</html>"####;
    HTML
}

#[cfg(test)]
mod tests {
    use super::page_html;

    #[test]
    fn doctype_charset_title_and_console_name() {
        let html = page_html();
        assert!(html.contains("<!doctype html>"));
        assert!(html.contains("<meta charset=\"utf-8\">"));
        assert!(html.contains("<title>"));
        assert!(html.contains("AIWEB fixture console"));
        assert!(html.contains("</title>"));
    }

    #[test]
    fn boundary_banner_is_bilingual() {
        let html = page_html();
        assert!(html.contains("非浏览器 / 非安全验收 / 仅夹具展示"));
        assert!(html.contains(
            "controlled in-process fixture; NOT browser / sandbox / security acceptance"
        ));
        assert!(html.contains("localhost-only"));
        assert!(html.contains("不加载真实网页"));
        assert!(html.contains("Localhost-only console for AI invocation"));
    }

    #[test]
    fn no_external_urls_or_remote_assets() {
        let html = page_html();
        let schemes = [["http", "://"].concat(), ["https", "://"].concat()];
        for scheme in schemes {
            assert!(!html.contains(scheme.as_str()), "external scheme present");
        }
        let remote_hints = [
            ["<", "link"].concat(),
            ["<script", " src"].concat(),
            ["@", "import"].concat(),
            ["url", "("].concat(),
        ];
        for hint in remote_hints {
            assert!(!html.contains(hint.as_str()), "remote asset hint present");
        }
    }

    #[test]
    fn renders_with_text_content_only() {
        let html = page_html();
        assert!(html.contains("textContent"));
        let forbidden = [["inner", "HTML"].concat(), ["ev", "al"].concat()];
        for needle in forbidden {
            assert!(
                !html.contains(needle.as_str()),
                "unsafe render token present"
            );
        }
    }

    #[test]
    fn contains_all_four_api_paths() {
        let html = page_html();
        let paths = [
            "'/",
            "'/api/health'",
            "'/api/capabilities'",
            "'/api/invoke'",
        ];
        for path in paths {
            assert!(html.contains(path), "missing {}", path);
        }
        assert!(html.contains("GET /"));
        assert!(html.contains("POST /api/invoke"));
    }

    #[test]
    fn contains_four_whitelisted_commands() {
        let html = page_html();
        let commands = ["capabilities", "demo", "task-demo", "status-demo"];
        for command in commands {
            assert!(html.contains(command), "missing {}", command);
        }
        assert!(
            html.contains("var ALLOWED = ['capabilities', 'demo', 'task-demo', 'status-demo'];")
        );
    }

    #[test]
    fn contains_controls_and_json_request_contract() {
        let html = page_html();
        let labels = [
            "Health",
            "Capabilities",
            "Demo (CAS)",
            "Task demo",
            "Status demo",
            "Invoke",
        ];
        for label in labels {
            assert!(html.contains(label), "missing {}", label);
        }
        assert!(html.contains("id=\"output\""));
        assert!(html.contains("fetch('/api/health')"));
        assert!(html.contains("fetch('/api/capabilities')"));
        assert!(html.contains("fetch('/api/invoke'"));
        assert!(html.contains("Content-Type: application/json"));
        assert!(html.contains("JSON.stringify({command:command})"));
    }

    #[test]
    fn unit_scenarios_panel_ids_present() {
        let html = page_html();
        let ids = [
            "origin-isolation",
            "ssrf-guard",
            "credential-broker",
            "resource-limits",
            "network-broker",
            "sandbox-admission",
            "handoff",
            "page-ownership",
        ];
        for id in ids {
            let attr = format!("data-scenario=\"{id}\"");
            assert!(html.contains(&attr), "missing {}", attr);
            let button_id = format!("id=\"btn-scenario-{id}\"");
            assert!(html.contains(&button_id), "missing {}", button_id);
        }
        assert!(html.contains("var SCENARIOS = ['origin-isolation'"));
        assert!(html.contains("id=\"steps\""));
        assert!(html.contains("夹具场景工作台 / Fixture scenarios"));
    }

    #[test]
    fn unit_scenario_runner_uses_run_endpoint() {
        let html = page_html();
        assert!(html.contains("async function runScenario(id)"));
        assert!(html.contains("var response = await fetch('/api/run', {"));
        assert!(html.contains("method: 'POST',"));
        assert!(html.contains("headers: {'Content-Type': 'application/json'},"));
        assert!(html.contains("body: JSON.stringify({scenario: id})"));
        assert!(html.contains("renderSteps(body);"));
        assert!(html.contains("SCENARIOS.indexOf(id) < 0"));
        assert!(html.contains("rejected scenario: "));
        assert!(html.contains("Scenario rejected by fixture UI"));
        assert!(html.contains("fetch('/api/scenarios')"));
        assert!(html.contains("GET /api/scenarios"));
        assert!(html.contains("POST /api/run"));
    }

    #[test]
    fn unit_scenario_step_render_is_text_only() {
        let html = page_html();
        assert!(html.contains("function renderSteps(body)"));
        assert!(html.contains("stepsContainer.textContent = ''"));
        assert!(html.contains("document.createElement('div')"));
        assert!(html.contains("document.createElement('span')"));
        assert!(html.contains("document.createElement('p')"));
        assert!(html.contains("stepsContainer.appendChild(row)"));
        assert!(html.contains("Array.isArray(body.steps)"));
        let forbidden = [
            ["inner", "HTML"].concat(),
            ["ev", "al"].concat(),
            ["document", ".write"].concat(),
        ];
        for needle in forbidden {
            assert!(!html.contains(needle.as_str()), "unsafe token present");
        }
    }

    #[test]
    fn unit_scenario_buttons_wired_to_runner() {
        let html = page_html();
        assert!(html.contains("querySelectorAll('[data-scenario]')"));
        assert!(html.contains("button.addEventListener('click'"));
        assert!(html.contains("runScenario(button.getAttribute('data-scenario'))"));
        assert!(html.contains("listScenarios()"));
        assert!(html.contains("不是安全验收"));
        assert!(html.contains("不加载真实网页"));
    }

    #[test]
    fn unit_batch_panel_actions_present() {
        let html = page_html();
        assert!(html.contains("批量与会话记录 / Batch &amp; session log"));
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
        assert!(html.contains("Run all scenarios"));
        assert!(html.contains(
            "var BATCH_ENDPOINTS = ['/api/run-batch', '/api/runs', '/api/report', '/api/reset'];"
        ));
        assert!(html.contains("POST /api/run-batch"));
        assert!(html.contains("GET /api/runs"));
        assert!(html.contains("GET /api/report"));
        assert!(html.contains("POST /api/reset"));
    }

    #[test]
    fn unit_batch_uses_run_batch_endpoint() {
        let html = page_html();
        assert!(html.contains("async function runBatch(body)"));
        assert!(html.contains("var response = await fetch('/api/run-batch', {"));
        assert!(html.contains("method: 'POST',"));
        assert!(html.contains("headers: {'Content-Type': 'application/json'},"));
        assert!(html.contains("body: body"));
        assert!(html.contains("render(data);"));
        assert!(html.contains("setStatus('Batch -> '"));
        assert!(html.contains("runBatch(JSON.stringify({all: true}))"));
        assert!(html.contains("async function loadRuns()"));
        assert!(html.contains("fetch('/api/runs')"));
        assert!(html.contains("runs.textContent = JSON.stringify(data, null, 2);"));
        assert!(html.contains("async function loadReport()"));
        assert!(html.contains("fetch('/api/report')"));
        assert!(html.contains("report.textContent = JSON.stringify(data, null, 2);"));
        assert!(html.contains("async function resetSession()"));
        assert!(html.contains("fetch('/api/reset', {"));
        assert!(html.contains("runs.textContent = ''"));
        assert!(html.contains("report.textContent = ''"));
    }

    #[test]
    fn unit_session_records_non_durable_notice() {
        let html = page_html();
        assert!(html.contains("进程内存"));
        assert!(html.contains("重启即丢失"));
        assert!(html.contains("非持久化审计证据"));
        assert!(html.contains("不是持久化审计证据"));
        assert!(html.contains("process memory only"));
        assert!(html.contains("lost on process restart"));
        assert!(html.contains("批量只编排既有夹具"));
        assert!(html.contains("不构成安全验收"));
        assert!(html.contains("不加载真实网页"));
    }

    #[test]
    fn unit_batch_buttons_wired_to_handlers() {
        let html = page_html();
        assert!(html.contains("addEventListener('click'"));
        assert!(html.contains("runBatch("));
        assert!(html.contains("loadRuns("));
        assert!(html.contains("loadReport("));
        assert!(html.contains("resetSession("));
    }

    #[test]
    fn unit_contract_panel_controls_present() {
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
        assert!(html.contains(
            "var CONTRACT_ENDPOINTS = ['/api/contract', '/api/transcript', '/api/compare'];"
        ));
        assert!(html.contains("GET /api/contract"));
        assert!(html.contains("GET /api/transcript"));
        assert!(html.contains("POST /api/compare"));
        assert!(html.contains("GET /api/runs?kind=single|batch&limit=N"));
        assert!(html.contains("可复现摘要"));
        assert!(html.contains("reproducibility checksum"));
        assert!(html.contains("NOT durable audit evidence"));
    }

    #[test]
    fn unit_contract_handlers_use_expected_endpoints() {
        let html = page_html();
        assert!(html.contains("async function loadContract()"));
        assert!(html.contains("var response = await fetch('/api/contract', {"));
        assert!(html.contains("setStatus('Contract -> '"));
        assert!(html.contains("async function loadTranscript()"));
        assert!(html.contains("var response = await fetch('/api/transcript', {"));
        assert!(html.contains("setStatus('Transcript -> '"));
        assert!(html.contains("async function verifyDigest()"));
        assert!(html.contains("var response = await fetch('/api/compare', {"));
        assert!(html.contains("body: JSON.stringify({digest: digest}),"));
        assert!(html.contains("setStatus('Compare -> '"));
        assert!(html.contains("document.getElementById('compare-digest').value.trim()"));
        assert!(html.contains("/^[0-9a-f]{64}$/.test(digest)"));
    }

    #[test]
    fn unit_contract_render_and_bindings_are_text_only() {
        let html = page_html();
        assert!(html.contains("contract.textContent = JSON.stringify(data, null, 2);"));
        assert!(html.contains("transcript.textContent = JSON.stringify(data, null, 2);"));
        assert!(html.contains("document.getElementById('btn-contract').addEventListener('click'"));
        assert!(html.contains("document.getElementById('btn-transcript').addEventListener('click'"));
        assert!(html.contains("document.getElementById('btn-verify').addEventListener('click'"));
        assert!(html.contains("loadContract()"));
        assert!(html.contains("loadTranscript()"));
        assert!(html.contains("verifyDigest()"));
        let forbidden = [
            ["inner", "HTML"].concat(),
            ["ev", "al"].concat(),
            ["document", ".write"].concat(),
        ];
        for needle in forbidden {
            assert!(!html.contains(needle.as_str()), "unsafe token present");
        }
    }
}
