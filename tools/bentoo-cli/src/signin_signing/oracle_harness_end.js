const S0=await import(blobs.library);
const originalDescription=await S0.describeSignin({at:'2026-11-01T00:00:00.000Z'});
ok(JSON.stringify(originalDescription)===JSON.stringify(config.nativeDescription),'complete original helper exactly matches native description of actual resources');
ok(calls===config.cases.length,'all eight original process requests consumed fresh native plan/write executions');
ok(state.denied.length===0,`no original source capability was silently ignored: ${state.denied}`);
for(const url of Object.values(blobs))URL.revokeObjectURL(url);
delete globalThis.__homeSigningOracle;
__bentooDone({checks,failures});
