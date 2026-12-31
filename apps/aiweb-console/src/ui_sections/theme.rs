//! Static comic theme stylesheet extracted from the console page.

const THEME_CSS: &str = r####"<style>
/* American cartoon comic theme: thick ink outlines, hard shadows, saturated ink palette,
   halftone dot paper, comic panel headers. Zero external assets: dots use CSS radial-gradient. */
:root {
  color-scheme: light;
  --ink: #111111;
  --paper: #fff8e7;
  --yellow: #ffd23f;
  --red: #e63946;
  --blue: #1d6fe8;
  --green: #2ec4b6;
  --orange: #ff8c1a;
}
* { box-sizing: border-box; }
body {
  margin: 0;
  min-height: 100vh;
  padding-bottom: 72px;
  font-family: system-ui, -apple-system, "Segoe UI", sans-serif;
  background-color: var(--paper);
  background-image: radial-gradient(#111111 1.05px, transparent 1.05px);
  background-size: 16px 16px;
  color: var(--ink);
}
.banner {
  padding: 14px 18px;
  border-bottom: 3px solid var(--ink);
  background: var(--yellow);
  display: flex;
  flex-wrap: wrap;
  gap: 8px 18px;
  align-items: baseline;
}
.banner strong { color: var(--ink); font-size: 1.05rem; letter-spacing: .03em; font-weight: 900; }
.banner span { color: var(--ink); font-size: .92rem; font-weight: 600; }
.boundary-strip {
  padding: 12px 18px;
  border-bottom: 3px solid var(--ink);
  background: var(--red);
  color: #ffffff;
  display: flex;
  flex-wrap: wrap;
  gap: 6px 16px;
  align-items: baseline;
  font-size: .92rem;
}
.boundary-strip strong { font-weight: 900; letter-spacing: .02em; }
.boundary-strip code {
  background: #ffffff;
  color: var(--ink);
  border: 2px solid var(--ink);
  border-radius: 6px;
  font-weight: 800;
}
main { max-width: 1040px; margin: 0 auto; padding: 18px; }
h1 {
  margin: 0 0 8px;
  font-size: 1.85rem;
  font-weight: 900;
  color: var(--ink);
  text-shadow: 3px 3px 0 var(--yellow);
}
h2 {
  margin: 0 0 12px;
  font-size: 1.12rem;
  font-weight: 900;
  color: var(--ink);
  background: var(--yellow);
  border: 3px solid var(--ink);
  border-radius: 10px;
  box-shadow: 3px 3px 0 var(--ink);
  padding: 7px 12px;
}
h3 { margin: 0 0 8px; font-size: .98rem; font-weight: 900; color: var(--ink); }
p { line-height: 1.6; color: #1b1b1b; }
.log-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 14px; }
.panel {
  margin: 16px 0;
  padding: 16px;
  border: 3px solid #111;
  border-radius: 14px;
  box-shadow: 5px 5px 0 #111;
  background: #fffdf5;
}
.panel.stage-panel { background: #fff2cc; }
.panel.ego-panel { background: #eaf4ff; }
.buttons { display: flex; flex-wrap: wrap; gap: 10px; margin-bottom: 14px; }
button {
  border: 3px solid #111;
  border-radius: 999px;
  padding: 8px 16px;
  background: var(--yellow);
  color: var(--ink);
  font: inherit;
  font-weight: 800;
  box-shadow: 3px 3px 0 #111;
  cursor: pointer;
}
button:hover { background: var(--orange); color: var(--ink); }
button:active { transform: translate(2px, 2px); box-shadow: 1px 1px 0 #111; }
button:focus-visible, input:focus-visible, select:focus-visible {
  outline: 3px solid var(--blue);
  outline-offset: 3px;
}
button[aria-pressed="true"], button.ego-selected {
  background: var(--red);
  color: #ffffff;
}
button.comic-red { background: var(--red); color: #ffffff; }
button.comic-blue { background: var(--blue); color: #ffffff; }
button.comic-green { background: var(--green); color: var(--ink); }
button.comic-red:hover, button.comic-blue:hover { background: var(--ink); color: var(--yellow); }
.invoke-row { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }
label { color: var(--ink); font-weight: 700; }
input, select {
  flex: 1 1 320px;
  min-width: 180px;
  border: 3px solid #111;
  border-radius: 10px;
  padding: 8px 10px;
  background: #ffffff;
  color: var(--ink);
  font: inherit;
  box-shadow: 3px 3px 0 #111;
}
.hint { font-size: .9rem; color: #222222; }
code {
  padding: 2px 6px;
  border: 2px solid #111;
  border-radius: 6px;
  background: #ffffff;
  color: var(--ink);
  font-weight: 700;
}
pre {
  border: 3px solid #111;
  border-radius: 10px;
  box-shadow: 4px 4px 0 #111;
  background: #151a2b;
  color: #f4f8ff;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: .9rem;
  line-height: 1.45;
  white-space: pre-wrap;
  word-break: break-word;
}
pre#output { min-height: 320px; max-height: 52vh; overflow: auto; margin: 0; padding: 12px; }
pre#runs, pre#report, pre#contract, pre#transcript, pre#diagnostics, pre#ego-api-mirror {
  min-height: 120px;
  max-height: 40vh;
  overflow: auto;
  margin: 0;
  padding: 12px;
}
.steps { display: flex; flex-direction: column; gap: 8px; }
.steps .hint { margin: 0; }
.step-row {
  padding: 8px 10px;
  border: 3px solid #111;
  border-radius: 9px;
  background: #ffffff;
  box-shadow: 3px 3px 0 #111;
}
.step-head { display: flex; flex-wrap: wrap; gap: 8px; align-items: baseline; }
.step-index { color: #333333; font-size: .85rem; font-weight: 800; }
.step-name { color: #0b3d91; font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-weight: 800; }
.step-field { color: #1b1b1b; font-size: .9rem; line-height: 1.5; }
/* Ego-style Space 3D stage and comic panels */
.stage-wrap {
  position: relative;
  overflow: hidden;
  border: 3px solid #111;
  border-radius: 12px;
  box-shadow: 5px 5px 0 #111;
  background-color: #fff3c4;
  background-image: radial-gradient(#111111 1px, transparent 1px);
  background-size: 12px 12px;
}
#ego-3d-canvas {
  display: block;
  width: 100%;
  max-width: 900px;
  height: auto;
  cursor: grab;
  touch-action: none;
}
#ego-3d-canvas:active { cursor: grabbing; }
#ego-3d-fallback {
  margin: 0;
  padding: 14px;
  border: 3px solid #111;
  border-radius: 10px;
  background: var(--red);
  color: #ffffff;
  font-weight: 800;
}
.badge {
  display: inline-block;
  border: 2px solid #111;
  border-radius: 999px;
  padding: 2px 9px;
  background: var(--yellow);
  color: var(--ink);
  font-size: .8rem;
  font-weight: 900;
}
.badge.agent { background: var(--red); color: #ffffff; }
.badge.user { background: var(--blue); color: #ffffff; }
.badge.paused { background: var(--yellow); color: var(--ink); }
.ego-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 14px; }
.ego-card {
  padding: 12px;
  border: 3px solid #111;
  border-radius: 12px;
  box-shadow: 5px 5px 0 #111;
  background: #fffdf5;
}
.ego-card.space-a { background: #ffe1e3; }
.ego-card.space-b { background: #dfeaff; }
.ego-card.space-c { background: #fff0bf; }
.ego-card.space-d { background: #d9f7f1; }
.ego-card h3 {
  margin: 0 0 8px;
  padding: 4px 8px;
  border: 2px solid #111;
  border-radius: 8px;
  background: var(--yellow);
}
.ego-card .hint { margin: 6px 0; }
.ego-readout {
  margin-top: 8px;
  padding: 8px;
  border: 2px solid #111;
  border-radius: 8px;
  background: #ffffff;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: .86rem;
  font-weight: 700;
}
.comic-note {
  border: 3px solid #111;
  border-radius: 10px;
  background: var(--yellow);
  padding: 10px 12px;
  font-weight: 800;
  box-shadow: 4px 4px 0 #111;
}
footer#status {
  position: fixed;
  left: 0;
  right: 0;
  bottom: 0;
  padding: 12px 18px;
  border-top: 3px solid #111;
  background: #111111;
  color: var(--yellow);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: .9rem;
  font-weight: 800;
}
</style>
"####;

/// Returns the exact inline `<style>...</style>` block (including trailing newline).
pub fn theme_css() -> &'static str {
    THEME_CSS
}
