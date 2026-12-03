import config from './data.mjs';
import {fs,path,OracleDate as Date} from './adapter.mjs';
import {signPayload,envelopeJson,verifyEnvelope} from './scripts/sign-payload.mjs';
const s=globalThis.__homeSigningOracle={...config,files:{...config.files},denied:[],writes:{},reads:[]};
const work='/fixture';
let checks=0,failures=0,quiet=false,n=0;
const ok=(c,m)=>{checks++;if(!c)failures++;if(!quiet)console.log(`  ${c?'ok  ':'FAIL'}  ${m}`)};
// Only the two original rows' signed temporary status writes are admitted, and
// they must equal the exact bytes actually consumed by native signing above.
fs.writeFileSync=(p,text)=>{if(!['/fixture/prev.json','/fixture/prev-evil.json'].includes(p)||new TextDecoder().decode(Uint8Array.from(s.files[p]))!==text){s.denied.push('original-row write changed');throw Error('unknown row write')}s.writes[p]=text};
function sign(args,key=KEY){const c=config.cases[n++];if(!c||JSON.stringify(args)!==JSON.stringify(c.args)||key!==c.key){s.denied.push('native request mismatch');throw Error('row/native request mismatch')}return c.response}
const pubOf=(f)=>JSON.parse(fs.readFileSync(f,'utf8')).public;
const payloadOf=(r,key=KEY)=>{try{return verifyEnvelope(r.out,pubOf(key))}catch{return null}};
const refused=(r)=>r.status===2&&r.out===null;
