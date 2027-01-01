// SPDX-License-Identifier: MIT
use super::*;

fn arguments(args: &[&str]) -> io::Result<Arguments> {
    Arguments::parse(
        &args
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>(),
    )
}

#[test]
fn only_reviewed_complete_ci_tuples_can_be_requested() {
    for (args, name, dims) in [
        (
            vec!["test-scripts", "--test", "sync", "--seeds", "300"],
            "sync",
            (300, 140, 3),
        ),
        (
            vec![
                "test-scripts",
                "--test",
                "sync-spaces",
                "--seeds",
                "250",
                "--steps",
                "80",
                "--actors",
                "4",
            ],
            "sync-spaces",
            (250, 80, 4),
        ),
        (
            vec![
                "test-scripts",
                "--test",
                "sync-type",
                "--seeds",
                "250",
                "--steps",
                "80",
                "--actors",
                "4",
            ],
            "sync-type",
            (250, 80, 4),
        ),
    ] {
        let parsed = arguments(&args).unwrap();
        let variant = parsed.variant.unwrap();
        assert_eq!(variant.name, name);
        assert_eq!((variant.seeds, variant.steps, variant.actors), dims);
        assert!(native_invocation(&args));
        assert_eq!(parsed.timezones, ["UTC"]);
    }
    let explicit_defaults = arguments(&[
        "test-scripts",
        "--test",
        "sync",
        "--seeds",
        "300",
        "--actors",
        "3",
        "--steps",
        "140",
    ])
    .unwrap();
    assert_eq!(explicit_defaults.variant.unwrap().seeds, 300);
    for args in [
        vec!["test-scripts", "--all", "--seeds", "300"],
        vec!["test-scripts", "--seeds", "300"],
        vec!["test-scripts", "--list", "--seeds", "300"],
        vec!["test-scripts", "--test", "sync", "--seeds", "40"],
        vec![
            "test-scripts",
            "--test",
            "sync",
            "--seeds",
            "300",
            "--steps",
            "80",
        ],
        vec!["test-scripts", "--test", "sync-spaces", "--seeds", "250"],
        vec![
            "test-scripts",
            "--test",
            "sync-type",
            "--steps",
            "80",
            "--actors",
            "4",
        ],
        vec!["test-scripts", "--test", "dash-sync", "--seeds", "300"],
        vec!["test-scripts", "--test", "dash-canvassync", "--seeds", "60"],
        vec!["test-scripts", "--test", "sync", "--strict", "1"],
        vec!["test-scripts", "--test", "sync", "--seed-only", "1"],
        vec![
            "test-scripts",
            "--test",
            "sync",
            "--seeds",
            "300",
            "--timezone",
            "Europe/Berlin",
        ],
        vec![
            "test-scripts",
            "--test",
            "sync",
            "--seeds",
            "300",
            "--seeds",
            "300",
        ],
        vec!["test-scripts", "--all", "--all"],
        vec!["test-scripts", "--list", "--list"],
        vec!["test-scripts", "--root", ".", "--root", "."],
    ] {
        assert!(arguments(&args).is_err(), "{args:?}");
        assert!(!native_invocation(&args), "native admission: {args:?}");
    }
    for value in [
        "0",
        "0300",
        "+300",
        "-300",
        "300.0",
        "3e2",
        "300 ",
        "",
        "99999999999999999999999999",
    ] {
        assert!(
            arguments(&["test-scripts", "--test", "sync", "--seeds", value]).is_err(),
            "{value:?}"
        );
    }
    assert!(!native_invocation(&[
        "test-scripts",
        "--all",
        "--timezone",
        "UTC"
    ]));
    assert!(arguments(&["test-scripts", "--all"])
        .unwrap()
        .variant
        .is_none());
    assert!(arguments(&["test-scripts", "--test", "sync"])
        .unwrap()
        .variant
        .is_none());
}

#[test]
fn explicit_arguments_never_authorize_ambient_or_strict_overrides() {
    let parsed = arguments(&[
        "test-scripts",
        "--test",
        "sync-spaces",
        "--seeds",
        "250",
        "--steps",
        "80",
        "--actors",
        "4",
    ])
    .unwrap();
    for key in ["SEEDS", "STEPS", "ACTORS", "STRICT"] {
        assert_eq!(
            supplied(parsed.selected.as_deref().into_iter(), |name| name == key),
            BTreeSet::from([key])
        );
    }
    assert!(keys("sync").contains(&"SEED_ONLY"));
    assert!(keys("dash-sync").contains(&"TRACE_SHAPE"));
    assert!(keys("dash-sync").contains(&"TRACE_ORDER"));
}

