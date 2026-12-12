// SPDX-License-Identifier: MIT
//! Full original program against the actual archive-pinned TypeScript parser.
//! Only its import/shebang/URL boundaries are supplied by this test; original
//! AST traversal, formatting, check/write branches and diagnostics run intact.
use super::*;
use serde_json::{json, Value};

const TS_LIMIT: u64 = 16 * 1024 * 1024;
// typescript@5.8.3/lib/typescript.js from the slides lock's SHA512 archive.
// Deliberately independent of production's SWC implementation.
const TS_PIN: &str = "dd17428736a07e1db1a138d8a14295ddb2699ba780ee15038acdd2c6da5373a0";
const VIRTUAL_MODEL: &str = "/repo/slides/src/model.ts";
const VIRTUAL_OUTPUT: &str = "/repo/slides/src/modelkeys.generated.ts";

fn original(authority: &str) -> String {
    let authority = authority.replace("\r\n", "\n");
    assert_eq!(
        hash(&authority),
        PIN,
        "complete original generator authority"
    );
    let imports = [
        "import { readFileSync, writeFileSync } from 'node:fs'",
        "import { join, dirname } from 'node:path'",
        "import { fileURLToPath } from 'node:url'",
        "import { createRequire } from 'node:module'",
    ];
    for line in imports {
        assert_eq!(authority.lines().filter(|s| *s == line).count(), 1);
    }
    assert_eq!(
        authority
            .lines()
            .filter(|s| s.starts_with("import "))
            .count(),
        imports.len()
    );
    let source = authority
        .lines()
        .filter(|s| !imports.contains(s) && !s.starts_with("#!"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(source.matches("import.meta.url").count(), 1);
    source.replacen(
        "import.meta.url",
        "'file:///repo/scripts/build-modelkeys.mjs'",
        1,
    )
}
fn page(browser: &crate::browser::Browser, path: &Path) -> crate::browser::Page {
    let path = path.join("model-keys-oracle.html");
    fs::write(
        &path,
        "<!doctype html><meta charset=utf-8><title>original model keys oracle</title>",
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
        json!({"url":reqwest::Url::from_file_path(path).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}
fn script(authority: &str, typescript: &str, cases: &[Value], tail: &str) -> String {
    let mut out = format!("const inputCases={};\n", json!(cases));
    out.push_str(r#"
const denied=[],recordDenied=Array.prototype.push.bind(denied);
const deny=name=>{recordDenied(String(name));throw Error('model-keys oracle capability refused: '+name)};
for(const name of ['fetch','importScripts','setTimeout','setInterval','requestAnimationFrame','requestIdleCallback'])Object.defineProperty(self,name,{value:()=>deny(name)});
for(const name of ['Worker','WebSocket','XMLHttpRequest','EventSource','WebTransport','BroadcastChannel','MessageChannel'])Object.defineProperty(self,name,{value:class{constructor(){deny(name)}}});
const actualTypeScript=((module,exports,require,process)=>{
"#);
    // Actual package source, not an AST imitation, transpilation or SWC adapter.
    out.push_str(typescript);
    out.push_str(r#"

return module.exports;
})({exports:{}},{},name=>deny('TypeScript OS require '+name),undefined);
if(typeof actualTypeScript.createSourceFile!=='function'||actualTypeScript.version!=='5.8.3'||actualTypeScript.sys!==undefined)deny('real browser TypeScript parser identity');
function runOriginal(input){
const reads=[],requires=[],writes=[],logs=[];
const join=(...parts)=>{
  if(parts.some(p=>typeof p!=='string'||p.includes('\\')||p.includes('\0')))return deny('path shape');
  const out=[];for(const p of parts.join('/').split('/')){if(p==='..')out.pop();else if(p&&p!=='.')out.push(p)}
  const path='/'+out.join('/');
  if(!['/repo','/repo/slides/package.json','/repo/slides/src/model.ts','/repo/slides/src/modelkeys.generated.ts'].includes(path))return deny('join '+path);
  return path;
};
const dirname=p=>{if(p!=='/repo/scripts/build-modelkeys.mjs')return deny('dirname '+p);return '/repo/scripts'};
const fileURLToPath=url=>{if(url!=='file:///repo/scripts/build-modelkeys.mjs')return deny('original URL');return '/repo/scripts/build-modelkeys.mjs'};
const createRequire=function(path){if(arguments.length!==1||path!=='/repo/slides/package.json')return deny('createRequire '+path);return function(name){if(arguments.length!==1||name!=='typescript')return deny('original require '+name);requires.push(name);return actualTypeScript}};
const readFileSync=function(path,encoding){
  if(arguments.length!==2||encoding!=='utf8')return deny('read encoding/arity');
  if(path==='/repo/slides/src/model.ts'){reads.push(path);return input.model}
  if(path==='/repo/slides/src/modelkeys.generated.ts'){reads.push(path);if(input.current===null)throw Error('ENOENT');return input.current}
  return deny('read '+path);
};
const writeFileSync=function(path,text){if(arguments.length!==2||path!=='/repo/slides/src/modelkeys.generated.ts'||typeof text!=='string'||writes.length)return deny('write shape');writes.push([path,text])};
const console=Object.freeze({log:(...args)=>logs.push(['log',args.map(String).join(' ')]),error:(...args)=>logs.push(['error',args.map(String).join(' ')])});
class NativeExit extends Error{constructor(code){super('original model-keys exit');this.code=code}}
const process=Object.freeze({argv:Object.freeze(['native','/repo/scripts/build-modelkeys.mjs',...(input.check?['--check']:[])]),exit:code=>{if(code!==1)return deny('exit '+code);throw new NativeExit(code)}});
try{
"#);
    out.push_str(&original(authority));
    out.push('\n');
    out.push_str(tail);
    out.push_str(r#"
return {ok:true,exit:0,reads,requires,writes,logs,generated:{body,element_types:Object.keys(tables.element).length,element_keys:Object.values(tables.element).reduce((n,keys)=>n+keys.length,0)}};
}catch(error){return {ok:error instanceof NativeExit,exit:error instanceof NativeExit?error.code:1,error:String(error.message??error),reads,requires,writes,logs}}
}
__homeSend({ok:true,denied,parser:actualTypeScript.version,results:inputCases.map(runOriginal)});
"#);
    out
}

fn fixtures() -> Vec<(&'static str, String)> {
    vec![
        ("empty","interface BentoDoc {}".into()),
        ("windows-bom","\u{feff}\u{feff}interface TextElement { readonly [ /*key*/ Symbol.iterator ]:string; 'raw':string } interface BentoDoc { size:{x:number} }".into()),
        ("raw-spelling",r#"interface TextElement { readonly /*before*/ [ /*inside*/ Symbol.iterator /*after*/ ]?: string; 'single':number; "double":number; \u0061:string; 0x10:string; "😀":string; "":string; method():void; [key:number]:string; get size():number; set size(value:number); }"#.into()),
        ("computed-crlf","interface TextElement {\r\nreadonly /*before*/ [\r\n /*inside*/ Symbol.iterator /*after*/\r\n]?:string;\r\n}".into()),
        ("inheritance-duplicate",r#"
interface Base { inherited?:string; duplicate:number }
interface Left extends Base { left:string }
interface Right extends Base { right:string }
interface Cycle extends Child { cycle:string }
interface Child extends Cycle { child:string }
interface Duplicate { abandoned:string }
interface Duplicate { winner:string }
namespace Hidden { export interface Base { invisible:string } }
export interface TextElement extends Left,Right,Cycle,Duplicate { duplicate:string; own:string }
export default interface ShapeElement extends TextElement { shape:string }
interface ImageElement extends Hidden.Base { image:string }
"#.into()),
        ("nested-direct",r#"
interface Ref { ref:string }
type Alias = { alias:string };
interface Parent { inherited:{ghost:string} }
interface BentoDoc extends Parent {
  size:({a:string}|Ref|Partial<{b:string}>|Array<{c:string}>|{d:string}[]);
  meta:Alias;
  theme:{palette:{red:string}|{blue:string};codePalette:Partial<Ref>};
  fonts:{first:string}&{second:string};present:Readonly<{excluded:string}>;
}
interface ElementBase { fx:{ken:({zoom:string}|Partial<{pan:string}>);loop:Array<Ref|{path:string}>} }
"#.into()),
        ("nonliteral-intermediate",r#"
interface Ref { own:string }
interface ElementBase { fx:Partial<{ken:{hidden:string};loop:{hidden:string}}> }
interface BentoDoc { theme:({palette:{hidden:string}});fonts:Array<Partial<Ref>>;size:{a:string}&{b:string};meta:({a:string}&{b:string})|{visible:string};present:Ref[] }
interface ShadowSpec { blur:number }
interface TableRow { height:number }
interface TableCell { text:string }
"#.into()),
        ("direct-duplicate-property",r#"
interface BentoDoc { theme:{palette:{first:string};codePalette:{first:string}};theme:{palette:{ignored:string}};meta?:{x:string};fonts?:({family:string}|{url:string})[] }
interface ElementBase { fx:{ken:{first:string};ken:{ignored:string};loop:{a:string}|{b:string}} }
interface DesignTokens { "10":string; "2":string; 'a':string }
"#.into()),
        ("escaped-interfaces",r#"
interface \u0054extElement { raw:string }
interface ElementBase { f\u0078:{ken:{ignored:string}} }
interface BentoDoc { size:{'a':string;"a":string};meta:Partial<{[Symbol.toStringTag]:string}>;theme:{palette:Array<{p:string}>;codePalette:{c:string}[]};present:Partial<Array<{mode:string}>>;fonts:Missing }
interface Comment { date:string }
"#.into()),
    ]
}

fn expected_logs(authority: &str, model: &str) -> Vec<Value> {
    let recipe = Recipe::parse(authority).unwrap();
    let model = Model::parse(model).unwrap();
    let mut out = vec![json!(["log", format!("wrote {VIRTUAL_OUTPUT}")])];
    for (kind, interface) in recipe.elements {
        let count = uniq(model.keys(&interface, &mut BTreeSet::new(), 0).unwrap()).len();
        out.push(json!(["log", format!("  {kind:<6} {count} keys")]));
    }
    out
}

#[test]
#[ignore = "requires lock-SRI TypeScript JS and Chrome; full original builder, semantic fixtures and actual owned check/write states"]
fn complete_original_program_matches_actual_typescript_and_native_model_keys() {
    let repo = super::root();
    let authority_bytes = read(&repo.join(AUTHORITY)).unwrap().unwrap();
    let authority = String::from_utf8(authority_bytes.clone()).unwrap();
    let tools = crate::deps::prepare_with_sources(&repo, &["typescript"]).unwrap();
    let parser_path = tools.modules.join("typescript/lib/typescript.js");
    let parser_bytes = crate::home_web_serve::read_verified_file(&parser_path, TS_LIMIT)
        .unwrap()
        .unwrap();
    assert_eq!(
        hash(&parser_bytes),
        TS_PIN,
        "actual archive-pinned TypeScript JS source"
    );
    let typescript = std::str::from_utf8(&parser_bytes).unwrap();
    let real_model = read(&repo.join(MODEL)).unwrap().unwrap();
    let mut models = vec![("real-model", String::from_utf8(real_model.clone()).unwrap())];
    models.extend(fixtures());
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let mut cases = vec![];
    let mut native = vec![];
    for (index, (name, model)) in models.iter().enumerate() {
        let dir = stage.path.join(format!("case-{index}"));
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::create_dir_all(dir.join("slides/src")).unwrap();
        fs::create_dir_all(dir.join("tools/bentoo-cli")).unwrap();
        fs::write(dir.join(AUTHORITY), &authority).unwrap();
        fs::write(dir.join(MODEL), model).unwrap();
        let generated =
            generate(&authority, &fs::read_to_string(dir.join(MODEL)).unwrap()).unwrap();
        for (label, current, check) in [
            ("write-missing", None, false),
            ("check-missing", None, true),
            (
                "check-stale",
                Some("// original stale sentinel\n".to_string()),
                true,
            ),
            ("check-exact", Some(generated.body.clone()), true),
        ] {
            let out = dir.join(OUTPUT);
            if let Some(current) = &current {
                fs::write(&out, current).unwrap();
            } else if out.exists() {
                fs::remove_file(&out).unwrap();
            }
            let report = materialize(&dir, &Mode::Check).unwrap();
            assert_eq!(
                report.stale,
                current.as_deref() != Some(generated.body.as_str()),
                "{name}/{label}"
            );
            assert_eq!(
                read(&out).unwrap(),
                current.as_ref().map(|s| s.as_bytes().to_vec()),
                "native --check must not repair {name}/{label}"
            );
            cases.push(json!({"name":format!("{name}/{label}"),"model":model,"current":current,"check":check}));
            native.push((
                generated.body.clone(),
                generated.element_types,
                generated.element_keys,
                expected_logs(&authority, model),
            ));
        }
        // Actual fresh and retained stale-file writers both produce the exact
        // original bytes; the worker only writes its finite data sink.
        for prior in [None, Some("// native stale sentinel\n")] {
            let output = dir.join(OUTPUT);
            if let Some(prior) = prior {
                fs::write(&output, prior).unwrap();
            } else if output.exists() {
                fs::remove_file(&output).unwrap();
            }
            let report = materialize(&dir, &Mode::Write(PathBuf::from(OUTPUT))).unwrap();
            assert!(report.retained_previous.is_some());
            assert_eq!(fs::read(&output).unwrap(), generated.body.as_bytes());
            assert!(!materialize(&dir, &Mode::Check).unwrap().stale);
        }
    }
    let browser = crate::browser::Browser::launch().unwrap();
    let mut page = page(&browser, &stage.path);
    let result = crate::home_web_build::bounded_worker(
        &mut page,
        &script(&authority, typescript, &cases, ""),
    )
    .unwrap();
    assert_eq!(result["parser"], "5.8.3");
    let results = result["results"].as_array().unwrap();
    assert_eq!(results.len(), cases.len());
    for ((actual, input), (body, types, keys, logs)) in results.iter().zip(&cases).zip(native) {
        let label = input["name"].as_str().unwrap();
        assert_eq!(actual["ok"], true, "{label}: {actual}");
        assert_eq!(
            actual["reads"],
            json!([VIRTUAL_MODEL, VIRTUAL_OUTPUT]),
            "{label}"
        );
        assert_eq!(actual["requires"], json!(["typescript"]), "{label}");
        let stale = input["current"].as_str() != Some(body.as_str());
        if input["check"] == true && stale {
            assert_eq!(actual["exit"], 1, "{label}");
            assert_eq!(actual["writes"], json!([]));
            assert_eq!(actual["logs"],json!([["error","modelkeys.generated.ts is out of date with model.ts.\nRun: node scripts/build-modelkeys.mjs"]]),"{label}");
        } else {
            assert_eq!(actual["exit"], 0, "{label}");
            assert_eq!(
                actual["generated"],
                json!({"body":body,"element_types":types,"element_keys":keys}),
                "{label}"
            );
            if input["check"] == true {
                assert_eq!(actual["writes"], json!([]));
                assert_eq!(
                    actual["logs"],
                    json!([[
                        "log",
                        format!("model keys up to date ({types} element types, {keys} keys)")
                    ]]),
                    "{label}"
                );
            } else {
                assert_eq!(actual["writes"], json!([[VIRTUAL_OUTPUT, body]]), "{label}");
                assert_eq!(actual["logs"], json!(logs), "{label}");
            }
        }
    }
    // A caught violation must still poison the authenticated result. Unknown
    // require cannot turn the real parser into a Node filesystem backdoor.
    for tail in [
        "try{readFileSync('/outside','utf8')}catch{}",
        "try{writeFileSync(OUT,'changed','utf8')}catch{}",
        "try{require('node:fs')}catch{}",
        "try{createRequire('/outside')}catch{}",
        "try{process.exit(0)}catch{}",
        "try{setTimeout(()=>{},0)}catch{}",
    ] {
        assert!(
            crate::home_web_build::bounded_worker(
                &mut page,
                &script(&authority, typescript, &cases[..1], tail)
            )
            .is_err(),
            "caught capability violation passed: {tail}"
        );
    }
    // Keep source authority and actual parser provenance bound through the run.
    crate::deps::prepare_with_sources(&repo, &["typescript"]).unwrap();
    assert_eq!(
        crate::home_web_serve::read_verified_file(&parser_path, TS_LIMIT)
            .unwrap()
            .unwrap(),
        parser_bytes
    );
    assert_eq!(
        read(&repo.join(AUTHORITY)).unwrap().unwrap(),
        authority_bytes
    );
    assert_eq!(read(&repo.join(MODEL)).unwrap().unwrap(), real_model);
    eprintln!("complete original model-keys: {} models, {} exact program states, 6 caught-capability controls; actual TypeScript5.8.3 SHA256 {TS_PIN}",models.len(),cases.len());
}
