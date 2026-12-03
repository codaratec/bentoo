// SPDX-License-Identifier: MIT
// Finite test vectors for whole pinned helper/sign-payload modules. No real
// filesystem, private-key discovery, Node process, signing or network access.
let files=new Map(),dirs=new Map(),aliases=new Map(),proofs=new Map(),events=[],denied=[],missing=new Set(),cwd='/';
export const oracleProcess=Object.freeze({argv:[]});
const fail=name=>{denied.push(name);throw Error('oracle capability refused: '+name)};
export function normalize(p){if(typeof p!=='string'||p.includes('\\')||p.includes('\0'))return fail('path');let a=[];for(const x of p.split('/'))if(x==='..')a.pop();else if(x&&x!=='.')a.push(x);return '/'+a.join('/')}
export const join=(...p)=>normalize(p.join('/'));
export const dirname=p=>normalize(p+'/..');
export const resolve=p=>normalize(p.startsWith('/')?p:cwd+'/'+p);
export const path={join,dirname,resolve};
export function fileURLToPath(v){const u=new URL(String(v));if(u.protocol!=='file:')return fail('fileURL protocol');return decodeURIComponent(u.pathname)}
export function pathToFileURL(p){p=normalize(p);if(!p.startsWith('/w/id-')||!p.endsWith('/kernel/src/directory-keys.ts')||!files.has(p))return fail('module '+p);return{href:URL.createObjectURL(new Blob([readFileSync(p,'utf8')],{type:'text/javascript'}))}}
function canonical(p){p=normalize(p);for(let n=0;n<16;n++){let changed=false;for(const [from,to]of aliases){if(p===from||p.startsWith(from+'/')){p=normalize(to+p.slice(from.length));changed=true;break}}if(!changed)return p;}return fail('alias cycle')}
function allowed(p){if(!p.startsWith('/w/')&&!['/','/w','/repo','/repo/kernel','/repo/kernel/src','/repo/kernel/src/update.ts'].includes(p))return fail('undeclared path '+p)}
function addDir(p){p=normalize(p);if(dirs.has(p))return;if(p!=='/')addDir(dirname(p));dirs.set(p,[]);if(p!=='/')dirs.get(dirname(p)).push(p.split('/').at(-1))}
export function existsSync(p){p=normalize(p);allowed(p);p=canonical(p);return files.has(p)||dirs.has(p)}
export function lstatSync(p){p=normalize(p);allowed(p);if(aliases.has(p))return{isSymbolicLink:()=>true};if(!existsSync(p))throw Error('ENOENT');return statSync(p)}
export function statSync(p){p=normalize(p);allowed(p);const actual=canonical(p);if(!files.has(actual)&&!dirs.has(actual))throw Error('ENOENT');return{dev:1,ino:actual,isDirectory:()=>dirs.has(actual)}}
export function realpathSync(p){p=normalize(p);allowed(p);if(!existsSync(p))throw Error('ENOENT');return canonical(p)}
realpathSync.native=realpathSync;
export function readdirSync(p){p=normalize(p);allowed(p);p=canonical(p);if(!dirs.has(p))return fail('readdir missing');return [...dirs.get(p)]}
export function readFileSync(p,encoding){p=normalize(p);allowed(p);p=canonical(p);if(encoding!=='utf8')return fail('read encoding');if(!files.has(p)){if(missing.has(p))throw Object.assign(Error('ENOENT: '+p),{code:'ENOENT'});return fail('read '+p)}return new TextDecoder('utf-8',{ignoreBOM:true}).decode(new Uint8Array(files.get(p)))}
export function mkdirSync(p,opts){p=normalize(p);if(!p.startsWith('/w/')||opts?.recursive!==true)return fail('mkdir');addDir(canonical(p));events.push({kind:'mkdir',path:p})}
export function writeFileSync(p,text){p=normalize(p);if(!p.startsWith('/w/')||typeof text!=='string'||!dirs.has(dirname(p)))return fail('write');if(!files.has(p))dirs.get(dirname(p)).push(p.split('/').at(-1));files.set(p,Array.from(new TextEncoder().encode(text)));events.push({kind:'write',path:p,text})}
export function rmSync(p,opts){p=normalize(p);if(!p.startsWith('/w/')||opts?.recursive!==true||opts?.force!==true)return fail('rm');for(const k of files.keys())if(k===p||k.startsWith(p+'/'))files.delete(k);for(const k of dirs.keys())if(k===p||k.startsWith(p+'/'))dirs.delete(k);events.push({kind:'retained-native-remove',path:p})}
export const fs={existsSync,lstatSync,statSync,realpathSync,readdirSync,readFileSync,mkdirSync,writeFileSync,rmSync};
export const homedir=()=>fail('homedir/private key discovery');
export const createPrivateKey=()=>fail('sign/private key');
export const sign=()=>fail('sign');
const keyId=k=>JSON.stringify([k.kty,k.crv,k.x,k.y]);
export function createPublicKey(v){if(v?.format!=='jwk'||!v.key)return fail('createPublicKey');return v.key}
export function verify(algorithm,payload,options,signature){if(algorithm!=='sha256'||options?.dsaEncoding!=='ieee-p1363')return fail('verify shape');const name=JSON.stringify([keyId(options.key),Array.from(payload),Array.from(signature)]);if(!proofs.has(name))return fail('unregistered verification');return proofs.get(name)}
export class OracleBuffer extends Uint8Array{static from(text,encoding){if(typeof text!=='string')return fail('Buffer nonstring');if(encoding==='utf8')return new OracleBuffer(new TextEncoder().encode(text));if(encoding==='base64')return new OracleBuffer(Array.from(atob(text),c=>c.charCodeAt(0)));return fail('Buffer encoding')}}
export async function initialize(input){files=new Map(Object.entries(input.files));dirs=new Map(Object.entries(input.dirs));aliases=new Map(Object.entries(input.aliases));missing=new Set(input.missing);cwd=input.cwd;events=[];denied=[];proofs=new Map();for(const raw of input.envelopes){const e=JSON.parse(raw);if(typeof e.payload!=='string'||typeof e.sig!=='string')continue;const bytes=new TextEncoder().encode(e.payload),sig=Array.from(atob(e.sig),c=>c.charCodeAt(0));for(const pub of input.keys){const key=await crypto.subtle.importKey('jwk',pub,{name:'ECDSA',namedCurve:'P-256'},false,['verify']);const ok=await crypto.subtle.verify({name:'ECDSA',hash:'SHA-256'},key,new Uint8Array(sig),bytes);proofs.set(JSON.stringify([keyId(pub),Array.from(bytes),sig]),ok)}}}
export function capture(kind,args,body){try{const value=body();events.push({kind,args:JSON.parse(JSON.stringify(args)),ok:true,value:value===undefined?null:value});return value}catch(e){events.push({kind,args:JSON.parse(JSON.stringify(args)),ok:false,error:String(e.message??e)});throw e}}
export async function captureAsync(kind,args,body){try{const value=await body();events.push({kind,args:JSON.parse(JSON.stringify(args)),ok:true,value:value===undefined?null:value});return value}catch(e){events.push({kind,args:JSON.parse(JSON.stringify(args)),ok:false,error:String(e.message??e)});throw e}}
export const outcome=()=>({events,denied});
