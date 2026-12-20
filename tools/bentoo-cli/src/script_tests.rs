// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Run original pure TypeScript rigs using native esbuild and isolated Chrome workers.
//! No Node process, filesystem polyfill, or rewritten assertion body.
use crate::{browser::Browser, deps, frontend};
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path, process::Command};
#[cfg(test)]
#[path = "script_tests/buffer_tests.rs"]
mod buffer_tests;
#[path = "script_tests/environment.rs"]
mod environment;
#[path = "script_tests/fixtures.rs"]
mod fixtures;
#[path = "script_tests/observed.rs"]
mod observed;
pub(crate) use observed::{source_entry_observed, ObservedHelper};
#[cfg(test)]
#[path = "script_tests/event_loop_tests.rs"]
mod event_loop_tests;
#[cfg(test)]
#[path = "script_tests/terminal_tests.rs"]
mod terminal_tests;

#[derive(Clone, Copy)]
struct SourceRig {
    name: &'static str,
    minimum: usize,
    assertions: Option<&'static str>,
    failure_counter: bool,
    buffer: bool,
    terminal: Option<TerminalApproval>,
    /// Reviewed Node event-loop profile: real timers and the original Node
    /// global shape, with this idle deadline in milliseconds for a manual
    /// completion. `None` keeps every timer and worker capability forbidden.
    event_loop: Option<u64>,
    /// A source-pinned rig whose lexical counters are not `checks`/`failures`.
    counter_profile: Option<NamedSourceCounters>,
}
#[derive(Clone, Copy)]
struct TerminalApproval {
    normalized_sha256: &'static str,
    statement: &'static str,
}
const fn rig(name: &'static str, minimum: usize) -> SourceRig {
    SourceRig {
        name,
        minimum,
        assertions: None,
        failure_counter: true,
        buffer: false,
        terminal: None,
        event_loop: None,
        counter_profile: None,
    }
}
const fn asserting(
    name: &'static str,
    minimum: usize,
    mode: &'static str,
    failure_counter: bool,
    buffer: bool,
) -> SourceRig {
    SourceRig {
        name,
        minimum,
        assertions: Some(mode),
        failure_counter,
        buffer,
        terminal: None,
        event_loop: None,
        counter_profile: None,
    }
}
const fn rig_named(
    name: &'static str,
    minimum: usize,
    counter_profile: NamedSourceCounters,
) -> SourceRig {
    SourceRig {
        counter_profile: Some(counter_profile),
        ..rig(name, minimum)
    }
}
const fn terminal(
    name: &'static str,
    minimum: usize,
    normalized_sha256: &'static str,
    semicolon: bool,
) -> SourceRig {
    // Full original bodies reviewed at their admission commits. Pins are never
    // generated from current source by the build or test-discovery tooling.
    SourceRig {
        terminal: Some(TerminalApproval {
            normalized_sha256,
            statement: if semicolon {
                "process.exit(failures ? 1 : 0);"
            } else {
                "process.exit(failures ? 1 : 0)"
            },
        }),
        ..rig(name, minimum)
    }
}
fn validate_terminal_source(source: &str, approval: TerminalApproval) -> io::Result<String> {
    let normalized = source.replace("\r\n", "\n");
    let hash = format!("{:x}", Sha256::digest(normalized.as_bytes()));
    if hash != approval.normalized_sha256 {
        return Err(invalid(
            "approved terminal rig source changed; review its complete original body before updating the pin",
        ));
    }
    if normalized
        .trim_end_matches([' ', '\t', '\n'])
        .rsplit('\n')
        .next()
        != Some(approval.statement)
        || normalized.matches("process.exit(").count() != 1
    {
        return Err(invalid(
            "approved terminal rig must have exactly its reviewed final success/failure exit",
        ));
    }
    Ok(hash)
}
pub(crate) fn terminal_registration_token() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    OsRng.try_fill_bytes(&mut bytes).map_err(invalid)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
mod named_counters;
pub(crate) use named_counters::{
    source_entry_with_counter_names, source_entry_with_named_counters, NamedSourceCounters,
};
pub(crate) fn source_entry(
    source: &str,
    failure_counter: bool,
    terminal_token: Option<&str>,
) -> io::Result<String> {
    let source = source
        .strip_prefix("#!")
        .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
        .unwrap_or(source);
    if let Some(token) = terminal_token {
        let token = serde_json::to_string(token).map_err(invalid)?;
        Ok(format!(
            "__bentooSetTerminalCapture({token}, () => ({{checks, failures}}));\n{source}\n;__bentooTerminalFallthrough();\n"
        ))
    } else {
        Ok(format!(
            "{source}\n;__bentooDone({{checks, failures:{}}});\n",
            if failure_counter { "failures" } else { "0" }
        ))
    }
}
const TESTS: &[SourceRig] = &[
    rig("spaces-calc", 90),
    rig("dash-formula", 55),
    rig("dash-filter", 110),
    rig("dash-pivot", 107),
    rig("type-math", 97),
    rig("type-layout", 88),
    rig("type-blocks", 38),
    rig("type-toc", 49),
    rig("type-cite", 143),
    rig("preview", 28),
    asserting("mail-mime", 225, "legacy", true, false),
    asserting("mail-ical", 221, "legacy", true, true),
    asserting("mail-model", 173, "strict", true, false),
    asserting("mail-thread", 93, "legacy", true, false),
    asserting("mail-callayout", 140, "legacy", true, false),
    asserting("form-rust-runtime", 11172, "strict", false, false),
    asserting("dash-xlsx-metadata", 69, "strict", false, true),
    rig("type-model", 33),
    rig("type-styles", 102),
    rig("type-xref", 58),
    rig("type-redline", 29),
    rig("draw-model", 229),
    rig("talk-model", 166),
    rig("talk-md", 59),
    rig("spaces-journal", 45),
    rig("spaces-gantt", 114),
    rig("spaces-trail", 175),
    rig("type-comments", 105),
    rig("type-link", 85),
    rig("type-find", 51),
    rig("type-image", 23),
    rig("type-print", 24),
    rig("draw-store", 264),
    rig("draw-preview", 10),
    rig("draw-svg", 318),
    rig("spaces-md-strict", 163),
    rig("mail-invite", 41),
    rig("dash-a1", 114),
    rig("dash-canvascells", 14),
    rig("dash-cellprops", 123),
    rig("dash-xlsx-canvas", 30),
    rig("dash-cellformula", 50),
    rig("dash-canvasformula", 66),
    rig("dash-functions", 177),
    rig("dash-excel-functions", 71),
    rig("dash-about", 21),
    rig("dash-canvassync", 284),
    rig("dash-chart", 52),
    rig("dash-chartbind", 26),
    rig("dash-comments", 60),
    rig("dash-condfmt", 109),
    rig("dash-import", 52),
    rig("dash-model", 42),
    rig("dash-pivotfields", 53),
    rig("dash-preview", 47),
    rig("dash-print", 88),
    rig("dash-rowcol", 127),
    rig("dash-share", 23),
    rig("dash-sql", 154),
    rig("dash-story", 106),
    rig("dash-validate", 109),
    rig("dash-viz3d", 143),
    rig("spaces-caret", 45),
    rig("talk-sync", 60),
    terminal(
        "form-logic",
        206,
        "2f1d7daa07177f059120226cd8a14833c7513edbc1e2c0cdc86272ebd9c8a6f5",
        false,
    ),
    terminal(
        "form-model",
        194,
        "9e81f7ddcc5345a54a223c48d9ac854da3f9ab019ad2847e45bac7e5a8ecbb14",
        false,
    ),
    terminal(
        "form-results",
        65,
        "447b2c0e4c4fa92c086f5fa07aa3dd423643085de6aa7973000ef854e9581251",
        false,
    ),
    terminal(
        "form-dashdoc",
        75,
        "f12ac4415228af401bcc829f77314c763113a09e53bba1e2661a3e3fd27d4725",
        false,
    ),
    terminal(
        "draw-spatial",
        30,
        "babeddba6a47adf142e5068a7dd5212911fac500718fa7d90eb96120216bc765",
        true,
    ),
    terminal(
        "dash-csv-export",
        17,
        "dcb8336c7efd6349c7051b2d61d2a01c18b4d4554590f4aaa50847cfc15512e0",
        false,
    ),
    terminal(
        "dash-fill",
        26,
        "b9187bf0fa89addb0746b449aa8c408591675006309a6bb3e6a21fd612e01570",
        false,
    ),
    terminal(
        "dash-placement",
        33,
        "12293f4b6d69d7cf745d3f7752f211099833cf54b44b1aae983d642e6fc99db5",
        false,
    ),
    terminal(
        "dash-placed-refs",
        19,
        "0b81de9f4684581c3fceb207365e99394abac91556334960199c26b15bb70878",
        false,
    ),
    terminal(
        "dash-attrs",
        134,
        "379c47cbcf88ef267d3fe5d44426105e5ac6484dbf04834f97ec5bd62f972ef0",
        false,
    ),
    terminal(
        "spaces-roundtrip",
        34,
        "dc00b8e80bb6aa8d55127987721ae317e0275c34c4ea2deffdf99ad809e76143",
        false,
    ),
    terminal(
        "restore",
        54,
        "a8b4908f8a963abedd3ee8cbb737a1d7e6cd2e3cfe2576b607be370a78abcfed",
        false,
    ),
    terminal(
        "field-class",
        73,
        "10e8d5fbcfbf559489faf0e98fa6f7ab996472a5435a71c8656e2d57f9fdf345",
        false,
    ),
    terminal(
        "zip-bomb",
        7,
        "11d669bd8dd81d9dae264f685643e0217926b0ddbc826c180f912c1af5b498f1",
        false,
    ),
    // Additional original pure rigs reviewed at 1b9803f8.
    rig("clipboard", 98),
    rig("crdt-delprop", 22),
    rig("layouts", 9),
    rig("slide-store", 20),
    rig("slides-measure-geom", 32),
    rig("sync-flat", 21),
    rig("sync-parent-text", 15),
    rig("sync-shape", 28),
    rig("theme", 43),
    rig("validate", 57),
    rig("dash-canvas", 83),
    rig("dash-gl", 73),
    rig("dash-panels", 40),
    rig("dash-tabs", 112),
    rig("sync-spaces", 16),
    rig("sync-type", 26),
    terminal(
        "broadcast-follow",
        26,
        "479b944b6d2f09d0be2bc38fec774137f901ea3e69ba1bba3d73ca0c2b6e49af",
        false,
    ),
    terminal(
        "slides-code-fence",
        41,
        "056db04a106f6b12f6c9a90ed16038c9dd69fb59287acbc8a29995441d00587a",
        false,
    ),
    terminal(
        "slides-contrast",
        17,
        "08e75360d4023025a695fa526a4f7e4aafef04500d3443f655a55dc58cb5c39a",
        false,
    ),
    terminal(
        "slides-derive",
        6,
        "c6669891a0f73e943bc0e4631fa5e51ea131848a9d3b027e0f09ebf2361c8202",
        false,
    ),
    terminal(
        "slides-gate-keys",
        51,
        "c922ba9412c97c50fb76d631da4f5347095de9116ab92b84035042907faeb63e",
        false,
    ),
    terminal(
        "slides-hint-keys",
        10,
        "826bcf34b69f8ed6673eadb849b2563a3c31f54c9df60d6cfd25e0f8c3454d83",
        false,
    ),
    terminal(
        "slides-layout",
        76,
        "bc49c3c84f89c09c754dd8e39a2d0f7de7002c37761a56c0f7d88963ca5b83dd",
        false,
    ),
    terminal(
        "slides-multiselect",
        22,
        "edb62fdb0621d58b400c9030eda7ae310639226ff760d49bfb16a624e3fdc427",
        false,
    ),
    terminal(
        "slides-paint",
        11,
        "8b69a6c8c47382df9b6b0e06a207cd34b7111a464b67a583a735b9e10373b750",
        false,
    ),
    terminal(
        "slides-presence-toasts",
        12,
        "696bc0df714b629add5f6d2d148b2880f23ff8d917a33afa37e8b138446b1dc6",
        false,
    ),
    terminal(
        "slides-stacks",
        28,
        "d279a561cf2f4e51af428428f224b3d5f654071e893c32f6d7bc320abc4ba48f",
        false,
    ),
    terminal(
        "slides-tokens",
        57,
        "ebc137efea86c851fcb994cbc6369e67ac7c52ebf40a7e57eb0b9db8497dd46a",
        false,
    ),
    terminal(
        "slides-vector-bool",
        78,
        "c4cea606ae938a830889aff15eaae515d97dc11ecd6f2cd98a89e4f7a17de0c7",
        false,
    ),
    terminal(
        "slides-math-delims",
        62,
        "3faf4f3eac9a73f4991ec175cff2cf1d75b497a3d1037c09ca05c80e58032caf",
        false,
    ),
    terminal(
        "sync-allowlist",
        28,
        "b9de82ca8fedebabf679ac518e46abb67ea06314d475790ea73a65fe5d2d435b",
        false,
    ),
    terminal(
        "sync-history-override",
        20,
        "8f36b40cfd60883c9406c8c4b745a7aad6578ab5b542c95acd30a201d85c9766",
        false,
    ),
    terminal(
        "dash-colours",
        241,
        "55d494dc920f15fc08c64888c13600f8ea2f4857934782e831e96a7575f0bd45",
        false,
    ),
    terminal(
        "dash-promote",
        67,
        "7cb7191e60e700d9b08019e5a7a06acd48daab4671b503f04629287eb77324f3",
        false,
    ),
    terminal(
        "dash-structured",
        33,
        "6e5a82820655fbe7c8b18e06e1f4951b37f62cf49ee56a022c44b9af759cb361",
        false,
    ),
    terminal(
        "dash-sync",
        23107,
        "de5a39fcfe7209237baa7f7cfb30f29724a106f0a3bd6359f12376a819a207bd",
        false,
    ),
    terminal(
        "sync",
        45370,
        "78372a377fcb7747a567a1732733763aebca44ddd5d8d61d0ec46696ea32b7c2",
        false,
    ),
    SourceRig {
        buffer: true,
        ..terminal(
            "form-seal",
            132,
            "60f3a8800aabb90aa879fb4c87f9f5a41746d8ecb4850bf2187d30a833f54b41",
            false,
        )
    },
    // Additional original rig reviewed in migration 20: its serialized writes
    // are ordered by real timers, so it needs the Node event-loop profile.
    SourceRig {
        event_loop: Some(15_000),
        ..terminal(
            "savequeue",
            18,
            "74eb4fa96372d89d5f1c8824a0bb7110fda741425bbe8beda4eabc0e56d7a472",
            false,
        )
    },
    // Original live-cell rig: its counters are `checks`/`bad`, pinned in full
    // by the named-counter profile. The reviewed esbuild warning is a no-op.
    rig_named("type-live", 30, NamedSourceCounters::TypeLive),
    // The store's typing-run timer is always cleared by endRun(); the rig
    // still gets the reviewed Node event-loop profile for that original call.
    SourceRig {
        event_loop: Some(15_000),
        ..rig("spaces-undo", 49)
    },
];
const TIMEZONES: &[&str] = &[
    "UTC",
    "Europe/Berlin",
    "America/Los_Angeles",
    "Pacific/Kiritimati",
    "Australia/Lord_Howe",
    "Pacific/Niue",
];
pub(crate) fn supported_timezone(zone: &str) -> bool {
    TIMEZONES.contains(&zone)
}
pub(crate) fn native_invocation(args: &[&str]) -> bool {
    if args == ["test-scripts", "--all"] {
        return true;
    }
    if args.len() < 3 || args[..2] != ["test-scripts", "--test"] {
        return false;
    }
    environment::Arguments::parse(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())
        .is_ok_and(|parsed| {
            !parsed.list && !parsed.all && parsed.root.is_none() && parsed.selected.is_some()
        })
}
pub fn available_sources() -> Vec<String> {
    TESTS
        .iter()
        .map(|test| format!("scripts/test-{}.ts", test.name))
        .collect()
}
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

