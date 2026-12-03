// SPDX-License-Identifier: MIT
// Finite original-rig IO: byte-preserving virtual files and original HTTP callbacks.
import input from './input.json' with {type:'json'};
const enc=new TextEncoder(),dec=new TextDecoder('utf-8',{ignoreBOM:true});
export const denied=[],logs=[],cases=[],comparisons=[],plans=[],anchors=[];
const deny=m=>{denied.push(String(m));throw Error('unsupported oracle IO: '+m)};
const b64=b=>{let s='';for(const v of b)s+=String.fromCharCode(v);return btoa(s)};
const raw=(v,e)=>{if(v instanceof ArrayBuffer)return new Uint8Array(v);if(ArrayBuffer.isView(v))return new Uint8Array(v.buffer,v.byteOffset,v.byteLength);if(typeof v==='string'){if(e===undefined||e==='utf8')return enc.encode(v);if(e==='base64')return Uint8Array.from(atob(v),c=>c.charCodeAt(0));}if(Array.isArray(v))return Uint8Array.from(v);return deny('bytes')};
export class Buffer extends Uint8Array{
 static from(v,e){return new Buffer(raw(v,e))}
 static concat(v){const out=new Buffer(v.reduce((n,b)=>n+b.length,0));let i=0;for(const b of v){out.set(b,i);i+=b.length}return out}
 toString(e){if(e===undefined||e==='utf8')return dec.decode(this);if(e==='base64')return b64(this);return deny('encoding')}
}
globalThis.Buffer=Buffer;
export const createHash=a=>{if(a!=='sha256')return deny('hash algorithm');let value=null;const h={update:b=>{if(value!==null)return deny('hash updates');value=raw(b);return h},digest:f=>{if(f!=='hex')return deny('digest format');const v=input.digests[b64(value)];if(!v)return deny('unknown digest input');return v}};return h};
const nativeSubtle=crypto.subtle;
let keyPair=null;
export const webcrypto={subtle:{
 generateKey:async(a,extractable,usages)=>{if(a.name!=='ECDSA'||a.namedCurve!=='P-256'||!extractable||usages.join(',')!=='sign,verify')return deny('generate');keyPair={publicKey:await nativeSubtle.importKey('jwk',input.public,{name:'ECDSA',namedCurve:'P-256'},true,['verify']),privateKey:await nativeSubtle.importKey('jwk',input.private,{name:'ECDSA',namedCurve:'P-256'},true,['sign'])};return keyPair},
 exportKey:(f,k)=>nativeSubtle.exportKey(f,k),
 importKey:(...a)=>nativeSubtle.importKey(...a),
 verify:(...a)=>nativeSubtle.verify(...a),
 sign:async(a,k,b)=>{const value=dec.decode(raw(b));if(!keyPair||k!==keyPair.privateKey||a.name!=='ECDSA'||a.hash!=='SHA-256'||!Object.hasOwn(input.signatures,value))return deny('unknown signing input');return Uint8Array.from(input.signatures[value]).buffer}
}};
const files=new Map(),dirs=new Set(['/','/repo','/repo/kernel','/repo/kernel/src']);
files.set('/repo/kernel/src/update.ts',Buffer.from(input.updater));
export function normalize(p){const out=[];for(const n of p.split('/')){if(!n||n==='.')continue;if(n==='..')out.pop();else out.push(n)}return '/'+out.join('/')}
export const join=(...p)=>normalize(p.join('/'));
export const dirname=p=>{p=normalize(p);return p.slice(0,p.lastIndexOf('/'))||'/'};
export const resolve=(...p)=>join(...p);
export const extname=p=>{const b=p.slice(p.lastIndexOf('/')+1);const i=b.lastIndexOf('.');return i<=0?'':b.slice(i)};
export const fileURLToPath=u=>decodeURIComponent(new URL(u).pathname);
export const pathToFileURL=p=>new URL('file://'+normalize(p));
export const tmpdir=()=>'/owned';
export const mkdirSync=(p,o)=>{p=normalize(p);for(let i=1;i<=p.split('/').length;i++)dirs.add('/'+p.split('/').slice(1,i).join('/'))};
export const mkdtempSync=p=>{const d=normalize(p+'fixture');mkdirSync(d);return d};
export const existsSync=p=>files.has(normalize(p))||dirs.has(normalize(p));
export const readFileSync=(p,e)=>{p=normalize(p);if(!files.has(p))return deny('read missing '+p);const b=files.get(p);return e===undefined?Buffer.from(b):e==='utf8'?b.toString():deny('file encoding')};
export const writeFileSync=(p,b)=>{p=normalize(p);if(!p.startsWith('/owned/'))return deny('write outside fixture');files.set(p,Buffer.from(b))};
export const rmSync=p=>{p=normalize(p);if(!p.startsWith('/owned/'))return deny('remove outside fixture');for(const k of files.keys())if(k===p||k.startsWith(p+'/'))files.delete(k);for(const k of dirs)if(k===p||k.startsWith(p+'/'))dirs.delete(k)};
export const statSync=p=>{p=normalize(p);if(!existsSync(p))return deny('stat missing');return{isDirectory:()=>dirs.has(p),isFile:()=>files.has(p)}};
export const readdirSync=(p,o)=>{p=normalize(p);if(!dirs.has(p)||!o?.withFileTypes)return deny('readdir shape');const names=new Set();for(const k of [...files.keys(),...dirs]){if(k.startsWith(p+'/')){const s=k.slice(p.length+1);if(s&&!s.includes('/'))names.add(s)}}return[...names].sort().map(name=>({name,isDirectory:()=>dirs.has(join(p,name))}))};
export function snapshot(root){root=normalize(root);return Object.fromEntries([...files].filter(([p])=>p.startsWith(root+'/')).map(([p,b])=>[p.slice(root.length+1),Array.from(b)]))}
let port=40100;const servers=new Map();
export const createServer=handler=>{let current=0;const s={listen:(n,host,cb)=>{if(n!==0||host!=='127.0.0.1')return deny('listen');current=++port;servers.set(current,handler);cb();return s},address:()=>({port:current}),close:()=>servers.delete(current)};return s};
export async function fixtureFetch(url,options){
 const u=new URL(url);if(u.protocol!=='http:'||u.hostname!=='127.0.0.1'||!servers.has(+u.port)||options?.redirect!=='manual'||options?.headers?.origin!=='null')return deny('request outside fixture');
 let status=0,headers=null,body=null;
 servers.get(+u.port)({url:u.pathname+u.search,headers:{host:u.host,origin:'null'}},{writeHead:(s,h)=>{status=s;headers=h},end:b=>{body=raw(b)}});
 if(!status||!headers||body===null)return deny('unfinished response');return new Response(body,{status,headers});
}
globalThis.fetch=fixtureFetch;
export const exitToken={};
let exitCode=null;
globalThis.process=Object.freeze({argv:Object.freeze([]),env:Object.freeze({}),exit:n=>{if(exitCode!==null)return deny('duplicate exit');exitCode=n;throw exitToken}});
globalThis.console=Object.freeze({log:(...a)=>logs.push(a.map(String).join(' ')),error:(...a)=>logs.push(a.map(String).join(' '))});
export function report(){return{exitCode,denied,logs,cases,comparisons,plans,anchors}}

