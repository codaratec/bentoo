// SPDX-License-Identifier: MIT
// Closed base64 Buffer bridge for whole-source-pinned byte rigs.
// Buffer.from(bytes|arrayBuffer) copies into a Uint8Array carrying a reviewed
// toString; Buffer.from(text,'base64'|'base64url'|'hex') decodes canonical
// base64, unpadded URL-safe base64 or hex. This is not the general Node Buffer
// API, the UTF-8 capability, or the signature-byte profile; every input and
// output is audited and independently re-checked by Rust.
(()=>{
  const audit=__bentooSourceFileAudit,key=__AUDIT_KEY__,limit=__LIMIT__;
  const refuse=__bentooUnsupportedAssert,apply=Reflect.apply;
  const byteLength=Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,'byteLength').get;
  const arrayTag=Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,Symbol.toStringTag).value;
  const objectTag=Object.prototype.toString;
  const Bytes=Uint8Array,copy=Bytes.prototype.set;
  const typedPrototype=Object.getPrototypeOf(Bytes.prototype);
  const viewTag=Object.getOwnPropertyDescriptor(typedPrototype,Symbol.toStringTag).get;
  const viewLength=Object.getOwnPropertyDescriptor(typedPrototype,'byteLength').get;
  const viewOffset=Object.getOwnPropertyDescriptor(typedPrototype,'byteOffset').get;
  const viewBuffer=Object.getOwnPropertyDescriptor(typedPrototype,'buffer').get;
  const decoder=new TextDecoder('utf-8',{fatal:false});
  const canonical=/^[A-Za-z0-9+/]*={0,2}$/;
  const table=new Int16Array(128).fill(-1);
  const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  for(let at=0;at<64;at++)table[alphabet.charCodeAt(at)]=at;
  const urlAlphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
  const urlTable=new Int16Array(128).fill(-1);
  for(let at=0;at<64;at++)urlTable[urlAlphabet.charCodeAt(at)]=at;
  const deny=()=>refuse('closed base64/hex Buffer capability refuses unknown operations');
  const hexDecode=(text)=>{
    if(text.length%2!==0||!/^[0-9a-fA-F]*$/.test(text))return null;
    const out=new Bytes(text.length/2);
    for(let at=0;at<out.length;at++)out[at]=parseInt(text.slice(at*2,at*2+2),16);
    return out;
  };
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
  const encodeUrl=(bytes)=>{
    let text='';
    for(let at=0;at<bytes.length;at+=3){
      const remaining=bytes.length-at;
      const word=(bytes[at]<<16)|((remaining>1?bytes[at+1]:0)<<8)|(remaining>2?bytes[at+2]:0);
      text+=urlAlphabet[(word>>>18)&63]+urlAlphabet[(word>>>12)&63];
      if(remaining>1)text+=urlAlphabet[(word>>>6)&63];
      if(remaining>2)text+=urlAlphabet[word&63];
    }
    return text;
  };
  const decodeUrl=(text)=>{
    if(text.length%4===1)return null;
    const out=new Bytes(Math.floor(text.length*3/4));
    let buffer=0,bits=0,at=0;
    for(let i=0;i<text.length;i++){
      const code=text.charCodeAt(i);
      const value=code<128?urlTable[code]:-1;
      if(value<0)return null;
      buffer=(buffer<<6)|value;bits+=6;
      if(bits>=8){bits-=8;out[at++]=(buffer>>>bits)&0xff;}
    }
    if(bits>0&&(buffer&((1<<bits)-1))!==0)return null;
    return out;
  };
  const created=new Map();
  const ID=Symbol('bentooBufferId');
  let identity=0;
  const from=function(value,encoding){
    if(this!==capability)return deny();
    let bytes,source,input;
    if(arguments.length===2&&encoding==='base64'){
      bytes=decode(value);
      if(!bytes||bytes.length>limit)return deny();
      source='base64-text';input=value;
    }else if(arguments.length===2&&encoding==='base64url'){
      bytes=decodeUrl(value);
      if(!bytes||bytes.length>limit)return deny();
      source='base64url-text';input=value;
    }else if(arguments.length===2&&encoding==='hex'){
      bytes=hexDecode(value);
      if(!bytes||bytes.length>limit)return deny();
      source='hex-text';input=value.toLowerCase();
    }else if(arguments.length===1){
      let length,offset=0,backing;
      try{
        if(arrayTag==='ArrayBuffer'&&apply(objectTag,value,[])==='[object ArrayBuffer]'){
          length=apply(byteLength,value,[]);backing=value;source='arraybuffer';
        }else if(apply(objectTag,value,[])==='[object Uint8Array]'&&apply(viewTag,value,[])==='Uint8Array'){
          length=apply(viewLength,value,[]);offset=apply(viewOffset,value,[]);backing=apply(viewBuffer,value,[]);
          apply(byteLength,backing,[]); // SharedArrayBuffer backing is outside this profile.
          source='bytes';
        }else return deny();
      }catch{return deny();}
      if(length>limit)return deny();
      bytes=new Bytes(length);
      apply(copy,bytes,[new Bytes(backing,offset,length)]);
      input=hex(bytes);
    }else return deny();
    const id=++identity;
    const toString=function(encoding){
      if(arguments.length>1||this!==frozen)return deny();
      let output,name;
      if(arguments.length===0||encoding===undefined||encoding==='utf8'||encoding==='utf-8'){
        output=decoder.decode(frozen);name='utf8';
      }else if(encoding==='base64'){
        output=encode(frozen);name='base64';
      }else if(encoding==='base64url'){
        output=encodeUrl(frozen);name='base64url';
      }else if(encoding==='hex'){
        output=hex(frozen);name='hex';
      }else return deny();
      audit(key,{op:'buffer-tostring',id,encoding:name,bytes:frozen.length,input_hex:hex(frozen),output});
      return output;
    };
    const equals=function(other){
      if(arguments.length!==1||this!==frozen)return deny();
      const otherId=other&&typeof other==='object'?other[ID]:undefined;
      const right=created.get(otherId);
      if(right===undefined)return deny();
      const left=created.get(id);
      const result=left===right;
      audit(key,{op:'buffer-equals',id,other_id:otherId,left_hex:left,right_hex:right,result});
      return result;
    };
    const frozen=new Bytes(bytes.length);
    if(frozen.length)apply(copy,frozen,[bytes]);
    Object.defineProperty(frozen,'toString',{value:toString,writable:false,enumerable:false,configurable:false});
    Object.defineProperty(frozen,'equals',{value:equals,writable:false,enumerable:false,configurable:false});
    Object.defineProperty(frozen,ID,{value:id,writable:false,enumerable:false,configurable:false});
    created.set(id,hex(frozen));
    audit(key,{op:'buffer-from',id,source,input,bytes:frozen.length,output_hex:hex(frozen)});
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
