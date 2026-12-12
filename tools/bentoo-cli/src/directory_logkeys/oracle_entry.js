// SPDX-License-Identifier: AGPL-3.0-only
import {mintLogKeys} from './server/directory/logkeys.mjs';
import {b64uDec,b64uEnc} from './kernel/src/statements.ts';
import {publicKey} from './server/directory/src/vrf.js';
import {vkeyOf} from './server/directory/src/rosterlog.js';
import {api} from './fs-seam.mjs';
export const result=api.result,rejectUnknown=api.rejectUnknown;
export const mint=mintLogKeys;
export async function checkNative(secret,vkey,vrfPub,name){
 const jwk=JSON.parse(secret.LOG_KEY_JWK),pub=b64uDec(jwk.x),vrf=b64uDec(secret.VRF_KEY);
 const signing=await crypto.subtle.importKey('jwk',jwk,{name:'Ed25519'},false,['sign']);
 const verifying=await crypto.subtle.importKey('raw',pub,{name:'Ed25519'},false,['verify']);
 const message=new TextEncoder().encode('owned logkeys independent browser check');
 const sig=await crypto.subtle.sign('Ed25519',signing,message);
 return {signature:await crypto.subtle.verify('Ed25519',verifying,sig,message),vkey:await vkeyOf(name,1,pub),vrfPub:b64uEnc(publicKey(vrf)),expectedVkey:vkey,expectedVrf:vrfPub};
}
