//! Embedded RexScript v0.0.6 JavaScript bridge & Cheerio IIFE bundle.
//!
//! Faithfully implements the recovered RexScript JS surface per
//! `docs/specs/02-rexscript-runtime.md` §3.1–§3.4 and `docs/reviews/phase3-arch-review.md` §B1–B5:
//! - Classic script globals (`module`, `exports`, `Widget`, `console`)
//! - `Widget.callSync` / `Widget.callAsync` (with JSON.parse fallback & truthy `.error` rejection)
//! - `Widget.i18n`, `Widget.storage.*`, `Widget.sharedCache.*`
//! - `Widget.http.{get,post,put,delete,request}` preserving `options.decodable || true` on the 4
//!   convenience wrappers, `zlibMode` forwarding on `get`/`post` only, and `timeout` dropping on
//!   convenience wrappers while preserving explicit options on `request(options)`
//! - `Widget.tmdb.get(api, options?)`
//! - `Widget.html.load(html)` calling synchronous `_loadCheerio()`
//! - Host-retained private helpers (`__rexSerializeResult`, `__rexIsFunction`, `__rexInvokeEntry`)
//!   that cannot be shadowed by untrusted script mutations.

/// Offline MIT-licensed Cheerio 1.2.0 classic IIFE built via `scripts/build-cheerio-bundle.mjs`.
pub const CHEERIO_BUNDLE_JS: &str = include_str!("../../resources/cheerio.bundle.js");

/// Core RexScript bridge script evaluated BEFORE user script source in classic non-strict mode.
///
/// Expects the Rust host to have already installed native globals:
/// - `callSwiftSync(methodName, paramsJson)`
/// - `callSwiftAsync(methodName, paramsJson, callback)`
/// - `_nativeLog(level, message)`
/// - `_loadCheerio()`
pub const REXSCRIPT_BRIDGE_JS: &str = r#"
var module = { exports: {} };
var exports = module.exports;
var Widget = {};

