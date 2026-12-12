// Trusted lexical bootstrap; the imported source cannot see send/denied.
const denied=[],push=Array.prototype.push.bind(denied),send=__homeSend;
const deny=name=>{push(name);throw Error(`sign-in module capability refused: ${name}`)};
for(const name of ['fetch','importScripts','close','setTimeout','setInterval','requestAnimationFrame'])Object.defineProperty(globalThis,name,{value:()=>deny(name),configurable:false,writable:false});
for(const name of ['WebSocket','XMLHttpRequest','WebTransport','EventSource','Worker','MessageChannel','BroadcastChannel'])Object.defineProperty(globalThis,name,{value:class{constructor(){deny(name)}},configurable:false,writable:false});
for(const name of ['process','global','Buffer','require','self','window','document','location','navigator'])Object.defineProperty(globalThis,name,{get:()=>deny(name),configurable:false});
const make=URL.createObjectURL.bind(URL),NativeBlob=Blob,descriptors=Object.getOwnPropertyDescriptors,entries=Object.entries,isArray=Array.isArray,create=Object.create,define=Object.defineProperty;
const data=(object,label)=>{if(!object||typeof object!=='object'||isArray(object))throw Error(`${label} must export plain data`);const out=create(null);for(const[key,d]of entries(descriptors(object))){if(!d.enumerable)continue;if(!('value'in d))throw Error(`${label} uses a getter`);define(out,key,{enumerable:true,value:d.value})}return out};
try{
 const mod=await import(make(new NativeBlob([moduleSource],{type:'text/javascript'})));
 const files=create(null),headers=create(null);
 for(const[p,pair]of entries(data(mod.FILES,'FILES'))){
  if(!isArray(pair)||pair.length!==2)throw Error('FILES values must be [asset,type]');const d=descriptors(pair);
  if(!('value'in d[0])||!('value'in d[1])||typeof d[0].value!=='string'||typeof d[1].value!=='string')throw Error('FILES tuple uses non-string/getter data');
  define(files,p,{enumerable:true,value:[d[0].value,d[1].value]});
 }
 for(const[k,v]of entries(data(mod.HEADERS,'HEADERS'))){if(typeof v!=='string')throw Error('HEADERS must be string data');define(headers,k,{enumerable:true,value:v})}
 if(typeof headers['content-security-policy']!=='string'||typeof headers['cache-control']!=='string')throw Error('HEADERS missing document CSP/Cache-Control');
 send({ok:true,denied,value:{files,headers}});
}catch(e){send({ok:false,denied,error:String(e.message??e)})}
