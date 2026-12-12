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
const __bentooDone = (result) => {
  if (__bentooTerminalEnabled && !__bentooPublishingTerminal)
    __bentooExitFailure('manual completion cannot replace the approved terminal exit');
  __bentooEmit({ kind: 'result', ...result, nodeAssertions: __bentooNodeAssertions, logs: __bentooLogs });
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
  __bentooDone({...__bentooTerminalCounters, terminalSuccessExit:true});
  __bentooPublishingTerminal = false;
  throw __bentooTerminalToken;
};
return Object.freeze({setCapture:__bentooSetTerminalCapture, fallthrough:__bentooTerminalFallthrough, unwind:__bentooTerminalUnwind, done:__bentooDone, exit});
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
Object.defineProperty(self, 'process', { value: Object.freeze({
  env: Object.freeze({ ...__bentooSourceEnvironment, TZ: __bentooTimezone }),
  exit(code) {
    __bentooTerminalProtocol.exit(code);
  }
}) });
// A pure regression rig must never reach a network or another worker.
for (const name of ['fetch', 'WebSocket', 'XMLHttpRequest', 'EventSource', 'WebTransport', 'Worker', 'importScripts', 'BroadcastChannel', 'MessageChannel', 'postMessage', 'setTimeout', 'setInterval', 'requestAnimationFrame', 'requestIdleCallback']) {
  const forbidden = function () {
    const error = 'network/worker capability forbidden in pure source rig: ' + name;
    __bentooEmit({kind:'failure', error});
    throw new Error(error);
  };
  Object.defineProperty(self, name, { value: forbidden });
  // Only the captured bootstrap transport may emit protocol messages. Hide
  // the prototype's original function too, so an entry cannot forge an ack.
  if (name === 'postMessage') {
    for (let proto = Object.getPrototypeOf(self); proto; proto = Object.getPrototypeOf(proto)) {
      if (Object.prototype.hasOwnProperty.call(proto, name))
        Object.defineProperty(proto, name, {value:forbidden, writable:false, configurable:false});
    }
  }
}
self.addEventListener('unhandledrejection', e => __bentooEmit({kind:'failure', error:String(e.reason)}));
self.addEventListener('error', e => __bentooEmit({kind:'failure', error:String(e.error?.stack || e.message)}));
self.addEventListener('securitypolicyviolation', e => __bentooEmit({kind:'failure', error:'CSP: ' + e.violatedDirective + ' ' + e.blockedURI}));
