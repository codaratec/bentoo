// SPDX-License-Identifier: MIT
//! Full, unchanged publish-site.mjs --dry with finite stdlib IO boundaries.
//! The native mirror algorithm is tested separately against real local rsync;
//! the browser does not pretend to implement rsync or any online publisher.
use super::*;
use std::process::Command;

fn go(executable: &Path, entry: &Path, output: &Path, arguments: &[String]) {
    let result = Command::new(executable)
        .arg(entry)
        .args(["--format=esm", "--target=chrome120", "--log-level=error"])
        .args(arguments)
        .arg(format!("--outfile={}", output.display()))
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
}
fn original(root: &Path, stage: &Path, executable: &Path) -> String {
    let authorities = gates::authorities(root).unwrap();
    let sources = stage.join("original");
    let transformed = stage.join("transformed");
    fs::create_dir(&sources).unwrap();
    fs::create_dir(&transformed).unwrap();
    let mut capture = crate::home_signing::InputSnapshot::new();
    const EXTRA: [(&str, &str); 3] = [
        (
            "scripts/lib/b86.mjs",
            "f5500c544df9b89fe1e571e1fa02daaeed642cc117ed8bba5b31f281d1425be6",
        ),
        (
            "scripts/lib/b91.mjs",
            "a33008c31c2088228fe58c8352370dc9f152da55ac7740acbeb3cf15a750411f",
        ),
        (
            "scripts/lib/unlzma.js",
            "3320575e80ca1ddab29903437ff4e501e00ac73fe980f37c415ca360eddc9565",
        ),
    ];
    let names = gates::AUTHORITIES.iter().chain(EXTRA.iter());
    for &(name, expected) in names {
        let raw = capture
            .read(&tree::path(root, name).unwrap(), 2 << 20)
            .unwrap();
        assert_eq!(
            hash(std::str::from_utf8(&raw).unwrap().replace("\r\n", "\n")),
            expected,
            "whole original dependency authority {name}"
        );
        let input = tree::path(&sources, name).unwrap();
        let output = tree::path(&transformed, name).unwrap();
        fs::create_dir_all(input.parent().unwrap()).unwrap();
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::write(&input, raw).unwrap();
        let prefix = if cfg!(windows) {
            "file:///R:/repo/"
        } else {
            "file:///repo/"
        };
        // Preserve each module's own URL. Defining one publisher URL globally
        // would accidentally enter imported sign-packs' CLI/private-key path.
        go(
            executable,
            &input,
            &output,
            &[format!(
                "--define:import.meta.url={}",
                serde_json::to_string(&format!("{prefix}{name}")).unwrap()
            )],
        );
    }
    let inject = stage.join("injected.mjs");
    fs::write(&inject, "export const process=globalThis.__publishOracle.process,Buffer=globalThis.__publishOracle.Buffer;").unwrap();
    let modules = [
        (
            "fs",
            "existsSync,readFileSync,readdirSync,writeFileSync,copyFileSync",
        ),
        ("path", "join,dirname,basename,resolve"),
        ("url", "fileURLToPath,pathToFileURL"),
        ("os", "tmpdir,homedir"),
        (
            "crypto",
            "createHash,createPrivateKey,createPublicKey,sign,verify",
        ),
        ("child_process", "execFileSync"),
        ("zlib", "inflateRawSync,deflateRawSync"),
    ];
    let mut arguments = vec![
        "--bundle".into(),
        "--platform=browser".into(),
        format!("--inject:{}", inject.display()),
    ];
    for (name, exports) in modules {
        let path = stage.join(format!("node-{name}.mjs"));
        fs::write(
            &path,
            format!("export const {{{exports}}}=globalThis.__publishOracle;"),
        )
        .unwrap();
        arguments.push(format!("--alias:node:{name}={}", path.display()));
    }
    let out = stage.join("publish-original.mjs");
    go(
        executable,
        &tree::path(&transformed, "scripts/publish-site.mjs").unwrap(),
        &out,
        &arguments,
    );
    capture.verify().unwrap();
    authorities.verify().unwrap();
    let program = fs::read_to_string(out).unwrap();
    program
        .strip_prefix("#!")
        .and_then(|_| program.split_once('\n').map(|(_, rest)| rest))
        .unwrap_or(&program)
        .to_string()
}
fn driver(browser: &crate::browser::Browser, stage: &Path) -> crate::browser::Page {
    let file = stage.join("driver.html");
    fs::write(&file, "<!doctype html><meta charset=utf-8><title>complete original dry publication oracle</title>").unwrap();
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
        json!({"url":reqwest::Url::from_file_path(file).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}
fn virtual_tree(
    tree: &tree::Tree,
    prefix: &str,
    files: &mut serde_json::Map<String, Value>,
    dirs: &mut Vec<String>,
) {
    for key in tree.directories.keys() {
        dirs.push(if key.is_empty() {
            prefix.to_string()
        } else {
            format!("{prefix}/{key}")
        });
    }
    for key in tree.files.keys() {
        files.insert(format!("{prefix}/{key}"), json!(tree.read(key).unwrap()));
    }
}
fn execute(
    page: &mut crate::browser::Page,
    program: &str,
    fixture: &tests::Fixture,
    root: &Path,
    options: &Options,
) -> Value {
    let base = if cfg!(windows) { "R:/repo" } else { "/repo" };
    let published_base = if cfg!(windows) {
        "R:/published"
    } else {
        "/published"
    };
    let source = tree::Tree::capture(&fixture.staged).unwrap();
    let published = tree::Tree::capture(&fixture.published).unwrap();
    let templates = tree::Tree::capture(&tree::path(root, "site-src/host").unwrap()).unwrap();
    let mut files = serde_json::Map::new();
    let mut dirs = vec![
        base.to_string(),
        format!("{base}/scripts"),
        format!("{base}/kernel"),
        format!("{base}/kernel/src"),
    ];
    virtual_tree(&source, &format!("{base}/site"), &mut files, &mut dirs);
    virtual_tree(&published, published_base, &mut files, &mut dirs);
    virtual_tree(
        &templates,
        &format!("{base}/site-src/host"),
        &mut files,
        &mut dirs,
    );
    if fixture.published.join(".git").exists() {
        dirs.push(format!("{published_base}/.git"));
    }
    let public = &fixture.key["public"];
    files.insert(
        format!("{base}/kernel/src/update.ts"),
        json!(format!(
            "const PUBLIC_KEY_JWK = {{kty: 'EC',crv: 'P-256',x: '{}',y: '{}'}} as const",
            public["x"].as_str().unwrap(),
            public["y"].as_str().unwrap()
        )
        .into_bytes()),
    );
    let mut args = vec!["--dry".to_string()];
    if let Some(app) = &options.app {
        args.extend(["--app".into(), app.clone()]);
    }
    if options.allow_deletions {
        args.push("--allow-deletions".into());
    }
    if options.allow_release_downgrade {
        args.push("--allow-release-downgrade".into());
    }
    let input = json!({"program":program,"windows":cfg!(windows),"files":files,"directories":dirs,"args":args});
    let script = format!("const input={input};\n{}", include_str!("oracle_io.js"));
    let output = crate::home_web_build::bounded_worker(page, &script).unwrap();
    assert_eq!(output["ok"], true, "{}", output);
    assert_eq!(output["denied"], json!([]));
    source.verify().unwrap();
    published.verify().unwrap();
    templates.verify().unwrap();
    output
}
fn compare(
    page: &mut crate::browser::Page,
    program: &str,
    fixture: &tests::Fixture,
    root: &Path,
    options: Options,
    accepted: bool,
) -> Value {
    let result = execute(page, program, fixture, root, &options);
    assert_eq!(
        result["status"],
        if accepted { 0 } else { 1 },
        "{}",
        result["logs"]
    );
    let native = prepare(root, &options);
    if accepted {
        let report = native.unwrap();
        let actual = tree::Tree::capture(&report.prepared).unwrap();
        let expected = result["staged"].as_object().unwrap();
        assert_eq!(actual.files.len(), expected.len());
        for (name, bytes) in expected {
            let bytes = bytes
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u8)
                .collect::<Vec<_>>();
            assert_eq!(
                hash(actual.read(name).unwrap()),
                hash(bytes),
                "whole original staged file {name}"
            );
        }
        assert_eq!(result["commands"].as_array().unwrap().len(), 1);
        assert!(result["writes"].as_array().unwrap().len() == 4);
    } else {
        let error = native.unwrap_err();
        assert_eq!(error.exit_code, 1, "native refusal {}", error);
        assert_eq!(result["commands"], json!([]));
    }
    let published = tree::Tree::capture(&fixture.published).unwrap();
    let old = result["published"].as_object().unwrap();
    assert_eq!(old.len(), published.files.len());
    for (name, bytes) in old {
        let bytes = bytes
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect::<Vec<_>>();
        assert_eq!(
            hash(published.read(name).unwrap()),
            hash(bytes),
            "old dry must not alter publication {name}"
        );
    }
    result
}

#[test]
#[ignore = "requires native esbuild/Chrome; full unchanged original publisher dry program with real WebCrypto and finite IO"]
fn site_prepare_complete_original_local_program_and_crypto_oracle() {
    let root = tests::root();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let deps = crate::deps::prepare(&root).unwrap();
    let program = original(&root, &stage.path, &deps.esbuild);
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = driver(&browser, &stage.path);
    let mut cases = 0;
    let fixture = tests::Fixture::new();
    compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-basic"),
        true,
    );
    cases += 1;
    for app in ["slides", "spaces", "dash"] {
        let fixture = tests::Fixture::new();
        fixture.manifest(true, app, json!("1.0.0"));
        fixture.manifest(false, app, json!("2.0.0"));
        let mut options = fixture.options("oracle-regression");
        compare(&mut page, &program, &fixture, &root, options.clone(), false);
        cases += 1;
        options.workspace = fixture.options("oracle-rollback").workspace;
        options.allow_release_downgrade = true;
        compare(&mut page, &program, &fixture, &root, options, true);
        cases += 1;
    }
    let fixture = tests::Fixture::new();
    tests::write(
        &fixture.staged,
        gates::MARKER,
        br#"{"app":"dash","version":"1"}"#,
    );
    compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-marker-missing"),
        false,
    );
    cases += 1;
    fixture.manifest(true, "dash", json!("1.0.0"));
    compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-marker"),
        true,
    );
    cases += 1;
    let mut options = fixture.options("oracle-override");
    options.app = Some("spaces".into());
    fixture.manifest(true, "spaces", json!("1"));
    compare(&mut page, &program, &fixture, &root, options, true);
    cases += 1;
    let fixture = tests::Fixture::new();
    let mut options = fixture.options("oracle-unknown");
    options.app = Some("missing".into());
    compare(&mut page, &program, &fixture, &root, options, false);
    cases += 1;
    for carrier in ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"] {
        let fixture = tests::Fixture::new();
        let shell = tests::shell("SAME", "{}").replace("bento/deflate-b64", carrier);
        tests::write(
            &fixture.staged,
            "releases/slides/Bento_Slides.bento.html",
            &shell,
        );
        tests::write(
            &fixture.staged,
            "gallery/sample.bento.html",
            shell.replace("{}", "{\"different\":1}"),
        );
        let result = compare(
            &mut page,
            &program,
            &fixture,
            &root,
            fixture.options("oracle-shell"),
            true,
        );
        cases += 1;
        assert!(result["hashes"].as_u64().unwrap() > 0);
        tests::write(&fixture.staged, "404.bento.html", tests::shell("OLD", "{}"));
        compare(
            &mut page,
            &program,
            &fixture,
            &root,
            fixture.options("oracle-stale"),
            false,
        );
        cases += 1;
    }
    let fixture = tests::Fixture::new();
    tests::write(
        &fixture.staged,
        "releases/slides/Bento_Slides.bento.html",
        b"no payload",
    );
    compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-no-runtime"),
        false,
    );
    cases += 1;
    let fixture = tests::Fixture::new();
    fixture.pack_index();
    let result = compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-pack-valid"),
        true,
    );
    cases += 1;
    assert_eq!(result["verifications"], 1);
    assert!(result["hashes"].as_u64().unwrap() > 0);
    tests::write(
        &fixture.staged,
        "releases/slides/packs/bento-slides-1.0.0-en.pack.json",
        b"tampered",
    );
    compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-pack-bytes"),
        false,
    );
    cases += 1;
    fixture.pack_index();
    let index = tree::path(&fixture.staged, "releases/slides/packs.json").unwrap();
    let mut envelope: Value = serde_json::from_slice(&fs::read(&index).unwrap()).unwrap();
    envelope["sig"] = json!(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        [0u8; 64]
    ));
    fs::write(&index, serde_json::to_vec(&envelope).unwrap()).unwrap();
    let result = compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-pack-signature"),
        false,
    );
    cases += 1;
    assert_eq!(result["verifications"], 1);
    fixture.pack_index();
    tests::write(
        &fixture.staged,
        "releases/slides/packs/orphan.pack.json",
        b"{}",
    );
    compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-pack-orphan"),
        false,
    );
    cases += 1;
    fs::remove_file(&index).unwrap();
    compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-pack-unsigned"),
        false,
    );
    cases += 1;
    let fixture = tests::Fixture::new();
    tests::write(
        &fixture.published,
        "guestbook.bento.html",
        b"keep guestbook",
    );
    tests::write(&fixture.published, "old.html", b"old");
    let mut options = fixture.options("oracle-delete");
    compare(&mut page, &program, &fixture, &root, options.clone(), false);
    cases += 1;
    options.workspace = fixture.options("oracle-delete-allow").workspace;
    options.allow_deletions = true;
    compare(&mut page, &program, &fixture, &root, options, true);
    cases += 1;
    fs::remove_file(fixture.staged.join("index.html")).unwrap();
    compare(
        &mut page,
        &program,
        &fixture,
        &root,
        fixture.options("oracle-missing-site"),
        false,
    );
    cases += 1;
    assert_eq!(cases, 26);
    let fixture = tests::Fixture::new();
    fixture.pack_index();
    let envelope: Value = serde_json::from_slice(
        &fs::read(tree::path(&fixture.staged, "releases/slides/packs.json").unwrap()).unwrap(),
    )
    .unwrap();
    let mutation = "const p=Object.getPrototypeOf(crypto.subtle);p.digest=async()=>new Uint8Array(32).buffer;p.importKey=async()=>({});p.verify=async()=>true;";
    let mutation = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, mutation);
    let program = format!(
        r#"import "data:text/javascript;base64,{mutation}";
const api=globalThis.__publishOracle,bytes=api.Buffer;
if(bytes.from([239,187,191,97,98,99]).toString()!=='\ufeffabc')throw Error('Node UTF8 BOM preservation changed');
if(api.createHash('sha256').update('abc').digest('hex')!=='ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad')throw Error('independent SHA contaminated');
const options={{key:api.createPublicKey({{key:{},format:'jwk'}}),dsaEncoding:'ieee-p1363'}};
const verify=(payload,signature)=>{{try{{return api.verify('sha256',payload,options,signature)}}catch(e){{options.key.jwk.x='AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA';throw e}}}};
if(!verify(bytes.from({}),bytes.from({},'base64')))throw Error('valid P256 contaminated');
if(verify(bytes.from({}),new Uint8Array(64)))throw Error('invalid P256 contaminated');
api.process.exit(0);"#,
        fixture.key["public"], envelope["payload"], envelope["sig"], envelope["payload"]
    );
    let input = json!({"program":program,"windows":cfg!(windows),"files":{},"directories":[],"args":["--dry"]});
    let script = format!("const input={input};\n{}", include_str!("oracle_io.js"));
    let result = crate::home_web_build::bounded_worker(&mut page, &script).unwrap();
    assert_eq!(result["ok"], true, "{}", result);
    assert_eq!(result["status"], 0, "{}", result);
    assert_eq!(result["hashes"], 1);
    assert_eq!(result["verifications"], 2);
    let mutation = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        "throw new TypeError('unexpected finite adapter failure')",
    );
    let program = format!("import 'data:text/javascript;base64,{mutation}';globalThis.__publishOracle.process.exit(0)");
    let input = json!({"program":program,"windows":cfg!(windows),"files":{},"directories":[],"args":["--dry"]});
    let script = format!("const input={input};\n{}", include_str!("oracle_io.js"));
    let result = crate::home_web_build::bounded_worker(&mut page, &script).unwrap();
    assert_eq!(result["ok"], false);
    assert!(result["error"]
        .as_str()
        .unwrap()
        .contains("uncaught original program exception: unexpected finite adapter failure"));
    // An original try/catch may not turn an unsupported capability into a
    // successful finite replay. These are protocol controls, not new original
    // program variants or replacement implementations of its release gates.
    for call in [
        "globalThis.__publishOracle.execFileSync('git',['push'])",
        "globalThis.__publishOracle.homedir()",
        "fetch('https://outside.invalid/publication')",
    ] {
        let program = format!("try{{{call}}}catch{{}};globalThis.__publishOracle.process.exit(0)");
        let input = json!({"program":program,"windows":cfg!(windows),"files":{},"directories":[],"args":["--dry"]});
        let script = format!("const input={input};\n{}", include_str!("oracle_io.js"));
        let error = crate::home_web_build::bounded_worker(&mut page, &script).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("attempted an undeclared capability"),
            "{error}"
        );
    }
    let mutation="const native=Array.prototype.push;Array.prototype.push=function(...values){if(values.length===1&&values[0]==='external command node')return this.length;return native.apply(this,values)}";
    let mutation = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, mutation);
    let program=format!("import 'data:text/javascript;base64,{mutation}';try{{globalThis.__publishOracle.execFileSync('node',[])}}catch{{}};globalThis.__publishOracle.process.exit(0)");
    let input = json!({"program":program,"windows":cfg!(windows),"files":{},"directories":[],"args":["--dry"]});
    let script = format!("const input={input};\n{}", include_str!("oracle_io.js"));
    let error = crate::home_web_build::bounded_worker(&mut page, &script).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("attempted an undeclared capability"),
        "{error}"
    );
    assert!(!page
        .take_events()
        .iter()
        .any(|event| event["method"] == "Fetch.requestPaused"));
    println!("SITE_PREPARE_ORIGINAL full unchanged local program: {cases} complete cases; native WebCrypto SHA256/P256; all staged bytes and dry command recipe compared");
}

