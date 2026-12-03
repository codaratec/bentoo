// Test-only finite Node standard-library boundary. The complete original MJS
// sources run unchanged. Crypto vectors are prepared by native P256 and every
// emitted signature is independently checked with Chrome WebCrypto afterwards.
// Unknown operations are sticky failures, even when original code catches them.
const state = () => globalThis.__homeSigningOracle;
const fail = (why) => { state().denied.push(why); throw Error(`unadmitted home oracle capability: ${why}`) };
const own = (o,k) => Object.prototype.hasOwnProperty.call(o,k);
const encoded = (b) => btoa(Array.from(b, x => String.fromCharCode(x)).join(''));
export class OracleBuffer extends Uint8Array {
  static from(value, encoding) {
    if (typeof value === 'string' && (encoding === undefined || encoding === 'utf8')) return new OracleBuffer(new TextEncoder().encode(value));
    if (typeof value === 'string' && encoding === 'base64') return new OracleBuffer(Uint8Array.from(atob(value), c => c.charCodeAt(0)));
    if ((Array.isArray(value) || value instanceof Uint8Array) && encoding === undefined) return new OracleBuffer(value);
    return fail('Buffer.from encoding/type');
  }
  toString(encoding) {
    if (encoding === undefined || encoding === 'utf8') return new TextDecoder('utf-8', {ignoreBOM:true}).decode(this);
    if (encoding === 'base64') return encoded(this);
    return fail('Buffer.toString encoding');
  }
}
const normalize = (p) => {
  if (typeof p !== 'string' || !p.startsWith('/') || p.includes('\\') || p.includes('\0')) return fail('non-virtual absolute path');
  const parts=[]; for (const s of p.split('/')) { if (!s || s === '.') continue; if(s === '..') parts.pop(); else parts.push(s) } return '/'+parts.join('/');
};
export const path = {
  join(...parts) { if(parts.some(p=>typeof p!=='string'))return fail('path.join type'); const p=normalize(parts.join('/')); return p==='/original/kernel/src/gate1.ts' ? state().gateUrl : p },
  dirname(p) { p=normalize(p); return p.slice(0,p.lastIndexOf('/')) || '/' },
  resolve(...parts) { return normalize(parts.join('/')) },
};
export const {join,dirname}=path;
export const fileURLToPath = (s) => { const u=new URL(s); if(u.protocol!=='file:' || u.host) return fail('fileURLToPath domain'); return decodeURIComponent(u.pathname) };
export const homedir = () => '/never-discover-private-keys';
export const fs = {
  readFileSync(p,encoding) { p=normalize(p); const s=state(); if(!own(s.files,p))return fail(`read ${p}`); s.reads.push(p); const b=OracleBuffer.from(s.files[p]); if(encoding===undefined)return b;if(encoding==='utf8')return b.toString('utf8');return fail('read encoding') },
  existsSync(p) { p=normalize(p);const s=state();if(own(s.files,p)||own(s.dirs,p))return true;if(s.missing.includes(p))return false;return fail(`exists ${p}`) },
  readdirSync(p) { p=normalize(p);const s=state();if(!own(s.dirs,p))return fail(`readdir ${p}`);s.reads.push(p);return [...s.dirs[p]] },
  statSync(p) { p=normalize(p);const s=state();if(!own(s.dirs,p)&&!own(s.files,p))return fail(`stat ${p}`);return {isDirectory:()=>own(s.dirs,p)} },
  mkdirSync(p,options) {p=normalize(p);if(!['/output','/output/scripts'].includes(p) || !options || options.recursive!==true)return fail('mkdir scope/options')},
  writeFileSync(p,bytes) { p=normalize(p);if(p!=='/output/envelope.json'&&!/^\/output\/scripts\/[0-9a-f]{64}\.js$/.test(p))return fail(`write ${p}`);state().writes[p]=Array.from(typeof bytes==='string'?OracleBuffer.from(bytes):bytes) },
};
export const {readFileSync,existsSync,readdirSync,statSync,mkdirSync,writeFileSync}=fs;
const jwkId = (k) => JSON.stringify(['kty','crv','x','y'].map(n=>k?.[n]));
export const createPrivateKey = ({key,format}) => format==='jwk' ? {private:key} : fail('private-key format');
export const createPublicKey = ({key,format}) => format==='jwk' ? {public:key} : fail('public-key format');
export const sign = (algorithm,bytes,options) => {
  if(algorithm!=='sha256'||options.dsaEncoding!=='ieee-p1363')return fail('sign algorithm');
  const payload=OracleBuffer.from(bytes).toString('utf8'), d=options.key.private?.d;
  const found=state().signatures.find(v=>v.payload===payload&&v.d===d);
  if(!found)return fail('sign vector exact payload/key');return OracleBuffer.from(found.sig,'base64');
};
export const verify = (algorithm,bytes,options,sig) => {
  if(algorithm!=='sha256'||options.dsaEncoding!=='ieee-p1363')return fail('verify algorithm');
  const p=OracleBuffer.from(bytes).toString('utf8'), s=encoded(sig), k=jwkId(options.key.public);
  const found=state().verifies.find(v=>v.payload===p&&v.sig===s&&v.key===k);
  if(!found)return fail('verify vector exact payload/signature/key');return found.ok;
};
export const createHash = (algorithm) => {
  if(algorithm!=='sha256')return fail('hash algorithm');let content=null;
  return {update(bytes){if(content!==null)return fail('hash multiple update');content=encoded(bytes);return this},digest(encoding){if(encoding!=='hex'||!own(state().digests,content))return fail('hash exact vector');return state().digests[content]}};
};
export const oracleProcess = {get argv(){return ['native-oracle','source.mjs',...state().args]},exit(code){state().exitCode=code;throw state().exitToken},stdout:{write(text){state().stdout+=text}}};
export class OracleDate extends Date {constructor(...args){super(...(args.length ? args : [state().at]))}static now(){return new Date(state().at).getTime()}}
