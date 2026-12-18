// SPDX-License-Identifier: MIT
// Test-only oracle. The complete original pack generator runs on a finite
// virtual filesystem: two directory listings, the package manifest and the
// catalog modules it imports are supplied as data, and its writes are
// recorded, never written. No Node process, real filesystem or network.
const make=URL.createObjectURL.bind(URL),NativeBlob=Blob,denied=[],writes=[],logs=[];
const deny=name=>{denied.push(name);throw Error('i18n pack oracle refused '+name)};
for(const name of ['fetch','importScripts','close','setTimeout','setInterval'])Object.defineProperty(globalThis,name,{value:()=>deny(name),writable:false,configurable:false});
for(const name of ['WebSocket','XMLHttpRequest','WebTransport','EventSource','Worker'])Object.defineProperty(globalThis,name,{value:class{constructor(){deny(name)}},writable:false,configurable:false});
try{
 const normalize=raw=>{if(typeof raw!=='string'||raw.includes('\\')||raw.includes('\0'))return deny('path shape');const parts=[];for(const part of raw.split('/')){if(!part||part==='.')continue;if(part==='..'){if(!parts.length)return deny('path escape');parts.pop()}else parts.push(part)}return'/'+parts.join('/')};
 const join=(...parts)=>normalize(parts.filter(Boolean).join('/'));
 const dirname=raw=>{const path=normalize(raw);return path.slice(0,path.lastIndexOf('/'))||'/'};
 const own=(object,key)=>Object.prototype.hasOwnProperty.call(object,key);
 class NativeExit{constructor(code){this.code=code}}
 const CATALOGS='/repo/slides/src/i18n',PACKS=CATALOGS+'/packs',OUT='/w/packs';
 const api={process:Object.freeze({argv:Object.freeze(['node','/repo/scripts/build-i18n.mjs','--packs',OUT]),exit(code){if(!Number.isInteger(code))return deny('exit shape');throw new NativeExit(code)}}),join,dirname,
  fileURLToPath(url){const parsed=new URL(url);if(parsed.protocol!=='file:'||parsed.host)return deny('nonlocal URL');return decodeURIComponent(parsed.pathname)},
  pathToFileURL(file){file=normalize(file);if(!own(input.modules,file))return deny('undeclared module '+file);return{href:make(new NativeBlob([input.modules[file]],{type:'text/javascript'}))}},
  readdirSync(dir){dir=normalize(dir);if(!own(input.listing,dir))return deny('undeclared listing '+dir);return[...input.listing[dir]]},
  existsSync(file){file=normalize(file);if(file!==PACKS)return deny('undeclared existence check '+file);return true},
  readFileSync(file,encoding){if(normalize(file)!=='/repo/slides/package.json'||encoding!=='utf8')return deny('undeclared read '+file);return input.package},
  mkdirSync(dir,options){if(normalize(dir)!==OUT||options?.recursive!==true)return deny('undeclared directory '+dir)},
  writeFileSync(file,value){file=normalize(file);if(!file.startsWith(OUT+'/')||file.includes('/',OUT.length+1)||typeof value!=='string'||value.length>4*1024*1024)return deny('undeclared write '+file);writes.push({path:file,text:value})},
 };
 Object.defineProperty(globalThis,'__i18nOracle',{value:api,writable:false,configurable:false});
 console.log=(...values)=>logs.push(['log',values.join(' ')]);console.error=(...values)=>logs.push(['error',values.join(' ')]);
 let status=null;
 try{await import(make(new NativeBlob([input.program],{type:'text/javascript'})))}catch(error){if(error instanceof NativeExit)status=error.code;else throw Error('unexpected original generator exception: '+String(error.message??error))}
 // A denial the program caught is still a denial: the run is not a pass.
 if(denied.length)throw Error('sticky generator capability denial: '+denied.join(', '));
 if(status===null)throw Error('the original generator did not exit');
 __homeSend({ok:true,denied,status,writes,logs});
 }catch(error){__homeSend({ok:false,denied,writes,logs,error:String(error.message??error)})}
