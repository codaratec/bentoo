// SPDX-License-Identifier: MIT
// The reviewed node:crypto stand-in: exactly one export, createHash, which
// admits only 'sha256' and only the update/digest call chain the pinned rigs
// use, over the byte bridge installed by the bytes bootstrap (globalThis
// Buffer). The hash is the FIPS 180-4 compression function in plain
// JavaScript; every operation is audited with the input and output hex.
const hexAlphabet='0123456789abcdef';
const refuse=(message)=>__bentooUnsupportedAssert('crypto capability: '+message);
const describe=(bytes)=>{
  let inputHex='';
  for(let at=0;at<bytes.length;at++)inputHex+=hexAlphabet[bytes[at]>>>4]+hexAlphabet[bytes[at]&15];
  return inputHex;
};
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
  const padded=((bytes.length+8)>>6)+1;
  const words=new Uint32Array(padded*16);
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
  const out=new Uint8Array(32);
  for(const [at,value] of [[0,h0],[4,h1],[8,h2],[12,h3],[16,h4],[20,h5],[24,h6],[28,h7]]) {
    out[at]=value>>>24&255;out[at+1]=value>>>16&255;out[at+2]=value>>>8&255;out[at+3]=value&255;
  }
  return out;
};
const audit=__bentooSourceFileAudit,key=__CRYPTO_AUDIT_KEY__,profile=__PROFILE__,limit=__LIMIT__;
const createHash=function(algorithm){
  if(arguments.length!==1||algorithm!=='sha256')return refuse('createHash admits only sha256');
  let settled=false,chunked=0,inputHex='',chunks=null;
  const hash={};
  hash.update=function(value,encoding){
    if(settled)return refuse('update after digest');
    let bytes;
    if(typeof value==='string'){
      // Node defaults update(string) to utf8; the explicit spelling must agree.
      if(arguments.length===2&&encoding!=='utf8')return refuse('update has no such reviewed encoding');
      const encoded=new TextEncoder().encode(value);
      if(encoded.length>limit)return refuse('byte budget exceeded');
      bytes=encoded;
    }else if(arguments.length===1&&value instanceof Uint8Array){
      if(value.length>limit)return refuse('byte budget exceeded');
      bytes=value;
    }else return refuse('update has no such reviewed shape');
    chunked+=bytes.length;
    if(chunked>limit)return refuse('byte budget exceeded');
    inputHex+=describe(bytes);
    (chunks??=[]).push(bytes);
    return hash;
  };
  hash.digest=function(){
    if(settled)return refuse('repeated digest');
    settled=true;
    const total=chunks?chunks.reduce((sum,part)=>sum+part.length,0):0;
    const bytes=new Uint8Array(total);
    let at=0;
    for(const part of chunks||[]){bytes.set(part,at);at+=part.length;}
    const digest=sha256(bytes);
    const output=globalThis.Buffer?globalThis.Buffer.from(digest):digest;
    audit(key,{op:'crypto-digest',path:profile,bytes:total,input_hex:inputHex,output_hex:describe(digest)});
    return output;
  };
  return Object.freeze(hash);
};
export { createHash };
export default { createHash };
