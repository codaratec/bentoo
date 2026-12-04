// Test-only exact capability adapter for the complete pinned archive program.
const oracleInput=__INPUT__;
const calls=[],writes=[],logs=[],denied=[];
const recordDenied=Array.prototype.push.bind(denied);
const fail=label=>{recordDenied(label);throw Error('unreviewed original-program capability: '+label)};
const exitToken=Object.freeze({}),exitCodes=[];
const KEY='/repo/working/guestbook-admin-key.txt',OUT='/repo/working/guestbook-archives';
const files=new Map(Object.entries(oracleInput.initial));
const process=Object.freeze({argv:['node','/repo/scripts/guestbook-archive-pull.mjs','--base',oracleInput.base],exit(code){exitCodes.push(code);throw exitToken}});
const console=Object.freeze(Object.fromEntries(['log','warn','error'].map(kind=>[kind,(...args)=>logs.push({kind,text:args.map(String).join(' ')})])));
const fileURLToPath=url=>url==='file:///repo/scripts/guestbook-archive-pull.mjs'?'/repo/scripts/guestbook-archive-pull.mjs':fail('fileURLToPath');
const dirname=path=>path==='/repo/scripts/guestbook-archive-pull.mjs'?'/repo/scripts':path==='/repo/scripts'?'/repo':fail('dirname');
const leaf=path=>{if(!path.startsWith(OUT+'/'))return fail('output path');const name=path.slice(OUT.length+1);if(!/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(name))return fail('output filename');return name};
const join=(...parts)=>{
 if(parts.length===2&&parts[0]==='/repo'&&['working/guestbook-admin-key.txt','working/guestbook-archives'].includes(parts[1]))return '/repo/'+parts[1];
 if(parts.length===2&&parts[0]===OUT){const path=OUT+'/'+parts[1];leaf(path);return path}
 return fail('join');
};
const existsSync=path=>path===KEY?oracleInput.keyPresent:fail('existsSync');
const readFileSync=(path,encoding)=>path===KEY&&encoding==='utf8'&&oracleInput.keyPresent?oracleInput.key:fail('readFileSync');
const mkdirSync=(path,options)=>{if(path!==OUT||!options||Object.keys(options).join()!=='recursive'||options.recursive!==true)return fail('mkdirSync')};
const readdirSync=path=>path===OUT?Array.from(files.keys()):fail('readdirSync');
const Bytes=Uint8Array,byteLength=Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,'byteLength').get,apply=Reflect.apply;
const bufferFrom=function(value){if(arguments.length!==1||this!==Buffer)return fail('Buffer.from');let length;try{length=apply(byteLength,value,[])}catch{return fail('Buffer input brand')};if(length>16777216)return fail('Buffer byte limit');return new Bytes(value).slice()};
const Buffer=new Proxy(Object.freeze({from:bufferFrom}),{get(target,name){return name==='from'?target.from:fail('Buffer method')},set(){return fail('Buffer write')},has(){return fail('Buffer reflection')},ownKeys(){return fail('Buffer reflection')}});
const writeFileSync=(path,value)=>{if(!(value instanceof Bytes))return fail('write bytes');const name=leaf(path),bytes=Array.from(value);files.set(name,bytes);writes.push({name,bytes})};
const counts=new Map();
const fetch=async(raw,options)=>{
 if(!options||Object.keys(options).join()!=='headers'||!options.headers||Object.keys(options.headers).join()!=='Authorization')return fail('fetch options');
 const url=new URL(raw),base=new URL(oracleInput.base);
 if(url.origin!==base.origin||url.search||url.hash)return fail('fetch origin/query');
 calls.push({method:'GET',target:url.pathname,authorization:options.headers.Authorization});if(calls.length>4097)return fail('fetch count');
 let response;
 if(url.pathname==='/guestbook-admin/status')response=oracleInput.status;
 else if(url.pathname.startsWith('/guestbook-admin/archives/')){const name=url.pathname.slice('/guestbook-admin/archives/'.length),sequence=oracleInput.archives[name];if(!Array.isArray(sequence))return fail('archive fixture');const at=counts.get(name)||0;counts.set(name,at+1);response=sequence[Math.min(at,sequence.length-1)]}
 else return fail('fetch route');
 if(!response)return fail('response fixture');
 return new Response(new Bytes(response.body),{status:response.status});
};
let legacyExit=0,legacyError=null;
try{
__ORIGINAL_PROGRAM__
}catch(error){if(error===exitToken){legacyExit=exitCodes[exitCodes.length-1]}else{legacyExit=1;legacyError=String(error)}}
__homeSend({ok:true,denied,legacyExit,legacyError,calls,writes,logs,files:Object.fromEntries(files)});
