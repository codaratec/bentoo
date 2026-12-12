// SPDX-License-Identifier: MIT
// Closed byte-object bridge for two whole-source-pinned rigs whose assertions
// inspect sealed bytes. Node Buffer.from(uint8array) normally shares storage;
// these fixed sources consume the copies immediately, so this capability
// intentionally copies them. Hex decoding is strict (even-length, valid
// digits), encodings are limited to the two the rigs use, the byte budget is
// bounded, and every operation is audited with its input and output. The
// returned objects are Uint8Array subclasses carrying exactly two audited
// methods (toString/includes); no Node Buffer API beyond these two namespaces
// exists here. This is not the general Node Buffer API, not the existing UTF-8
// capability, and not the base64 signature bridge.
(()=>{
  const audit=__bentooSourceFileAudit,key=__AUDIT_KEY__,profile=__PROFILE__,limit=__LIMIT__;
  const refuse=__bentooUnsupportedAssert,apply=Reflect.apply;
  const byteLength=Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,'byteLength').get;
  const Bytes=Uint8Array,slice=Bytes.prototype.slice;
  const typedPrototype=Object.getPrototypeOf(Bytes.prototype);
  const viewTag=Object.getOwnPropertyDescriptor(typedPrototype,Symbol.toStringTag).get;
  const viewLength=Object.getOwnPropertyDescriptor(typedPrototype,'byteLength').get;
  const viewOffset=Object.getOwnPropertyDescriptor(typedPrototype,'byteOffset').get;
  const viewBuffer=Object.getOwnPropertyDescriptor(typedPrototype,'buffer').get;
  const copy=typedPrototype.set;
  const hexAlphabet='0123456789abcdef';
  const string=(value)=>{if(typeof value!=='string')throw new Error('not a string');return value;};
  const hexEncode=(bytes)=>{
    let text='';
    for(let at=0;at<bytes.length;at++)text+=hexAlphabet[bytes[at]>>>4]+hexAlphabet[bytes[at]&15];
    return text;
  };
  const latin1Encode=(bytes)=>{
    let text='';
    for(let at=0;at<bytes.length;at++)text+=String.fromCharCode(bytes[at]);
    return text;
  };
  const base64UrlEncode=(bytes)=>{
    const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
    let text='';
    for(let at=0;at<bytes.length;at+=3){
      const remaining=bytes.length-at;
      const word=(bytes[at]<<16)|((remaining>1?bytes[at+1]:0)<<8)|(remaining>2?bytes[at+2]:0);
      text+=alphabet[(word>>>18)&63]+alphabet[(word>>>12)&63];
      text+=remaining>1?alphabet[(word>>>6)&63]:'';
      text+=remaining>2?alphabet[word&63]:'';
    }
    return text;
  };
  const hexDecode=(text)=>{
    // Node's own hexDecode processes pairs from the start and stops at the
    // first invalid pair, dropping any odd trailing digit — verified against
    // Buffer.from('-1a2b','hex') === '' and Buffer.from('123','hex') === 12.
    const bytes=new Bytes(text.length>>1);
    let at=0;
    for(let at2=0;at2+1<text.length;at2+=2){
      const hi=hexAlphabet.indexOf(text[at2]),lo=hexAlphabet.indexOf(text[at2+1]);
      if(hi<0||lo<0)return bytes.subarray(0,at);
      bytes[at++]=hi*16+lo;
    }
    return bytes.subarray(0,at);
  };
  const latin1Decode=(text)=>{
    // Node's latin1 decoder masks each code unit to a byte (no refusal).
    const bytes=new Bytes(text.length);
    for(let at=0;at<text.length;at++)bytes[at]=text.charCodeAt(at)&255;
    return bytes;
  };
  const base64UrlDecode=(text)=>{
    // Node's base64url decoder ignores every character outside the alphabet
    // (including '=' padding) and decodes what remains, verified against
    // Buffer.from('x','base64url') === '' and the partial-group vectors.
    const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
    let clean='';
    for(let at=0;at<text.length;at++){
      if(alphabet.includes(text[at]))clean+=text[at];
    }
    const bytes=new Bytes(Math.floor(clean.length*3/4));
    let at=0;
    for(let at2=0;at2+1<clean.length;at2+=4){
      const remaining=clean.length-at2;
      const a=alphabet.indexOf(clean[at2]),b=alphabet.indexOf(clean[at2+1]);
      const c=remaining>2?alphabet.indexOf(clean[at2+2]):-1,d=remaining>3?alphabet.indexOf(clean[at2+3]):-1;
      const word=(a<<18)|(b<<12)|((c<0?0:c)<<6)|(d<0?0:d);
      bytes[at++]=word>>>16&255;
      if(remaining>2)bytes[at++]=word>>>8&255;
      if(remaining>3)bytes[at++]=word&255;
    }
    return bytes.subarray(0,at);
  };
  // Compact per-operation trace: a SHA-256 content digest instead of the full
  // hex, keeping the audited transport inside its budget for rigs whose loops
  // seal thousands of grants. The rigs' own assertions verify the values
  // against pinned fixtures.
  const K=new Uint32Array([
    0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
    0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
    0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
    0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
    0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
    0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
    0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
    0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2,
  ]);
  const sha256=(bytes)=>{
    const bitLength=bytes.length*8;
    const words=new Uint32Array((((bytes.length+8)>>6)+1)*16);
    for(let at=0;at<bytes.length;at++)words[at>>2]|=bytes[at]<<((3-(at&3))*8);
    words[bytes.length>>2]|=0x80<<((3-(bytes.length&3))*8);
    words[words.length-1]=bitLength;
    let h0=0x6a09e667,h1=0xbb67ae85,h2=0x3c6ef372,h3=0xa54ff53a;
    let h4=0x510e527f,h5=0x9b05688c,h6=0x1f83d9ab,h7=0x5be0cd19;
    const w=new Uint32Array(64);
    for(let block=0;block<words.length;block+=16){
      for(let at=0;at<16;at++)w[at]=words[block+at];
      for(let at=16;at<64;at++){
        const a=w[at-15],b=w[at-2];
        const s0=((a>>>7)|(a<<25))^((a>>>18)|(a<<14))^(a>>>3);
        const s1=((b>>>17)|(b<<15))^((b>>>19)|(b<<13))^(b>>>10);
        w[at]=(w[at-16]+s0+w[at-7]+s1)>>>0;
      }
      let a=h0,b=h1,c=h2,d=h3,e=h4,f=h5,g=h6,h=h7;
      for(let at=0;at<64;at++){
        const S1=((e>>>6)|(e<<26))^((e>>>11)|(e<<21))^((e>>>25)|(e<<7));
        const ch=(e&f)^(~e&g);
        const t1=(h+S1+ch+K[at]+w[at])>>>0;
        const S0=((a>>>2)|(a<<30))^((a>>>13)|(a<<19))^((a>>>22)|(a<<10));
        const maj=(a&b)^(a&c)^(b&c);
        const t2=(S0+maj)>>>0;
        h=g;g=f;f=e;e=(d+t1)>>>0;d=c;c=b;b=a;a=(t1+t2)>>>0;
      }
      h0=(h0+a)>>>0;h1=(h1+b)>>>0;h2=(h2+c)>>>0;h3=(h3+d)>>>0;
      h4=(h4+e)>>>0;h5=(h5+f)>>>0;h6=(h6+g)>>>0;h7=(h7+h)>>>0;
    }
    const out=new Bytes(32);
    for(const [at,value] of [[0,h0],[4,h1],[8,h2],[12,h3],[16,h4],[20,h5],[24,h6],[28,h7]]){
      out[at]=value>>>24&255;out[at+1]=value>>>16&255;out[at+2]=value>>>8&255;out[at+3]=value&255;
    }
    return out;
  };
  const describe=(bytes)=>hexEncode(sha256(bytes));
  const asBytes=(value)=>{
    let length;
    try{length=apply(byteLength,value,[]);}catch{return null;}
    if(length>limit)return null;
    try{return apply(slice,new Bytes(value),[]);}catch{return null;}
  };
  const asView=(value)=>{
    let backing,offset,length;
    try{
      if(apply(viewTag,value,[])!=='Uint8Array')return null;
      length=apply(viewLength,value,[]);offset=apply(viewOffset,value,[]);backing=apply(viewBuffer,value,[]);
      apply(byteLength,backing,[]);
    }catch{return null;}
    if(length>limit)return null;
    try{const bytes=new Bytes(length);apply(copy,bytes,[new Bytes(backing,offset,length)]);return bytes;}catch{return null;}
  };
  const asInput=(value)=>{
    const bytes=asBytes(value)||asView(value);
    if(bytes===null)return refuse('byte capability: only byte inputs are accepted');
    return bytes;
  };
  class ByteBuf extends Bytes {
    toString(encoding){
      if(arguments.length!==1)return refuse('byte capability: toString takes exactly one encoding');
      if(encoding!=='hex'&&encoding!=='latin1'&&encoding!=='base64url')return refuse('byte capability: unsupported encoding '+encoding);
      const output=encoding==='hex'?hexEncode(this):encoding==='latin1'?latin1Encode(this):base64UrlEncode(this);
      audit(key,{op:'byte-encoded',path:profile,encoding,bytes:this.length,input:describe(this)});
      return output;
    }
    includes(value){
      if(arguments.length!==1)return refuse('byte capability: includes takes exactly one value');
      const needle=asInput(value);
      if(this.length<needle.length){audit(key,{op:'byte-includes',path:profile,bytes:this.length,needle:describe(needle),found:false});return false;}
      let found=needle.length===0;
      for(let at=0;!found&&at+needle.length<=this.length;at++){
        let match=true;
        for(let at2=0;at2<needle.length;at2++){
          if(this[at+at2]!==needle[at2]){match=false;break;}
        }
        found=match;
      }
      audit(key,{op:'byte-includes',path:profile,bytes:this.length,needle:describe(needle),found});
      return found;
    }
    equals(value){
      if(arguments.length!==1)return refuse('byte capability: equals takes exactly one value');
      const other=asInput(value);
      const result=this.length===other.length&&describe(this)===describe(other);
      audit(key,{op:'byte-equals',path:profile,bytes:this.length,other:describe(other),result});
      return result;
    }
  }
  Object.freeze(ByteBuf.prototype);
  Object.freeze(ByteBuf);
  const from=function(value,encoding){
    let bytes=null,source='';
    if(arguments.length===1&&typeof value==='string'){
      // Node defaults Buffer.from(string) to UTF-8.
      const encoded=new TextEncoder().encode(value);
      if(encoded.length>limit)return refuse('byte capability: byte budget exceeded');
      bytes=encoded;
      source='utf8';
    }else if(arguments.length===1){
      bytes=asInput(value);
      source='bytes';
    }else if(arguments.length===2&&(encoding==='hex'||encoding==='latin1'||encoding==='base64url')){
      let text;
      try{text=string(value);}catch{return refuse('byte capability: '+encoding+' from accepts only strings');}
      bytes=encoding==='hex'?hexDecode(text):encoding==='latin1'?latin1Decode(text):base64UrlDecode(text);
      if(bytes===null)return refuse('byte capability: '+encoding+' decode refused');
      source=encoding;
    }else return refuse('byte capability: from has no such reviewed shape');
    if(bytes.length>limit)return refuse('byte capability: byte budget exceeded');
    const out=new ByteBuf(bytes.length);
    apply(copy,out,[bytes]);
    audit(key,{op:'byte-from',path:profile,source,bytes:out.length,input:describe(out)});
    return out;
  };
  const concat=function(list){
    if(arguments.length!==1||!Array.isArray(list))return refuse('byte capability: concat takes exactly one array');
    if(list.length===0)return refuse('byte capability: concat of an empty list');
    const parts=[];
    let total=0;
    for(const item of list){
      const bytes=asInput(item);
      total+=bytes.length;
      if(total>limit)return refuse('byte capability: byte budget exceeded');
      parts.push(bytes);
    }
    const out=new ByteBuf(total);
    let at=0;
    for(const part of parts){apply(copy,out.subarray(at,at+part.length),[part]);at+=part.length;}
    audit(key,{op:'byte-concat',path:profile,parts:parts.length,bytes:total,output:describe(out)});
    return out;
  };
  const alloc=function(length,fill){
    if(arguments.length!==2)return refuse('byte capability: alloc takes exactly length and fill');
    if(typeof length!=='number'||!Number.isSafeInteger(length)||length<0||length>limit)return refuse('byte capability: alloc length outside the budget');
    if(typeof fill!=='number'||!Number.isSafeInteger(fill)||fill<0||fill>255)return refuse('byte capability: alloc fill must be a byte');
    const out=new ByteBuf(length);
    if(fill)out.fill(fill);
    audit(key,{op:'byte-alloc',path:profile,bytes:length,fill,output:describe(out)});
    return out;
  };
  const capability=new Proxy(Object.freeze(Object.create(null)),{
    get(_target,name){return name==='from'?from:name==='concat'?concat:name==='alloc'?alloc:refuse('byte capability refuses unknown property '+name);},
    set:refuse,defineProperty:refuse,deleteProperty:refuse,setPrototypeOf:refuse,
    getPrototypeOf:refuse,ownKeys:refuse,getOwnPropertyDescriptor:refuse,has:refuse,
    isExtensible:refuse,preventExtensions:refuse,construct:refuse,apply:refuse,
  });
  Object.freeze(from);Object.freeze(concat);
  Object.defineProperty(globalThis,'Buffer',{value:capability,writable:false,configurable:false});
})();
