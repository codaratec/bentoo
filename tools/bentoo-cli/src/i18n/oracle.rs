// SPDX-License-Identifier: MIT
//! The complete original pack generator executes without a Node runtime. The
//! two directory listings, the package manifest and the catalog modules it
//! reads are supplied as data, and each of its writes is recorded; nothing is
//! written by the original. The native emitter is held to those recorded bytes.
use super::tests::root;
use std::{collections::BTreeMap, fs, path::Path, process::Command};

const GENERATOR: &str = "scripts/build-i18n.mjs";
const PACKAGE: &str = "slides/package.json";
const CATALOGS: &str = "slides/src/i18n";
const VIRTUAL: &str = "/repo";
const OUT: &str = "/w/packs";
const LIMIT: u64 = 4 * 1024 * 1024;

/// What the original generator wrote, by virtual path.
pub(super) struct Original {
    pub writes: BTreeMap<String, String>,
}

fn compile(tool: &Path, stage: &Path, input: &Path, output: &Path, extra: &[String]) {
    let out = Command::new(tool)
        .current_dir(stage)
        .arg(input)
        .args([
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
            "--log-level=error",
        ])
        .args(extra)
        .arg(format!("--outfile={}", output.display()))
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && stderr.is_empty(), "{stderr}");
}

/// The whole generator as one browser module. Its `node:` imports resolve to
/// shims over the oracle's API; the catalogs are imported at run time.
fn generator(stage: &Path, tool: &Path, source: &str) -> String {
    let entry = stage.join("original.mjs");
    fs::write(&entry, source).unwrap();
    let inject = stage.join("inject.mjs");
    fs::write(
        &inject,
        "export const process=globalThis.__i18nOracle.process;",
    )
    .unwrap();
    let mut extra = vec!["--bundle".to_string()];
    for (name, exports) in [
        (
            "fs",
            "existsSync,mkdirSync,readdirSync,readFileSync,writeFileSync",
        ),
        ("path", "dirname,join"),
        ("url", "fileURLToPath,pathToFileURL"),
    ] {
        let shim = stage.join(format!("node-{name}.mjs"));
        fs::write(
            &shim,
            format!("export const {{{exports}}}=globalThis.__i18nOracle;"),
        )
        .unwrap();
        extra.push(format!("--alias:node:{name}={}", shim.display()));
    }
    extra.push(format!("--inject:{}", inject.display()));
    extra.push(format!(
        "--define:import.meta.url={}",
        serde_json::to_string(&format!("file://{VIRTUAL}/{GENERATOR}")).unwrap()
    ));
    let output = stage.join("original-bundle.mjs");
    compile(tool, stage, &entry, &output, &extra);
    let text = fs::read_to_string(output).unwrap();
    text.strip_prefix("#!")
        .and_then(|_| text.split_once('\n').map(|(_, rest)| rest))
        .unwrap_or(&text)
        .to_string()
}

/// One catalog as the module the original imports by file URL.
fn catalog(tool: &Path, stage: &Path, dir: &Path, name: &str, text: &str) -> String {
    let entry = dir.join(name);
    fs::write(&entry, text).unwrap();
    let output = dir.join(format!("{name}.js"));
    // Translations stay as they are written: escaping them triples the bytes
    // the browser is handed.
    compile(tool, stage, &entry, &output, &["--charset=utf8".into()]);
    fs::read_to_string(output).unwrap()
}

