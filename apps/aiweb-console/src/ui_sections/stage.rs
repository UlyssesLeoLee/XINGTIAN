//! Ego 3D / Space semantics stage markup and snapshot scope view-model rules.

const STAGE_BEFORE_SELECT: &str = r####"</head>
<body>
<div class="banner" role="alert">
  <strong>非浏览器 / 非安全验收 / 仅夹具展示</strong>
  <span>controlled in-process fixture; NOT browser / sandbox / security acceptance</span>
</div>
<div class="boundary-strip" role="alert">
  <strong>fixture_only</strong>
  <code>NOT a browser / headless kernel / DOM/JS/layout / sandbox</code>
  <span>benchmark reference: ego(lite) public semantics — research only, NOT compatibility or equivalence</span>
  <span>所有 Ego 语义面板仅作 fixture semantic reference only，不含厂商自报性能指标。</span>
</div>
<main>
  <h1>AIWEB fixture console</h1>
  <p>localhost-only 控制台：供 AI 调用与展示夹具状态；不加载真实网页，不发起外部请求。</p>
  <p>Localhost-only console for AI invocation and fixture-state display; no real page is loaded.</p>

  <section class="panel stage-panel" id="ego-3d-panel">
    <h2 class="comic-title">Ego-style Space 3D 舞台 / Ego-style Space 3D Stage</h2>
    <p class="hint">fixture semantic reference only — 原生 WebGL1 真 3D（透视投影 + 深度缓冲 + 卡通分段 toon 光照 + 背面外扩黑色描边 inverted hull）；4 个 3D Space 立方体对应 4 个既有夹具场景，点击立方体选中 Space 并联动既有场景按钮。GPU 不可用时明确降级，不伪造 3D。</p>
    <div class="stage-wrap">
      <canvas id="ego-3d-canvas" width="900" height="360" aria-label="Ego-style Space 3D stage, WebGL1 toon cubes"></canvas>
    </div>
    <p id="ego-3d-fallback" class="hint" role="status" hidden></p>
    <div class="buttons" id="ego-3d-controls">
      <button id="btn-ego-spin" type="button" aria-pressed="true" class="comic-blue">Pause spin / 暂停旋转</button>
      <button id="btn-ego-rotate-left" type="button">Rotate left</button>
      <button id="btn-ego-rotate-right" type="button">Rotate right</button>
      <button id="btn-ego-orbit-left" type="button">Orbit left</button>
      <button id="btn-ego-orbit-right" type="button">Orbit right</button>
      <button id="btn-ego-refresh" type="button" class="comic-green">Refresh /api data</button>
    </div>
    <div class="buttons" id="ego-space-buttons">
      <button id="btn-ego-space-origin-isolation" type="button" data-ego-space="origin-isolation">Space A · origin-isolation</button>
      <button id="btn-ego-space-handoff" type="button" data-ego-space="handoff">Space B · handoff</button>
      <button id="btn-ego-space-page-ownership" type="button" data-ego-space="page-ownership">Space C · page-ownership</button>
      <button id="btn-ego-space-resource-limits" type="button" data-ego-space="resource-limits">Space D · resource-limits</button>
    </div>
    <div id="ego-space-detail" class="ego-readout" role="status" aria-live="polite">fixture semantic reference only · no API data yet</div>
  </section>

  <section class="panel ego-panel" id="ego-semantics-panel">
    <h2 class="comic-title">Ego 语义参照面板 / Ego-style Space Semantics (fixture semantic reference only)</h2>
    <div class="comic-note">
      fixture_only · fixture semantic reference only · benchmark reference: ego(lite) public semantics — research only, NOT compatibility or equivalence.<br>
      NOT a browser / headless kernel / DOM/JS/layout / sandbox。本面板为静态/确定性夹具文案 + 既有 /api 数据，不是 ego 兼容实现、不是性能对标或浏览器验收证据。
    </div>
    <div class="ego-grid">
      <div class="ego-card space-a" id="ego-space-list">
        <h3>Space 隔离工作区 / Isolated Spaces</h3>
        <p class="hint">多 Space 并行、观看 / 暂停 / 接管；仅夹具语义参照（fixture semantic reference only）。</p>
        <div id="ego-space-readouts"><div class="ego-readout">fixture semantic reference only · no API data yet</div></div>
      </div>
      <div class="ego-card space-b">
        <h3>Snapshot 临时引用 / Snapshot refs</h3>
        <p class="hint">@1..@N 临时引用与 scope 选择；代际失效提示：Space 发生 handOff / takeOver 或重置后旧 @N 引用失效，须重新取引用。fixture semantic reference only。</p>
        <div class="invoke-row">
          <label for="ego-snapshot-scope">scope</label>
          <select id="ego-snapshot-scope">