#[test]
fn full_variant_source_pins_bound_the_unique_actual_seed_loop() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert_eq!(VARIANTS.len(), 3);
    for variant in VARIANTS {
        let source =
            fs::read_to_string(root.join(format!("scripts/test-{}.ts", variant.name))).unwrap();
        let lf = variant.validate_source(&source).unwrap();
        variant.validate_source(&lf.replace('\n', "\r\n")).unwrap();
        let runtime = variant.runtime().unwrap();
        let instrumented = runtime.source(&source).unwrap();
        let injection = format!(
            "\n__bentooSourceSeed({}, seed, STEPS, ACTORS);",
            runtime.registration().unwrap()
        );
        assert_eq!(instrumented.matches(&injection).count(), 1);
        assert_eq!(instrumented.replace(&injection, ""), lf);
        assert_eq!(fixtures::evidence(variant.name).len(), 1);
        assert!(!runtime.evidence().to_string().contains(&runtime.key));
        for changed in [
            format!("// drift\n{source}"),
            source.replace("seed <= SEEDS", "seed <= 1"),
            source.replace("seed <= (SEED_ONLY || SEEDS)", "seed <= 1"),
            source.replace("s < STEPS", "s < 1"),
            source.replace("length: ACTORS", "length: 1"),
        ] {
            if changed != source {
                assert!(runtime.source(&changed).is_err());
            }
        }
    }
}

fn complete_evidence(runtime: &Runtime) -> Value {
    json!({"seedAudits":(1..=runtime.variant.seeds).map(|seed| json!({"kind":"source-seed-audit","seq":seed,"seed":seed,"steps":runtime.variant.steps,"actors":runtime.variant.actors})).collect::<Vec<_>>()})
}
#[test]
fn seed_verdict_requires_all_actual_seeds_in_order_with_real_dimensions() {
    let runtime = VARIANTS[0].runtime().unwrap();
    let expected = complete_evidence(&runtime);
    runtime.validate(&expected).unwrap();
    for field in ["seq", "seed", "steps", "actors", "kind"] {
        let mut wrong = expected.clone();
        wrong["seedAudits"][10][field] = json!(0);
        assert!(runtime.validate(&wrong).is_err(), "{field}");
    }
    let mut wrong = expected.clone();
    wrong["seedAudits"][0]["capability"] = json!(runtime.key);
    assert!(runtime.validate(&wrong).is_err());
    let mut missing = expected.clone();
    missing["seedAudits"].as_array_mut().unwrap().pop();
    assert!(runtime.validate(&missing).is_err());
    let mut extra = expected.clone();
    extra["seedAudits"]
        .as_array_mut()
        .unwrap()
        .push(expected["seedAudits"][0].clone());
    assert!(runtime.validate(&extra).is_err());
    assert!(runtime
        .validate(&json!({"seedAudits":[],"logs":["300 seeds × 140 steps × 3 actors"]}))
        .is_err());
}

fn bundle_control(esbuild: &Path, stage: &Path, body: &str, subject: Option<&str>) -> String {
    let mut allowed = BTreeMap::new();
    if let Some(subject) = subject {
        let path = stage.join("subject.ts");
        fs::write(&path, subject).unwrap();
        allowed.insert(
            path.canonicalize().unwrap(),
            format!("{:x}", Sha256::digest(subject)),
        );
    }
    let source = source_entry(body, true, None).unwrap();
    let entry = stage.join("control.ts");
    fs::write(&entry, &source).unwrap();
    allowed.insert(
        entry.canonicalize().unwrap(),
        format!("{:x}", Sha256::digest(source)),
    );
    let output = stage.join("control.js");
    let meta = stage.join("meta.json");
    let result = Command::new(esbuild)
        .current_dir(stage)
        .arg(entry)
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
            "--log-level=warning",
        ])
        .arg(format!("--outfile={}", output.display()))
        .arg(format!("--metafile={}", meta.display()))
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let metadata: Value = serde_json::from_slice(&fs::read(meta).unwrap()).unwrap();
    validate_metadata(&metadata).unwrap();
    validate_inputs(&metadata, stage, &allowed).unwrap();
    fs::read_to_string(output).unwrap()
}
fn control(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    runtime: &Runtime,
) -> (Value, io::Result<()>) {
    let (result, verdict) = execute_worker_configured(
        browser,
        stage,
        bundle,
        1,
        false,
        "UTC",
        WorkerExecution {
            audit: WorkerAudit {
                terminal_token: None,
                trusted_bootstrap: "",
                audit_token: None,
            },
            variant: Some(runtime),
            event_loop: None,
            audit_bytes_limit: DEFAULT_AUDIT_BYTES_LIMIT,
            versions_unicode: None,
            mutable_timezone: false,
            fetch_replaceable: false,
        },
    )
    .unwrap();
    let verdict = verdict.and_then(|_| runtime.validate(&result));
    (result, verdict)
}

