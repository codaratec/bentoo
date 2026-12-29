// SPDX-License-Identifier: MIT
// Exact-pin closed Buffer bridge for scripts/test-mail-grants.ts only.
// Supports precisely Buffer.from(utf8 text | Uint8Array | ArrayBuffer),
// Buffer.concat([left, right]), .includes(other), and
// .toString()/('hex'|'latin1'|'utf8'). Every byte input, output and boolean
// result is independently re-checked by Rust from canonical lowercase hex.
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
  const encoder=new TextEncoder('utf-8'),decoder=new TextDecoder('utf-8',{fatal:false});
  const deny=()=>refuse('exact-pin mail-grants Buffer capability refuses unknown operations');
  const hex=(bytes)=>{let out='';const digits='0123456789abcdef';for(let at=0;at<bytes.length;at++)out+=digits[bytes[at]>>>4]+digits[bytes[at]&15];return out;};
  const latin1=(bytes)=>{let out='';for(let at=0;at<bytes.length;at++)out+=String.fromCharCode(bytes[at]);return out;};
  const created=new Map();
  const ID=Symbol('bentooGrantsBufferId');
  let identity=0;
  const wrap=(bytes,emit)=>{
    const id=++identity;
    const frozen=new Bytes(bytes.length);
    if(frozen.length)apply(copy,frozen,[bytes]);
    const hexBytes=hex(frozen);
    const toString=function(encoding){
      if(arguments.length>1||this!==frozen)return deny();
      let output,name;
      if(arguments.length===0||encoding===undefined||encoding==='utf8'||encoding==='utf-8'){
        output=decoder.decode(frozen);name='utf8';
      }else if(encoding==='hex'){output=hexBytes;name='hex';}
      else if(encoding==='latin1'){output=latin1(frozen);name='latin1';}
      else return deny();
      audit(key,{op:'grants-tostring',id,encoding:name,output});
      return output;
    };
    const includes=function(other){
      if(arguments.length!==1||this!==frozen)return deny();
      const otherId=other&&typeof other==='object'?other[ID]:undefined;
      const needle=created.get(otherId);
      if(needle===undefined)return deny();
      let found=false;
      if(needle.length<=hexBytes.length){
        outer: for(let at=0;at+needle.length<=hexBytes.length;at++){
          for(let j=0;j<needle.length;j++)if(hexBytes[at+j]!==needle[j])continue outer;
          found=true;break;
        }
      }
      audit(key,{op:'grants-includes',haystack_id:id,needle_id:otherId,haystack_hex:hexBytes,needle_hex:hex(needle),result:found});
      return found;
    };
    Object.defineProperty(frozen,'toString',{value:toString,writable:false,enumerable:false,configurable:false});
    Object.defineProperty(frozen,'includes',{value:includes,writable:false,enumerable:false,configurable:false});
    Object.defineProperty(frozen,ID,{value:id,writable:false,enumerable:false,configurable:false});
    created.set(id,frozen);
    emit(id,hexBytes);
    return frozen;
  };
  const from=function(value){
    if(this!==capability||arguments.length!==1)return deny();
    let bytes,source;
    if(typeof value==='string'){
      bytes=encoder.encode(value);source='utf8';
    }else{
      let length,offset=0,backing;
      try{
        if(arrayTag==='ArrayBuffer'&&apply(objectTag,value,[])==='[object ArrayBuffer]'){
          length=apply(byteLength,value,[]);backing=value;source='arraybuffer';
        }else if(apply(objectTag,value,[])==='[object Uint8Array]'&&apply(viewTag,value,[])==='Uint8Array'){
          length=apply(viewLength,value,[]);offset=apply(viewOffset,value,[]);backing=apply(viewBuffer,value,[]);
          apply(byteLength,backing,[]); // SharedArrayBuffer is outside this profile.
          source='bytes';
        }else return deny();
      }catch{return deny();}
      if(length>limit)return deny();
      bytes=new Bytes(length);
      apply(copy,bytes,[new Bytes(backing,offset,length)]);
    }
    if(bytes.length>limit)return deny();
    return wrap(bytes,(id,output_hex)=>audit(key,{op:'grants-from',id,source,bytes:bytes.length,output_hex}));
  };
  const concat=function(list){
    if(this!==capability||arguments.length!==1||!Array.isArray(list)||list.length!==2)return deny();
    const left=list[0],right=list[1];
    const leftId=left&&typeof left==='object'?left[ID]:undefined;
    const rightId=right&&typeof right==='object'?right[ID]:undefined;
    const a=created.get(leftId),b=created.get(rightId);
    if(a===undefined||b===undefined||a.length+b.length>limit)return deny();
    const out=new Bytes(a.length+b.length);
    apply(copy,out,[a]);apply(copy,out,[b,a.length]);
    return wrap(out,(id,output_hex)=>audit(key,{op:'grants-concat',id,left_id:leftId,right_id:rightId,bytes:out.length,output_hex}));
  };
  const target=function(){return deny();};
  const capability=new Proxy(target,{
    get(_target,name){
      if(name==='from')return from;
      if(name==='concat')return concat;
      return deny();
    },apply:deny,construct:deny,
    set:deny,defineProperty:deny,deleteProperty:deny,setPrototypeOf:deny,
    getPrototypeOf:deny,ownKeys:deny,getOwnPropertyDescriptor:deny,has:deny,
    isExtensible:deny,preventExtensions:deny,
  });
  Object.defineProperty(globalThis,'Buffer',{value:capability,writable:false,configurable:false});
})();
