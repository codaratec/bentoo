// A bounded read-only byte capability, not Node's general Buffer implementation.
// UTF-8 and ASCII base64url are explicit; byteLength remains UTF-8 only.
const __bentooBufferData = new WeakMap();
const __bentooBufferLimit = 8 * 1024 * 1024;
function __bentooUtf8(encoding) {
  if (encoding !== undefined && (typeof encoding !== 'string' || !['utf8','utf-8'].includes(encoding.toLowerCase())))
    __bentooUnsupportedAssert('Buffer supports only UTF-8 in admitted source rigs');
}
function __bentooEncoding(encoding) {
  if (encoding === undefined) return 'utf8';
  if (typeof encoding === 'string') {
    const name = encoding.toLowerCase();
    if (name === 'utf8' || name === 'utf-8') return 'utf8';
    if (name === 'base64url') return name;
  }
  __bentooUnsupportedAssert('unsupported byte encoding in admitted source rigs');
}
function __bentooBoundedBytes(bytes) {
  if (bytes.length > __bentooBufferLimit) __bentooUnsupportedAssert('byte capability exceeds 8 MiB');
  return bytes;
}
function __bentooDecode64Url(value) {
  if (value.length > __bentooBufferLimit) __bentooUnsupportedAssert('base64url input exceeds 8 MiB');
  // Admit documented alphabet/whitespace and padding only. Other inputs fail
  // independently rather than approximating Node's arbitrary-string decoder.
  if (!/^[A-Za-z0-9+/_=\-\x09-\x0d\x20]*$/.test(value))
    __bentooUnsupportedAssert('base64url byte capability requires an ASCII alphabet/whitespace input');
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const output = [];
  let bits = 0, word = 0;
  for (const ch of value) {
    if (ch === '=') break;
    const digit = alphabet.indexOf(ch === '-' ? '+' : ch === '_' ? '/' : ch);
    if (digit < 0) continue;
    word = ((word << 6) | digit) & 0xffffff;
    bits += 6;
    if (bits >= 8) { bits -= 8; output.push((word >>> bits) & 255); }
  }
  return new Uint8Array(output);
}
function __bentooEncode64Url(bytes) {
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
  const output = [];
  for (let at = 0; at < bytes.length; at += 3) {
    const word = (bytes[at] << 16) | ((bytes[at + 1] || 0) << 8) | (bytes[at + 2] || 0);
    output.push(alphabet[(word >>> 18) & 63], alphabet[(word >>> 12) & 63]);
    if (at + 1 < bytes.length) output.push(alphabet[(word >>> 6) & 63]);
    if (at + 2 < bytes.length) output.push(alphabet[word & 63]);
  }
  return output.join('');
}
function __bentooBuffer(bytes) {
  __bentooBoundedBytes(bytes);
  const target = Object.create(null);
  Object.defineProperties(target, {
    toString: { value(encoding) { return __bentooEncoding(encoding) === 'base64url' ? __bentooEncode64Url(bytes) : new TextDecoder('utf-8', {ignoreBOM:true}).decode(bytes); } },
    equals: { value(other) {
      const theirs = __bentooBufferData.get(other) || (other instanceof Uint8Array ? other : null);
      if (!theirs) __bentooUnsupportedAssert('Buffer.equals needs the admitted byte wrapper or Uint8Array');
      return bytes.length === theirs.length && bytes.every((v,i) => v === theirs[i]);
    } },
    // A brand prevents treating these wrappers as empty plain objects in deep comparisons.
    length: { value: bytes.length },
    [Symbol.iterator]: { value() { return bytes.values(); } },
    [Symbol.toStringTag]: { value: 'BentooByteTestBuffer' },
  });
  const unsupported = () => __bentooUnsupportedAssert('byte capability is read-only; mutation/reflection is not admitted');
  const wrapped = new Proxy(target, { get(object,key,receiver) {
    if (typeof key === 'string' && /^(0|[1-9][0-9]*)$/.test(key)) return bytes[Number(key)];
    if (!Reflect.has(object,key)) __bentooUnsupportedAssert('unsupported Buffer instance API ' + String(key));
    return Reflect.get(object,key,receiver);
  }, set:unsupported, defineProperty:unsupported, deleteProperty:unsupported,
  setPrototypeOf:unsupported, ownKeys:unsupported,
  getPrototypeOf:unsupported, getOwnPropertyDescriptor:unsupported });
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
    const name = __bentooEncoding(encoding);
    if (typeof value === 'string') {
      if (value.length > __bentooBufferLimit) __bentooUnsupportedAssert('byte input exceeds 8 MiB');
      return __bentooBuffer(name === 'base64url' ? __bentooDecode64Url(value) : new TextEncoder().encode(value));
    }
    const existing = __bentooBufferData.get(value);
    if (existing) return __bentooBuffer(new Uint8Array(existing));
    if (value instanceof Uint8Array) return __bentooBuffer(new Uint8Array(value));
    __bentooUnsupportedAssert('Buffer.from supports only strings, admitted bytes and Uint8Array in source rigs');
  },
});
Object.defineProperty(self,'Buffer',{value:new Proxy(__bentooBufferMethods,{get(target,key,receiver){
  if (!Reflect.has(target,key)) __bentooUnsupportedAssert('unsupported Buffer static API ' + String(key));
  return Reflect.get(target,key,receiver);
}})});
