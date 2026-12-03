// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! The original WHATWG/Number/refusal rules, real signature verifier and gate 1
//! run in a bounded browser realm. No filesystem or JavaScript host process.
use super::inputs::{invalid, Snapshot};
use crate::browser::Page;
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use serde_json::{json, Value};
use std::{collections::BTreeMap, io};
pub struct Data {
    pub args: Vec<String>,
    pub files: BTreeMap<String, String>,
    pub directory_present: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Arguments,
    Histories,
    IdentityOptions,
    Complete,
}
fn without_imports(source: &str) -> String {
    source
        .replace("\r\n", "\n")
        .lines()
        .filter(|s| !s.starts_with("import ") && !s.starts_with("#!"))
        .collect::<Vec<_>>()
        .join("\n")
}
fn interval<'a>(source: &'a str, start: &str, end: &str) -> io::Result<&'a str> {
    if source.matches(start).count() != 1 || source.matches(end).count() != 1 {
        return Err(invalid("original home policy boundary changed"));
    }
    let from = source.find(start).unwrap();
    let to = source.find(end).unwrap();
    if from >= to {
        return Err(invalid("invalid original home policy interval"));
    }
    Ok(&source[from..to])
}
pub fn evaluate(
    page: &mut Page,
    snapshot: &Snapshot,
    data: &Data,
    verifier: Option<&str>,
    directory: Option<&str>,
    phase: Phase,
) -> io::Result<Value> {
    let original = snapshot.source("home/web/build.mjs")?.replace("\r\n", "\n");
    let end = match phase {
        Phase::Arguments => "const historyTexts =",
        Phase::Histories => "// --- identity (bento/id)",
        Phase::IdentityOptions => "if (identity) {",
        Phase::Complete => "const esbuild =",
    };
    let mut body = interval(&original, "const args =", end)?.to_string();
    if phase != Phase::Arguments {
        let import = "await import('./src/verify.ts')";
        if body.matches(import).count() != 1 {
            return Err(invalid("original history import contract changed"));
        }
        body = body.replacen(import, "await import(input.verifierUrl)", 1);
    }
    let input = json!({"args":data.args,"files":data.files,"directoryPresent":data.directory_present,"verifier":verifier,"directory":directory});
    let mut script = format!("const input={};\n", input);
    script.push_str(r#"
const denied=[],recordDenied=Array.prototype.push.bind(denied),reads=[],warn=[],deny=name=>{recordDenied(name);throw Error('home native capability refused: '+name)};
const send=__homeSend;
for(const name of ['fetch','importScripts'])Object.defineProperty(globalThis,name,{value:()=>deny(name)});
for(const name of ['WebSocket','XMLHttpRequest','WebTransport','EventSource','Worker'])Object.defineProperty(globalThis,name,{value:class{constructor(){deny(name)}}});
if(input.verifier!==null)input.verifierUrl=URL.createObjectURL(new Blob([input.verifier],{type:'text/javascript'}));
if(input.directory!==null)input.directoryUrl=URL.createObjectURL(new Blob([input.directory],{type:'text/javascript'}));
class NativeExit extends Error{constructor(code,message){super(message);this.code=code}}
let message='';const console={error:m=>{message=String(m)},warn:m=>warn.push(String(m)),log:()=>{}};
const process={argv:['native','home-web-build',...input.args],env:{},exit:code=>{throw new NativeExit(code,message)}};
const root='/repo',here='/repo/home/web',path={join:(...p)=>p.join('/').replace(/\/+/g,'/'),resolve:()=>'/owned-output'};
const fs={readFileSync:(path,encoding)=>{if(encoding!=='utf8'||!Object.hasOwn(input.files,path))return deny('read '+path);reads.push(path);return input.files[path]},existsSync:path=>{if(path!=='/repo/kernel/src/directory-keys.ts')return deny('exists '+path);return input.directoryPresent}};
const pathToFileURL=path=>{if(path!=='/repo/kernel/src/directory-keys.ts'||!input.directoryUrl)return deny('module '+path);return{href:input.directoryUrl}};
"#);
    script.push_str(&without_imports(
        &snapshot.source("scripts/lib/id-origins.mjs")?,
    ));
    script.push('\n');
    script.push_str(&without_imports(
        &snapshot.source("scripts/lib/directory-keys-pin.mjs")?,
    ));
    script.push_str("\ntry{\n");
    script.push_str(&body);
    match phase{
        Phase::Arguments=>script.push_str("\nsend({ok:true,denied,reads,warn,model:{libraryOrigin,frameOrigin,releaseBase,dev,saveCap,histories}});\n"),
        Phase::Histories=>script.push_str("\nsend({ok:true,denied,reads,warn,model:{libraryOrigin,frameOrigin,releaseBase,dev,saveCap,histories,historyTexts,key,testKey:!!keyFile}});\n"),
        Phase::IdentityOptions=>script.push_str("\nsend({ok:true,denied,reads,warn,model:{libraryOrigin,frameOrigin,releaseBase,dev,saveCap,histories,historyTexts,key,testKey:!!keyFile,identity}});\n"),
        Phase::Complete=>script.push_str("\nsend({ok:true,denied,reads,warn,model:{libraryOrigin,frameOrigin,releaseBase,dev,saveCap,histories,historyTexts,key,testKey:!!keyFile,identity,identityPort,directoryKeys,directoryKeySource,live,syncOrigins}});\n"),
    }
    script.push_str("}catch(e){send({ok:false,denied,reads,warn,exit:e instanceof NativeExit?e.code:1,error:String(e.message??e)})}");
    let result = execute(page, &script)?;
    if result["ok"] != true {
        let message = result["error"]
            .as_str()
            .unwrap_or("original home policy failed");
        return Err(io::Error::new(
            if result["exit"] == 2 {
                io::ErrorKind::InvalidInput
            } else {
                io::ErrorKind::InvalidData
            },
            message.to_string(),
        ));
    }
    Ok(result)
}
pub fn execute(page: &mut Page, script: &str) -> io::Result<Value> {
    let mut bytes = [0u8; 32];
    OsRng.try_fill_bytes(&mut bytes).map_err(invalid)?;
    let capability = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    // The secret and real sender are lexical to this bootstrap. Imported
    // modules have a separate lexical scope and cannot forge completion.
    let source = format!(
        r#"
const __homeSend=(()=>{{
 const nativeSend=self.postMessage.bind(self),denied=[],push=Array.prototype.push.bind(denied);let sent=false;
 const refuse=()=>{{push('postMessage');throw Error('public worker transport is private')}};
 Object.defineProperty(self,'postMessage',{{value:refuse,writable:false,configurable:false}});
 // Chrome may expose an intermediate wrapper prototype before the owner.
 // Give that direct surface the same sticky refusal as every actual owner.
 const first=Object.getPrototypeOf(self);if(first)Object.defineProperty(first,'postMessage',{{value:refuse,writable:false,configurable:false}});
 for(let p=first&&Object.getPrototypeOf(first);p;p=Object.getPrototypeOf(p))if(Object.prototype.hasOwnProperty.call(p,'postMessage'))Object.defineProperty(p,'postMessage',{{value:refuse,writable:false,configurable:false}});
 return value=>{{if(sent){{push('duplicate completion');throw Error('duplicate completion')}}sent=true;nativeSend({{kind:'home-native',capability:{},denied,value}})}};
}})();
{}
"#,
        json!(capability),
        script
    );
    page.evaluate(&format!("(()=>{{window.__homeNative=[];window.__homeNativeErrors=[];const w=new Worker(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}})),{{type:'module'}});window.__homeNativeWorker=w;w.onmessage=e=>{{const f=e.data;if(!f||f.kind!=='home-native'||f.capability!=={}||Object.keys(f).sort().join(',')!=='capability,denied,kind,value'||__homeNative.length){{__homeNativeErrors.push('worker completion authentication or sequence failed');w.terminate();return}}const v=f.value;if(!v||typeof v!=='object'||typeof v.ok!=='boolean'||!Array.isArray(f.denied)||f.denied.length){{__homeNativeErrors.push('worker completion shape or transport refusal failed');w.terminate();return}}__homeNative.push(v)}};w.onerror=e=>{{__homeNativeErrors.push(String(e.message));w.terminate()}};return true}})()",json!(source),json!(capability)))?;
    let completed = page.wait("__homeNative.length>0||__homeNativeErrors.length>0");
    page.evaluate("__homeNativeWorker.terminate();true")?;
    completed?;
    let errors = page.evaluate("__homeNativeErrors")?;
    if errors != json!([]) {
        return Err(invalid(format!("home browser verifier failed: {errors}")));
    }
    if page.evaluate("__homeNative.length")? != 1 {
        return Err(invalid(
            "home verifier did not return exactly one authenticated frame",
        ));
    }
    let result = page.evaluate("__homeNative[0]")?;
    if result.get("denied") != Some(&json!([])) {
        return Err(invalid(
            "home browser verifier attempted an undeclared capability",
        ));
    }
    clean_events(page)?;
    Ok(result)
}
pub fn clean_events(page: &mut Page) -> io::Result<()> {
    for e in page.take_events() {
        if e["method"] == "Runtime.exceptionThrown" || e["method"] == "Fetch.requestPaused" {
            return Err(invalid(
                "home builder attempted network access or raised a browser exception",
            ));
        }
    }
    Ok(())
}
/// Evaluate the actual optional public-key module in its own disposable realm,
/// so its module initialization cannot change the history verifier's globals.
/// The policy still runs the complete original pin helper against these values.
pub fn directory_data_module(page: &mut Page, compiled: &str) -> io::Result<String> {
    let mut script = format!("const moduleSource={};\n", json!(compiled));
    script.push_str(r#"
const denied=[],recordDenied=Array.prototype.push.bind(denied),send=__homeSend,deny=name=>{recordDenied(name);throw Error('public directory module capability refused: '+name)};
for(const name of ['fetch','importScripts','close','setTimeout','setInterval'])Object.defineProperty(globalThis,name,{value:()=>deny(name)});
for(const name of ['WebSocket','XMLHttpRequest','WebTransport','EventSource','Worker'])Object.defineProperty(globalThis,name,{value:class{constructor(){deny(name)}}});
const makeUrl=URL.createObjectURL.bind(URL),NativeBlob=Blob,getDescriptors=Object.getOwnPropertyDescriptors,entries=Object.entries,isArray=Array.isArray,create=Object.create,define=Object.defineProperty;
try{
 const mod=await import(makeUrl(new NativeBlob([moduleSource],{type:'text/javascript'}))),value=mod.DIRECTORY_KEYS;
 if(value===null||value===undefined)send({ok:true,denied,state:'none'});
 else if(typeof value!=='object'||isArray(value))send({ok:true,denied,state:'invalid'});
 else{
  const copy=create(null);
  for(const[key,descriptor]of entries(getDescriptors(value))){
   if(!descriptor.enumerable)continue;
   if(!('value'in descriptor)||typeof descriptor.value!=='string')throw Error('directory pins must be eagerly readable public string data');
   define(copy,key,{value:descriptor.value,enumerable:true});
  }
  send({ok:true,denied,state:'value',value:copy});
 }
}catch(e){send({ok:false,denied,error:String(e.message??e)})}
"#);
    let result = execute(page, &script)?;
    if result["ok"] != true {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "kernel pinned directory module could not be read: {}",
                result["error"]
            ),
        ));
    }
    match result["state"].as_str() {
        Some("none") => Ok("export {};".into()),
        Some("invalid") => Ok("export const DIRECTORY_KEYS=false;".into()),
        Some("value") => Ok(format!(
            "export const DIRECTORY_KEYS={};",
            crate::release_artifacts::payload_json(&result["value"])?
        )),
        _ => Err(invalid(
            "directory module did not return typed data evidence",
        )),
    }
}