pub fn run(args: &[String]) -> io::Result<()> {
    let environment::Arguments {
        root,
        selected,
        list,
        timezones,
        variant,
        ..
    } = environment::Arguments::parse(args)?;
    let root = root.unwrap_or(crate::default_root()?);
    if list {
        for test in TESTS {
            println!("{}", test.name);
        }
        return Ok(());
    }
    let tests: Vec<_> = TESTS
        .iter()
        .copied()
        .filter(|test| selected.as_deref().is_none_or(|id| id == test.name))
        .collect();
    if tests.is_empty() {
        return Err(invalid(
            "unsupported source rig; use --list (unported rigs are never skipped or marked passed)",
        ));
    }
    environment::check(tests.iter().map(|test| test.name))?;
    let root = crate::canonical_root(root)?;
    let tools = deps::prepare(&root)?;
    let stage = frontend::Stage::new()?;
    let mut copied = BTreeMap::new();
    for app in [
        "spaces", "dash", "type", "kernel", "mail", "form", "draw", "talk", "slides",
    ] {
        frontend::copy_tree(
            &root.join(app).join("src"),
            &stage.path.join(app).join("src"),
            &mut copied,
        )?;
    }
    fs::create_dir(stage.path.join("scripts"))?;
    fixtures::stage(&root, &stage.path, &tests, &mut copied)?;
    let module = stage.path.join("module.ts");
    fs::write(&module, include_str!("script_tests/module.ts"))?;
    let assertion = stage.path.join("assert.ts");
    let strict_assertion = stage.path.join("assert-strict.ts");
    fs::write(&assertion, include_str!("script_tests/assert.ts"))?;
    fs::write(
        &strict_assertion,
        include_str!("script_tests/assert-strict.ts"),
    )?;
    let mut allowed = BTreeMap::new();
    for (source, hash) in &copied {
        allowed.insert(
            stage
                .path
                .join(source.strip_prefix(&root).map_err(invalid)?)
                .canonicalize()?,
            hash.clone(),
        );
    }
    allowed.insert(
        module.canonicalize()?,
        format!(
            "{:x}",
            Sha256::digest(include_bytes!("script_tests/module.ts"))
        ),
    );
    for file in [&assertion, &strict_assertion] {
        allowed.insert(
            file.canonicalize()?,
            format!("{:x}", Sha256::digest(fs::read(file)?)),
        );
    }
    let browser = Browser::launch()?;
    let mut report = vec![];
    let mut failed = false;
    for test in tests {
        let SourceRig {
            name,
            minimum,
            assertions,
            failure_counter,
            buffer,
            terminal,
            event_loop,
            counter_profile,
        } = test;
        let source_path = root.join(format!("scripts/test-{name}.ts"));
        let source = fs::read_to_string(&source_path)?;
        let source_hash = format!("{:x}", Sha256::digest(source.as_bytes()));
        let normalized_sha256 = terminal
            .map(|approval| validate_terminal_source(&source, approval))
            .transpose()?;
        let registration_token = terminal
            .map(|_| terminal_registration_token())
            .transpose()?;
        let variant_runtime = variant.map(environment::Variant::runtime).transpose()?;
        let instrumented = variant_runtime
            .as_ref()
            .map(|runtime| runtime.source(&source))
            .transpose()?;
        copied.insert(source_path, source_hash.clone());
        let entry = stage.path.join(format!("scripts/test-{name}.ts"));
        fs::write(
            &entry,
            if let Some(profile) = counter_profile {
                source_entry_with_named_counters(
                    instrumented.as_deref().unwrap_or(&source),
                    profile,
                    registration_token.as_deref(),
                )?
            } else {
                source_entry(
                    instrumented.as_deref().unwrap_or(&source),
                    failure_counter,
                    registration_token.as_deref(),
                )?
            },
        )?;
        allowed.insert(
            entry.canonicalize()?,
            format!("{:x}", Sha256::digest(fs::read(&entry)?)),
        );
        let bundle_entry =
            fixtures::entry_facade(name, &source, &stage.path, &mut allowed)?.unwrap_or(entry);
        let output = stage.path.join("bundle.js");
        let meta = stage.path.join("meta.json");
        let mut bundler = Command::new(&tools.esbuild);
        bundler
            .current_dir(&stage.path)
            .arg(&bundle_entry)
            .args([
                "--bundle",
                "--format=esm",
                "--platform=browser",
                "--target=chrome120",
                "--loader:.css=empty",
                "--log-level=warning",
            ])
            .arg(format!("--alias:node:module={}", module.display()))
            .arg(format!("--outfile={}", output.display()))
            .arg(format!("--metafile={}", meta.display()))
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH");
        match assertions {
            Some("legacy") => {
                bundler.arg(format!("--alias:node:assert={}", assertion.display()));
            }
            Some("strict") => {
                bundler.arg(format!(
                    "--alias:node:assert/strict={}",
                    strict_assertion.display()
                ));
            }
            None => {}
            _ => {
                return Err(invalid(
                    "unknown assertion capability in native source registry",
                ));
            }
        }
        let result = bundler.output()?;
        if !result.status.success() {
            return Err(invalid(format!(
                "native bundling of {name}: {}",
                String::from_utf8_lossy(&result.stderr)
            )));
        }
        let metadata: Value = serde_json::from_slice(&fs::read(&meta)?).map_err(invalid)?;
        validate_metadata(&metadata)?;
        validate_inputs(&metadata, &stage.path, &allowed)?;
        let bundle = fs::read_to_string(output)?;
        for timezone in &timezones {
            let minimum = variant.map_or(minimum, |variant| variant.minimum);
            let (result, mut verdict) = execute_worker_configured(
                &browser,
                &stage.path,
                &bundle,
                minimum,
                buffer,
                timezone,
                WorkerExecution {
                    audit: WorkerAudit {
                        terminal_token: registration_token.as_deref(),
                        trusted_bootstrap: "",
                        audit_token: None,
                        reviewed_skip_note: None,
                    },
                    variant: variant_runtime.as_ref(),
                    event_loop,
                    browser: None,
                },
            )?;
            if let Some(runtime) = &variant_runtime {
                verdict = verdict.and_then(|_| runtime.validate(&result));
            }
            if verdict.is_ok()
                && assertions.is_some()
                && result["results"][0]["nodeAssertions"]
                    .as_u64()
                    .is_none_or(|n| n == 0)
            {
                verdict = Err(invalid("admitted assertion bridge was never exercised"));
            }
            let error = verdict.as_ref().err().map(ToString::to_string);
            let checks = result["results"][0]["checks"].as_u64().unwrap_or(0);
            println!(
                "{name} [{timezone}]: {} ({checks} original assertions)",
                if error.is_some() { "FAILED" } else { "passed" }
            );
            if let Some(error) = &error {
                eprintln!("{name}: {error}\n{}", result["results"][0]["logs"]);
                failed = true;
            }
            report.push(json!({"test":name,"timezone":timezone,"source":format!("scripts/test-{name}.ts"),"sha256":source_hash,"normalized_sha256":normalized_sha256,"minimum":minimum,"variant":variant_runtime.as_ref().map(environment::Runtime::evidence),"fixtures":fixtures::evidence(name),"facade":fixtures::facade_evidence(name),"capabilities":{"assertion_mode":assertions,"utf8_buffer":buffer,"manual_failure_counter":failure_counter,"terminal_success_exit":terminal.is_some()},"checks":checks,"result":result,"error":error}));
        }
    }
    // Tests execute the copied bytes; a different final source tree invalidates the evidence.
    for (path, hash) in &copied {
        if format!("{:x}", Sha256::digest(fs::read(path)?)) != *hash {
            return Err(invalid(format!(
                "source changed during regression run: {}",
                path.display()
            )));
        }
    }
    let path = root.join("tools/bentoo-cli/.cache/source-test-report.json");
    fs::write(
        &path,
        serde_json::to_vec_pretty(
            &json!({"driver":"rust-cdp-chrome-worker","tests":report,"passed":!failed}),
        )
        .map_err(invalid)?,
    )?;
    if failed {
        return Err(invalid(format!(
            "original source regression failed; evidence: {}",
            path.display()
        )));
    }
    Ok(())
}
fn validate_inputs(
    metadata: &Value,
    stage: &Path,
    allowed: &BTreeMap<std::path::PathBuf, String>,
) -> io::Result<()> {
    let inputs = metadata["inputs"]
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or_else(|| invalid("missing source bundle inputs"))?;
    let stage = stage.canonicalize()?;
    for input in inputs.keys() {
        let path = stage.join(input).canonicalize().map_err(invalid)?;
        if !path.starts_with(&stage) {
            return Err(invalid(format!(
                "source test import escaped isolated inputs: {input}"
            )));
        }
        let expected = allowed.get(&path).ok_or_else(|| {
            invalid(format!(
                "source test import was not copied or authored by the native driver: {input}"
            ))
        })?;
        if format!("{:x}", Sha256::digest(fs::read(path)?)) != *expected {
            return Err(invalid(format!(
                "source test staged bytes changed: {input}"
            )));
        }
    }
    Ok(())
}
#[cfg(test)]
fn execute_worker(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    minimum: usize,
    utf8_buffer: bool,
) -> io::Result<(Value, io::Result<()>)> {
    execute_worker_in_timezone(browser, stage, bundle, minimum, utf8_buffer, "UTC")
}
#[cfg(test)]
fn execute_worker_in_timezone(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    minimum: usize,
    utf8_buffer: bool,
    timezone: &str,
) -> io::Result<(Value, io::Result<()>)> {
    execute_worker_with_terminal(browser, stage, bundle, minimum, utf8_buffer, timezone, None)
}
#[cfg(test)]
pub(crate) fn execute_worker_with_terminal(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    minimum: usize,
    utf8_buffer: bool,
    timezone: &str,
    terminal_token: Option<&str>,
) -> io::Result<(Value, io::Result<()>)> {
    execute_worker_with_terminal_audit(
        browser,
        stage,
        bundle,
        minimum,
        utf8_buffer,
        timezone,
        WorkerAudit {
            terminal_token,
            trusted_bootstrap: "",
            audit_token: None,
            reviewed_skip_note: None,
        },
    )
}

