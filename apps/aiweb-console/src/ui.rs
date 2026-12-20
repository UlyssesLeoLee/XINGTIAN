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
p { line-height: 1.6; color: #c9d1d9; }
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

  <section class="panel">
    <h2>JSON 输出</h2>
    <pre id="output">fixture console ready
{}
</pre>
  </section>

  <section class="panel">
    <h2>本地端点</h2>
    <p class="endpoints"><code>GET /</code> <code>GET /api/health</code> <code>GET /api/capabilities</code> <code>POST /api/invoke</code></p>
  </section>
</main>
<footer id="status" role="status" aria-live="polite">HTTP 状态：idle</footer>
<script>
(function () {
  'use strict';
  var ENDPOINTS = ['/', '/api/health', '/api/capabilities', '/api/invoke'];
  var ALLOWED = ['capabilities', 'demo', 'task-demo', 'status-demo'];
  var output = document.getElementById('output');
  var status = document.getElementById('status');
  var input = document.getElementById('command');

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

  document.getElementById('btn-health').addEventListener('click', function () { health(); });
  document.getElementById('btn-capabilities').addEventListener('click', function () { capabilities(); });
  document.getElementById('btn-demo').addEventListener('click', function () { invoke('demo'); });
  document.getElementById('btn-task').addEventListener('click', function () { invoke('task-demo'); });
  document.getElementById('btn-status').addEventListener('click', function () { invoke('status-demo'); });
  document.getElementById('btn-invoke').addEventListener('click', function () { invoke(input.value.trim()); });
  input.addEventListener('keydown', function (event) {
    if (event.key === 'Enter') {
      invoke(input.value.trim());
    }
  });

  render({fixture:'ready', endpoints:ENDPOINTS, allowed:ALLOWED});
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
}
