// SPDX-License-Identifier: AGPL-3.0-only
// Closed, test-owned FileHandle boundary for the unchanged logkeys main.
const files=new Map(),captures=[],events=[];
if(__lkInput.taken)files.set('/owned/logkeys.json','owned existing sentinel');
const fail=name=>__dvDeny('logkeys original fs '+name);
export async function open(path,flags,mode){
 if(arguments.length!==3||flags!=='wx'||mode!==0o600||!['/owned/logkeys.json','/owned/other.json'].includes(path))return fail('open path/flags/mode');
 events.push({op:'open',path,flags,mode});
 if(__lkInput.taken||__lkInput.unwritable||files.has(path))throw Object.assign(Error('owned fixture refusal'),{code:__lkInput.unwritable?'EACCES':'EEXIST'});
 let written=false,closed=false;
 const target=Object.freeze({async writeFile(text){if(arguments.length!==1||this!==handle||written||closed||typeof text!=='string'||text.length>65536)return fail('writeFile');written=true;files.set(path,text);captures.push({path,text,mode});events.push({op:'writeFile',path})},async close(){if(arguments.length!==0||this!==handle||closed||!written)return fail('close');closed=true;events.push({op:'close',path})}});
 const handle=new Proxy(target,{get(target,key){if(key==='then')return undefined;return key==='writeFile'||key==='close'?target[key]:fail('handle member')},set(){return fail('handle write')},has(){return fail('handle has')},ownKeys(){return fail('handle keys')},getOwnPropertyDescriptor(){return fail('handle descriptor')},getPrototypeOf(){return fail('handle prototype')}});
 return handle;
}
export const api=Object.freeze({result:()=>({captures,events,files:Object.fromEntries(files)}),rejectUnknown:()=>open('/outside','wx',0o600)});
