(function () {
  'use strict';
  const G = globalThis;
  G.window = G; G.self = G; G.top = G; G.parent = G; G.frames = G;
  G.__xt_errors = [];
  G.__xt_promise_rejections = [];
  G.__xt_attach_rejection_probe = function (p) {
    try {
      p.then(undefined, function (err) {
        if (G.__xt_promise_rejections.length < 100) {
          G.__xt_promise_rejections.push(fmtErr(err).slice(0, 700));
        }
        return undefined;
      });
    } catch (_) {}
  };
  G.__xt_console = [];
  G.__xt_fetch_log = [];
  G.__xt_navigation_log = [];
  G.__HYDRATED__ = G.__HYDRATED__ || 0;
  G.__xt_dynamic_scripts = [];
  G.__xt_uncaught_error = null;

  function safeStr(v) {
    try {
      if (typeof v === 'string') return v;
      if (v instanceof Error) return (v.name || 'Error') + ': ' + v.message + (v.stack ? ' | ' + String(v.stack).slice(0, 260) : '');
      if (typeof v === 'object' && v !== null) {
        try { return JSON.stringify(v); } catch (_) { return Object.prototype.toString.call(v); }
      }
      return String(v);
    } catch (e) { return '[unprintable]'; }
  }

  function fmtErr(e) {
    try {
      if (e && e.stack) return String(e.message || e) + ' | ' + String(e.stack).slice(0, 500);
      return String(e);
    } catch (_) { return 'unprintable-error'; }
  }

  function recordError(err, origin) {
    const s = String(origin || 'uncaught') + ': ' + fmtErr(err);
    if (G.__xt_errors.length < 100) G.__xt_errors.push(s.slice(0, 500));
  }
  G.__xt_record_error = recordError;

  function makeConsole() {
    const c = {};
    for (const lv of ['log', 'info', 'warn', 'error', 'debug', 'trace', 'dir', 'table', 'group', 'groupEnd', 'groupCollapsed', 'time', 'timeEnd', 'timeLog', 'count', 'countReset', 'clear']) {
      c[lv] = function () {
        if (G.__xt_console.length >= 200) return;
        const parts = [];
        for (let i = 0; i < arguments.length; i++) parts.push(safeStr(arguments[i]));
        G.__xt_console.push('[' + lv + '] ' + parts.join(' ').slice(0, 300));
      };
    }
    c.assert = function (cond) { if (!cond) c.error.apply(null, Array.prototype.slice.call(arguments, 1)); };
    return c;
  }
  G.console = makeConsole();

  // TextEncoder / TextDecoder polyfills
  if (typeof G.TextEncoder === 'undefined') {
    G.TextEncoder = class TextEncoder {
      constructor() {}
      encode(str) {
        str = String(str);
        const bytes = [];
        for (let i = 0; i < str.length; i++) {
          let cp = str.charCodeAt(i);
          if (cp >= 0xD800 && cp <= 0xDBFF && i + 1 < str.length) {
            const lo = str.charCodeAt(i + 1);
            if (lo >= 0xDC00 && lo <= 0xDFFF) { cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00); i++; }
          } else if (cp >= 0xD800 && cp <= 0xDFFF) { cp = 0xFFFD; }
          if (cp < 0x80) bytes.push(cp);
          else if (cp < 0x800) { bytes.push(0xC0 | (cp >> 6), 0x80 | (cp & 63)); }
          else if (cp < 0x10000) { bytes.push(0xE0 | (cp >> 12), 0x80 | ((cp >> 6) & 63), 0x80 | (cp & 63)); }
          else { bytes.push(0xF0 | (cp >> 18), 0x80 | ((cp >> 12) & 63), 0x80 | ((cp >> 6) & 63), 0x80 | (cp & 63)); }
        }
        return new Uint8Array(bytes);
      }
      encodeInto(str, dest) {
        const b = this.encode(str);
        const n = Math.min(b.length, dest.length);
        dest.set(b.subarray(0, n));
        return { read: String(str).length, written: n };
      }
    };
  }
  if (typeof G.TextDecoder === 'undefined') {
    G.TextDecoder = class TextDecoder {
      constructor(label) { this.encoding = label || 'utf-8'; }
      decode(buf) {
        if (!buf) return '';
        let b = buf instanceof ArrayBuffer ? new Uint8Array(buf) : new Uint8Array(buf.buffer || buf, buf.byteOffset || 0, buf.byteLength !== undefined ? buf.byteLength : buf.length);
        let out = '', i = 0;
        while (i < b.length) {
          const x = b[i++];
          let cp = 0;
          if (x < 0x80) cp = x;
          else if ((x & 0xE0) === 0xC0 && i < b.length) cp = ((x & 31) << 6) | (b[i++] & 63);
          else if ((x & 0xF0) === 0xE0 && i + 1 < b.length) cp = ((x & 15) << 12) | ((b[i++] & 63) << 6) | (b[i++] & 63);
          else if ((x & 0xF8) === 0xF0 && i + 2 < b.length) cp = ((x & 7) << 18) | ((b[i++] & 63) << 12) | ((b[i++] & 63) << 6) | (b[i++] & 63);
          else cp = 0xFFFD;
          if (cp > 0xFFFF) {
            cp -= 0x10000;
            out += String.fromCharCode(0xD800 + (cp >> 10), 0xDC00 + (cp & 1023));
          } else out += String.fromCharCode(cp);
        }
        return out;
      }
    };
  }

  const B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  if (typeof G.btoa === 'undefined') {
    G.btoa = function (s) {
      s = String(s); let out = '';
      for (let i = 0; i < s.length; i += 3) {
        const a = s.charCodeAt(i) & 255, b = i + 1 < s.length ? s.charCodeAt(i + 1) & 255 : 0, c = i + 2 < s.length ? s.charCodeAt(i + 2) & 255 : 0;
        out += B64[a >> 2] + B64[((a & 3) << 4) | (b >> 4)] + (i + 1 < s.length ? B64[((b & 15) << 2) | (c >> 6)] : '=') + (i + 2 < s.length ? B64[c & 63] : '=');
      }
      return out;
    };
  }
  if (typeof G.atob === 'undefined') {
    G.atob = function (s) {
      s = String(s).replace(/[^A-Za-z0-9+/=]/g, ''); let out = '';
      for (let i = 0; i < s.length; i += 4) {
        const a = B64.indexOf(s[i]), b = B64.indexOf(s[i + 1]), c = B64.indexOf(s[i + 2]), d = B64.indexOf(s[i + 3]);
        out += String.fromCharCode((a << 2) | (b >> 4));
        if (s[i + 2] !== '=' && s[i + 2] !== undefined) out += String.fromCharCode(((b & 15) << 4) | (c >> 2));
        if (s[i + 3] !== '=' && s[i + 3] !== undefined) out += String.fromCharCode(((c & 3) << 6) | d);
      }
      return out;
    };
  }

  // URLSearchParams & URL polyfills (Boa has none)
  function decComp(s) {
    try { return decodeURIComponent(String(s).replace(/\+/g, ' ')); } catch (_) { return String(s).replace(/\+/g, ' '); }
  }
  function encComp(s) {
    return encodeURIComponent(String(s)).replace(/[!'()~]/g, function (c) { return '%' + c.charCodeAt(0).toString(16).toUpperCase(); });
  }
  class URLSearchParams {
    constructor(init) {
      this._list = [];
      if (init === undefined || init === null) return;
      if (typeof init === 'string') {
        let s = init.charAt(0) === '?' ? init.slice(1) : init;
        if (!s) return;
        const parts = s.split('&');
        for (const p of parts) {
          if (!p) continue;
          const eq = p.indexOf('=');
          if (eq < 0) this._list.push([decComp(p), '']);
          else this._list.push([decComp(p.slice(0, eq)), decComp(p.slice(eq + 1))]);
        }
      } else if (init instanceof URLSearchParams) {
        this._list = init._list.map(function (kv) { return [kv[0], kv[1]]; });
      } else if (typeof init.length === 'number' && typeof init !== 'string') {
        for (let i = 0; i < init.length; i++) this._list.push([String(init[i][0]), String(init[i][1])]);
      } else if (typeof init[Symbol.iterator] === 'function') {
        for (const kv of init) this._list.push([String(kv[0]), String(kv[1])]);
      } else {
        for (const k of Object.keys(init)) this._list.push([k, String(init[k])]);
      }
    }
    get size() { return this._list.length; }
    append(k, v) { this._list.push([String(k), String(v)]); }
    delete(k, v) {
      k = String(k);
      this._list = this._list.filter(function (kv) { return !(kv[0] === k && (v === undefined || kv[1] === String(v))); });
    }
    get(k) { k = String(k); for (const kv of this._list) if (kv[0] === k) return kv[1]; return null; }
    getAll(k) { k = String(k); const r = []; for (const kv of this._list) if (kv[0] === k) r.push(kv[1]); return r; }
    has(k, v) { k = String(k); for (const kv of this._list) if (kv[0] === k && (v === undefined || kv[1] === String(v))) return true; return false; }
    set(k, v) {
      k = String(k); v = String(v);
      let found = false; const out = [];
      for (const kv of this._list) {
        if (kv[0] === k) { if (!found) { out.push([k, v]); found = true; } }
        else out.push(kv);
      }
      if (!found) out.push([k, v]);
      this._list = out;
    }
    sort() { this._list.sort(function (a, b) { return a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0; }); }
    forEach(cb, thisArg) { for (const kv of this._list) cb.call(thisArg, kv[1], kv[0], this); }
    *keys() { for (const kv of this._list) yield kv[0]; }
    *values() { for (const kv of this._list) yield kv[1]; }
    *entries() { for (const kv of this._list) yield [kv[0], kv[1]]; }
    [Symbol.iterator]() { return this.entries(); }
    toString() { return this._list.map((kv) => encComp(kv[0]) + '=' + encComp(kv[1])).join('&'); }
  }

  function normPath(p) {
    const seg = String(p || '/').split('/');
    const out = [];
    for (let i = 0; i < seg.length; i++) {
      const s = seg[i];
      if (s === '.' || (s === '' && i > 0 && i < seg.length - 1)) continue;
      if (s === '..') { if (out.length > 1) out.pop(); continue; }
      out.push(s);
    }
    if (!out.length || out[0] !== '') out.unshift('');
    let r = out.join('/');
    if (!r.startsWith('/')) r = '/' + r;
    return r;
  }

  function resolveUrlParts(raw, base) {
    raw = String(raw);
    if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw)) return raw;
    let b = base || G.location && G.location.href || 'http://127.0.0.1:3123/';
    if (raw.startsWith('//')) return (b.match(/^[a-zA-Z0-9+.-:]+/) || ['http:'])[0] + raw;
    const m = b.match(/^([a-zA-Z][a-zA-Z0-9+.-]*:\/\/[^/?#]*)/);
    if (!m) return raw;
    if (raw.startsWith('/')) return m[1] + raw;
    const bm = b.match(/^([a-zA-Z][a-zA-Z0-9+.-]*:\/\/[^/?#]*)([^?#]*)/);
    let dir = bm ? bm[2] : '/';
    if (raw.startsWith('?')) return m[1] + (dir || '/') + raw;
    const slash = dir.lastIndexOf('/');
    return m[1] + (slash >= 0 ? dir.slice(0, slash + 1) : '/') + raw;
  }

  class URLParts {
    constructor(raw, base) {
      if (base) raw = resolveUrlParts(raw, base);
      raw = String(raw);
      const m = raw.match(/^([a-zA-Z][a-zA-Z0-9+.-]*:)?(?:\/\/([^/?#]*))?([^?#]*)(\?[^#]*)?(#.*)?$/);
      this.protocol = m && m[1] ? m[1].toLowerCase() : 'http:';
      const auth = m && m[2] !== undefined && m[2] !== null ? m[2] : '';
      let hostname = auth, port = '';
      const c = auth.lastIndexOf(':');
      if (c >= 0 && auth.charAt(c + 1).match(/[0-9]/)) { hostname = auth.slice(0, c); port = auth.slice(c + 1); }
      if ((this.protocol === 'http:' && port === '80') || (this.protocol === 'https:' && port === '443')) port = '';
      this.hostname = hostname.toLowerCase();
      this.port = port;
      this.host = this.hostname + (this.port ? ':' + this.port : '');
      this.pathname = m && m[3] ? normPath(m[3]) : '/';
      this.search = m && m[4] ? m[4] : '';
      this.hash = m && m[5] ? m[5] : '';
      this._sp = null;
    }
    get origin() { return this.protocol + '//' + this.host; }
    get href() {
      let s = this.protocol + '//' + this.host + this.pathname;
      if (this.search && this.search !== '?') s += (this.search.charAt(0) === '?' ? this.search : '?' + this.search);
      if (this.hash) s += (this.hash.charAt(0) === '#' ? this.hash : '#' + this.hash);
      return s;
    }
    set href(v) {
      const p = new URLParts(v, this.href);
      this.protocol = p.protocol; this.hostname = p.hostname; this.port = p.port; this.host = p.host;
      this.pathname = p.pathname; this.search = p.search; this.hash = p.hash; this._sp = null;
    }
    get searchParams() {
      if (!this._sp) this._sp = new URLSearchParams(this.search);
      return this._sp;
    }
    toString() { return this.href; }
    toJSON() { return this.href; }
  }

  if (typeof G.URL === 'undefined' || !G.URL || typeof G.URL.prototype.searchParams === 'undefined') {
    G.URL = URLParts;
  }
  G.URL.canParse = function (u, b) { try { new URLParts(u, b); return true; } catch (_) { return false; } };
  let __objUrlSeq = 1;
  G.URL.createObjectURL = function () { return 'blob:xt-' + (__objUrlSeq++); };
  G.URL.revokeObjectURL = function () {};
  if (typeof G.URLSearchParams === 'undefined') G.URLSearchParams = URLSearchParams;
  G.__xt_URL = URLParts;

  // Event / EventTarget
  class Event {
    constructor(type, init) {
      init = init || {};
      this.type = String(type);
      this.bubbles = !!init.bubbles;
      this.cancelable = !!init.cancelable;
      this.composed = !!init.composed;
      this.defaultPrevented = false;
      this.isTrusted = false;
      this.timeStamp = Date.now();
      this.target = null;
      this.currentTarget = null;
      this.eventPhase = 0;
      this.srcElement = null;
      this._propStop = false;
      this._allStop = false;
    }
    preventDefault() { if (this.cancelable) this.defaultPrevented = true; }
    stopPropagation() { this._propStop = true; }
    stopImmediatePropagation() { this._propStop = true; this._allStop = true; }
    composedPath() { return this._path ? this._path.slice() : []; }
    initEvent(type, bubbles, cancelable) { this.type = String(type); this.bubbles = !!bubbles; this.cancelable = !!cancelable; }
  }
  Event.NONE = 0; Event.CAPTURING_PHASE = 1; Event.AT_TARGET = 2; Event.BUBBLING_PHASE = 3;

  class CustomEvent extends Event {
    constructor(type, init) { super(type, init); this.detail = init && 'detail' in init ? init.detail : null; }
    initCustomEvent(type, bubbles, cancelable, detail) { this.initEvent(type, bubbles, cancelable); this.detail = detail; }
  }
  class UIEvent extends Event {
    constructor(type, init) { super(type, init); this.view = init && init.view ? init.view : G; this.detail = init && init.detail || 0; }
  }
  class MouseEvent extends UIEvent {
    constructor(type, init) {
      super(type, init); init = init || {};
      this.screenX = init.screenX || 0; this.screenY = init.screenY || 0;
      this.clientX = init.clientX || 0; this.clientY = init.clientY || 0;
      this.pageX = init.pageX || init.clientX || 0; this.pageY = init.pageY || init.clientY || 0;
      this.offsetX = this.clientX; this.offsetY = this.clientY;
      this.button = init.button || 0; this.buttons = init.buttons || 0;
      this.ctrlKey = !!init.ctrlKey; this.altKey = !!init.altKey; this.shiftKey = !!init.shiftKey; this.metaKey = !!init.metaKey;
      this.relatedTarget = init.relatedTarget || null;
    }
  }
  class KeyboardEvent extends UIEvent {
    constructor(type, init) {
      super(type, init); init = init || {};
      this.key = init.key || ''; this.code = init.code || '';
      this.keyCode = init.keyCode || 0; this.which = init.which || this.keyCode; this.charCode = init.charCode || 0;
      this.ctrlKey = !!init.ctrlKey; this.altKey = !!init.altKey; this.shiftKey = !!init.shiftKey; this.metaKey = !!init.metaKey;
      this.repeat = !!init.repeat; this.isComposing = false;
    }
  }
  class InputEvent extends UIEvent {
    constructor(type, init) { super(type, init); init = init || {}; this.data = init.data !== undefined ? init.data : null; this.inputType = init.inputType || ''; this.isComposing = !!init.isComposing; }
  }
  class PopStateEvent extends Event {
    constructor(type, init) { super(type, init); this.state = init && 'state' in init ? init.state : null; }
  }

  const listenerMaps = new WeakMap();
  function lmap(target) {
    let m = listenerMaps.get(target);
    if (!m) { m = new Map(); listenerMaps.set(target, m); }
    return m;
  }
  function normOpts(opts) {
    if (typeof opts === 'boolean') return { capture: opts, once: false };
    if (opts && typeof opts === 'object') return { capture: !!opts.capture, once: !!opts.once };
    return { capture: false, once: false };
  }
  function addListener(target, type, cb, opts) {
    if (!target || cb === null || cb === undefined) return;
    type = String(type);
    const o = fmtCapture(opts);
    const m = lmap(target);
    let list = m.get(type);
    if (!list) { list = []; m.set(type, list); }
    for (const r of list) if (r.cb === cb && r.capture === o.capture) return;
    list.push({ cb: cb, capture: o.capture, once: o.once });
  }
  function fmtCapture(opts) { return normOpts(opts); }
  function removeListener(target, type, cb, opts) {
    if (!target) return;
    type = String(type);
    const cap = normOpts(opts).capture;
    const m = lmap(target);
    const list = m.get(type);
    if (!list) return;
    m.set(type, list.filter(function (r) { return !(r.cb === cb && r.capture === cap); }));
  }

  function callCb(cb, thisVal, ev) {
    try {
      if (typeof cb === 'function') cb.call(thisVal, ev);
      else if (cb && typeof cb.handleEvent === 'function') cb.handleEvent(ev);
    } catch (e) { recordError(e, 'listener:' + ev.type); }
  }

  function invokeTargetListeners(target, ev, isTarget) {
    const list = (lmap(target).get(ev.type) || []).slice();
    for (const r of list) {
      if (ev._allStop) return;
      if (!isTarget && r.capture !== (ev.eventPhase === Event.CAPTURING_PHASE)) continue;
      if (r.once) removeListener(target, ev.type, r.cb, r.capture);
      callCb(r.cb, target, ev);
    }
    const handler = target['on' + ev.type];
    if (typeof handler === 'function' && !ev._allStop) {
      let res;
      try { res = handler.call(target, ev); } catch (e) { recordError(e, 'on' + ev.type); }
      if (res === false && ev.cancelable) ev.preventDefault();
    }
  }

  function dispatchEventImpl(target, ev) {
    if (!ev || typeof ev !== 'object') throw new TypeError('dispatchEvent requires Event object');
    if (!ev.preventDefault) {
      try { Object.setPrototypeOf(ev, Event.prototype); } catch (_) { ev.preventDefault = function () { this.defaultPrevented = true; }; }
    }
    ev.target = target; ev.srcElement = target;
    ev._propStop = false; ev._allStop = false;
    const up = [];
    if (target !== G) {
      let cur = target.parentNode || null;
      const seen = new Set();
      while (cur && !seen.has(cur)) { up.push(cur); seen.add(cur); cur = cur.parentNode; }
      up.push(G);
    }
    ev._path = [target].concat(up);
    ev.eventPhase = Event.CAPTURING_PHASE;
    const capOrder = up.slice().reverse();
    for (const t of capOrder) {
      if (ev._allStop || ev._propStop) break;
      ev.currentTarget = t;
      invokeTargetListeners(t, ev, false);
    }
    if (!ev._allStop && !ev._propStop) {
      ev.eventPhase = Event.AT_TARGET;
      ev.currentTarget = target;
      invokeTargetListeners(target, ev, true);
    }
    if (ev.bubbles) {
      ev.eventPhase = Event.BUBBLING_PHASE;
      for (const t of up) {
        if (ev._allStop || ev._propStop) break;
        ev.currentTarget = t;
        invokeTargetListeners(t, ev, false);
      }
    }
    ev.eventPhase = 0; ev.currentTarget = null;
    return !ev.defaultPrevented;
  }

  class EventTarget {
    constructor() {}
    addEventListener(type, cb, opts) { addListener(this, type, cb, opts); }
    removeEventListener(type, cb, opts) { removeListener(this, type, cb, opts); }
    dispatchEvent(ev) { return dispatchEventImpl(this, ev); }
  }

  class AbortSignal extends EventTarget {
    constructor() { super(); this._aborted = false; this.reason = undefined; this.onabort = null; }
    get aborted() { return this._aborted; }
    throwIfAborted() { if (this._aborted) throw this.reason; }
    _doAbort(reason) {
      if (this._aborted) return;
      this._aborted = true;
      this.reason = reason !== undefined ? reason : new Error('AbortError');
      this.dispatchEvent(new Event('abort'));
    }
    static abort(reason) { const s = new AbortSignal(); s._doAbort(reason); return s; }
    static timeout(ms) { const s = new AbortSignal(); setTimeout(function () { s._doAbort(new Error('TimeoutError')); }, ms || 0); return s; }
    static any(list) { const s = new AbortSignal(); for (const x of (list || [])) if (x && x.aborted) s._doAbort(x.reason); return s; }
  }
  class AbortController {
    constructor() { this.signal = new AbortSignal(); }
    abort(reason) { this.signal._doAbort(reason); }
  }

  class Headers {
    constructor(init) {
      this._m = new Map();
      if (!init) return;
      if (init instanceof Headers) { for (const [k, v] of init._m) this._m.set(k, v.slice()); }
      else if (typeof init[Symbol.iterator] === 'function' && typeof init !== 'string') { for (const kv of init) this.append(kv[0], kv[1]); }
      else { for (const k of Object.keys(init)) this.set(k, init[k]); }
    }
    get(k) { const a = this._m.get(String(k).toLowerCase()); return a ? a.join(', ') : null; }
    set(k, v) { this._m.set(String(k).toLowerCase(), [String(v)]); }
    append(k, v) { const key = String(k).toLowerCase(); const a = this._m.get(key) || []; a.push(String(v)); this._m.set(key, a); }
    has(k) { return this._m.has(String(k).toLowerCase()); }
    delete(k) { this._m.delete(String(k).toLowerCase()); }
    forEach(cb, t) { for (const [k, v] of this._m) cb.call(t, v.join(', '), k, this); }
    *entries() { for (const [k, v] of this._m) yield [k, v.join(', ')]; }
    keys() { return Array.from(this._m.keys())[Symbol.iterator](); }
    values() { return Array.from(this._m.values()).map(function (a) { return a.join(', '); })[Symbol.iterator](); }
    [Symbol.iterator]() { return this.entries(); }
  }

  G.addEventListener = function (t, cb, o) { addListener(G, t, cb, o); };
  G.removeEventListener = function (t, cb, o) { removeListener(G, t, cb, o); };
  G.dispatchEvent = function (ev) { return dispatchEventImpl(G, ev); };
  G.Event = Event; G.CustomEvent = CustomEvent; G.UIEvent = UIEvent; G.MouseEvent = MouseEvent;
  G.KeyboardEvent = KeyboardEvent; G.InputEvent = InputEvent; G.EventTarget = EventTarget;
  class PromiseRejectionEvent extends Event {
    constructor(type, init) { super(type, init); init = init || {}; this.promise = init.promise !== undefined ? init.promise : null; this.reason = init.reason; }
  }
  G.PromiseRejectionEvent = PromiseRejectionEvent;
  G.PopStateEvent = PopStateEvent; G.FocusEvent = UIEvent; G.WheelEvent = MouseEvent; G.PointerEvent = MouseEvent;
  G.AbortController = G.AbortController || AbortController; G.AbortSignal = G.AbortSignal || AbortSignal;
  G.Headers = G.Headers || Headers;

  // Timers / microtasks / MessageChannel
  const timers = new Map();
  let nextTimerId = 1;
  function makeTimer(fn, delay, interval, args) {
    let cb = fn;
    if (typeof cb !== 'function') {
      const code = String(cb);
      cb = function () { (0, eval)(code); };
    }
    const id = nextTimerId++;
    const d = Math.max(0, Number(delay) || 0);
    timers.set(id, { id: id, cb: cb, args: args || [], due: Date.now() + d, intervalMs: interval ? Math.max(1, d) : 0, interval: !!interval, alive: true });
    return id;
  }
  function clearTimer(id) {
    const n = Number(id);
    const t = timers.get(n);
    if (t) { t.alive = false; timers.delete(n); }
  }
  G.setTimeout = function (fn, delay) { return makeTimer(fn, delay, false, Array.prototype.slice.call(arguments, 2)); };
  G.clearTimeout = function (id) { clearTimer(id); };
  G.setInterval = function (fn, delay) { return makeTimer(fn, delay, true, Array.prototype.slice.call(arguments, 2)); };
  G.clearInterval = function (id) { clearTimer(id); };
  G.setImmediate = function (fn) { return G.setTimeout.apply(null, [fn, 0].concat(Array.prototype.slice.call(arguments, 1))); };
  G.clearImmediate = function (id) { clearTimer(id); };
  G.requestAnimationFrame = function (cb) { return G.setTimeout(function () { cb(Date.now()); }, 16); };
  G.cancelAnimationFrame = function (id) { clearTimer(id); };
  G.requestIdleCallback = function (cb, opts) { return G.setTimeout(function () { cb({ didTimeout: false, timeRemaining: function () { return 15; } }); }, (opts && opts.timeout) ? Math.min(opts.timeout, 10) : 1); };
  G.cancelIdleCallback = function (id) { clearTimer(id); };

  G.__xt_pending_timer_count = function () { return timers.size; };
  G.__xt_drain_due = function () {
    const now = Date.now();
    const dueList = [];
    for (const t of timers.values()) if (t.alive && t.due <= now) dueList.push(t);
    dueList.sort(function (a, b) { return a.due !== b.due ? a.due - b.due : a.id - b.id; });
    let executed = 0;
    for (const t of dueList) {
      if (!t.alive || executed >= 500) continue;
      if (t.interval) {
        t.due = Date.now() + t.intervalMs;
      } else {
        timers.delete(t.id);
        t.alive = false;
      }
      executed++;
      try { t.cb.apply(null, t.args); } catch (e) { recordError(e, 'timer'); }
    }
    return JSON.stringify({ executed: executed, remaining: timers.size });
  };

  if (typeof G.queueMicrotask !== 'function') {
    G.queueMicrotask = function (cb) {
      Promise.resolve().then(function () { cb(); });
    };
  }

  const perfOrigin = Date.now();
  G.performance = G.performance || {};
  G.performance.now = G.performance.now || function () { return Date.now() - perfOrigin + 0.123; };
  G.performance.timeOrigin = G.performance.timeOrigin || perfOrigin;
  for (const fnName of ['getEntries', 'getEntriesByType', 'getEntriesByName']) {
    if (typeof G.performance[fnName] !== 'function') G.performance[fnName] = function () { return []; };
  }
  for (const fnName of ['mark', 'measure', 'clearMarks', 'clearMeasures', 'clearResourceTimings', 'setResourceTimingBufferSize']) {
    if (typeof G.performance[fnName] !== 'function') G.performance[fnName] = function () {};
  }
  G.performance.toJSON = G.performance.toJSON || function () { return { timeOrigin: perfOrigin, now: G.performance.now() }; };
  G.performance.navigation = G.performance.navigation || { type: 0, redirectCount: 0 };
  G.performance.timing = G.performance.timing || { navigationStart: perfOrigin };

  G.navigator = G.navigator || {};
  Object.assign(G.navigator, {
    userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36 XINGTIAN-BoaPOC',
    language: 'zh-CN', languages: ['zh-CN', 'zh'], platform: 'Win32', hardwareConcurrency: 4,
    maxTouchPoints: 0, onLine: true, vendor: '', webdriver: false, cookieEnabled: true, doNotTrack: null, deviceMemory: 8,
    sendBeacon: function () { return false; }, javaEnabled: function () { return false; }
  });
  G.screen = { width: 1920, height: 1080, availWidth: 1920, availHeight: 1040, colorDepth: 24, pixelDepth: 24, orientation: { type: 'landscape-primary', angle: 0, addEventListener: function () {} } };
  G.innerWidth = 1920; G.innerHeight = 1080; G.outerWidth = 1920; G.outerHeight = 1080;
  G.devicePixelRatio = 1; G.screenX = 0; G.screenY = 0; G.scrollX = 0; G.scrollY = 0;
  G.pageXOffset = 0; G.pageYOffset = 0;
  G.scrollTo = function () {}; G.scroll = function () {}; G.scrollBy = function () {};
  G.getSelection = function () { return { removeAllRanges: function () {}, addRange: function () {}, toString: function () { return ''; }, rangeCount: 0 }; };
  G.alert = function () {}; G.confirm = function () { return false; }; G.prompt = function () { return null; };
  G.open = function () { return null; }; G.close = function () {}; G.print = function () {}; G.focus = function () {}; G.blur = function () {};

  function storageObj() {
    const m = new Map();
    return {
      get length() { return m.size; },
      key: function (i) { return Array.from(m.keys())[i] || null; },
      getItem: function (k) { k = String(k); return m.has(k) ? m.get(k) : null; },
      setItem: function (k, v) { m.set(String(k), String(v)); },
      removeItem: function (k) { m.delete(String(k)); },
      clear: function () { m.clear(); }
    };
  }
  G.localStorage = storageObj(); G.sessionStorage = storageObj();

  class MessageChannel {
    constructor() {
      const ch = this;
      this.port1 = makePort(); this.port2 = makePort();
      this.port1._other = this.port2; this.port2._other = this.port1;
      ch._ports = [this.port1, this.port2];
    }
  }
  function makePort() {
    const p = new EventTarget();
    p._onmessage = null; p.onmessage = null; p.onmessageerror = null;
    p.postMessage = function (data) {
      const other = p._other;
      if (!other) return;
      queueMicrotask(function () {
        const ev = new Event('message');
        ev.data = data; ev.ports = []; ev.origin = ''; ev.target = other; ev.currentTarget = other;
        try { other.dispatchEvent(ev); } catch (e) { recordError(e, 'message-dispatch'); }
      });
    };
    p.start = function () {}; p.close = function () { p._other = null; };
    return p;
  }
  G.MessageChannel = G.MessageChannel || MessageChannel;

  // Observers & CSS shims
  class MutationObserver {
    constructor(cb) { this._cb = cb; this._targets = []; }
    observe(t, opts) { if (t) this._targets.push([t, opts]); }
    disconnect() { this._targets = []; }
    takeRecords() { return []; }
  }
  class ResizeObserver {
    constructor(cb) { this._cb = cb; }
    observe() {} unobserve() {} disconnect() {}
  }
  class IntersectionObserver {
    constructor(cb) { this._cb = cb; this.root = null; this.rootMargin = ''; this.thresholds = [0]; }
    observe() {} unobserve() {} disconnect() {} takeRecords() { return []; }
  }
  class PerformanceObserver {
    constructor(cb) { this._cb = cb; }
    observe() {} disconnect() {} takeRecords() { return []; }
    static get supportedEntryTypes() { return []; }
  }
  G_M_O(MutationObserver);
  function G_M_O(C) { G.MutationObserver = C; G.ResizeObserver = ResizeObserver; G.IntersectionObserver = IntersectionObserver; G.PerformanceObserver = PerformanceObserver; }
  G.getComputedStyle = function () {
    return new Proxy({}, { get: function (t, p) { if (p === 'getPropertyValue') return function () { return ''; }; if (p === 'setProperty') return function () {}; return ''; } });
  };
  G.matchMedia = function (q) { return { matches: false, media: String(q || ''), onchange: null, addEventListener: function () {}, removeEventListener: function () {}, addListener: function () {}, removeListener: function () {}, dispatchEvent: function () { return false; } }; };

  // fetch via native pure-std TcpStream with custom headers (loopback-only)
  function makeByteStream(str) { return new G.ReadableStream({ start: function (c) { const b = new TextEncoder().encode(str); if (b.length) c.enqueue(b); c.close(); } }); }
  function collectInitHeaders(h) {
    const out = {};
    if (!h) return out;
    try {
      if (typeof h.forEach === 'function') { h.forEach(function (v, k) { out[String(k)] = String(v); }); }
      else if (Array.isArray(h)) { h.forEach(function (p) { out[String(p[0])] = String(p[1]); }); }
      else { Object.keys(h).forEach(function (k) { out[String(k)] = String(h[k]); }); }
    } catch (_) {}
    return out;
  }
  function fetchImpl(input, init) {
    init = init || {};
    let u = typeof input === 'string' ? input : (input && (input.url || input.href)) || String(input);
    if (typeof input === 'object' && input && input.headers && !init.headers) { init.headers = input.headers; }
    let abs;
    try { abs = new G.__xt_URL(u, G.location ? G.location.href : undefined).href; } catch (_) { abs = u; }
    const method = String(init.method || 'GET').toUpperCase();
    const body = init.body !== undefined && init.body !== null ? String(init.body) : '';
    const hdrObj = collectInitHeaders(init.headers);
    return Promise.resolve().then(function () {
      let raw;
      try { raw = __fetch_sync(abs, method, body, JSON.stringify(hdrObj)); } catch (e) { throw new TypeError('native fetch threw: ' + e); }
      let r;
      try { r = JSON.parse(raw); } catch (e) { throw new TypeError('fetch bridge bad JSON: ' + raw.slice(0, 120)); }
      if (G.__xt_fetch_log.length < 200) G.__xt_fetch_log.push({ url: abs, method: method, status: r.status || 0, ok: !!r.ok, ct: r.content_type || '', req_rsc: hdrObj.RSC || hdrObj.rsc || '', bytes: (r.body || '').length, note: r.method_note || '' });
      if (r.transport_error) throw new TypeError('fetch transport error for ' + abs + ': ' + (r.error || 'unknown'));
      const headers = new Headers();
      if (r.headers) { Object.keys(r.headers).forEach(function (k) { headers.set(k, r.headers[k]); }); }
      else if (r.content_type) headers.set('content-type', r.content_type);
      const resp = {
        ok: !!r.ok, status: r.status || 0, statusText: r.status_text || '', url: r.url || abs,
        redirected: (r.url || abs) !== abs, type: 'basic', headers: headers, bodyUsed: false, body: makeByteStream(r.body || ''),
        text: function () { return Promise.resolve(r.body || ''); },
        json: function () { return Promise.resolve(JSON.parse(r.body || 'null')); },
        arrayBuffer: function () { const ab = new TextEncoder().encode(r.body || ''); return Promise.resolve(ab.buffer); },
        clone: function () { return resp; }
      };
      return resp;
    });
  }
  G.fetch = fetchImpl;

  // Web Streams minimal polyfill (Boa has none)
  class DOMException extends Error {
    constructor(message, name) { super(message || ''); this.name = name || 'Error'; try { Object.setPrototypeOf(this, DOMException.prototype); } catch (_) {} }
  }
  if (!G.DOMException) G.DOMException = DOMException;

  class ReadableStream {
    constructor(underlyingSource, strategy) {
      underlyingSource = underlyingSource || {};
      this._queue = [];
      this._pending = [];
      this._state = 'readable';
      this._storedError = undefined;
      this._pulling = false;
      this._source = underlyingSource;
      const self = this;
      this._controller = {
        get desiredSize() { return self._state === 'readable' ? (strategy && strategy.highWaterMark !== undefined ? strategy.highWaterMark : 1) - self._queue.length : 0; },
        close: function () { if (self._state !== 'readable') return; self._state = 'closed'; const pend = self._pending.splice(0); for (const r of pend) r.resolve({ value: undefined, done: true }); },
        enqueue: function (chunk) {
          if (self._state !== 'readable') return;
          if (self._pending.length > 0) { const r = self._pending.shift(); r.resolve({ value: chunk, done: false }); }
          else self._queue.push(chunk);
        },
        error: function (e) { if (self._state !== 'readable') return; self._state = 'errored'; self._storedError = e; const pend = self._pending.splice(0); for (const r of pend) r.reject(e); }
      };
      const startRes = underlyingSource.start ? underlyingSource.start(this._controller) : undefined;
      Promise.resolve(startRes).catch((e) => this._controller.error(e)).then(() => { this._maybePull(); });
    }
    _maybePull() {
      const self = this;
      if (this._state !== 'readable' || this._pulling || !this._source.pull) return;
      if (this._queue.length === 0 || this._pending.length > 0) {
        this._pulling = true;
        let r;
        try { r = this._source.pull(this._controller); } catch (e) { this._pulling = false; this._controller.error(e); return; }
        Promise.resolve(r).then(function () { self._pulling = false; }, function (e) { self._pulling = false; self._controller.error(e); });
      }
    }
    getReader() {
      if (this._locked) throw new TypeError('ReadableStream is locked');
      this._locked = true;
      const stream = this;
      let closedResolve;
      const closed = new Promise(function (res) { closedResolve = res; });
      const r = new ReadableStreamDefaultReader(stream);
      r.closed = closed;
      r.releaseLock = function () { stream._locked = false; closedResolve(undefined); };
      return r;
    }
    cancel(reason) { this._state = 'closed'; this._queue = []; const pend = this._pending.splice(0); for (const r of pend) r.resolve({ value: undefined, done: true }); return Promise.resolve(); }
    pipeThrough(transform) { return transform && transform.readable; }
    pipeTo(dest) { return Promise.resolve(); }
    tee() { return [this, this]; }
    static from(iterable) {
      const it = iterable[Symbol.iterator]();
      return new ReadableStream({
        pull: function (controller) { const n = it.next(); if (n.done) controller.close(); else controller.enqueue(n.value); }
      });
    }
    get locked() { return !!this._locked; }
  }
  class ReadableStreamDefaultReader {
    constructor(stream) { this._stream = stream || null; this.closed = Promise.resolve(undefined); }
    read() {
      const s = this._stream;
      if (!s) return Promise.reject(new TypeError('no stream'));
      if (s._queue.length > 0) { const v = s._queue.shift(); s._maybePull(); return Promise.resolve({ value: v, done: false }); }
      if (s._state === 'closed') return Promise.resolve({ value: undefined, done: true });
      if (s._state === 'errored') return Promise.reject(s._storedError);
      s._maybePull();
      if (s._queue.length > 0) { const v = s._queue.shift(); return Promise.resolve({ value: v, done: false }); }
      const p = new Promise((resolve, reject) => { s._pending.push({ resolve: resolve, reject: reject }); });
      s._maybePull();
      return p;
    }
    cancel(reason) { return this._stream ? this._stream.cancel(reason) : Promise.resolve(); }
    releaseLock() { if (this._stream) this._stream._locked = false; this._stream = null; }
  }
  class WritableStream {
    constructor(underlyingSink) {
      underlyingSink = underlyingSink || {};
      this._sink = underlyingSink; this._state = 'writable';
      const s = underlyingSink.start ? underlyingSink.start({}) : undefined;
      Promise.resolve(s).catch(() => {});
    }
    getWriter() {
      const s = this;
      return {
        get closed() { return Promise.resolve(undefined); },
        ready: Promise.resolve(undefined),
        write: function (chunk) { return Promise.resolve(s._sink.write ? s._sink.write(chunk) : undefined); },
        close: function () { if (s._sink.close) s._sink.close(); return Promise.resolve(); },
        abort: function (r) { if (s._sink.abort) s._sink.abort(r); return Promise.resolve(); },
        releaseLock: function () {}
      };
    }
  }
  class TransformStream {
    constructor(transformer) {
      transformer = transformer || {};
      let readableController;
      const readable = new ReadableStream({ start: function (c) { readableController = c; } });
      this.readable = readable;
      this.writable = new WritableStream({
        write: (chunk) => {
          const ctrl = { enqueue: function (c) { readableController.enqueue(c); }, terminate: function () { readableController.close(); }, error: function (e) { readableController.error(e); } };
          if (transformer.transform) return transformer.transform(chunk, ctrl);
          readableController.enqueue(chunk);
          return undefined;
        },
        close: () => { if (transformer.flush) return transformer.flush({ terminate: function () {} }); readableController.close(); }
      });
    }
  }
  Object.assign(G, { ReadableStream: G.ReadableStream || ReadableStream, ReadableStreamDefaultReader: G.ReadableStreamDefaultReader || ReadableStreamDefaultReader, WritableStream: G.WritableStream || WritableStream, TransformStream: G.TransformStream || TransformStream });

  // location & history shims
  const initialUrl = G.__xt_page_url || 'http://127.0.0.1:3123/';
  const loc = { href: initialUrl, origin: '', protocol: 'http:', host: '', hostname: '', port: '', pathname: '/', search: '', hash: '', ancestorOrigins: { length: 0, item: function () { return null; } } };
  function syncLoc(uStr) {
    const p = new G.__xt_URL(uStr, loc.href || undefined);
    loc.origin = p.origin; loc.protocol = p.protocol; loc.host = p.host; loc.hostname = p.hostname;
    loc.port = p.port; loc.pathname = p.pathname; loc.search = p.search; loc.hash = p.hash;
    loc.href = p.href;
  }
  syncLoc(initialUrl);
  loc.toString = function () { return loc.href; };
  loc.assign = function (u) { G.__xt_navigation_log.push('location.assign:' + u); syncLoc(u); };
  loc.replace = function (u) { G.__xt_navigation_log.push('location.replace:' + u); syncLoc(u); };
  loc.reload = function () { G.__xt_reload_count = (G.__xt_reload_count || 0) + 1; G.__xt_navigation_log.push('location.reload'); };
  G.location = loc;

  const historyState = { _stack: [{ url: loc.href, state: null }], _idx: 0, state: null, length: 1, scrollRestoration: 'auto' };
  historyState.pushState = function (st, title, url) {
    let u = loc.href;
    if (url !== undefined && url !== null) { u = new G.__xt_URL(String(url), loc.href).href; syncLoc(u); }
    historyState._stack.splice(historyState._idx + 1);
    historyState._stack.push({ url: u, state: st }); historyState._idx = historyState._stack.length - 1;
    historyState.state = st; historyState.length = historyState._stack.length;
    G.__xt_navigation_log.push('pushState:' + u);
  };
  historyState.replaceState = function (st, title, url) {
    let u = loc.href;
    if (url !== undefined && url !== null) { u = new G.__xt_URL(String(url), loc.href).href; syncLoc(u); }
    historyState._stack[historyState._idx] = { url: u, state: st };
    historyState.state = st;
    G.__xt_navigation_log.push('replaceState:' + u);
  };
  historyState.go = function (delta) {
    delta = Number(delta) || 0;
    const ni = Math.min(historyState._stack.length - 1, Math.max(0, historyState._idx + delta));
    if (ni !== historyState._idx) {
      historyState._idx = ni; const ent = historyState._stack[ni];
      historyState.state = ent.state; syncLoc(ent.url);
      try { G.dispatchEvent(new PopStateEvent('popstate', { state: ent.state })); } catch (e) { recordError(e, 'popstate'); }
    }
  };
  historyState.back = function () { historyState.go(-1); };
  historyState.forward = function () { historyState.go(1); };
  G.history = historyState;

  // DOM Node / Element wrappers over native atomics
  const nodeCache = new Map();
  let documentObj = null;
  let activeElement = null;

  function makeNodeList(arr) {
    if (!Object.prototype.hasOwnProperty.call(arr, 'item')) {
      Object.defineProperty(arr, 'item', { value: function (i) { return this[i] || null; }, enumerable: false, configurable: true });
      Object.defineProperty(arr, 'forEach', { value: Array.prototype.forEach, enumerable: false, configurable: true, writable: true });
    }
    return arr;
  }
  function wrapId(id) {
    if (id === null || id === undefined || id < 0) return null;
    if (id === 0) return documentObj;
    const cached = nodeCache.get(id);
    if (cached) return cached;
    const nt = Number(__dom_node_type(id));
    let proto;
    if (nt === 3) proto = Text.prototype;
    else if (nt === 8) proto = Comment.prototype;
    else if (nt === 11) proto = DocumentFragment.prototype;
    else {
      const tag = String(__dom_tag_name(id) || '').toLowerCase();
      proto = elementProtoForTag(tag);
    }
    const obj = Object.create(proto);
    obj._id = id;
    nodeCache.set(id, obj);
    return obj;
  }

  function wrapNodeListIds(jsonArr, filterFn) {
    const ids = JSON.parse(jsonArr);
    const out = [];
    for (const id of ids) {
      const w = wrapId(id);
      if (w && (!filterFn || filterFn(w))) out.push(w);
    }
    return makeNodeList(out);
  }

  function nodeChildren(n) {
    return wrapNodeListIds(__dom_child_ids(n._id), null);
  }

  function hookAppendedScript(node) {
    try {
      if (!node || node.nodeType !== 1) return;
      const tn = String(node.tagName).toUpperCase();
      if (tn === 'SCRIPT') {
        const src = node.getAttribute('src');
        if (src) {
          const abs = new G.__xt_URL(src, G.location.href).href;
          G.__xt_dynamic_scripts.push({ kind: 'external', id: node._id, src: abs });
        }
      } else if (tn === 'LINK' && String(node.getAttribute('rel') || '').toLowerCase() === 'stylesheet') {
        const href = node.getAttribute('href');
        if (href) G.__xt_dynamic_scripts.push({ kind: 'stylesheet', id: node._id, src: new G.__xt_URL(href, G.location.href).href });
      }
    } catch (e) { recordError(e, 'dynamic-script-hook'); }
  }

  class Node extends EventTarget {
    constructor(id) { super(); this._id = typeof id === 'number' ? id : 0; }
    get nodeType() { return Number(__dom_node_type(this._id)); }
    get nodeName() {
      const t = this.nodeType;
      if (t === 1) return String(__dom_tag_name(this._id)).toUpperCase();
      if (t === 3) return '#text';
      if (t === 8) return '#comment';
      if (t === 11) return '#document-fragment';
      return '#document';
    }
    get nodeValue() { return this.nodeType === 3 || this.nodeType === 8 ? __dom_text_content(this._id) : null; }
    set nodeValue(v) { if (this.nodeType === 3 || this.nodeType === 8) __dom_set_text_content(this._id, v == null ? '' : String(v)); }
    get textContent() { return __dom_text_content(this._id); }
    set textContent(v) { __dom_set_text_content(this._id, v == null ? '' : String(v)); }
    get parentNode() { const g = __dom_parent_id(this._id); return g >= 0 ? wrapId(g) : null; }
    get parentElement() { const p = this.parentNode; return p && p.nodeType === 1 ? p : null; }
    get childNodes() { return nodeChildren(this); }
    get firstChild() { const c = this.childNodes; return c.length ? c[0] : null; }
    get lastChild() { const c = this.childNodes; return c.length ? c[c.length - 1] : null; }
    get nextSibling() {
      const p = this.parentNode; if (!p) return null;
      const cs = p.childNodes; const i = cs.indexOf(this); return i >= 0 && i + 1 < cs.length ? cs[i + 1] : null;
    }
    get previousSibling() {
      const p = this.parentNode; if (!p) return null;
      const cs = p.childNodes; const i = cs.indexOf(this); return i > 0 ? cs[i - 1] : null;
    }
    get ownerDocument() { return this._id === 0 ? null : documentObj; }
    get namespaceURI() { return this.nodeType === 1 ? 'http://www.w3.org/1999/xhtml' : null; }
    get baseURI() { return G.location ? G.location.href : 'http://127.0.0.1:3123/'; }
    get isConnected() { return this._id === 0 || __dom_contains(0, this._id); }
    get nodeTypeName() { return this.nodeName; }
    appendChild(child) {
      if (!child) throw new TypeError('appendChild null');
      const cid = child._id;
      __dom_append_child(this._id, cid);
      hookAppendedScript(child);
      return child;
    }
    removeChild(child) {
      if (!child) throw new TypeError('removeChild null');
      __dom_remove_child(this._id, child._id);
      return child;
    }
    insertBefore(node, ref) {
      if (!node) throw new TypeError('insertBefore null');
      __dom_insert_before_safe(this, node, ref);
      hookAppendedScript(node);
      return node;
    }
    replaceChild(newNode, oldNode) {
      if (!newNode || !oldNode) throw new TypeError('replaceChild invalid');
      if (oldNode.parentNode === this) {
        this.insertBefore(newNode, oldNode);
        this.removeChild(oldNode);
      }
      return oldNode;
    }
    cloneNode(deep) {
      const nid = __dom_clone_node(this._id, deep !== false);
      return wrapId(nid);
    }
    contains(other) { return !!(other && typeof other._id === 'number') ? __dom_contains_safe(this._id, other._id) : false; }
    hasChildNodes() { return this.childNodes.length > 0; }
    normalize() {}
    replaceChildren() {
      while (this.firstChild) this.removeChild(this.firstChild);
      for (let i = 0; i < arguments.length; i++) {
        const n = arguments[i];
        this.appendChild(typeof n === 'string' ? documentObj.createTextNode(n) : n);
      }
    }
    getRootNode() { let cur = this; while (cur && cur.parentNode) cur = cur.parentNode; return cur || this; }
    remove() { const p = this.parentNode; if (p) p.removeChild(this); }
    compareDocumentPosition(other) {
      if (other === this) return 0;
      if (!other || !other._id) return 37;
      return 4;
    }
    insertAdjacentElement(pos, el) {
      const p = pos.toLowerCase();
      if (p === 'beforebegin') { const par = this.parentNode; if (par) par.insertBefore(el, this); }
      else if (p === 'afterend') { const par = this.parentNode; if (par) par.insertBefore(el, this.nextSibling); }
      else if (p === 'afterbegin') { this.insertBefore(el, this.firstChild); }
      else { this.appendChild(el); }
      return el;
    }
    insertAdjacentText(pos, txt) { return this.insertAdjacentElement(pos, documentObj.createTextNode(String(txt))); }
    insertAdjacentHTML(pos, html) {
      const tmp = documentObj.createElement('div');
      tmp.innerHTML = html;
      const frag = documentObj.createDocumentFragment();
      while (tmp.firstChild) frag.appendChild(tmp.firstChild);
      this.insertAdjacentElement(pos, frag);
    }
  }
  function __dom_insert_before_safe(target, node, ref) { __dom_insert_before(target._id, node._id, ref && typeof ref._id === 'number' ? ref._id : -1); }
  function __dom_contains_safe(a, b) { return __dom_contains(a, b); }

  function camelToKebab(s) {
    return String(s).replace(/[A-Z]/g, function (m) { return '-' + m.toLowerCase(); }).replace(/^ms-/, '-ms-');
  }
  function makeStyleObj(el) {
    function readMap() {
      const css = String(el.getAttribute('style') || '');
      const m = new Map();
      for (const part of css.split(';')) {
        const idx = part.indexOf(':');
        if (idx > 0) { const k = part.slice(0, idx).trim().toLowerCase(); if (k) m.set(k, part.slice(idx + 1).trim()); }
      }
      return m;
    }
    function writeMap(m) {
      const parts = [];
      for (const [k, v] of m) if (v !== '' && v !== null && v !== undefined) parts.push(k + ': ' + v);
      el.setAttribute('style', parts.join('; '));
    }
    const api = {
      get cssText() { return String(el.getAttribute('style') || ''); },
      set cssText(v) { el.setAttribute('style', String(v)); },
      setProperty: function (k, v, prio) { const m = readMap(); m.set(String(k).toLowerCase(), String(v)); writeMap(m); },
      getPropertyValue: function (k) { const m = readMap(); return m.get(String(k).toLowerCase()) || ''; },
      removeProperty: function (k) { const m = readMap(); const old = m.get(String(k).toLowerCase()) || ''; m.delete(String(k).toLowerCase()); writeMap(m); return old; },
      getPropertyPriority: function () { return ''; },
      item: function (i) { return Array.from(readMap().keys())[i] || ''; }
    };
    return new Proxy(api, {
      get: function (t, p) {
        if (p in t) return t[p];
        if (typeof p !== 'string') return undefined;
        if (p.length === 1 && !isNaN(Number(p))) return t.item(Number(p));
        return t.getPropertyValue(camelToKebab(p));
      },
      set: function (t, p, v) {
        if (p === 'cssText') { t.cssText = v; return true; }
        if (typeof p === 'string') { const m = readMap(); m.set(camelToKebab(p), String(v)); writeMap(m); }
        return true;
      }
    });
  }

  class Element extends Node {
    constructor(id) { super(typeof id === 'number' ? id : __dom_create_element('div')); }
    get tagName() { return String(__dom_tag_name(this._id)).toUpperCase(); }
    get localName() { return String(__dom_tag_name(this._id)).toLowerCase(); }
    get id() { return this.getAttribute('id') || ''; }
    set id(v) { this.setAttribute('id', v == null ? '' : String(v)); }
    get className() { return this.getAttribute('class') || ''; }
    set className(v) { this.setAttribute('class', vToStr(v)); }
    get classList() {
      const el = this;
      return {
        get length() { return el.className.split(/\s+/).filter(Boolean).length; },
        contains: function (c) { return el.className.split(/\s+/).indexOf(String(c)) >= 0; },
        add: function () { const s = new Set(el.className.split(/\s+/).filter(Boolean)); for (let i = 0; i < arguments.length; i++) s.add(String(arguments[i])); el.className = Array.from(s).join(' '); },
        remove: function () { const rm = new Set(); for (let i = 0; i < arguments.length; i++) rm.add(String(arguments[i])); el.className = el.className.split(/\s+/).filter(function (x) { return x && !rm.has(x); }).join(' '); },
        toggle: function (c, force) { c = String(c); const has = this.contains(c); const want = force !== undefined ? !!force : !has; if (want && !has) this.add(c); if (!want && has) this.remove(c); return want; },
        replace: function (a, b) { if (!this.contains(a)) return false; this.remove(a); this.add(b); return true; },
        item: function (i) { return el.className.split(/\s+/).filter(Boolean)[i] || null; },
        toString: function () { return el.className; },
        value: el.className
      };
    }
    get style() { if (!this._styleProxy) this._styleProxy = makeStyleObj(this); return this._styleProxy; }
    get innerHTML() { return __dom_inner_html(this._id); }
    set innerHTML(v) { __dom_set_inner_html(this._id, v == null ? '' : String(v)); }
    get outerHTML() { return __dom_outer_html(this._id); }
    get attributes() {
      const el = this;
      const toAttr = function (n) { const v = el.getAttribute(n) || ''; return { name: n, nodeName: n, localName: n, value: v, nodeValue: v, namespaceURI: null }; };
      return new Proxy({}, {
        get: function (t, p) {
          const names = JSON.parse(__dom_attr_names(el._id));
          if (p === 'length') return names.length;
          if (p === 'item') return function (i) { return names[i] !== undefined ? toAttr(names[i]) : null; };
          if (p === 'namedItem') return function (n) { return names.indexOf(String(n).toLowerCase()) >= 0 ? toAttr(String(n).toLowerCase()) : null; };
          if (p === Symbol.iterator) return function* () { const ns = JSON.parse(__dom_attr_names(el._id)); for (const n of ns) yield toAttr(n); };
          if (typeof p === 'string' && p !== '' && String(Number(p)) === p) { const i = Number(p); return i < names.length ? toAttr(names[i]) : undefined; }
          return undefined;
        },
        ownKeys: function () { return JSON.parse(__dom_attr_names(el._id)).map((_, i) => String(i)); },
        getOwnPropertyDescriptor: function () { return { enumerable: true, configurable: true }; }
      });
    }
    get children() { return makeNodeList(nodeChildren(this).filter(function (c) { return c.nodeType === 1; })); }
    get childElementCount() { return this.children.length; }
    get firstElementChild() { return this.children[0] || null; }
    get lastElementChild() { const cs = this.children; return cs.length ? cs[cs.length - 1] : null; }
    get nextElementSibling() {
      let n = this.nextSibling; while (n && n.nodeType !== 1) n = n.nextSibling; return n;
    }
    get previousElementSibling() {
      let n = this.previousSibling; while (n && n.nodeType !== 1) n = n.previousSibling; return n;
    }
    getAttribute(k) { const v = __dom_get_attr(this._id, String(k).toLowerCase()); return v === null || v === undefined ? null : String(v); }
    setAttribute(k, v) { __dom_set_attr(this._id, String(k).toLowerCase(), v == null ? 'null' : String(v)); }
    removeAttribute(k) { __dom_remove_attr(this._id, String(k).toLowerCase()); }
    hasAttribute(k) { return this.getAttribute(k) !== null; }
    hasAttributes() { return JSON.parse(__dom_attr_names(this._id)).length > 0; }
    toggleAttribute(k, force) {
      const has = this.hasAttribute(k);
      const want = force !== undefined ? !!force : !has;
      if (want && !has) this.setAttribute(k, '');
      else if (!want && has) this.removeAttribute(k);
      return want;
    }
    setAttributeNS(ns, k, v) { this.setAttribute(k, v); }
    getAttributeNS(ns, k) { return this.getAttribute(k); }
    removeAttributeNS(ns, k) { this.removeAttribute(k); }
    hasAttributeNS(ns, k) { return this.hasAttribute(k); }
    removeAttributeNode(attr) { if (attr && attr.name) { const v = this.getAttribute(attr.name); this.removeAttribute(attr.name); return { name: attr.name, value: v == null ? '' : v }; } return null; }
    setAttributeNode(attr) { if (attr && attr.name) this.setAttribute(attr.name, attr.value || ''); return attr; }
    getAttributeNames() { return JSON.parse(__dom_attr_names(this._id)); }
    getElementsByTagName(tag) {
      const ids = JSON.parse(__dom_elements_by_tag(String(tag).toLowerCase(), this._id)).filter((x) => x !== this._id);
      return makeNodeList(ids.map(wrapId).filter(Boolean));
    }
    getElementsByClassName(cls) {
      const wanted = String(cls).split(/\s+/).filter(Boolean);
      const out = [];
      const walk = (node) => {
        for (const ch of node.childNodes) {
          if (ch.nodeType === 1) {
            const have = (ch.getAttribute('class') || '').split(/\s+/);
            if (wanted.every(function (w) { return have.indexOf(w) >= 0; })) out.push(ch);
            walk(ch);
          }
        }
      };
      walk(this);
      return makeNodeList(out);
    }
    querySelector(sel) { const r = queryAll(this, sel, false); return r.length ? r[0] : null; }
    querySelectorAll(sel) { return makeNodeList(queryAll(this, sel, true)); }
    matches(sel) { return matchesSelector(this, sel); }
    msMatchesSelector(sel) { return this.matches(sel); }
    webkitMatchesSelector(sel) { return this.matches(sel); }
    closest(sel) {
      let cur = this;
      while (cur && cur.nodeType === 1) { if (matchesSelector(cur, sel)) return cur; cur = cur.parentElement; }
      return null;
    }
    click() { this.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, view: G })); }
    focus() { activeElement = this; this.dispatchEvent(new Event('focus', { bubbles: false })); this.dispatchEvent(new Event('focusin', { bubbles: true })); }
    blur() { if (activeElement === this) activeElement = null; this.dispatchEvent(new Event('blur', { bubbles: false })); this.dispatchEvent(new Event('focusout', { bubbles: true })); }
    getBoundingClientRect() { return JSON.parse(__dom_get_rect()); }
    getClientRects() { return [this.getBoundingClientRect()]; }
    attachShadow(init) { this._shadowRoot = documentObj.createDocumentFragment(); return this._shadowRoot; }
    get shadowRoot() { return this._shadowRoot || null; }
    setPointerCapture() {} releasePointerCapture() {} hasPointerCapture() { return false; }
    setSelectionRange() {} select() {} setCustomValidity() {}
    checkValidity() { return true; } reportValidity() { return true; }
    attachEvent(ev, fn) { addListener(this, String(ev).replace(/^on/, ''), fn); }
    detachEvent(ev, fn) { removeListener(this, String(ev).replace(/^on/, ''), fn); }
    get value() { return __dom_get_value(this._id); }
    set value(v) { __dom_set_value(this._id, v == null ? '' : String(v)); }
    get defaultValue() { return this.getAttribute('value') || ''; }
    set defaultValue(v) { this.setAttribute('value', String(v)); }
    get checked() { return this._checked !== undefined ? this._checked : this.getAttribute('checked') !== null; }
    set checked(v) { this._checked = !!v; }
    get defaultChecked() { return this.getAttribute('checked') !== null; }
    set defaultChecked(v) { if (v) this.setAttribute('checked', ''); else this.removeAttribute('checked'); }
    get disabled() { return this._disabled !== undefined ? this._disabled : this.getAttribute('disabled') !== null; }
    set disabled(v) { this._disabled = !!v; if (v) this.setAttribute('disabled', ''); else this.removeAttribute('disabled'); }
    get type() { const t = this.getAttribute('type'); return t !== null ? t : (this.localName === 'input' ? 'text' : ''); }
    set type(v) { this.setAttribute('type', String(v)); }
    get name() { return this.getAttribute('name') || ''; }
    set name(v) { this.setAttribute('name', String(v)); }
    get href() { const h = this.getAttribute('href'); if (h === null) return ''; try { return new G.__xt_URL(h, this.baseURI).href; } catch (_) { return h; } }
    set href(v) { this.setAttribute('href', String(v)); }
    get src() { const h = this.getAttribute('src'); if (h === null) return ''; try { return new G.__xt_URL(h, this.baseURI).href; } catch (_) { return h; } }
    set src(v) { this.setAttribute('src', String(v)); }
    get htmlFor() { return this.getAttribute('for') || ''; }
    set htmlFor(v) { this.setAttribute('for', String(v)); }
    get rel() { return this.getAttribute('rel') || ''; }
    set rel(v) { this.setAttribute('rel', String(v)); }
    get as() { return this.getAttribute('as') || ''; }
    set as(v) { this.setAttribute('as', String(v)); }
    get media() { return this.getAttribute('media') || ''; }
    set media(v) { this.setAttribute('media', String(v)); }
    get crossOrigin() { return this.getAttribute('crossorigin'); }
    set crossOrigin(v) { if (v === null) this.removeAttribute('crossorigin'); else this.setAttribute('crossorigin', String(v)); }
    get integrity() { return this.getAttribute('integrity') || ''; }
    set integrity(v) { this.setAttribute('integrity', String(v)); }
    get content() { return this.getAttribute('content') || ''; }
    set content(v) { this.setAttribute('content', String(v)); }
    get property() { return this.getAttribute('property') || ''; }
    set property(v) { this.setAttribute('property', String(v)); }
    get charSet() { return this.getAttribute('charset') || ''; }
    set charSet(v) { this.setAttribute('charset', String(v)); }
    get placeholder() { return this.getAttribute('placeholder') || ''; }
    set placeholder(v) { this.setAttribute('placeholder', String(v)); }
    get title() { return this.getAttribute('title') || ''; }
    set title(v) { this.setAttribute('title', String(v)); }
    get tabIndex() { return Number(this.getAttribute('tabindex') || -1); }
    set tabIndex(v) { this.setAttribute('tabindex', String(v)); }
    get width() { return Number(this.getAttribute('width') || 0); }
    set width(v) { this.setAttribute('width', String(v)); }
    get height() { return Number(this.getAttribute('height') || 0); }
    set height(v) { this.setAttribute('height', String(v)); }
  }
  function vToStr(v) { return v == null ? '' : String(v); }

  class CharacterData extends Node {
    get data() { return __dom_text_content(this._id); }
    set data(v) { __dom_set_text_content(this._id, v == null ? '' : String(v)); }
    get length() { return this.data.length; }
    appendData(s) { this.data = this.data + String(s); }
    deleteData(offset, count) { this.data = this.data.slice(0, offset) + this.data.slice(offset + count); }
    insertData(offset, s) { this.data = this.data.slice(0, offset) + String(s) + this.data.slice(offset); }
    replaceData(offset, count, s) { this.data = this.data.slice(0, offset) + String(s) + this.data.slice(offset + count); }
    substringData(offset, count) { return this.data.substr(offset, count); }
  }
  class Text extends CharacterData {
    constructor(text) { super(typeof text === 'number' ? text : __dom_create_text(vToStr(text))); }
    get nodeValue() { return this.data; }
    set nodeValue(v) { this.data = v; }
    splitText(offset) {
      const rest = this.data.slice(offset); this.data = this.data.slice(0, offset);
      const nt = documentObj.createTextNode(rest);
      if (this.parentNode) this.parentNode.insertBefore(nt, this.nextSibling);
      return nt;
    }
  }
  class Comment extends CharacterData {
    constructor(text) { super(typeof text === 'number' ? text : __dom_create_comment(vToStr(text))); }
  }
  class DocumentFragment extends Node {
    constructor(id) { super(typeof id === 'number' ? id : __dom_create_fragment()); }
    get children() { return makeNodeList(nodeChildren(this).filter(function (c) { return c.nodeType === 1; })); }
    get firstElementChild() { return this.children[0] || null; }
    get lastElementChild() { const c = this.children; return c.length ? c[c.length - 1] : null; }
    get childElementCount() { return this.children.length; }
    getElementById(id) { return queryAll(this, '#' + cssIdent(id), true)[0] || null; }
    querySelector(s) { const r = queryAll(this, s, false); return r.length ? r[0] : null; }
    querySelectorAll(s) { return makeNodeList(queryAll(this, s, true)); }
    getElementsByTagName(tag) { return Element.prototype.getElementsByTagName.call(this, tag); }
  }
  class HTMLElement extends Element {
    constructor(id) { super(typeof id === 'number' ? id : __dom_create_element('div')); }
    get innerText() { return this.textContent; }
    set innerText(v) { this.textContent = v; }
    get offsetWidth() { return 200; }
    get offsetHeight() { return 30; }
    get offsetLeft() { return 0; }
    get offsetTop() { return 0; }
    get clientWidth() { return 200; }
    get clientHeight() { return 30; }
    get clientTop() { return 0; }
    get clientLeft() { return 0; }
    get scrollWidth() { return 200; }
    get scrollHeight() { return 30; }
    get hidden() { return this.getAttribute('hidden') !== null; }
    set hidden(v) { if (v) this.setAttribute('hidden', ''); else this.removeAttribute('hidden'); }
    get contentEditable() { return this.getAttribute('contenteditable') || 'inherit'; }
    set contentEditable(v) { this.setAttribute('contenteditable', String(v)); }
    get dataset() {
      const el = this;
      return new Proxy({}, {
        get: function (_, p) { if (typeof p !== 'string') return undefined; return el.getAttribute('data-' + camelToKebab(p)) || undefined; },
        set: function (_, p, v) { el.setAttribute('data-' + camelToKebab(p), String(v)); return true; },
        has: function (_, p) { return el.hasAttribute('data-' + camelToKebab(p)); }
      });
    }
  }
  const HTMLAnchorElement = class HTMLAnchorElement extends HTMLElement {};
  const HTMLInputElement = class HTMLInputElement extends HTMLElement {};
  const HTMLButtonElement = class HTMLButtonElement extends HTMLElement {};
  const HTMLDivElement = class HTMLDivElement extends HTMLElement {};
  const HTMLSpanElement = class HTMLSpanElement extends HTMLElement {};
  const HTMLHtmlElement = class HTMLHtmlElement extends HTMLElement {};
  const HTMLHeadElement = class HTMLHeadElement extends HTMLElement {};
  const HTMLBodyElement = class HTMLBodyElement extends HTMLElement {};
  const HTMLScriptElement = class HTMLScriptElement extends HTMLElement {};
  const HTMLLinkElement = class HTMLLinkElement extends HTMLElement {};
  const HTMLStyleElement = class HTMLStyleElement extends HTMLElement {};
  const HTMLSelectElement = class HTMLSelectElement extends HTMLElement {};
  const HTMLTextAreaElement = class HTMLTextAreaElement extends HTMLElement {};
  const HTMLOptionElement = class HTMLOptionElement extends HTMLElement {};
  const HTMLFormElement = class HTMLFormElement extends HTMLElement {};
  const HTMLIFrameElement = class HTMLIFrameElement extends HTMLElement {};
  const HTMLUnknownElement = class HTMLUnknownElement extends HTMLElement {};
  const SVGElement = class SVGElement extends Element {};
  const SVGSVGElement = class SVGSVGElement extends SVGElement {};
  const MathMLElement = class MathMLElement extends Element {};
  const tagProtoMap = {
    a: HTMLAnchorElement.prototype, input: HTMLInputElement.prototype, button: HTMLButtonElement.prototype,
    div: HTMLDivElement.prototype, span: HTMLSpanElement.prototype, html: HTMLHtmlElement.prototype,
    head: HTMLHeadElement.prototype, body: HTMLBodyElement.prototype, script: HTMLScriptElement.prototype,
    link: HTMLLinkElement.prototype, style: HTMLStyleElement.prototype, select: HTMLSelectElement.prototype,
    textarea: HTMLTextAreaElement.prototype, option: HTMLOptionElement.prototype, form: HTMLFormElement.prototype
  };
  const extraProtos = { iframe: HTMLIFrameElement.prototype, svg: SVGSVGElement.prototype };
  Object.assign(G, {
    Node: Node, Element: Element, HTMLElement: HTMLElement, CharacterData: CharacterData, Text: Text,
    Comment: Comment, DocumentFragment: DocumentFragment, HTMLAnchorElement: HTMLAnchorElement,
    HTMLInputElement: HTMLInputElement, HTMLButtonElement: HTMLButtonElement, HTMLDivElement: HTMLDivElement,
    HTMLSpanElement: HTMLSpanElement, HTMLHtmlElement: HTMLHtmlElement, HTMLHeadElement: HTMLHeadElement,
    HTMLBodyElement: HTMLBodyElement, HTMLScriptElement: HTMLScriptElement, HTMLLinkElement: HTMLLinkElement,
    HTMLStyleElement: HTMLStyleElement, HTMLSelectElement: HTMLSelectElement, HTMLTextAreaElement: HTMLTextAreaElement,
    HTMLOptionElement: HTMLOptionElement, HTMLFormElement: HTMLFormElement,
    HTMLIFrameElement: HTMLIFrameElement, HTMLUnknownElement: HTMLUnknownElement, SVGElement: SVGElement, SVGSVGElement: SVGSVGElement, MathMLElement: MathMLElement
  });
  function elementProtoForTag(t) {
    return tagProtoMap[t] || extraProtos[t] || HTMLElement.prototype;
  }

  // Simple CSS selector engine
  function cssIdent(s) { return String(s).replace(/([^a-zA-Z0-9_-])/g, function (c) { return '\\' + c; }); }
  function cssUnident(s) { return String(s).replace(/\\(.)/g, '$1'); }
  function splitTopLevel(str, sep) {
    const out = []; let buf = '', depth = 0, quote = '';
    for (let i = 0; i < str.length; i++) {
      const ch = str[i];
      if (quote) { buf += ch; if (ch === quote && str[i - 1] !== '\\') quote = ''; continue; }
      if (ch === '"' || ch === "'") { quote = ch; buf += ch; continue; }
      if (ch === '[' || ch === '(') depth++;
      else if (ch === ']' || ch === ')') depth--;
      if (ch === sep && depth === 0) { out.push(buf.trim()); buf = ''; }
      else buf += ch;
    }
    if (buf.trim() || out.length === 0) out.push(buf.trim());
    return out.filter(Boolean);
  }
  function tokenizeComplex(sel) {
    const tokens = [], combs = [];
    let i = 0, n = sel.length, pendingComb = null;
    while (i < n) {
      while (i < n && (sel[i] === ' ' || sel[i] === '\t' || sel[i] === '\n')) i++;
      let comb = null;
      if (sel[i] === '>') { i++; while (i < n && sel[i] === ' ') i++; comb = '>'; }
      else if (tokens.length > 0) comb = ' ';
      let start = i, depth = 0, quote = '';
      while (i < n) {
        const ch = sel[i];
        if (quote) { if (ch === quote && sel[i - 1] !== '\\') quote = ''; i++; continue; }
        if (ch === '"' || ch === "'") { quote = ch; i++; continue; }
        if (ch === '[' || ch === '(') depth++;
        else if (ch === ']' || ch === ')') depth--;
        if (depth === 0 && (ch === ' ' || ch === '\t' || ch === '\n' || ch === '>')) break;
        i++;
      }
      const tok = sel.slice(start, i);
      if (tok) {
        if (tokens.length > 0) combs.push(comb || ' ');
        tokens.push(tok);
      }
      if (i < n && sel[i] === '>') { pendingComb = '>'; }
    }
    return { tokens: tokens, combs: combs };
  }
  function matchesCompound(el, comp) {
    comp = String(comp).trim();
    if (!comp) return true;
    if (comp.indexOf(',') >= 0) return matchesSelector(el, comp);
    // strip or handle pseudo selectors
    comp = comp.replace(/::?[a-zA-Z-]+(\([^()]*\))?/g, function (m) {
      if (m.indexOf(':not(') === 0) {
        const inner = m.slice(5, -1);
        if (el && matchesSelector(el, inner)) return '__XT_NOT_MATCHED__';
        return '';
      }
      if (m === ':first-child' || m === ':last-child') {
        const par = el.parentNode; if (!par) return '';
        const cs = par.children || [];
        if (m === ':first-child' && cs[0] === el) return '';
        if (m === ':last-child' && cs[cs.length - 1] === el) return '';
        return '__XT_NEVER__';
      }
      if (m === ':root') { return el.ownerDocument && el.parentNode === el.ownerDocument ? '' : '__XT_NEVER__'; }
      return '';
    });
    if (comp.indexOf('__XT_') >= 0) return false;
    const tagM = comp.match(/^[a-zA-Z][a-zA-Z0-9_-]*|^\*/);
    let pos = 0;
    if (tagM) { if (tagM[0] !== '*' && el.tagName.toLowerCase() !== tagM[0].toLowerCase()) return false; pos = tagM[0].length; }
    const rest = comp.slice(pos);
    const re = /([.#])([a-zA-Z0-9_-]+(?:\\.[a-zA-Z0-9_-]+)*|\\.)|\[([^\]]+)\]/g;
    let m, matchedAny = false, lastEnd = 0;
    while ((m = re.exec(rest)) !== null) {
      matchedAny = true;
      const gap = rest.slice(lastEnd, m.index).trim();
      if (gap) return false;
      lastEnd = re.lastIndex;
      if (m[1] === '#') { if (el.id !== cssUnident(m[2])) return false; }
      else if (m[1] === '.') {
        const classes = (el.getAttribute('class') || '').split(/\s+/);
        if (classes.indexOf(cssUnident(m[2])) < 0) return false;
      } else if (m[3]) {
        const body = m[3];
        const am = body.match(/^([^\s=~|^$*\]]+)\s*(?:([~|^$*]?=)\s*(.*))?$/);
        if (!am) continue;
        const attr = am[1].trim().toLowerCase();
        const av = el.getAttribute(attr);
        if (!am[2]) { if (av === null) return false; }
        else {
          if (av === null) return false;
          let val = am[3].trim();
          if ((val.startsWith('"') && val.endsWith('"')) || (val.startsWith("'") && val.endsWith("'"))) val = val.slice(1, -1);
          if (am[2] === '=' && av !== val) return false;
          if (am[2] === '~=' && av.split(/\s+/).indexOf(val) < 0) return false;
          if (am[2] === '*=' && av.indexOf(val) < 0) return false;
          if (am[2] === '^=' && !av.startsWith(val)) return false;
          if (am[2] === '$=' && !av.endsWith(val)) return false;
        }
      }
    }
    if (rest.slice(lastEnd).trim() || (!matchedAny && !tagM && rest.trim())) return false;
    return true;
  }
  function matchesComplex(el, sel) {
    if (!el || el.nodeType !== 1) return false;
    const { tokens, combs } = tokenizeComplex(sel);
    if (!tokens.length) return false;
    let cur = el;
    if (!matchesCompound(cur, tokens[tokens.length - 1])) return false;
    for (let i = tokens.length - 2; i >= 0; i--) {
      const comb = combs[i] || ' ';
      if (comb === '>') {
        cur = cur.parentElement;
        if (!cur || !matchesCompound(cur, tokens[i])) return false;
      } else {
        let anc = cur.parentElement, found = null;
        while (anc) { if (matchesCompound(anc, tokens[i])) { found = anc; break; } anc = anc.parentElement; }
        if (!found) return false;
        cur = found;
      }
    }
    return true;
  }
  function matchesSelector(el, sel) {
    if (!el || el.nodeType !== 1) return false;
    const list = splitTopComma(sel);
    for (const one of list) if (matchesComplex(el, one)) return true;
    return false;
  }
  function splitTopCommas(s) { return splitTopLevel(s, ','); }
  function splitTopComma(s) { return splitTopCommas(s); }
  function queryAll(root, sel, all) {
    const out = [];
    const ids = JSON.parse(__dom_elements_by_tag('*', root._id));
    for (const id of ids) {
      if (id === root._id && root.nodeType !== 9) continue;
      const w = wrapId(id);
      if (w && matchesSelector(w, sel)) { out.push(w); if (!all) break; }
    }
    return out;
  }
  if (!G.CSS) G.CSS = {};
  if (!G.CSS.escape) G.CSS.escape = cssIdent;

  // Document & final globals
  class Document extends Node {
    constructor() { super(0); this._readyState = 'loading'; this._cookieStr = ''; this.currentScript = null; }
    get documentElement() { return wrapId(__dom_special('html')); }
    get head() { return wrapId(__dom_special('head')); }
    get body() { return wrapId(__dom_special('body')); }
    get title() {
      const ts = this.getElementsByTagName('title');
      return ts.length ? ts[0].textContent : '';
    }
    set title(v) {
      const ts = this.getElementsByTagName('title');
      if (ts.length) ts[0].textContent = String(v);
      else { const t = this.createElement('title'); t.textContent = String(v); this.head.appendChild(t); }
    }
    get defaultView() { return G; }
    get activeElement() { return activeElement || this.body; }
    get readyState() { return this._readyState; }
    set readyState(v) { this._readyState = String(v); }
    get cookie() { return this._cookieStr || ''; }
    set cookie(v) { this._cookieStr = this._cookieStr ? this._cookieStr + '; ' + String(v) : String(v); }
    get characterSet() { return 'UTF-8'; }
    get charset() { return 'UTF-8'; }
    get URL() { return G.location.href; }
    get documentURI() { return G.location.href; }
    get location() { return G.location; }
    get compatMode() { return 'CSS1Compat'; }
    get visibilityState() { return 'visible'; }
    get hidden() { return false; }
    get contentType() { return 'text/html'; }
    hasFocus() { return true; }
    createElement(tag) { return wrapId(__dom_create_element(String(tag))); }
    createElementNS(ns, tag) { return wrapId(__dom_create_element(String(tag).replace(/^.*:/, ''))); }
    createTextNode(t) { return wrapId(__dom_create_text(vToStr(t))); }
    createComment(t) { return wrapId(__dom_create_comment(vToStr(t))); }
    createDocumentFragment() { return wrapId(__dom_create_fragment()); }
    createEvent() { return new Event(''); }
    createRange() {
      const doc = this;
      return {
        startContainer: null, endContainer: null, collapsed: true,
        setStart: function (n) { this.startContainer = n; }, setEnd: function (n) { this.endContainer = n; },
        selectNode: function (n) { this.startContainer = n; }, selectNodeContents: function (n) { this.startContainer = n; },
        collapse: function () {}, detach: function () {}, insertNode: function () {},
        createContextualFragment: function (html) {
          const tmp = doc.createElement('div'); tmp.innerHTML = String(html || '');
          const frag = doc.createDocumentFragment();
          while (tmp.firstChild) frag.appendChild(tmp.firstChild);
          return frag;
        }
      };
    }
    adoptNode(n) { return n; }
    importNode(n, deep) { return n && n.cloneNode ? n.cloneNode(!!deep) : n; }
    getElementById(id) { const i = __dom_find_by_id(String(id)); return i >= 0 ? wrapId(i) : null; }
    getElementsByTagName(tag) {
      const ids = JSON.parse(__dom_elements_by_tag(String(tag).toLowerCase(), 0));
      return makeNodeList(ids.map(wrapId).filter(Boolean));
    }
    getElementsByClassName(cls) { return Element.prototype.getElementsByClassName.call(this, cls); }
    getElementsByName(name) {
      name = String(name);
      return makeNodeList(this.getElementsByTagName('*').filter(function (el) { return el.getAttribute('name') === name; }));
    }
    querySelector(s) { const r = queryAll(this, s, false); return r.length ? r[0] : null; }
    querySelectorAll(s) { return makeNodeList(queryAll(this, s, true)); }
    elementFromPoint() { return null; }
    elementsFromPoint() { return []; }
    getSelection() { return G.getSelection(); }
    open() { return this; } close() {} write() {} writeln() {}
  }
  // Prototype-level value descriptors (for React _valueTracker native setter lookup)
  for (const ct of [HTMLInputElement, HTMLTextAreaElement, HTMLSelectElement]) {
    Object.defineProperty(ct.prototype, 'value', {
      configurable: true, enumerable: true,
      get: function () { return __dom_get_value(this._id); },
      set: function (v) { __dom_set_value(this._id, v == null ? '' : String(v)); }
    });
  }
  // Standard on* IDL handlers on Node.prototype so 'oninput' in el is true
  const ON_PROPS = ['onclick','ondblclick','oninput','onchange','onbeforeinput','onsubmit','onreset','onfocus','onblur','onfocusin','onfocusout','onkeydown','onkeyup','onkeypress','onload','onerror','onmouseover','onmouseout','onmouseenter','onmouseleave','onmousemove','onmousedown','onmouseup','oncontextmenu','onscroll','onresize','ontouchstart','ontouchmove','ontouchend','onanimationstart','onanimationend','ontransitionend','onpointerdown','onpointerup','onpointermove','onpointerover','onpointerout','ondragstart','ondragend','ondrop','ondragover','oninvalid','onselect'];
  for (const prop of ON_PROPS) {
    Object.defineProperty(Node.prototype, prop, {
      configurable: true, enumerable: true,
      get: function () { return (this.__evHandlers && this.__evHandlers[prop]) || null; },
      set: function (v) { if (!this.__evHandlers) this.__evHandlers = Object.create(null); this.__evHandlers[prop] = (typeof v === 'function') ? v : null; }
    });
  }
  G.Document = Document;
  documentObj = new Document();
  nodeCache.set(0, documentObj);
  G.document = documentObj;
  Object.assign(G, {
    EventTarget: EventTarget, HTMLHtmlElement: HTMLHtmlElement
  });
  if (!G.customElements) G.customElements = { define: function () {}, get: function () { return undefined; }, whenDefined: function () { return Promise.resolve(); }, upgrade: function () {} };
  if (typeof G.structuredClone === 'undefined') {
    G.structuredClone = function (v) { return v === undefined ? undefined : JSON.parse(JSON.stringify(v)); };
  }
  if (!G.__REACT_DEVTOOLS_GLOBAL_HOOK__) {
    // leave undefined like browsers without extension
  }
  G.__xt_initial_root_info = {
    doc_children: Array.prototype.map.call(documentObj.childNodes, function(n){ return [n.nodeType, n.nodeName]; }),
    html_children: Array.prototype.map.call(documentObj.documentElement.childNodes, function(n){ return [n.nodeType, n.nodeName]; }),
    head_children: Array.prototype.map.call(documentObj.head.childNodes, function(n){ return [n.nodeType, n.nodeName]; }),
    body_children: Array.prototype.map.call(documentObj.body.childNodes, function(n){ return [n.nodeType, n.nodeName]; }),
    html_attrs: documentObj.documentElement.getAttribute('lang')
  };
  G.__xt_init_location = function (u) { try { syncLoc(String(u)); historyState._stack[0].url = loc.href; } catch (e) { recordError(e, 'init_location'); } };
  G.__xt_wrap_node_id = function (id) { return wrapId(Number(id)); };
  G.__xt_fire_script_load = function (id) {
    const w = wrapId(Number(id));
    if (w) w.dispatchEvent(new Event('load', { bubbles: false }));
  };
  G.__xt_take_dynamic_scripts = function () {
    const q = G.__xt_dynamic_scripts.splice(0, G.__xt_dynamic_scripts.length);
    return q.map(function (e) { return e.id + '\t' + (e.kind || 'external') + '\t' + e.src; }).join('\n');
  };
  G.window = G;


})();
