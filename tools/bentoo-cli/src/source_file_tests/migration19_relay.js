// SPDX-License-Identifier: MIT
// A private observer for the one unchanged, source-pinned relay check function.
(()=>{
  const key=__OBSERVER_KEY__,auditKey=__AUDIT_KEY__,profile=__PROFILE__;
  const apply=Reflect.apply,integer=Number.isSafeInteger;
  const sink=__bentooSourceFileAudit,refuse=__bentooUnsupportedAssert;
  let state=0,count=0,bad=0,tally;
  const deny=()=>refuse('relay observation requires its private registration, genuine helper calls and original tally');
  const observe=(token,original,getTally)=>{
    if(typeof token!=='string'||token!==key||state!==0||typeof original!=='function'||typeof getTally!=='function')return deny();
    const initial=apply(getTally,undefined,[]);
    if(!initial||initial.checks!==0||initial.failures!==0)return deny();
    tally=getTally;state=1;
    sink(auditKey,{op:'relay-helper-initialized',path:profile,helper:'ok/tally',count:0,failures:0});
    return function(...args){
      if(new.target||state!==1||count>=10000)return deny();
      count++;if(!args[0])bad++;
      return apply(original,this,args);
    };
  };
  const finish=token=>{
    if(typeof token!=='string'||token!==key||state!==1||count<1)return deny();
    const original=apply(tally,undefined,[]);
    if(!original||!integer(original.checks)||!integer(original.failures)||original.checks!==count||original.failures!==bad)return deny();
    state=2;
    sink(auditKey,{op:'relay-helper-finalized',path:profile,helper:'ok/tally',count,failures:bad});
    return {checks:count,failures:bad};
  };
  Object.defineProperties(globalThis,{
    __bentooRelayObserve:{value:observe,writable:false,configurable:false},
    __bentooRelayFinalize:{value:finish,writable:false,configurable:false},
  });
})();
