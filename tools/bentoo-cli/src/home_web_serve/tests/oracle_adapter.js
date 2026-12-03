// SPDX-License-Identifier: MIT
// Test-only lower IO capabilities for the COMPLETE source-pinned serve.mjs.
// Actual TCP, DNS sites, CSP enforcement, cancellation and filesystem refusal
// are verified separately against the Rust server. This is not a browser rig.
export const state={files:new Map(),servers:[],seen:[],closed:0,nextPort:40000,reads:[]};
function clean(value){const parts=[];for(const p of value.split('/')){if(!p||p==='.')continue;if(p==='..')parts.pop();else parts.push(p)}return '/'+parts.join('/')}
export const path={join:(...p)=>clean(p.join('/')),resolve:(...p)=>clean(p.join('/')),dirname:p=>p.slice(0,p.lastIndexOf('/'))||'/',extname:p=>{const last=p.slice(p.lastIndexOf('/')+1),i=last.lastIndexOf('.');return i>0?last.slice(i):''},sep:'/'};
function children(dir){const prefix=clean(dir)+'/';return [...new Set([...state.files.keys()].filter(p=>p.startsWith(prefix)).map(p=>p.slice(prefix.length).split('/')[0]))]}
export const fs={existsSync:p=>state.files.has(clean(p))||children(p).length>0,
readFileSync(p,encoding){p=clean(p);state.reads.push(p);if(!state.files.has(p))throw Object.assign(Error('ENOENT'),{code:'ENOENT'});const value=state.files.get(p);if(encoding==='utf8')return new TextDecoder('utf-8',{ignoreBOM:true}).decode(value);if(encoding!==undefined)throw Error('unknown oracle encoding');return new Uint8Array(value)},
statSync(p){const file=state.files.has(clean(p)),directory=children(p).length>0;if(!file&&!directory)throw Error('ENOENT');return {isFile:()=>file,isDirectory:()=>directory}},readdirSync:p=>children(p)};
export const fileURLToPath=u=>decodeURIComponent(new URL(u).pathname);
export const http={createServer(handler){const server={handler,port:0,closed:false,once(event,fn){if(event!=='error'||typeof fn!=='function')throw Error('oracle once');return this},listen(port,host,callback){if(host!=='::')throw Error('original listen host drift');this.port=port||state.nextPort++;callback();return this},address(){return {port:this.port}},closeAllConnections(){},close(callback){this.closed=true;state.closed++;callback()}};state.servers.push(server);return server}};
export async function invoke(server,request){if(server.closed)throw Error('closed oracle server');let resolve;const answer=new Promise(ok=>resolve=ok);const res={writeHead(status,headers={}){this.status=status;this.headers=headers;return this},end(body){let bytes=body==null?new Uint8Array():typeof body==='string'?new TextEncoder().encode(body):body;if(request.method==='HEAD'||this.status===204)bytes=new Uint8Array();resolve({status:this.status,headers:this.headers,body:[...bytes]});return this}};await server.handler(request,res);return answer}