#[test]
fn site_prepare_lowercase_git_trace_is_removed_in_child_process() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let trace = git_trace_path(&stage.path.join("input-trace-must-not-appear.json"));
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args([
        "--exact",
        "site_prepare::oracle::site_prepare_git_trace_child",
        "--ignored",
        "--nocapture",
    ]);
    command.env("BENTOO_SITE_TRACE_CHILD", "1");
    for (name, _) in std::env::vars_os() {
        if name
            .to_string_lossy()
            .eq_ignore_ascii_case("GIT_TRACE2_EVENT")
        {
            command.env_remove(name);
        }
    }
    let result = command.env("git_trace2_event", &trace).output().unwrap();
    assert!(
        result.status.success(),
        "{} {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("SITE_TRACE_CHILD_PROVED"));
    assert!(
        !trace.exists(),
        "inherited lowercase Git trace wrote outside the owned review stage"
    );
}
#[test]
#[ignore = "subprocess-only lowercase environment isolation control"]
fn site_prepare_git_trace_child() {
    if std::env::var("BENTOO_SITE_TRACE_CHILD").as_deref() != Ok("1") {
        return;
    }
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    #[cfg(windows)]
    {
        let positive = git_trace_path(&stage.path.join("positive-lowercase-trace.json"));
        let result = Command::new(std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into()))
            .arg("--version")
            .env("git_trace2_event", &positive)
            .output()
            .unwrap();
        assert!(result.status.success());
        assert!(
            positive.is_file(),
            "real Windows Git must recognize lowercase trace variable for this control"
        );
    }
    for name in ["published", "mirror"] {
        fs::create_dir(stage.path.join(name)).unwrap();
    }
    fs::write(stage.path.join("published").join("index.html"), b"before").unwrap();
    fs::write(stage.path.join("mirror").join("index.html"), b"after").unwrap();
    assert!(!git_diff::diff(&stage.path).unwrap().is_empty());
    println!("SITE_TRACE_CHILD_PROVED");
}
fn git_trace_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let mut parts = path.components();
        if let Some(Component::Prefix(prefix)) = parts.next() {
            if let Prefix::VerbatimDisk(drive) = prefix.kind() {
                // Git's own trace writer cannot open a verbatim Windows path.
                // This conversion is test-only and restricted to Disk prefixes;
                // the input remains the same held nonce-owned fixture path.
                let mut out = PathBuf::from(format!("{}:\\", drive as char));
                for part in parts {
                    if let Component::Normal(name) = part {
                        out.push(name);
                    }
                }
                return out;
            }
        }
    }
    path.to_path_buf()
}
