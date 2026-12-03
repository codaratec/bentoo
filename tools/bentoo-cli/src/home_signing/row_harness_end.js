for(const[name,fn]of Object.entries(ROWS)){console.log(`=== ${name}`);fn()}
ok(n===config.cases.length,'every ordered request consumed its own fresh native execution');
ok(s.denied.length===0,`no unknown finite capability: ${s.denied}`);
ok(Object.keys(s.writes).length===2,'both original temporary status writes exactly match actual native inputs');
delete globalThis.__homeSigningOracle;
__bentooDone({checks,failures});
