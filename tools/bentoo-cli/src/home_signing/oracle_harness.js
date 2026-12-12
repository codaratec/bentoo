import config from './data.mjs';
import * as limited from './adapter.mjs';
const {subtle}=crypto;
let checks=0, failures=0;
const ok=(yes,message)=>{checks++;if(!yes){failures++;console.error(message)}};
const gateUrl=URL.createObjectURL(new Blob([config.gate],{type:'text/javascript'}));
const consumerUrl=URL.createObjectURL(new Blob([config.consumer],{type:'text/javascript'}));
const reader=await import(consumerUrl);
for(const c of config.cases){
  const s=globalThis.__homeSigningOracle={...config,...c,files:{...config.files,...c.files},dirs:{...config.dirs,...c.dirs},gateUrl,denied:[],reads:[],writes:{},stdout:'',exitToken:{},exitCode:0};
  const url=URL.createObjectURL(new Blob([c.kind==='status'?config.status:config.served],{type:'text/javascript'}));
  try{await import(url)}catch(e){if(e!==s.exitToken){s.exitCode=1;s.error=String(e)}}finally{URL.revokeObjectURL(url)}
  ok(s.denied.length===0,`${c.name}: unknown capability ${s.denied}`);
  ok(s.exitCode===c.expected.status,`${c.name}: exit ${s.exitCode} expected ${c.expected.status} (${s.error})`);
  if(c.expected.status===0){
    const out=s.writes['/output/envelope.json'];
    const actual=out?new TextDecoder("utf-8",{ignoreBOM:true}).decode(Uint8Array.from(out)):s.stdout;
    ok(actual===c.expected.envelope,`${c.name}: exact JSON/P1363 envelope differs`);
    const e=JSON.parse(actual);const key=await subtle.importKey('jwk',c.public,{name:'ECDSA',namedCurve:'P-256'},false,['verify']);
    const sig=Uint8Array.from(atob(e.sig),c=>c.charCodeAt(0)),bytes=new TextEncoder().encode(e.payload);
    ok(await subtle.verify({name:'ECDSA',hash:'SHA-256'},key,sig,bytes),`${c.name}: Chrome independently verifies native signature`);
    const altered=bytes.slice();altered[0]^=1;ok(!(await subtle.verify({name:'ECDSA',hash:'SHA-256'},key,sig,altered)),`${c.name}: altered signed bytes must fail`);
    const wrong=await subtle.importKey('jwk',config.otherPublic,{name:'ECDSA',namedCurve:'P-256'},false,['verify']);
    ok(!(await subtle.verify({name:'ECDSA',hash:'SHA-256'},wrong,sig,bytes)),`${c.name}: independent wrong-key control`);
    if(c.kind==='served'){
      const p=await reader.verifyServed(actual,c.public);
      ok(JSON.stringify(p)===e.payload,`${c.name}: actual extension full schema and signature accept exact writer payload`);
      for(const mutate of [p=>p.type='wrong/type',p=>p.app='app-artifact',p=>p.serial=0,p=>p.releases[0].withdrawn=false,p=>p.releases[0].origins[Object.keys(p.releases[0].origins)[0]].role='signin']){
        const bad=structuredClone(p);mutate(bad);ok(typeof reader.servedProblem(bad)==='string',`${c.name}: actual consumer rejects malformed typed list`);
      }
    }
    for(const [sha,text]of Object.entries(c.expected.scripts)){const b=s.writes[`/output/scripts/${sha}.js`];ok(!!b&&new TextDecoder("utf-8",{ignoreBOM:true}).decode(Uint8Array.from(b))===text,`${c.name}: inline script sidecar ${sha}`)}
    ok(Object.keys(s.writes).length===1+Object.keys(c.expected.scripts).length,`${c.name}: complete sidecar/write set`);
  }else ok(Object.keys(s.writes).length===0&&!s.stdout,`${c.name}: refusal writes nothing`);
}
URL.revokeObjectURL(gateUrl);
URL.revokeObjectURL(consumerUrl);
// Independent negative controls for the finite test-only stdlib boundary.
// Catching an exception must not erase its denial evidence.
for(const attempt of [()=>limited.fs.readFileSync('/unknown/caught','utf8'),()=>limited.fs.writeFileSync('/outside/output','x'),()=>limited.createHash('sha1'),()=>limited.OracleBuffer.from('x','hex'),()=>limited.sign('sha256',new Uint8Array(),{dsaEncoding:'ieee-p1363',key:{private:{d:'unknown'}}})]){
  const s=globalThis.__homeSigningOracle={files:{},dirs:{},denied:[],signatures:[]};let threw=false;try{attempt()}catch{threw=true}
  ok(threw&&s.denied.length===1,'caught unknown capability retains one independent denial');
}
delete globalThis.__homeSigningOracle;
__bentooDone({checks,failures});
