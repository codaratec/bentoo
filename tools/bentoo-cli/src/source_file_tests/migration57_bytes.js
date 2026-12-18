// SPDX-License-Identifier: MIT
// Closed byte-compare Buffer bridge for four whole-source-pinned xlsx rigs.
// Buffer.from(bytes) copies into a frozen Uint8Array carrying reviewed toString
// and equals methods; Buffer.from(text,'base64') decodes canonical padded
// standard base64. equals admits only two buffers this capability created and
// compares them byte for byte. Each distinct byte string crosses the audit
// channel once, and a toString or equals event names the byte string each
// operand holds at that moment; Rust requires the one audited at creation, so
// a buffer that changed in between fails the run. This is not the general
// Node Buffer API; every input, output and comparison is audited and
// independently re-checked by Rust.
(()=>{
  const audit=__bentooSourceFileAudit,key=__AUDIT_KEY__,limit=__LIMIT__,admitsEquals=__EQUALS__;
  const refuse=__bentooUnsupportedAssert,apply=Reflect.apply;
  const byteLength=Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,'byteLength').get;
  const Bytes=Uint8Array,copy=Bytes.prototype.set,freeze=Object.freeze;
  const typedPrototype=Object.getPrototypeOf(Bytes.prototype);
  const viewTag=Object.getOwnPropertyDescriptor(typedPrototype,Symbol.toStringTag).get;
  const viewLength=Object.getOwnPropertyDescriptor(typedPrototype,'byteLength').get;
  const viewOffset=Object.getOwnPropertyDescriptor(typedPrototype,'byteOffset').get;
  const viewBuffer=Object.getOwnPropertyDescriptor(typedPrototype,'buffer').get;
  const canonical=/^[A-Za-z0-9+/]*={0,2}$/;
  const decoder=new TextDecoder('utf-8',{fatal:false});
  const table=new Int16Array(128).fill(-1);
  const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  for(let at=0;at<64;at++)table[alphabet.charCodeAt(at)]=at;
  const deny=()=>refuse('closed byte-compare Buffer capability refuses unknown operations');
  const hex=(bytes)=>{let out='';const digits='0123456789abcdef';for(let at=0;at<bytes.length;at++)out+=digits[bytes[at]>>>4]+digits[bytes[at]&15];return out;};
  const encode=(bytes)=>{
    let text='';
    for(let at=0;at<bytes.length;at+=3){
      const remaining=bytes.length-at;
      const word=(bytes[at]<<16)|((remaining>1?bytes[at+1]:0)<<8)|(remaining>2?bytes[at+2]:0);
      text+=alphabet[(word>>>18)&63]+alphabet[(word>>>12)&63];
      text+=remaining>1?alphabet[(word>>>6)&63]:'=';
      text+=remaining>2?alphabet[word&63]:'=';
    }
    return text;
  };
  const decode=(text)=>{
    if(text.length%4!==0||!canonical.test(text))return null;
    const padding=text.endsWith('==')?2:text.endsWith('=')?1:0;
    const body=text.length-padding;
    const out=new Bytes((text.length/4)*3-padding);
    let buffer=0,bits=0,at=0;
    for(let i=0;i<body;i++){
      const value=table[text.charCodeAt(i)];
      if(value<0)return null;
      buffer=(buffer<<6)|value;bits+=6;
      if(bits>=8){bits-=8;out[at++]=(buffer>>>bits)&0xff;}
    }
    if(bits>0&&(buffer&((1<<bits)-1))!==0)return null; // canonical trailing bits only
    return out;
  };
  // A created buffer cannot change, so its byte string is audited once.
  const created=new Map(),contents=new Map(),owned=new WeakSet(),identities=new WeakMap();
  let identity=0;
  const content=(bytes)=>{
    const text=hex(bytes),known=contents.get(text);
    if(known!==undefined)return known;
    const index=contents.size+1;
    contents.set(text,index);
    audit(key,{op:'buffer-content',content:index,bytes:bytes.length,hex:text});
    return index;
  };
  const from=function(value,encoding){
    if(this!==capability)return deny();
    let bytes,source;
    if(arguments.length===2&&encoding==='base64'){
      bytes=decode(value);
      if(!bytes||bytes.length>limit)return deny();
      source='base64-text';
    }else if(arguments.length===1){
      let length,offset,backing;
      try{
        if(apply(viewTag,value,[])!=='Uint8Array')return deny();
        length=apply(viewLength,value,[]);offset=apply(viewOffset,value,[]);backing=apply(viewBuffer,value,[]);
        apply(byteLength,backing,[]); // SharedArrayBuffer backing is outside this profile.
      }catch{return deny();}
      if(length>limit)return deny();
      bytes=new Bytes(length);
      apply(copy,bytes,[new Bytes(backing,offset,length)]);
      source='bytes';
    }else return deny();
    const id=++identity,index=content(bytes);
    const frozen=new Bytes(bytes.length);
    if(frozen.length)apply(copy,frozen,[bytes]);
    const toString=function(encoding){
      if(arguments.length>1||this!==frozen)return deny();
      let output,name;
      if(arguments.length===0||encoding===undefined||encoding==='utf8'||encoding==='utf-8'){
        output=decoder.decode(frozen);name='utf8';
      }else if(encoding==='base64'){
        output=encode(frozen);name='base64';
      }else return deny();
      audit(key,{op:'buffer-tostring',id,encoding:name,output,content:content(frozen)});
      return output;
    };
    const equals=function(other){
      if(arguments.length!==1||this!==frozen||!admitsEquals||!owned.has(other))return deny();
      // Name the byte string each side holds now; Rust requires the one
      // audited at creation.
      const left=content(frozen),right=content(other);
      let equal=frozen.length===other.length;
      for(let at=0;equal&&at<frozen.length;at++)equal=frozen[at]===other[at];
      audit(key,{op:'buffer-equals',id,other:identities.get(other),equal,left,right});
      return equal;
    };
    Object.defineProperty(frozen,'toString',{value:toString,writable:false,enumerable:false,configurable:false});
    Object.defineProperty(frozen,'equals',{value:equals,writable:false,enumerable:false,configurable:false});
    apply(freeze,frozen,[]); // the elements too: a created buffer never changes
    created.set(id,index);
    owned.add(frozen);
    identities.set(frozen,id);
    if(source==='base64-text')audit(key,{op:'buffer-from',id,source,input:value,content:index});
    else audit(key,{op:'buffer-from',id,source,content:index});
    return frozen;
  };
  const target=function(){return deny();};
  const capability=new Proxy(target,{
    get(_target,name){return name==='from'?from:deny();},apply:deny,construct:deny,
    set:deny,defineProperty:deny,deleteProperty:deny,setPrototypeOf:deny,
    getPrototypeOf:deny,ownKeys:deny,getOwnPropertyDescriptor:deny,has:deny,
    isExtensible:deny,preventExtensions:deny,
  });
  Object.defineProperty(globalThis,'Buffer',{value:capability,writable:false,configurable:false});
})();
