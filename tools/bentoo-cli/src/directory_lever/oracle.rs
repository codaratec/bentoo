// SPDX-License-Identifier: AGPL-3.0-only
// Complete original CLI: server/directory/lever.mjs; see its LICENSE.
//! Full unchanged original main/buildLever/signStatement over finite host IO.
//! Genuine Chrome P-256 signs every original request; Rust independently checks
//! signatures, exact command text, all output lines and 0/1/2/3 results.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::ecdsa::{signature::Verifier, Signature, SigningKey};
use serde_json::{json, Value};
use std::{collections::VecDeque, fs};

const FS: &str = r#"
let current=null,writes=[],reads=[];
const deny=name=>__dvDeny('lever finite fs '+name);
export async function readFile(path,encoding){if(!current||path!=='/owned/fixture.jwk'||encoding!=='utf8'||arguments.length!==2)return deny('read');reads.push(path);return current}
export async function writeFile(path,text,options){if(path!=='/owned/fresh.jwk'||typeof text!=='string'||options?.mode!==0o600||Object.keys(options).join(',')!=='mode')return deny('write');writes.push({path,text,mode:options.mode})}
export async function access(){return deny('devvars access')}
export async function unlink(){return deny('devvars unlink')}
export async function open(){return deny('logkeys CLI open')}
export const api=Object.freeze({start:key=>{current=key;writes=[];reads=[]},result:()=>({writes,reads})});
"#;
const URL:&str="export function pathToFileURL(path){if(path!=='')return __dvDeny('unexpected original CLI URL boundary');return Object.freeze({href:'file:///owned/not-an-original-cli'})}\n";
const ENTRY: &str = r#"
import {main} from './server/directory/lever.mjs';
import {verifyStatementSig,b64uEnc,b64uDec} from './kernel/src/statements.ts';
import {api,readFile as finiteRead} from './fs-seam.mjs';
export async function execute(input){
 api.start(input.key);const said=[],requests=[];let at=0;
 const key=JSON.parse(input.key),pub=b64uEnc(new Uint8Array([4,...b64uDec(key.x),...b64uDec(key.y)]));
 const io={now:()=>input.now,log:value=>said.push(value),fetch:async(url,options)=>{
   if(url!=='http://127.0.0.1:8787/v1/lever'||options?.method!=='POST'||options.headers?.['content-type']!=='application/json'||Object.keys(options.headers).join(',')!=='content-type'||Object.keys(options).sort().join(',')!=='body,headers,method')return __dvDeny('unexpected lever HTTP boundary');
   const request=JSON.parse(options.body);if(Object.keys(request).join(',')!=='cmd,sig'||typeof request.cmd!=='string'||typeof request.sig!=='string'||!await verifyStatementSig(pub,request.sig,request.cmd))return __dvDeny('original signed command');
   requests.push(request);const reply=input.replies[at++];if(!reply)return __dvDeny('unexpected original extra request');
   return {status:reply.status,json:async()=>{if(reply.invalidJSON)throw Error('fixture invalid JSON');if(typeof reply.rawBody==='string')return JSON.parse(reply.rawBody);return structuredClone(reply.body)}};
 }};
 const result=await main(input.args,io);
 return {result,said,requests,...api.result()};
}
export async function unexpected(input){try{await execute(input);return {threw:false}}catch(error){return {threw:true,name:error.name,message:String(error.message)}}}
export async function forbidden(){api.start('{}');await finiteRead('/outside','utf8')}
"#;

