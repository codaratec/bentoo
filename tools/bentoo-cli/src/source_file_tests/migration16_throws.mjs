// SPDX-License-Identifier: MIT
// ONLY the full-source-pinned rust-runtime profile, not the previous facade.
// Node v24 assert.throws uses a RegExp on String(actual), including its name:
// https://github.com/nodejs/node/blob/v24.0.0/lib/assert.js
import base from './assert-strict.ts';
const apply=Reflect.apply, prototype=Object.getPrototypeOf, names=Object.getOwnPropertyNames;
const symbols=Object.getOwnPropertySymbols, descriptor=Object.getOwnPropertyDescriptor;
const rePrototype=RegExp.prototype, reExec=rePrototype.exec;
const reSource=descriptor(rePrototype,'source').get, reFlags=descriptor(rePrototype,'flags').get;
const stringify=String, count=globalThis.__bentooCountAssert, refuse=globalThis.__bentooUnsupportedAssert;
class AssertionError extends Error {
  constructor(actual,expected,message){super(message);this.name='AssertionError';this.code='ERR_ASSERTION';this.actual=actual;this.expected=expected;this.operator='throws';this.generatedMessage=true;}
}
function throws(fn,expected){
  let admitted=false;
  try{
    admitted=arguments.length===2&&typeof fn==='function'&&prototype(expected)===rePrototype
      &&names(expected).length===1&&names(expected)[0]==='lastIndex'&&symbols(expected).length===0
      &&apply(reSource,expected,[])==='disposed'&&apply(reFlags,expected,[])==='';
  }catch{}
  if(!admitted)return refuse('rust-runtime throws admits only (function, /disposed/)');
  count();
  let didThrow=false,actual;
  try{fn()}catch(error){didThrow=true;actual=error;}
  if(!didThrow)throw new AssertionError(undefined,expected,'Missing expected exception');
  if(apply(reExec,expected,[stringify(actual)])===null)
    throw new AssertionError(actual,expected,'The input did not match the regular expression /disposed/');
}
const deny=()=>refuse('rust-runtime assertion capability is read-only');
export default new Proxy(base,{
  get(target,key,receiver){return key==='throws'?throws:Reflect.get(target,key,receiver)},
  set:deny,defineProperty:deny,deleteProperty:deny,setPrototypeOf:deny,
});
