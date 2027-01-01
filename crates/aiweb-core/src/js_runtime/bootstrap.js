// xt-js-sitecustomize v1: minimal host bootstrap injected by aiweb-core (uv sitecustomize analog).
// Intentionally tiny: no DOM implementation, no network/TLS, no capability expansion.
(function (global) {
  "use strict";
  global.__XT_SITE_CUSTOMIZE__ = Object.freeze({
    name: "xt-js-sitecustomize",
    version: 1,
  });
  global.__xtInvokeCallbackSafe = function (fn, thisArg, args) {
    if (typeof fn !== "function") {
      return undefined;
    }
    try {
      return Reflect.apply(fn, thisArg, Array.isArray(args) ? args : []);
    } catch (err) {
      if (typeof global.__xtReportAsyncError === "function") {
        global.__xtReportAsyncError(err);
      }
      return undefined;
    }
  };
})(globalThis);
