// SPDX-License-Identifier: AGPL-3.0-only
// Original directory program: server/directory/lever.mjs and logkeys.mjs;
// see server/directory/LICENSE. The unchanged scripts/test-directory-lever.ts
// assertions retain that original file's separate MIT license.
//! Complete original lever devvars program and the seven original DV assertions.
//! Only Node fs/url boundaries are finite in-memory adapters. Chrome performs
//! the original WebCrypto minting; Rust independently derives both output files
//! from those fixture seeds. No original program/rig assertion is rewritten.
use super::*;
#[path = "oracle_graph.rs"]
mod graph;
#[path = "oracle_node_host.rs"]
mod node_host;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::{
    elliptic_curve::{sec1::ToEncodedPoint, zeroize::Zeroizing},
    SecretKey,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, process::Command};

fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}

const FS: &str = r#"
const files=new Map(),captures=[],writes=[],rows=[];
let directoryMade=false;
const bad=name=>__dvDeny('original devvars fs '+name);
const allowed=new Set(['.dev.vars','drill-key.jwk','other-key.jwk','other.vars','one','raced-key.jwk','raced.vars']);
function path(p){if(typeof p!=='string'||!directoryMade||!p.startsWith('/owned/lever-devvars-1/')||!allowed.has(p.slice('/owned/lever-devvars-1/'.length)))return bad('path');return p}
function missing(p){return Object.assign(Error('ENOENT'),{code:'ENOENT',path:p})}
function collision(p){return Object.assign(Error('EEXIST'),{code:'EEXIST',path:p})}
export async function access(p){path(p);if(!files.has(p))throw missing(p)}
export async function readFile(){return bad('undeclared asynchronous read')}
export async function writeFile(p,text,options){path(p);if(typeof text!=='string'||options?.mode!==0o600||options?.flag!=='wx'||Object.keys(options).sort().join(',')!=='flag,mode')return bad('write options');if(files.has(p))throw collision(p);files.set(p,{text,mode:0o600});captures.push({path:p,text,mode:0o600});writes.push(p)}
export async function unlink(p){path(p);if(!files.delete(p))throw missing(p)}
export async function open(){return bad('logkeys CLI file open')}
export const api=Object.freeze({
 tmpdir:()=>'/owned',
 join:(...parts)=>{if(parts.some(p=>typeof p!=='string'||p.includes('\\')||p.includes('..')||p.includes('\0')))return bad('join');const p=parts.join('/');if(p!=='/owned/lever-devvars-'&&!p.startsWith('/owned/lever-devvars-1/'))return bad('join scope');return p},
 mkdtempSync:p=>{if(p!=='/owned/lever-devvars-'||directoryMade)return bad('mkdtemp');directoryMade=true;return '/owned/lever-devvars-1'},
 existsSync:p=>{path(p);return files.has(p)},
 readFileSync:(p,encoding)=>{path(p);if(encoding!=='utf8')return bad('read encoding');if(!files.has(p))throw missing(p);return files.get(p).text},
 statSync:p=>{path(p);if(!files.has(p))throw missing(p);return {mode:files.get(p).mode}},
 rmSync:(p,options)=>{if(p!=='/owned/lever-devvars-1'||options?.recursive!==true||options?.force!==true)return bad('rm');files.clear()},
 row:(name,pass,message)=>{if(name!=='DV'||typeof pass!=='boolean'||typeof message!=='string')return bad('original row shape');rows.push({name,pass,message})},
 result:()=>({rows,captures,writes,remaining:files.size}),
 rejectUnknown:()=>readFile('/not-owned','utf8')
});
"#;
// logkeys.mjs performs this comparison even when imported as a library. Its
// original top-level await and entrypoint guard remain in the ESM bundle.
const URL: &str = "export function pathToFileURL(path){if(path!=='')return __dvDeny('unexpected original CLI URL boundary');return Object.freeze({href:'file:///owned/not-an-original-cli'})}\n";

