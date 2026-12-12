// SPDX-License-Identifier: MIT
//! Independent Rust codec vectors and actual Chrome capability failures.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

#[test]
#[ignore = "requires native esbuild/Chrome; exercises bytes without a Node process"]
fn chrome_base64url_byte_capability_and_readonly_controls() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tools = deps::prepare(&root).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let browser = Browser::launch().unwrap();
    let rows = (0..=257)
        .map(|length| {
            let bytes = (0..length)
                .map(|i| ((i * 73 + length * 19) % 256) as u8)
                .collect::<Vec<_>>();
            json!({"bytes":bytes,"encoded":URL_SAFE_NO_PAD.encode(&bytes)})
        })
        .collect::<Vec<_>>();
    let body = format!(
        r#"
const rows={};
for (const row of rows) {{
 const source=new Uint8Array(row.bytes), b=Buffer.from(source);
 strict.equal(b.length,source.length);strict.equal(b.toString('base64url'),row.encoded);
 strict.deepEqual([...new Uint8Array(Buffer.from(row.encoded,'base64url'))],row.bytes);
 strict.deepEqual(Array.from(b),row.bytes);
 strict.ok(b.equals(Buffer.from(b)));
 if(source.length){{const before=source[0];source[0]^=255;strict.equal(b[0],before)}}
 strict.equal(b[source.length],undefined);
}}
const examples=[['',[]],['YQ',[97]],['YR',[97]],['YQ==',[97]],['YQ===AAAA',[97]],[' Y\nQ\t',[97]],['A',[]],['AA',[0]],['AAA',[0,0]],['AAAAA',[0,0,0]],['-_8',[251,255]],['+/8=',[251,255]],['__',[255]],['=AAAA',[]]];
for(const [s,expected] of examples)strict.deepEqual([...new Uint8Array(Buffer.from(s,'BASE64URL'))],expected);
strict.equal(Buffer.from('hé😀\ufeff').toString('base64url'),'aMOp8J-YgO-7vw');
strict.equal(Buffer.from('77u_aMOp8J-YgA','base64url').toString(),'\ufeffhé😀');
strict.equal(Buffer.from(new Uint8Array([255,254,0,239,191,189])).toString(),'��\0�');
strict.equal(Buffer.from('\ud800').toString('base64url'),'77-9');
"#,
        serde_json::to_string(&rows).unwrap()
    );
    let bundle = tests::assertion_control_bundle(&tools.esbuild, &stage.path, &body);
    let (result, verdict) = execute_worker(&browser, &stage.path, &bundle, 1, true).unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert!(result["results"][0]["nodeAssertions"].as_u64().unwrap() > 1500);
    for body in [
        "try{Buffer.from('Y$Q','base64url')}catch{}",
        "try{Buffer.from('YQé','base64url')}catch{}",
        "try{Buffer.from('YQ😀','base64url')}catch{}",
        "try{Buffer.byteLength('YQ','base64url')}catch{}",
        "try{Buffer.from('YQ','base64')}catch{}",
        "try{Buffer.from('x','hex')}catch{}",
        "try{Buffer.from(new ArrayBuffer(8))}catch{}",
        "try{Buffer.from([1,2])}catch{}",
        "try{Buffer.from('x')[0]=2}catch{}",
        "try{delete Buffer.from('x')[0]}catch{}",
        "try{Object.defineProperty(Buffer.from('x'),'0',{value:1})}catch{}",
        "try{Object.setPrototypeOf(Buffer.from('x'),{})}catch{}",
        "try{Object.keys(Buffer.from('x'))}catch{}",
        "try{Object.getPrototypeOf(Buffer.from('x'))}catch{}",
        "try{Object.getOwnPropertyDescriptor(Buffer.from('x'),'0')}catch{}",
        "try{Buffer.from('x').fill(0)}catch{}",
        "try{Buffer.from('x').toString('latin1')}catch{}",
        "try{Buffer.from(new Uint8Array(8*1024*1024+1))}catch{}",
        "try{Buffer.from('x'.repeat(8*1024*1024+1))}catch{}",
        "try{Buffer.from('é'.repeat(4*1024*1024+1))}catch{}",
    ] {
        let bundle = tests::assertion_control_bundle(&tools.esbuild, &stage.path, body);
        let (result, verdict) = execute_worker(&browser, &stage.path, &bundle, 1, true).unwrap();
        assert!(
            verdict.is_err(),
            "caught unsupported byte capability passed: {body}: {result}"
        );
        assert!(
            result["results"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["error"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("unsupported assertion capability:"))),
            "{body}: {result}"
        );
    }
}

