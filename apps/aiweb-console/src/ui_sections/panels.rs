//! Scenario, batch/session and AI contract control panels markup.

const CONTROL_PANELS_MARKUP: &str = r####"  <section class="panel" id="scenario-panel">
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

"####;

/// Returns the three non-diagnostics control panels verbatim.
pub fn control_panels_markup() -> &'static str {
    CONTROL_PANELS_MARKUP
}
