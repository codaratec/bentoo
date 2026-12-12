// esbuild injects these two original free Node globals. No original function
// body is edited; imports resolve to the finite original stdlib boundaries.
export const process=globalThis.__signinOracle.process;
export const Buffer=globalThis.__signinOracle.Buffer;
