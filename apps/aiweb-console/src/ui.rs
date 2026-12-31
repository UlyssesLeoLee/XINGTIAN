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

use crate::ui_sections::{self, panels, stage, theme};
use std::sync::OnceLock;

#[allow(dead_code)]
pub fn page_html() -> &'static str {
    const HTML_PREFIX: &str = r####"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>AIWEB fixture console</title>
"####;
    // Diagnostics panel and WebGL script segments pinned by gate fixed snippets
    // and `include_str!("ui.rs")` remain verbatim in this file.
    const HTML_TAIL: &str = r####"  <section class="panel" id="diagnostics-panel">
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
      mirrorEgoApi('/api/scenarios', body);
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
      mirrorEgoApi('/api/run ' + id, body);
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
      mirrorEgoApi('/api/run-batch', data);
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
      egoApi.runs = data;
      renderEgoDerived();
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
      egoApi.report = data;
      renderEgoDerived();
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
      egoApi.scenarios = null;
      egoApi.runs = null;
      egoApi.report = null;
      egoSelected = null;
      renderEgoDerived();
      render(data);
      refreshEgoApi();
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

  // ---------- Ego-style Space 3D stage: native WebGL1 toon + inverted hull ----------
  // Shaders are embedded string constants; no external input is concatenated into GLSL.
  var TOON_VERTEX_SHADER = 'attribute vec3 aPosition;\n' +
    'attribute vec3 aNormal;\n' +
    'uniform mat4 uProjection;\n' +
    'uniform mat4 uModelView;\n' +
    'uniform float uOutline;\n' +
    'uniform float uOutlineDepthBias;\n' +
    'varying vec3 vNormal;\n' +
    'void main() {\n' +
    '  vec3 hullPos = aPosition + aNormal * (0.07 * uOutline);\n' +
    '  vNormal = normalize((uModelView * vec4(aNormal, 0.0)).xyz);\n' +
    '  gl_Position = uProjection * uModelView * vec4(hullPos, 1.0);\n' +
    '  gl_Position.z -= (uOutlineDepthBias * uOutline) * gl_Position.w;\n' +
    '}';
  var TOON_FRAGMENT_SHADER = 'precision mediump float;\n' +
    'varying vec3 vNormal;\n' +
    'uniform vec3 uColor;\n' +
    'uniform float uOutline;\n' +
    'uniform float uSelected;\n' +
    'void main() {\n' +
    '  if (uOutline > 0.5) {\n' +
    '    gl_FragColor = vec4(0.067, 0.067, 0.067, 1.0);\n' +
    '    return;\n' +
    '  }\n' +
    '  vec3 lightDir = normalize(vec3(0.45, 0.80, 0.65));\n' +
    '  float ndl = dot(normalize(vNormal), lightDir);\n' +
    '  float band = 1.0;\n' +
    '  if (ndl < 0.05) { band = 0.52; }\n' +
    '  else if (ndl < 0.50) { band = 0.78; }\n' +
    '  vec3 toon = uColor * band;\n' +
    '  float halftone = sin(gl_FragCoord.x * 0.75) * sin(gl_FragCoord.y * 0.75);\n' +
    '  if (halftone > 0.55) { toon = mix(toon, vec3(0.067), 0.16); }\n' +
    '  if (uSelected > 0.5) { toon = mix(toon, vec3(1.0, 0.90, 0.20), 0.32); }\n' +
    '  gl_FragColor = vec4(toon, 1.0);\n' +
    '}';

  // Static stage geometry/labels only. Control state, display state, selection,
  // epoch and snapshot references are derived from existing /api fixtures.
  var EGO_SPACES = [
    {id:'origin-isolation', label:'Space A', x:-2.25, y:0.26, z:0.00},
    {id:'handoff', label:'Space B', x:-0.75, y:-0.18, z:0.55},
    {id:'page-ownership', label:'Space C', x:0.75, y:0.32, z:-0.35},
    {id:'resource-limits', label:'Space D', x:2.25, y:-0.10, z:0.20}
  ];
  var EGO_NO_API_DATA = 'fixture semantic reference only · no API data yet';
  var EGO_STATE_COLORS = {
    'no-api-data': [0.62, 0.66, 0.72],
    'unavailable': [0.45, 0.45, 0.50],
    'not-executed': [1.00, 0.82, 0.25],
    'watching': [0.11, 0.44, 0.91],
    'paused': [0.18, 0.77, 0.71]
  };
  var egoGl = null;
  var egoProgram = null;
  var egoMesh = null;
  var egoLoc = null;
  var egoApi = {scenarios: null, runs: null, report: null};
  var egoSelected = null;
  var egoSpin = 0.25;
  var egoCamYaw = 0.35;
  var egoCamPitch = 0.28;
  var egoPaused = false;
  var egoDragDistance = 0;
  var egoLastMouse = null;

  function egoApiRecords(body) {
    if (Array.isArray(body)) {
      return body;
    }
    if (body && Array.isArray(body.records)) {
      return body.records;
    }
    return [];
  }

  function deriveEgoApiState() {
    var hasApiData = egoApi.scenarios !== null && egoApi.runs !== null;
    var scenarioItems = egoApi.scenarios !== null ? egoApi.scenarios : [];
    var available = scenarioItems.map(function (item) {
      return typeof item === 'string' ? item : stepValue(item, 'id');
    });
    var runs = egoApiRecords(egoApi.runs);
    var executed = [];
    runs.forEach(function (record) {
      var id = stepValue(record, 'scenario');
      if (id && executed.indexOf(id) < 0) {
        executed.push(id);
      }
    });
    var lastRun = runs.length ? runs[runs.length - 1] : null;
    var totalRuns = egoApi.report && typeof egoApi.report.total_runs === 'number'
      ? egoApi.report.total_runs : runs.length;
    return {
      hasApiData: hasApiData,
      available: available,
      runs: runs,
      executed: executed,
      lastRun: lastRun,
      epoch: totalRuns,
      runCount: runs.length
    };
  }

  function egoSpaceDerived(space, derived) {
    if (!derived.hasApiData) {
      return {
        control: 'no API data yet',
        state: EGO_NO_API_DATA,
        color: EGO_STATE_COLORS['no-api-data'],
        badge: 'badge paused',
        runs: 0,
        lastSeq: null,
        lastOk: null
      };
    }
    var matching = derived.runs.filter(function (record) {
      return stepValue(record, 'scenario') === space.id;
    });
    var last = matching.length ? matching[matching.length - 1] : null;
    if (derived.available.indexOf(space.id) < 0) {
      return {
        control: 'unavailable',
        state: 'not in /api/scenarios',
        color: EGO_STATE_COLORS.unavailable,
        badge: 'badge paused',
        runs: matching.length,
        lastSeq: last ? stepValue(last, 'seq') : null,
        lastOk: last ? last.ok === true : null
      };
    }
    if (!last) {
      return {
        control: 'idle',
        state: 'watching · not executed',
        color: EGO_STATE_COLORS['not-executed'],
        badge: 'badge paused',
        runs: 0,
        lastSeq: null,
        lastOk: null
      };
    }
    var ok = last.ok === true;
    return {
      control: ok ? 'Agent 控制 (api)' : 'paused (api)',
      state: (ok ? 'watching' : 'paused') + ' · seq ' + stepValue(last, 'seq') +
        (ok ? ' ok' : ' unexpected'),
      color: ok ? EGO_STATE_COLORS.watching : EGO_STATE_COLORS.paused,
      badge: ok ? 'badge agent' : 'badge paused',
      runs: matching.length,
      lastSeq: stepValue(last, 'seq'),
      lastOk: ok
    };
  }

  function egoSnapshotScope() {
    var select = document.getElementById('ego-snapshot-scope');
    return select ? select.value : 'viewport';
  }

  function egoSnapshotRefText(derived) {
    var scope = egoSnapshotScope();
    if (!derived.hasApiData || derived.runCount === 0) {
      return EGO_NO_API_DATA + ' · scope=' + scope + ' · 临时引用，代际失效后需重新获取';
    }
    var last = derived.lastRun;
    return '@' + derived.runCount + ' · scope=' + scope +
      ' · epoch=' + derived.epoch +
      ' · run=' + stepValue(last, 'seq') + '/' + stepValue(last, 'scenario') +
      ' · 临时引用，代际失效后需重新获取';
  }

  // Epoch display format example: 'epoch: 2' when /api/runs holds two records.
  // No local counter is incremented; the number is derived from /api/runs and /api/report.
  function egoHandoffEpochText(derived) {
    if (!derived.hasApiData) {
      return EGO_NO_API_DATA;
    }
    return 'epoch: ' + derived.epoch +
      ' · runs=' + derived.runCount +
      ' · latest=' + stepValue(derived.lastRun, 'seq') + '/' + stepValue(derived.lastRun, 'scenario') +
      ' · executed=' + (derived.executed.length ? derived.executed.join(',') : 'none') +
      ' · handOff → takeOver · fixture semantic reference only';
  }

  function buildEgoCubeMesh() {
    // Eight shared corner vertices; smooth normals are normalized vertex positions,
    // so the inverted hull extrudes to a closed mitered shell with no corner cracks.
    var corners = [
      [-1,-1,-1], [1,-1,-1], [1,1,-1], [-1,1,-1],
      [-1,-1, 1], [1,-1, 1], [1,1, 1], [-1,1, 1]
    ];
    var positions = [], normals = [], indices = [];
    corners.forEach(function (point) {
      var half = 0.62;
      positions.push(point[0] * half, point[1] * half, point[2] * half);
      var length = Math.sqrt(point[0] * point[0] + point[1] * point[1] + point[2] * point[2]);
      normals.push(point[0] / length, point[1] / length, point[2] / length);
    });
    var faces = [
      [4, 5, 6, 7],
      [1, 0, 3, 2],
      [5, 1, 2, 6],
      [0, 4, 7, 3],
      [7, 6, 2, 3],
      [0, 1, 5, 4]
    ];
    faces.forEach(function (face) {
      indices.push(face[0], face[1], face[2], face[0], face[2], face[3]);
    });
    return {
      positions: new Float32Array(positions),
      normals: new Float32Array(normals),
      indices: new Uint16Array(indices)
    };
  }

  function mat4Multiply(a, b) {
    var out = new Float32Array(16);
    for (var col = 0; col < 4; col++) {
      for (var row = 0; row < 4; row++) {
        out[col * 4 + row] =
          a[0 * 4 + row] * b[col * 4 + 0] +
          a[1 * 4 + row] * b[col * 4 + 1] +
          a[2 * 4 + row] * b[col * 4 + 2] +
          a[3 * 4 + row] * b[col * 4 + 3];
      }
    }
    return out;
  }

  function mat4Perspective(fovyRad, aspect, near, far) {
    var f = 1.0 / Math.tan(fovyRad / 2.0);
    var nf = 1.0 / (near - far);
    return new Float32Array([
      f / aspect, 0, 0, 0,
      0, f, 0, 0,
      0, 0, (far + near) * nf, -1,
      0, 0, (2 * far * near) * nf, 0
    ]);
  }

  function mat4LookAt(eye, center, up) {
    var zx = eye[0] - center[0], zy = eye[1] - center[1], zz = eye[2] - center[2];
    var zl = Math.sqrt(zx * zx + zy * zy + zz * zz) || 1;
    zx /= zl; zy /= zl; zz /= zl;
    var xx = up[1] * zz - up[2] * zy, xy = up[2] * zx - up[0] * zz, xz = up[0] * zy - up[1] * zx;
    var xl = Math.sqrt(xx * xx + xy * xy + xz * xz) || 1;
    xx /= xl; xy /= xl; xz /= xl;
    var yx = zy * xz - zz * xy, yy = zz * xx - zx * xz, yz = zx * xy - zy * xx;
    return new Float32Array([
      xx, yx, zx, 0,
      xy, yy, zy, 0,
      xz, yz, zz, 0,
      -(xx * eye[0] + xy * eye[1] + xz * eye[2]),
      -(yx * eye[0] + yy * eye[1] + yz * eye[2]),
      -(zx * eye[0] + zy * eye[1] + zz * eye[2]),
      1
    ]);
  }

  function mat4Model(tx, ty, tz, rotY, rotX, scale) {
    var cy = Math.cos(rotY), sy = Math.sin(rotY);
    var cx = Math.cos(rotX), sx = Math.sin(rotX);
    return new Float32Array([
      cy * scale, 0 * scale, -sy * scale, 0,
      (sy * sx) * scale, cx * scale, (cy * sx) * scale, 0,
      (sy * cx) * scale, -sx * scale, (cy * cx) * scale, 0,
      tx, ty, tz, 1
    ]);
  }

  function mat4TransformPoint(m, p) {
    return [
      m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
      m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
      m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
      m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15]
    ];
  }

  function egoModel(space, index) {
    var bob = Math.sin(egoSpin * 2.0 + index * 1.3) * 0.09;
    return mat4Model(space.x, space.y + bob, space.z, egoSpin + index * 0.4, 0.22 + index * 0.12, 1.0);
  }

  function egoCamera() {
    var radius = 7.4;
    var eye = [
      radius * Math.sin(egoCamYaw) * Math.cos(egoCamPitch),
      radius * Math.sin(egoCamPitch) + 0.25,
      radius * Math.cos(egoCamYaw) * Math.cos(egoCamPitch)
    ];
    return mat4LookAt(eye, [0, 0, 0], [0, 1, 0]);
  }

  function egoProjection(canvas) {
    return mat4Perspective(45 * Math.PI / 180, canvas.width / canvas.height, 0.1, 100.0);
  }

  function drawEgoCube(gl, space, index, view, selectedFlag, color) {
    var modelView = mat4Multiply(view, egoModel(space, index));
    gl.uniformMatrix4fv(egoLoc.modelView, false, modelView);
    gl.uniform3fv(egoLoc.color, color);
    gl.uniform1f(egoLoc.selected, selectedFlag);
    gl.drawElements(gl.TRIANGLES, egoMesh.indices.length, gl.UNSIGNED_SHORT, 0);
  }

  function drawEgo3d() {
    if (!egoGl || !egoProgram || !egoMesh) {
      return;
    }
    var gl = egoGl;
    var canvas = document.getElementById('ego-3d-canvas');
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(1.0, 0.95, 0.78, 1.0);
    gl.clearDepth(1.0);
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.enable(gl.CULL_FACE);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    var proj = egoProjection(canvas);
    var view = egoCamera();
    gl.useProgram(egoProgram);
    gl.uniformMatrix4fv(egoLoc.proj, false, proj);
    // Negative NDC z bias applied only to the outline pass; avoids z-fighting
    // and keeps the black silhouette from being covered by the toon fill.
    gl.uniform1f(egoLoc.outlineDepthBias, 0.0025);
    var derived = deriveEgoApiState();

    // Inverted hull outline pass: shared smooth vertex normals, cull front faces, ink black.
    gl.cullFace(gl.FRONT);
    gl.uniform1f(egoLoc.outline, 1.0);
    EGO_SPACES.forEach(function (space, index) {
      drawEgoCube(gl, space, index, view, 0.0, egoSpaceDerived(space, derived).color);
    });

    // Toon fill pass: 3-band cel shading + comic halftone dots.
    gl.cullFace(gl.BACK);
    gl.uniform1f(egoLoc.outline, 0.0);
    EGO_SPACES.forEach(function (space, index) {
      drawEgoCube(gl, space, index, view, space.id === egoSelected ? 1.0 : 0.0,
        egoSpaceDerived(space, derived).color);
    });
  }

  function egoFrame() {
    if (!egoPaused) {
      egoSpin += 0.006;
    }
    drawEgo3d();
    window.requestAnimationFrame(egoFrame);
  }

  function compileEgoShader(gl, type, source) {
    var shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      gl.deleteShader(shader);
      return null;
    }
    return shader;
  }

  function showEgo3dFallback(reason) {
    var canvas = document.getElementById('ego-3d-canvas');
    var fallback = document.getElementById('ego-3d-fallback');
    canvas.style.display = 'none';
    fallback.hidden = false;
    fallback.textContent = 'WebGL GPU 不可用：' + reason +
      '；本夹具不伪造 3D 画面、不降级为 CSS 伪 3D，请使用下方 Space 列表与既有 /api 面板。fixture semantic reference only。';
  }

  function initEgo3d() {
    var canvas = document.getElementById('ego-3d-canvas');
    var fallback = document.getElementById('ego-3d-fallback');
    if (!canvas || !fallback) {
      return;
    }
    var gl = canvas.getContext('webgl') || canvas.getContext('experimental-webgl');
    var attrs = gl ? gl.getContextAttributes() : null;
    if (!gl || !attrs || !attrs.depth) {
      showEgo3dFallback('无法创建 WebGL1 depth buffer 上下文');
      return;
    }
    var vs = compileEgoShader(gl, gl.VERTEX_SHADER, TOON_VERTEX_SHADER);
    var fs = compileEgoShader(gl, gl.FRAGMENT_SHADER, TOON_FRAGMENT_SHADER);
    if (!vs || !fs) {
      showEgo3dFallback('toon 着色器编译失败');
      return;
    }
    var program = gl.createProgram();
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      showEgo3dFallback('toon 着色器链接失败');
      return;
    }
    egoMesh = buildEgoCubeMesh();
    var posBuffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, posBuffer);
    gl.bufferData(gl.ARRAY_BUFFER, egoMesh.positions, gl.STATIC_DRAW);
    var normalBuffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, normalBuffer);
    gl.bufferData(gl.ARRAY_BUFFER, egoMesh.normals, gl.STATIC_DRAW);
    var indexBuffer = gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indexBuffer);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, egoMesh.indices, gl.STATIC_DRAW);
    var posLoc = gl.getAttribLocation(program, 'aPosition');
    var normalLoc = gl.getAttribLocation(program, 'aNormal');
    gl.enableVertexAttribArray(posLoc);
    gl.bindBuffer(gl.ARRAY_BUFFER, posBuffer);
    gl.vertexAttribPointer(posLoc, 3, gl.FLOAT, false, 0, 0);
    gl.enableVertexAttribArray(normalLoc);
    gl.bindBuffer(gl.ARRAY_BUFFER, normalBuffer);
    gl.vertexAttribPointer(normalLoc, 3, gl.FLOAT, false, 0, 0);
    egoLoc = {
      proj: gl.getUniformLocation(program, 'uProjection'),
      modelView: gl.getUniformLocation(program, 'uModelView'),
      color: gl.getUniformLocation(program, 'uColor'),
      outline: gl.getUniformLocation(program, 'uOutline'),
      outlineDepthBias: gl.getUniformLocation(program, 'uOutlineDepthBias'),
      selected: gl.getUniformLocation(program, 'uSelected')
    };
    egoGl = gl;
    egoProgram = program;
    fallback.hidden = true;
    fallback.textContent = '';
    drawEgo3d();
    window.requestAnimationFrame(egoFrame);
  }

  function egoPickSpace(event) {
    var canvas = document.getElementById('ego-3d-canvas');
    var rect = canvas.getBoundingClientRect();
    if (!rect.width || !rect.height) {
      return;
    }
    var px = (event.clientX - rect.left) * (canvas.width / rect.width);
    var py = (event.clientY - rect.top) * (canvas.height / rect.height);
    var proj = egoProjection(canvas);
    var view = egoCamera();
    var best = null;
    var bestDistance = 90;
    EGO_SPACES.forEach(function (space, index) {
      var mvp = mat4Multiply(proj, mat4Multiply(view, egoModel(space, index)));
      var clip = mat4TransformPoint(mvp, [0, 0, 0, 1]);
      if (clip[3] <= 0) {
        return;
      }
      var sx = (clip[0] / clip[3] * 0.5 + 0.5) * canvas.width;
      var sy = (0.5 - clip[1] / clip[3] * 0.5) * canvas.height;
      var distance = Math.sqrt((sx - px) * (sx - px) + (sy - py) * (sy - py));
      if (distance < bestDistance) {
        bestDistance = distance;
        best = space;
      }
    });
    if (best) {
      selectEgoSpace(best.id, true);
    }
  }

  function mirrorEgoApi(label, body) {
    var mirror = document.getElementById('ego-api-mirror');
    if (mirror) {
      mirror.textContent = 'fixture semantic reference only · ' + label + '\n' + JSON.stringify(body, null, 2);
    }
    refreshEgoApi();
  }

  function renderEgoDerived() {
    var derived = deriveEgoApiState();
    if (derived.hasApiData && !egoSelected) {
      var lastScenario = stepValue(derived.lastRun, 'scenario');
      if (derived.available.indexOf(lastScenario) >= 0) {
        egoSelected = lastScenario;
      } else if (derived.available.length) {
        egoSelected = derived.available[0];
      }
    }
    var readouts = document.getElementById('ego-space-readouts');
    if (readouts) {
      readouts.textContent = '';
      EGO_SPACES.forEach(function (space) {
        var info = egoSpaceDerived(space, derived);
        var line = document.createElement('div');
        line.className = 'ego-readout';
        var title = document.createElement('span');
        title.textContent = space.label + ' · ' + space.id + ' ';
        var badge = document.createElement('span');
        badge.className = info.badge;
        badge.textContent = info.control;
        var detail = document.createElement('span');
        detail.textContent = ' ' + info.state + (info.runs ? ' · runs=' + info.runs : '');
        line.appendChild(title);
        line.appendChild(badge);
        line.appendChild(detail);
        readouts.appendChild(line);
      });
    }
    document.querySelectorAll('[data-ego-space]').forEach(function (button) {
      if (button.getAttribute('data-ego-space') === egoSelected) {
        button.classList.add('ego-selected');
      } else {
        button.classList.remove('ego-selected');
      }
    });
    var chosen = null;
    EGO_SPACES.forEach(function (space) {
      if (space.id === egoSelected) {
        chosen = space;
      }
    });
    if (chosen) {
      var selectedInfo = egoSpaceDerived(chosen, derived);
      document.getElementById('ego-space-detail').textContent =
        'selected Space: ' + chosen.label + ' / ' + chosen.id + ' · ' + selectedInfo.control +
        ' · ' + selectedInfo.state +
        ' · ' + (derived.hasApiData ? 'epoch=' + derived.epoch + ' · runs=' + derived.runCount : EGO_NO_API_DATA) +
        ' · fixture semantic reference only';
    } else {
      document.getElementById('ego-space-detail').textContent = EGO_NO_API_DATA;
    }
    document.getElementById('ego-snapshot-ref').textContent = egoSnapshotRefText(derived);
    document.getElementById('ego-handoff-epoch').textContent = egoHandoffEpochText(derived);
    drawEgo3d();
  }

  function selectEgoSpace(id, invokeScenario) {
    var chosen = null;
    EGO_SPACES.forEach(function (space) {
      if (space.id === id) {
        chosen = space;
      }
    });
    if (!chosen) {
      return;
    }
    egoSelected = id;
    renderEgoDerived();
    if (invokeScenario) {
      var existing = document.getElementById('btn-scenario-' + id);
      if (existing) {
        existing.click();
      }
    }
  }

  async function refreshEgoApi() {
    var mirror = document.getElementById('ego-api-mirror');
    try {
      var scenariosResponse = await fetch('/api/scenarios');
      var scenariosBody = await readBody(scenariosResponse);
      var runsResponse = await fetch('/api/runs');
      var runsBody = await readBody(runsResponse);
      var reportResponse = await fetch('/api/report');
      var reportBody = await readBody(reportResponse);
      egoApi.scenarios = scenariosResponse.ok ? scenariosBody : null;
      egoApi.runs = runsResponse.ok ? runsBody : null;
      egoApi.report = reportResponse.ok ? reportBody : null;
      mirror.textContent = 'fixture semantic reference only\n/api/scenarios (' + scenariosResponse.status + '):\n' +
        JSON.stringify(scenariosBody, null, 2) + '\n/api/runs (' + runsResponse.status + '):\n' +
        JSON.stringify(runsBody, null, 2) + '\n/api/report (' + reportResponse.status + '):\n' +
        JSON.stringify(reportBody, null, 2);
      renderEgoDerived();
      setStatus('Ego mirror -> scenarios ' + scenariosResponse.status + ', runs ' +
        runsResponse.status + ', report ' + reportResponse.status);
    } catch (err) {
      egoApi.scenarios = null;
      egoApi.runs = null;
      egoApi.report = null;
      renderEgoDerived();
      mirror.textContent = EGO_NO_API_DATA + ' · /api mirror unavailable: ' + String(err);
      setStatus('Ego mirror request failed');
    }
  }

  document.querySelectorAll('[data-ego-space]').forEach(function (button) {
    button.addEventListener('click', function () {
      selectEgoSpace(button.getAttribute('data-ego-space'), true);
    });
  });
  document.querySelectorAll('[data-scenario]').forEach(function (button) {
    button.addEventListener('click', function () {
      selectEgoSpace(button.getAttribute('data-scenario'), false);
    });
  });
  document.getElementById('btn-ego-spin').addEventListener('click', function () {
    egoPaused = !egoPaused;
    var spinButton = document.getElementById('btn-ego-spin');
    spinButton.setAttribute('aria-pressed', egoPaused ? 'false' : 'true');
    spinButton.textContent = egoPaused ? 'Resume spin / 恢复旋转' : 'Pause spin / 暂停旋转';
  });
  document.getElementById('btn-ego-rotate-left').addEventListener('click', function () {
    egoSpin -= 0.35;
    drawEgo3d();
  });
  document.getElementById('btn-ego-rotate-right').addEventListener('click', function () {
    egoSpin += 0.35;
    drawEgo3d();
  });
  document.getElementById('btn-ego-orbit-left').addEventListener('click', function () {
    egoCamYaw -= 0.22;
    drawEgo3d();
  });
  document.getElementById('btn-ego-orbit-right').addEventListener('click', function () {
    egoCamYaw += 0.22;
    drawEgo3d();
  });
  document.getElementById('btn-ego-refresh').addEventListener('click', function () {
    refreshEgoApi();
  });
  document.getElementById('btn-ego-handoff').addEventListener('click', function () {
    var handoffButton = document.getElementById('btn-scenario-handoff');
    if (handoffButton) {
      handoffButton.click();
    }
  });
  document.getElementById('btn-ego-page-ownership').addEventListener('click', function () {
    selectEgoSpace('page-ownership', true);
  });
  document.getElementById('ego-snapshot-scope').addEventListener('change', function () {
    renderEgoDerived();
  });
  document.getElementById('ego-3d-canvas').addEventListener('mousedown', function (event) {
    egoDragDistance = 0;
    egoLastMouse = {x: event.clientX, y: event.clientY};
  });
  document.getElementById('ego-3d-canvas').addEventListener('mousemove', function (event) {
    if (!egoLastMouse) {
      return;
    }
    var dx = event.clientX - egoLastMouse.x;
    var dy = event.clientY - egoLastMouse.y;
    egoDragDistance += Math.abs(dx) + Math.abs(dy);
    egoCamYaw += dx * 0.008;
    egoCamPitch = Math.max(-0.6, Math.min(0.9, egoCamPitch + dy * 0.006));
    egoLastMouse = {x: event.clientX, y: event.clientY};
    drawEgo3d();
  });
  window.addEventListener('mouseup', function () {
    egoLastMouse = null;
  });
  document.getElementById('ego-3d-canvas').addEventListener('click', function (event) {
    if (egoDragDistance < 8) {
      egoPickSpace(event);
    }
  });

  renderEgoDerived();
  initEgo3d();
  refreshEgoApi();

  render({fixture:'ready', endpoints:ENDPOINTS, batchEndpoints:BATCH_ENDPOINTS, contractEndpoints:CONTRACT_ENDPOINTS, traceEndpoints:TRACE_ENDPOINTS, allowed:ALLOWED});
  setStatus('idle');
}());
</script>
</body>
</html>"####;
    static PAGE: OnceLock<String> = OnceLock::new();
    PAGE.get_or_init(|| {
        let stage_markup = stage::stage_markup();
        ui_sections::compose_html(&[
            HTML_PREFIX,
            theme::theme_css(),
            stage_markup.as_str(),
            panels::control_panels_markup(),
            HTML_TAIL,
        ])
    })
    .as_str()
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

    #[test]
    fn red_p11_02_webgl_toon_shader_present() {
        let html = page_html();
        assert!(html.contains("getContext('webgl')"));
        assert!(html.contains("getContext('experimental-webgl')"));
        assert!(html.contains("var TOON_VERTEX_SHADER = 'attribute vec3 aPosition;"));
        assert!(html.contains("attribute vec3 aNormal;"));
        assert!(html.contains("var TOON_FRAGMENT_SHADER = 'precision mediump float;"));
        assert!(html.contains("uniform mat4 uProjection;"));
        assert!(html.contains("gl_Position = uProjection * uModelView"));
        assert!(html.contains("varying vec3 vNormal;"));
        assert!(html.contains("float ndl = dot(normalize(vNormal), lightDir);"));
        assert!(html.contains("float band = 1.0;"));
        assert!(html.contains("if (ndl < 0.05) { band = 0.52; }"));
        assert!(html.contains("else if (ndl < 0.50) { band = 0.78; }"));
        assert!(html.contains("gl_FragColor = vec4(toon, 1.0);"));
        assert!(html.contains("gl.shaderSource(shader, source)"));
        assert!(html.contains("gl.compileShader(shader)"));
        assert!(html.contains("gl.linkProgram(program)"));
    }

    #[test]
    fn red_p11_02_webgl_depth_test_and_outline_pass() {
        let html = page_html();
        assert!(html.contains("gl.enable(gl.DEPTH_TEST);"));
        assert!(html.contains("gl.depthFunc(gl.LEQUAL);"));
        assert!(html.contains("gl.clearDepth(1.0);"));
        assert!(html.contains("gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);"));
        assert!(html.contains("gl.getContextAttributes()"));
        assert!(html.contains("attrs.depth"));
        assert!(html.contains("depth buffer"));
        assert!(html.contains("function mat4Perspective("));
        assert!(html.contains("45 * Math.PI / 180"));
        assert!(html.contains("function mat4LookAt("));
        assert!(html.contains("Inverted hull outline pass"));
        assert!(html.contains("aPosition + aNormal * (0.07 * uOutline)"));
        assert!(html.contains("gl.cullFace(gl.FRONT);"));
        assert!(html.contains("gl.uniform1f(egoLoc.outline, 1.0);"));
        assert!(html.contains("gl.cullFace(gl.BACK);"));
        assert!(html.contains("gl.uniform1f(egoLoc.outline, 0.0);"));
        assert!(html.contains("Toon fill pass"));
        assert!(html.contains("gl.drawElements(gl.TRIANGLES"));
    }

    #[test]
    fn red_p11_02_no_external_url_or_innerhtml() {
        let html = page_html();
        let forbidden = [
            ["inner", "HTML"].concat(),
            ["ev", "al", "("].concat(),
            ["http", "://"].concat(),
            ["https", "://"].concat(),
            ["document", ".write"].concat(),
            ["<", "link"].concat(),
            ["<script", " src"].concat(),
            ["@", "import"].concat(),
            ["url", "("].concat(),
        ];
        for needle in forbidden {
            assert!(
                !html.contains(needle.as_str()),
                "forbidden token present: {}",
                needle
            );
        }
        let source = include_str!("ui.rs");
        assert!(source.contains("r####\"<!doctype html>"));
    }

    #[test]
    fn red_p11_02_cartoon_palette_and_ink_outlines() {
        let html = page_html();
        let style = html
            .split("<style>")
            .nth(1)
            .and_then(|rest| rest.split("</style>").next())
            .expect("style block present");
        assert!(style.contains("3px solid #111"));
        assert!(style.contains("box-shadow: 5px 5px 0 #111"));
        assert!(style.contains("radial-gradient(#111111 1.05px, transparent 1.05px)"));
        assert!(style.contains("--yellow: #ffd23f;"));
        assert!(style.contains("--red: #e63946;"));
        assert!(style.contains("--blue: #1d6fe8;"));
        assert!(style.contains("--green: #2ec4b6;"));
        assert!(style.contains("--orange: #ff8c1a;"));
        assert!(style.contains("border-radius: 999px;"));
        assert!(style.contains("font-weight: 900;"));
        assert!(html.contains("class=\"comic-title\""));
        assert!(html.contains("halftone"));
    }

    #[test]
    fn red_p11_02_canvas_3d_scene_bound_to_api() {
        let html = page_html();
        assert!(html.contains("<canvas id=\"ego-3d-canvas\" width=\"900\" height=\"360\""));
        assert!(html.contains("Ego-style Space 3D 舞台"));
        assert!(html.contains("data-ego-space=\"origin-isolation\""));
        assert!(html.contains("data-ego-space=\"handoff\""));
        assert!(html.contains("data-ego-space=\"page-ownership\""));
        assert!(html.contains("data-ego-space=\"resource-limits\""));
        assert!(html.contains("function selectEgoSpace(id, invokeScenario)"));
        assert!(html.contains("document.getElementById('btn-scenario-' + id)"));
        assert!(html.contains("runScenario(button.getAttribute('data-scenario'))"));
        assert!(html.contains("mirrorEgoApi('/api/scenarios', body);"));
        assert!(html.contains("mirrorEgoApi('/api/run ' + id, body);"));
        assert!(html.contains("fetch('/api/scenarios')"));
        assert!(html.contains("fetch('/api/runs')"));
        assert!(html.contains("fetch('/api/run', {"));
        assert!(html.contains("btn-ego-spin"));
        assert!(html.contains("btn-ego-rotate-left"));
        assert!(html.contains("btn-ego-orbit-left"));
        assert!(html.contains("WebGL GPU 不可用"));
    }

    #[test]
    fn red_p11_02_ego_space_snapshot_handoff_panels() {
        let html = page_html();
        let labels = [
            "Space 隔离工作区",
            "多 Space 并行、观看 / 暂停 / 接管",
            "Snapshot 临时引用",
            "@1..@N",
            "scope",
            "代际失效",
            "人机交接",
            "handOff / takeOver",
            "epoch: 2",
            "页面归属",
            "用户页受保护",
            "上下文预算",
            "pinned",
            "fail-closed",
            "经验沉淀",
            "仅成功运行",
            "fixture semantic reference only",
        ];
        for label in labels {
            assert!(html.contains(label), "missing {}", label);
        }
        assert!(html.contains("id=\"ego-space-list\""));
        assert!(html.contains("id=\"ego-snapshot-scope\""));
        assert!(html.contains("id=\"ego-handoff-epoch\""));
        assert!(html.contains("id=\"ego-api-mirror\""));
    }

    #[test]
    fn red_p11_02_textcontent_only_rendering() {
        let html = page_html();
        let dynamic_writes = [
            "fallback.textContent =",
            "mirror.textContent =",
            "document.getElementById('ego-space-detail').textContent =",
            "document.getElementById('ego-snapshot-ref').textContent =",
            "document.getElementById('ego-handoff-epoch').textContent =",
            "spinButton.textContent =",
            "status.textContent =",
            "output.textContent =",
        ];
        for write in dynamic_writes {
            assert!(
                html.contains(write),
                "expected textContent write: {}",
                write
            );
        }
        assert!(html.contains("document.getElementById('ego-space-detail').textContent"));
        assert!(html.contains("document.getElementById('ego-handoff-epoch').textContent"));
        let forbidden = [
            ["inner", "HTML"].concat(),
            ["outer", "HTML"].concat(),
            ["insertAdjacent", "HTML"].concat(),
            ["ev", "al", "("].concat(),
            ["document", ".write"].concat(),
        ];
        for needle in forbidden {
            assert!(
                !html.contains(needle.as_str()),
                "unsafe token present: {}",
                needle
            );
        }
    }

    #[test]
    fn red_p11_02_fixture_boundary_declared() {
        let html = page_html();
        assert!(html.contains("fixture_only"));
        assert!(html.contains("NOT a browser / headless kernel / DOM/JS/layout / sandbox"));
        assert!(html.contains(
            "benchmark reference: ego(lite) public semantics — research only, NOT compatibility or equivalence"
        ));
        assert!(html.contains("非浏览器 / 非安全验收 / 仅夹具展示"));
        assert!(html.contains(
            "controlled in-process fixture; NOT browser / sandbox / security acceptance"
        ));
        let marketing = ["63%", "200-400", "200–400"];
        for claim in marketing {
            assert!(
                !html.contains(claim),
                "vendor marketing number present: {}",
                claim
            );
        }
        let source = include_str!("ui.rs");
        for test_name in [
            "fn red_p11_02_webgl_toon_shader_present()",
            "fn red_p11_02_webgl_depth_test_and_outline_pass()",
            "fn red_p11_02_no_external_url_or_innerhtml()",
            "fn red_p11_02_cartoon_palette_and_ink_outlines()",
            "fn red_p11_02_canvas_3d_scene_bound_to_api()",
            "fn red_p11_02_ego_space_snapshot_handoff_panels()",
            "fn red_p11_02_textcontent_only_rendering()",
            "fn red_p11_02_fixture_boundary_declared()",
        ] {
            assert!(source.contains(test_name), "missing {}", test_name);
        }
    }

    #[test]
    fn red_p12_02_api_derived_ego_state() {
        let html = page_html();
        assert!(!html.contains("egoEpoch += 1"));
        assert!(!html.contains("var egoEpoch"));
        assert!(!html.contains("'@1 · scope='"));
        assert!(!html.contains(">@1 ·"));
        assert!(!html.contains("epoch: 2 · handOff"));
        let spaces = html
            .split("var EGO_SPACES = [")
            .nth(1)
            .and_then(|rest| rest.split("];").next())
            .expect("EGO_SPACES table present");
        for token in ["control:", "state:", "color:"] {
            assert!(
                !spaces.contains(token),
                "hardcoded EGO_SPACES field: {}",
                token
            );
        }
        let no_data = "fixture semantic reference only · no API data yet";
        assert!(html.contains(no_data));
        assert!(html.contains("var egoApi = {scenarios: null, runs: null, report: null};"));
        assert!(html.contains("function deriveEgoApiState()"));
        assert!(html.contains("function egoSpaceDerived(space, derived)"));
        assert!(html.contains("function egoSnapshotRefText(derived)"));
        assert!(html.contains("function egoHandoffEpochText(derived)"));
        assert!(html.contains("function renderEgoDerived()"));
        assert!(html.contains("var EGO_STATE_COLORS = {"));
        assert!(html.contains(
            "drawEgoCube(gl, space, index, view, 0.0, egoSpaceDerived(space, derived).color)"
        ));
        assert!(html
            .contains("drawEgoCube(gl, space, index, view, space.id === egoSelected ? 1.0 : 0.0,"));
        assert!(html.contains("fetch('/api/scenarios')"));
        assert!(html.contains("fetch('/api/runs')"));
        assert!(html.contains("fetch('/api/report')"));
        assert!(html.contains("refreshEgoApi();"));
        assert!(html.contains("egoApi.runs = data;"));
        assert!(html.contains("egoApi.report = data;"));
        assert!(html.contains("document.getElementById('btn-scenario-handoff')"));
        assert!(html.contains("document.getElementById('btn-scenario-' + id)"));
        assert!(html.contains("document.getElementById('ego-space-detail').textContent ="));
        assert!(html.contains("document.getElementById('ego-snapshot-ref').textContent ="));
        assert!(html.contains("document.getElementById('ego-handoff-epoch').textContent ="));
    }

    #[test]
    fn red_p12_02_snapshot_scope_matches_ego_semantics() {
        let html = page_html();
        let select = html
            .split("<select id=\"ego-snapshot-scope\">")
            .nth(1)
            .and_then(|rest| rest.split("</select>").next())
            .expect("snapshot scope select present");
        for scope in ["viewport", "full", "iframe"] {
            let expected = format!("<option value=\"{scope}\">{scope}</option>");
            assert!(
                select.contains(&expected),
                "missing scope option {}",
                expected
            );
        }
        assert_eq!(select.matches("<option ").count(), 3);
        for legacy in [
            "value=\"space\"",
            "value=\"session\"",
            "value=\"workspace\"",
        ] {
            assert!(
                !select.contains(legacy),
                "legacy scope option present: {}",
                legacy
            );
        }
        assert!(html.contains("function egoSnapshotScope()"));
        assert!(html.contains("' · scope=' + scope +"));
        assert!(html.contains(
            "document.getElementById('ego-snapshot-scope').addEventListener('change', function ()"
        ));
        assert!(html.contains("renderEgoDerived();"));
    }

    #[test]
    fn red_p12_02_closed_hull_outline_with_depth_bias() {
        let html = page_html();
        let mesh = html
            .split("function buildEgoCubeMesh()")
            .nth(1)
            .and_then(|rest| rest.split("return {").next())
            .expect("cube mesh builder present");
        assert!(mesh.contains("Eight shared corner vertices"));
        assert!(mesh.contains("var corners = ["));
        assert!(mesh.contains(
            "Math.sqrt(point[0] * point[0] + point[1] * point[1] + point[2] * point[2])"
        ));
        assert!(
            mesh.contains("normals.push(point[0] / length, point[1] / length, point[2] / length);")
        );
        assert!(!mesh.contains("face.n"));
        assert!(html.contains("uniform float uOutlineDepthBias;"));
        assert!(html.contains("aPosition + aNormal * (0.07 * uOutline)"));
        assert!(html.contains("gl_Position.z -= (uOutlineDepthBias * uOutline) * gl_Position.w;"));
        assert!(
            html.contains("outlineDepthBias: gl.getUniformLocation(program, 'uOutlineDepthBias')")
        );
        assert!(html.contains("gl.uniform1f(egoLoc.outlineDepthBias, 0.0025);"));
        assert!(html.contains("Negative NDC z bias applied only to the outline pass"));
        assert!(html.contains("gl.enable(gl.DEPTH_TEST);"));
        assert!(html.contains("gl.depthFunc(gl.LEQUAL);"));
        assert!(html.contains("gl.cullFace(gl.FRONT);"));
        assert!(html.contains("gl.cullFace(gl.BACK);"));
    }
}
