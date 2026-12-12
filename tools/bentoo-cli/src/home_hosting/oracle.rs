// SPDX-License-Identifier: MIT
//! Test-only finite capabilities around complete, source-pinned legacy modules.
//! Assertions and policy bodies are never rewritten. Every audited native
//! result is computed separately; this is not a Node supervisor replacement.
use super::*;
use std::{fs, process::Command};
fn root() -> PathBuf {
    crate::default_root().unwrap().canonicalize().unwrap()
}
fn compile(tool: &Path, input: &Path, output: &Path, args: &[String]) {
    let out = Command::new(tool)
        .arg(input)
        .args(args)
        .arg(format!("--outfile={}", output.display()))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn text(reads: &mut evidence::ReadSet, root: &Path, name: &str, pin: &str) -> String {
    let source =
        String::from_utf8(reads.snapshot.read(&root.join(name), 1024 * 1024).unwrap()).unwrap();
    assert_eq!(
        hash(source.replace("\r\n", "\n")),
        pin,
        "complete original source pin: {name}"
    );
    source
}
fn tree(
    reads: &mut evidence::ReadSet,
    path: &Path,
    virtual_path: &str,
    files: &mut serde_json::Map<String, Value>,
    dirs: &mut serde_json::Map<String, Value>,
) {
    let entries = reads.directory(path).unwrap();
    dirs.insert(
        virtual_path.into(),
        json!(entries.iter().map(|(name, _)| name).collect::<Vec<_>>()),
    );
    for (name, directory) in entries {
        let p = format!("{virtual_path}/{name}");
        if directory {
            tree(reads, &path.join(&name), &p, files, dirs)
        } else {
            // scanApexTree reads arbitrary regular files as Latin-1, including
            // site-src/og.png. Keep exact bytes; decoding during capture would
            // either reject real input or silently change association checks.
            files.insert(
                p,
                json!(reads
                    .snapshot
                    .read(&path.join(&name), 64 * 1024 * 1024)
                    .unwrap()),
            );
        }
    }
}
fn transform(stage: &Path, tool: &Path, name: &str, relative: &str, source: &[u8]) {
    let output = stage.join(relative);
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    // Compile only the bytes admitted by the held authority snapshot, never a
    // later live root path. A transient source edit+undo cannot become input.
    let captured = stage.join("captured").join(name);
    fs::create_dir_all(captured.parent().unwrap()).unwrap();
    fs::write(&captured, source).unwrap();
    compile(
        tool,
        &captured,
        &output,
        &[
            "--format=esm".into(),
            "--platform=browser".into(),
            "--log-level=warning".into(),
            format!(
                "--define:import.meta.url={}",
                json!(format!("file:///repo/{name}"))
            ),
            "--define:process=__oracleProcess".into(),
        ],
    );
    let source = fs::read_to_string(&output).unwrap();
    let source = if source.starts_with("#!") {
        source.split_once('\n').unwrap().1
    } else {
        &source
    };
    // Use a MODULE-relative specifier. A Windows verbatim path rendered with
    // forward slashes starts //?/ and esbuild treats it as a network-relative
    // external URL, which must never escape into the worker bundle.
    let depth = Path::new(relative).components().count() - 1;
    let adapter = format!("{}oracle_adapter.js", "../".repeat(depth));
    fs::write(
        output,
        format!(
            "import {{oracleProcess as __oracleProcess}} from {};\n{source}",
            json!(adapter)
        ),
    )
    .unwrap();
}
fn setup(root: &Path, stage: &Path, tool: &Path) -> evidence::ReadSet {
    let mut reads = evidence::ReadSet::new(root).unwrap();
    let well_known_source = text(
        &mut reads,
        root,
        "scripts/well-known.mjs",
        "6febc7b52be956cb6791c4d85acd07bbfc52a0a12d72b243f7345118a3d775af",
    );
    fs::write(
        stage.join("oracle_adapter.js"),
        include_str!("oracle_adapter.js"),
    )
    .unwrap();
    for (name,exports) in [
        ("fs","fs as default,existsSync,readdirSync,readFileSync,realpathSync,statSync,mkdirSync,mkdtempSync,rmSync,writeFileSync"),
        ("path","path as default,dirname,join,relative,resolve"),("url","fileURLToPath,pathToFileURL"),
        ("crypto","randomBytes"),("dns/promises","lookup"),("os","tmpdir"),("child_process","spawnSync"),("http","http as default")]{
        let p=stage.join(format!("alias/{}.mjs",name.replace('/',"-")));fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p,format!("export {{{exports}}} from '../oracle_adapter.js';")).unwrap();
    }
    for name in [
        "scripts/check-home-web-hosting.mjs",
        "scripts/check-id-hosting.mjs",
        "scripts/lib/id-hosting-rules.mjs",
        "scripts/well-known.mjs",
        "home/web/serve.mjs",
    ] {
        let captured = reads.snapshot.read(&root.join(name), 1024 * 1024).unwrap();
        transform(stage, tool, name, &format!("original/{name}"), &captured);
    }
    // Compile the COMPLETE well-known module for its original repoRows dynamic
    // import. Its CLI guard is false, so no writer is invoked or exposed.
    fs::write(
        stage.join("oracle_data.mjs"),
        "export default {files:{},dirs:{}};",
    )
    .unwrap();
    let well = stage.join("well-known.bundle.mjs");
    bundle(
        tool,
        &stage.join("original/scripts/well-known.mjs"),
        &well,
        stage,
    );
    let mut files = serde_json::Map::new();
    let mut dirs = serde_json::Map::new();
    tree(
        &mut reads,
        &root.join("site-src"),
        "/repo/site-src",
        &mut files,
        &mut dirs,
    );
    files.insert(
        "/repo/scripts/well-known.mjs".into(),
        json!(well_known_source.into_bytes()),
    );
    dirs.insert("/repo/scripts".into(), json!(["well-known.mjs"]));
    dirs.insert("/repo".into(), json!(["site-src", "scripts"]));
    dirs.insert("/tmp".into(), json!([]));
    dirs.insert("/".into(), json!(["repo", "tmp"]));
    fs::write(stage.join("oracle_data.mjs"),format!("export default {};",json!({"files":files,"dirs":dirs,"order":if cfg!(windows){"native"}else{"utf8"},"wellKnown":fs::read_to_string(well).unwrap()}))).unwrap();
    reads.verify().unwrap();
    reads
}
fn bundle(tool: &Path, input: &Path, output: &Path, stage: &Path) {
    let metadata = output.with_extension("meta.json");
    let mut args = vec![
        "--bundle".into(),
        "--format=esm".into(),
        "--platform=browser".into(),
        "--tree-shaking=false".into(),
        "--log-level=warning".into(),
        format!("--metafile={}", metadata.display()),
    ];
    for name in [
        "fs",
        "path",
        "url",
        "crypto",
        "dns/promises",
        "os",
        "child_process",
        "http",
    ] {
        args.push(format!(
            "--alias:node:{name}={}",
            stage
                .join(format!("alias/{}.mjs", name.replace('/', "-")))
                .display()
        ));
    }
    compile(tool, input, output, &args);
    let meta: Value = serde_json::from_slice(&fs::read(metadata).unwrap()).unwrap();
    let outputs = meta["outputs"].as_object().unwrap();
    assert_eq!(
        outputs.len(),
        1,
        "hosting source oracle must produce one bundle"
    );
    for item in outputs.values() {
        assert!(
            item["imports"].as_array().unwrap().is_empty(),
            "hosting source bundle retained an unresolved/external import: {}",
            item["imports"]
        );
    }
}
fn execute(
    root: &Path,
    stage: &Path,
    tool: &Path,
    input: &str,
    minimum: usize,
    terminal: Option<&str>,
) -> Value {
    let entry = stage.join("entry.mjs");
    let output = stage.join("bundle.mjs");
    fs::write(&entry, input).unwrap();
    bundle(tool, &entry, &output, stage);
    let key = crate::script_tests::terminal_registration_token().unwrap();
    let bootstrap=format!("Object.defineProperty(self,'__hostingAudit',{{value:(record)=>__bentooEmit({{kind:'source-file-audit',capability:{},record}})}});",json!(key));
    let browser = crate::browser::Browser::launch().unwrap();
    let (result, verdict) = crate::script_tests::execute_worker_with_terminal_audit(
        &browser,
        stage,
        &fs::read_to_string(output).unwrap(),
        minimum,
        false,
        "UTC",
        crate::script_tests::WorkerAudit {
            terminal_token: terminal,
            trusted_bootstrap: &bootstrap,
            audit_token: Some(&key),
            reviewed_skip_note: None,
        },
    )
    .unwrap();
    assert!(verdict.is_ok(), "{verdict:?}\n{result:#}");
    let _ = root;
    result
}
fn wrap(stage: &Path, module: &str, names: &[&str]) {
    let raw = if module.contains("lib/") {
        format!("../../original/{module}")
    } else {
        format!("../original/{module}")
    };
    let adapter = if module.contains("lib/") {
        "../../oracle_adapter.js"
    } else {
        "../oracle_adapter.js"
    };
    let mut source = format!(
        "import * as original from {};import{{audit}}from {};export * from {};\n",
        json!(raw),
        json!(adapter),
        json!(raw)
    );
    for name in names {
        let asynchronous = matches!(*name, "gather" | "repoRows");
        source.push_str(&format!("export {}function {name}(...args){{const result={}original.{name}(...args);return audit({name:?},args,result)}}\n",if asynchronous{"async "}else{""},if asynchronous{"await "}else{""}));
    }
    let path = stage.join(module);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, source).unwrap();
}
fn option_string<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}
fn native_policy(record: &Value) -> Value {
    let a = record["args"].as_array().unwrap();
    let opt = |i: usize| a.get(i).and_then(Value::as_str);
    let false_or = |v: Option<String>| v.map_or(json!(false), Value::String);
    match record["kind"].as_str().unwrap() {
        "coopProblem" => false_or(coop_problem(opt(0).unwrap(), opt(1)).unwrap()),
        "framingProblem" => false_or(framing_problem(
            opt(0),
            opt(1),
            a.get(2)
                .and_then(|v| v["requireXfo"].as_bool())
                .unwrap_or(true),
        )),
        "rpHtmlCspProblem" => false_or(rp_html_csp_problem(
            opt(0),
            a.get(1)
                .and_then(|v| v["isVoid"].as_bool())
                .unwrap_or(false),
        )),
        "webauthnFileServed" => json!(webauthn_file_served(a[0].as_f64())),
        "parseZoneListing" => json!(parse_zone_listing(opt(0).unwrap()).unwrap()),
        "zoneProblems" => {
            let records: Vec<Record> = serde_json::from_value(a[0].clone()).unwrap();
            let options = a.get(1).unwrap_or(&Value::Null);
            json!(zone_problems(
                &records,
                option_string(options, "rp").unwrap_or(RP),
                option_string(options, "signin").unwrap_or(SIGNIN)
            ))
        }
        other => panic!("unknown policy audit {other}"),
    }
}
fn options(v: &Value) -> EvaluationOptions {
    EvaluationOptions {
        live: v["live"].as_bool().unwrap_or(false),
        allow_unreachable: v["allowUnreachable"]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str().unwrap().into()).collect())
            .unwrap_or_default(),
        hosts: v
            .get("hosts")
            .map(|v| serde_json::from_value(v.clone()).unwrap())
            .unwrap_or_else(default_hosts),
        void_path: match v.get("voidPath") {
            None => Some(VOID_PATH.into()),
            Some(Value::Null) => None,
            Some(s) => Some(s.as_str().unwrap().into()),
        },
    }
}
fn gather_expected(args: &Value, result: &Value) -> Value {
    struct Recorded {
        obs: Vec<Value>,
        index: usize,
    }
    impl Transport for Recorded {
        fn fetch(&mut self, p: &FetchProbe) -> io::Result<FetchOutcome> {
            let o = &self.obs[self.index];
            self.index += 1;
            assert_eq!(o["url"], p.url);
            assert_eq!(o["role"], p.role);
            assert_eq!(o["path"], p.path);
            if let Some(status) = o["status"].as_u64() {
                Ok(FetchOutcome::Answered {
                    status: status.try_into().unwrap(),
                    headers: serde_json::from_value(o["headers"].clone()).unwrap(),
                    body: o["body"].as_str().unwrap().into(),
                })
            } else {
                Ok(FetchOutcome::Unreachable(
                    o["error"].as_str().unwrap().into(),
                ))
            }
        }
        fn resolve(&mut self, p: &DnsProbe) -> io::Result<(Vec<String>, Option<String>)> {
            let o = &self.obs[self.index];
            self.index += 1;
            assert_eq!(o["host"], p.host);
            Ok((
                serde_json::from_value(o["resolved"].clone()).unwrap(),
                o["error"].as_str().map(str::to_string),
            ))
        }
    }
    let v = &args[1];
    let opts = GatherOptions {
        label: Some(v["label"].as_str().unwrap().into()),
        void_path: options(v).void_path,
        extra_paths: v["extraPaths"]
            .as_array()
            .map(|v| {
                v.iter()
                    .map(|p| {
                        (
                            p["role"].as_str().unwrap().into(),
                            p["path"].as_str().unwrap().into(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
    };
    let mut recorded = Recorded {
        obs: serde_json::from_value(result.clone()).unwrap(),
        index: 0,
    };
    let out = gather_with(
        &serde_json::from_value(args[0].clone()).unwrap(),
        &opts,
        &mut recorded,
    )
    .unwrap();
    assert_eq!(recorded.index, recorded.obs.len());
    json!(out)
}
fn format_rows(rows: &[Row]) -> String {
    let mut s = String::new();
    for r in rows {
        s += &format!(
            "{}  {:<22} {} [{} checked]\n",
            if r.fails.is_empty() { "ok  " } else { "FAIL" },
            r.id,
            r.title,
            r.checked
        );
        for f in &r.fails {
            s += &format!("        - {f}\n")
        }
        for n in r.notes.as_deref().unwrap_or(&[]) {
            s += &format!("        · {n}\n")
        }
    }
    let bad = rows.iter().filter(|r| !r.fails.is_empty()).count();
    s += &if bad == 0 {
        format!("all {} rows hold\n", rows.len())
    } else {
        format!("{bad} row(s) failed\n")
    };
    s
}
fn map_path(owned: &Path, v: &str) -> PathBuf {
    assert!(v.starts_with("/tmp/"));
    assert!(!v.contains(".."));
    owned.join(v.trim_start_matches('/'))
}
#[test]
#[ignore = "requires native esbuild and Chrome; whole original id rig plus independent Rust policy and real fixture scans"]
fn complete_original_identity_rig_and_every_evaluation_match_native() {
    let root = root();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let owned =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let tools = crate::deps::prepare(&root).unwrap();
    let mut authority = setup(&root, &stage.path, &tools.esbuild);
    wrap(
        &stage.path,
        "scripts/check-id-hosting.mjs",
        &["gather", "evaluate", "repoRows", "scanApexTree", "zoneRows"],
    );
    wrap(
        &stage.path,
        "scripts/lib/id-hosting-rules.mjs",
        &[
            "coopProblem",
            "framingProblem",
            "rpHtmlCspProblem",
            "webauthnFileServed",
            "parseZoneListing",
            "zoneProblems",
        ],
    );
    let source = text(
        &mut authority,
        &root,
        "scripts/test-check-id-hosting.mjs",
        "f5f38e54e875fee22134ac7dbb7a3091023c0219dbe8d3148caf7e3cada8c944",
    );
    let token = crate::script_tests::terminal_registration_token().unwrap();
    let entry = crate::script_tests::source_entry(&source, true, Some(&token)).unwrap();
    let raw = stage.path.join("raw-entry.mjs");
    fs::write(&raw, entry).unwrap();
    compile(
        &tools.esbuild,
        &raw,
        &stage.path.join("scripts/test-check-id-hosting.mjs"),
        &[
            "--format=esm".into(),
            "--platform=browser".into(),
            "--log-level=warning".into(),
            "--define:process.execPath=\"native-hosting-oracle\"".into(),
            "--define:import.meta.url=\"file:///repo/scripts/test-check-id-hosting.mjs\"".into(),
        ],
    );
    // The two original spawnSync assertions use a fixed child-process seam.
    // It runs the complete original row producer/report behavior; Rust checks
    // both results below. This does NOT claim a Node process supervisor port.
    let driver="import{setCli}from './oracle_adapter.js';import{repoRows,zoneRows}from './original/scripts/check-id-hosting.mjs';const repo=await repoRows();setCli((path,text)=>{const rows=repo.concat(zoneRows([{label:path,text}]));let stdout='',bad=0;for(const r of rows){const ok=!r.fails.length;if(!ok)bad++;stdout+=`${ok?'ok  ':'FAIL'}  ${r.id.padEnd(22)} ${r.title} [${r.checked} checked]\\n`;for(const f of r.fails)stdout+=`        - ${f}\\n`;for(const n of r.notes||[])stdout+=`        · ${n}\\n`;}stdout+=bad?`${bad} row(s) failed\\n`:`all ${rows.length} rows hold\\n`;return{status:bad?1:0,stdout};});await import('./scripts/test-check-id-hosting.mjs');";
    // Extra differential evidence is separate from the unchanged rig's 149
    // original assertions and terminal counters.
    let driver=format!("import{{parseZoneListing as originalRootZone}}from './original/scripts/lib/id-hosting-rules.mjs';import{{audit as extraAudit}}from './oracle_adapter.js';extraAudit('root-origin-case',[{0}],originalRootZone({0}));\n{driver}",json!("$ORIGIN .\nid.bento.page 1 IN A 192.0.2.1\nsignin.id.bento.page 1 IN A 192.0.2.2\n"));
    let result = execute(
        &root,
        &stage.path,
        &tools.esbuild,
        &driver,
        149,
        Some(&token),
    );
    let audits = result["fileAudits"].as_array().unwrap();
    let mut root_origin_cases = 0;
    let (mut evaluations, mut gatherings, mut scans, mut repos, mut cli) = (0, 0, 0, 0, 0);
    for frame in audits {
        let r = &frame["record"];
        let a = &r["args"];
        let kind = r["kind"].as_str().unwrap();
        let expected = match kind {
            "mkdir" => {
                fs::create_dir_all(map_path(&owned.path, r["path"].as_str().unwrap())).unwrap();
                continue;
            }
            "write" => {
                fs::write(
                    map_path(&owned.path, r["path"].as_str().unwrap()),
                    r["text"].as_str().unwrap(),
                )
                .unwrap();
                continue;
            }
            // Keep native fixtures until the complete report has been checked;
            // the JS logical remove is an owned test-boundary operation only.
            "remove" => continue,
            "evaluate" => {
                evaluations += 1;
                json!(evaluate(
                    a[0].as_array().unwrap(),
                    &options(a.get(1).unwrap_or(&Value::Null))
                )
                .unwrap())
            }
            "gather" => {
                gatherings += 1;
                gather_expected(a, &r["result"])
            }
            "zoneRows" => {
                let listings = a[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| {
                        (
                            v["label"].as_str().unwrap().into(),
                            v["text"].as_str().unwrap().into(),
                        )
                    })
                    .collect::<Vec<_>>();
                let opt = a.get(1).unwrap_or(&Value::Null);
                json!(zone_rows(
                    &listings,
                    opt["live"].as_bool().unwrap_or(false),
                    &options(opt).hosts
                )
                .unwrap())
            }
            "root-origin-case" => {
                root_origin_cases += 1;
                json!(parse_zone_listing(a[0].as_str().unwrap()).unwrap())
            }
            "repoRows" => {
                repos += 1;
                let path = a[0]
                    .as_str()
                    .map(|s| map_path(&owned.path, s))
                    .unwrap_or_else(|| root.clone());
                let mut reads = evidence::ReadSet::new(&root).unwrap();
                let rows = repo::repo(&mut reads, &path).unwrap();
                reads.verify().unwrap();
                json!(rows)
            }
            "scanApexTree" => {
                scans += 1;
                let v = a[0].as_str().unwrap();
                let mut reads = evidence::ReadSet::new(&root).unwrap();
                let result = repo::scan(&mut reads, &map_path(&owned.path, v), None, v).unwrap();
                reads.verify().unwrap();
                json!(result)
            }
            "cli" => {
                cli += 1;
                let path = r["path"].as_str().unwrap();
                let mut rows = repo_rows(&root).unwrap();
                rows.extend(
                    zone_rows(
                        &[(
                            path.into(),
                            fs::read_to_string(map_path(&owned.path, path)).unwrap(),
                        )],
                        false,
                        &default_hosts(),
                    )
                    .unwrap(),
                );
                json!({"status":u8::from(rows.iter().any(|r|!r.fails.is_empty())),"stdout":format_rows(&rows)})
            }
            _ => native_policy(r),
        };
        assert_eq!(expected, r["result"], "native differential for {kind}: {a}");
    }
    assert!(evaluations >= 30 && gatherings >= 30);
    assert_eq!(scans, 7);
    assert_eq!(repos, 3);
    assert_eq!(cli, 2);
    assert_eq!(root_origin_cases, 1);
    authority.verify().unwrap();
    eprintln!("whole original identity rig checks={}, authenticated audits={}, native evaluations={evaluations}, gathers={gatherings}, scans={scans}, repos={repos}, CLI seams={cli}",result["results"][0]["checks"],audits.len());
}

#[test]
#[ignore = "requires native esbuild and Chrome; complete original offline home checker and parseHeaders"]
fn complete_original_home_checker_matches_real_native_fixtures() {
    let root = root();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let fixtures =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let tools = crate::deps::prepare(&root).unwrap();
    let mut authority = setup(&root, &stage.path, &tools.esbuild);
    let data_path = stage.path.join("oracle_data.mjs");
    let old = fs::read_to_string(&data_path).unwrap();
    let mut data: Value = serde_json::from_str(
        old.strip_prefix("export default ")
            .unwrap()
            .strip_suffix(';')
            .unwrap(),
    )
    .unwrap();
    let valid = [
        "/",
        "/index.html",
        "/nested/index.html",
        "/nested/",
        "/extra.html",
        "/info.html",
        "/404.html",
    ]
    .iter()
    .map(|p| format!("{p}\n  Content-Security-Policy: frame-ancestors 'none'\n"))
    .collect::<String>();
    let headers=[valid.to_string(),valid.replace("frame-ancestors 'none'","default-src *"),valid.replace("  Content-Security-Policy:","  Cross-Origin-Opener-Policy: same-origin\n  Content-Security-Policy:"),valid.replace("\n","\r\n"),format!("{valid}/extra.html\n  Content-Security-Policy: frame-ancestors 'self', frame-ancestors 'none'\n"),format!("{valid}/well-known/webauthn\n  Constructor: harmless\n"),format!("{valid}/x/\n  Content-Security-Policy: frame-ancestors 'none'\n  Content-Security-Policy: default-src *\n  Cross-Origin-Opener-Policy: unsafe-none\n  Cross-Origin-Opener-Policy: same-origin-allow-popups\n"),"# no rules\n".into()];
    let mut expected = vec![];
    let mut cases = vec![];
    for (i, h) in headers.iter().enumerate() {
        let dir = fixtures.path.join(format!("case{i}"));
        fs::create_dir_all(dir.join("library/nested")).unwrap();
        fs::write(dir.join("library/index.html"), "<!doctype html>").unwrap();
        fs::write(dir.join("library/nested/index.html"), "").unwrap();
        for name in ["extra.html", "info.html", "404.html"] {
            fs::write(dir.join("library").join(name), "").unwrap();
        }
        if i == 4 {
            fs::write(dir.join("library/UPPER.HTML"), "").unwrap();
        }
        fs::write(dir.join("library/_headers"), h).unwrap();
        if i == 5 {
            fs::create_dir(dir.join("library/.well-known")).unwrap();
            fs::write(dir.join("library/.well-known/webauthn"), "{}").unwrap();
        }
        let virtual_path = format!("/homes/case{i}");
        let (mut files, mut dirs) = (serde_json::Map::new(), serde_json::Map::new());
        tree(&mut authority, &dir, &virtual_path, &mut files, &mut dirs);
        data["files"].as_object_mut().unwrap().extend(files);
        data["dirs"].as_object_mut().unwrap().extend(dirs);
        expected.push(json!(home_web_hosting_problems(&root, &dir).unwrap()));
        cases.push(virtual_path);
    }
    cases.push("/homes/missing".into());
    expected.push(Value::Null);
    fs::write(data_path, format!("export default {data};")).unwrap();
    let driver=format!("import{{homeWebHostingProblems}}from './original/scripts/check-home-web-hosting.mjs';import{{audit}}from './oracle_adapter.js';for(const p of {})audit('home',[p],homeWebHostingProblems(p));__bentooDone({{checks:{},failures:0}});",json!(cases),cases.len());
    let result = execute(
        &root,
        &stage.path,
        &tools.esbuild,
        &driver,
        cases.len(),
        None,
    );
    let actual = result["fileAudits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            assert_eq!(v["record"]["kind"], "home");
            v["record"]["result"].clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
    authority.verify().unwrap();
}
