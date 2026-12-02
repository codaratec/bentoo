// esbuild already resolves the modules in these two original CSS-hook rigs.
// Validate that the requested hook has exactly their CSS-only semantics.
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