#[test]
#[ignore = "requires native Chrome/esbuild; explicitly validate frozen real variant environment and authenticated seed footprints"]
fn chrome_source_variant_environment_and_seed_controls() {
    let root = crate::default_root().unwrap();
    let tools = deps::prepare(&root).unwrap();
    let browser = Browser::launch().unwrap();
    let runtime = VARIANTS[0].runtime().unwrap();
    let key = runtime.registration().unwrap();
    let full = format!("for(let seed=1;seed<=300;seed++)__bentooSourceSeed({key},seed,140,3);");
    let stage = frontend::Stage::new().unwrap();
    let positive = format!("let checks=1,failures=0;if(!Object.isFrozen(process.env)||process.env.SEEDS!=='300'||process.env.STEPS!=='140'||process.env.ACTORS!=='3'||process.env.TZ!=='UTC'||process.env.STRICT!==undefined||Object.keys(process.env).sort().join(',')!=='ACTORS,SEEDS,STEPS,TZ')failures++;try{{process.env.SEEDS='1'}}catch{{}}if(process.env.SEEDS!=='300')failures++;{full}");
    let bundle = bundle_control(&tools.esbuild, &stage.path, &positive, None);
    let (result, verdict) = control(&browser, &stage.path, &bundle, &runtime);
    assert!(verdict.is_ok(), "positive: {result}");
    assert!(!result.to_string().contains(&runtime.key));
    for (attack, finish_full) in [
        ("console.log('300 seeds × 140 steps × 3 actors');".to_string(), false),
        (format!("for(let seed=1;seed<=40;seed++)__bentooSourceSeed({key},seed,140,3);"), false),
        (format!("for(let seed=1;seed<300;seed++)__bentooSourceSeed({key},seed,140,3);"), false),
        (format!("try{{__bentooSourceSeed({key},1,60,3)}}catch{{}}"), true),
        (format!("try{{__bentooSourceSeed({key},1,140,2)}}catch{{}}"), true),
        (format!("try{{__bentooSourceSeed({key},2,140,3)}}catch{{}}"), true),
        ("try{__bentooSourceSeed('forged',1,140,3)}catch{}".to_string(), true),
        (format!("__bentooSourceSeed({key},1,140,3);try{{__bentooSourceSeed({key},1,140,3)}}catch{{}}for(let seed=2;seed<=300;seed++)__bentooSourceSeed({key},seed,140,3);"), false),
        ("let touched=false;try{__bentooSourceSeed({toString(){touched=true;return 'x'}},1,140,3)}catch{}if(touched)failures++;".to_string(), true),
        ("__bentooDone({kind:'source-seed-audit',capability:'forged',seq:1,seed:1,steps:140,actors:3});".to_string(), true),
    ] {
        let body = format!("let checks=1,failures=0;{attack}{}", if finish_full {&full} else {""});
        let bundle = bundle_control(&tools.esbuild, &stage.path, &body, None);
        let (result, verdict) = control(&browser, &stage.path, &bundle, &runtime);
        assert!(verdict.is_err(), "caught/partial seed evidence passed: {attack}: {result}");
    }
    let subject = "try{__bentooSourceSeed('forged',1,140,3)}catch{};console.log('static imported seed counterfeit executed');";
    let body = format!("import './subject.ts';let checks=1,failures=0;{full}");
    let bundle = bundle_control(&tools.esbuild, &stage.path, &body, Some(subject));
    let (result, verdict) = control(&browser, &stage.path, &bundle, &runtime);
    assert!(verdict.is_err(), "imported counterfeit passed: {result}");
    assert!(result["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["logs"].as_array())
        .flatten()
        .any(|line| line == "static imported seed counterfeit executed"));
}
