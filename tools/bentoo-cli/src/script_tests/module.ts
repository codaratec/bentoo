// esbuild already resolves the modules in these original rigs. Validate that
// each requested hook has exactly the already-admitted semantics; no hook may
// change resolution on the native bundler.
export function register(specifier: unknown, parentURL: unknown) {
  // The native bundle resolves every relative import before this no-op runs;
  // its browser module URL is a blob, not the original Node file URL.
  const parent = typeof parentURL === 'string' ? parentURL : '';
  if (specifier !== './lib/ts-resolve-hooks.mjs'
    || !(parent.startsWith('blob:')
      || parent.endsWith('/scripts/test-slides-tokens.ts')
      || parent.endsWith('/scripts/test-type-live.ts')))
    throw new Error('unsupported node:module registration');
  return Object.freeze({ deregister() {} });
}
export function registerHooks(hooks: { load: Function }) {
  if (Object.keys(hooks).join() !== 'load' || typeof hooks.load !== 'function')
    throw new Error('unsupported node:module hook');
  const css = hooks.load('file:///test.css', {}, () => { throw new Error('CSS delegated'); });
  if (css.format !== 'module' || css.source !== 'export {}' || css.shortCircuit !== true)
    throw new Error('unsupported CSS hook result');
  const sentinel = {};
  if (hooks.load('file:///test.ts', {}, () => sentinel) !== sentinel)
    throw new Error('non-CSS module hook changes resolution');
  return Object.freeze({ deregister() {} });
}