(function (global) {
  var _callSyncNative = global.callSwiftSync;
  var _callAsyncNative = global.callSwiftAsync;
  var _logNative = global._nativeLog;
  var _loadCheerioNative = global._loadCheerio;
  var _jsonStringify = JSON.stringify;
  var _jsonParse = JSON.parse;
  var _Promise = Promise;
  var _Error = Error;

  function _formatLogArg(value) {
    if (typeof value === "string") {
      return value;
    }
    if (value === null) {
      return "null";
    }
    if (typeof value === "undefined") {
      return "undefined";
    }
    if (typeof value === "number" || typeof value === "boolean") {
      return String(value);
    }
    if (value instanceof _Error) {
      var head = String(value);
      return value.stack ? head + "\n" + String(value.stack) : head;
    }
    try {
      var s = _jsonStringify(value, null, 2);
      return typeof s === "string" ? s : String(value);
    } catch (_) {
      return "[Object]";
    }
  }

  function _emitLog(level, args) {
    var parts = [];
    for (var i = 0; i < args.length; i++) {
      parts.push(_formatLogArg(args[i]));
    }
    try {
      _logNative(level, parts.join(" "));
    } catch (_) {}
  }

  global.console = {
    log: function () { _emitLog("info", arguments); },
    info: function () { _emitLog("info", arguments); },
    debug: function () { _emitLog("debug", arguments); },
    warn: function () { _emitLog("warn", arguments); },
    error: function () { _emitLog("error", arguments); }
  };

  function _decodeNativeJson(raw) {
    if (typeof raw !== "string") {
      return raw;
    }
    try {
      return _jsonParse(raw);
    } catch (_) {
      return raw;
    }
  }

  Widget.callSync = function (methodName, params) {
    var payload = _jsonStringify(params || {});
    var raw = _callSyncNative(String(methodName), payload);
    return _decodeNativeJson(raw);
  };

  Widget.callAsync = function (methodName, params) {
    var payload;
    try {
      payload = _jsonStringify(params || {});
    } catch (e) {
      return _Promise.reject(new _Error("Failed to serialize callAsync params: " + String(e)));
    }
    return new _Promise(function (resolve, reject) {
      try {
        _callAsyncNative(String(methodName), payload, function (rawResult, nativeHttpError) {
          if (nativeHttpError) {
            reject(nativeHttpError);
            return;
          }
          var decoded = _decodeNativeJson(rawResult);
          if (decoded && typeof decoded === "object" && decoded.error) {
            reject(new _Error(String(decoded.error)));
          } else {
            resolve(decoded);
          }
        });
      } catch (err) {
        reject(err instanceof _Error ? err : new _Error(String(err)));
      }
    });
  };

  Widget.i18n = function (value) {
    if (typeof value !== "string") {
      return value;
    }
    var translated = Widget.callSync("i18n", { value: value });
    return typeof translated === "string" ? translated : value;
  };

  Widget.storage = {
    get: function (key) {
      return Widget.callSync("storage.getItem", { key: String(key) });
    },
    set: function (key, value) {
      Widget.callSync("storage.setItem", { key: String(key), value: value });
      return undefined;
    },
    remove: function (key) {
      Widget.callSync("storage.removeItem", { key: String(key) });
      return undefined;
    },
    clear: function () {
      Widget.callSync("storage.clear", {});
      return undefined;
    },
    keys: function () {
      var res = Widget.callSync("storage.keys", {});
      return res || [];
    }
  };

  Widget.sharedCache = {
    get: function (namespace, key) {
      return Widget.callSync("sharedCache.getItem", {
        namespace: String(namespace),
        key: String(key)
      });
    },
    set: function (namespace, key, value) {
      Widget.callSync("sharedCache.setItem", {
        namespace: String(namespace),
        key: String(key),
        value: value
      });
      return undefined;
    },
    remove: function (namespace, key) {
      Widget.callSync("sharedCache.removeItem", {
        namespace: String(namespace),
        key: String(key)
      });
      return undefined;
    },
    keys: function (namespace) {
      var res = Widget.callSync("sharedCache.keys", {
        namespace: String(namespace)
      });
      return res || [];
    }
  };

  // HTTP wrappers faithfully match Rex 1.0.2 Build 19 (`embedded-js-bridges.txt`):
  // - Convenience methods preserve `options.decodable || true` (so `false` still becomes `true`)
  // - Convenience methods drop `timeout`
  // - Only `get` and `post` forward `zlibMode`
  // - `request(options)` forwards the options object directly (allowing `timeout` and `decodable: false`)
  Widget.http = {
    get: function (url, options) {
      var opts = options || {};
      return Widget.callAsync("request", {
        url: url,
        method: "GET",
        headers: opts.headers,
        allow_redirects: opts.allow_redirects,
        params: opts.params,
        zlibMode: opts.zlibMode,
        decodable: opts.decodable || true,
        base64Data: opts.base64Data || false
      });
    },
    post: function (url, data, options) {
      var opts = options || {};
      return Widget.callAsync("request", {
        url: url,
        method: "POST",
        data: data,
        headers: opts.headers,
        allow_redirects: opts.allow_redirects,
        params: opts.params,
        zlibMode: opts.zlibMode,
        decodable: opts.decodable || true,
        base64Data: opts.base64Data || false
      });
    },
    put: function (url, data, options) {
      var opts = options || {};
      return Widget.callAsync("request", {
        url: url,
        method: "PUT",
        data: data,
        headers: opts.headers,
        allow_redirects: opts.allow_redirects,
        params: opts.params,
        decodable: opts.decodable || true,
        base64Data: opts.base64Data || false
      });
    },
    delete: function (url, options) {
      var opts = options || {};
      return Widget.callAsync("request", {
        url: url,
        method: "DELETE",
        headers: opts.headers,
        allow_redirects: opts.allow_redirects,
        params: opts.params,
        decodable: opts.decodable || true,
        base64Data: opts.base64Data || false
      });
    },
    request: function (options) {
      return Widget.callAsync("request", options || {});
    }
  };

  Widget.tmdb = {
    get: function (api, options) {
      var opts = options || {};
      return Widget.callAsync("tmdb", {
        api: api,
        params: opts.params || {}
      });
    }
  };

  Widget.html = {
    load: function (html) {
      _loadCheerioNative();
      if (!global.cheerio || typeof global.cheerio.load !== "function") {
        throw new _Error("Cheerio failed to load");
      }
      return global.cheerio.load(html);
    }
  };
})(this);
"#;

