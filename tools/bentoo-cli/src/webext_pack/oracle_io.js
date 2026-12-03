// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
const denied=[],recordDenied=Array.prototype.push.bind(denied),writes=new Map(),reads=[];let capture=null,allocated=0;
const deny=message=>{recordDenied(message);throw Error('extension oracle capability refused: '+message)};
for(const name of ['fetch','importScripts'])Object.defineProperty(self,name,{value:()=>deny(name)});
for(const name of ['WebSocket','Worker','XMLHttpRequest','EventSource','WebTransport'])Object.defineProperty(self,name,{value:class{constructor(){deny(name)}}});
const encoder=new TextEncoder(),decoder=new TextDecoder('utf-8',{fatal:true}),U8=Uint8Array;
const bufferProto=Object.create(U8.prototype),wrap=b=>{Object.setPrototypeOf(b,bufferProto);return b};
const allocate=n=>{if(!Number.isSafeInteger(n)||n<0||n>128*1024*1024||(allocated+=n)>256*1024*1024)return deny('buffer budget');return wrap(new U8(n))};
const bound=(b,o,n)=>{if(!Number.isInteger(o)||o<0||o+n>b.length)throw RangeError('Attempt to access memory outside buffer bounds')};
Object.defineProperties(bufferProto,{
 subarray:{value:function(a,b){return wrap(U8.prototype.subarray.call(this,a,b))}},
 readUInt32BE:{value:function(o){bound(this,o,4);return(this[o]*0x1000000+(this[o+1]<<16)+(this[o+2]<<8)+this[o+3])>>>0}},
 writeUInt32LE:{value:function(n,o){bound(this,o,4);if(!Number.isInteger(n)||n<0||n>0xffffffff)throw RangeError('uint32 out of range');for(let i=0;i<4;i++)this[o+i]=(n>>>(8*i))&255;return o+4}},
 writeUInt16LE:{value:function(n,o){bound(this,o,2);if(!Number.isInteger(n)||n<0||n>65535)throw RangeError('uint16 out of range');this[o]=n&255;this[o+1]=(n>>>8)&255;return o+2}},
});
const Buffer={alloc:allocate,from:(v,encoding)=>{if(encoding!==undefined&&encoding!=='utf8')return deny('Buffer encoding');const bytes=typeof v==='string'?encoder.encode(v):new U8(v),out=allocate(bytes.length);out.set(bytes);return out},concat:parts=>{const n=parts.reduce((n,b)=>n+b.length,0),out=allocate(n);let p=0;for(const b of parts){out.set(b,p);p+=b.length}return out}};
const normalize=(...parts)=>{const stack=[];for(const p of parts.join('/').split('/')){if(p==='..')stack.pop();else if(p&&p!=='.')stack.push(p)}return'/'+stack.join('/')};
const join=normalize,dirname=p=>p.slice(0,p.lastIndexOf('/')),relative=(from,to)=>to.startsWith(from+'/')?to.slice(from.length+1):deny('path.relative outside root'),fileURLToPath=()=>'/repo/scripts/pack-webext.mjs';
const sourcePath=p=>{const base='/repo/home/webext';if(p===base)return'';if(!p.startsWith(base+'/'))return deny('read/stat outside extension tree');return p.slice(base.length+1)};
const readdirSync=p=>{const rel=sourcePath(p),prefix=rel?rel+'/':'',names=new Set();for(const name of input.all){if(name.startsWith(prefix)){const rest=name.slice(prefix.length);if(rest)names.add(rest.split('/')[0])}}return[...names]};
const statSync=p=>{const rel=sourcePath(p);if(!input.all.includes(rel)&&!input.all.some(n=>n.startsWith(rel+'/'))&&rel!=='')throw Error('ENOENT');return{isDirectory:()=>rel===''||input.all.some(n=>n.startsWith(rel+'/'))}};
const readFileSync=(p,encoding)=>{const rel=sourcePath(p);reads.push(rel);if(!Object.hasOwn(input.files,rel))throw Error('ENOENT: input missing');const b=Buffer.from(input.files[rel]);if(encoding===undefined)return b;if(encoding!=='utf8')return deny('read encoding');return decoder.decode(b)};
const writeFileSync=(p,value)=>{if(!p.startsWith('/repo/dist/'))return deny('output outside private virtual dist');writes.set(p,Buffer.from(value))};
const mkdirSync=(p,options)=>{if(p!=='/repo/dist'||options?.recursive!==true)return deny('mkdir options/path')};
const base64=b=>{let s='';for(let i=0;i<b.length;i+=8192)s+=String.fromCharCode(...b.subarray(i,i+8192));return btoa(s)};
const unbase64=s=>Buffer.from(U8.from(atob(s),c=>c.charCodeAt(0)));
const deflateRawSync=(b,options)=>{if(options?.level!==9||Object.keys(options).length!==1)return deny('compression recipe');const key=base64(b);if(!Object.hasOwn(input.compressed,key))return deny('undeclared compression input');return unbase64(input.compressed[key])};
const crc32=b=>{let crc=0xffffffff;for(const byte of b){crc^=byte;for(let i=0;i<8;i++)crc=(crc>>>1)^((crc&1)?0xedb88320:0)}return(crc^0xffffffff)>>>0};
const createHash=algorithm=>{if(algorithm!=='sha256')return deny('hash algorithm');let b=null;const hash={update:value=>{if(b!==null)return deny('second hash update');b=Buffer.from(value);return hash},digest:format=>{if(format!=='hex')return deny('hash format');const key=base64(b);if(!Object.hasOwn(input.hashes,key))return deny('unknown whole-archive SHA input');return input.hashes[key]}};return hash};
class NativeExit extends Error{constructor(code){super('native original exit');this.code=code}}
const process={argv:['native','/repo/scripts/pack-webext.mjs',...(input.check?['--check']:[])],exit:code=>{throw new NativeExit(code)}};
const console={log:()=>{},error:()=>{}};
