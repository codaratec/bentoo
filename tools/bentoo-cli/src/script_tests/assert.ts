// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Browser assertion capabilities for the admitted original regression rigs.
// Node 24's strict equality contract: https://nodejs.org/docs/latest-v24.x/api/assert.html
// This deliberately rejects unsupported comparisons instead of approximating them.
declare const __bentooUnsupportedAssert: (message: string) => never
declare const __bentooCountAssert: () => void

function unsupported(message: string): never {
  return __bentooUnsupportedAssert(message)
}
const same = Object.is
const proto = Object.getPrototypeOf
const descriptors = Object.getOwnPropertyDescriptors
const own = Object.prototype.hasOwnProperty
const tag = Object.prototype.toString
const typedPrototype = proto(Uint8Array.prototype)
const typedGet = (name: string) => Object.getOwnPropertyDescriptor(typedPrototype, name)!.get!
const typedBuffer = typedGet('buffer'), typedOffset = typedGet('byteOffset'), typedLength = typedGet('byteLength')
const dataGet = (name: string) => Object.getOwnPropertyDescriptor(DataView.prototype, name)!.get!
const dataBuffer = dataGet('buffer'), dataOffset = dataGet('byteOffset'), dataLength = dataGet('byteLength')
const bufferLength = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, 'byteLength')!.get!
const dateTime = Date.prototype.getTime
const regexpSource = Object.getOwnPropertyDescriptor(RegExp.prototype, 'source')!.get!
const regexpFlags = Object.getOwnPropertyDescriptor(RegExp.prototype, 'flags')!.get!
const mapEntries = Map.prototype.entries, mapSize = Object.getOwnPropertyDescriptor(Map.prototype, 'size')!.get!
const setValues = Set.prototype.values, setSize = Object.getOwnPropertyDescriptor(Set.prototype, 'size')!.get!
const typedPrototypes = new Set([
  Uint8Array, Uint8ClampedArray, Int8Array, Uint16Array, Int16Array,
  Uint32Array, Int32Array, Float32Array, Float64Array, BigInt64Array, BigUint64Array,
].map(C => C.prototype))
const MAX_NODES = 200000, MAX_DEPTH = 256
type State = { nodes: number; activeA: Set<object>; activeB: Set<object> }

