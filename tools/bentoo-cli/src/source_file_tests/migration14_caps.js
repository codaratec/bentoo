// SPDX-License-Identifier: MIT
// Opt-in default namespace over the EXISTING three bounded read operations.
// This code shares the core module's private sticky denial sink. It neither
// exports that sink nor adds a filesystem operation, path or write capability.
const __bentooFsRecord=Object.freeze(Object.assign(Object.create(null),{
  readFileSync, existsSync, readdirSync
}));
export const readonlyFsDefault=new Proxy(__bentooFsRecord,{
  get(target,key){if(key!=='readFileSync'&&key!=='existsSync'&&key!=='readdirSync')return deny();return target[key]},
  has(target,key){if(key!=='readFileSync'&&key!=='existsSync'&&key!=='readdirSync')return deny();return true},
  set:deny,defineProperty:deny,deleteProperty:deny,setPrototypeOf:deny,
  getPrototypeOf:deny,getOwnPropertyDescriptor:deny,ownKeys:deny,
  isExtensible:deny,preventExtensions:deny
});
