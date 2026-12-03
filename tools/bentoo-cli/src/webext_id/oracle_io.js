// SPDX-License-Identifier: MIT
const denied=[],recordDenied=Array.prototype.push.bind(denied),logs=[],writes=new Map();let capture=null;
const deny=m=>{recordDenied(String(m));throw Error('identity oracle capability refused: '+m)};
for(const name of ['fetch','importScripts'])Object.defineProperty(self,name,{value:()=>deny(name)});
for(const name of ['Worker','WebSocket','XMLHttpRequest','EventSource','WebTransport'])Object.defineProperty(self,name,{value:class{constructor(){deny(name)}}});
const normalize=(...args)=>{const out=[];for(const part of args.join('/').split('/')){if(part==='..')out.pop();else if(part&&part!=='.')out.push(part)}return'/'+out.join('/')};
const join=normalize,dirname=p=>p.slice(0,p.lastIndexOf('/')),fileURLToPath=u=>{if(!String(u).startsWith('blob:'))return deny('module URL');return'/repo/scripts/gen-webext-id.mjs'};
const readFileSync=(p,e)=>{if(e!=='utf8')return deny('read encoding');if(Object.hasOwn(input.files,p))return input.files[p];if(input.missing.includes(p))throw Error('ENOENT');return deny('unknown input '+p)};
const mkdirSync=(p,o)=>{if(p!=='/repo/home/webext/src/id/gen'||o?.recursive!==true||Object.keys(o).length!==1)return deny('mkdir recipe')};
const writeFileSync=(p,js)=>{if(!p.startsWith('/repo/home/webext/src/id/gen/')||typeof js!=='string')return deny('output');writes.set(p,js)};
const stripTypeScriptTypes=(src,opts)=>{if(opts?.mode!=='strip'||Object.keys(opts).length!==1||!Object.hasOwn(input.erased,src))return deny('unreviewed type-strip input/options');return input.erased[src]};
class NativeExit extends Error{constructor(code){super('native original exit');this.code=code}}
const process={argv:['native','/repo/scripts/gen-webext-id.mjs',...(input.check?['--check']:[])],exit:code=>{throw new NativeExit(code)}};
const console={log:(...args)=>logs.push(args.map(String).join(' '))};