/// Host-retained helper functions evaluated into hidden closures (not exposed on `globalThis`)
/// so untrusted plugin scripts cannot override serialization or function-check semantics (B1).
pub const HOST_HELPERS_JS: &str = r#"
(function (global) {
  var _stringify = JSON.stringify;
  var _Promise = Promise;
  var _Error = Error;
  // Only the host can associate metadata with an Error. Capture the WeakMap
  // methods before loading the plugin and keep the map off the global object.
  var _httpFailures = new WeakMap();
  var _setHttpFailure = _httpFailures.set.bind(_httpFailures);
  var _getHttpFailure = _httpFailures.get.bind(_httpFailures);

  function makeHttpError(message, metadata) {
    var error = new _Error(message);
    _setHttpFailure(error, metadata);
    return error;
  }

  function serializeValue(value) {
    if (value === null || typeof value === "undefined") {
      return _stringify({ kind: "null" });
    }
    if (typeof value === "string") {
      return _stringify({ kind: "string", value: value });
    }
    var encoded = _stringify(value);
    if (typeof encoded === "undefined") {
      return _stringify({ kind: "null" });
    }
    return _stringify({ kind: "json", value: encoded });
  }

  function isFunction(name) {
    return typeof global[name] === "function";
  }

  function getMetadataJson() {
    if (typeof global.WidgetMetadata === "undefined" || global.WidgetMetadata === null) {
      return "";
    }
    return _stringify(global.WidgetMetadata);
  }

  function formatError(err) {
    if (!err) return "Unknown JavaScript error";
    var head = "";
    if (typeof err === "object" && (err.name || err.message)) {
      head = (err.name ? String(err.name) : "Error") + (err.message ? ": " + String(err.message) : "");
    } else {
      head = String(err);
    }
    if (typeof err === "object" && err.stack) {
      var st = String(err.stack);
      if (st && st.indexOf(head) !== 0) {
        return head + "\n" + st;
      }
      return st || head;
    }
    return head;
  }

  function rejectEntryError(err, onReject, prefix) {
    var httpFailure = _getHttpFailure(err);
    if (typeof httpFailure === "string") {
      onReject("", httpFailure);
    } else {
      onReject((prefix || "") + formatError(err));
    }
  }

  function invokeEntry(functionName, argKind, argPayloadJson, onResolve, onReject) {
    var fn = global[functionName];
    if (typeof fn !== "function") {
      onReject("Global function '" + functionName + "' is not defined or not callable");
      return;
    }
    var arg;
    if (argKind === "link") {
      arg = argPayloadJson;
    } else if (argKind === "params") {
      arg = JSON.parse(argPayloadJson);
    } else {
      arg = undefined;
    }
    try {
      var ret = argKind === "none" ? fn() : fn(arg);
      if (ret && (typeof ret === "object" || typeof ret === "function") && typeof ret.then === "function") {
        _Promise.resolve(ret).then(
          function (resolved) {
            try {
              onResolve(serializeValue(resolved));
            } catch (serErr) {
              rejectEntryError(serErr, onReject, "Failed to serialize resolved result: ");
            }
          },
          function (err) {
            rejectEntryError(err, onReject);
          }
        );
      } else {
        onResolve(serializeValue(ret));
      }
    } catch (err) {
      rejectEntryError(err, onReject);
    }
  }

  return {
    serializeValue: serializeValue,
    isFunction: isFunction,
    getMetadataJson: getMetadataJson,
    invokeEntry: invokeEntry,
    makeHttpError: makeHttpError
  };
})(this)
"#;