"####;
const STAGE_AFTER_SELECT: &str = r####"          </select>
        </div>
        <div id="ego-snapshot-ref" class="ego-readout" role="status" aria-live="polite">fixture semantic reference only · no API data yet</div>
        <p class="hint">引用导出/校验仅经既有 <code>GET /api/export</code> 与 <code>POST /api/verify</code>。</p>
      </div>
      <div class="ego-card space-c">
        <h3>人机交接 / Handoff &amp; TakeOver</h3>
        <p class="hint">handOff / takeOver 与 epoch 显示；fixture semantic reference only。</p>
        <div id="ego-handoff-epoch" class="ego-readout" role="status" aria-live="polite">fixture semantic reference only · no API data yet</div>
        <div class="buttons">
          <button id="btn-ego-handoff" type="button" class="comic-red">Run handoff scenario</button>
        </div>
      </div>
      <div class="ego-card space-d">
        <h3>页面归属 / Page ownership</h3>
        <p class="hint">用户页受保护，Agent 不得越过归属边界；fixture semantic reference only。</p>
        <div class="ego-readout">user-owned page · protected · takeOver 需显式交接</div>
        <div class="buttons">
          <button id="btn-ego-page-ownership" type="button">Run page-ownership</button>
        </div>
      </div>
      <div class="ego-card space-a">
        <h3>上下文预算 / Context budget</h3>
        <p class="hint">pinned 上下文优先保留；超出预算时失败关闭（fail-closed），不静默截断。fixture semantic reference only。</p>
        <div class="ego-readout">pinned: boundary + epoch · over-budget: fail-closed</div>
      </div>
      <div class="ego-card space-b">
        <h3>经验沉淀 / Experience distillation</h3>
        <p class="hint">仅成功运行沉淀经验；失败或中止运行不写入经验库。fixture semantic reference only。</p>
        <div class="ego-readout">successful runs only · 数据源为既有 /api/runs 与 /api/report</div>
      </div>
    </div>
    <h3>既有 /api 确定性数据镜像 / Existing /api fixture mirror</h3>
    <pre id="ego-api-mirror">fixture semantic reference only — 点击 Refresh /api data 读取 /api/scenarios 与 /api/runs。</pre>
  </section>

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

"####;

/// Snapshot scopes supported by the console snapshot API contract.
pub const SNAPSHOT_SCOPES: [&str; 3] = ["viewport", "full", "iframe"];
/// Default scope when an incoming value is absent or unrecognized.
pub const DEFAULT_SNAPSHOT_SCOPE: &str = "viewport";

/// Exact membership check against the supported snapshot scope whitelist.
pub fn is_valid_snapshot_scope(scope: &str) -> bool {
    SNAPSHOT_SCOPES.contains(&scope)
}

/// Normalizes user-supplied scope text to a supported canonical scope or default.
pub fn normalize_snapshot_scope(candidate: &str) -> &'static str {
    let trimmed = candidate.trim();
    SNAPSHOT_SCOPES
        .into_iter()
        .find(|&scope| scope == trimmed)
        .unwrap_or(DEFAULT_SNAPSHOT_SCOPE)
}

/// Renders option rows only for non-empty, canonical whitelisted scope lists.
pub fn render_snapshot_scope_options(scopes: &[&str]) -> Option<String> {
    if scopes.is_empty() || !scopes.iter().all(|s| is_valid_snapshot_scope(s)) {
        return None;
    }
    Some(
        scopes
            .iter()
            .map(|scope| format!("            <option value=\"{scope}\">{scope}</option>"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// Builds the stage markup, injecting the whitelist-rendered scope `<option>` rows.
pub fn stage_markup() -> String {
    let options = render_snapshot_scope_options(&SNAPSHOT_SCOPES)
        .expect("built-in snapshot scopes are canonical and non-empty");
    format!("{STAGE_BEFORE_SELECT}{options}\n{STAGE_AFTER_SELECT}")
}