pub(crate) struct WorkerAudit<'a> {
    pub terminal_token: Option<&'a str>,
    pub trusted_bootstrap: &'a str,
    pub audit_token: Option<&'a str>,
    /// A registry-declared, byte-pinned informational note a rig prints for an
    /// optional section its own design marks as skippable. It must appear
    /// exactly once, unaltered; any other skip-like line still fails.
    pub reviewed_skip_note: Option<&'a str>,
}

struct WorkerExecution<'a> {
    audit: WorkerAudit<'a>,
    variant: Option<&'a environment::Runtime>,
    event_loop: Option<u64>,
    /// A rig admitted to the Playwright stand-in: its pages, its budget and
    /// the browser the driver executes its calls in.
    browser: Option<&'a crate::browser_rig::Session<'a>>,
}

/// A compiled source-file driver can install one authenticated evidence sink.
/// The original bundled module never sees bootstrap lexical state or emit.
pub(crate) fn execute_worker_with_terminal_audit(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    minimum: usize,
    utf8_buffer: bool,
    timezone: &str,
    audit: WorkerAudit<'_>,
) -> io::Result<(Value, io::Result<()>)> {
    execute_worker_configured(
        browser,
        stage,
        bundle,
        minimum,
        utf8_buffer,
        timezone,
        WorkerExecution {
            audit,
            variant: None,
            event_loop: None,
            browser: None,
        },
    )
}