fn entry(root: &Path) -> String {
    let source = fs::read_to_string(root.join("scripts/test-directory-lever.ts"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(
        hash(&source),
        "89fb4fafe0d09a77e562f38fb3519255787a66af4136c8da9bfc84b6c043a138",
        "complete original directory lever rig source"
    );
    let start = source.find("// DV (security round").unwrap();
    let end = source[start..].find("// D1 (").unwrap() + start;
    let block = &source[start..end];
    assert_eq!(
        hash(block),
        "c9b2c5898fe993c935b73cb58362f0fc1c3612efa43ffe51234dce9ebdb05d23",
        "all seven unmodified original devvars assertions"
    );
    format!(
        r#"
import {{main as leverMain}} from './server/directory/lever.mjs';
import {{b64uEnc,b64uDec}} from './kernel/src/statements.ts';
import {{publicKey}} from './server/directory/src/vrf.js';
import {{api}} from './fs-seam.mjs';
const {{mkdtempSync,join,tmpdir,existsSync,readFileSync,statSync,rmSync,row}}=api;
export async function execute(){{
{block}
const result=api.result();
const firstVars=result.captures.find(v=>v.path.endsWith('/.dev.vars')).text;
const fields=Object.fromEntries(firstVars.trimEnd().split('\n').map(line=>{{const i=line.indexOf('=');let value=line.slice(i+1);if(value.startsWith("'"))value=value.slice(1,-1);return [line.slice(0,i),value]}}));
return {{...result,vrfPublic:b64uEnc(publicKey(b64uDec(fields.VRF_KEY)))}};
}}
export async function missing(){{const logs=[];const result=await leverMain(['devvars'],{{log:message=>logs.push(message)}});return {{...result,logs}}}}
export const rejectUnknown=api.rejectUnknown;
"#
    )
}

fn bundle(root: &Path, stage: &Path) -> String {
    bundle_original_lever(root, stage, &entry(root), FS, URL)
}
pub(crate) fn node_jwk_host_adapter() -> &'static str {
    node_host::ADAPTER
}
/// Only test-owned finite boundaries vary; the complete original graph and all
/// archive/SWC/metadata/input checks remain exactly the shared authority.
pub(crate) fn bundle_original_lever(
    root: &Path,
    stage: &Path,
    entry_source: &str,
    fs_source: &str,
    url_source: &str,
) -> String {
    bundle_original_directory(root, stage, entry_source, fs_source, url_source, true)
}

/// The complete logkeys CLI shares the same original source snapshot and
/// finite compiler boundaries, but must not execute the unrelated lever CLI.
pub(crate) fn bundle_original_logkeys(
    root: &Path,
    stage: &Path,
    entry_source: &str,
    fs_source: &str,
    url_source: &str,
) -> String {
    bundle_original_directory(root, stage, entry_source, fs_source, url_source, false)
}

fn bundle_original_directory(
    root: &Path,
    stage: &Path,
    entry_source: &str,
    fs_source: &str,
    url_source: &str,
    lever: bool,
) -> String {
    let graph = graph::Graph::capture(root).unwrap();
    graph.copy(stage).unwrap();
    let mut own = BTreeMap::new();
    for (name, body) in [
        ("fs-seam.mjs", fs_source.to_string()),
        ("url-seam.mjs", url_source.to_string()),
        ("entry.ts", entry_source.to_string()),
        ("empty.json", "{\"compilerOptions\":{}}".into()),
    ] {
        fs::write(stage.join(name), &body).unwrap();
        own.insert(name.to_string(), hash(body));
    }
    let tools = crate::deps::prepare(root).unwrap();
    assert_eq!(
        hash(fs::read(&tools.esbuild).unwrap()),
        tools.esbuild_sha256,
        "SRI archive native Go compiler"
    );
    let result = Command::new(&tools.esbuild)
        .current_dir(stage)
        .args([
            "entry.ts",
            "--bundle",
            "--platform=browser",
            "--format=esm",
            "--target=es2022",
            "--tsconfig=empty.json",
            "--alias:node:fs/promises=./fs-seam.mjs",
            "--alias:node:url=./url-seam.mjs",
            "--metafile=meta.json",
            "--outfile=original.js",
            "--log-level=error",
        ])
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "original devvars native Go bundling: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let metadata: Value =
        serde_json::from_slice(&fs::read(stage.join("meta.json")).unwrap()).unwrap();
    let inputs = metadata["inputs"]
        .as_object()
        .filter(|v| !v.is_empty())
        .expect("actual original source graph");
    assert_eq!(inputs.contains_key("server/directory/lever.mjs"), lever);
    assert!(inputs.contains_key("server/directory/logkeys.mjs"));
    for name in inputs.keys() {
        assert!(
            !name.contains(['\\', ':']) && !name.split('/').any(|v| matches!(v, ".." | "")),
            "relative compiler graph"
        );
        assert!(
            graph.files.contains_key(name) || own.contains_key(name),
            "unreviewed compiler input: {name}"
        );
    }
    graph.verify(stage).unwrap();
    for (name, pin) in own {
        assert_eq!(hash(fs::read(stage.join(name)).unwrap()), pin);
    }
    assert_eq!(
        hash(fs::read(&tools.esbuild).unwrap()),
        tools.esbuild_sha256
    );
    fs::read_to_string(stage.join("original.js")).unwrap()
}

#[test]
fn devvars_original_default_boundary_bytes_remain_exact() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    assert_eq!(
        hash(FS),
        "430801c67f2ebec5c117ddb8acb8790942a7bffbf3617da3e5baa9d17d4d4b23"
    );
    assert_eq!(
        hash(URL),
        "5d923d94254be14abb83b561ab8b2cd3a315bdd3b7bac595b18c9e8b9fad3d87"
    );
    assert_eq!(
        hash(entry(&root)),
        "6079de4c7c8a63c95795bd639879ddb89fba141af3e4b0aca1453129535a5ead"
    );
}

