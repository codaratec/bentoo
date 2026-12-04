// Test-only adapter for the complete original reseed program and full helpers.
const oracleInput=__INPUT__;
const denied=[],calls=[],logs=[],reads=[];
const recordDenied=Array.prototype.push.bind(denied),pushCall=Array.prototype.push.bind(calls),pushLog=Array.prototype.push.bind(logs);
const digest=crypto.subtle.digest.bind(crypto.subtle),Encoder=TextEncoder,encode=new Encoder(),NativeResponse=Response,Bytes=Uint8Array;
const exitToken=Object.freeze({}),captureToken=Object.freeze({});
let exited=false,exitCode=0,warming=true,captured=null;
const active=()=>{if(exited)throw exitToken};
const fail=label=>{active();recordDenied(label);throw Error('undeclared reseed oracle capability: '+label)};
const KEY='/repo/working/guestbook-admin-key.txt',SHELL='/fixture/fresh.html';
const process=Object.freeze({argv:['node','/repo/scripts/reseed-guestbook.mjs','--shell',SHELL,'--base',oracleInput.base,...(oracleInput.dry?['--dry']:[])],exit(code){active();if(arguments.length!==1||code!==0)return fail('process.exit');exited=true;exitCode=code;throw exitToken}});
const console=Object.freeze(Object.fromEntries(['log','warn','error'].map(kind=>[kind,(...args)=>{active();pushLog({kind,text:args.map(String).join(' ')})}])));
const fileURLToPath=url=>{active();return url==='file:///repo/scripts/reseed-guestbook.mjs'?'/repo/scripts/reseed-guestbook.mjs':fail('fileURLToPath')};
const dirname=path=>{active();return path==='/repo/scripts/reseed-guestbook.mjs'?'/repo/scripts':path==='/repo/scripts'?'/repo':fail('dirname')};
const join=(...parts)=>{active();return parts.length===2&&parts[0]==='/repo'&&parts[1]==='working/guestbook-admin-key.txt'?KEY:fail('join')};
const existsSync=path=>{active();return path===KEY?oracleInput.keyPresent:path===SHELL?oracleInput.shellPresent:fail('existsSync')};
const readFileSync=(path,encoding)=>{active();if(encoding!=='utf8')return fail('read encoding');if(path===KEY&&oracleInput.keyPresent){reads.push('key');return oracleInput.key}if(path===SHELL&&oracleInput.shellPresent){reads.push('shell');return oracleInput.shell}return fail('readFileSync')};
const pathToFileURL=()=>fail('unused payload dynamic import'),inflateRawSync=()=>fail('unused payload inflate'),deflateRawSync=()=>fail('unused payload deflate'),unlzma=()=>fail('unused payload unlzma');
const b86=new Proxy(Object.create(null),{get(){return fail('unused payload b86')}}),b91=new Proxy(Object.create(null),{get(){return fail('unused payload b91')}});
const hashCache=new Map();
const createHash=new Proxy(function(algorithm){
 active();if(arguments.length!==1||algorithm!=='sha256')return fail('hash algorithm');let value=null,updated=false,finished=false;
 let api;
 const target=Object.freeze({update(text){active();if(arguments.length!==1||this!==api||updated||finished||typeof text!=='string'||encode.encode(text).length>16777216)return fail('hash update');updated=true;value=text;return api},digest(format){active();if(arguments.length!==1||this!==api||!updated||finished||format!=='hex')return fail('hash digest');finished=true;if(warming){captured=value;throw captureToken}if(!hashCache.has(value))return fail('uncaptured hash input');return hashCache.get(value)}});
 api=new Proxy(target,{get(target,key){return key==='update'||key==='digest'?target[key]:fail('hash member/index')},set(){return fail('hash write')},defineProperty(){return fail('hash define')},deleteProperty(){return fail('hash delete')},has(){return fail('hash has')},ownKeys(){return fail('hash keys')},getOwnPropertyDescriptor(){return fail('hash descriptor')},getPrototypeOf(){return fail('hash prototype')},setPrototypeOf(){return fail('hash prototype write')}});return api;
},{get(){return fail('hash function member')},set(){return fail('hash function write')},construct(){return fail('hash construct')},defineProperty(){return fail('hash function define')},deleteProperty(){return fail('hash function delete')},has(){return fail('hash function has')},ownKeys(){return fail('hash function keys')},getOwnPropertyDescriptor(){return fail('hash function descriptor')},getPrototypeOf(){return fail('hash function prototype')},setPrototypeOf(){return fail('hash function prototype write')}});
__PAYLOAD_MODULE__
__DECK_MODULE__
__HASH_MODULE__
// Discover each exact primitive input by calling the actual original helper.
// Discovery returns no pretend digest: digest throws a private capture token.
// The complete program below receives only actual Chrome WebCrypto SHA256.
const decodedCurrent=await new NativeResponse(new Bytes(oracleInput.current.body)).text();
for(const html of [oracleInput.shell,decodedCurrent]){
 captured=null;
 try{if(appHash(html)!==null)return fail('hash capture did not terminate')}catch(error){if(error!==captureToken)throw error}
 if(captured!==null&&!hashCache.has(captured)){
  const bytes=new Bytes(await digest('SHA-256',encode.encode(captured)));
  hashCache.set(captured,Array.from(bytes,b=>b.toString(16).padStart(2,'0')).join(''));
 }
}
warming=false;
const fetch=async(raw,options)=>{
 active();const url=new URL(raw),base=new URL(oracleInput.base);
 if(url.origin!==base.origin||url.search||url.hash||url.username||url.password)return fail('fetch origin/query');
 if(!options||typeof options!=='object'||!options.headers)return fail('fetch options');
 let response;
 if(url.pathname==='/guestbook.bento.html'){
  if(Object.keys(options).join()!=='headers'||Object.keys(options.headers).join()!=='cache-control'||options.headers['cache-control']!=='no-cache')return fail('GET options');
  pushCall({method:'GET',target:url.pathname,authorization:null,contentType:null,cacheControl:'no-cache',body:null});response=oracleInput.current;
 }else if(url.pathname==='/guestbook-admin/seed'){
  if(Object.keys(options).join()!=='method,headers,body'||options.method!=='PUT'||typeof options.body!=='string'||Object.keys(options.headers).join()!=='Authorization,content-type'||options.headers.Authorization!=='Bearer '+oracleInput.key.trim()||options.headers['content-type']!=='text/html')return fail('PUT options');
  pushCall({method:'PUT',target:url.pathname,authorization:options.headers.Authorization,contentType:'text/html',cacheControl:null,body:Array.from(encode.encode(options.body))});response=oracleInput.seed;
 }else return fail('fetch route');
 if(calls.length>2||!response||!Array.isArray(response.body))return fail('fetch fixture/count');
 if(response.transportError)throw Error('owned loopback fixture transport failure');
 return new NativeResponse(new Bytes(response.body),{status:response.status});
};
let legacyExit=0,legacyError=null;
try{
__ORIGINAL_PROGRAM__
}catch(error){if(error===exitToken){legacyExit=exitCode}else{legacyExit=1;legacyError=String(error)}}
__homeSend({ok:true,denied,calls,logs,reads,legacyExit,legacyError,hashes:Array.from(hashCache.values())});
