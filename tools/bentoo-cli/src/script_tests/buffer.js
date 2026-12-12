// A bounded UTF-8 test adapter, not Node's general Buffer implementation.
// Only the admitted rigs' byteLength/from/toString/equals operations exist.
const __bentooBufferData = new WeakMap();
function __bentooUtf8(encoding) {
  if (encoding !== undefined && (typeof encoding !== 'string' || !['utf8','utf-8'].includes(encoding.toLowerCase())))
    __bentooUnsupportedAssert('Buffer supports only UTF-8 in admitted source rigs');
}
function __bentooBuffer(bytes) {
  const target = Object.create(null);
  Object.defineProperties(target, {
    toString: { value(encoding) { __bentooUtf8(encoding); return new TextDecoder('utf-8', {ignoreBOM:true}).decode(bytes); } },
    equals: { value(other) {
      const theirs = __bentooBufferData.get(other) || (other instanceof Uint8Array ? other : null);
      if (!theirs) __bentooUnsupportedAssert('Buffer.equals needs the admitted byte wrapper or Uint8Array');
      return bytes.length === theirs.length && bytes.every((v,i) => v === theirs[i]);
    } },
    // A brand prevents treating these wrappers as empty plain objects in deep comparisons.
    [Symbol.toStringTag]: { value: 'BentooUtf8TestBuffer' },
  });
  const wrapped = new Proxy(target, { get(object,key,receiver) {
    if (!Reflect.has(object,key)) __bentooUnsupportedAssert('unsupported Buffer instance API ' + String(key));
    return Reflect.get(object,key,receiver);
  } });
  __bentooBufferData.set(wrapped,bytes);
  return wrapped;
}
const __bentooBufferMethods = Object.freeze({
  byteLength(value,encoding) {
    __bentooUtf8(encoding);
    if (typeof value !== 'string') __bentooUnsupportedAssert('Buffer.byteLength needs a string in admitted source rigs');
    return new TextEncoder().encode(value).length;
  },
  from(value,encoding) {
    __bentooUtf8(encoding);
    if (typeof value === 'string') return __bentooBuffer(new TextEncoder().encode(value));
    if (value instanceof Uint8Array) return __bentooBuffer(new Uint8Array(value));
    __bentooUnsupportedAssert('Buffer.from supports only strings and Uint8Array in admitted source rigs');
  },
});
Object.defineProperty(self,'Buffer',{value:new Proxy(__bentooBufferMethods,{get(target,key,receiver){
  if (!Reflect.has(target,key)) __bentooUnsupportedAssert('unsupported Buffer static API ' + String(key));
  return Reflect.get(target,key,receiver);
}})});
