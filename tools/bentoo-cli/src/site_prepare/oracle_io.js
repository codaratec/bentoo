// SPDX-License-Identifier: MIT
// Test-only finite Node IO seams. The full original publication program runs
// unchanged; SHA/ECDSA answers are learned from independent native WebCrypto,
// then the WHOLE program restarts with a fresh virtual filesystem. A provisional
// run that hit an unknown primitive is never accepted as an oracle result.
const nativeDigest=crypto.subtle.digest.bind(crypto.subtle),nativeImportKey=crypto.subtle.importKey.bind(crypto.subtle),nativeVerify=crypto.subtle.verify.bind(crypto.subtle),make=URL.createObjectURL.bind(URL),NativeBlob=Blob;
const encoder=new TextEncoder(),decoder=new TextDecoder('utf-8',{ignoreBOM:true}),denied=[],recordDenied=Array.prototype.push.bind(denied);
const deny=name=>{recordDenied(name);throw Error(`publish oracle denied ${name}`)};
for(const name of ['fetch','importScripts','close','setTimeout','setInterval'])Object.defineProperty(globalThis,name,{value:()=>deny(name),writable:false,configurable:false});
for(const name of ['WebSocket','XMLHttpRequest','WebTransport','EventSource','Worker'])Object.defineProperty(globalThis,name,{value:class{constructor(){deny(name)}},writable:false,configurable:false});
const normalize=raw=>{if(typeof raw!=='string'||raw.includes('\0'))return deny('path shape');const text=raw.replaceAll('\\','/'),parts=[];for(const p of text.split('/')){if(!p||p==='.')continue;if(p==='..'){if(parts.length)parts.pop();else return deny('path escape')}else parts.push(p)}return(text.startsWith('/')?'/':'')+parts.join('/')||'.'};
const host=path=>input.windows?normalize(path).replaceAll('/','\\'):normalize(path);
const join=(...parts)=>host(parts.filter(Boolean).join('/'));
const dirname=path=>{const text=normalize(path);return host(text.slice(0,text.lastIndexOf('/'))||'/')};
const basename=path=>normalize(path).split('/').at(-1);
const fileURLToPath=url=>{const parsed=new URL(String(url));if(parsed.protocol!=='file:'||parsed.host)return deny('file URL');let path=decodeURIComponent(parsed.pathname);if(input.windows&&/^\/[A-Z]:\//i.test(path))path=path.slice(1);return host(path)};
const pathToFileURL=path=>({href:'file:///'+normalize(path).replace(/^\//,'')});
const root=input.windows?'R:/repo':'/repo',site=root+'/site',dest=input.windows?'R:/published':'/published';
class Buffer extends Uint8Array{
 static from(value,encoding='utf8'){if(typeof value==='string'){if(encoding==='utf8'||encoding==='utf-8')return new Buffer(encoder.encode(value));if(encoding==='base64')return new Buffer(Uint8Array.from(atob(value),c=>c.charCodeAt(0)));return deny('Buffer encoding')}if(ArrayBuffer.isView(value))return new Buffer(new Uint8Array(value.buffer,value.byteOffset,value.byteLength));if(Array.isArray(value)||value instanceof ArrayBuffer)return new Buffer(value);return deny('Buffer value')}
 static byteLength(value){return encoder.encode(String(value)).length}
 toString(encoding='utf8'){if(encoding==='utf8'||encoding==='utf-8')return decoder.decode(this);if(encoding==='hex')return Array.from(this,b=>b.toString(16).padStart(2,'0')).join('');if(encoding==='base64'){let text='';for(const b of this)text+=String.fromCharCode(b);return btoa(text)}return deny('Buffer.toString encoding')}
}
const bytes=value=>Buffer.from(value);
const encoded=value=>Buffer.from(value).toString('base64');
const hashes=new Map(),verifications=new Map();
let current=null,pending=null,replays=0,primitiveBytes=0;
class NativeExit{constructor(code){this.code=code}}
const need=primitive=>{if(pending!==null&&pending.key!==primitive.key)return deny('multiple pending primitives');pending=primitive;throw Error('native primitive pending')};
const cryptoAPI={
 createHash(name){if(name!=='sha256')return deny('hash algorithm');const chunks=[];return{update(value){chunks.push(bytes(value));return this},digest(format){if(format!=='hex')return deny('hash digest');const all=new Buffer(chunks.reduce((n,c)=>n+c.length,0));let offset=0;for(const c of chunks){all.set(c,offset);offset+=c.length}const key=encoded(all);if(!hashes.has(key))need({kind:'hash',key,bytes:all});return hashes.get(key)}}},
 createPublicKey(options){if(options?.format!=='jwk'||!options.key||options.key.d)return deny('public JWK shape');return{jwk:options.key}},
 verify(algorithm,payload,options,signature){if(algorithm!=='sha256'||options?.dsaEncoding!=='ieee-p1363'||!options.key?.jwk)return deny('verify shape');const value={jwk:options.key.jwk,payload:encoded(payload),signature:encoded(signature)},key=JSON.stringify(value);if(!verifications.has(key))need({kind:'verify',key,...JSON.parse(key)});return verifications.get(key)},
 createPrivateKey(){return deny('private key')},sign(){return deny('signing')},
};
const lookup=path=>{const key=normalize(path);if(key.startsWith(root+'/.')||key.startsWith('/home/')||key.includes('release-key.json'))return deny('key/private path');if(!(key===site||key.startsWith(site+'/')||key===dest||key.startsWith(dest+'/')||key.startsWith(root+'/site-src/host/')||key===root+'/kernel/src/update.ts'))return deny('undeclared IO root '+key);return key};
const io={
 existsSync(path){const key=lookup(path);current.reads.push(['exists',key]);return current.files.has(key)||current.directories.has(key)},
 readFileSync(path,encoding){const key=lookup(path);current.reads.push(['read',key]);if(!current.files.has(key)){if(current.directories.has(key))throw Object.assign(Error('directory read'),{code:'EISDIR'});throw Object.assign(Error('fixture missing'),{code:'ENOENT'})}const value=Buffer.from(current.files.get(key));if(encoding===undefined)return value;if(encoding==='utf8')return value.toString();return deny('file encoding')},
 readdirSync(path,options){const key=lookup(path);current.reads.push(['readdir',key]);if(!current.directories.has(key))throw Object.assign(Error('fixture directory missing'),{code:'ENOENT'});if(key.endsWith('/.git'))return deny('Git metadata traversal');const names=new Map();for(const file of current.files.keys()){if(file.startsWith(key+'/')){const rest=file.slice(key.length+1);if(!rest.includes('/'))names.set(rest,false)}}for(const directory of current.directories){if(directory.startsWith(key+'/')){const rest=directory.slice(key.length+1);if(!rest.includes('/'))names.set(rest,true)}}return Array.from(names).sort(([a],[b])=>a<b?-1:a>b?1:0).map(([name,directory])=>options?.withFileTypes?{name,isDirectory:()=>directory,isFile:()=>!directory,isSymbolicLink:()=>false}:name)},
 writeFileSync(path,value){const key=lookup(path);if(!key.startsWith(site+'/')||!['_headers','_redirects','wrangler.toml','.assetsignore'].includes(key.slice(site.length+1)))return deny('non-host staged write');if(!current.directories.has(normalize(dirname(key))))throw Error('missing host parent');current.files.set(key,Array.from(bytes(value)));current.writes.push(key)},
 copyFileSync(from,to){return io.writeFileSync(to,io.readFileSync(from))},
};
const process={get argv(){return['native-oracle',host(root+'/scripts/publish-site.mjs'),...current.args]},get env(){return{BENTO_SITE_DIR:host(dest)}},exit(code){if(!Number.isInteger(code))return deny('exit shape');throw new NativeExit(code)}};
const api={...io,...cryptoAPI,process,Buffer,join,dirname,basename,resolve:path=>{const value=normalize(path);if(!value.startsWith('/')&&!/^[A-Z]:\//i.test(value))return deny('relative resolve');return host(value)},fileURLToPath,pathToFileURL,tmpdir:()=>deny('temporary publication notes'),homedir:()=>deny('home/key discovery'),inflateRawSync:()=>deny('unexpected inflate'),deflateRawSync:()=>deny('unexpected deflate'),
 execFileSync(command,args,options){if(command!=='rsync')return deny('external command '+command);const expected=['-a','--delete','--exclude','.git','--exclude','.bento-release.json'];if(!current.files.has(site+'/guestbook.bento.html'))expected.push('--exclude','guestbook.bento.html');expected.push('-n','-v','--itemize-changes',host(site)+'/',host(dest)+'/');if(JSON.stringify(args)!==JSON.stringify(expected)||options?.stdio!=='inherit')return deny('rsync recipe drift');current.commands.push({command,args,options});return''},
};
Object.defineProperty(globalThis,'__publishOracle',{value:api,writable:false,configurable:false});
console.log=(...parts)=>current.logs.push(['log',parts.join(' ')]);
console.error=(...parts)=>current.logs.push(['error',parts.join(' ')]);
console.warn=(...parts)=>current.logs.push(['warn',parts.join(' ')]);
let answer=null;
try{
 for(replays=0;replays<128;replays++){
  current={files:new Map(Object.entries(input.files).map(([k,v])=>[k,v.slice()])),directories:new Set(input.directories),reads:[],writes:[],logs:[],commands:[],args:input.args};pending=null;
  let status=0,error=null;
  try{await import(make(new NativeBlob([input.program],{type:'text/javascript'})))}catch(e){if(e instanceof NativeExit)status=e.code;else{status=1;error=String(e.message??e)}}
  if(denied.length)throw Error('finite primitive denial');
  if(pending!==null){primitiveBytes+=pending.kind==='hash'?pending.bytes.length:pending.payload.length+pending.signature.length;if(primitiveBytes>16*1024*1024)throw Error('primitive byte budget');if(pending.kind==='hash'){const result=await nativeDigest('SHA-256',pending.bytes);hashes.set(pending.key,new Buffer(result).toString('hex'))}else{const key=await nativeImportKey('jwk',pending.jwk,{name:'ECDSA',namedCurve:'P-256'},false,['verify']);const result=await nativeVerify({name:'ECDSA',hash:'SHA-256'},key,Buffer.from(pending.signature,'base64'),Buffer.from(pending.payload,'base64'));verifications.set(pending.key,result)}continue}
  if(error!==null)throw Error('uncaught original program exception: '+error);
  const staged={},published={};for(const[k,v]of current.files){if(k.startsWith(site+'/'))staged[k.slice(site.length+1)]=v;if(k.startsWith(dest+'/'))published[k.slice(dest.length+1)]=v}
  answer={ok:true,status,error,denied,staged,published,reads:current.reads,writes:current.writes,logs:current.logs,commands:current.commands,replays,hashes:hashes.size,verifications:verifications.size};break;
 }
 if(answer===null)throw Error('primitive replay count budget');
 __homeSend(answer);
}catch(e){__homeSend({ok:false,error:String(e.message??e),denied,replays,logs:current?.logs})}
