// SPDX-License-Identifier: MIT
// Exact-pin closed lenient base64url Buffer bridge for scripts/test-form-seal.ts.
// `form-seal` deliberately builds a second base64url spelling of the same bytes
// by setting spare trailing bits; Node's Buffer decodes those leniently while
// open() refuses them as noncanonical. Only Buffer.from(bytes),
// Buffer.from(text,'base64url'), toString('base64url') and equals() are exposed.
// Every input, output and equality result is independently re-checked by Rust.
(()=>{
  const audit=__bentooSourceFileAudit,key=__AUDIT_KEY__,limit=__LIMIT__;
  const refuse=__bentooUnsupportedAssert;
  const deny=()=>refuse('exact-pin form-seal Buffer capability refuses unknown operations');
  const B64URL='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
  const values=new Int16Array(128).fill(-1);
  for(let i=0;i<B64URL.length;i++)values[B64URL.charCodeAt(i)]=i;
  const hexOf=(bytes)=>{let out='';const digits='0123456789abcdef';for(let at=0;at<bytes.length;at++)out+=digits[bytes[at]>>>4]+digits[bytes[at]&15];return out;};
  const encodeB64=(bytes)=>{
    let out='';
    for(let at=0;at<bytes.length;at+=3){
      const a=bytes[at],b=at+1<bytes.length?bytes[at+1]:0,c=at+2<bytes.length?bytes[at+2]:0;
      out+=B64URL[a>>>2]+B64URL[((a&3)<<4)|(b>>>4)]+(at+1<bytes.length?B64URL[((b&15)<<2)|(c>>>6)]:'')+(at+2<bytes.length?B64URL[c&63]:'');
    }
    return out;
  };
  // Node-compatible lenient base64url: ignore unused trailing bits, refuse any
  // character outside the URL-safe alphabet and refuse length % 4 === 1.
  const decodeB64=(text)=>{
    if(typeof text!=='string'||!text.length||text.length%4===1)return null;
    let bits=0,acc=0;const out=[];
    for(let i=0;i<text.length;i++){
      const code=text.charCodeAt(i);
      if(code>127||values[code]<0)return null;
      acc=(acc<<6)|values[code];bits+=6;
      if(bits>=8){bits-=8;out.push((acc>>>bits)&255);}
    }
    return new Uint8Array(out);
  };
  const bytesId=Symbol('bentooFormSealBytesId');
  let nextId=0;
  const wrapBuffer=(bytes)=>{
    const frozen=new Uint8Array(bytes.length);
    if(bytes.length)frozen.set(bytes);
    const id=++nextId;
    Object.defineProperty(frozen,'toString',{value:function(encoding){
      if(arguments.length!==1||this!==frozen||encoding!=='base64url')return deny();
      const out=encodeB64(frozen);
      audit(key,{op:'formseal-buffer-tostring',id,bytes:frozen.length,input_hex:hexOf(frozen),encoding:'base64url',output:out});
      return out;
    },writable:false,enumerable:false,configurable:false});
    Object.defineProperty(frozen,'equals',{value:function(other){
      if(arguments.length!==1||this!==frozen)return deny();
      let right,otherId=null;
      if(other instanceof Uint8Array&&Object.getPrototypeOf(other)===frozen.constructor.prototype&&other[bytesId]!==undefined){
        right=other;otherId=other[bytesId];
      }else return deny();
      const equal=frozen.length===right.length&&frozen.every((byte,at)=>byte===right[at]);
      audit(key,{op:'formseal-buffer-equals',id,other_id:otherId,left_hex:hexOf(frozen),right_hex:hexOf(right),equal});
      return equal;
    },writable:false,enumerable:false,configurable:false});
    Object.defineProperty(frozen,bytesId,{value:id,writable:false,enumerable:false,configurable:false});
    return frozen;
  };
  const encoder=new TextEncoder('utf-8');
  const bufferFrom=function(value,encoding){
    if(this!==bufferCapability)return deny();
    if(arguments.length===1&&value instanceof Uint8Array&&Object.getPrototypeOf(value)===Uint8Array.prototype){
      if(value.length>limit)return deny();
      const out=wrapBuffer(value);
      audit(key,{op:'formseal-buffer-from',id:out[bytesId],source:'bytes',bytes:out.length,output_hex:hexOf(out)});
      return out;
    }
    if(arguments.length===1&&typeof value==='string'){
      const bytes=encoder.encode(value);
      if(bytes.length>limit)return deny();
      const out=wrapBuffer(bytes);
      audit(key,{op:'formseal-buffer-from',id:out[bytesId],source:'utf8-text',input:value,bytes:out.length,output_hex:hexOf(out)});
      return out;
    }
    if(arguments.length===2&&encoding==='base64url'&&typeof value==='string'){
      const decoded=decodeB64(value);
      if(!decoded||decoded.length>limit)return deny();
      const out=wrapBuffer(decoded);
      audit(key,{op:'formseal-buffer-from',id:out[bytesId],source:'base64url-text',input:value,bytes:out.length,output_hex:hexOf(out)});
      return out;
    }
    return deny();
  };
  const bufferCapability=new Proxy(function(){return deny();},{
    get(_target,name){return name==='from'?bufferFrom:deny();},
    apply:deny,construct:deny,set:deny,defineProperty:deny,deleteProperty:deny,setPrototypeOf:deny,
    getPrototypeOf:deny,ownKeys:deny,getOwnPropertyDescriptor:deny,has:deny,
    isExtensible:deny,preventExtensions:deny,
  });
  Object.defineProperty(globalThis,'Buffer',{value:bufferCapability,writable:false,configurable:false});
})();