/// The Node event-loop profile of one reviewed rig: its authenticated audit
/// channel and the idle deadline of its manual completion.
pub(crate) struct EventLoopProfile<'a> {
    pub(crate) audit: WorkerAudit<'a>,
    pub(crate) idle_ms: u64,
}
/// One reviewed rig may run with the original Node event loop: real timers,
/// the Node global shape, and a manual completion that waits for the timer
/// queue to become idle. Network and workers stay refused.
pub(crate) fn execute_worker_with_event_loop(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    minimum: usize,
    utf8_buffer: bool,
    timezone: &str,
    profile: EventLoopProfile<'_>,
) -> io::Result<(Value, io::Result<()>)> {
    execute_worker_configured(
        browser,
        stage,
        bundle,
        minimum,
        utf8_buffer,
        timezone,
        WorkerExecution {
            audit: profile.audit,
            variant: None,
            event_loop: Some(profile.idle_ms),
            browser: None,
        },
    )
}

/// One reviewed rig drives the app through the Playwright stand-in. The
/// worker runs as any audited rig's does; while the driver waits for its
/// report it executes the rig's browser calls through the channel.
pub(crate) fn execute_worker_with_browser<'a>(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    minimum: usize,
    audit: WorkerAudit<'_>,
    session: &'a crate::browser_rig::Session<'a>,
) -> io::Result<(Value, io::Result<()>)> {
    execute_worker_configured(
        browser,
        stage,
        bundle,
        minimum,
        false,
        "UTC",
        WorkerExecution {
            audit,
            variant: None,
            event_loop: None,
            browser: Some(session),
        },
    )
}

