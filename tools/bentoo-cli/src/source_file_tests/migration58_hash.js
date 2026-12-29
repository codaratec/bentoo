// SPDX-License-Identifier: MIT
// Exact-pin closed createHash('sha256') bridge for scripts/test-form-box.ts.
// Only createHash('sha256').update(string | Uint8Array).digest([ 'hex' ]) and
// the browser's own WebCrypto are exposed. Every digested input and digest
// output is independently re-checked by Rust against SHA-256.
(()=>{
  const audit=__bentooSourceFileAudit,key=__AUDIT_KEY__,limit=__LIMIT__;
  const refuse=__bentooUnsupportedAssert;
  const deny=()=>refuse('exact-pin form-box hash capability refuses unknown operations');
  const K=new Uint32Array([
    0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
    0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
    0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
    0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
    0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
    0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
    0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
    0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2
  ]);
  const rotr=(x,n)=>(x>>>n)|(x<<(32-n));
  const encoder=new TextEncoder('utf-8');
  const hexOf=(bytes)=>{let out='';const digits='0123456789abcdef';for(let at=0;at<bytes.length;at++)out+=digits[bytes[at]>>>4]+digits[bytes[at]&15];return out;};
  const sha256=(input)=>{
    const bitLen=input.length*8;
    const paddedLen=(input.length+9+63)&~63;
    const padded=new Uint8Array(paddedLen);
    padded.set(input);padded[input.length]=0x80;
    const view=new DataView(padded.buffer);
    view.setUint32(paddedLen-8,Math.floor(bitLen/0x100000000),false);
    view.setUint32(paddedLen-4,bitLen>>>0,false);
    let h0=0x6a09e667,h1=0xbb67ae85,h2=0x3c6ef372,h3=0xa54ff53a;
    let h4=0x510e527f,h5=0x9b05688c,h6=0x1f83d9ab,h7=0x5be0cd19;
    const w=new Uint32Array(64);
    for(let at=0;at<paddedLen;at+=64){
      for(let i=0;i<16;i++)w[i]=view.getUint32(at+i*4,false);
      for(let i=16;i<64;i++){
        const s0=rotr(w[i-15],7)^rotr(w[i-15],18)^(w[i-15]>>>3);
        const s1=rotr(w[i-2],17)^rotr(w[i-2],19)^(w[i-2]>>>10);
        w[i]=(w[i-16]+s0+w[i-7]+s1)>>>0;
      }
      let a=h0,b=h1,c=h2,d=h3,e=h4,f=h5,g=h6,h=h7;
      for(let i=0;i<64;i++){
        const s1=rotr(e,6)^rotr(e,11)^rotr(e,25);
        const ch=(e&f)^(~e&g);
        const t1=(h+s1+ch+K[i]+w[i])>>>0;
        const s0=rotr(a,2)^rotr(a,13)^rotr(a,22);
        const maj=(a&b)^(a&c)^(b&c);
        const t2=(s0+maj)>>>0;
        h=g;g=f;f=e;e=(d+t1)>>>0;d=c;c=b;b=a;a=(t1+t2)>>>0;
      }
      h0=(h0+a)>>>0;h1=(h1+b)>>>0;h2=(h2+c)>>>0;h3=(h3+d)>>>0;
      h4=(h4+e)>>>0;h5=(h5+f)>>>0;h6=(h6+g)>>>0;h7=(h7+h)>>>0;
    }
    const out=new Uint8Array(32),outView=new DataView(out.buffer);
    outView.setUint32(0,h0,false);outView.setUint32(4,h1,false);
    outView.setUint32(8,h2,false);outView.setUint32(12,h3,false);
    outView.setUint32(16,h4,false);outView.setUint32(20,h5,false);
    outView.setUint32(24,h6,false);outView.setUint32(28,h7,false);
    return out;
  };
  const createHash=function(algorithm){
    if((this!==undefined&&this!==capability)||arguments.length!==1||algorithm!=='sha256')return deny();
    const chunks=[];let length=0,done=false;
    const state={
      update(data){
        if(arguments.length!==1||this!==state||done)return deny();
        let bytes;
        if(typeof data==='string')bytes=encoder.encode(data);
        else if(data instanceof Uint8Array&&Object.getPrototypeOf(data)===Uint8Array.prototype)bytes=data.slice();
        else return deny();
        if(length+bytes.length>limit)return deny();
        chunks.push(bytes);length+=bytes.length;
        return state;
      },
      digest(encoding){
        if(arguments.length>1||this!==state||done)return deny();
        let name='bytes';
        if(arguments.length===1){
          if(encoding!=='hex')return deny();
          name='hex';
        }
        done=true;
        const input=new Uint8Array(length);
        let at=0;for(const chunk of chunks){input.set(chunk,at);at+=chunk.length;}
        const digest=sha256(input),outputHex=hexOf(digest);
        audit(key,{op:'formbox-sha256',bytes:length,input_hex:hexOf(input),output_hex:outputHex,encoding:name});
        return name==='hex'?outputHex:digest;
      }
    };
    return state;
  };
  const B64URL='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
  const encodeB64=(bytes)=>{
    let out='';
    for(let at=0;at<bytes.length;at+=3){
      const a=bytes[at],b=at+1<bytes.length?bytes[at+1]:0,c=at+2<bytes.length?bytes[at+2]:0;
      out+=B64URL[a>>>2]+B64URL[((a&3)<<4)|(b>>>4)]+(at+1<bytes.length?B64URL[((b&15)<<2)|(c>>>6)]:'')+(at+2<bytes.length?B64URL[c&63]:'');
    }
    return out;
  };
  const decodeB64=(text)=>{
    if(typeof text!=='string'||text.length%4===1)return null;
    const values=new Int16Array(128).fill(-1);
    for(let i=0;i<B64URL.length;i++)values[B64URL.charCodeAt(i)]=i;
    let bits=0,acc=0;const out=[];
    for(let i=0;i<text.length;i++){
      const code=text.charCodeAt(i);
      if(code>127||values[code]<0)return null;
      acc=(acc<<6)|values[code];bits+=6;
      if(bits>=8){bits-=8;out.push((acc>>>bits)&255);}
    }
    const bytes=new Uint8Array(out);
    return encodeB64(bytes)===text?bytes:null;
  };
  const bytesId=Symbol('bentooFormBoxBytesId');
  let nextBytesId=0;
  const wrapBuffer=(bytes)=>{
    const frozen=new Uint8Array(bytes.length);
    if(bytes.length)frozen.set(bytes);
    const id=++nextBytesId,hexBytes=hexOf(frozen);
    Object.defineProperty(frozen,'toString',{value:function(encoding){
      if(arguments.length!==1||this!==frozen||encoding!=='base64url')return deny();
      const out=encodeB64(frozen);
      audit(key,{op:'formbox-buffer-tostring',id,encoding:'base64url',output:out});
      return out;
    },writable:false,enumerable:false,configurable:false});
    Object.defineProperty(frozen,bytesId,{value:id,writable:false,enumerable:false,configurable:false});
    return frozen;
  };
  const bufferFrom=function(value,encoding){
    if(this!==bufferCapability)return deny();
    if(arguments.length===1&&value instanceof Uint8Array&&Object.getPrototypeOf(value)===Uint8Array.prototype){
      if(value.length>limit)return deny();
      const out=wrapBuffer(value);
      audit(key,{op:'formbox-buffer-from',id:out[bytesId],source:'bytes',bytes:out.length,output_hex:hexOf(out)});
      return out;
    }
    if(arguments.length===2&&encoding==='base64url'&&typeof value==='string'){
      const decoded=decodeB64(value);
      if(!decoded||decoded.length>limit)return deny();
      const out=wrapBuffer(decoded);
      audit(key,{op:'formbox-buffer-from',id:out[bytesId],source:'base64url',input:value,bytes:out.length,output_hex:hexOf(out)});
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
  const target=function(){return deny();};
  const capability=new Proxy(target,{
    get(_target,name){
      if(name==='createHash')return createHash;
      if(name==='webcrypto')return globalThis.crypto;
      return deny();
    },apply:deny,construct:deny,
    set:deny,defineProperty:deny,deleteProperty:deny,setPrototypeOf:deny,
    getPrototypeOf:deny,ownKeys:deny,getOwnPropertyDescriptor:deny,has:deny,
    isExtensible:deny,preventExtensions:deny,
  });
  Object.defineProperty(globalThis,'__bentooFormBoxCrypto',{value:capability,writable:false,configurable:false});
})();
