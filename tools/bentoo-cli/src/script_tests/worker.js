// The test body and all assertions are bundled unchanged after this prelude.
// This is a browser worker protocol, not a Node process emulation.
const __bentooLogs = [];
let __bentooLogBytes = 0;
let __bentooLogOverflowSeen = false;
const __bentooEmit = self.postMessage.bind(self);
let __bentooNodeAssertions = 0;
let __bentooUnsupportedAssertSeen = false;
Object.defineProperty(self, '__bentooCountAssert', {value: () => { __bentooNodeAssertions++; }});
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
  // With what the rig printed before it: an exit the protocol refuses is the only end of a failing terminal rig, and its lines are its evidence.
  if (!__bentooExitFailureSeen) __bentooEmit({kind:'failure', error, logs: __bentooLogs});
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
Object.defineProperty(self, 'console', { value: Object.freeze({ log: __bentooLog, warn: __bentooLog, error: __bentooLog, info: __bentooLog }) });
// The one reviewed process.versions field: the Unicode revision the frozen
// display-refusal table (kernel/src/display-table.ts) was built from. A rig may
// compare it to run the table's differential against the platform's own
// Unicode property expression; a platform whose tables disagree fails that
// check, so a stale constant here cannot fake a pass.
const __bentooUnicodeVersion = '17.0';
// The reviewed process.argv shape for the default invocation: the driver
// passes no flags, so a rig's `.includes()` sees exactly what it saw under its
// measured Node run. Positional access sees undefined and fails loudly; a rig
// that requires a flag is refused by its own minimum.
const __bentooArgv = Object.freeze([]);
Object.defineProperty(self, 'process', { value: Object.freeze({
  env: Object.freeze({ ...__bentooSourceEnvironment, TZ: __bentooTimezone }),
  argv: __bentooArgv,
  versions: Object.freeze({ unicode: __bentooUnicodeVersion }),
  exit(code) {
    __bentooTerminalProtocol.exit(code);
  }
}) });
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
const __bentooAbsent = __bentooEventLoopEnabled && ['XMLHttpRequest', 'EventSource', 'WebTransport', 'Worker', 'importScripts', 'requestAnimationFrame', 'requestIdleCallback'];
const __bentooKept = __bentooEventLoopEnabled && ['setTimeout', 'setInterval', 'MessageChannel', 'BroadcastChannel'];
for (const name of ['fetch', 'WebSocket', 'XMLHttpRequest', 'EventSource', 'WebTransport', 'Worker', 'importScripts', 'BroadcastChannel', 'MessageChannel', 'postMessage', 'setTimeout', 'setInterval', 'requestAnimationFrame', 'requestIdleCallback']) {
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
  let waiting = null;
  let scheduled = false;
  let watchdog = 0;
  let idleFailureSeen = false;
  const stopWatchdog = () => { if (watchdog) { __bentooNativeTimers.clearTimeout(watchdog); watchdog = 0; } };
  const idle = () => pendingTimeouts.size === 0 && liveIntervals.size === 0;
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
  const setIntervalTracked = function (callback, delay, ...args) {
    if (typeof callback !== 'function') throw new TypeError('setInterval: callback must be a function');
    const id = __bentooNativeTimers.setInterval(callback, delay, ...args);
    liveIntervals.add(id);
    return id;
  };
  const clearIntervalTracked = function (id) { clearTracked(id); };
  for (const [name, value] of [['setTimeout', setTimeoutTracked], ['clearTimeout', clearTimeoutTracked], ['setInterval', setIntervalTracked], ['clearInterval', clearIntervalTracked]])
    Object.defineProperty(self, name, { value, writable: false, configurable: false });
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
