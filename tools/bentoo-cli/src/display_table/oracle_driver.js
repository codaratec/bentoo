// SPDX-License-Identifier: MIT
// Test-only oracle. Every native Unicode property is checked over the COMPLETE
// official category partition before the original program may see version17.
// No UCD lookup supplies RegExp answers to the original generator.
const make=URL.createObjectURL.bind(URL),NativeBlob=Blob,denied=[],recordDenied=Array.prototype.push.bind(denied),writes=[],logs=[];
const deny=name=>{recordDenied(name);throw Error('display oracle refused '+name)};
for(const name of ['fetch','importScripts','close','setTimeout','setInterval'])Object.defineProperty(globalThis,name,{value:()=>deny(name),writable:false,configurable:false});
for(const name of ['WebSocket','XMLHttpRequest','WebTransport','EventSource','Worker'])Object.defineProperty(globalThis,name,{value:class{constructor(){deny(name)}},writable:false,configurable:false});
const categories=['Lu','Ll','Lt','Lm','Lo','Mn','Mc','Me','Nd','Nl','No','Pc','Pd','Ps','Pe','Pi','Pf','Po','Sm','Sc','Sk','So','Zs','Zl','Zp','Cc','Cf','Cs','Co','Cn'];
const nativeTests=categories.map(category=>new RegExp('^\\p{'+category+'}$','u'));
const covered=new Uint8Array(0x110000),counts=new Uint32Array(30);let points=0,records=0,mismatch=null;
try{
 if(!input.ucd.startsWith('# DerivedGeneralCategory-17.0.0.txt\n'))throw Error('oracle data version mismatch');
 for(const line of input.ucd.split('\n')){
  const raw=line.split('#')[0].trim();if(!raw)continue;
  const m=/^([0-9A-F]{4,6})(?:\.\.([0-9A-F]{4,6}))?\s*;\s*([A-Za-z]{2})$/.exec(raw);
  if(!m)throw Error('oracle category record malformed');
  const begin=parseInt(m[1],16),end=parseInt(m[2]??m[1],16),cat=categories.indexOf(m[3]);
  if(cat<0||begin>end||end>=covered.length)throw Error('oracle category interval invalid');
  records++;if(records>6000)throw Error('oracle category record budget');
  for(let cp=begin;cp<=end;cp++){
   if(covered[cp])throw Error('oracle category overlap');covered[cp]=1;counts[cat]++;points++;
   if(!nativeTests[cat].test(String.fromCodePoint(cp))&&mismatch===null)mismatch={point:cp,category:m[3]};
  }
 }
 if(points!==0x110000||counts.some(n=>n===0))throw Error('oracle categories do not cover the full Unicode space');
 if(mismatch!==null){__homeSend({ok:false,denied,unsupported:true,error:'actual browser Unicode properties do not match pinned Unicode17; no original-generator equivalence credit',mismatch,points});}
 else{
  const normalize=raw=>{if(typeof raw!=='string'||raw.includes('\0'))return deny('path shape');const parts=[];for(const part of raw.split('/')){if(!part||part==='.')continue;if(part==='..'){if(!parts.length)return deny('path escape');parts.pop()}else parts.push(part)}return'/'+parts.join('/')};
  const join=(...parts)=>normalize(parts.filter(Boolean).join('/'));
  const dirname=raw=>{const path=normalize(raw);return path.slice(0,path.lastIndexOf('/'))||'/'};
  class NativeExit{constructor(code){this.code=code}}
  const target=input.kind==='kernel'?'/repo/kernel/src/display-table.ts':'/repo/home/desktop/agent/src/display_table.rs';
  const api={process:Object.freeze({versions:Object.freeze({unicode:input.unicode}),exit(code){if(!Number.isInteger(code))return deny('exit shape');throw new NativeExit(code)}}),join,dirname,fileURLToPath(url){const parsed=new URL(url);if(parsed.protocol!=='file:'||parsed.host)return deny('nonlocal URL');return decodeURIComponent(parsed.pathname)},
   readFileSync(file,encoding){if(normalize(file)!=='/repo/kernel/fixtures/identity-v1.json'||encoding!=='utf8')return deny('undeclared read');return input.fixture},
   writeFileSync(file,value){if(normalize(file)!==target||typeof value!=='string'||value.length>128*1024)return deny('undeclared write');writes.push({path:normalize(file),text:value})},
  };
  Object.defineProperty(globalThis,'__displayOracle',{value:api,writable:false,configurable:false});
  console.log=(...values)=>logs.push(['log',values.join(' ')]);console.error=(...values)=>logs.push(['error',values.join(' ')]);
  let status=0;
  try{await import(make(new NativeBlob([input.program],{type:'text/javascript'})))}catch(error){if(error instanceof NativeExit)status=error.code;else throw Error('unexpected original generator exception: '+String(error.message??error))}
  if(denied.length)throw Error('sticky generator capability denial');
  __homeSend({ok:true,denied,status,writes,logs,points,categories:categories.length,records,classification:'all actual native property tests match complete official Unicode17 data'});
 }
}catch(error){__homeSend({ok:false,denied,error:String(error.message??error),points,mismatch})}
