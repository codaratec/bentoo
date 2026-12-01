// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
export const RUNTIME_APPS = Object.freeze(['slides', 'spaces', 'dash', 'type', 'draw', 'form', 'talk', 'mail'])

export function embeddedRuntime(source) {
  const constants = Object.fromEntries(['APP_ID', 'WASM_BASE64', 'WASM_SHA256', 'SOURCE_SHA256'].map((name) => [name, new RegExp(`export const ${name} = '([^']*)'`).exec(source)?.[1]]))
  if (Object.values(constants).some((value) => !value)) throw new Error('missing embedded runtime constants')
  return { binary: Buffer.from(constants.WASM_BASE64, 'base64'), constants }
}

export function runtimeCapabilities(binary) {
  const module = new WebAssembly.Module(binary)
  const names = new Set(WebAssembly.Module.exports(module).map((entry) => entry.name))
  if (WebAssembly.Module.imports(module).length || !['memory', 'bentoo_alloc', 'bentoo_dispatch', 'bentoo_result_len', 'bentoo_free'].every((name) => names.has(name))) {
    throw new Error('embedded runtime must be self-contained with the owned-buffer ABI')
  }
  const wasm = new WebAssembly.Instance(module, {}).exports
  const input = new TextEncoder().encode('{"op":"capabilities"}')
  const ptr = wasm.bentoo_alloc(input.length)
  if (!ptr) throw new Error('runtime allocation failed')
  let result = 0, length = 0
  try {
    new Uint8Array(wasm.memory.buffer, ptr, input.length).set(input)
    result = wasm.bentoo_dispatch(ptr, input.length)
    length = wasm.bentoo_result_len()
    if (!result || !length) throw new Error('missing runtime capabilities')
    const reply = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(new Uint8Array(wasm.memory.buffer, result, length)))
    if (reply.ok !== true) throw new Error('runtime refused capabilities')
    return reply
  } finally {
    wasm.bentoo_free(ptr, input.length)
    if (length) wasm.bentoo_free(result, length)
  }
}