fn driver(browser: &crate::browser::Browser, stage: &Path) -> crate::browser::Page {
    let file = stage.join("driver.html");
    fs::write(
        &file,
        "<!doctype html><meta charset=utf-8><title>complete original pack generator oracle</title>",
    )
    .unwrap();
    let mut page = browser.page().unwrap();
    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
        page.command(method, serde_json::json!({})).unwrap();
    }
    page.command(
        "Fetch.enable",
        serde_json::json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )
    .unwrap();
    page.command(
        "Page.navigate",
        serde_json::json!({"url":reqwest::Url::from_file_path(file).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}

/// Runs one program and returns the frame the worker sent. The transport
/// refuses a frame whose program asked for anything outside the API; that
/// frame is still on the page, and it names what was asked for.
fn frame(page: &mut crate::browser::Page, input: &serde_json::Value) -> serde_json::Value {
    let sent = crate::home_web_build::bounded_worker(
        page,
        &format!("const input={input};\n{}", include_str!("oracle_driver.js")),
    );
    let frame = page.evaluate("__homeNative[0]").unwrap_or_default();
    assert!(
        frame.is_object(),
        "the worker sent no frame: {}",
        sent.err()
            .map(|error| error.to_string())
            .unwrap_or_default()
    );
    frame
}

/// What a failure message needs: the frame's writes can be megabytes.
fn brief(frame: &serde_json::Value) -> String {
    format!(
        "ok {}, status {}, denied {}, error {}",
        frame["ok"], frame["status"], frame["denied"], frame["error"]
    )
}

/// Run the original `--packs` program once, then the controls that must refuse.
pub(super) fn packs() -> Original {
    let root = root();
    let native = crate::deps::prepare(&root).unwrap();
    let owned =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let stage = &owned.path;
    let mut input = crate::home_signing::InputSnapshot::new();
    let source = input.text(&root.join(GENERATOR), LIMIT).unwrap();
    let program = generator(stage, &native.esbuild, &source);
    let package = input.text(&root.join(PACKAGE), LIMIT).unwrap();
    let mut listing = serde_json::Map::new();
    let mut modules = BTreeMap::new();
    for (dir, name) in [(CATALOGS, "i18n"), ("slides/src/i18n/packs", "packs")] {
        let entries = input.directory(&root.join(dir)).unwrap();
        let staged = stage.join("catalogs").join(name);
        fs::create_dir_all(&staged).unwrap();
        let mut names = Vec::new();
        // `packed.ts` is the generated bundled table; the original never
        // imports it, and nothing outside these directories is supplied.
        for (entry, directory) in &entries {
            names.push(entry.clone());
            if *directory || !entry.ends_with(".ts") || entry == "packed.ts" {
                continue;
            }
            let text = input.text(&root.join(dir).join(entry), LIMIT).unwrap();
            modules.insert(
                format!("{VIRTUAL}/{dir}/{entry}"),
                catalog(&native.esbuild, stage, &staged, entry, &text),
            );
        }
        listing.insert(format!("{VIRTUAL}/{dir}"), serde_json::json!(names));
    }
    input.verify().unwrap();
    let data = serde_json::json!({"program":program,"modules":modules,"listing":listing,"package":package});
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = driver(&browser, stage);

    let result = frame(&mut page, &data);
    assert_eq!(result["ok"], true, "{}", brief(&result));
    assert_eq!(result["denied"], serde_json::json!([]));
    assert_eq!(result["status"], 0);
    let writes = result["writes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|write| {
            let path = write["path"].as_str().unwrap();
            assert!(path.starts_with(&format!("{OUT}/")));
            (path.to_owned(), write["text"].as_str().unwrap().to_owned())
        })
        .collect::<BTreeMap<_, _>>();
    let logs = result["logs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|log| log[1].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    let packs = modules
        .keys()
        .filter(|path| path.contains("/packs/"))
        .count();
    assert_eq!(writes.len(), packs);
    // One line per pack, then the summary.
    assert_eq!(logs.len(), packs + 1);
    assert_eq!(
        logs.last().unwrap(),
        &format!("emitted {packs} pack(s) -> {OUT}")
    );

    // A refusal the program catches is still a refusal, and writes nothing.
    let caught = data_with(&data, "try{__i18nOracle.writeFileSync('/repo/slides/src/i18n/packed.ts','denied')}catch{};__i18nOracle.process.exit(0)");
    let refused = frame(&mut page, &caught);
    assert_eq!(refused["ok"], false);
    assert_eq!(
        refused["denied"],
        serde_json::json!(["undeclared write /repo/slides/src/i18n/packed.ts"])
    );
    assert_eq!(refused["writes"], serde_json::json!([]));
    // A program that returns has not finished as the generator does.
    let returned = frame(&mut page, &data_with(&data, ""));
    assert_eq!(returned["ok"], false);
    assert!(returned["error"].as_str().unwrap().contains("did not exit"));
    // A module outside the two directories is not supplied.
    let foreign = frame(
        &mut page,
        &data_with(
            &data,
            "__i18nOracle.pathToFileURL('/repo/slides/src/i18n/en.ts')",
        ),
    );
    assert_eq!(foreign["ok"], false);
    assert_eq!(
        foreign["denied"],
        serde_json::json!(["undeclared module /repo/slides/src/i18n/en.ts"])
    );
    input.verify().unwrap();
    assert!(!page
        .take_events()
        .iter()
        .any(|event| event["method"] == "Fetch.requestPaused"));
    Original { writes }
}

fn data_with(data: &serde_json::Value, program: &str) -> serde_json::Value {
    let mut data = data.clone();
    data["program"] = serde_json::json!(program);
    data
}
