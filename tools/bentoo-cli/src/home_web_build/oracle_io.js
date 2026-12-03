// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
const denied=[],recordDenied=Array.prototype.push.bind(denied),written=new Map(),encode=new TextEncoder(),decode=new TextDecoder('utf-8',{fatal:true});let bundleIndex=0;
const deny=m=>{recordDenied(m);throw Error('original builder oracle capability refused: '+m)};
for(const name of ['fetch','importScripts'])Object.defineProperty(self,name,{value:()=>deny(name)});
for(const name of ['WebSocket','Worker','XMLHttpRequest','WebTransport','EventSource'])Object.defineProperty(self,name,{value:class{constructor(){deny(name)}}});
const verifierUrl=URL.createObjectURL(new Blob([input.verifier],{type:'text/javascript'}));
const norm=(...parts)=>{const all=parts.join('/'),stack=[];for(const p of all.split('/')){if(p==='..')stack.pop();else if(p&&p!=='.')stack.push(p)}return'/'+stack.join('/')};
const path={join:norm,resolve:(...parts)=>norm(...parts),dirname:p=>p.slice(0,p.lastIndexOf('/')),basename:p=>p.slice(p.lastIndexOf('/')+1),relative:(from,to)=>{const i=/^\/inputs\/history-(\d+)$/.exec(to);if(i)return input.historyPaths[Number(i[1])];if(from==='/repo'&&to.startsWith('/repo/'))return to.slice(6).replaceAll('/',input.pathSeparator);return to}};
const fileURLToPath=()=>'/repo/home/web/build.mjs',pathToFileURL=p=>deny('unprovided directory module '+p),os={tmpdir:()=>'/tmp'};
const bytes=value=>typeof value==='string'?encode.encode(value):new Uint8Array(value);
const fs={
 readFileSync:(p,encoding)=>{let b;if(written.has(p))b=written.get(p);else if(Object.hasOwn(input.files,p))b=bytes(input.files[p]);else return deny('undeclared read '+p);return encoding==='utf8'?decode.decode(b):b},
 existsSync:p=>p==='/repo/slides/node_modules/.bin/esbuild',
 mkdtempSync:p=>{if(!p.startsWith('/tmp/bento-home-web'))return deny('temp '+p);return p+'owned'},
 mkdirSync:p=>{if(p!=='/out/library'&&p!=='/out/frame')deny('mkdir '+p)},
 rmSync:p=>{if(p==='/out'){for(const key of written.keys())if(key.startsWith('/out/'))written.delete(key)}else if(!p.startsWith('/tmp/bento-home-web'))deny('rm '+p)},
 writeFileSync:(p,value)=>{if(!p.startsWith('/out/')&&!p.startsWith('/tmp/bento-home-web'))return deny('write '+p);written.set(p,bytes(value))},
 copyFileSync:(from,to)=>fs.writeFileSync(to,fs.readFileSync(from)),
};
const Buffer={byteLength:s=>bytes(s).length};
const console={warn:()=>{},log:()=>{},error:m=>{throw Error(String(m))}};
const process={argv:['native','original-home-build','--out','/out',...input.args],env:{},on:(event,fn)=>{if(event!=='exit'||typeof fn!=='function')deny('process.on')},cwd:()=>'/repo',exit:code=>{throw Error('original exit '+code)}};
const base64Key=bytes=>{let s='';for(let i=0;i<bytes.length;i+=8192)s+=String.fromCharCode(...bytes.subarray(i,i+8192));return btoa(s)};
const createHash=algorithm=>{if(algorithm!=='sha256')return deny('hash algorithm');let value=null;const h={update:(data,encoding)=>{if(value!==null||encoding!==undefined&&encoding!=='utf8')return deny('hash update');value=bytes(data);return h},digest:format=>{const hex=input.digests[base64Key(value)];if(!hex)return deny('unknown SHA-256 primitive input');if(format==='hex')return hex;if(format==='base64')return btoa(String.fromCharCode(...hex.match(/../g).map(v=>parseInt(v,16))));return deny('hash output format')}};return h};
const spawnSync=(exe,args,options)=>{
 if(exe!=='/repo/slides/node_modules/.bin/esbuild'||options?.encoding!=='utf8')return deny('compiler executable/options');
 const expected=input.bundles[bundleIndex++];if(!expected)return deny('extra compiler invocation');
 const out='/tmp/bento-home-web-owned/'+expected.entry+'.js';
 const want=['/repo/home/web/src/'+expected.entry,'--bundle','--format=iife','--minify','--platform=browser','--target=es2022','--log-level=error','--legal-comments=none','--outfile='+out,...Object.entries(expected.defines).map(([k,v])=>'--define:'+k+'='+JSON.stringify(v))];
 if(JSON.stringify(args)!==JSON.stringify(want))return deny('original compiler recipe differs: '+expected.entry);
 fs.writeFileSync(out,expected.raw);return{status:0,stderr:''};
};
