// SPDX-License-Identifier: MIT
//! Chrome oracle for the original `lock()` decision tree. The real function
//! runs against an in-memory filesystem and injected liveness set; no lock is
//! created, written, probed or removed.
#![cfg(test)]
use super::*;
use crate::browser::Browser;
use sha2::{Digest, Sha256};
use std::path::Path;

const PIN: &str = "167c9508db420c131486dfb77cb59345af6664913af6a8014492f22a02dd6a78";

fn pure_source() -> io::Result<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw = fs::read_to_string(root.join("scripts/sweep.mjs"))?;
    let normalized = raw.replace("\r\n", "\n");
    let hash = Sha256::digest(normalized.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if hash != PIN {
        return Err(invalid(
            "original sweep authority changed; review the lock oracle before updating the pin",
        ));
    }
    Ok(normalized)
}

fn module_source(source: &str) -> io::Result<String> {
    let start = source
        .find("/** One sweep at a time")
        .ok_or_else(|| invalid("missing original lock helper"))?;
    let end = source
        .find(
            "// ---------------------------------------------------------------- running the check",
        )
        .ok_or_else(|| invalid("missing end of original lock helper"))?;
    Ok(format!("{}\nexport {{lock}};\n", &source[start..end]))
}

#[test]
#[ignore = "requires Chrome; original sweep lock helper is advisory only"]
fn chrome_original_sweep_lock_decisions_match_native_reader() {
    let source = pure_source().unwrap();
    let module = module_source(&source).unwrap();
    let separator = if cfg!(windows) { "\\" } else { "/" };
    let cases = json!([
        {"lock": false, "pid": null, "alive": [], "contended": false},
        {"lock": true, "pid": "4242\n", "alive": [], "contended": false},
        {"lock": true, "pid": "4242\n", "alive": [4242], "contended": false},
        {"lock": true, "pid": "4242\n", "alive": [], "contended": true},
    ]);

    let browser = Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    let mut failures = Vec::new();
    for (index, case) in cases.as_array().unwrap().iter().enumerate() {
        let root =
            env::temp_dir().join(format!("bentoo-lock-oracle-{}-{index}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let lock = root.join("main.lock");
        let pid_file = lock.join("pid");
        if case["lock"].as_bool().unwrap() {
            fs::create_dir_all(&lock).unwrap();
            if let Some(text) = case["pid"].as_str() {
                fs::write(&pid_file, text).unwrap();
            }
        }

        let alive = case["alive"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_i64().unwrap())
            .collect::<BTreeSet<_>>();
        let native = decide(&root, "main", &alive, case["contended"].as_bool().unwrap()).unwrap();

        let mut files = serde_json::Map::new();
        if let Some(text) = case["pid"].as_str() {
            files.insert(
                pid_file.to_string_lossy().into_owned(),
                Value::String(text.to_owned()),
            );
        }
        let dirs = if case["lock"].as_bool().unwrap() {
            json!([root.to_string_lossy(), lock.to_string_lossy()])
        } else {
            json!([root.to_string_lossy()])
        };
        let expression = format!(
            r#"(async()=>{{
const SEP={sep};
globalThis.WT_ROOT={wt};
globalThis.join=(...parts)=>parts.filter(Boolean).join(SEP);
const state={{dirs:new Set({dirs}),files:{files},alive:new Set({alive}),fixed:{contended},calls:0,lock:{lock}}};
globalThis.mkdirSync=(path,opts)=>{{
  if(opts&&opts.recursive){{state.dirs.add(path);return}}
  state.calls++;
  if(state.fixed||state.dirs.has(path))throw new Error('EEXIST');
  state.dirs.add(path);
}};
globalThis.writeFileSync=(path,data)=>{{state.files[path]=String(data)}};
globalThis.readFileSync=(path)=>{{if(!(path in state.files))throw new Error('ENOENT');return state.files[path]}};
globalThis.rmSync=(path)=>{{state.dirs.delete(path);for(const key of Object.keys(state.files))if(key.startsWith(path))delete state.files[key]}};
globalThis.process={{pid:777,on(){{}},kill(pid){{if(!state.alive.has(pid))throw new Error('ESRCH')}}}};
const url=URL.createObjectURL(new Blob([{source}],{{type:'text/javascript'}}));
const mod=await import(url);URL.revokeObjectURL(url);
try{{mod.lock('main');return {{ok:true,error:null,attempts:state.calls}}}}
catch(error){{return {{ok:false,error:error.message,attempts:state.calls}}}}
}})()"#,
            sep = serde_json::to_string(separator).unwrap(),
            wt = serde_json::to_string(&root.to_string_lossy()).unwrap(),
            dirs = serde_json::to_string(&dirs).unwrap(),
            files = serde_json::to_string(&Value::Object(files)).unwrap(),
            alive = serde_json::to_string(&case["alive"]).unwrap(),
            contended = serde_json::to_string(&case["contended"]).unwrap(),
            lock = serde_json::to_string(&lock.to_string_lossy()).unwrap(),
            source = serde_json::to_string(&module).unwrap()
        );
        let expected = page.evaluate(&expression).unwrap();
        for field in ["ok", "error", "attempts"] {
            let native_value = match field {
                "ok" => json!(native.ok),
                "error" => json!(native.error),
                _ => json!(native.attempts),
            };
            if native_value != expected[field] {
                failures.push(format!(
                    "case {index}/{field}: native {native_value} != original {}",
                    expected[field]
                ));
            }
        }
        fs::remove_dir_all(&root).unwrap();
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(cases.as_array().unwrap().len(), 4);
}