fn driver(browser: &crate::browser::Browser, stage: &Path) -> crate::browser::Page {
    let html = stage.join("oracle.html");
    fs::write(
        &html,
        "<!doctype html><meta charset=utf-8><title>directory devvars original oracle</title>",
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
        json!({"url":reqwest::Url::from_file_path(html).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}
fn script(bundle: &str, tail: &str) -> String {
    format!(
        r#"
const denied=[],recordDenied=Array.prototype.push.bind(denied);
const __dvDeny=name=>{{recordDenied(String(name));throw Error('devvars oracle undeclared capability: '+name)}};
Object.defineProperty(self,'__dvDeny',{{value:__dvDeny,writable:false,configurable:false}});
Object.defineProperty(self,'process',{{value:Object.freeze({{argv:Object.freeze([])}}),writable:false,configurable:false}});
for(const name of ['fetch','importScripts','setTimeout','setInterval','requestAnimationFrame','requestIdleCallback'])Object.defineProperty(self,name,{{value:()=>__dvDeny(name)}});
for(const name of ['Worker','WebSocket','XMLHttpRequest','EventSource','WebTransport','BroadcastChannel','MessageChannel'])Object.defineProperty(self,name,{{value:class{{constructor(){{__dvDeny(name)}}}}}});
{}
const DirectoryDevvarsOracle=await import(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}})));
{tail}
"#,
        node_host::ADAPTER,
        json!(bundle)
    )
}

fn decode(value: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(value).unwrap()
}
fn scalar(value: &Value) -> SecretKey {
    SecretKey::from_slice(&decode(value["d"].as_str().unwrap())).unwrap()
}
fn compare_complete_files(result: &Value) {
    let captured = result["captures"].as_array().unwrap();
    let key = captured
        .iter()
        .find(|v| v["path"].as_str().unwrap().ends_with("/drill-key.jwk"))
        .unwrap()["text"]
        .as_str()
        .unwrap();
    let vars = captured
        .iter()
        .find(|v| v["path"].as_str().unwrap().ends_with("/.dev.vars"))
        .unwrap()["text"]
        .as_str()
        .unwrap();
    let fields: BTreeMap<_, _> = vars
        .lines()
        .map(|line| {
            let (k, v) = line.split_once('=').unwrap();
            (
                k,
                v.strip_prefix('\'')
                    .and_then(|v| v.strip_suffix('\''))
                    .unwrap_or(v),
            )
        })
        .collect();
    let directory: Value = serde_json::from_str(fields["DIR_KEY_JWK"]).unwrap();
    let drill: Value = serde_json::from_str(key).unwrap();
    let log: Value = serde_json::from_str(fields["LOG_KEY_JWK"]).unwrap();
    let material = keys::Material {
        directory: scalar(&directory),
        drill: scalar(&drill),
        challenge: Zeroizing::new(decode(fields["CHALLENGE_KEY"]).try_into().unwrap()),
        log_seed: Zeroizing::new(decode(log["d"].as_str().unwrap()).try_into().unwrap()),
        vrf: SecretKey::from_slice(&decode(fields["VRF_KEY"])).unwrap(),
    };
    let expected = material.files().unwrap();
    assert!(
        expected.key.as_slice() == key.as_bytes(),
        "complete original drill JWK bytes differ: originalSHA={} nativeSHA={}",
        hash(key),
        hash(&expected.key)
    );
    assert!(
        expected.vars.as_slice() == vars.as_bytes(),
        "complete original devvars bytes differ: originalSHA={} nativeSHA={}",
        hash(vars),
        hash(&expected.vars)
    );
    assert_eq!(
        hash(decode(result["vrfPublic"].as_str().unwrap())),
        hash(material.vrf.public_key().to_encoded_point(true).as_bytes()),
        "original VRF curve implementation vs independent native P-256"
    );
}

