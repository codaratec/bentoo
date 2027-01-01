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
// Exact-pin reviewed capability: an in-process `TZ` → Date local-time bridge.
// Chrome's own timezone stays on the initial worker zone; local wall time is
// derived from Intl.DateTimeFormat with an explicit timeZone, with no Node,
// ICU or tzdata package loaded. UTC methods, Date.UTC/parse/now and explicit
// Intl timeZone formatting stay untouched.
let __bentooSetTimezone = () => {};
if (__bentooMutableTimezone) {
  const NativeDate = Date;
  const NativeUTC = NativeDate.UTC;
  const NativeDTF = Intl.DateTimeFormat;
  const formatters = new Map();
  let currentZone = __bentooTimezone;
  const formatter = (zone) => {
    let f = formatters.get(zone);
    if (!f) {
      if (formatters.size >= 32) formatters.clear();
      f = new NativeDTF('en-US', {
        timeZone: zone, year: 'numeric', month: '2-digit', day: '2-digit',
        hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23'
      });
      formatters.set(zone, f);
    }
    return f;
  };
  const wallAsUTC = (ms, zone) => {
    const p = formatter(zone).formatToParts(new NativeDate(ms));
    let y = 0, mo = 1, d = 1, h = 0, mi = 0, s = 0, bc = false;
    for (const part of p) {
      const v = Number(part.value);
      switch (part.type) {
        case 'year': y = v; break;
        case 'month': mo = v; break;
        case 'day': d = v; break;
        case 'hour': h = v % 24; break;
        case 'minute': mi = v; break;
        case 'second': s = v; break;
        case 'era': bc = part.value === 'BC'; break;
      }
    }
    return NativeUTC(bc ? 1 - y : y, mo - 1, d, h, mi, s);
  };
  const offsetMinutes = (ms, zone) =>
    Math.round((wallAsUTC(ms, zone) - Math.floor(ms / 1000) * 1000) / 60000);
  const wallToEpoch = (y, mo, d, h, mi, s, ms, zone) => {
    const target = NativeUTC(y, mo, d, h, mi, s, ms);
    if (!Number.isFinite(target)) return NaN;
    let epoch = target - offsetMinutes(target, zone) * 60000;
    for (let i = 0; i < 4; i++) {
      const next = target - offsetMinutes(epoch, zone) * 60000;
      if (next === epoch) break;
      epoch = next;
    }
    // A DST spring-forward can skip the requested wall time; pick the nearest
    // neighbouring offset whose wall time matches, as V8 does.
    if (wallAsUTC(epoch, zone) !== target) {
      const neighbours = [epoch - 3600000, epoch + 3600000]
        .filter(t => wallAsUTC(t, zone) === target)
        .sort((a, b) => Math.abs(a - epoch) - Math.abs(b - epoch));
      if (neighbours.length) epoch = neighbours[0];
    }
    return epoch;
  };
  class TimezoneDate extends NativeDate {
    constructor(...args) {
      if (args.length === 0) super(NativeDate.now());
      else if (args.length === 1) super(args[0] instanceof NativeDate ? args[0].getTime() : args[0]);
      else {
        const [y, mo, d = 1, h = 0, mi = 0, s = 0, ms = 0] = args;
        super(wallToEpoch(y >= 0 && y < 100 ? 1900 + y : y, mo, d, h, mi, s, ms, currentZone));
      }
    }
    __wallUTC() {
      const t = this.getTime();
      return Number.isFinite(t) ? wallAsUTC(t, currentZone) : NaN;
    }
    getFullYear() { return new NativeDate(this.__wallUTC()).getUTCFullYear(); }
    getMonth() { return new NativeDate(this.__wallUTC()).getUTCMonth(); }
    getDate() { return new NativeDate(this.__wallUTC()).getUTCDate(); }
    getDay() { return new NativeDate(this.__wallUTC()).getUTCDay(); }
    getHours() { return new NativeDate(this.__wallUTC()).getUTCHours(); }
    getMinutes() { return new NativeDate(this.__wallUTC()).getUTCMinutes(); }
    getSeconds() { return new NativeDate(this.__wallUTC()).getUTCSeconds(); }
    getMilliseconds() { return this.getUTCMilliseconds(); }
    getTimezoneOffset() {
      const t = this.getTime();
      return Number.isFinite(t) ? Math.round((t - this.__wallUTC()) / 60000) : NaN;
    }
  }
  Object.defineProperty(TimezoneDate, 'name', { value: 'Date' });
  Object.defineProperty(self, 'Date', { value: TimezoneDate, writable: true, configurable: true });
  __bentooSetTimezone = (zone) => {
    try { formatter(String(zone)); currentZone = String(zone); }
    catch { currentZone = __bentooTimezone; }
  };
}
const __bentooEnvTarget = { ...__bentooSourceEnvironment, TZ: __bentooTimezone };
const __bentooProcessShape = {
  argv: Object.freeze([]),
  env: __bentooMutableTimezone
    ? new Proxy(__bentooEnvTarget, {
        set(target, key, value) {
          const ok = Reflect.set(target, key, String(value));
          if (key === 'TZ') __bentooSetTimezone(String(value));
          return ok;
        },
        deleteProperty(target, key) {
          const ok = Reflect.deleteProperty(target, key);
          if (key === 'TZ' && ok) __bentooSetTimezone(__bentooTimezone);
          return ok;
        }
      })
    : Object.freeze(__bentooEnvTarget),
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
  const replaceable = (__bentooEventLoopEnabled || __bentooFetchReplaceable) && (name === 'fetch' || name === 'WebSocket');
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
// Reviewed in-memory IndexedDB shape backing the finite fake-indexeddb
// bridges admitted for sync-session, autosave and store-backstop. No
// network, no disk, and unreachable from any other rig: only those rigs'
// reviewed capability bridges can obtain it.
globalThis.__bentooIndexedDBShim = (() => {
  const databases = new Map();
  const domError = (name, message) => { const e = new Error(message); e.name = name; return e; };
  const keyOrder = (a, b) => {
    if (a === b) return 0;
    if (typeof a !== typeof b) return typeof a === 'number' ? -1 : 1;
    return a < b ? -1 : 1;
  };
  const sortedKeys = (rows) => Array.from(rows.keys()).sort(keyOrder);
  const matches = (key, range) =>
    range === undefined || range === null ||
    (range !== null && typeof range === 'object' && Object.prototype.hasOwnProperty.call(range, '__bentooOnly')
      ? key === range.__bentooOnly
      : true);
  const makeTransaction = (db, mode, names) => {
    const tx = {
      mode, error: null,
      oncomplete: null, onabort: null, onerror: null,
      __pending: 0, __aborted: false, __completed: false, __completeCallbacks: [],
    };
    const commit = () => {
      if (tx.__aborted || tx.__completed || tx.__pending > 0) return;
      tx.__completed = true;
      if (typeof tx.oncomplete === 'function') tx.oncomplete({ target: tx });
      while (tx.__completeCallbacks.length) tx.__completeCallbacks.shift()();
    };
    const settle = () => { Promise.resolve().then(commit); };
    tx.abort = () => {
      if (tx.__aborted || tx.__completed) return;
      tx.__aborted = true;
      tx.error = domError('AbortError', 'the transaction was aborted');
      tx.__completeCallbacks.length = 0;
      Promise.resolve().then(() => {
        if (typeof tx.onabort === 'function') tx.onabort({ target: tx });
        if (typeof tx.onerror === 'function') tx.onerror({ target: tx });
      });
    };
    tx.objectStore = (storeName) => {
      if (tx.__completed) throw domError('InvalidStateError', 'the transaction has already completed');
      if (tx.__aborted) throw domError('InvalidStateError', 'the transaction has already aborted');
      if (names !== null && !names.includes(storeName))
        throw domError('NotFoundError', 'no object store named ' + String(storeName));
      const store = db.stores.get(storeName);
      if (!store) throw domError('NotFoundError', 'no object store named ' + String(storeName));
      const request = (run) => {
        const req = { result: undefined, error: null, source: null, transaction: tx, onsuccess: null, onerror: null, readyState: 'pending' };
        tx.__pending += 1;
        Promise.resolve().then(() => {
          if (tx.__aborted) return;
          try {
            req.result = run();
            req.readyState = 'done';
            if (typeof req.onsuccess === 'function') req.onsuccess({ target: req });
          } catch (error) {
            req.error = error;
            req.readyState = 'done';
            if (typeof req.onerror === 'function') req.onerror({ target: req, preventDefault(){} });
          }
          tx.__pending -= 1;
          settle();
        });
        return req;
      };
      const keyFor = (value, key) => {
        if (store.keyPath !== null && store.keyPath !== undefined) {
          if (key !== undefined) throw domError('DataError', 'a key was supplied to a store with a key path');
          let k = value ? value[store.keyPath] : undefined;
          if (k === undefined && store.autoIncrement) {
            k = store.nextId++;
            try { value[store.keyPath] = k; } catch (_) { /* non-extensible value keeps its generated key */ }
          }
          if (k === undefined) throw domError('DataError', 'the record has no key under ' + String(store.keyPath));
          return k;
        }
        if (key === undefined) throw domError('DataError', 'the store has no key path and no key was supplied');
        return key;
      };
      const cursorRequest = (store, index, range) => {
        const entries = [];
        for (const key of sortedKeys(store.rows)) {
          const value = store.rows.get(key);
          if (index) {
            const k = value ? value[index.keyPath] : undefined;
            if (k === undefined || !matches(k, range)) continue;
            entries.push({ key: k, primaryKey: key, value });
          } else {
            if (!matches(key, range)) continue;
            entries.push({ key, primaryKey: key, value });
          }
        }
        let position = -1;
        const req = { result: null, error: null, source: null, transaction: tx, onsuccess: null, onerror: null, readyState: 'pending' };
        const cursor = {
          key: undefined, primaryKey: undefined, value: undefined,
          continue: () => {
            tx.__pending += 1;
            Promise.resolve().then(() => {
              if (tx.__aborted) return;
              position += 1;
              if (position < entries.length) {
                const e = entries[position];
                cursor.key = e.key; cursor.primaryKey = e.primaryKey; cursor.value = e.value;
                req.result = cursor;
              } else req.result = null;
              req.readyState = 'done';
              if (typeof req.onsuccess === 'function') req.onsuccess({ target: req });
              tx.__pending -= 1;
              settle();
            });
          },
          delete: () => request(() => { store.rows.delete(cursor.primaryKey); return undefined; }),
        };
        tx.__pending += 1;
        Promise.resolve().then(() => {
          if (tx.__aborted) return;
          position = 0;
          if (entries.length > 0) {
            const e = entries[0];
            cursor.key = e.key; cursor.primaryKey = e.primaryKey; cursor.value = e.value;
            req.result = cursor;
          } else req.result = null;
          req.readyState = 'done';
          if (typeof req.onsuccess === 'function') req.onsuccess({ target: req });
          tx.__pending -= 1;
          settle();
        });
        return req;
      };
      return {
        get: (key) => request(() => store.rows.get(key)),
        put: (value, key) => request(() => {
          const k = keyFor(value, key);
          store.rows.set(k, value);
          return k;
        }),
        add: (value, key) => request(() => {
          const k = keyFor(value, key);
          if (store.rows.has(k)) throw domError('ConstraintError', 'a record with this key already exists');
          store.rows.set(k, value);
          return k;
        }),
        delete: (key) => request(() => { store.rows.delete(key); return undefined; }),
        getAll: (range) => request(() => {
          const out = [];
          for (const key of sortedKeys(store.rows)) if (matches(key, range)) out.push(store.rows.get(key));
          return out;
        }),
        openCursor: (range) => cursorRequest(store, undefined, range),
        index: (indexName) => {
          const index = store.indexes.get(indexName);
          if (!index) throw domError('NotFoundError', 'no index named ' + String(indexName));
          return {
            openCursor: (range) => cursorRequest(store, index, range),
            count: (range) => request(() => {
              let n = 0;
              for (const key of sortedKeys(store.rows)) {
                const value = store.rows.get(key);
                const k = value ? value[index.keyPath] : undefined;
                if (k !== undefined && matches(k, range)) n += 1;
              }
              return n;
            }),
          };
        },
      };
    };
    return tx;
  };
    // Fresh-profile support for the reviewed blobcache rig: every database
    // record is dropped, as a brand-new IDBFactory instance would see none.
  return {
    __reset() { databases.clear(); },
    open(name, version) {
      const req = { result: null, error: null, transaction: null, onupgradeneeded: null, onsuccess: null, onerror: null, onblocked: null, readyState: 'pending' };
      Promise.resolve().then(() => {
        let db = databases.get(name);
        const oldVersion = db ? db.version : 0;
        if (db && version !== undefined && version < oldVersion) {
          req.error = domError('VersionError', 'the requested version is lower than the existing version');
          req.readyState = 'done';
          if (typeof req.onerror === 'function') req.onerror({ target: req, preventDefault(){} });
          return;
        }
        const needsUpgrade = !db || (version !== undefined && version > oldVersion);
        if (!needsUpgrade) {
          req.result = makeConnection(db);
          req.readyState = 'done';
          if (typeof req.onsuccess === 'function') req.onsuccess({ target: req });
          return;
        }
        const isNew = !db;
        if (isNew) db = { name, version: 0, stores: new Map(), closed: false };
        const rollbackStores = new Map(db.stores);
        const targetVersion = version === undefined ? Math.max(oldVersion, 1) : version;
        db.version = targetVersion;
        const tx = makeTransaction(db, 'versionchange', null);
        req.transaction = tx;
        req.result = makeConnection(db);
        req.readyState = 'done';
        if (typeof req.onupgradeneeded === 'function')
          req.onupgradeneeded({ target: req, oldVersion, newVersion: targetVersion, transaction: tx });
        if (tx.__aborted) {
          db.version = oldVersion;
          db.stores = rollbackStores;
          if (isNew) databases.delete(name);
          req.result = null;
          req.error = domError('AbortError', 'the upgrade transaction was aborted');
          if (typeof req.onerror === 'function') req.onerror({ target: req, preventDefault(){} });
          return;
        }
        if (isNew) databases.set(name, db);
        tx.__completeCallbacks.push(() => {
          if (typeof req.onsuccess === 'function') req.onsuccess({ target: req });
        });
        // With no in-flight upgrade requests the transaction commits right
        // here; otherwise each request's own settle path reaches the same
        // guarded commit through the transaction's microtask chain.
        if (tx.__pending === 0) commitUpgrade(tx);
      });
      return req;
    },
    deleteDatabase(name) {
      const req = { result: undefined, error: null, onsuccess: null, onerror: null, onblocked: null };
      Promise.resolve().then(() => {
        databases.delete(name);
        if (typeof req.onsuccess === 'function') req.onsuccess({ target: req });
      });
      return req;
    },
    databases() {
      return Promise.resolve(
        Array.from(databases.entries()).map(([n, d]) => ({ name: n, version: d.version }))
      );
    },
  };
  function commitUpgrade(tx) {
    if (tx.__aborted || tx.__completed || tx.__pending > 0) return;
    tx.__completed = true;
    if (typeof tx.oncomplete === 'function') tx.oncomplete({ target: tx });
    while (tx.__completeCallbacks.length) tx.__completeCallbacks.shift()();
  }
    function makeConnection(db) {
      const connection = {
        get version() { return db.version; },
        objectStoreNames: {
          contains: (s) => db.stores.has(s),
          item: (i) => Array.from(db.stores.keys())[i] ?? null,
          get length() { return db.stores.size; },
        },
        createObjectStore(storeName, options) {
          if (db.stores.has(storeName))
            throw domError('ConstraintError', 'an object store named ' + String(storeName) + ' already exists');
          const store = {
            name: storeName,
            keyPath: options && options.keyPath !== undefined ? options.keyPath : null,
            autoIncrement: !!(options && options.autoIncrement),
            rows: new Map(), indexes: new Map(), nextId: 1,
          };
          db.stores.set(storeName, store);
          return {
            name: storeName,
            createIndex(indexName, keyPath) {
              if (store.indexes.has(indexName))
                throw domError('ConstraintError', 'an index named ' + String(indexName) + ' already exists');
              store.indexes.set(indexName, { keyPath });
              return { name: indexName };
            },
          };
        },
        deleteObjectStore(storeName) {
          if (!db.stores.has(storeName))
            throw domError('NotFoundError', 'no object store named ' + String(storeName));
          db.stores.delete(storeName);
        },
        transaction(storeNames, mode) {
          if (connection.closed) throw domError('InvalidStateError', 'the database connection is closed');
          const list = Array.isArray(storeNames) ? storeNames : [storeNames];
          for (const n of list)
            if (!db.stores.has(n)) throw domError('NotFoundError', 'no object store named ' + String(n));
          return makeTransaction(db, mode === undefined ? 'readonly' : mode, list);
        },
        close() { connection.closed = true; },
      };
      return connection;
    }
})();

self.addEventListener('unhandledrejection', e => __bentooEmit({kind:'failure', error:String(e.reason)}));
self.addEventListener('error', e => __bentooEmit({kind:'failure', error:String(e.error?.stack || e.message)}));
self.addEventListener('securitypolicyviolation', e => __bentooEmit({kind:'failure', error:'CSP: ' + e.violatedDirective + ' ' + e.blockedURI}));
