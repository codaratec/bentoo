// Only the extra finite primitives needed by the COMPLETE original sign-in
// modules. All actual native file effects happened before this source oracle.
export class TestBuffer extends OracleBuffer {static from(v,e){return super.from(v instanceof ArrayBuffer?new Uint8Array(v):v,e)}}
const originalJoin=path.join;
path.join=(...parts)=>{const p=originalJoin(...parts);return globalThis.__homeSigningOracle?.moduleUrls?.[p]??p};
// The unchanged rig imports worker.js directly, while the unchanged writer
// wraps the SAME logical module in pathToFileURL first. Both tokens designate
// exactly this one already admitted source; no arbitrary blob/URL is accepted.
export const pathToFileURL=(p)=>{if(typeof p!=='string')return fail('module path type');if(p==='source.mjs')return{href:'file:///unused-entry.mjs'};const urls=state().moduleUrls,worker=urls['/original/server/signin/src/worker.js'];const href=p===worker?worker:urls[p];if(typeof href!=='string')return fail(`module ${p}`);return{href}};
export const readFile=async(p)=>fs.readFileSync(p);
export const createServer=()=>fail('a server is not needed by offline sign-in description');
fs.mkdirSync=(p,options)=>{p=normalize(p);if(!state().outputDirectories.includes(p)||options?.recursive!==true)return fail(`mkdir ${p}`)};
fs.writeFileSync=(p,value)=>{p=normalize(p);if(!state().outputFiles.includes(p))return fail(`write ${p}`);const bytes=typeof value==='string'?TestBuffer.from(value):value;state().writes[p]=Array.from(bytes)};
const realRead=fs.readFileSync;
fs.readFileSync=(p,encoding)=>realRead(p,encoding);
