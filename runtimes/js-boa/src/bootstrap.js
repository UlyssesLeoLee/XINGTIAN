// Tiny JS-only glue: Proxy-based DOM helper views (style/classList/attributes/dataset),
// fetch ReadableStream bridge to native `__xtFetchPull` and non-DOM browser global stubs.
// DOM nodes/prototypes, events, timers, URL, Headers, TextEncoder/Decoder, location/history
// and network streaming I/O are all implemented natively in Rust.
(function (G) {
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
      for (const kv of m) if (kv[1] !== '' && kv[1] !== null && kv[1] !== undefined) parts.push(kv[0] + ': ' + kv[1]);
      el.setAttribute('style', parts.join('; '));
    }
    const api = {
      get cssText() { return String(el.getAttribute('style') || ''); },
      set cssText(v) { el.setAttribute('style', String(v)); },
      setProperty: function (k, v) { const m = readMap(); m.set(String(k).toLowerCase(), String(v)); writeMap(m); },
      getPropertyValue: function (k) { return readMap().get(String(k).toLowerCase()) || ''; },
      removeProperty: function (k) { const m = readMap(); const old = m.get(String(k).toLowerCase()) || ''; m.delete(String(k).toLowerCase()); writeMap(m); return old; },
      getPropertyPriority: function () { return ''; },
      item: function (i) { return Array.from(readMap().keys())[i] || ''; }
    };
    return new Proxy(api, {
      get: function (t, p) {
        if (p in t) return t[p];
        if (typeof p !== 'string') return undefined;
        return t.getPropertyValue(camelToKebab(p));
      },
      set: function (t, p, v) {
        if (p === 'cssText') { t.cssText = v; return true; }
        if (typeof p === 'string') { const m = readMap(); m.set(camelToKebab(p), String(v)); writeMap(m); }
        return true;
      }
    });
  }
  G.__xtDomHelper = function (kind, el) {
    if (kind === 'style') return makeStyleObj(el);
    if (kind === 'classList') {
      const toks = function () { return String(el.getAttribute('class') || '').split(/\s+/).filter(Boolean); };
      return {
        get length() { return toks().length; },
        contains: function (c) { return toks().indexOf(String(c)) >= 0; },
        add: function () { const s = new Set(toks()); for (let i = 0; i < arguments.length; i++) s.add(String(arguments[i])); el.setAttribute('class', Array.from(s).join(' ')); },
        remove: function () { const rm = new Set(Array.from(arguments).map(String)); el.setAttribute('class', toks().filter(function (x) { return !rm.has(x); }).join(' ')); },
        toggle: function (c, force) { c = String(c); const has = this.contains(c); const want = force !== undefined ? !!force : !has; if (want && !has) this.add(c); if (!want && has) this.remove(c); return want; },
        replace: function (a, b) { if (!this.contains(a)) return false; this.remove(a); this.add(b); return true; },
        item: function (i) { return toks()[i] || null; },
        toString: function () { return String(el.getAttribute('class') || ''); }
      };
    }
    if (kind === 'attributes') {
      const toAttr = function (n) { const v = el.getAttribute(n) || ''; return { name: n, nodeName: n, localName: n, value: v, nodeValue: v, namespaceURI: null }; };
      const names = function () { return el.getAttributeNames ? el.getAttributeNames() : []; };
      return new Proxy({}, {
        get: function (t, p) {
          const ns = names();
          if (p === 'length') return ns.length;
          if (p === 'item') return function (i) { return ns[i] !== undefined ? toAttr(ns[i]) : null; };
          if (p === 'namedItem') return function (n) { return ns.indexOf(String(n).toLowerCase()) >= 0 ? toAttr(String(n).toLowerCase()) : null; };
          if (p === Symbol.iterator) return function* () { for (const n of names()) yield toAttr(n); };
          if (typeof p === 'string' && p !== '' && String(Number(p)) === p) { const i = Number(p); return i < ns.length ? toAttr(ns[i]) : undefined; }
          return undefined;
        },
        ownKeys: function () { return names().map(function (_, i) { return String(i); }); },
        getOwnPropertyDescriptor: function () { return { enumerable: true, configurable: true }; }
      });
    }
    if (kind === 'dataset') {
      return new Proxy({}, {
        get: function (_, p) { if (typeof p !== 'string') return undefined; const v = el.getAttribute('data-' + camelToKebab(p)); return v === null ? undefined : v; },
        set: function (_, p, v) { el.setAttribute('data-' + camelToKebab(p), String(v)); return true; },
        has: function (_, p) { return el.hasAttribute('data-' + camelToKebab(p)); },
        deleteProperty: function (_, p) { el.removeAttribute('data-' + camelToKebab(p)); return true; }
      });
    }
    return {};
  };

  G.__xtMakeFetchBody = function (streamId) {
    return new G.ReadableStream({
      pull: function (controller) {
        return G.__xtFetchPull(streamId).then(function (v) {
          if (v === null) controller.close();
          else controller.enqueue(v);
        });
      },
      cancel: function () { G.__xtFetchCancel(streamId); }
    });
  };

  G.__xtGlueInit = function (url) {
    G.__xt_page_url = String(url || '');
    if (!G.CSS) G.CSS = {};
    if (!G.CSS.escape) G.CSS.escape = function (s) { return String(s).replace(/[^a-zA-Z0-9_-]/g, function (ch) { return '\\' + ch; }); };
    class NullObserver {
      constructor(cb) { this._cb = cb; }
      observe() {} unobserve() {} disconnect() {} takeRecords() { return []; }
    }
    class PerformanceObserver extends NullObserver {
      static get supportedEntryTypes() { return []; }
    }
    if (!G.MutationObserver) G.MutationObserver = NullObserver;
    if (!G.ResizeObserver) G.ResizeObserver = NullObserver;
    if (!G.IntersectionObserver) G.IntersectionObserver = NullObserver;
    if (!G.PerformanceObserver) G.PerformanceObserver = PerformanceObserver;
    if (!G.getComputedStyle) {
      G.getComputedStyle = function () {
        return new Proxy({}, { get: function (t, p) { if (p === 'getPropertyValue') return function () { return ''; }; if (p === 'setProperty') return function () {}; return ''; } });
      };
    }
    if (!G.matchMedia) {
      G.matchMedia = function (q) { return { matches: false, media: String(q || ''), onchange: null, addEventListener: function () {}, removeEventListener: function () {}, addListener: function () {}, removeListener: function () {}, dispatchEvent: function () { return false; } }; };
    }
    if (!G.customElements) G.customElements = { define: function () {}, get: function () { return undefined; }, whenDefined: function () { return Promise.resolve(); }, upgrade: function () {} };
  };
})(globalThis);
