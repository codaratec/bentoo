// The original Node 24 global shape, applied last so every harness bootstrap
// above has already run.
//
// A worker inherits browser-only bindings that Node has never had, and a rig
// measured under Node takes its `typeof … === 'undefined'` branch because of
// their absence. Leaving them here moves such a rig silently onto the other
// branch: `kernel/src/sync/blobs.ts` guards its cache behind
// `typeof indexedDB === 'undefined'`, so an inherited real IndexedDB turns a
// reviewed cache miss into a hit and the rig's own refusal assertions stop
// describing the original behaviour.
//
// An own writable undefined binding keeps `typeof` honest while still letting a
// rig install its own in-process fake, exactly as it does under Node. Names the
// worker does not have are left alone rather than invented.
for (const name of ['indexedDB', 'caches', 'location', 'self', 'localStorage', 'sessionStorage', 'Notification']) {
  if (!(name in globalThis)) continue;
  Object.defineProperty(globalThis, name, { value: undefined, writable: true, configurable: true });
}
