const denied=[],reads=[],logs=[],NativeRequest=Request,NativeResponse=Response,NativeBlob=Blob,make=URL.createObjectURL.bind(URL),NativeUint8=Uint8Array;
const deny=name=>{denied.push(name);throw Error(`original sign-in oracle refused ${name}`)};
for(const name of ['fetch','importScripts','close','setTimeout','setInterval'])Object.defineProperty(globalThis,name,{value:()=>deny(name),writable:false,configurable:false});
for(const name of ['WebSocket','XMLHttpRequest','WebTransport','EventSource','Worker'])Object.defineProperty(globalThis,name,{value:class{constructor(){deny(name)}},writable:false,configurable:false});
const normalize=path=>{const absolute=path.startsWith('/'),parts=[];for(const p of path.split('/')){if(!p||p==='.')continue;if(p==='..'){if(parts.length)parts.pop();else if(!absolute)parts.push(p)}else parts.push(p)}return(absolute?'/':'')+parts.join('/')||'.'};
const join=(...parts)=>{if(!parts.every(p=>typeof p==='string'))return deny('path argument');return normalize(parts.filter(Boolean).join('/'))};
let callback=null,listen=null,closed=false;
const workerURL=make(new NativeBlob([input.worker],{type:'text/javascript'}));
const files=new Map(Object.entries(input.files)),missing=new Set(input.missing);
const process={argv:input.auto===null?[]:['native-oracle','/original/server/signin/local.mjs',input.auto]};
class Buffer extends NativeUint8{static from(value){if(value instanceof ArrayBuffer)return new Buffer(value.slice(0));if(ArrayBuffer.isView(value))return new Buffer(new NativeUint8(value.buffer,value.byteOffset,value.byteLength));return deny('Buffer.from nonbytes')}static concat(chunks){if(!chunks.every(c=>ArrayBuffer.isView(c)))return deny('Buffer.concat nonbytes');const out=new Buffer(chunks.reduce((n,c)=>n+c.byteLength,0));let i=0;for(const c of chunks){out.set(new NativeUint8(c.buffer,c.byteOffset,c.byteLength),i);i+=c.byteLength}return out}}
const api={process,Buffer,join,
 fileURLToPath(url){const parsed=new URL(String(url));if(parsed.protocol!=='file:')return deny('non-file original URL');return decodeURIComponent(parsed.pathname)},
 pathToFileURL(path){return{href:path.endsWith('/src/worker.js')?workerURL:'file://'+path}},
 async readFile(path){reads.push(path);if(!files.has(path)&&!missing.has(path))return deny('undeclared original public read');const bytes=files.get(path);if(bytes===undefined)throw Object.assign(Error('missing fixture asset'),{code:'ENOENT'});return new NativeUint8(bytes)},
 createServer(fn){if(callback!==null||typeof fn!=='function')return deny('unexpected server creation');callback=fn;return{listen(port,host,ready){if(!Number.isInteger(port)||port<0||port>65535||host!=='127.0.0.1')return deny('server listen');listen=[port,host];ready()},address(){return{port:listen[0]||43123}},close(done){closed=true;done()}}},
};
Object.defineProperty(globalThis,'__signinOracle',{value:api,writable:false,configurable:false});
console.log=(...parts)=>logs.push(parts.join(' '));
try{
 const original=await import(make(new NativeBlob([input.program],{type:'text/javascript'})));
 let server;
 if(input.auto===null)server=await original.serve(await original.siteHandler('/fixture'),0);
 if(!callback)throw Error('original local server did not start');
 const responses=[];
 for(const test of input.cases){
  let status=null,headers=null,body=null;
  const request={method:test.method,url:test.path,headers:{host:'signin.id.bento.page'},async *[Symbol.asyncIterator](){if(test.body)yield new NativeUint8(test.body)}};
  await callback(request,{writeHead(s,h){if(status!==null)deny('duplicate writeHead');status=s;headers=h},end(bytes){if(body!==null)deny('duplicate end');body=Array.from(bytes)}});
  if(status===null||body===null)throw Error('original server did not finish response');responses.push({status,headers,body});
 }
 if(server)await server.close();
 __homeSend({ok:true,denied,responses,reads,listen,closed,logs});
}catch(e){__homeSend({ok:false,denied,error:String(e.message??e),reads,listen,closed,logs})}
