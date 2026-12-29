// SPDX-License-Identifier: MIT
// Exact-pin closed SHA-256 + hex/base64url/concat/subarray Buffer bridge for
// scripts/test-roster.ts. Every digested input, byte creation, concatenation,
// slice and string output is independently re-checked by Rust against
// sha2::Sha256 and canonical hex/base64url.
(()=>{
  const audit=__bentooSourceFileAudit,key=__AUDIT_KEY__,limit=__LIMIT__;
  const deny=()=>__bentooUnsupportedAssert('exact-pin roster crypto capability refuses unknown operations');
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
  const b64uOf=(bytes)=>{
    const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
    let out='';
    for(let at=0;at<bytes.length;at+=3){
      const a=bytes[at],b=at+1<bytes.length?bytes[at+1]:0,c=at+2<bytes.length?bytes[at+2]:0;
      const n=(a<<16)|(b<<8)|c;
      out+=alphabet[(n>>>18)&63]+alphabet[(n>>>12)&63];
      if(at+1<bytes.length)out+=alphabet[(n>>>6)&63];
      if(at+2<bytes.length)out+=alphabet[n&63];
    }
    return out;
  };
  const decodeHex=(text)=>{
    if(typeof text!=='string'||text.length%2!==0||text.length>limit*2||!/^[0-9a-fA-F]*$/.test(text))return null;
    const out=new Uint8Array(text.length/2);
    for(let at=0;at<out.length;at++)out[at]=parseInt(text.slice(at*2,at*2+2),16);
    return out;
  };
  const sha256=(input)=>{
    const bitLen=input.length*8,paddedLen=(input.length+9+63)&~63;
    const padded=new Uint8Array(paddedLen);padded.set(input);padded[input.length]=0x80;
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
  const bufferData=new WeakMap();
  const bufferIds=new WeakMap();
  let nextId=1;
  const makeBuffer=(bytes,event)=>{
    if(bytes.length>limit)return deny();
    const id=nextId++;
    audit(key,Object.assign({buffer_id:id,bytes:bytes.length,output_hex:hexOf(bytes)},event));
    const copy=bytes.slice();
    const target=Object.create(null);
    Object.defineProperties(target,{
      toString:{value(encoding){
        if(arguments.length!==1||(encoding!=='hex'&&encoding!=='base64url'))return deny();
        const out=encoding==='hex'?hexOf(copy):b64uOf(copy);
        audit(key,{op:'roster-buffer-tostring',buffer_id:id,encoding,bytes:copy.length,output:out});
        return out;
      }},
      subarray:{value(start,end){
        if(arguments.length!==2||start!==0||end!==32||copy.length<32)return deny();
        return makeBuffer(copy.subarray(start,end),{op:'roster-buffer-subarray',parent_id:id,start,end});
      }},
      length:{value:copy.length},
      [Symbol.iterator]:{value(){return copy.values();}},
      [Symbol.toStringTag]:{value:'BentooRosterBuffer'},
    });
    const unsupported=()=>deny();
    const wrapped=new Proxy(target,{get(object,name,receiver){
      if(typeof name==='string'&&/^(0|[1-9][0-9]*)$/.test(name))return copy[Number(name)];
      if(!Reflect.has(object,name))return deny();
      return Reflect.get(object,name,receiver);
    },set:unsupported,defineProperty:unsupported,deleteProperty:unsupported,
    setPrototypeOf:unsupported,ownKeys:unsupported,getPrototypeOf:unsupported,
    getOwnPropertyDescriptor:unsupported});
    bufferData.set(wrapped,copy);
    bufferIds.set(wrapped,id);
    return wrapped;
  };
  const rawBytes=(value)=>{
    const found=bufferData.get(value);
    if(found)return found;
    if(value instanceof Uint8Array&&Object.getPrototypeOf(value)===Uint8Array.prototype)return value;
    return null;
  };
  const Buffer=Object.freeze({
    from(value,encoding){
      if(arguments.length===2){
        if(encoding!=='hex'||typeof value!=='string')return deny();
        const bytes=decodeHex(value);
        if(!bytes)return deny();
        return makeBuffer(bytes,{op:'roster-buffer-from',source:'hex-text',input:value.toLowerCase()});
      }
      if(arguments.length===1){
        const bytes=rawBytes(value);
        if(!bytes)return deny();
        return makeBuffer(bytes,{op:'roster-buffer-from',source:'bytes',input:hexOf(bytes)});
      }
      return deny();
    },
    concat(list){
      if(arguments.length!==1||!Array.isArray(list)||list.length!==2)return deny();
      const wrapped=list.map((v)=>{
        if(bufferIds.has(v))return v;
        const bytes=rawBytes(v);
        if(!bytes)return deny();
        return makeBuffer(bytes,{op:'roster-buffer-from',source:'bytes',input:hexOf(bytes)});
      });
      const parts=wrapped.map((v)=>bufferData.get(v));
      const total=parts[0].length+parts[1].length;
      if(total>limit)return deny();
      const joined=new Uint8Array(total);
      joined.set(parts[0]);joined.set(parts[1],parts[0].length);
      return makeBuffer(joined,{op:'roster-buffer-concat',parts:wrapped.map((v)=>bufferIds.get(v))});
    },
  });
  const createHash=function(algorithm){
    if((this!==undefined&&this!==crypto)||arguments.length!==1||algorithm!=='sha256')return deny();
    const chunks=[];let length=0,done=false;
    const state={
      update(data,encoding){
        if(arguments.length<1||arguments.length>2||this!==state||done)return deny();
        let bytes;let utf8Text=null;
        if(typeof data==='string'){
          if(arguments.length===2&&encoding!=='utf8')return deny();
          utf8Text=data;bytes=encoder.encode(data);
        }else if(arguments.length===1&&data instanceof Uint8Array&&Object.getPrototypeOf(data)===Uint8Array.prototype){
          bytes=data.slice();
        }else return deny();
        if(length+bytes.length>limit)return deny();
        chunks.push({bytes,utf8Text});length+=bytes.length;
        return state;
      },
      digest(){
        if(arguments.length!==0||this!==state||done)return deny();
        done=true;
        const input=new Uint8Array(length);
        let at=0;for(const chunk of chunks){input.set(chunk.bytes,at);at+=chunk.bytes.length;}
        const output=sha256(input);
        const encoding=chunks.length===1&&chunks[0].utf8Text!==null?'utf8':'bytes';
        const event={op:'roster-sha256',bytes:length,input_hex:hexOf(input),output_hex:hexOf(output),encoding};
        if(encoding==='utf8')event.input_text=chunks[0].utf8Text;
        audit(key,event);
        return output;
      },
    };
    return state;
  };
  const crypto=Object.freeze({createHash});
  Object.defineProperty(globalThis,'Buffer',{value:Buffer,writable:false,configurable:false});
  Object.defineProperty(globalThis,'__bentooRosterCrypto',{value:crypto,writable:false,configurable:false});
})();
