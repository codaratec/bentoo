// SPDX-License-Identifier: MIT
// Exact-pin closed ECDSA P-256 verify + UTF-8/base64 Buffer bridge for
// scripts/test-gate1.ts. No general Node crypto or Buffer API is exposed;
// every key import, byte creation and signature verdict is independently
// re-checked by Rust (p256::ecdsa + sha2::Sha256).
(()=>{
  const audit=__bentooSourceFileAudit,key=__AUDIT_KEY__,limit=__LIMIT__;
  const refuse=__bentooUnsupportedAssert,apply=Reflect.apply;
  const deny=()=>refuse('exact-pin gate1 crypto capability refuses unknown operations');
  const encoder=new TextEncoder('utf-8');
  const b64=/^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$/;
  const b64u=/^[A-Za-z0-9_-]{43}$/;
  const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const urlAlphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
  const table=new Int16Array(128).fill(-1);
  for(let at=0;at<64;at++)table[alphabet.charCodeAt(at)]=at;
  const urlTable=new Int16Array(128).fill(-1);
  for(let at=0;at<64;at++)urlTable[urlAlphabet.charCodeAt(at)]=at;
  const hexOf=(bytes)=>{let out='';const digits='0123456789abcdef';for(let at=0;at<bytes.length;at++)out+=digits[bytes[at]>>>4]+digits[bytes[at]&15];return out;};
  const decode64=(text)=>{
    if(text.length>limit||text.length%4!==0||!b64.test(text))return null;
    const padding=text.endsWith('==')?2:text.endsWith('=')?1:0;
    const body=text.length-padding;
    const out=new Uint8Array((text.length/4)*3-padding);
    let word=0,bits=0,at=0;
    for(let i=0;i<body;i++){
      const code=text.charCodeAt(i);
      const value=code<128?table[code]:-1;
      if(value<0)return null;
      word=(word<<6)|value;bits+=6;
      if(bits>=8){bits-=8;out[at++]=(word>>>bits)&255;}
    }
    if(bits>0&&(word&((1<<bits)-1))!==0)return null;
    return out;
  };
  const decode64u32=(text)=>{
    if(typeof text!=='string'||!b64u.test(text))return null;
    const out=new Uint8Array(32);
    let word=0,bits=0,at=0;
    for(let i=0;i<text.length;i++){
      const code=text.charCodeAt(i);
      const value=code<128?urlTable[code]:-1;
      if(value<0)return null;
      word=(word<<6)|value;bits+=6;
      if(bits>=8){bits-=8;out[at++]=(word>>>bits)&255;}
    }
    return out.length===32&&(word&((1<<bits)-1))===0?out:null;
  };
  const data=new WeakMap();
  const makeBuffer=(bytes,source,input)=>{
    if(bytes.length>limit)return deny();
    const hex=hexOf(bytes);
    audit(key,{op:'gate1-buffer',source,input,bytes:bytes.length,output_hex:hex});
    const target=Object.create(null);
    Object.defineProperties(target,{
      toString:{value(encoding){
        if(arguments.length!==1||encoding!=='utf8')return deny();
        return new TextDecoder('utf-8',{ignoreBOM:true}).decode(bytes);
      }},
      length:{value:bytes.length},
      [Symbol.iterator]:{value(){return bytes.values();}},
      [Symbol.toStringTag]:{value:'BentooGate1Buffer'},
    });
    const unsupported=()=>deny();
    const wrapped=new Proxy(target,{get(object,name,receiver){
      if(typeof name==='string'&&/^(0|[1-9][0-9]*)$/.test(name))return bytes[Number(name)];
      if(!Reflect.has(object,name))return deny();
      return Reflect.get(object,name,receiver);
    },set:unsupported,defineProperty:unsupported,deleteProperty:unsupported,
    setPrototypeOf:unsupported,ownKeys:unsupported,getPrototypeOf:unsupported,
    getOwnPropertyDescriptor:unsupported});
    data.set(wrapped,bytes);
    return wrapped;
  };
  const Buffer=Object.freeze({
    from(value,encoding){
      if(arguments.length!==2||typeof value!=='string')return deny();
      if(encoding==='utf8'){
        const bytes=encoder.encode(value);
        return makeBuffer(bytes,'utf8-text',value);
      }
      if(encoding==='base64'){
        const bytes=decode64(value);
        if(!bytes)return deny();
        return makeBuffer(bytes,'base64-text',value);
      }
      return deny();
    },
  });
  const keyData=new WeakMap();
  const createPublicKey=function(options){
    if((this!==undefined&&this!==crypto)||arguments.length!==1)return deny();
    if(!options||typeof options!=='object'||Array.isArray(options))return deny();
    const keys=Object.keys(options);
    if(keys.length!==2||!keys.includes('format')||!keys.includes('key'))return deny();
    if(options.format!=='jwk')return deny();
    const jwk=options.key;
    if(!jwk||typeof jwk!=='object'||Array.isArray(jwk))return deny();
    if(Object.keys(jwk).sort().join(',')!=='crv,kty,x,y')return deny();
    if(jwk.kty!=='EC'||jwk.crv!=='P-256')return deny();
    const x=decode64u32(jwk.x),y=decode64u32(jwk.y);
    if(!x||!y)return deny();
    const raw=new Uint8Array(65);raw[0]=4;raw.set(x,1);raw.set(y,33);
    const rawHex=hexOf(raw);
    audit(key,{op:'gate1-key',kty:jwk.kty,crv:jwk.crv,x:jwk.x,y:jwk.y,raw_hex:rawHex});
    const object=Object.freeze(Object.create(null));
    keyData.set(object,raw);
    return object;
  };
  const verify=function(algorithm,payload,options,signature){
    if((this!==undefined&&this!==crypto)||arguments.length!==4)return deny();
    if(algorithm!=='sha256')return deny();
    if(!options||typeof options!=='object'||Array.isArray(options))return deny();
    if(Object.keys(options).sort().join(',')!=='dsaEncoding,key')return deny();
    if(options.dsaEncoding!=='ieee-p1363')return deny();
    const raw=keyData.get(options.key);
    const msg=data.get(payload),sig=data.get(signature);
    if(!raw||!msg||!sig)return deny();
    const result=verifySigned(raw,sig,msg);
    audit(key,{op:'gate1-verify',algorithm,dsa_encoding:options.dsaEncoding,
      data_hex:hexOf(msg),sig_hex:hexOf(sig),raw_hex:hexOf(raw),result});
    return result;
  };
  // Node's `crypto.verify` is synchronous; a closed pure-JS P-256 verifier
  // matches its IEEE-P1363 / SHA-256 shape without host crypto APIs.
  const P=0xffffffff00000001000000000000000000000000ffffffffffffffffffffffffn;
  const A=0xffffffff00000001000000000000000000000000fffffffffffffffffffffffcn;
  const B=0x5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604bn;
  const N=0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n;
  const Gx=0x6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296n;
  const Gy=0x4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5n;
  const mod=(x)=>((x%P)+P)%P;
  const invP=(x)=>{
    let a=mod(x),b=P,u=1n,v=0n;
    while(b!==0n){const q=a/b;[a,b]=[b,a-q*b];[u,v]=[v,u-q*v];}
    return mod(u);
  };
  const invN=(x)=>{
    let a=((x%N)+N)%N,b=N,u=1n,v=0n;
    while(b!==0n){const q=a/b;[a,b]=[b,a-q*b];[u,v]=[v,u-q*v];}
    return ((u%N)+N)%N;
  };
  const add=(p,q)=>{
    if(p===null)return q;
    if(q===null)return p;
    const [x1,y1]=p,[x2,y2]=q;
    if(x1===x2&&(y1+y2)%P===0n)return null;
    const lambda=x1===x2?(3n*x1*x1+A)*invP(2n*y1):(y2-y1)*invP(x2-x1);
    const x3=mod(lambda*lambda-x1-x2);
    return [x3,mod(lambda*(x1-x3)-y1)];
  };
  const mul=(k,p)=>{
    let out=null,base=p,scalar=k;
    while(scalar>0n){
      if(scalar&1n)out=add(out,base);
      base=add(base,base);scalar>>=1n;
    }
    return out;
  };
  const be=(bytes)=>{let n=0n;for(let i=0;i<bytes.length;i++)n=(n<<8n)|BigInt(bytes[i]);return n;};
  const sha256=(input)=>{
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
  const verifySigned=(raw,sig,msg)=>{
    if(raw.length!==65||raw[0]!==4||sig.length!==64)return false;
    const qx=be(raw.subarray(1,33)),qy=be(raw.subarray(33,65));
    if(qx>=P||qy>=P||mod(qy*qy-mod(qx*qx*qx+A*qx+B))!==0n)return false;
    const r=be(sig.subarray(0,32)),s=be(sig.subarray(32,64));
    if(r<1n||r>=N||s<1n||s>=N)return false;
    const z=be(sha256(msg));
    const w=invN(s),u1=((z*w)%N+N)%N,u2=((r*w)%N+N)%N;
    const point=add(mul(u1,[Gx,Gy]),mul(u2,[qx,qy]));
    return point!==null&&mod(point[0])===r;
  };
  const crypto=Object.freeze({createPublicKey,verify});
  Object.defineProperty(globalThis,'Buffer',{value:Buffer,writable:false,configurable:false});
  Object.defineProperty(globalThis,'__bentooGate1Crypto',{value:crypto,writable:false,configurable:false});
})();
