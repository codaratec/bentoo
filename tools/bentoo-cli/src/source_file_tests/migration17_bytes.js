// SPDX-License-Identifier: MIT
// Closed, read-only bridge for three whole-source-pinned signature/digest rigs.
// Only webext-serve additionally admits its actual Uint8Array signature view.
// Node Buffer.from(ArrayBuffer) normally shares storage; these fixed sources
// consume the result immediately, so this capability intentionally copies it.
// This is not the general Node Buffer API or the existing UTF-8 capability.
// Node v24 source contract: https://nodejs.org/docs/latest-v24.x/api/buffer.html#static-method-bufferfromarraybuffer-byteoffset-length
(()=>{
  const audit=__bentooSourceFileAudit,key=__AUDIT_KEY__,profile=__PROFILE__,limit=__LIMIT__,uint8View=__UINT8_VIEW__;
  const refuse=__bentooUnsupportedAssert,apply=Reflect.apply;
  const byteLength=Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,'byteLength').get;
  const Bytes=Uint8Array,slice=Bytes.prototype.slice;
  const typedPrototype=Object.getPrototypeOf(Bytes.prototype);
  const viewTag=Object.getOwnPropertyDescriptor(typedPrototype,Symbol.toStringTag).get;
  const viewLength=Object.getOwnPropertyDescriptor(typedPrototype,'byteLength').get;
  const viewOffset=Object.getOwnPropertyDescriptor(typedPrototype,'byteOffset').get;
  const viewBuffer=Object.getOwnPropertyDescriptor(typedPrototype,'buffer').get;
  const copy=typedPrototype.set;
  const deny=()=>refuse('closed signature-byte capability refuses unknown operations');
  const encode=(bytes,url)=>{
    const alphabet=url?'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_':'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
    let text='';
    for(let at=0;at<bytes.length;at+=3){
      const remaining=bytes.length-at;
      const word=(bytes[at]<<16)|((remaining>1?bytes[at+1]:0)<<8)|(remaining>2?bytes[at+2]:0);
      text+=alphabet[(word>>>18)&63]+alphabet[(word>>>12)&63];
      text+=remaining>1?alphabet[(word>>>6)&63]:(url?'':'=');
      text+=remaining>2?alphabet[word&63]:(url?'':'=');
    }
    return text;
  };
  const from=function(value){
    if(arguments.length!==1||this!==capability)return deny();
    let length,bytes,bufferInput=false;
    try{length=apply(byteLength,value,[]);bufferInput=true;}catch{}
    if(bufferInput){
      if(length>limit)return deny();
      try{bytes=apply(slice,new Bytes(value),[]);}catch{return deny();}
    }else{
      if(!uint8View)return deny();
      let backing,offset;
      try{
        if(apply(viewTag,value,[])!=='Uint8Array')return deny();
        length=apply(viewLength,value,[]);offset=apply(viewOffset,value,[]);backing=apply(viewBuffer,value,[]);
        apply(byteLength,backing,[]); // SharedArrayBuffer backing is outside this profile.
      }catch{return deny();}
      if(length>limit)return deny();
      try{bytes=new Bytes(length);apply(copy,bytes,[new Bytes(backing,offset,length)]);}catch{return deny();}
    }
    let inputHex='';const alphabet='0123456789abcdef';
    for(let at=0;at<bytes.length;at++)inputHex+=alphabet[bytes[at]>>>4]+alphabet[bytes[at]&15];
    let wrapped;
    const toString=function(encoding){
      if(arguments.length!==1||this!==wrapped||(encoding!=='base64'&&encoding!=='base64url'))return deny();
      const output=encode(bytes,encoding==='base64url');
      audit(key,{op:'byte-encoded',path:profile,encoding,bytes:length,input_hex:inputHex,output});
      return output;
    };
    wrapped=new Proxy(Object.freeze(Object.create(null)),{
      get(_target,name){return name==='toString'?toString:deny();},
      set:deny,defineProperty:deny,deleteProperty:deny,setPrototypeOf:deny,
      getPrototypeOf:deny,ownKeys:deny,getOwnPropertyDescriptor:deny,has:deny,
      isExtensible:deny,preventExtensions:deny,
    });
    return wrapped;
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
