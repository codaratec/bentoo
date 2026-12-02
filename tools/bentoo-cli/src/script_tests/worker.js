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
const __bentooDone = (result) => __bentooEmit({ kind: 'result', ...result, nodeAssertions: __bentooNodeAssertions, logs: __bentooLogs });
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
  env: Object.freeze({ TZ: __bentooTimezone }),
  exit(code) { throw new Error('original regression rig called process.exit(' + code + ')'); }
}) });
// A pure regression rig must never reach a network or another worker.
for (const name of ['fetch', 'WebSocket', 'XMLHttpRequest', 'EventSource', 'WebTransport', 'Worker', 'importScripts', 'BroadcastChannel', 'MessageChannel', 'setTimeout', 'setInterval', 'requestAnimationFrame', 'requestIdleCallback']) {
  Object.defineProperty(self, name, { value: function () {
    const error = 'network/worker capability forbidden in pure source rig: ' + name;
    __bentooEmit({kind:'failure', error});
    throw new Error(error);
  } });
}
self.addEventListener('unhandledrejection', e => __bentooEmit({kind:'failure', error:String(e.reason)}));
self.addEventListener('error', e => __bentooEmit({kind:'failure', error:String(e.error?.stack || e.message)}));
self.addEventListener('securitypolicyviolation', e => __bentooEmit({kind:'failure', error:'CSP: ' + e.violatedDirective + ' ' + e.blockedURI}));