#[test]
#[ignore = "requires native esbuild/Chrome; validates private source-file evidence transport"]
fn chrome_source_file_audit_transport_authentication_and_bounds() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tools = deps::prepare(&root).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let browser = Browser::launch().unwrap();
    let token = terminal_registration_token().unwrap();
    let frame=format!("__bentooEmit({{kind:'source-file-audit',capability:{},seq:1,op:'readFileSync',path:'file:///fixture.txt'}});",serde_json::to_string(&token).unwrap());
    let bundle = tests::assertion_control_bundle(&tools.esbuild, &stage.path, "strict.ok(true)");
    let (result, verdict) = execute_worker_with_terminal_audit(
        &browser,
        &stage.path,
        &bundle,
        1,
        false,
        "UTC",
        WorkerAudit {
            terminal_token: None,
            trusted_bootstrap: &frame,
            audit_token: Some(&token),
            reviewed_skip_note: None,
        },
    )
    .unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(
        result["fileAudits"],
        json!([{"kind":"source-file-audit","seq":1,"op":"readFileSync","path":"file:///fixture.txt"}])
    );
    assert!(!result.to_string().contains(&token));
    for bootstrap in [
        "__bentooEmit({kind:'source-file-audit',capability:'wrong',seq:1});".to_string(),
        "__bentooEmit({kind:'source-file-audit',seq:1});".to_string(),
        format!("for(let i=0;i<10001;i++){{{frame}}}"),
        format!(
            "__bentooEmit({{kind:'source-file-audit',capability:{},data:'x'.repeat(1024*1024)}});",
            serde_json::to_string(&token).unwrap()
        ),
    ] {
        let (result, verdict) = execute_worker_with_terminal_audit(
            &browser,
            &stage.path,
            &bundle,
            1,
            false,
            "UTC",
            WorkerAudit {
                terminal_token: None,
                trusted_bootstrap: &bootstrap,
                audit_token: Some(&token),
                reviewed_skip_note: None,
            },
        )
        .unwrap();
        assert!(verdict.is_err(), "bad audit transport passed: {result}");
        assert!(!result["errors"].as_array().unwrap().is_empty());
        assert!(result["fileAudits"].as_array().unwrap().len() <= 10000);
    }
    let forged = tests::assertion_control_bundle(
        &tools.esbuild,
        &stage.path,
        "__bentooDone({kind:'source-file-audit',seq:1,path:'file:///fixture.txt'});strict.ok(true)",
    );
    let (result, verdict) = execute_worker_with_terminal_audit(
        &browser,
        &stage.path,
        &forged,
        1,
        false,
        "UTC",
        WorkerAudit {
            terminal_token: None,
            trusted_bootstrap: "/* evidence mode */",
            audit_token: Some(&token),
            reviewed_skip_note: None,
        },
    )
    .unwrap();
    assert!(
        verdict.is_err(),
        "public completion forged private evidence: {result}"
    );
    assert!(result["fileAudits"].as_array().unwrap().is_empty());
    let (result, verdict) = execute_worker(&browser, &stage.path, &forged, 1, false).unwrap();
    assert!(
        verdict.is_err(),
        "ordinary rigs must reject audit-shaped extra messages: {result}"
    );
    assert!(result.get("fileAudits").is_none());
    assert!(execute_worker_with_terminal_audit(
        &browser,
        &stage.path,
        &bundle,
        1,
        false,
        "UTC",
        WorkerAudit {
            terminal_token: None,
            trusted_bootstrap: &frame,
            audit_token: None,
            reviewed_skip_note: None
        }
    )
    .is_err());
}
