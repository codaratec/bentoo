// SPDX-License-Identifier: MIT
// Private bootstrap for five source-pinned const-arrow check helpers only.
(()=>{
  const key=__OBSERVER_KEY__,auditKey=__AUDIT_KEY__,profile=__PROFILE__,helper=__HELPER__,condition=__CONDITION_INDEX__;
  const apply=Reflect.apply,integer=Number.isSafeInteger;
  const sink=__bentooSourceFileAudit,refuse=__bentooUnsupportedAssert;
  let state=0,count=0,bad=0;
  const deny=()=>refuse('source const-helper observation requires its private one-shot registration and original counters');
  const wrap=(token,original)=>{
    if(typeof token!=='string'||token!==key||state!==0||typeof original!=='function')return deny();
    state=1;sink(auditKey,{op:'source-helper-initialized',path:profile,helper,count:0,failures:0});
    return function(...args){
      if(new.target||state!==1||count>=10000)return deny();
      count++;if(!args[condition])bad++;
      return apply(original,this,args);
    };
  };
  const finish=(token,failures)=>{
    if(typeof token!=='string'||token!==key||state!==1||!integer(failures)||failures<0||failures!==bad||count<1)return deny();
    state=2;sink(auditKey,{op:'source-helper-finalized',path:profile,helper,count,failures});
    return {checks:count,failures};
  };
  Object.defineProperties(globalThis,{
    __bentooSourceConstHelperWrap:{value:wrap,writable:false,configurable:false},
    __bentooSourceConstHelperFinish:{value:finish,writable:false,configurable:false},
  });
})();
