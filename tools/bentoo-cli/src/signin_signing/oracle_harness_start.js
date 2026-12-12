import config from './data.mjs';
import {fs,path,TestBuffer as Buffer,OracleDate as Date,oracleProcess as process} from './adapter.mjs';
let checks=0,failures=0;
const ok=(c,m)=>{checks++;if(!c)failures++;console.log(`  ${c?'ok  ':'FAIL'}  ${m}`)};
const section=m=>console.log(`=== ${m}`);
const outputFiles=['/fixture/site/releases/id-signin/served.json','/fixture/home-genuine.json','/fixture/z.json'];
const outputDirectories=[...new Set(outputFiles.map(p=>p.slice(0,p.lastIndexOf('/'))))];
const state={...config,dirs:{},args:[],at:'2026-12-03T00:00:00.000Z',files:{...config.files},writes:{},denied:[],reads:[],stdout:'',outputFiles,outputDirectories,moduleUrls:{}};
globalThis.__homeSigningOracle=state;
const programs=config.programs,blobs={};
for(const[name,text]of Object.entries(programs))blobs[name]=URL.createObjectURL(new Blob([text],{type:'text/javascript'}));
state.gateUrl=blobs.gate;
state.moduleUrls={'/original/scripts/lib/signin-served.mjs':blobs.library,'/original/scripts/lib/home-web-served.mjs':blobs.home,'/original/server/signin/local.mjs':blobs.local,'/original/server/signin/src/worker.js':blobs.worker};
const J=await import(blobs.judge),C=await import(blobs.configuration);
const ROOT='/original',work='/fixture',build='/fixture/home-build',throwaway='/fixture/throwaway.json',fakeRelease='/fixture/fake-release.json',pubForJudge=config.public;
const list1=config.homeList,lib=config.homeRelease.origins['https://home.bento.page'];
const sha=b=>{const k=btoa(Array.from(typeof b==='string'?Buffer.from(b):b,c=>String.fromCharCode(c)).join(''));if(!Object.hasOwn(config.digests,k)){state.denied.push('unknown SHA input');throw Error('unknown SHA input')}return config.digests[k]};
// Independently validate every synchronous crypto/hash provider vector before
// letting the original Node modules consume it. These are real WebCrypto calls.
for(const[b64,expected]of Object.entries(config.digests)){const bytes=Uint8Array.from(atob(b64),c=>c.charCodeAt(0)),actual=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',bytes)),b=>b.toString(16).padStart(2,'0')).join('');ok(actual===expected,'native SHA vector matches independent WebCrypto')}
for(const v of config.verifies){const[kty,crv,x,y]=JSON.parse(v.key);const key=await crypto.subtle.importKey('jwk',{kty,crv,x,y},{name:'ECDSA',namedCurve:'P-256'},false,['verify']);const actual=await crypto.subtle.verify({name:'ECDSA',hash:'SHA-256'},key,Uint8Array.from(atob(v.sig),c=>c.charCodeAt(0)),new TextEncoder().encode(v.payload));ok(actual===v.ok,'native verification vector matches independent WebCrypto')}
for(const c of config.cases.filter(c=>c.kind==='signin')){
  Object.assign(state,{files:{...c.before},args:c.args,at:c.at,writes:{},denied:[],reads:[],stdout:'',exitToken:{},exitCode:0});
  const entry=URL.createObjectURL(new Blob([programs.signer],{type:'text/javascript'}));
  try{await import(entry)}catch(e){if(e!==state.exitToken){state.exitCode=1;state.error=String(e)}}finally{URL.revokeObjectURL(entry)}
  ok(state.denied.length===0,`whole original signer declares all IO: ${state.denied}`);
  ok(state.exitCode===c.response.status,`whole original signer exit ${state.exitCode} equals native ${c.response.status}: ${state.error??''}`);
  if(c.write){const b=state.writes[c.write.path];ok(!!b&&new TextDecoder('utf-8',{ignoreBOM:true}).decode(Uint8Array.from(b))===c.write.text,'whole original signer writes exact native envelope');ok(Object.keys(state.writes).length===1,'no unlisted original output write');const p=await J.verifyServed(c.write.text,pubForJudge,J.SIGNIN_TYPE);ok(p.type===J.SIGNIN_TYPE,'actual extension verifies native signature and complete schema')}else ok(Object.keys(state.writes).length===0,'original refusal writes nothing');
}
Object.assign(state,{files:{...config.files},args:[],at:'2026-12-03T00:00:00.000Z',writes:{},denied:[],reads:[]});
let calls=0;
function spawnSync(command,args,options){const c=config.cases[calls++],name=c?.kind==='signin'?'/original/scripts/sign-signin-served.mjs':'/original/scripts/sign-home-web-served.mjs';if(command!=='native'||!c||args[0]!==name||JSON.stringify(args.slice(1))!==JSON.stringify(c.args)||options?.encoding!=='utf8'){state.denied.push('unadmitted original process request');throw Error('original/native request mismatch')}if(c.write)state.files[c.write.path]=Array.from(new TextEncoder().encode(c.write.text));return c.response}
Object.defineProperty(process,'execPath',{value:'native'});
const runS=(...a)=>spawnSync(process.execPath,['/original/scripts/sign-home-web-served.mjs',...a],{encoding:'utf8'});
const kp=await crypto.subtle.generateKey({name:'ECDSA',namedCurve:'P-256'},true,['sign','verify']);
const pub=await crypto.subtle.exportKey('jwk',kp.publicKey),K={kp,jwk:{kty:pub.kty,crv:pub.crv,x:pub.x,y:pub.y}};
const sign=async(p,k=K)=>{const payload=JSON.stringify(p);const s=await crypto.subtle.sign({name:'ECDSA',hash:'SHA-256'},k.kp.privateKey,new TextEncoder().encode(payload));return JSON.stringify({payload,sig:Buffer.from(s).toString('base64')})};