fn page(browser: &crate::browser::Browser, stage: &Path) -> crate::browser::Page {
    let driver = stage.join("lever-oracle.html");
    fs::write(
        &driver,
        "<!doctype html><meta charset=utf-8><title>original directory lever oracle</title>",
    )
    .unwrap();
    let mut page = browser.page().unwrap();
    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
        page.command(method, json!({})).unwrap();
    }
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )
    .unwrap();
    page.command(
        "Page.navigate",
        json!({"url":reqwest::Url::from_file_path(driver).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}
fn script(bundle: &str, input: &Value, operation: &str) -> String {
    format!(
        r#"
const denied=[],push=Array.prototype.push.bind(denied),__dvDeny=name=>{{push(String(name));throw Error('lever oracle denied '+name)}};
Object.defineProperty(self,'__dvDeny',{{value:__dvDeny,writable:false,configurable:false}});
Object.defineProperty(self,'process',{{value:Object.freeze({{argv:Object.freeze([])}}),writable:false,configurable:false}});
for(const name of ['fetch','importScripts','setTimeout','setInterval'])Object.defineProperty(self,name,{{value:()=>__dvDeny(name)}});
for(const name of ['Worker','WebSocket','XMLHttpRequest','EventSource','WebTransport','BroadcastChannel','MessageChannel'])Object.defineProperty(self,name,{{value:class{{constructor(){{__dvDeny(name)}}}}}});
{}
const original=await import(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}}))),input={};
{}
"#,
        crate::directory_devvars::node_jwk_host_adapter(),
        json!(bundle),
        input,
        operation
    )
}