fn execute_worker_configured(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    minimum: usize,
    utf8_buffer: bool,
    timezone: &str,
    execution: WorkerExecution<'_>,
) -> io::Result<(Value, io::Result<()>)> {
    let WorkerExecution {
        audit,
        variant,
        event_loop,
        browser: channel,
    } = execution;
    if let Some(session) = &channel {
        if variant.is_some() || event_loop.is_some() || audit.audit_token.is_none() {
            return Err(invalid(
                "the browser channel requires an audited worker and no combined capability",
            ));
        }
        if session.deadline.is_zero() || session.deadline > std::time::Duration::from_secs(600) {
            return Err(invalid("browser channel deadline outside 1 ms..=600 s"));
        }
    }
    if event_loop.is_some() && variant.is_some() {
        return Err(invalid(
            "reviewed seed variant has no combined event-loop profile",
        ));
    }
    if event_loop.is_some_and(|ms| ms == 0 || ms > 60_000) {
        return Err(invalid("event-loop idle deadline outside 1..=60000 ms"));
    }
    let WorkerAudit {
        terminal_token,
        trusted_bootstrap,
        audit_token,
        reviewed_skip_note,
    } = audit;
    // The channel's worker side is trusted prelude: a rig on the channel is
    // always an audited rig, with or without another trusted bootstrap.
    let trusted_bootstrap = match channel {
        Some(_) => format!("{trusted_bootstrap}\n{}", crate::browser_rig::channel()),
        None => trusted_bootstrap.to_string(),
    };
    if trusted_bootstrap.len() > 64 * 1024 {
        return Err(invalid("trusted source-file bootstrap exceeds 64 KiB"));
    }
    let audit_enabled = !trusted_bootstrap.is_empty();
    if audit_enabled && variant.is_some() {
        return Err(invalid(
            "source-file and seed variant capabilities cannot be combined",
        ));
    }
    if audit_enabled != audit_token.is_some()
        || audit_token.is_some_and(|token| {
            token.len() != 64
                || !token
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        })
    {
        return Err(invalid(
            "source-file auditing requires an independent private registration token",
        ));
    }
    let audit_registration = serde_json::to_string(&audit_token).map_err(invalid)?;
    if !supported_timezone(timezone) {
        return Err(invalid("unsupported source-test timezone"));
    }
    let zone = serde_json::to_string(timezone).map_err(invalid)?;
    if terminal_token.is_some_and(|token| {
        token.len() != 64
            || !token
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    }) {
        return Err(invalid("invalid private terminal entry registration token"));
    }
    let terminal_success_exit = terminal_token.is_some();
    let registration = serde_json::to_string(&terminal_token).map_err(invalid)?;
    let variant_enabled = variant.is_some();
    let variant_environment =
        serde_json::to_string(&variant.map_or_else(|| json!({}), environment::Runtime::values))
            .map_err(invalid)?;
    let variant_registration = variant
        .map(environment::Runtime::registration)
        .transpose()?
        .unwrap_or_else(|| "null".into());
    let variant_bootstrap = variant
        .map(environment::Runtime::bootstrap)
        .transpose()?
        .unwrap_or_default();
    // The original module cannot name the bootstrap's private token/state or
    // invoke its unwind handler. Only the three read-only entry APIs cross it.
    let bundle_literal = serde_json::to_string(bundle).map_err(invalid)?;
    let event_loop_enabled = event_loop.is_some();
    let event_loop_idle_ms = event_loop.unwrap_or(0);
    // A rig on the browser channel reads the stand-in through the seam every
    // browser rig already has, and the trusted prelude gains the channel's
    // worker side. Neither is installed for any other rig.
    let browser_enabled = channel.is_some();
    let environment = match channel {
        Some(_) => crate::browser_rig::seam_environment(&crate::browser_rig::stand_in(
            audit_token.unwrap_or_default(),
        )),
        None => variant_environment,
    };
    let worker = format!(
        "const __bentooTimezone={zone};const __bentooSourceEnvironment={environment};const __bentooTerminalEnabled={terminal_success_exit};const __bentooEntryRegistrationToken={registration};const __bentooEventLoopEnabled={event_loop_enabled};const __bentooEventLoopIdleMs={event_loop_idle_ms};\n{}\n{}\n{trusted_bootstrap}\n{variant_bootstrap}\n{}\nconst __bentooBundleURL=URL.createObjectURL(new Blob([{bundle_literal}],{{type:'text/javascript'}}));try {{ await import(__bentooBundleURL); }} catch(error) {{ if(!__bentooTerminalProtocol.unwind(error)) __bentooEmit({{kind:'failure', error:String(error?.stack || error),logs:__bentooLogs}}); }} finally {{ URL.revokeObjectURL(__bentooBundleURL); }}",
        include_str!("script_tests/worker.js"),
        if utf8_buffer {
            include_str!("script_tests/buffer.js")
        } else {
            ""
        },
        include_str!("script_tests/node_globals.js")
    );
    let mut page = browser.page()?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    // Pure rigs cannot create timers or networking. This delay drains error events, not outstanding work.
    let html = stage.join("test.html");
    fs::write(
        &html,
        "<!doctype html><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval' blob:; worker-src blob:; connect-src 'none'\"><title>bentoo native regression rig</title>",
    )?;
    let url = reqwest::Url::from_file_path(&html).map_err(|_| invalid("test file URL"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("document.readyState === 'complete'")?;
    page.command(
        "Emulation.setTimezoneOverride",
        json!({"timezoneId":timezone}),
    )?;
    let browser_max_calls = crate::browser_rig::MAX_CALLS;
    let browser_max_bytes = crate::browser_rig::MAX_BYTES;
    let js = serde_json::to_string(&worker).map_err(invalid)?;
    page.evaluate(&format!("window.__rigResults=[];window.__rigErrors=[];window.__rigTerminalExits=[];window.__rigFileAudits=[];window.__rigAuditBytes=0;window.__rigAuditOverflow=false;window.__rigAuditAuthFailure=false;window.__rigSeedAudits=[];window.__rigSeedAuditFailure=false;window.__rigBrowserRequests=[];window.__rigBrowserCalls=0;window.__rigBrowserBytes=0;window.__rigBrowserAuthFailure=false;window.__rigBrowserOverflow=false;window.__rigWorker=new Worker(URL.createObjectURL(new Blob([{js}],{{type:'text/javascript'}})),{{type:'module'}});__rigWorker.onmessage=e=>{{if(e.data?.kind==='terminal-exit-observed')__rigTerminalExits.push(e.data);else if({variant_enabled}&&e.data?.kind==='source-seed-audit'){{if(typeof e.data.capability!=='string'||e.data.capability!=={variant_registration}||__rigSeedAudits.length>=1000){{if(!__rigSeedAuditFailure)__rigErrors.push('source seed audit authentication or budget failed');__rigSeedAuditFailure=true;return}}const frame={{...e.data}};delete frame.capability;__rigSeedAudits.push(frame)}}else if({audit_enabled}&&e.data?.kind==='source-file-audit'){{if(typeof e.data.capability!=='string'||e.data.capability!=={audit_registration}){{if(!__rigAuditAuthFailure)__rigErrors.push('source-file audit authentication failed');__rigAuditAuthFailure=true;return}}const frame={{...e.data}};delete frame.capability;__rigAuditBytes+=JSON.stringify(frame).length;if(__rigFileAudits.length>=10000||__rigAuditBytes>1024*1024){{if(!__rigAuditOverflow)__rigErrors.push('source-file audit budget exceeded');__rigAuditOverflow=true}}else __rigFileAudits.push(frame)}}else if ({browser_enabled}&&e.data?.kind==='browser-request'){{if(typeof e.data.capability!=='string'||e.data.capability!=={audit_registration}){{if(!__rigBrowserAuthFailure)__rigErrors.push('browser call authentication failed');__rigBrowserAuthFailure=true;return}}__rigBrowserBytes+=JSON.stringify(e.data).length;__rigBrowserCalls++;if(__rigBrowserCalls>{browser_max_calls}||__rigBrowserBytes>{browser_max_bytes}){{if(!__rigBrowserOverflow)__rigErrors.push('browser call budget exceeded');__rigBrowserOverflow=true;return}}__rigBrowserRequests.push(e.data)}}else __rigResults.push(e.data)}};__rigWorker.onerror=e=>__rigErrors.push(String(e.message));true"))?;
    let condition = "__rigResults.length>0 || __rigErrors.length>0";
    let mut evidence = None;
    let waited = if variant_enabled {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            match page.evaluate(condition) {
                Ok(value) if value == true => break Ok(()),
                Err(error) => break Err(error),
                _ if std::time::Instant::now() >= until => {
                    break Err(invalid(
                        "reviewed source variant exceeded its 120-second worker deadline",
                    ))
                }
                _ => std::thread::sleep(std::time::Duration::from_millis(50)),
            }
        }
    } else if let Some(idle_ms) = event_loop {
        // The reviewed idle watchdog reports first; the driver only outlives it.
        let until = std::time::Instant::now()
            + std::time::Duration::from_millis(idle_ms)
            + std::time::Duration::from_secs(5);
        loop {
            match page.evaluate(condition) {
                Ok(value) if value == true => break Ok(()),
                Err(error) => break Err(error),
                _ if std::time::Instant::now() >= until => {
                    break Err(invalid(
                        "reviewed event-loop rig exceeded its idle deadline without a report",
                    ))
                }
                _ => std::thread::sleep(std::time::Duration::from_millis(50)),
            }
        }
    } else if let Some(session) = channel {
        // The channel serves the rig's pages until the worker reports.
        let world = crate::browser_rig::serve(&mut page, session, condition)?;
        evidence = Some(world.evidence());
        Ok(())
    } else {
        page.wait(condition)
    };
    page.evaluate("new Promise(resolve=>setTimeout(()=>resolve(true),100))")?;
    let mut result = page.evaluate(if variant_enabled {
        "({results:__rigResults, errors:__rigErrors, terminalExits:__rigTerminalExits,seedAudits:__rigSeedAudits})"
    } else if audit_enabled {
        "({results:__rigResults, errors:__rigErrors, terminalExits:__rigTerminalExits,fileAudits:__rigFileAudits})"
    } else {
        "({results:__rigResults, errors:__rigErrors, terminalExits:__rigTerminalExits})"
    })?;
    if let Some(evidence) = evidence {
        result["browser"] = evidence;
    }
    page.evaluate("__rigWorker.terminate();true")?;
    let events = page.take_events();
    let verdict = waited.and_then(|_| {
        validate_result_with_terminal(
            &result,
            minimum,
            &events,
            terminal_success_exit,
            reviewed_skip_note,
        )
    });
    page.command("Page.close", json!({}))?;
    Ok((result, verdict))
}
fn validate_metadata(metadata: &Value) -> io::Result<()> {
    if metadata["outputs"].as_object().is_none_or(|m| m.len() != 1) {
        return Err(invalid("expected exactly one native test bundle"));
    }
    for (_, entry) in metadata["outputs"]
        .as_object()
        .ok_or_else(|| invalid("missing bundle metadata outputs"))?
    {
        if entry["imports"]
            .as_array()
            .is_none_or(|imports| !imports.is_empty())
        {
            return Err(invalid("pure source test bundle has an unresolved import"));
        }
        if entry["exports"]
            .as_array()
            .is_none_or(|exports| !exports.is_empty())
        {
            return Err(invalid(
                "pure source test entry unexpectedly exports a module",
            ));
        }
    }
    Ok(())
}
#[cfg(test)]
fn validate_result(result: &Value, minimum: usize, events: &[Value]) -> io::Result<()> {
    validate_result_with_terminal(result, minimum, events, false, None)
}
fn validate_result_with_terminal(
    result: &Value,
    minimum: usize,
    events: &[Value],
    terminal: bool,
    reviewed_skip_note: Option<&str>,
) -> io::Result<()> {
    if result["errors"].as_array().is_none_or(|e| !e.is_empty())
        || result["results"].as_array().is_none_or(|r| r.len() != 1)
    {
        return Err(invalid(format!(
            "missing, repeated, or exceptional worker completion: {result}"
        )));
    }
    let r = &result["results"][0];
    if terminal {
        let ack = result["terminalExits"]
            .as_array()
            .filter(|a| a.len() == 1)
            .and_then(|a| a.first());
        if r["terminalSuccessExit"] != true
            || ack.is_none_or(|a| {
                a["kind"] != "terminal-exit-observed"
                    || a["code"] != 0
                    || a["checks"] != r["checks"]
            })
        {
            return Err(invalid(
                "approved terminal completion did not unwind through its private termination token",
            ));
        }
    } else if r["terminalSuccessExit"] == true
        || result
            .get("terminalExits")
            .is_some_and(|a| a.as_array().is_none_or(|a| !a.is_empty()))
    {
        return Err(invalid(
            "terminal completion was not approved for this source rig",
        ));
    }
    if r["kind"] != "result"
        || r["failures"] != 0
        || r["checks"]
            .as_u64()
            .is_none_or(|n| n < minimum.max(1) as u64)
    {
        return Err(invalid(format!(
            "original assertions failed or completion was vacuous: {r}"
        )));
    }
    let logs = r["logs"]
        .as_array()
        .ok_or_else(|| invalid("missing original regression log evidence"))?;
    let joined = logs
        .iter()
        .map(Value::as_str)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| invalid("invalid original regression log evidence"))?
        .join("\n");
    // A registry-declared optional-section note is exempted only when it
    // appears exactly once and byte-exact; it is then removed from the log the
    // skip policy scans, and any other skip-like line still fails. The
    // measured minimum binds the note branch's own assertion count.
    let captured = match reviewed_skip_note {
        Some(note) => {
            let mut without = Vec::new();
            let mut seen = 0usize;
            for line in joined.lines() {
                if line.trim() == note {
                    seen += 1;
                    continue;
                }
                without.push(line);
            }
            if seen != 1 || without.len() == joined.lines().count() {
                return Err(invalid(
                    "reviewed optional-section note is missing, repeated, or altered",
                ));
            }
            without.join("\n")
        }
        None => joined,
    };
    if crate::check_runner::reports_skipped_checks(&captured) {
        return Err(invalid(
            "original regression reported an unexecuted/skip result",
        ));
    }
    if events.iter().any(|e| {
        e["method"] == "Runtime.exceptionThrown"
            || e["method"] == "Page.javascriptDialogOpening"
            || (e["method"] == "Network.requestWillBeSent"
                && e["params"]["request"]["url"]
                    .as_str()
                    .is_some_and(|url| url.starts_with("http:") || url.starts_with("https:")))
    }) {
        return Err(invalid(
            "pure regression attempted a network, raised an uncaught exception, or opened a dialog",
        ));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_source_arguments_preserve_explicit_rig_and_zone_selection() {
        assert!(native_invocation(&["test-scripts", "--all"]));
        assert!(native_invocation(&[
            "test-scripts",
            "--test",
            "spaces-calc",
            "--timezone",
            "UTC",
            "--timezone",
            "Pacific/Kiritimati"
        ]));
        for args in [
            vec!["test-scripts", "--all", "--test", "spaces-calc"],
            vec!["test-scripts", "--test", "unknown"],
            vec![
                "test-scripts",
                "--test",
                "spaces-calc",
                "--root",
                "/elsewhere",
            ],
            vec!["test-scripts", "--test", "spaces-calc", "--timezone"],
            vec![
                "test-scripts",
                "--test",
                "spaces-calc",
                "--timezone",
                "Unknown/Place",
            ],
            vec![
                "test-scripts",
                "--test",
                "spaces-calc",
                "--timezone",
                "UTC",
                "--timezone",
                "UTC",
            ],
        ] {
            assert!(!native_invocation(&args), "{args:?}");
        }
        for args in [
            vec!["test-scripts", "--timezone", "Unknown/Place"],
            vec!["test-scripts", "--timezone", "UTC", "--timezone", "UTC"],
            vec!["test-scripts", "--list", "--timezone", "UTC"],
        ] {
            assert!(run(&args.into_iter().map(String::from).collect::<Vec<_>>()).is_err());
        }
    }
    #[test]
    #[ignore = "requires native Chrome; explicitly run real timezone and DST controls"]
    fn chrome_worker_timezone_and_dst_controls() {
        let stage = frontend::Stage::new().unwrap();
        let browser = Browser::launch().unwrap();
        for (zone, winter, summer) in [
            ("UTC", 0, 0),
            ("Europe/Berlin", -60, -120),
            ("America/Los_Angeles", 480, 420),
            ("Pacific/Kiritimati", -840, -840),
            ("Australia/Lord_Howe", -660, -630),
            ("Pacific/Niue", 660, 660),
        ] {
            let literal = serde_json::to_string(zone).unwrap();
            let code = format!(
                "const expected={literal};if(process.env.TZ!==expected || Intl.DateTimeFormat().resolvedOptions().timeZone!==expected || new Date(2026,0,15,12).getTimezoneOffset()!=={winter} || new Date(2026,6,15,12).getTimezoneOffset()!=={summer})throw Error('actual timezone or DST mismatch');__bentooDone({{checks:4,failures:0}})"
            );
            let (result, verdict) =
                execute_worker_in_timezone(&browser, &stage.path, &code, 4, false, zone).unwrap();
            assert!(verdict.is_ok(), "{zone}: {result}");
        }
        let wrong = "if(new Date(2026,0,15,12).getTimezoneOffset()!==0)throw Error('UTC falsely substituted');__bentooDone({checks:1,failures:0})";
        let (result, verdict) = execute_worker_in_timezone(
            &browser,
            &stage.path,
            wrong,
            1,
            false,
            "Pacific/Kiritimati",
        )
        .unwrap();
        assert!(verdict.is_err(), "{result}");
        let code = "if(process.env.TZ!=='UTC'||new Date(2026,0,15,12).getTimezoneOffset()!==0)throw Error('previous zone leaked');__bentooDone({checks:1,failures:0})";
        let (result, verdict) = execute_worker(&browser, &stage.path, code, 1, false).unwrap();
        assert!(verdict.is_ok(), "{result}");
    }
    #[test]
    fn source_rigs_require_nonvacuous_single_success() {
        let good =
            json!({"errors":[],"results":[{"kind":"result","checks":90,"failures":0,"logs":[]}]});
        assert!(validate_result(&good, 90, &[]).is_ok());
        for bad in [
            json!({"errors":[],"results":[]}),
            json!({"errors":[],"results":[{"kind":"result","checks":0,"failures":0}]}),
            json!({"errors":[],"results":[{"kind":"result","checks":89,"failures":0}]}),
            json!({"errors":[],"results":[{"kind":"result","checks":90,"failures":1}]}),
            json!({"errors":[],"results":[{"kind":"failure","error":"exit(1)"}]}),
        ] {
            assert!(validate_result(&bad, 90, &[]).is_err());
        }
        assert!(
            validate_result(&good, 90, &[json!({"method":"Runtime.exceptionThrown"})]).is_err()
        );
        assert!(validate_result(&good,90,&[json!({"method":"Network.requestWillBeSent","params":{"request":{"url":"https://example.org/"}}})]).is_err());
    }
    #[test]
    fn captured_logs_cannot_hide_skips_or_missing_evidence() {
        let good =
            json!({"errors":[],"results":[{"kind":"result","checks":1,"failures":0,"logs":[]}]});
        for logs in [
            json!(["SKIP missing fixture"]),
            json!(["\u{1b}[33m skipped: missing fixture\u{1b}[0m"]),
            json!(["-- skipped optional fixture"]),
            json!([".. skipped optional fixture"]),
            json!(["suite — skipped unavailable browser"]),
            json!(["1/1 checks passed (skipped)"]),
            json!(["ordinary line\nSKIPPED another check"]),
            json!(null),
            json!("ordinary line"),
            json!([1]),
        ] {
            let mut result = good.clone();
            result["results"][0]["logs"] = logs;
            assert!(validate_result(&result, 1, &[]).is_err(), "{result}");
        }
        let mut missing = good.clone();
        missing["results"][0]
            .as_object_mut()
            .unwrap()
            .remove("logs");
        assert!(validate_result(&missing, 1, &[]).is_err());
        let mut subjects = good;
        subjects["results"][0]["logs"] = json!([
            "ok a lapsed folder is skipped",
            "✓ a skipped item remains excluded",
            "PASS SKIP is part of the assertion subject",
            "FAIL skipped appears in the assertion subject",
            "\n=== a SKIPPED level numbers with a zero ==="
        ]);
        assert!(validate_result(&subjects, 1, &[]).is_ok());
    }
    #[test]
    fn no_external_import_or_export_can_escape_bundle() {
        assert!(validate_metadata(&json!({"outputs":{"x":{"imports":[],"exports":[]}}})).is_ok());
        assert!(validate_metadata(
            &json!({"outputs":{"x":{"imports":[{"path":"node:fs"}],"exports":[]}}})
        )
        .is_err());
        assert!(
            validate_metadata(&json!({"outputs":{"x":{"imports":[],"exports":["ok"]}}})).is_err()
        );
    }
    #[test]
    fn source_bundle_inputs_must_be_exact_owned_stage_bytes() {
        let stage = frontend::Stage::new().unwrap();
        let outer = frontend::Stage::new().unwrap();
        let source = stage.path.join("owned.ts");
        let outside = outer.path.join("outside.ts");
        fs::write(&source, "good").unwrap();
        fs::write(&outside, "external").unwrap();
        let allowed = BTreeMap::from([(
            source.canonicalize().unwrap(),
            format!("{:x}", Sha256::digest(b"good")),
        )]);
        let good = json!({"inputs":{"owned.ts":{}}});
        assert!(validate_inputs(&good, &stage.path, &allowed).is_ok());
        let bad = json!({"inputs":{outside.to_str().unwrap():{}}});
        assert!(validate_inputs(&bad, &stage.path, &allowed).is_err());
        fs::write(stage.path.join("unowned.ts"), "unexpected").unwrap();
        assert!(
            validate_inputs(&json!({"inputs":{"unowned.ts":{}}}), &stage.path, &allowed).is_err()
        );
        fs::write(source, "changed").unwrap();
        assert!(validate_inputs(&good, &stage.path, &allowed).is_err());
    }
    #[test]
    #[ignore = "requires native Chrome; explicitly run the worker failure controls"]
    fn chrome_worker_failure_controls() {
        let stage = frontend::Stage::new().unwrap();
        let browser = Browser::launch().unwrap();
        let cases = [
            ("__bentooDone({checks:1,failures:0})", true),
            (
                "console.log('SKIP missing fixture');__bentooDone({checks:1,failures:0})",
                false,
            ),
            (
                "console.warn('\\u001b[33m skipped: missing fixture\\u001b[0m');__bentooDone({checks:1,failures:0})",
                false,
            ),
            (
                "console.log('ok a lapsed folder is skipped');console.log('\\n=== a SKIPPED level ===');__bentooDone({checks:1,failures:0})",
                true,
            ),
            ("__bentooDone({checks:0,failures:0})", false),
            (
                "let checks=0,failures=0;function ok(c){checks++;if(!c)failures++}ok(false);if(failures)process.exit(1);__bentooDone({checks,failures})",
                false,
            ),
            ("throw new Error('intentional regression')", false),
            (
                "try{fetch('https://example.org/')}catch{};__bentooDone({checks:1,failures:0})",
                false,
            ),
            (
                "Promise.reject(new Error('uncaught async regression'));__bentooDone({checks:1,failures:0})",
                false,
            ),
            (
                "try{setTimeout(()=>{throw Error('late')},250)}catch{};__bentooDone({checks:1,failures:0})",
                false,
            ),
            (
                "try{new EventSource('https://example.org/')}catch{};__bentooDone({checks:1,failures:0})",
                false,
            ),
            (
                "__bentooDone({checks:1,failures:0});__bentooDone({checks:1,failures:0})",
                false,
            ),
        ];
        for (code, expected) in cases {
            let (result, verdict) = execute_worker(&browser, &stage.path, code, 1, false).unwrap();
            assert_eq!(verdict.is_ok(), expected, "{code}: {result}");
        }
        for code in [
            "for(let i=0;i<3;i++){try{console.log('x'.repeat(1024*1024+1))}catch{}};__bentooDone({checks:1,failures:0})",
            "for(let i=0;i<10003;i++){try{console.log('x')}catch{}};__bentooDone({checks:1,failures:0})",
        ] {
            let (result, verdict) = execute_worker(&browser, &stage.path, code, 1, false).unwrap();
            assert!(verdict.is_err(), "caught log overflow became a pass");
            let results = result["results"].as_array().unwrap();
            assert_eq!(results.len(), 2, "overflow must emit one sticky failure");
            assert_eq!(results[0]["kind"], "failure");
            assert_eq!(results[0]["error"], "test log budget exceeded");
            let logs = results[1]["logs"].as_array().unwrap();
            assert!(logs.len() <= 10000);
            assert!(
                logs.iter()
                    .map(|line| line.as_str().unwrap().len())
                    .sum::<usize>()
                    <= 1024 * 1024
            );
        }
    }
    pub(super) fn assertion_control_bundle(esbuild: &Path, stage: &Path, body: &str) -> String {
        let files = [
            ("assert.ts", include_str!("script_tests/assert.ts")),
            (
                "assert-strict.ts",
                include_str!("script_tests/assert-strict.ts"),
            ),
        ];
        let mut allowed = BTreeMap::new();
        for (name, source) in files {
            let file = stage.join(name);
            fs::write(&file, source).unwrap();
            allowed.insert(
                file.canonicalize().unwrap(),
                format!("{:x}", Sha256::digest(source.as_bytes())),
            );
        }
        let entry = stage.join("control.ts");
        fs::write(&entry,format!("import assert from 'node:assert';import strict from 'node:assert/strict';import {{deepStrictEqual as namedDeep,strictEqual as namedStrict}} from 'node:assert/strict';\n{body}\n;__bentooDone({{checks:1,failures:0}})")).unwrap();
        allowed.insert(
            entry.canonicalize().unwrap(),
            format!("{:x}", Sha256::digest(fs::read(&entry).unwrap())),
        );
        let output = stage.join("control.js");
        let metadata = stage.join("control-meta.json");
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
            .arg(format!(
                "--alias:node:assert={}",
                stage.join("assert.ts").display()
            ))
            .arg(format!(
                "--alias:node:assert/strict={}",
                stage.join("assert-strict.ts").display()
            ))
            .arg(format!("--outfile={}", output.display()))
            .arg(format!("--metafile={}", metadata.display()))
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let meta: Value = serde_json::from_slice(&fs::read(metadata).unwrap()).unwrap();
        validate_metadata(&meta).unwrap();
        validate_inputs(&meta, stage, &allowed).unwrap();
        fs::read_to_string(output).unwrap()
    }
    #[test]
    #[ignore = "requires native Chrome and native esbuild; explicitly run assertion capability controls"]
    fn chrome_assertion_bridge_controls() {
        let root = crate::default_root().unwrap();
        let tools = deps::prepare(&root).unwrap();
        let stage = frontend::Stage::new().unwrap();
        let browser = Browser::launch().unwrap();
        let positive = r#"
const throwsAssertion=fn=>{let found=false;try{fn()}catch(e){if(e.code!=='ERR_ASSERTION')throw e;found=true}strict.ok(found)};
strict.ok(true);assert(true);namedStrict(NaN,NaN);strict.notStrictEqual(-0,0);
throwsAssertion(()=>strict.equal(1,'1'));assert.equal(1,'1');assert.equal(NaN,NaN);throwsAssertion(()=>assert.notEqual(NaN,NaN));
strict.deepEqual({a:[1,NaN,-0]}, {a:[1,NaN,-0]});namedDeep([undefined],[undefined]);
throwsAssertion(()=>strict.deepEqual({a:undefined},{}));throwsAssertion(()=>strict.deepEqual([,],[undefined]));
throwsAssertion(()=>strict.deepEqual([1,,3],[1,undefined,3]));throwsAssertion(()=>strict.deepEqual([-0],[0]));
throwsAssertion(()=>strict.deepEqual(Object.assign(Object.create(null),{a:1}),{a:1}));
const symbol=Symbol('same');strict.deepEqual({[symbol]:3},{[symbol]:3});throwsAssertion(()=>strict.deepEqual({[symbol]:3},{[Symbol('same')]:3}));
strict.deepEqual({b:2,a:1},{a:1,b:2});strict.deepEqual([1,,3],[1,,3]);
const shared={a:1};strict.deepEqual({a:shared,b:shared},{a:{a:1},b:{a:1}});
const bytes=new Uint8Array([9,1,2,8]);strict.deepEqual(bytes.subarray(1,3),new Uint8Array([1,2]));
throwsAssertion(()=>strict.deepEqual(new Uint8Array([1,2]),new Uint8Array([1,3])));
throwsAssertion(()=>strict.deepEqual(new Int8Array([1]),new Uint8Array([1])));
strict.deepEqual(new DataView(bytes.buffer,1,2),new DataView(new Uint8Array([1,2]).buffer));
strict.deepEqual(new Uint8Array([1,2]).buffer,new Uint8Array([1,2]).buffer);
const nanA=new Uint32Array([1,0x7ff80000]),nanB=new Uint32Array([2,0x7ff80000]);
throwsAssertion(()=>strict.deepEqual(new Float64Array(nanA.buffer),new Float64Array(nanB.buffer)));
strict.deepEqual(new Date(100),new Date(100));throwsAssertion(()=>strict.deepEqual(new Date(NaN),new Date(NaN)));
const re1=/a/gi,re2=/a/gi;re1.lastIndex=2;re2.lastIndex=2;strict.deepEqual(re1,re2);re2.lastIndex=3;throwsAssertion(()=>strict.deepEqual(re1,re2));
strict.deepEqual(new Set([{x:1},2,NaN]),new Set([NaN,2,{x:1}]));
throwsAssertion(()=>strict.deepEqual(new Set([{x:1},{x:1}]),new Set([{x:1},{x:2}])));
strict.deepEqual(new Map([[{x:1},{a:2}],['b',3]]),new Map([['b',3],[{x:1},{a:2}]]));
throwsAssertion(()=>strict.deepEqual(new Map([[{x:1},1]]),new Map([[{x:1},2]])));
const ma=new Map(),mb=new Map();ma.custom=1;mb.custom=2;throwsAssertion(()=>strict.deepEqual(ma,mb));
strict.notDeepStrictEqual(new WeakMap(),new WeakMap());strict.notDeepStrictEqual(new WeakSet(),new WeakSet());
const cycle={};cycle.self=cycle;strict.deepEqual(cycle,cycle);
const error=new Error('identity');let caught;try{strict.ok(false,error)}catch(e){caught=e}strict.equal(caught,error);
let info;try{namedDeep(1,2,'diagnostic')}catch(e){info=e}strict.equal(info.name,'AssertionError');strict.equal(info.code,'ERR_ASSERTION');strict.equal(info.message,'diagnostic');strict.equal(info.actual,1);strict.equal(info.expected,2);strict.equal(info.operator,'deepStrictEqual');
"#;
        let bundled = assertion_control_bundle(&tools.esbuild, &stage.path, positive);
        let (result, verdict) = execute_worker(&browser, &stage.path, &bundled, 1, false).unwrap();
        assert!(verdict.is_ok(), "{result}");
        assert!(result["results"][0]["nodeAssertions"].as_u64().unwrap() > 50);
        let unsupported = [
            "try{assert.deepEqual({a:1},{a:'1'})}catch{}",
            "try{strict.rejects(async()=>{})}catch{}",
            "try{strict.deepEqual(new Number(1),new Number(1))}catch{}",
            "class X{constructor(){this.x=1}};try{strict.deepEqual(new X(),new X())}catch{}",
            "const a={},b={};a.self=a;b.self=b;try{strict.deepEqual(a,b)}catch{}",
            "let reads=0;const a={get x(){reads++;return 1}};try{strict.deepEqual(a,{x:1})}catch{};strict.equal(reads,0)",
            "const a=[1],b=[2];Object.defineProperty(a,'0',{enumerable:false});Object.defineProperty(b,'0',{enumerable:false});try{strict.deepEqual(a,b)}catch{}",
            "const a={},b={};Object.defineProperty(a,'constructor',{value:1});Object.defineProperty(b,'constructor',{value:2});try{strict.deepEqual(a,b)}catch{}",
            "try{strict.deepEqual(Promise.resolve(1),Promise.resolve(1))}catch{}",
            "try{strict.deepEqual({[Symbol.toStringTag]:'Odd'},{[Symbol.toStringTag]:'Odd'})}catch{}",
            "const a=new Proxy({},{getPrototypeOf(){throw Error('unsupported trap')}});try{strict.deepEqual(a,{})}catch{}",
            "const a=new Uint8Array([1]),b=new Uint8Array([1]);Object.defineProperty(a,'buffer',{value:new ArrayBuffer(0)});try{strict.deepEqual(a,b)}catch{}",
            "let a={},b={},x=a,y=b;for(let i=0;i<270;i++){x.next={};y.next={};x=x.next;y=y.next}try{strict.deepEqual(a,b)}catch{}",
            "try{Buffer.from('test','base64')}catch{}",
            "try{Buffer.alloc(10)}catch{}",
            "try{Buffer.from('x').slice(0)}catch{}",
            "try{strict.deepEqual(Buffer.from('x'),Buffer.from('x'))}catch{}",
        ];
        for body in unsupported {
            let bundled = assertion_control_bundle(&tools.esbuild, &stage.path, body);
            let (result, verdict) =
                execute_worker(&browser, &stage.path, &bundled, 1, true).unwrap();
            assert!(
                verdict.is_err(),
                "caught unsupported comparison/API must remain failed: {body}: {result}"
            );
            assert!(
                result["results"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| v["error"]
                        .as_str()
                        .is_some_and(|e| e.starts_with("unsupported assertion capability:"))),
                "{body}: {result}"
            );
        }
        let buffer = r#"
strict.equal(Buffer.byteLength('Aé😀\ud800','utf8'),10);strict.equal(Buffer.byteLength('\ufeff','UTF-8'),3);
strict.equal(Buffer.from('\ufeffhé😀','utf8').toString('utf8'),'\ufeffhé😀');
strict.equal(Buffer.from(new Uint8Array([0xff])).toString('utf8'),'�');
const source=new Uint8Array([1,2]);const copy=Buffer.from(source);source[0]=9;strict.ok(copy.equals(Buffer.from(new Uint8Array([1,2]))));
strict.ok(!copy.equals(new Uint8Array([9,2])));
"#;
        let bundled = assertion_control_bundle(&tools.esbuild, &stage.path, buffer);
        let (result, verdict) = execute_worker(&browser, &stage.path, &bundled, 1, true).unwrap();
        assert!(verdict.is_ok(), "{result}");
    }
}
