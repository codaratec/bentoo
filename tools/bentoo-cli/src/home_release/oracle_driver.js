// SPDX-License-Identifier: MIT
import * as original from './scripts/home-web-release.mjs';
import {releasePublicKey} from './scripts/sign-payload.mjs';
import {APPS} from './scripts/apps.mjs';
import fs from './fs.mjs';
import path from './path.mjs';
import {initialize,capture,captureAsync,outcome} from './oracle_io.js';
export async function exercise(input){
await initialize(input);
const ROOT='/repo',work='/w/block',FRAME='https://frame.example.org',THROWAWAY='/w/key.json',LOOKS_LIKE_RELEASE='/w/looks.json';
let checks=0,failures=0;const messages=[];
function ok(cond,msg){checks++;if(!cond){failures++;messages.push(msg)}}
const homeWebOptions=x=>capture('options',{args:x.args,site:x.site},()=>original.homeWebOptions(x));
const homeWebKey=x=>capture('key',{keyPath:x.keyPath,dev:x.dev,anchor:x.keyPath?x.releaseKey():null},()=>original.homeWebKey(x));
const publishedHistories=(site,apps,pending=null)=>capture('histories',{site,apps:Object.entries(apps).map(([key,a])=>({key,appId:a.appId,dir:a.dir})),pending},()=>original.publishedHistories(site,apps,pending));
const homeWebBuildArgs=x=>capture('build-args',x,()=>original.homeWebBuildArgs(x));
/* ORIGINAL_HELPER_OPTIONS */
/* ORIGINAL_HELPER_HISTORIES */
for(const c of input.cases){try{
 if(c.op==='options')homeWebOptions({...c.args,opt:(name,fallback)=>{const i=c.args.args.indexOf('--'+name);return i>=0&&c.args.args[i+1]!==undefined?c.args.args[i+1]:fallback}});
 else if(c.op==='key')homeWebKey({...c.args,releaseKey:()=>c.args.anchor});
 else if(c.op==='histories')publishedHistories(c.args.site,c.args.apps,c.args.pending);
 else if(c.op==='build-args')homeWebBuildArgs(c.args);
 else if(c.op==='prepare')capture('prepare',c.args,()=>original.prepareHomeWebOut(c.args));
 else if(c.op==='within')capture('within',c.args,()=>original.within(...c.args));
 else if(c.op==='earlier')capture('earlier',c.args,()=>original.holdsEarlierBuild(c.args));
 else if(c.op==='served-path')capture('served-path',c.args,()=>original.servedListPath(c.args));
 else if(c.op==='served-args')capture('served-args',c.args,()=>original.servedListArgs(c.args));
 else if(c.op==='served-check')capture('served-check',c.args,()=>original.servedListCheck({...c.args,releaseKey:()=>c.args.anchor}));
 else if(c.op==='identity')await captureAsync('identity',c.args,()=>original.identityCheck(c.args));
 else throw Error('unknown fixed oracle case');
}catch{/* Every refusal is recorded, compared independently in Rust below. */}}
return {ok:failures===0,checks,failures,messages,...outcome()};
}