fn args(op: &str, apply: bool) -> Vec<String> {
    let mut args = [
        "--directory",
        "http://127.0.0.1:8787",
        "--key",
        "/owned/fixture.jwk",
        "--id",
        "incident",
        op,
        "--t0",
        "1767225600000",
        "--t1",
        "1767312000000",
    ]
    .map(String::from)
    .to_vec();
    if apply {
        args.push("--apply".into())
    }
    args
}
fn reply(status: u16, body: Value) -> Value {
    json!({"status":status,"body":body})
}
fn fixtures() -> Vec<(&'static str, Vec<String>, Vec<Value>)> {
    let done = || {
        reply(
            200,
            json!({"next":null,"counts":{"visited":1,"certificates":"2","voids":true,"held":0}}),
        )
    };
    let mut iso = args("run", false);
    let i = iso.iter().position(|s| s == "--t0").unwrap();
    iso[i + 1] = "2026-01-01T01:30:00+01:30".into();
    let mut resume = args("run", true);
    resume.extend(["--cursor", "2026-01-01~", "--page", "2.5"].map(String::from));
    let mut real_resume = args("run", true);
    real_resume.extend(["--cursor", "2026-01-01~"].map(String::from));
    vec![
        ("dry-open", args("open", false), vec![done()]),
        ("dry-run-iso", iso, vec![done()]),
        (
            "dry-close-pages",
            args("close", false),
            vec![
                reply(
                    200,
                    json!({"next":"2026-01-01~","counts":{"visited":["5"],"mails":true}}),
                ),
                done(),
            ],
        ),
        (
            "apply-open",
            args("open", true),
            vec![reply(
                200,
                json!({"record":{"id":"incident","from":1767225600000u64,"to":null}}),
            )],
        ),
        (
            "apply-close-refusal",
            args("close", true),
            vec![reply(409, json!({"error":"closed"}))],
        ),
        (
            "run-resume-left",
            resume,
            vec![
                done(),
                reply(200, json!({"next":"2026-01-02~","counts":{"held":1}})),
                reply(200, json!({"next":null,"counts":{"mailFailed":2}})),
            ],
        ),
        (
            "run-resume-real",
            real_resume,
            vec![
                done(),
                reply(200, json!({"next":"2026-01-02~","counts":{"held":1}})),
                reply(200, json!({"next":null,"counts":{"mailFailed":2}})),
            ],
        ),
        (
            "plan-http-refusal",
            args("run", true),
            vec![reply(503, json!({"error":"unavailable"}))],
        ),
        (
            "cursor-stuck",
            args("run", true),
            vec![reply(200, json!({"next":""}))],
        ),
        (
            "invalid-json",
            args("run", false),
            vec![json!({"status":200,"invalidJSON":true})],
        ),
        (
            "malformed-after-unrepresentable-prefix",
            args("run", false),
            vec![json!({"status":200,"rawBody":r#"{"counts":{"visited":1e400,},"next":null}"#})],
        ),
        (
            "missing-next",
            args("run", true),
            vec![reply(200, json!({"counts":{"visited":9}}))],
        ),
        (
            "primitive-json",
            args("run", true),
            vec![reply(200, json!("not a page"))],
        ),
        (
            "count-coercion",
            args("run", false),
            vec![reply(
                200,
                json!({"next":null,"counts":{"visited":"0x20000000000001","accounts":"0b11","words":{},"reverts":[],"mails":["4"],"already":"not a number"}}),
            )],
        ),
        ("missing-directory", vec![], vec![]),
        (
            "missing-key",
            vec!["--directory".into(), "http://127.0.0.1:8787".into()],
            vec![],
        ),
        ("bad-operation", args("unknown", true), vec![]),
        ("keygen-no-out", vec!["keygen".into()], vec![]),
    ]
}
struct Replay<'a> {
    now: f64,
    replies: VecDeque<Value>,
    original: &'a [Value],
    commands: Vec<String>,
}
impl engine::Channel for Replay<'_> {
    fn now(&mut self) -> io::Result<f64> {
        Ok(self.now)
    }
    fn send(&mut self, c: engine::Command) -> io::Result<engine::Reply> {
        let i = self.commands.len();
        let original = self
            .original
            .get(i)
            .ok_or_else(|| invalid("native requested an extra oracle page"))?["cmd"]
            .as_str()
            .unwrap();
        let nonce = original.rsplit('.').next().unwrap();
        self.commands.push(c.text(self.now, nonce));
        let r = self
            .replies
            .pop_front()
            .ok_or_else(|| invalid("native used an extra oracle response"))?;
        Ok(engine::Reply {
            status: r["status"].as_u64().unwrap() as u16,
            body: if r["invalidJSON"] == true {
                json!({})
            } else if let Some(raw) = r["rawBody"].as_str() {
                http::decode_json(raw.as_bytes())?
            } else {
                r["body"].clone()
            },
        })
    }
}
fn compare(input: &Value, original: &Value, key: &SigningKey) {
    let args: Vec<String> = serde_json::from_value(input["args"].clone()).unwrap();
    let original_code = original["result"]["code"].as_u64().unwrap() as u8;
    let out = match options::parse(&args) {
        Ok(options::Parsed::Operate(o)) => {
            let requests = original["requests"].as_array().unwrap();
            let mut replay = Replay {
                now: input["now"].as_f64().unwrap(),
                replies: serde_json::from_value(input["replies"].clone()).unwrap(),
                original: requests,
                commands: vec![],
            };
            let out = engine::operate(&o, &mut replay).unwrap();
            assert_eq!(replay.commands.len(), requests.len());
            for (actual, expected) in replay.commands.iter().zip(requests) {
                assert_eq!(
                    actual,
                    expected["cmd"].as_str().unwrap(),
                    "complete original buildLever text"
                );
                let signature = Signature::from_slice(
                    &URL_SAFE_NO_PAD
                        .decode(expected["sig"].as_str().unwrap())
                        .unwrap(),
                )
                .unwrap();
                assert!(signature.normalize_s().is_none());
                key.verifying_key()
                    .verify(actual.as_bytes(), &signature)
                    .unwrap();
                let native = Signature::from_slice(
                    &URL_SAFE_NO_PAD.decode(crypto::sign(key, actual)).unwrap(),
                )
                .unwrap();
                key.verifying_key()
                    .verify(actual.as_bytes(), &native)
                    .unwrap();
            }
            out
        }
        Err(out) => out,
        _ => panic!("unexpected native fixture branch"),
    };
    assert_eq!(out.code, original_code);
    let said: Vec<String> = serde_json::from_value(original["said"].clone()).unwrap();
    assert_eq!(out.logs, said, "every original CLI output line");
    if let Some(totals) = out.totals {
        for (i, name) in engine::COUNTS.iter().enumerate() {
            assert_eq!(
                Some(totals[i]),
                original["result"]["totals"][name].as_f64(),
                "original total {name}"
            )
        }
    }
}

#[test]
#[ignore = "complete original directory CLI in genuine Chrome with finite loopback-shaped replies"]
fn lever_complete_original_cli_and_native_operator_match() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let bundle =
        crate::directory_devvars::bundle_original_lever(&root, &stage.path, ENTRY, FS, URL);
    let secret = p256::SecretKey::from_slice(&[7; 32]).unwrap();
    let jwk = serde_json::to_string(&crypto::jwk(&secret)).unwrap();
    let key = SigningKey::from_slice(&[7; 32]).unwrap();
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = page(&browser, &stage.path);
    let cases = fixtures();
    for (name, args, replies) in &cases {
        let input = json!({"args":args,"replies":replies,"key":jwk,"now":1767398400000u64});
        let result = crate::home_web_build::bounded_worker(
            &mut page,
            &script(
                &bundle,
                &input,
                "const result=await original.execute(input);__homeSend({ok:true,denied,result});",
            ),
        )
        .unwrap_or_else(|e| panic!("original CLI fixture {name}: {e}"));
        assert_eq!(result["ok"], true);
        compare(&input, &result["result"], &key);
    }
    // Replay one complete original apply/resume cassette through actual native
    // loopback POSTs. The fixture independently verifies every signature,
    // low-S/nonce/freshness; it never executes a worker/mail/revocation action.
    let (_, real_args, real_replies) = cases
        .iter()
        .find(|(name, _, _)| *name == "run-resume-real")
        .unwrap();
    let input = json!({"args":real_args,"replies":real_replies,"key":jwk,"now":1767398400000u64});
    let reference = crate::home_web_build::bounded_worker(
        &mut page,
        &script(
            &bundle,
            &input,
            "const result=await original.execute(input);__homeSend({ok:true,denied,result});",
        ),
    )
    .unwrap();
    let (_owned, path, inputs, native_key) = super::http_tests::fixture();
    let responses = real_replies
        .iter()
        .map(|v| {
            (
                v["status"].as_u64().unwrap() as u16,
                serde_json::to_string(&v["body"]).unwrap(),
            )
        })
        .collect();
    let server = super::http_tests::FixtureServer::new(&native_key, responses);
    let mut channel = http::Channel::new(&server.base, native_key, inputs).unwrap();
    let outcome = engine::operate(
        &super::http_tests::operation(&server.base, &path, "run", true, "2026-01-01~"),
        &mut channel,
    )
    .unwrap();
    assert_eq!(
        Some(u64::from(outcome.code)),
        reference["result"]["result"]["code"].as_u64()
    );
    let expected_logs: Vec<String> =
        serde_json::from_value(reference["result"]["said"].clone()).unwrap();
    assert_eq!(outcome.logs, expected_logs);
    let actual = server.requests.lock().unwrap();
    let expected = reference["result"]["requests"].as_array().unwrap();
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        let a = a["cmd"].as_str().unwrap().split('.').collect::<Vec<_>>();
        let b = b["cmd"].as_str().unwrap().split('.').collect::<Vec<_>>();
        assert_eq!(
            a[..7],
            b[..7],
            "actual loopback complete original op/id/window/cursor/page fields"
        );
    }
    drop(actual);
    let keygen = json!({"args":["keygen","--out","/owned/fresh.jwk"],"replies":[],"key":jwk,"now":1767398400000u64});
    let result = crate::home_web_build::bounded_worker(
        &mut page,
        &script(
            &bundle,
            &keygen,
            "const result=await original.execute(input);__homeSend({ok:true,denied,result});",
        ),
    )
    .unwrap();
    assert_eq!(result["result"]["result"]["code"], 0);
    let writes = result["result"]["writes"].as_array().unwrap();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0]["mode"], 384);
    let raw = writes[0]["text"].as_str().unwrap();
    let exported: Value = serde_json::from_str(raw).unwrap();
    let scalar = URL_SAFE_NO_PAD
        .decode(exported["d"].as_str().unwrap())
        .unwrap();
    let reconstructed = crypto::jwk(&p256::SecretKey::from_slice(&scalar).unwrap());
    assert!(
        serde_json::to_string(&reconstructed).unwrap() == raw,
        "complete original keygen JWK bytes differ"
    );
    let mut public = vec![4];
    public.extend(
        URL_SAFE_NO_PAD
            .decode(reconstructed["x"].as_str().unwrap())
            .unwrap(),
    );
    public.extend(
        URL_SAFE_NO_PAD
            .decode(reconstructed["y"].as_str().unwrap())
            .unwrap(),
    );
    assert_eq!(
        result["result"]["said"][0],
        format!(
            "wrote /owned/fresh.jwk; LEVER_PUBKEY = {}",
            URL_SAFE_NO_PAD.encode(public)
        )
    );
    // These are valid JavaScript JSON and explicitly NOT parity/admission
    // cases: Chrome can represent Infinity and lone UTF-16 code units; the
    // production Rust value model refuses them with an unsupported-domain error.
    for raw in [
        r#"{"counts":{"visited":1e400},"next":null}"#,
        r#"{"counts":{"visited":"\ud800"},"next":null}"#,
    ] {
        let input = json!({"args":args("run",false),"replies":[{"status":200,"rawBody":raw}],"key":jwk,"now":1767398400000u64});
        let actual = crate::home_web_build::bounded_worker(
            &mut page,
            &script(
                &bundle,
                &input,
                "const result=await original.execute(input);__homeSend({ok:true,denied,result});",
            ),
        )
        .unwrap();
        assert_eq!(
            actual["result"]["result"]["code"], 0,
            "complete original accepts this valid JS JSON"
        );
        let error = http::decode_json(raw.as_bytes())
            .err()
            .expect("native domain must be explicitly refused");
        assert!(error
            .to_string()
            .contains("outside the admitted Rust response representation"));
    }
    let unexpected = json!({"args":args("run",false),"replies":[reply(200,Value::Null)],"key":jwk,"now":1767398400000u64});
    let result = crate::home_web_build::bounded_worker(
        &mut page,
        &script(
            &bundle,
            &unexpected,
            "const result=await original.unexpected(input);__homeSend({ok:true,denied,result});",
        ),
    )
    .unwrap();
    assert_eq!(result["result"]["threw"], true);
    assert_eq!(result["result"]["name"], "TypeError");
    let mut replay = Replay {
        now: 1767398400000.0,
        replies: vec![reply(200, Value::Null)].into(),
        original: &[],
        commands: vec![],
    };
    let options::Parsed::Operate(o) =
        options::parse(&args("run", false)).unwrap_or_else(|_| panic!("fixture parse"))
    else {
        panic!("wrong branch")
    };
    let request = json!({"cmd":"lvr.plan.incident.1767225600000.1767312000000..25.1767398400000.abcdefghijklmnopqrstuvwx"});
    let original = [request];
    replay.original = &original;
    assert!(engine::operate(&o, &mut replay).is_err());
    let denied = crate::home_web_build::bounded_worker(
        &mut page,
        &script(
            &bundle,
            &json!({}),
            "try{await original.forbidden()}catch{};__homeSend({ok:true,denied});",
        ),
    )
    .err()
    .expect("caught unknown IO stays denied");
    assert!(denied.to_string().contains("undeclared capability"));
    println!("directory-lever: {} complete original normal-CLI cases, whole command/output/counts/status parity, original keygen bytes, genuine signatures and sticky unknown/null-JSON controls passed; no original drill/worker credit",cases.len());
}