#[test]
#[ignore = "complete original program and seven unchanged DV assertions in native Chrome"]
fn directory_devvars_complete_original_program_and_seven_original_assertions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let source = bundle(&root, &stage.path);
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = driver(&browser, &stage.path);
    let result=crate::home_web_build::bounded_worker(&mut page,&script(&source,"const result=await DirectoryDevvarsOracle.execute();__homeSend({ok:true,denied,result,host:__dvHostEvidence});")).unwrap();
    let host = result["host"]
        .as_array()
        .filter(|v| !v.is_empty())
        .expect("actual original P-256 exports");
    for export in host {
        assert_eq!(
            export["sameValues"], true,
            "host adaptation preserves every genuine crypto member"
        );
        assert_eq!(export["nodeOrder"], "key_ops,ext,kty,x,y,crv,d");
        assert_ne!(
            export["browserOrder"], export["nodeOrder"],
            "actual Chrome/Node host dictionary-order difference"
        );
    }
    let result = &result["result"];
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    for row in rows {
        assert_eq!(row["name"], "DV");
        assert_eq!(
            row["pass"], true,
            "original DV assertion: {}",
            row["message"]
        );
    }
    assert_eq!(result["remaining"], 0);
    compare_complete_files(result);
    let missing=crate::home_web_build::bounded_worker(&mut page,&script(&source,"const result=await DirectoryDevvarsOracle.missing();__homeSend({ok:true,denied,result});")).unwrap();
    assert_eq!(missing["result"]["code"], 2);
    assert_eq!(missing["result"]["logs"][0], USAGE);
    let refused=crate::home_web_build::bounded_worker(&mut page,&script(&source,"try{await DirectoryDevvarsOracle.rejectUnknown()}catch{};__homeSend({ok:true,denied});"));
    assert!(refused
        .expect_err("caught unknown original IO must remain denied")
        .to_string()
        .contains("undeclared capability"));
    for mutation in [
        "actual.extra='unreviewed'",
        "actual.ext=false",
        "actual.key_ops=['verify']",
    ] {
        let tail = format!("const key=await crypto.subtle.generateKey({{name:'ECDSA',namedCurve:'P-256'}},true,['sign','verify']);const actual=await __dvNativeExport('jwk',key.privateKey);{mutation};try{{__dvNodeP256Jwk(key.privateKey,actual)}}catch{{}};__homeSend({{ok:true,denied}});");
        let error = crate::home_web_build::bounded_worker(&mut page, &script(&source, &tail))
            .expect_err("undeclared native-export shape must remain denied");
        assert!(
            error.to_string().contains("undeclared capability"),
            "export-shape denial must be authenticated/sticky"
        );
    }
    let mutated = format!("throw Error('unexpected imported initializer fixture');\n{source}");
    let error=crate::home_web_build::bounded_worker(&mut page,&script(&mutated,"const result=await DirectoryDevvarsOracle.execute();__homeSend({ok:true,denied,result});")).expect_err("unexpected exception cannot earn refusal credit");
    assert!(error
        .to_string()
        .contains("unexpected imported initializer fixture"));
    println!("directory-devvars: 7 unchanged original DV assertions, complete two-file byte parity with Node v24.11.1 JWK-order-only host adapter, genuine Ed25519/P-256/VRF, missing-args and sticky finite-IO/export-shape controls passed");
}
