// Reviewed browser channel, worker side. The driver appends this to the
// protocol prelude for a rig admitted to the Playwright stand-in, before the
// bundle. Only the stand-in module holds the registration token the host page
// authenticates; a bundled rig can reach this global but cannot forge a call,
// and nothing here reaches a network: every request is answered by the driver.
(() => {
  const pending = new Map();
  const handlers = new Set();
  let next = 1;
  self.addEventListener('message', (event) => {
    const data = event.data;
    if (!data || data.bentooBrowser !== true) return;
    if (data.kind === 'reply') {
      const entry = pending.get(data.id);
      if (!entry) return;
      pending.delete(data.id);
      if (data.error) {
        const error = new Error(String(data.error.message));
        error.name = String(data.error.name || 'Error');
        if (typeof data.error.stack === 'string') error.stack = data.error.stack;
        for (const [key, value] of Object.entries(data.error.extra || {})) error[key] = value;
        entry.reject(error);
      } else entry.resolve(data.value);
      return;
    }
    if (data.kind === 'events') {
      for (const item of data.events) for (const handler of handlers) handler(item);
    }
  });
  Object.defineProperty(self, '__bentooBrowser', {value: Object.freeze({
    call: (capability, method, params) => new Promise((resolve, reject) => {
      if (typeof capability !== 'string' || typeof method !== 'string' || pending.size >= 1024) {
        reject(new Error('browser channel: call refused before it left the rig'));
        return;
      }
      const id = next++;
      pending.set(id, {resolve, reject});
      __bentooEmit({kind:'browser-request', capability, id, method, params});
    }),
    listen: (handler) => { handlers.add(handler); return () => handlers.delete(handler); }
  })});
})();
