// The test body and all assertions are bundled unchanged after this prelude.
// This is a browser worker protocol, not a Node process emulation.
const __bentooLogs = [];
let __bentooLogBytes = 0;
let __bentooLogOverflowSeen = false;
const __bentooEmit = self.postMessage.bind(self);
let __bentooNodeAssertions = 0;
let __bentooUnsupportedAssertSeen = false;
Object.defineProperty(self, '__bentooCountAssert', {value: () => { __bentooNodeAssertions++; }});
Object.defineProperty(self, '__bentooNodeAssertions', {get: () => __bentooNodeAssertions});
Object.defineProperty(self, '__bentooUnsupportedAssert', {value: (message) => {
  const error = 'unsupported assertion capability: ' + message;
  if (!__bentooUnsupportedAssertSeen) __bentooEmit({kind:'failure', error});
  __bentooUnsupportedAssertSeen = true;
  throw Object.assign(new Error(error), {bentooUnsupported:true});
}});
// A finite capability for reviewed, source-pinned terminal rigs. The token and
// capture live outside the bundled entry; an ordinary error cannot unwind it.
const __bentooTerminalProtocol = (() => {
const __bentooTerminalToken = Object.freeze({});
let __bentooTerminalCapture = null;
let __bentooTerminalState = 0;
let __bentooTerminalCounters = null;
let __bentooPublishingTerminal = false;
let __bentooExitFailureSeen = false;
// Installed only by the reviewed event-loop capability for this one rig.
let __bentooManualEmitter = null;
const __bentooExitFailure = (message) => {
  const error = 'terminal exit protocol: ' + message;
  if (!__bentooExitFailureSeen) __bentooEmit({kind:'failure', error});
  __bentooExitFailureSeen = true;
  throw new Error(error);
};
const __bentooSetTerminalCapture = (token, capture) => {
  // Static dependencies run before the entry prefix. Only the driver's fresh
  // literal authenticates that prefix; an imported subject cannot install its
  // own counters first. Compare a primitive before inspecting the getter.
  if (!__bentooTerminalEnabled || typeof token !== 'string' || token !== __bentooEntryRegistrationToken || __bentooTerminalCapture !== null || typeof capture !== 'function')
    __bentooExitFailure('capture is not an approved one-time registration');
  __bentooTerminalCapture = capture;
};
const __bentooTerminalFallthrough = () => {
  if (__bentooTerminalEnabled)
    __bentooExitFailure(__bentooTerminalState ? 'success exit was swallowed' : 'approved terminal exit was not observed');
};
const __bentooTerminalUnwind = (error) => {
  if (!__bentooTerminalEnabled || error !== __bentooTerminalToken || __bentooTerminalState !== 1) return false;
  __bentooTerminalState = 2;
  __bentooEmit({kind:'terminal-exit-observed', code:0, checks:__bentooTerminalCounters.checks});
  return true;
};
const __bentooPublish = (result) => {
  __bentooEmit({ kind: 'result', ...result, nodeAssertions: __bentooNodeAssertions, logs: __bentooLogs });
};
const __bentooDone = (result) => {
  if (__bentooTerminalEnabled && !__bentooPublishingTerminal)
    __bentooExitFailure('manual completion cannot replace the approved terminal exit');
  // Only the reviewed event-loop capability defers a manual completion.
  if (__bentooManualEmitter !== null) { __bentooManualEmitter(result); return; }
  __bentooPublish(result);
};
const __bentooInstallManualEmitter = (emit) => {
  if (!__bentooEventLoopEnabled || __bentooManualEmitter !== null || typeof emit !== 'function')
    __bentooExitFailure('manual completion emitter is not an approved one-time registration');
  __bentooManualEmitter = emit;
};
const exit = (code) => {
  if (!__bentooTerminalEnabled || code !== 0 || __bentooTerminalState !== 0 || __bentooTerminalCapture === null)
    __bentooExitFailure('unapproved, failing, missing-code, or repeated process.exit');
  let counters;
  try { counters = __bentooTerminalCapture(); }
  catch { __bentooExitFailure('original lexical counters are not initialized'); }
  if (!counters || !Number.isSafeInteger(counters.checks) || counters.checks < 1 || counters.failures !== 0)
    __bentooExitFailure('original counters do not describe successful nonvacuous checks');
  __bentooTerminalCounters = Object.freeze({checks:counters.checks, failures:0});
  __bentooTerminalState = 1;
  __bentooPublishingTerminal = true;
  // An approved exit is immediate in Node, whatever timers remain.
  __bentooPublish({...__bentooTerminalCounters, terminalSuccessExit:true});
  __bentooPublishingTerminal = false;
  throw __bentooTerminalToken;
};
return Object.freeze({setCapture:__bentooSetTerminalCapture, fallthrough:__bentooTerminalFallthrough, unwind:__bentooTerminalUnwind, done:__bentooDone, publish:__bentooPublish, installManualEmitter:__bentooInstallManualEmitter, exit});
})();
Object.defineProperties(self, {
  __bentooDone: {value:__bentooTerminalProtocol.done},
  __bentooSetTerminalCapture: {value:__bentooTerminalProtocol.setCapture},
  __bentooTerminalFallthrough: {value:__bentooTerminalProtocol.fallthrough}
});
const __bentooLog = (...args) => {
  const line = args.map(x => String(x)).join(' ');
  __bentooLogBytes += line.length;
  if (__bentooLogs.length >= 10000 || __bentooLogBytes > 1024 * 1024) {
    const error = 'test log budget exceeded';
    if (!__bentooLogOverflowSeen) __bentooEmit({kind:'failure', error});
    __bentooLogOverflowSeen = true;
    throw new Error(error);
  }
  __bentooLogs.push(line);
};
// Node's global `self` is writable; in a Worker it is a getter-only alias of
// the global object. An approved event-loop rig may replace it, while worker
// bootstrap continues to see the real global object by default.
if (__bentooEventLoopEnabled) Object.defineProperty(self, 'self', { value: self, writable: true, configurable: true });
Object.defineProperty(self, 'console', { value: Object.freeze({ log: __bentooLog, warn: __bentooLog, error: __bentooLog, info: __bentooLog, dir: __bentooLog }) });
const __bentooProcessShape = {
  argv: Object.freeze([]),
  env: Object.freeze({ ...__bentooSourceEnvironment, TZ: __bentooTimezone }),
  exit(code) {
    __bentooTerminalProtocol.exit(code);
  },
  // The reviewed Node event-loop profile admits the uncaught-exception
  // observer shape; unhandled errors themselves are still fatal protocol
  // failures emitted by this worker's own error listeners.
  on(event, handler) {
    if (!__bentooEventLoopEnabled || (event !== 'uncaughtException' && event !== 'unhandledRejection') || typeof handler !== 'function')
      throw new Error('unapproved process.on registration');
  },
  off(event, handler) {
    if (!__bentooEventLoopEnabled || (event !== 'uncaughtException' && event !== 'unhandledRejection') || typeof handler !== 'function')
      throw new Error('unapproved process.off registration');
  }
};
if (__bentooVersionsUnicode) __bentooProcessShape.versions = Object.freeze({ unicode: __bentooVersionsUnicode });
Object.defineProperty(self, 'process', { value: Object.freeze(__bentooProcessShape) });
// Native scheduling is captured before anything is replaced.
const __bentooNativeTimers = __bentooEventLoopEnabled ? Object.freeze({
  setTimeout: self.setTimeout.bind(self), clearTimeout: self.clearTimeout.bind(self),
  setInterval: self.setInterval.bind(self), clearInterval: self.clearInterval.bind(self)
}) : null;
// A pure regression rig must never reach a network or another worker. An
// approved event-loop rig instead sees the original Node 24 global shape: the
// web-only constructors are absent there, so feature detection must not find a
// callable stub that the original environment never had, while the real
// Node globals (timers, MessageChannel, BroadcastChannel) stay real.
const __bentooAbsent = __bentooEventLoopEnabled && ['XMLHttpRequest', 'EventSource', 'WebTransport', 'Worker', 'importScripts', 'requestAnimationFrame', 'requestIdleCallback', 'indexedDB', 'fetch', 'location'];
const __bentooKept = __bentooEventLoopEnabled && ['setTimeout', 'setInterval', 'MessageChannel', 'BroadcastChannel'];
for (const name of ['fetch', 'WebSocket', 'XMLHttpRequest', 'EventSource', 'WebTransport', 'Worker', 'importScripts', 'BroadcastChannel', 'MessageChannel', 'postMessage', 'setTimeout', 'setInterval', 'requestAnimationFrame', 'requestIdleCallback', 'indexedDB', 'location']) {
  if (__bentooAbsent && __bentooAbsent.includes(name)) {
    delete self[name];
    // A member inherited from the worker prototype cannot be deleted; an own
    // undefined binding gives it the original `typeof` result.
    if (name in self) Object.defineProperty(self, name, {value: undefined, writable: true, configurable: true});
    continue;
  }
  if (__bentooKept && __bentooKept.includes(name)) continue;
  const forbidden = function () {
    const error = 'network/worker capability forbidden in pure source rig: ' + name;
    __bentooEmit({kind:'failure', error});
    throw new Error(error);
  };
  // The original Node network globals are ordinary writable bindings that a
  // rig replaces with its own in-process fake. An event-loop rig may do the
  // same; the refused network itself is unchanged and CSP still blocks it.
  const replaceable = __bentooEventLoopEnabled && (name === 'fetch' || name === 'WebSocket');
  Object.defineProperty(self, name, replaceable
    ? { value: forbidden, writable: true, configurable: true }
    : { value: forbidden });
  // Only the captured bootstrap transport may emit protocol messages. Hide
  // the prototype's original function too, so an entry cannot forge an ack.
  if (name === 'postMessage') {
    for (let proto = Object.getPrototypeOf(self); proto; proto = Object.getPrototypeOf(proto)) {
      if (Object.prototype.hasOwnProperty.call(proto, name))
        Object.defineProperty(proto, name, {value:forbidden, writable:false, configurable:false});
    }
  }
}
// Reviewed event-loop capability. The original Node rigs schedule real work
// with timers, so native scheduling is restored for an approved rig only. A
// manual completion then waits for the original timer queue to become idle,
// as the Node event loop would; an approved terminal exit stays immediate.
// Network and other workers stay refused above.
if (__bentooEventLoopEnabled) (() => {
  const pendingTimeouts = new Set();
  const liveIntervals = new Set();
  const pendingImmediates = new Set();
  const immediateJobs = new Map();
  let immediateSeq = 0;
  let waiting = null;
  let scheduled = false;
  let watchdog = 0;
  let idleFailureSeen = false;
  const stopWatchdog = () => { if (watchdog) { __bentooNativeTimers.clearTimeout(watchdog); watchdog = 0; } };
  const idle = () => pendingTimeouts.size === 0 && liveIntervals.size === 0 && pendingImmediates.size === 0;
  const settle = () => {
    if (scheduled) return;
    scheduled = true;
    // A task boundary lets promise reactions queued by the original body run first.
    __bentooNativeTimers.setTimeout(() => {
      scheduled = false;
      if (waiting === null || !idle()) return;
      const result = waiting;
      waiting = null;
      stopWatchdog();
      __bentooTerminalProtocol.publish(result);
    }, 0);
  };
  const check = () => { if (waiting !== null) settle(); };
  // Either clear function accepts either timer kind, as in Node.
  const clearTracked = (id) => {
    if (pendingTimeouts.delete(id) | liveIntervals.delete(id)) check();
    __bentooNativeTimers.clearTimeout(id);
    __bentooNativeTimers.clearInterval(id);
  };
  const setTimeoutTracked = function (callback, delay, ...args) {
    if (typeof callback !== 'function') throw new TypeError('setTimeout: callback must be a function');
    const id = __bentooNativeTimers.setTimeout(() => {
      pendingTimeouts.delete(id);
      try { callback(...args); } finally { check(); }
    }, delay);
    pendingTimeouts.add(id);
    return id;
  };
  const clearTimeoutTracked = function (id) { clearTracked(id); };
  // Node's setImmediate is a check-phase task, not a clamped timer: a MessageChannel
  // macrotask preserves the ordering that gated identity/verdict rigs depend on.
  const immediatePort = new MessageChannel();
  immediatePort.port1.onmessage = (event) => {
    const id = event.data;
    if (!pendingImmediates.delete(id)) return;
    const job = immediateJobs.get(id);
    immediateJobs.delete(id);
    if (job) { try { job(); } finally { check(); } }
  };
  const setImmediateTracked = function (callback, ...args) {
    if (typeof callback !== 'function') throw new TypeError('setImmediate: callback must be a function');
    const id = ++immediateSeq;
    immediateJobs.set(id, () => callback(...args));
    pendingImmediates.add(id);
    immediatePort.port2.postMessage(id);
    return id;
  };
  const clearImmediateTracked = function (id) {
    if (pendingImmediates.delete(id)) { immediateJobs.delete(id); check(); }
  };
  const setIntervalTracked = function (callback, delay, ...args) {
    if (typeof callback !== 'function') throw new TypeError('setInterval: callback must be a function');
    const id = __bentooNativeTimers.setInterval(callback, delay, ...args);
    liveIntervals.add(id);
    return id;
  };
  const clearIntervalTracked = function (id) { clearTracked(id); };
  for (const [name, value] of [['setTimeout', setTimeoutTracked], ['clearTimeout', clearTimeoutTracked], ['setInterval', setIntervalTracked], ['clearInterval', clearIntervalTracked],
    ['setImmediate', setImmediateTracked], ['clearImmediate', clearImmediateTracked]])
    Object.defineProperty(self, name, { value, writable: false, configurable: false });
  // Chrome completes small WebCrypto operations inside the current microtask
  // checkpoint; Node's WebCrypto goes through the libuv threadpool and always
  // crosses an event-loop turn. Deliver each subtle result after one tracked
  // setImmediate so the reviewed event-loop rigs see Node's task ordering for
  // identity withdrawal and verdict sampling.
  for (const op of ['digest', 'verify', 'sign', 'importKey', 'exportKey']) {
    const original = crypto.subtle[op].bind(crypto.subtle);
    Object.defineProperty(crypto.subtle, op, {
      value: function (...args) {
        return new Promise((resolve, reject) => {
          Promise.resolve().then(() => original(...args)).then(
            (value) => setImmediateTracked(() => resolve(value)),
            (error) => setImmediateTracked(() => reject(error))
          );
        });
      },
      writable: true, configurable: true
    });
  }
  // Reviewed in-memory IndexedDB shape backing the finite fake-indexeddb helper
  // admitted for sync-session. No network, no disk, and unreachable from any
  // other rig: only that rig's reviewed capability bridge can obtain it.
  globalThis.__bentooIndexedDBShim = (() => {
    const databases = new Map();
    const request = (run) => {
      const req = { result: undefined, error: null, onsuccess: null, onerror: null };
      Promise.resolve().then(() => {
        try { req.result = run(); if (typeof req.onsuccess === 'function') req.onsuccess({ target: req }); }
        catch (error) { req.error = error; if (typeof req.onerror === 'function') req.onerror({ target: req }); }
      });
      return req;
    };
    return {
      open(name, version) {
        const req = { result: null, error: null, onupgradeneeded: null, onsuccess: null, onerror: null, onblocked: null };
        Promise.resolve().then(() => {
          let db = databases.get(name);
          const oldVersion = db ? db.version : 0;
          const nextVersion = version === undefined ? (oldVersion || 1) : version;
          if (!db) {
            db = { version: 0, stores: new Map(), onversionchange: null, close() {} };
            databases.set(name, db);
          }
          Object.defineProperty(db, 'objectStoreNames', {
            value: { contains: (s) => db.stores.has(s) }, configurable: true
          });
          db.createObjectStore = (s) => { db.stores.set(s, new Map()); return {}; };
          db.deleteObjectStore = (s) => { db.stores.delete(s); };
          db.transaction = (store, mode) => ({
            objectStore: (s) => {
              const map = db.stores.get(s);
              if (!map) throw new Error('unknown object store: ' + String(s));
              return {
                get: (key) => request(() => map.get(key)),
                put: (value, key) => request(() => { map.set(key, value); return key; })
              };
            }
          });
          if (nextVersion > oldVersion) {
            db.version = nextVersion;
            req.result = db;
            if (typeof req.onupgradeneeded === 'function')
              req.onupgradeneeded({ target: req, oldVersion, newVersion: nextVersion });
          } else req.result = db;
          if (typeof req.onsuccess === 'function') req.onsuccess({ target: req });
        });
        return req;
      }
    };
  })();
  __bentooTerminalProtocol.installManualEmitter((result) => {
    if (waiting !== null) {
      // A repeated manual completion is reported, never silently replaced.
      const first = waiting;
      waiting = null;
      stopWatchdog();
      __bentooTerminalProtocol.publish(first);
      __bentooTerminalProtocol.publish(result);
      return;
    }
    waiting = result;
    if (idle()) { settle(); return; }
    watchdog = __bentooNativeTimers.setTimeout(() => {
      watchdog = 0;
      if (waiting === null || idle()) return;
      if (!idleFailureSeen) __bentooEmit({kind:'failure', error:'event-loop capability: the original rig never became idle'});
      idleFailureSeen = true;
    }, __bentooEventLoopIdleMs);
  });
})();
self.addEventListener('unhandledrejection', e => __bentooEmit({kind:'failure', error:String(e.reason)}));
self.addEventListener('error', e => __bentooEmit({kind:'failure', error:String(e.error?.stack || e.message)}));
self.addEventListener('securitypolicyviolation', e => __bentooEmit({kind:'failure', error:'CSP: ' + e.violatedDirective + ' ' + e.blockedURI}));
