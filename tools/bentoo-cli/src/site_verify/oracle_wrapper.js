import * as real from '../original/verify-site.mjs';
import {fixtureFetch,snapshot,cases,comparisons,plans,anchors} from '../host/io.js';
export function urlPlan(files){const result=real.urlPlan(files);plans.push({files,result});return result}
export function releaseJwk(src){const result=real.releaseJwk(src);anchors.push({src:src??null,result});return result}
export function compareResponses(a,b,o){const result=real.compareResponses(a,b,o);comparisons.push({a,b,options:o,result});return result}
export async function verifySite(o){
 const local=snapshot(o.tree),network={};
 const fetchImpl=async(u,args)=>{const r=await fixtureFetch(u,args);network[u]={status:r.status,headers:Object.fromEntries(r.headers),body:Array.from(new Uint8Array(await r.clone().arrayBuffer()))};return r};
 const result=await real.verifySite({...o,fetchImpl});
 cases.push({files:local,base:o.base,candidate:o.candidate??null,preview:o.preview??false,allow:(o.allow??[]).map(r=>r.source),jwk:o.jwk,network,result});return result;
}

