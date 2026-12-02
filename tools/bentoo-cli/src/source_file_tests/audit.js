// SPDX-License-Identifier: MIT
// Runs in the shared worker's private bootstrap scope, before the bundle import.
(() => {
  const expected = __TOKEN__;
  const emit = __bentooEmit;
  let seq = 0;
  const sink = (key, event) => {
    if (typeof key !== 'string' || key !== expected || event === null || typeof event !== 'object') {
      emit({kind:'failure', error:'invalid source-file audit capability', logs:__bentooLogs});
      throw new Error('invalid source-file audit capability');
    }
    if (event.op === 'denied') {
      emit({kind:'failure', error:'unapproved source-file operation (sticky)', logs:__bentooLogs});
    }
    emit({...event, kind:'source-file-audit', capability:expected, seq:++seq});
  };
  Object.defineProperty(globalThis, '__bentooSourceFileAudit', {value:sink, writable:false, configurable:false});
})();
