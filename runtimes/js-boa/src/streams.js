// Minimal Web Streams JS spec facade (Boa 0.22 has no built-in streams).
// All network I/O, buffering and pull scheduling come from native Rust via `pull()`.
(function (G) {
  if (!G.DOMException) {
    class DOMException extends Error {
      constructor(message, name) {
        super(message || '');
        this.name = name || 'Error';
        try { Object.setPrototypeOf(this, DOMException.prototype); } catch (_) {}
      }
    }
    G.DOMException = DOMException;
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
  class ReadableStream {
    constructor(underlyingSource, strategy) {
      underlyingSource = underlyingSource || {};
      this._queue = [];
      this._pending = [];
      this._state = 'readable';
      this._storedError = undefined;
      this._pulling = false;
      this._closedResolve = null;
      this._closedReject = null;
      this._source = underlyingSource;
      const self = this;
      function settleClosed(isError, err) {
        const res = self._closedResolve;
        const rej = self._closedReject;
        self._closedResolve = null;
        self._closedReject = null;
        if (isError) { if (rej) rej(err); }
        else if (res) res(undefined);
      }
      this._controller = {
        get desiredSize() { return self._state === 'readable' ? (strategy && strategy.highWaterMark !== undefined ? strategy.highWaterMark : 1) - self._queue.length : 0; },
        close: function () {
          if (self._state !== 'readable') return;
          self._state = 'closed';
          const pend = self._pending.splice(0);
          for (const r of pend) r.resolve({ value: undefined, done: true });
          settleClosed(false, undefined);
        },
        enqueue: function (chunk) {
          if (self._state !== 'readable') return;
          if (self._pending.length > 0) { const r = self._pending.shift(); r.resolve({ value: chunk, done: false }); }
          else self._queue.push(chunk);
        },
        error: function (e) {
          if (self._state !== 'readable') return;
          self._state = 'errored';
          self._storedError = e;
          const pend = self._pending.splice(0);
          for (const r of pend) r.reject(e);
          settleClosed(true, e);
        }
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
        Promise.resolve(r).then(function () { self._pulling = false; self._maybePull(); }, function (e) { self._pulling = false; self._controller.error(e); });
      }
    }
    getReader() {
      if (this._locked) throw new TypeError('ReadableStream is locked');
      this._locked = true;
      const stream = this;
      let closedResolve;
      let closedReject;
      const closed = new Promise(function (res, rej) { closedResolve = res; closedReject = rej; });
      // Prevent an unhandled-rejection record when a stream errors before the
      // caller attaches a `reader.closed` handler (callers can still catch it).
      closed.catch(function () {});
      stream._closedResolve = closedResolve;
      stream._closedReject = closedReject;
      const r = new ReadableStreamDefaultReader(stream);
      r.closed = closed;
      r.releaseLock = function () {
        if (stream._locked) stream._locked = false;
        stream._closedResolve = null;
        stream._closedReject = null;
        closedResolve(undefined);
        r._stream = null;
      };
      return r;
    }
    cancel(reason) {
      this._state = 'closed';
      this._queue = [];
      const pend = this._pending.splice(0);
      for (const r of pend) r.resolve({ value: undefined, done: true });
      if (this._closedResolve) {
        const res = this._closedResolve;
        this._closedResolve = null;
        this._closedReject = null;
        res(undefined);
      }
      if (this._source && this._source.cancel) { try { this._source.cancel(reason); } catch (_) {} }
      return Promise.resolve();
    }
    pipeThrough(transform) { return transform && transform.readable; }
    pipeTo(dest, options) {
      const self = this;
      options = options || {};
      if (self._locked) return Promise.reject(new TypeError('ReadableStream is locked'));
      if (!dest || typeof dest.getWriter !== 'function') {
        return Promise.reject(new TypeError('pipeTo requires a WritableStream'));
      }
      const reader = self.getReader();
      const writer = dest.getWriter();
      function pump() {
        return reader.read().then(function (res) {
          if (res.done) {
            reader.releaseLock();
            const done = options.preventClose ? Promise.resolve() : writer.close();
            if (writer.releaseLock) writer.releaseLock();
            return done;
          }
          return Promise.resolve(writer.write(res.value)).then(pump);
        });
      }
      return pump().catch(function (e) {
        try { reader.releaseLock(); } catch (_) {}
        if (!options.preventAbort && writer.abort) {
          return Promise.resolve(writer.abort(e)).then(function () { throw e; }, function () { throw e; });
        }
        throw e;
      });
    }
    tee() {
      const self = this;
      if (self._locked) throw new TypeError('ReadableStream is locked');
      self._locked = true;
      const reader = new ReadableStreamDefaultReader(self);
      const shared = [];
      const cursors = [0, 0];
      const controllers = [null, null];
      const closed = [false, false];
      let sourceDone = self._state !== 'readable';
      let sourceErr = self._state === 'errored' ? self._storedError : undefined;
      let inFlight = null;
      function finishBranch(i) {
        if (closed[i]) return;
        closed[i] = true;
        if (sourceErr !== undefined) controllers[i].error(sourceErr);
        else controllers[i].close();
      }
      function readOne() {
        if (inFlight) return inFlight;
        inFlight = reader.read().then(function (res) {
          inFlight = null;
          if (res.done) sourceDone = true;
          else shared.push(res.value);
        }, function (e) {
          inFlight = null;
          sourceDone = true;
          sourceErr = e;
        });
        return inFlight;
      }
      function deliver(i, c) {
        if (cursors[i] < shared.length) {
          c.enqueue(shared[cursors[i]++]);
          return Promise.resolve();
        }
        if (sourceDone) { finishBranch(i); return Promise.resolve(); }
        return readOne().then(function () { return deliver(i, c); });
      }
      function makeBranch(i) {
        return new ReadableStream({
          start: function (c) {
            controllers[i] = c;
            if (sourceDone) finishBranch(i);
          },
          pull: function (c) { return deliver(i, c); },
          cancel: function () {
            closed[i] = true;
            if (closed[0] && closed[1]) reader.cancel().catch(function () {});
          }
        });
      }
      return [makeBranch(0), makeBranch(1)];
    }
    static from(iterable) {
      const it = iterable[Symbol.iterator]();
      return new ReadableStream({ pull: function (controller) { const n = it.next(); if (n.done) controller.close(); else controller.enqueue(n.value); } });
    }
    get locked() { return !!this._locked; }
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
  G.ReadableStream = G.ReadableStream || ReadableStream;
  G.ReadableStreamDefaultReader = G.ReadableStreamDefaultReader || ReadableStreamDefaultReader;
  G.WritableStream = G.WritableStream || WritableStream;
  G.TransformStream = G.TransformStream || TransformStream;
})(globalThis);
