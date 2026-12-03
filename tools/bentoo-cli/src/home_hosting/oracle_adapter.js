// SPDX-License-Identifier: MIT
// Test-only finite Node boundary for COMPLETE pinned hosting sources. There is
// no Node runtime, arbitrary host filesystem, network, or process execution.
import data from './oracle_data.mjs';
const emit = globalThis.__hostingAudit;
const deny = message => { emit({kind:'denied',message}); throw Error(message); };
function norm(p) {
  if(typeof p!=='string'||p.includes('\\')||p.includes('\0')) return deny('non-POSIX oracle path');
  const out=[];for(const s of p.split('/')) {if(!s||s==='.')continue;if(s==='..')out.pop();else out.push(s);}
  return '/'+out.join('/');
}
export const join=(...parts)=>norm(parts.join('/'));
export const dirname=p=>norm(p+'/..');
export const relative=(a,b)=>{a=norm(a);b=norm(b);if(!b.startsWith(a+'/'))return deny('oracle relative outside root');return b.slice(a.length+1)};
export const resolve=p=>norm(p);
export const path={join,dirname,relative,resolve,posix:{basename:p=>String(p).split('/').at(-1)}};
export const oracleProcess=Object.freeze({argv:[]});
let files=new Map(Object.entries(data.files).map(([p,b])=>[p,new Uint8Array(b)])),dirs=new Map(Object.entries(data.dirs)),next=0,cli;
const bytes=s=>new TextEncoder().encode(s);
// Buffer.toString('utf8') preserves an initial BOM. WHATWG TextDecoder's
// ignoreBOM=true selects that behavior; binary Latin-1 reads never decode UTF8.
const utf8=b=>new TextDecoder('utf-8',{ignoreBOM:true}).decode(b);
export function fileURLToPath(value){const u=new URL(String(value));if(u.protocol!=='file:')return deny('oracle fileURLToPath protocol');return decodeURIComponent(u.pathname);}
export function pathToFileURL(p){
  p=norm(p);if(!p.endsWith('/scripts/well-known.mjs')||!files.has(p))return deny('unapproved module import '+p);
  const source=p==='/repo/scripts/well-known.mjs'?data.wellKnown:utf8(files.get(p));
  if(p!=='/repo/scripts/well-known.mjs'&&!/^export const RP_HOST = '(bento\.page|id\.bento\.page)'\n$/.test(source))return deny('unapproved fixture module source');
  return {href:URL.createObjectURL(new Blob([source],{type:'text/javascript'}))};
}
export const tmpdir=()=>'/tmp';
function addDir(p){p=norm(p);if(dirs.has(p))return;if(p!=='/'&&!dirs.has(dirname(p)))addDir(dirname(p));dirs.set(p,[]);if(p!=='/')dirs.get(dirname(p)).push(p.split('/').at(-1));}
function writable(p){if(!/^\/tmp\/(idhost|idzone)-[1-9][0-9]*(\/|$)/.test(p))return deny('unapproved fixture write '+p);}
export function mkdtempSync(prefix){if(!['/tmp/idzone-','/tmp/idhost-'].includes(prefix))return deny('unapproved temp prefix');const p=prefix+(++next);addDir(p);emit({kind:'mkdir',path:p});return p;}
export function mkdirSync(p,options){p=norm(p);writable(p);if(options?.recursive!==true)return deny('mkdir options');addDir(p);emit({kind:'mkdir',path:p});}
export function writeFileSync(p,text){p=norm(p);writable(p);if(typeof text!=='string'||!dirs.has(dirname(p)))return deny('fixture write shape');if(!files.has(p))dirs.get(dirname(p)).push(p.split('/').at(-1));files.set(p,bytes(text));emit({kind:'write',path:p,text});}
export function rmSync(p,options){p=norm(p);writable(p);if(options?.recursive!==true||options?.force!==true)return deny('rm options');for(const k of files.keys())if(k===p||k.startsWith(p+'/'))files.delete(k);for(const k of dirs.keys())if(k===p||k.startsWith(p+'/'))dirs.delete(k);emit({kind:'remove',path:p});}
export function existsSync(p){p=norm(p);return files.has(p)||dirs.has(p);}
export function realpathSync(p){p=norm(p);if(!existsSync(p))return deny('realpath missing');return p;}
export function readFileSync(p,encoding){p=norm(p);if(!files.has(p))return deny('read missing '+p);if(encoding==='utf8')return utf8(files.get(p));if(encoding==='latin1')return Array.from(files.get(p),c=>String.fromCharCode(c)).join('');return deny('unsupported read encoding');}
export function readdirSync(p,options){p=norm(p);if(!dirs.has(p)||options?.withFileTypes!==true)return deny('readdir shape '+p);const names=[...dirs.get(p)];if(data.order==='utf8')names.sort((a,b)=>{const x=bytes(a),y=bytes(b);for(let i=0;i<Math.min(x.length,y.length);i++)if(x[i]!==y[i])return x[i]-y[i];return x.length-y.length});return names.map(name=>Object.freeze({name,isDirectory:()=>dirs.has(join(p,name))}));}
export function statSync(p){p=norm(p);if(!files.has(p))return deny('stat unknown '+p);return {size:files.get(p).length};}
export const fs={existsSync,readFileSync,readdirSync,realpathSync,statSync,mkdirSync,mkdtempSync,writeFileSync,rmSync};
export function randomBytes(){return deny('randomBytes must be explicit label in oracle');}
export function lookup(){return deny('real DNS forbidden in oracle');}
export const http=new Proxy({}, {get(){return deny('real HTTP server forbidden in policy oracle')}});
export function setCli(fn){if(cli)return deny('CLI seam assigned twice');cli=fn;}
export function spawnSync(executable,args,options){
  if(executable!=='native-hosting-oracle'||args.length!==3||args[0]!=='/repo/scripts/check-id-hosting.mjs'||args[1]!=='--zone'||options?.encoding!=='utf8'||!cli)return deny('unapproved process seam');
  const result=cli(args[2],readFileSync(args[2],'utf8'));emit({kind:'cli',path:args[2],result});return result;
}
export function audit(kind,args,result){emit({kind,args:JSON.parse(JSON.stringify(args)),result});return result;}
