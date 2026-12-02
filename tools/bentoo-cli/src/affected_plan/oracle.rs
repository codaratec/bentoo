// SPDX-License-Identifier: MIT
//! Chrome executes the original pure graph/annotation bodies. No Node runtime.
use super::*;
use crate::browser::Browser;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};
fn set_map(map: &BTreeMap<String, BTreeSet<String>>) -> Value {
    json!(map)
}
fn original_source(view: &TreeView, targets: &[String]) -> io::Result<String> {
    let raw = view
        .read("scripts/lib/check-plan.mjs")
        .ok_or_else(|| invalid("missing graph authority"))?;
    let pure = raw
        .lines()
        .filter(|line| !line.starts_with("import "))
        .collect::<Vec<_>>()
        .join("\n");
    let tiers = view
        .read("scripts/lib/test-tiers.mjs")
        .ok_or_else(|| invalid("missing tier authority"))?;
    Ok(format!(
        r#"const deny=()=>{{throw Error('an impure original planner helper was invoked in the browser oracle')}};
const execFileSync=deny,createHash=deny,existsSync=deny,readFileSync=deny,statSync=deny;
const normal=p=>{{const absolute=p.startsWith('/'),out=[];for(const x of p.split('/')){{if(!x||x==='.')continue;if(x==='..'){{if(out.length&&out.at(-1)!=='..')out.pop();else if(!absolute)out.push('..')}}else out.push(x)}}return(absolute?'/':'')+out.join('/')||(absolute?'/':'.')}};
const posix={{normalize:normal,join:(...p)=>normal(p.filter(Boolean).join('/')),dirname:p=>{{p=normal(p);const i=p.lastIndexOf('/');return i<0?'.':i===0?'/':p.slice(0,i)}}}};
const normalize=normal,dirname=posix.dirname,join=posix.join;
const TARGETS={targets};
const tierUrl=URL.createObjectURL(new Blob([{tiers}],{{type:'text/javascript'}}));
const {{matchTier,inTier}}=await import(tierUrl);URL.revokeObjectURL(tierUrl);export {{inTier}};
{pure}
"#,
        targets = serde_json::to_string(targets).map_err(invalid)?,
        tiers = serde_json::to_string(&tiers).map_err(invalid)?
    ))
}
#[test]
#[ignore = "requires Chrome; execute original affected graph and annotation oracle explicitly"]
fn chrome_original_affected_graph_and_annotation_match() {
    let root = std::env::var_os("BENTOO_AFFECTED_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let view = TreeView::load(&root, None).unwrap();
    validate_authority(&view).unwrap();
    let graph = graph::Graph::build(&view).unwrap();
    let catalog = ci_catalog::load(&root).unwrap();
    let targets = graph::target_paths(&graph).unwrap();
    let source = original_source(&view, &targets).unwrap();
    let mut text = BTreeMap::new();
    for file in &view.files {
        if graph::code_file(file) || catalog.steps.iter().any(|s| s.scripts.contains(file)) {
            text.insert(file.clone(), view.read(file).unwrap());
        }
    }
    let input = json!({"files":view.files,"text":text,"steps":catalog.steps.iter().filter(|s|s.legacy_catalog).collect::<Vec<_>>()});
    let browser = Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    page.command("Network.enable", json!({})).unwrap();
    page.command("Fetch.enable",json!({"patterns":[{"urlPattern":"http://*","requestStage":"Request"},{"urlPattern":"https://*","requestStage":"Request"}]})).unwrap();
    let expression = format!(
        r#"(async()=>{{const url=URL.createObjectURL(new Blob([{source}],{{type:'text/javascript'}}));window.__affectedOracle=await import(url);URL.revokeObjectURL(url);const input={input};const view={{files:input.files,read:f=>input.text[f]??null}};window.__affectedGraph=__affectedOracle.buildGraph(view);window.__affectedCatalog={{steps:input.steps.map(s=>({{...s,setup:s.setup,uses:s.uses,scripts:[...s.scripts],jobProviders:[...s.job_providers]}}))}};const normalize=m=>Object.fromEntries([...m].map(([k,v])=>[k,[...v].sort()]));return{{edges:normalize(__affectedGraph.edges),imports:normalize(__affectedGraph.imports),bare:normalize(__affectedGraph.bare)}}}})()"#,
        source = serde_json::to_string(&source).unwrap(),
        input = input
    );
    let actual = page.evaluate(&expression).unwrap();
    let mut failures = vec![];
    let mut assertions = 0usize;
    for (kind, native) in [
        ("edges", set_map(&graph.edges)),
        ("imports", set_map(&graph.imports)),
        ("bare", set_map(&graph.bare)),
    ] {
        let expected = &actual[kind];
        let native = native.as_object().unwrap();
        let expected = expected.as_object().unwrap();
        assertions += 1;
        if native.len() != expected.len() {
            failures.push(format!(
                "{kind} graph node count {} != {}",
                native.len(),
                expected.len()
            ));
        }
        for (file, edges) in native {
            assertions += 1;
            let native = edges
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap())
                .collect::<BTreeSet<_>>();
            let reference = expected
                .get(file)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|x| x.as_str().unwrap())
                        .collect::<BTreeSet<_>>()
                })
                .unwrap_or_default();
            if native != reference {
                failures.push(format!(
                    "{kind}/{file}: native-only {:?}; original-only {:?}",
                    native.difference(&reference).collect::<Vec<_>>(),
                    reference.difference(&native).collect::<Vec<_>>()
                ));
            }
        }
    }
    let original=page.evaluate(r#"(()=>{const sorted=m=>Object.fromEntries([...m].sort(([a],[b])=>a.localeCompare(b)));const out=__affectedOracle.annotate(__affectedCatalog,__affectedGraph);return{builds:Object.fromEntries([...out.builds].map(([a,m])=>[a,sorted(m)])),rigs:__affectedCatalog.steps.filter(s=>s.setup===null&&s.uses===null).map(s=>({id:s.id,reads:sorted(s.reads),own_reads:sorted(s.ownReads),needs:s.needs,builds:s.builds,source_keyed:s.sourceKeyed,tier:s.tier.tier,pin:s.tier.pin,alone:!!s.tier.alone}))}})()"#).unwrap();
    let (native, builds) = annotate(&catalog, &graph, false).unwrap();
    assertions += 1;
    if original["builds"] != json!(builds) {
        failures.push("legacy build-input distances differ".into());
    }
    for s in &native {
        let Some(old) = original["rigs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == s.step.id)
        else {
            failures.push(format!("original rig missing {}", s.step.id));
            continue;
        };
        for (key, value) in [
            ("reads", json!(s.reads)),
            ("own_reads", json!(s.own_reads)),
            ("needs", json!(s.step.needs)),
            ("builds", json!(s.builds)),
            ("source_keyed", json!(s.source_keyed)),
            ("tier", json!(s.step.tier.tier.as_str())),
            ("pin", json!(s.step.tier.pin)),
            ("alone", json!(s.step.tier.alone)),
        ] {
            assertions += 1;
            if old[key] != value {
                let detail = if matches!(key, "reads" | "own_reads") {
                    let a = value.as_object().unwrap();
                    let b = old[key].as_object().unwrap();
                    format!(
                        "native-only/changed {:?}; original-only/changed {:?}",
                        a.iter()
                            .filter(|(k, v)| b.get(*k) != Some(*v))
                            .take(6)
                            .collect::<Vec<_>>(),
                        b.iter()
                            .filter(|(k, v)| a.get(*k) != Some(*v))
                            .take(6)
                            .collect::<Vec<_>>()
                    )
                } else {
                    format!("native={value};original={}", old[key])
                };
                failures.push(format!("{}/{key}: {detail}", s.step.id));
            }
        }
    }
    println!(
        "original graph and {} annotated command steps: {} differences before selection checks",
        native.len(),
        failures.len()
    );
    // Execute check.mjs's original pure selection body. Its process/cache runner is never evaluated.
    let check_source = view
        .read("scripts/check.mjs")
        .unwrap()
        .replace("\r\n", "\n");
    let body = selection_source(&check_source).unwrap();
    let selector = format!(
        r#"window.__affectedSelect=input=>{{
      const opts=input.opts,JOBS=input.workers,HERE=input.platform,RUN_TIER=opts.deep||opts.release?'deep':opts.affected?'fast':'full';
      const process={{env:{{BENTO_QUICK_SECONDS:String(input.budget)}}}},times=input.times;
      const plan={{rigs:__affectedCatalog.steps.filter(s=>s.setup===null&&s.uses===null).map((s,i)=>({{...s,distance:input.distances[i]===null?Infinity:input.distances[i],via:'fixture-'+i}})),wantBuilds:input.wanted}};
      const linuxOnly=new Set(input.jobs.filter(j=>j.steps.some(s=>/\bsudo apt-get\b|\bxvfb-run\b|\/proc\/sys\b/.test(s.run))).map(j=>j.id));
      const runnableHere=s=>s.platform===HERE||(s.platform==='linux'&&HERE==='macos'&&!linuxOnly.has(s.job));
      const estimate=s=>(times[s.signature]??2000)/1000,inTier=__affectedOracle.inTier;
      {body}
      return{{chosen:chosen.map(c=>({{step_id:c.step.id,why:c.why,always:!!c.always,needs:needsOf(c.step)}})),left:left.map(l=>({{step_id:l.step.id,reason:l.reason}})),builds:[...builds].sort()}};
    }};true"#
    );
    page.evaluate(&selector).unwrap();
    let jobs=catalog.jobs.iter().map(|j|json!({"id":j.id,"steps":j.steps.iter().map(|i|json!({"run":catalog.steps[*i].run})).collect::<Vec<_>>()})).collect::<Vec<_>>();
    let mut selection_cases = 0;
    for (mode, deep, platform, budget, workers) in [
        (Mode::Affected, false, "linux", 0., 1),
        (Mode::Affected, false, "linux", 15., 4),
        (Mode::Affected, true, "linux", 100., 2),
        (Mode::Affected, false, "windows", 15., 4),
        (Mode::Affected, false, "macos", 1., 1),
        (Mode::Affected, false, "macos", 30., 3),
        (Mode::Full, false, "linux", 15., 4),
        (Mode::Full, true, "windows", 15., 4),
        (Mode::Release, false, "linux", 15., 4),
        (Mode::Release, true, "macos", 15., 4),
    ] {
        let mut planned = native.clone();
        let mut times = BTreeMap::new();
        let mut distances = vec![];
        for (i, s) in planned.iter_mut().enumerate() {
            let d = match i % 9 {
                0 => None,
                1 => Some(0),
                2 | 3 => Some(1),
                4 | 5 => Some(2),
                6 => Some(3),
                _ => Some(8),
            };
            s.distance = d;
            s.via = Some(format!("fixture-{i}"));
            distances.push(d);
            times.insert(s.step.signature.clone(), ((i % 7 + 1) * 321) as u64);
        }
        let opts = SelectionOptions {
            mode,
            deep,
            platform: platform.into(),
            workers,
            budget_seconds: budget,
            estimates_ms: times.clone(),
            only: vec![],
        };
        let hypothetical = Plan {
            root: String::new(),
            base: String::new(),
            head: None,
            source_view_sha256: String::new(),
            changed: vec![],
            catalog: catalog.clone(),
            rigs: planned,
            builds: builds.clone(),
            want_builds: vec!["slides".into(), "dash".into()],
            unread: vec![],
            deleted_ghosts: vec![],
            native_inputs: false,
            base_catalog_fallback: None,
            execution_status: "not-run-plan-only",
        };
        let selected = select(&hypothetical, &opts).unwrap();
        let payload = json!({"opts":{"release":mode==Mode::Release,"affected":mode!=Mode::Full,"deep":deep,"only":""},"workers":workers,"platform":platform,"budget":budget,"times":times,"distances":distances,"wanted":hypothetical.want_builds,"jobs":jobs});
        let old = page
            .evaluate(&format!("__affectedSelect({payload})"))
            .unwrap();
        for (key, value) in [
            ("chosen", json!(selected.chosen)),
            ("left", json!(selected.left)),
            ("builds", json!(selected.builds)),
        ] {
            assertions += 1;
            if old[key] != value {
                failures.push(format!(
                    "selection {mode:?}/{deep}/{platform}/{budget}/{workers}/{key} differs"
                ));
            }
        }
        selection_cases += 1;
    }
    let output = root.join("tools/bentoo-cli/.cache/affected-graph-oracle.json");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::write(&output,serde_json::to_vec_pretty(&json!({"assertions":assertions,"files":view.files.len(),"code_nodes":graph.edges.len(),"legacy_steps":native.len(),"selection_cases":selection_cases,"failures":failures,"passed":failures.is_empty(),"scope":"original graph, legacy annotation and pure selection; deletion/native-Rust enhancements are tested separately; no commands executed"})).unwrap()).unwrap();
    println!(
        "affected graph oracle: {assertions} assertions, {} files, {} legacy commands; {}",
        view.files.len(),
        native.len(),
        output.display()
    );
    assert!(
        failures.is_empty(),
        "{}",
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
