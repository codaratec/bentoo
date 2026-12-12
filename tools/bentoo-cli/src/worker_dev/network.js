// Local development only. Installed before all inlined modules; this policy
// serves the reviewed Workers rather than an adversarial JavaScript sandbox.
(()=>{
  const originalFetch=globalThis.fetch;
  const admitted=value=>{
    let url;
    try{url=new URL(typeof value==='string'||value instanceof URL?value:value.url)}catch{throw Error('local Worker fetch requires an absolute loopback URL')}
    if(!['http:','https:','ws:','wss:'].includes(url.protocol)||!(url.hostname==='[::1]'||/^127(?:\.[0-9]{1,3}){3}$/.test(url.hostname))||url.username||url.password)throw Error('external network is disabled in local Worker development');
    return url;
  };
  Object.defineProperty(globalThis,'fetch',{value:function(input,init){admitted(input);return Reflect.apply(originalFetch,globalThis,[input,init])},writable:false,configurable:false});
  if(typeof globalThis.WebSocket==='function'){
    const OriginalWebSocket=globalThis.WebSocket;
    Object.defineProperty(globalThis,'WebSocket',{value:new Proxy(OriginalWebSocket,{construct(target,args,newTarget){admitted(args[0]);return Reflect.construct(target,args,newTarget)}}),writable:false,configurable:false});
  }
})();
