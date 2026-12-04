// SPDX-License-Identifier: AGPL-3.0-only
// Test-only host adapter for server/directory/lever.mjs; see its LICENSE.
//! Preserve Node's observable EC JWK property order while retaining every
//! actual Chrome WebCrypto key/value. No Node executable or crypto replacement.

// Reviewed official Node v24.11.1 source, exact upstream raw UTF-8 file SHAs:
// https://raw.githubusercontent.com/nodejs/node/v24.11.1/lib/internal/crypto/webcrypto.js
// e7e3ae848d2bc4bab0e98196dced81fbda1b73bed69b2ff72de0f848694a6620
// exportKeyJWK (550..628): key_ops/ext are inserted before exportJwk.
// https://raw.githubusercontent.com/nodejs/node/v24.11.1/src/crypto/crypto_ec.cc
// e8717902d2383baf48e1cb9e4f908ac56123e9643abcd859646abbc655c5dcaa
// ExportJWKEcKey (642..717): append kty/x/y/crv/d, in that exact order.
// The adapter implements only this host dictionary-order boundary. It neither
// synthesizes public/private bytes nor modifies the original program or rig.
pub(super) const ADAPTER: &str = r#"
const __dvSubtle=crypto.subtle,__dvNativeExport=crypto.subtle.exportKey.bind(crypto.subtle);
const __dvHostEvidence=[],__dvRecordHost=Array.prototype.push.bind(__dvHostEvidence);
const __dvOwnKeys=Reflect.ownKeys,__dvDescriptors=Object.getOwnPropertyDescriptors,__dvObjectIs=Object.is,__dvArray=Array.isArray;
function __dvNodeP256Jwk(key,jwk){
 const keys=__dvOwnKeys(jwk),descriptors=__dvDescriptors(jwk);
 const expected=['crv','d','ext','key_ops','kty','x','y'];
 if(!(key instanceof CryptoKey)||key.type!=='private'||key.algorithm.name!=='ECDSA'||key.algorithm.namedCurve!=='P-256'||key.extractable!==true||key.usages.length!==1||key.usages[0]!=='sign'||keys.length!==7||expected.some(name=>!keys.includes(name)||!('value'in descriptors[name])||!descriptors[name].enumerable))return __dvDeny('unexpected P-256 private export shape');
 if(jwk.kty!=='EC'||jwk.crv!=='P-256'||jwk.ext!==key.extractable||!__dvArray(jwk.key_ops)||jwk.key_ops.length!==1||jwk.key_ops[0]!==key.usages[0]||['x','y','d'].some(name=>typeof jwk[name]!=='string'||!/^[A-Za-z0-9_-]{43}$/.test(jwk[name])))return __dvDeny('unexpected P-256 private export members');
 const out={key_ops:jwk.key_ops,ext:jwk.ext,kty:jwk.kty,x:jwk.x,y:jwk.y,crv:jwk.crv,d:jwk.d};
 const sameValues=expected.every(name=>__dvObjectIs(out[name],jwk[name]));
 if(!sameValues)return __dvDeny('P-256 host adapter changed a member value');
 __dvRecordHost({browserOrder:keys.join(','),nodeOrder:__dvOwnKeys(out).join(','),sameValues});
 return out;
}
Object.defineProperty(__dvSubtle,'exportKey',{value:async function(format,key){
 if(this!==__dvSubtle||arguments.length!==2)return __dvDeny('unexpected exportKey receiver/arity');
 const actual=await __dvNativeExport(format,key);
 if(format==='jwk'&&key.type==='private'&&key.algorithm.name==='ECDSA'&&key.algorithm.namedCurve==='P-256')return __dvNodeP256Jwk(key,actual);
 return actual;
},writable:false,configurable:false});
"#;
