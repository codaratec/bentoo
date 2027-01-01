// SPDX-License-Identifier: MIT
use super::*;

fn fixture() -> (Snapshot, Contract) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let snapshot = Snapshot::capture(&root, ["dash/src/tabs.css".to_string()]).unwrap();
    let file = &snapshot.files["dash/src/tabs.css"];
    let contract = Contract {
        files: vec!["dash/src/tabs.css".into()],
        inputs: json!([{"path":"dash/src/tabs.css","sha256":file.sha256,"bytes":file.bytes}]),
        css: json!([{"url":snapshot.file_url("dash/src/tabs.css").unwrap()}]),
        modules: vec![snapshot.file_url("dash/src/tabs.ts").unwrap()],
    };
    (snapshot, contract)
}
fn reads() -> ReadContract<'static> {
    ReadContract {
        required: &[],
        allowed: &[],
        missing: &[],
        missing_directories: &[],
        rules: &[],
        context: None,
        context_required: false,
        observed_helper: None,
        temp_fs: false,
        stat_missing: false,
    }
}
#[test]
fn four_complete_css_rigs_have_measured_counts_without_weakening_old_suites() {
    let actual = registry::all()
        .take(62)
        .filter(|rig| registry::css_hooks(rig))
        .map(|rig| (rig.name, rig.minimum))
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        vec![
            ("dash-actions", 61),
            ("dash-computedtype", 26),
            ("dash-coltype", 28),
            ("dash-cellfmt", 75)
        ]
    );
    assert_eq!(
        actual.iter().map(|(_, minimum)| minimum).sum::<usize>(),
        190
    );
    assert_eq!(registry::all().take(62).count(), 62);
    assert_eq!(
        registry::all()
            .take(62)
            .map(|rig| rig.minimum)
            .sum::<usize>(),
        3412
    );
}
#[test]
fn css_registration_is_explicit_unique_complete_and_binds_raw_bytes() {
    let (snapshot, css) = fixture();
    let good = json!({"fileAudits":[{"op":"css-hook-registered","path":"@css-hook","inputs":css.inputs,"kind":"source-file-audit","seq":1}]});
    validate_audits_with_css(&good, &snapshot, &reads(), Some(&css)).unwrap();
    assert!(validate_audits_for(&good, &snapshot, &reads()).is_err());
    assert!(
        validate_audits_with_css(&json!({"fileAudits":[]}), &snapshot, &reads(), Some(&css))
            .is_err()
    );
    for (field, value) in [
        ("seq", json!(2)),
        ("path", json!("elsewhere")),
        ("inputs", json!([])),
        ("kind", json!("done")),
        ("capability", json!("forged")),
    ] {
        let mut bad = good.clone();
        bad["fileAudits"][0][field] = value;
        assert!(
            validate_audits_with_css(&bad, &snapshot, &reads(), Some(&css)).is_err(),
            "{field}"
        );
    }
    for field in ["sha256", "bytes", "path"] {
        let mut bad = good.clone();
        bad["fileAudits"][0]["inputs"][0][field] = json!("forged");
        assert!(
            validate_audits_with_css(&bad, &snapshot, &reads(), Some(&css)).is_err(),
            "{field}"
        );
    }
    let mut repeated = good.clone();
    let event = good["fileAudits"][0].clone();
    repeated["fileAudits"].as_array_mut().unwrap().push(event);
    assert!(validate_audits_with_css(&repeated, &snapshot, &reads(), Some(&css)).is_err());
    let old = registry::all()
        .take(62)
        .filter(|rig| !registry::css_hooks(rig))
        .collect::<Vec<_>>();
    assert_eq!(old.len(), 58);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 3222);
    for rig in old {
        assert!(Contract::capture(&snapshot, rig).unwrap().is_none());
    }
}
#[test]
fn css_owned_graph_retains_original_bytes_and_rejects_missing_or_extra_inputs() {
    let (snapshot, css) = fixture();
    let stage = frontend::Stage::new().unwrap();
    let mut allowed = BTreeMap::new();
    let file = write(
        &stage.path,
        "dash/src/tabs.css",
        snapshot.text("dash/src/tabs.css").unwrap(),
        &mut allowed,
    )
    .unwrap();
    assert_eq!(
        fs::read(&file).unwrap(),
        fs::read(snapshot.root.join("dash/src/tabs.css")).unwrap()
    );
    assert_eq!(allowed[&file], snapshot.files["dash/src/tabs.css"].sha256);
    let good = json!({"inputs":{"dash/src/tabs.css":{"bytes":0}},"outputs":{"bundle.js":{"imports":[],"exports":[]}}});
    css.graph(&good, &stage.path).unwrap();
    validate_inputs(&good, &stage.path, &allowed, false).unwrap();
    assert!(css.graph(&json!({"inputs":{}}), &stage.path).is_err());
    write(&stage.path, "extra.css", "must not disappear", &mut allowed).unwrap();
    assert!(css
        .graph(
            &json!({"inputs":{"dash/src/tabs.css":{},"extra.css":{}}}),
            &stage.path
        )
        .is_err());
    fs::write(file, "changed CSS").unwrap();
    assert!(validate_inputs(&good, &stage.path, &allowed, false).is_err());
}
fn control_bundle(
    esbuild: &Path,
    stage: &Path,
    css: &Contract,
    capability: &Capability,
    body: &str,
    import_css: bool,
) -> io::Result<String> {
    let mut allowed = BTreeMap::new();
    write(
        stage,
        "capabilities/module.mjs",
        &css.module(&capability.key, false)?,
        &mut allowed,
    )?;
    // This is real owned CSS, not a synthetic zero-byte substitute.
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dash/src/tabs.css");
    write(
        stage,
        "dash/src/tabs.css",
        &fs::read_to_string(original)?,
        &mut allowed,
    )?;
    let source = format!(
        "{}\n{}",
        if import_css {
            "import './dash/src/tabs.css';"
        } else {
            ""
        },
        script_tests::source_entry(body, true, None)?
    );
    let entry = write(stage, "control.mjs", &source, &mut allowed)?;
    bundle_configured(esbuild, stage, &entry, &allowed, Some(css), None)
}
#[test]
#[ignore = "requires native Chrome/esbuild; exact CSS-only declaration and independently sticky rejection controls"]
fn chrome_css_hook_exact_declaration_and_caught_mutation_controls() {
    let root = crate::default_root().unwrap();
    let tools = deps::prepare(&root).unwrap();
    let browser = Browser::launch().unwrap();
    let (snapshot, css) = fixture();
    let stage = frontend::Stage::new().unwrap();
    let capability = Capability::new(json!({})).unwrap();
    // Native esbuild deliberately retains a one-line object's method at a
    // different indentation. Match the original multiline declaration shape;
    // production's exact two method-source approvals remain unchanged.
    let braced = r#"{
  load(url, context, next) {
    if (url.endsWith('.css')) {
      return { format: 'module', source: 'export {}', shortCircuit: true }
    }
    return next(url, context)
  },
}"#;
    let unbraced = r#"{
  load(url, context, next) {
    if (url.endsWith('.css')) return { format: 'module', source: 'export {}', shortCircuit: true }
    return next(url, context)
  },
}"#;
    let indented = r#"{
    load(url, context, next) {
      if (url.endsWith('.css')) return { format: 'module', source: 'export {}', shortCircuit: true }
      return next(url, context)
    },
}"#;
    let run = |body: &str| {
        let bundled =
            control_bundle(&tools.esbuild, &stage.path, &css, &capability, body, true).unwrap();
        let (result, verdict) = script_tests::execute_worker_with_terminal_audit(
            &browser,
            &stage.path,
            &bundled,
            1,
            false,
            "UTC",
            script_tests::WorkerAudit {
                terminal_token: None,
                trusted_bootstrap: &capability.bootstrap,
                audit_token: Some(&capability.key),
            },
        )
        .unwrap();
        verdict.and_then(|_| validate_audits_with_css(&result, &snapshot, &reads(), Some(&css)))
    };
    for declaration in [braced, unbraced, indented] {
        run(&format!("import {{registerHooks}} from 'node:module';let checks=1,failures=0;registerHooks({declaration});")).unwrap();
    }
    for declaration in [
        "{load(url,context,next){return {format:'module',source:'export {}',shortCircuit:true}}}",
        "{resolve(){},load(url,context,next){return next(url,context)}}",
        "{get load(){return ()=>({format:'module',source:'export {}',shortCircuit:true})}}",
        "{load:()=>({format:'module',source:'export {}',shortCircuit:true})}",
        "{load(url,context,next){if(url.endsWith('.css'))return {format:'module',source:'export {const x=1}',shortCircuit:true};return next(url,context)}}",
    ]{
        assert!(run(&format!("import {{registerHooks}} from 'node:module';let checks=1,failures=0;try{{registerHooks({declaration})}}catch{{}};")).is_err(),"{declaration}");
    }
    for attack in [
        "try{registerHooks(hook)}catch{}",
        "try{control.deregister()}catch{}",
        "try{control.unknown}catch{}",
        "try{control.deregister=()=>{}}catch{}",
    ] {
        assert!(run(&format!("import {{registerHooks}} from 'node:module';let checks=1,failures=0;const hook={braced};const control=registerHooks(hook);{attack}")).is_err(),"{attack}");
    }
    for mutation in ["hook.load=()=>({format:'module',source:'export {}',shortCircuit:true})","hook.load=new Proxy(hook.load,{apply(){return {format:'module',source:'export {}',shortCircuit:true}}})","hook.load=hook.load.bind(hook)"]{
        assert!(run(&format!("import {{registerHooks}} from 'node:module';let checks=1,failures=0;const hook={braced};{mutation};try{{registerHooks(hook)}}catch{{}}")).is_err(),"{mutation}");
    }
    assert!(
        run(
            "import {registerHooks} from 'node:module';let checks=1,failures=0;void registerHooks;"
        )
        .is_err(),
        "omitted original registration must never gain loader credit"
    );
    let mut allowed = BTreeMap::new();
    let entry = write(
        &stage.path,
        "unknown.mjs",
        "try { await import('node:module') } catch {}",
        &mut allowed,
    )
    .unwrap();
    assert!(
        bundle(&tools.esbuild, &stage.path, &entry, &allowed).is_err(),
        "unapproved rigs must not get any module hook alias"
    );
}

#[test]
fn resolve_css_hook_declaration_is_exact_pin_only() {
    assert_eq!(
        registry::all()
            .filter(|rig| registry::resolve_css_hook(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["dash-rust-pivot"]
    );
    let (_, css) = fixture();
    let load_only = css.module("key", false).unwrap();
    let with_resolve = css.module("key", true).unwrap();
    assert!(!load_only.contains("\"resolve\":true"));
    assert!(!load_only.contains("\"cssSpecifiers\":["));
    assert!(with_resolve.contains("\"resolve\":true"));
    assert!(with_resolve.contains("\"cssSpecifiers\":["));
}