function properties(a: object, b: object, state: State, depth: number, skipIndex = false): boolean {
  const da = descriptors(a), db = descriptors(b)
  const keys = (d: PropertyDescriptorMap) => Reflect.ownKeys(d).filter(k => d[k as keyof typeof d].enumerable &&
    !(skipIndex && typeof k === 'string' && /^(?:0|[1-9]\d*)$/.test(k) && Number(k) < 4294967295))
  const ka = keys(da), kb = keys(db)
  // Reading an accessor is observable and cannot be replaced with a data comparison.
  for (const [d, ks] of [[da, ka], [db, kb]] as const) {
    for (const key of ks) if (!own.call(d[key as keyof typeof d], 'value')) unsupported('enumerable accessors require the native Node comparator')
  }
  if (ka.length !== kb.length) return false
  for (const key of ka) {
    if (!own.call(db, key) || !db[key as keyof typeof db].enumerable) return false
    if (!compare(da[key as keyof typeof da].value, db[key as keyof typeof db].value, state, depth + 1)) return false
  }
  return true
}
function bytes(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false
  return true
}
function checkedComparison(actual: unknown, expected: unknown): boolean {
  try {
    return compare(actual, expected, {nodes:0,activeA:new Set(),activeB:new Set()}, 0)
  } catch {
    return unsupported('deep comparison did not complete within its admitted data capabilities')
  }
}
function compare(a: unknown, b: unknown, state: State, depth: number): boolean {
  if (++state.nodes > MAX_NODES || depth > MAX_DEPTH) unsupported('deep comparison budget exceeded')
  if (same(a, b)) return true
  if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return false
  const pa = proto(a), pb = proto(b)
  if (pa !== pb) return false
  // Class instances, boxed primitives and host brands are outside the
  // admitted source-rig capability set. A comparison is never guessed equal.
  if (Object.getOwnPropertyDescriptor(a, Symbol.toStringTag) || Object.getOwnPropertyDescriptor(b, Symbol.toStringTag))
    unsupported('custom Symbol.toStringTag is unsupported')
  const ta = tag.call(a), tb = tag.call(b)
  if (ta !== tb) return false
  if (state.activeA.has(a) || state.activeB.has(b)) unsupported('non-identical cyclic graphs are unsupported')
  state.activeA.add(a); state.activeB.add(b)
  try {
    if (Array.isArray(a)) {
      if (pa !== Array.prototype) unsupported('array subclasses are unsupported')
      for (const value of [a,b]) {
        for (const [key,descriptor] of Object.entries(descriptors(value))) {
          if (/^(?:0|[1-9]\d*)$/.test(key) && Number(key)<4294967295 &&
              (!descriptor.enumerable || !own.call(descriptor,'value')))
            unsupported('non-enumerable or accessor array indices are unsupported')
        }
      }
      return Array.isArray(b) && a.length === b.length && properties(a, b, state, depth)
    }
    if (pa === Object.prototype || pa === null) {
      if (ta !== '[object Object]') unsupported('unrecognized plain-object type tag')
      for (const value of [a,b]) {
        const constructor=Object.getOwnPropertyDescriptor(value,'constructor')
        if (constructor && (!constructor.enumerable || !own.call(constructor,'value'))) unsupported('non-data or non-enumerable constructor fields are unsupported')
      }
      return properties(a, b, state, depth)
    }
    if (typedPrototypes.has(pa)) {
      for (const value of [a,b]) for (const key of ['buffer','byteOffset','byteLength','length'])
        if (own.call(value,key)) unsupported('overridden typed-array metadata is unsupported')
      // Node strict mode compares typed arrays byte for byte, including NaN payloads.
      const va = new Uint8Array(typedBuffer.call(a), typedOffset.call(a), typedLength.call(a))
      const vb = new Uint8Array(typedBuffer.call(b), typedOffset.call(b), typedLength.call(b))
      return bytes(va, vb) && properties(a, b, state, depth, true)
    }
    if (pa === DataView.prototype) {
      const va = new Uint8Array(dataBuffer.call(a), dataOffset.call(a), dataLength.call(a))
      const vb = new Uint8Array(dataBuffer.call(b), dataOffset.call(b), dataLength.call(b))
      return bytes(va, vb) && properties(a, b, state, depth)
    }
    if (pa === ArrayBuffer.prototype)
      return bufferLength.call(a) === bufferLength.call(b) && bytes(new Uint8Array(a as ArrayBuffer), new Uint8Array(b as ArrayBuffer)) && properties(a, b, state, depth)
    if (pa === Date.prototype)
      return dateTime.call(a) === dateTime.call(b) && properties(a, b, state, depth)
    if (pa === RegExp.prototype) {
      for (const value of [a,b]) for (const key of ['source','flags','hasIndices','global','ignoreCase','multiline','dotAll','unicode','unicodeSets','sticky'])
        if (own.call(value,key)) unsupported('overridden regular-expression metadata is unsupported')
      const ad = Object.getOwnPropertyDescriptor(a, 'lastIndex')!, bd = Object.getOwnPropertyDescriptor(b, 'lastIndex')!
      return regexpSource.call(a) === regexpSource.call(b) && regexpFlags.call(a) === regexpFlags.call(b) && ad.value === bd.value && properties(a, b, state, depth)
    }
    if (pa === Map.prototype || pa === Set.prototype) {
      const map = pa === Map.prototype
      const size = map ? mapSize : setSize
      if (size.call(a) !== size.call(b)) return false
      const values = map ? mapEntries : setValues
      const left = Array.from(values.call(a)), right = Array.from(values.call(b)), used = new Set<number>()
      for (const entry of left) {
        let found = false
        for (let i = 0; i < right.length; i++) {
          if (used.has(i)) continue
          const equal = map
            ? compare(entry[0], right[i][0], state, depth + 1) && compare(entry[1], right[i][1], state, depth + 1)
            : compare(entry, right[i], state, depth + 1)
          if (equal) { used.add(i); found = true; break }
        }
        if (!found) return false
      }
      return properties(a, b, state, depth)
    }
    if (pa === WeakMap.prototype || pa === WeakSet.prototype) return false
    return unsupported('unsupported deep comparison brand ' + ta)
  } catch (error) {
    // A forged native prototype, detached buffer, proxy trap, etc. is not a
    // valid structural comparison. Preserve the failure even if a rig catches.
    if ((error as { bentooUnsupported?: boolean })?.bentooUnsupported) throw error
    return unsupported('deep comparison could not inspect the admitted brand')
  } finally {
    state.activeA.delete(a); state.activeB.delete(b)
  }
}
class AssertionError extends Error {
  readonly code = 'ERR_ASSERTION'
  readonly actual: unknown
  readonly expected: unknown
  readonly operator: string
  readonly generatedMessage: boolean
  constructor(options: { actual?: unknown; expected?: unknown; operator?: string; message?: string }) {
    super(show(options.message ?? 'Expected values to satisfy ' + (options.operator ?? 'assertion'), options))
    this.name = 'AssertionError'
    this.actual = options.actual; this.expected = options.expected
    this.operator = options.operator ?? 'fail'
    this.generatedMessage = options.message === undefined
  }
}
// What a compared value shows as, bounded: the shape of a deep comparison
// is what a failing rig needs, not the whole object.
function shown(value: unknown): string {
  const text = typeof value === 'string' ? JSON.stringify(value)
    : typeof value === 'function' ? '[Function]'
      : typeof value === 'bigint' ? String(value) + 'n'
        : value instanceof Error ? String(value)
          : value instanceof Uint8Array ? `Uint8Array(${value.length})`
            : JSON.stringify(value, (_key, seen) => typeof seen === 'bigint' ? String(seen) + 'n' : seen)
  return text === undefined ? String(value) : text.length > 220 ? text.slice(0, 217) + '…' : text
}
function show(message: string, options: { actual?: unknown; expected?: unknown; operator?: string }): string {
  if (options.actual === undefined && options.expected === undefined) return message
  const what = `actual: ${shown(options.actual)}${options.operator ? ' ' + options.operator : ''} expected: ${shown(options.expected)}`
  return message.includes('satisfy') ? `${message}\n${what}` : `${message} — ${what}`
}
function failure(actual: unknown, expected: unknown, operator: string, message?: unknown): never {
  if (message instanceof Error) throw message
  if (message !== undefined && typeof message !== 'string') unsupported('only string or Error assertion messages are supported')
  throw new AssertionError({ actual, expected, operator, message })
}
export function ok(actual: unknown, message?: unknown): asserts actual {
  __bentooCountAssert()
  if (!actual) failure(actual, true, '==', message)
}
export function strictEqual(actual: unknown, expected: unknown, message?: unknown) {
  __bentooCountAssert()
  if (!same(actual, expected)) failure(actual, expected, 'strictEqual', message)
}
export function notStrictEqual(actual: unknown, expected: unknown, message?: unknown) {
  __bentooCountAssert()
  if (same(actual, expected)) failure(actual, expected, 'notStrictEqual', message)
}
export function deepStrictEqual(actual: unknown, expected: unknown, message?: unknown) {
  __bentooCountAssert()
  if (!checkedComparison(actual, expected)) failure(actual, expected, 'deepStrictEqual', message)
}
export function notDeepStrictEqual(actual: unknown, expected: unknown, message?: unknown) {
  __bentooCountAssert()
  if (checkedComparison(actual, expected)) failure(actual, expected, 'notDeepStrictEqual', message)
}
export function equal(actual: unknown, expected: unknown, message?: unknown) {
  __bentooCountAssert()
  // Node legacy equal is loose equality, with its documented NaN exception.
  if (!(actual == expected || typeof actual === 'number' && typeof expected === 'number' && Number.isNaN(actual) && Number.isNaN(expected))) failure(actual, expected, '==', message)
}
export function notEqual(actual: unknown, expected: unknown, message?: unknown) {
  __bentooCountAssert()
  if (actual == expected || typeof actual === 'number' && typeof expected === 'number' && Number.isNaN(actual) && Number.isNaN(expected)) failure(actual, expected, '!=', message)
}
export function fail(message?: unknown): never { __bentooCountAssert(); return failure(undefined, undefined, 'fail', message) }

function api(strictMode: boolean) {
  const callable = function assert(actual: unknown, message?: unknown) { return ok(actual, message) }
  const methods = { ok, strictEqual, notStrictEqual, deepStrictEqual, notDeepStrictEqual, equal: strictMode ? strictEqual : equal, notEqual: strictMode ? notStrictEqual : notEqual, fail }
  Object.assign(callable, methods, strictMode ? { deepEqual: deepStrictEqual, notDeepEqual: notDeepStrictEqual } : {})
  return new Proxy(callable, { get(target, key, receiver) {
    if (key === 'strict') return strict
    if (key === Symbol.toStringTag) return undefined
    if (!Reflect.has(target, key)) return unsupported('unsupported assertion API ' + String(key))
    return Reflect.get(target, key, receiver)
  } })
}
export const strict = api(true)
export default api(false)
